#!/usr/bin/env node
// A fake butler (itch.io's butlerd, 15.32.0; docs/stores-itch-plan.md
// "Spike results") for GRID's e2e suite. The e2e build runs it as the
// installed tool through GRID_LAUNCHER_E2E_TOOL_BUTLER (grid-core
// stores/tools.rs, `installed_path`), directly: it is executable and needs
// only node.
//
// GRID starts it as
//   butler daemon --json --transport tcp --keep-alive --dbpath <dir>/butler.db
//          --address <url> --user-agent <ua> --destiny-pid <pid>
// Like butler it refuses to run without --json or --dbpath (exit 1), prints
// a {"type":"log"} line and then the listen line
//   {"type":"butlerd/listen-notification","secret":"…","tcp":{"address":"127.0.0.1:PORT"},"time":…}
// on stdout, and serves JSON-RPC 2.0 over TCP on 127.0.0.1 (a random port),
// one object per `\n`-terminated line both ways. Every connection must send
// `Meta.Authenticate {secret}` first: a request sent before it waits until
// the connection authenticates (as butler's gate does), and a wrong secret
// is the error "Invalid secret". The secret is printed on the listen line
// and nowhere else. It exits on `Meta.Shutdown`, when the --destiny-pid
// process dies, and (without --keep-alive) when its one connection closes.
// Its one server-to-client request is Install.Locations.Scan's
// Install.Locations.Scan.ConfirmImport {numItems} → {confirm}, as real
// butler's; any other flow sends none.
//
// Methods (payloads are crates/grid-core/src/stores/itch/types.rs, camelCase):
//   Meta.Authenticate, Meta.Shutdown, Version.Get
//   Profile.List, Profile.UseSavedLogin {profileId}
//   Profile.LoginWithAPIKey {apiKey}       only FAKE-STORE-TOKEN-not-real;
//                                          any other key is butler's API error
//                                          (code 12000, data.apiError)
//   Profile.LoginWithOAuthCode {code, codeVerifier, redirectUri, clientId}
//                                          only FAKE-ITCH-CODE-not-real (the
//                                          code the mock itch hands out) with
//                                          GRID's client id and redirect URI
//   Profile.Forget {profileId}
//   Install.Locations.List, Install.Locations.Add {path[, id]}
//   Install.Locations.Scan {legacyMarketPath?}
//                                          reads `<location>/<folder>/.itch/
//                                          receipt.json.gz` in each registered
//                                          location's top-level folders that
//                                          have no cave (not "downloads"),
//                                          sends Install.Locations.Scan.Yield
//                                          {game} for each, then (if any) asks
//                                          the client ConfirmImport {numItems};
//                                          on {confirm: true} saves them as
//                                          caves with new ids. Returns
//                                          {numFoundItems, numImportedItems}.
//                                          A legacyMarketPath is ignored.
//   Fetch.ProfileOwnedKeys {profileId, limit, cursor}   paged, nextCursor
//   Fetch.ProfileCollections {profileId, limit, cursor, fresh}
//                                          fixtures-itch "collections"
//                                          (gamesCount from gameIds), paged
//   Fetch.Collection.Games {profileId, collectionId, limit, cursor, fresh}
//                                          {collectionId, gameId, game,
//                                          position, blurb}, paged. Both are
//                                          butler's cache: without fresh they
//                                          answer {items: [], stale: true}
//                                          until a fresh call in this run
//                                          filled them; both refuse an OAuth
//                                          login (API error 403 "invalid
//                                          scope": itch.io gives third-party
//                                          apps no collection:view)
//   Fetch.Caves {limit, cursor, filters{gameId}}
//   Install.GetUploads {gameId}            uploads for this OS, the rest in
//                                          incompatibleUploads; a paid game
//                                          (minPrice > 0) with no owned key is
//                                          API error 403
//   Install.Queue {game?, upload, build?, installLocationId | caveId, reason}
//   Install.Perform {id, stagingFolder}    TaskStarted, Progress…, TaskSucceeded,
//                                          the result, then one Log notification
//   Install.Cancel {id}
//   Uninstall.Perform {caveId}             removes the folder, forgets the cave
//   CheckUpdate {caveIds}                  fixtures-itch "updates"
//   Launch.GetTargets {caveId}             a native target for a Linux build;
//                                          none for a Windows build on Linux
//                                          (butler without wine)
// Anything else is JSON-RPC error -32601.
//
// What Install.Perform writes into installFolder: an archive upload (.zip,
// .tar.*, .7z, .rar) becomes a small fake game, `<slug>.x86_64` (a shell
// script, 0755) for a Linux upload or `<Slug>.exe` for a Windows one, plus
// `data/readme.txt`; any other upload (a setup .exe) is copied unchanged, as
// hush's "naked" installer does, so the folder holds just `<filename>`. Like
// butler it also writes the receipt `.itch/receipt.json.gz` (gzipped JSON
// {game, upload, build, files, installerName}), which Install.Locations.Scan
// reads back.
//
// State (the profile with its API key, the install locations and the caves)
// is a JSON file at --dbpath itself, written 0600, so it survives GRID
// restarting butler and Disconnect's folder delete removes it, as it does
// the real butler.db that holds the key in plain text. A queued install is
// kept in `<stagingFolder>/fake-queue.json`.
//
// Marker files in the --dbpath folder change its behaviour, so a spec can set
// them up:
//   .fake-saved-login-fail   Profile.UseSavedLogin fails (the key was revoked:
//                            API error 401)
//   .fake-perform-fail       Install.Perform dies halfway (code 9000, no
//                            Internet connection)
// Environment: FAKE_BUTLER_FIXTURES (default e2e/fixtures-itch/library.json),
// FAKE_BUTLER_STEPS (Progress notifications, default 5), FAKE_BUTLER_STEP_MS
// (default 150), GRID_LAUNCHER_E2E_ITCH_BASE (the mock itch: the covers'
// origin), and E2E_BUTLER_ARGV_FILE: when set, every run appends its argv
// there (one run per line, arguments joined by spaces). Two more are test
// aids for the e2e specs (e2e.sh keeps both files outside the data folder
// and the logs the secrets spec scans): E2E_BUTLER_SECRETS_FILE, when set,
// gets one JSON line per value GRID must never echo,
// `{"kind":"rpc-secret","value":…}` for each run's listen secret and
// `{"kind":"code-verifier","value":…}` for each OAuth login's PKCE
// verifier; and E2E_ITCH_GAME_LOG, when set, makes a Linux build's fake game
// append `<its path> <its args>` there on each run and stay up for two
// seconds (else it only echoes and exits).

import { randomBytes, randomUUID } from "node:crypto";
import {
  appendFileSync, chmodSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync,
} from "node:fs";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { gunzipSync, gzipSync } from "node:zlib";

const here = path.dirname(fileURLToPath(import.meta.url));
export const FAKE_TOKEN = "FAKE-STORE-TOKEN-not-real";
/** The OAuth code the mock itch hands out (a fixture, not a secret). */
export const GOOD_CODE = "FAKE-ITCH-CODE-not-real";
/** GRID's itch OAuth client (public) and its one registered redirect. */
export const CLIENT_ID = "5c627be71bdcab532d6ff92fe96b98b9";
export const REDIRECT_URI = "http://127.0.0.1:41275/itch/callback";
export const VERSION = "v15.32.0";

// butler's error codes (butlerd/types.go).
export const CODE_METHOD_NOT_FOUND = -32601;
export const CODE_INTERNAL = -32603;
export const CODE_CANCELLED = 499;
export const CODE_NETWORK = 9000;
export const CODE_API = 12000;
export const CODE_NO_SUCH_PROFILE = 20000;

/** butler's receipt in an install folder (hush bfs.ReceiptPath). */
export const RECEIPT = path.join(".itch", "receipt.json.gz");

/** Reads `<folder>/.itch/receipt.json.gz`, or null. */
export function readReceipt(folder) {
  try { return JSON.parse(gunzipSync(readFileSync(path.join(folder, RECEIPT))).toString("utf8")); } catch { return null; }
}

const ARCHIVE = /\.(zip|7z|rar|tar|tar\.gz|tgz|tar\.bz2|tar\.xz)$/i;

/** butler's flags: `--name value`, `--name=value` and switches. */
export function parseArgs(argv) {
  const VALUE = new Set(["transport", "dbpath", "address", "user-agent", "destiny-pid", "log-level"]);
  const positional = [];
  const flags = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a.startsWith("--")) {
      const [name, inline] = a.slice(2).split(/=(.*)/s);
      if (inline !== undefined) flags[name] = inline;
      else if (VALUE.has(name) && i + 1 < argv.length) flags[name] = argv[++i];
      else flags[name] = true;
    } else {
      positional.push(a);
    }
  }
  return { command: positional[0], flags };
}

export function loadFixtures(env = process.env) {
  const file = env.FAKE_BUTLER_FIXTURES ?? path.join(here, "..", "fixtures-itch", "library.json");
  const base = (env.GRID_LAUNCHER_E2E_ITCH_BASE || "http://127.0.0.1:9").replace(/\/+$/, "");
  return JSON.parse(readFileSync(file, "utf8").replaceAll("{BASE}", base));
}

/** The host's butler platform key: `linux`, `windows` or `osx`. */
export function hostPlatform(platform = process.platform) {
  return platform === "win32" ? "windows" : platform === "darwin" ? "osx" : "linux";
}

/** A JSON-RPC error carrying butler's code, message and data. */
class RpcError extends Error {
  constructor(code, message, data) {
    super(message);
    this.code = code;
    this.data = data;
  }
}

const apiError = (status, apiPath, messages) =>
  new RpcError(CODE_API, `itch.io API error (${status}): ${apiPath}: ${messages.join(", ")}`, {
    apiError: { messages, statusCode: status, path: apiPath },
    butlerVersion: VERSION,
  });
const internal = (message) => new RpcError(CODE_INTERNAL, message, { butlerVersion: VERSION });
const noSuchProfile = () => new RpcError(CODE_NO_SUCH_PROFILE, "The requested profile does not exist.");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const unix = () => Math.floor(Date.now() / 1000);
const readJson = (file, fallback) => {
  try { return JSON.parse(readFileSync(file, "utf8")); } catch { return fallback; }
};

/** Writes `value` as JSON, mode 0600, creating the folder. */
function writePrivate(file, value) {
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify(value, null, 2), { mode: 0o600 });
  try { chmodSync(file, 0o600); } catch { /* not unix */ }
}

/** The last path segment of a game's page URL: butler's install folder name. */
export function slugOf(game) {
  try {
    const segs = new URL(game.url).pathname.split("/").filter(Boolean);
    if (segs.length) return segs[segs.length - 1];
  } catch { /* fall through */ }
  return `game-${game.id}`;
}

const pascal = (slug) => slug.split(/[-_]+/).map((s) => s.charAt(0).toUpperCase() + s.slice(1)).join("");

/** Strips the fake's own keys (`_comment`, `e2e*`) from a fixture object. */
function wire(value) {
  if (Array.isArray(value)) return value.map(wire);
  if (value && typeof value === "object") {
    const out = {};
    for (const [k, v] of Object.entries(value)) {
      if (k === "_comment" || k.startsWith("e2e")) continue;
      out[k] = wire(v);
    }
    return out;
  }
  return value;
}

/** The daemon's state: fixtures, the db file, and running installs. */
export class Butler {
  constructor({ dbpath, env = process.env, platform = hostPlatform() }) {
    this.dbpath = dbpath;
    this.dir = path.dirname(dbpath);
    this.env = env;
    this.platform = platform;
    this.fx = loadFixtures(env);
    this.steps = Number(env.FAKE_BUTLER_STEPS ?? 5);
    this.stepMs = Number(env.FAKE_BUTLER_STEP_MS ?? 150);
    /** Install.Queue ids → { cancelled } while queued or running. */
    this.running = new Map();
    this.state = readJson(dbpath, null) ?? { profiles: [], locations: [], caves: [] };
    this.save();
  }

  save() { writePrivate(this.dbpath, this.state); }
  marker(name) { return existsSync(path.join(this.dir, name)); }

  user() { return wire(this.fx.user); }
  game(id) {
    const g = this.fx.games.find((x) => x.id === Number(id));
    return g ? wire(g) : null;
  }
  formatProfile(p) { return { id: p.id, lastConnected: p.lastConnected, user: p.user }; }
  profile(id) { return this.state.profiles.find((p) => p.id === Number(id)); }
  needProfile(id) {
    const p = this.profile(id);
    if (!p) throw noSuchProfile();
    return p;
  }
  cave(id) { return this.state.caves.find((c) => c.id === id); }
  /**
   * A collections call's profile: an API-key login only (itch.io gives a
   * third-party OAuth token no collection:view scope, so it refuses).
   */
  needCollectionsProfile(id, apiPath) {
    const p = this.needProfile(id);
    if (p.oauth) throw apiError(403, apiPath, ["invalid scope"]);
    return p;
  }
  /**
   * butler's SQLite cache, in memory for this run: `false` (answer stale)
   * until a `fresh` call filled `name`.
   */
  fromCache(name, fresh) {
    this.cached ??= new Set();
    if (fresh) this.cached.add(name);
    return this.cached.has(name);
  }

  /** Saves the fixture user as the profile behind `apiKey` (`oauth`: a browser sign-in's token). */
  login(apiKey, oauth = false) {
    const user = this.user();
    const profile = { id: user.id, user, apiKey, oauth, lastConnected: new Date().toISOString() };
    this.state.profiles = this.state.profiles.filter((p) => p.id !== user.id).concat(profile);
    this.save();
    return { profile: this.formatProfile(profile) };
  }

  locationSummary(l) {
    const size = this.state.caves
      .filter((c) => c.installInfo?.installLocation === l.id)
      .reduce((n, c) => n + (c.installInfo.installedSize || 0), 0);
    return { id: l.id, path: l.path, sizeInfo: { installedSize: size, freeSize: 1 << 30, totalSize: 1 << 31 } };
  }

  /**
   * One request: the result, or a thrown RpcError. `notify` sends a
   * notification; `request(method, params)` sends the client a request and
   * resolves with its result (rejects with its error).
   */
  async handle(method, params = {}, notify = () => {}, request = async () => { throw internal("no client"); }) {
    const p = params ?? {};
    switch (method) {
      case "Meta.Shutdown":
        return {};
      case "Version.Get":
        return { version: VERSION, versionString: `${VERSION}, built on fake` };

      case "Profile.List":
        return { profiles: this.state.profiles.map((x) => this.formatProfile(x)) };
      case "Profile.UseSavedLogin": {
        const profile = this.needProfile(p.profileId);
        if (this.marker(".fake-saved-login-fail")) throw apiError(401, "/profile", ["invalid key"]);
        profile.lastConnected = new Date().toISOString();
        this.save();
        return { profile: this.formatProfile(profile) };
      }
      case "Profile.LoginWithAPIKey":
        if (!p.apiKey) throw internal("apiKey cannot be empty");
        if (p.apiKey !== FAKE_TOKEN) throw apiError(403, "/profile", ["invalid key"]);
        return this.login(p.apiKey);
      case "Profile.LoginWithOAuthCode":
        if (p.codeVerifier) recordSecret(this.env, "code-verifier", p.codeVerifier);
      if (p.code !== GOOD_CODE || !p.codeVerifier || p.redirectUri !== REDIRECT_URI || p.clientId !== CLIENT_ID) {
          throw apiError(400, "/oauth/token", ["invalid grant"]);
        }
        return { cookie: {}, ...this.login(FAKE_TOKEN, true) };
      case "Profile.Forget": {
        const before = this.state.profiles.length;
        this.state.profiles = this.state.profiles.filter((x) => x.id !== Number(p.profileId));
        this.save();
        return { success: this.state.profiles.length < before };
      }

      case "Install.Locations.List":
        return { installLocations: this.state.locations.map((l) => this.locationSummary(l)) };
      case "Install.Locations.Add": {
        if (!p.path) throw internal("path must be set");
        const same = this.state.locations.find((l) => (p.id ? l.id === p.id : l.path === p.path));
        if (same) {
          if (same.path === p.path) return {};
          throw internal(`(${p.id}) exists but has path (${same.path}) - we were passed (${p.path})`);
        }
        let st;
        try { st = statSync(p.path); } catch { throw internal(`stat ${p.path}: no such file or directory`); }
        if (!st.isDirectory()) throw internal(`(${p.path}) is not a directory`);
        const loc = { id: p.id || randomUUID(), path: p.path };
        this.state.locations.push(loc);
        this.save();
        return { installLocation: this.locationSummary(loc) };
      }
      case "Install.Locations.Scan":
        return this.scan(notify, request);

      case "Fetch.ProfileOwnedKeys": {
        this.needProfile(p.profileId);
        const all = this.fx.ownedKeys.map((k) => ({ ...wire(k), game: this.game(k.gameId) }));
        return page(all, p.limit, p.cursor);
      }
      case "Fetch.ProfileCollections": {
        this.needCollectionsProfile(p.profileId, "/profile/collections");
        if (!this.fromCache("collections", p.fresh)) return { items: [], stale: true };
        const all = (this.fx.collections ?? []).map((c) => ({ ...wire(c), gamesCount: (c.gameIds ?? []).length }));
        for (const c of all) delete c.gameIds;
        return page(all, p.limit, p.cursor);
      }
      case "Fetch.Collection.Games": {
        const collection = (this.fx.collections ?? []).find((c) => c.id === Number(p.collectionId));
        this.needCollectionsProfile(p.profileId, `/collections/${p.collectionId}/collection-games`);
        if (!collection) throw apiError(404, `/collections/${p.collectionId}/collection-games`, ["invalid collection"]);
        if (!this.fromCache(`collection-${collection.id}`, p.fresh)) return { items: [], stale: true };
        const items = (collection.gameIds ?? [])
          .map((id, i) => ({ collectionId: collection.id, gameId: id, game: this.game(id), position: i + 1, blurb: "" }))
          .filter((item) => item.game);
        return page(items, p.limit, p.cursor);
      }
      case "Fetch.Caves": {
        let caves = this.state.caves.map((c) => ({ ...c }));
        const gameId = p.filters?.gameId;
        if (gameId) caves = caves.filter((c) => c.game?.id === Number(gameId));
        return page(caves, p.limit, p.cursor);
      }

      case "Install.GetUploads": {
        const game = this.game(p.gameId);
        if (!game) throw apiError(404, `/games/${p.gameId}/uploads`, ["invalid game"]);
        // A paid game without a download key: itch.io refuses its files.
        const keyed = this.fx.ownedKeys.some((k) => k.gameId === game.id);
        if ((game.minPrice ?? 0) > 0 && !keyed) throw apiError(403, `/games/${p.gameId}/uploads`, ["you must own this game"]);
        const uploads = wire(this.fx.uploads[String(game.id)] ?? []);
        const ok = (u) => Boolean(u.platforms?.[this.platform]);
        return { game, uploads: uploads.filter(ok), incompatibleUploads: uploads.filter((u) => !ok(u)) };
      }
      case "Install.Queue":
        return this.queue(p);
      case "Install.Perform":
        return this.perform(p, notify);
      case "Install.Cancel": {
        const job = this.running.get(p.id);
        if (job) job.cancelled = true;
        return { didCancel: Boolean(job) };
      }
      case "Uninstall.Perform": {
        const cave = this.cave(p.caveId);
        if (!cave) throw internal(`cave not found: ${p.caveId}`);
        const folder = cave.installInfo?.installFolder;
        if (folder) rmSync(folder, { recursive: true, force: true });
        this.state.caves = this.state.caves.filter((c) => c.id !== cave.id);
        this.save();
        return {};
      }

      case "CheckUpdate": {
        const updates = [];
        const warnings = [];
        for (const id of p.caveIds ?? []) {
          const cave = this.cave(id);
          if (!cave) { warnings.push(`Could not find cave ${id}`); continue; }
          const next = this.fx.updates?.[String(cave.game?.id)];
          if (!next) continue;
          const nextBuild = next.build?.id ?? 0;
          const haveBuild = cave.build?.id ?? 0;
          if (nextBuild === haveBuild && next.upload?.id === cave.upload?.id) continue;
          updates.push({
            caveId: cave.id,
            game: cave.game,
            direct: true,
            choices: [{ upload: wire(next.upload), build: wire(next.build), confidence: 1 }],
          });
        }
        return { updates, warnings };
      }

      case "Launch.GetTargets":
        return this.targets(p);

      default:
        throw new RpcError(CODE_METHOD_NOT_FOUND, `Method not found: ${method}`);
    }
  }

  /** Install.Locations.Scan: caves back from the receipts. */
  async scan(notify, request) {
    const found = [];
    for (const location of this.state.locations) {
      let entries;
      try { entries = readdirSync(location.path, { withFileTypes: true }); } catch { continue; }
      for (const entry of entries) {
        if (!entry.isDirectory() || entry.name === "downloads") continue;
        const folder = path.join(location.path, entry.name);
        const known = this.state.caves.some((c) => c.installInfo?.installLocation === location.id
          && path.basename(c.installInfo?.installFolder ?? "") === entry.name);
        if (known || !existsSync(path.join(folder, ".itch"))) continue;
        const receipt = readReceipt(folder);
        if (!receipt?.game?.id || !receipt.upload?.id) continue;
        const cave = {
          id: randomUUID(),
          game: receipt.game,
          upload: receipt.upload,
          build: receipt.build ?? null,
          stats: { installedAt: new Date().toISOString(), lastTouchedAt: null, secondsRun: 0 },
          installInfo: { installedSize: folderSize(folder), installLocation: location.id, installFolder: folder, pinned: false },
        };
        found.push(cave);
        notify("Install.Locations.Scan.Yield", { game: cave.game });
      }
    }
    let imported = 0;
    if (found.length > 0) {
      const answer = await request("Install.Locations.Scan.ConfirmImport", { numItems: found.length });
      if (answer?.confirm) {
        this.state.caves.push(...found);
        this.save();
        imported = found.length;
      }
    }
    return { numFoundItems: found.length, numImportedItems: imported };
  }

  queue(p) {
    if (!p.upload) throw internal("fake butler: pass an upload (GRID always does)");
    const reason = p.reason || "install";
    let cave = null;
    let location;
    let installFolder;
    let game = p.game ?? null;
    if (p.caveId) {
      cave = this.cave(p.caveId);
      if (!cave) throw internal(`cave not found: ${p.caveId}`);
      location = this.state.locations.find((l) => l.id === cave.installInfo.installLocation);
      installFolder = cave.installInfo.installFolder;
      game = game ?? cave.game;
    } else {
      location = this.state.locations.find((l) => l.id === p.installLocationId);
      if (!location) throw internal(`install location not found: ${p.installLocationId}`);
    }
    if (!game) game = this.game(p.upload.build?.gameId ?? 0) ?? this.gameOfUpload(p.upload.id);
    if (!game) throw internal("fake butler: unknown game for that upload");
    if (!location) throw internal("install location not found");
    installFolder = installFolder ?? path.join(location.path, slugOf(game));
    const id = randomUUID();
    const result = {
      id,
      reason,
      caveId: cave ? cave.id : randomUUID(),
      game,
      upload: p.upload,
      build: p.build ?? p.upload.build ?? null,
      installFolder,
      stagingFolder: path.join(location.path, "downloads", id),
      installLocationId: location.id,
    };
    writePrivate(path.join(result.stagingFolder, "fake-queue.json"), result);
    this.running.set(id, { cancelled: false });
    return result;
  }

  gameOfUpload(uploadId) {
    for (const [gameId, list] of Object.entries(this.fx.uploads)) {
      if (list.some((u) => u.id === uploadId)) return this.game(gameId);
    }
    return null;
  }

  async perform(p, notify) {
    const q = p.stagingFolder ? readJson(path.join(p.stagingFolder, "fake-queue.json"), null) : null;
    if (!q || q.id !== p.id) throw internal(`no queued install ${p.id} in ${p.stagingFolder}`);
    const job = this.running.get(q.id) ?? { cancelled: false };
    this.running.set(q.id, job);
    try {
      const total = q.upload.size || 1024;
      notify("TaskStarted", { reason: q.reason, type: "download", game: q.game, upload: q.upload, build: q.build, totalSize: total });
      for (let i = 1; i <= this.steps; i++) {
        await sleep(this.stepMs);
        if (job.cancelled) throw new RpcError(CODE_CANCELLED, "The operation was cancelled.");
        if (this.marker(".fake-perform-fail") && i * 2 > this.steps) {
          throw new RpcError(CODE_NETWORK, "There is no Internet connection");
        }
        const progress = i / this.steps;
        notify("Progress", { progress, eta: ((this.steps - i) * this.stepMs) / 1000, bps: Math.round(total / Math.max(this.steps, 1)) });
      }
      notify("TaskStarted", { reason: q.reason, type: "install", game: q.game, upload: q.upload, build: q.build, totalSize: total });
      const size = this.writeGame(q);
      const cave = {
        id: q.caveId,
        game: q.game,
        upload: q.upload,
        build: q.build,
        stats: { installedAt: new Date().toISOString(), lastTouchedAt: null, secondsRun: 0 },
        installInfo: { installedSize: size, installLocation: q.installLocationId, installFolder: q.installFolder, pinned: false },
      };
      this.state.caves = this.state.caves.filter((c) => c.id !== cave.id).concat(cave);
      this.save();
      rmSync(p.stagingFolder, { recursive: true, force: true });
      notify("TaskSucceeded", { type: "install", installResult: { game: q.game, upload: q.upload, build: q.build } });
      return { caveId: cave.id, events: [] };
    } finally {
      this.running.delete(q.id);
    }
  }

  /** Writes the fake game; returns its size in bytes. */
  writeGame(q) {
    const folder = q.installFolder;
    rmSync(folder, { recursive: true, force: true });
    mkdirSync(folder, { recursive: true });
    const files = [];
    const filename = q.upload.filename || "upload.bin";
    if (!ARCHIVE.test(filename)) {
      // hush's naked installer: the file as uploaded (a setup .exe here).
      files.push([filename, `MZ fake installer for ${q.game.title}\n`, 0o644]);
    } else {
      const slug = slugOf(q.game);
      const label = q.build?.userVersion || `upload ${q.upload.id}`;
      if (q.upload.platforms?.linux) {
        const gameLog = this.env.E2E_ITCH_GAME_LOG;
        const run = gameLog ? `printf '%s %s\\n' "$0" "$*" >> ${JSON.stringify(gameLog)}\nsleep 2\n` : "";
        files.push([`${slug}.x86_64`, `#!/bin/sh\necho "${q.game.title} ${label} (fake)"\n${run}`, 0o755]);
      } else {
        files.push([`${pascal(slug)}.exe`, `MZ fake game ${q.game.title} ${label}\n`, 0o644]);
      }
      files.push([path.join("data", "readme.txt"), `${q.game.title} ${label}\n`, 0o644]);
    }
    let size = 0;
    for (const [rel, text, mode] of files) {
      const file = path.join(folder, rel);
      mkdirSync(path.dirname(file), { recursive: true });
      writeFileSync(file, text, { mode });
      try { chmodSync(file, mode); } catch { /* not unix */ }
      size += Buffer.byteLength(text);
    }
    const receipt = { game: q.game, upload: q.upload, build: q.build ?? null, files: files.map(([rel]) => rel.split(path.sep).join("/")), installerName: ARCHIVE.test(filename) ? "archive" : "naked" };
    mkdirSync(path.join(folder, ".itch"), { recursive: true });
    writeFileSync(path.join(folder, RECEIPT), gzipSync(JSON.stringify(receipt)), { mode: 0o644 });
    return size;
  }

  targets(p) {
    const cave = this.cave(p.caveId);
    if (!cave) throw internal(`cave not found: ${p.caveId}`);
    const folder = cave.installInfo.installFolder;
    if (!existsSync(folder)) throw new RpcError(404, "Launch was unsuccessful because install folder disappeared");
    const targets = [];
    for (const rel of listFiles(folder, 2)) {
      const full = path.join(folder, rel);
      const lower = rel.toLowerCase();
      let flavor = null;
      if (lower.endsWith(".exe")) flavor = "windows";
      else if (lower.endsWith(".x86_64") || lower.endsWith(".sh")) flavor = "linux";
      if (!flavor) continue;
      // butler offers Windows targets on Linux only with wine on PATH; the
      // fake behaves as if it isn't.
      if (flavor === "windows" && this.platform !== "windows") continue;
      if (flavor === "linux" && this.platform !== "linux") continue;
      const st = statSync(full);
      targets.push({
        action: { name: cave.game?.title ?? rel, path: rel.split(path.sep).join("/") },
        host: { runtime: { platform: this.platform, is64: true } },
        strategy: {
          strategy: "native",
          fullTargetPath: full,
          candidate: { path: rel.split(path.sep).join("/"), mode: st.mode & 0o777, depth: rel.split(path.sep).length, flavor, arch: "amd64", size: st.size },
        },
      });
    }
    return { targets };
  }
}

/** Relative file paths under `dir`, `depth` levels deep, sorted. */
function listFiles(dir, depth, prefix = "") {
  const out = [];
  for (const entry of readdirSync(path.join(dir, prefix), { withFileTypes: true })) {
    const rel = path.join(prefix, entry.name);
    if (entry.isDirectory()) { if (depth > 1) out.push(...listFiles(dir, depth - 1, rel)); }
    else if (entry.isFile()) out.push(rel);
  }
  return out.sort();
}

/** The bytes of every file under `dir`. */
function folderSize(dir) {
  let n = 0;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) n += folderSize(full);
    else if (entry.isFile()) n += statSync(full).size;
  }
  return n;
}

/** butler's paging: the cursor is an offset string; nextCursor while more remain. */
function page(items, limit, cursor) {
  const n = Number(limit) > 0 ? Number(limit) : 5;
  const start = Number(cursor) > 0 ? Number(cursor) : 0;
  const result = { items: items.slice(start, start + n) };
  if (start + n < items.length) result.nextCursor = String(start + n);
  return result;
}

/** Serves one TCP connection: auth gate, line framing, concurrent requests. */
function serveConnection(socket, butler, secret, onShutdown) {
  let authenticated = false;
  let waiting = [];
  let buffer = "";
  const send = (obj) => { if (!socket.destroyed) socket.write(`${JSON.stringify(obj)}\n`); };
  const notify = (method, params) => send({ jsonrpc: "2.0", method, params });
  const reply = (id, result) => send({ jsonrpc: "2.0", id, result });
  // Requests to the client (ConfirmImport): butler numbers its own from 0.
  let nextOutId = 0;
  const outgoing = new Map();
  const request = (method, params) => new Promise((resolve, reject) => {
    const id = nextOutId++;
    outgoing.set(id, { resolve, reject });
    send({ jsonrpc: "2.0", id, method, params });
  });
  const fail = (id, err) => {
    const e = err instanceof RpcError ? err : internal(String(err?.message ?? err));
    const error = { code: e.code, message: e.message };
    if (e.data) error.data = e.data;
    send({ jsonrpc: "2.0", id, error });
  };

  const run = async (msg) => {
    try {
      const result = await butler.handle(msg.method, msg.params, notify, request);
      if (msg.id === undefined) return;
      reply(msg.id, result);
      if (msg.method === "Install.Perform") {
        // butler keeps logging after the result: a client must take a
        // notification that arrives after the response.
        notify("Log", { level: "info", message: "install finished, cleaning up" });
      }
      if (msg.method === "Meta.Shutdown") onShutdown();
    } catch (err) {
      if (msg.id !== undefined) fail(msg.id, err);
    }
  };

  const onMessage = (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (typeof msg.method !== "string") {
      // The client's answer to one of the fake's requests.
      const waiter = outgoing.get(msg.id);
      if (!waiter) return;
      outgoing.delete(msg.id);
      if (msg.error) waiter.reject(new RpcError(msg.error.code, msg.error.message));
      else waiter.resolve(msg.result);
      return;
    }
    if (msg.method === "Meta.Authenticate") {
      if (msg.params?.secret !== secret) return fail(msg.id, internal("Invalid secret"));
      authenticated = true;
      reply(msg.id, { ok: true });
      const queued = waiting;
      waiting = [];
      queued.forEach(run);
      return;
    }
    if (!authenticated) { waiting.push(msg); return; }
    run(msg);
  };

  socket.setEncoding("utf8");
  socket.on("data", (chunk) => {
    buffer += chunk;
    let nl;
    while ((nl = buffer.indexOf("\n")) >= 0) {
      const line = buffer.slice(0, nl).trim();
      buffer = buffer.slice(nl + 1);
      if (!line) continue;
      let msg;
      try { msg = JSON.parse(line); } catch {
        send({ jsonrpc: "2.0", id: null, error: { code: -32700, message: "Parse error" } });
        continue;
      }
      onMessage(msg);
    }
  });
  socket.on("error", () => {});
}

/** Appends a value GRID must never echo to E2E_BUTLER_SECRETS_FILE (a test aid). */
function recordSecret(env, kind, value) {
  if (!env.E2E_BUTLER_SECRETS_FILE) return;
  try { appendFileSync(env.E2E_BUTLER_SECRETS_FILE, `${JSON.stringify({ kind, value })}\n`); } catch { /* aid only */ }
}

function logLine(message) {
  process.stdout.write(`${JSON.stringify({ type: "log", level: "info", message, time: unix() })}\n`);
}

async function main(argv) {
  if (process.env.E2E_BUTLER_ARGV_FILE) {
    try { appendFileSync(process.env.E2E_BUTLER_ARGV_FILE, `${argv.join(" ")}\n`); } catch { /* aid only */ }
  }
  const { command, flags } = parseArgs(argv);
  if (flags.version || command === "version") {
    process.stdout.write(`butler ${VERSION}, built on fake\n`);
    return 0;
  }
  if (command !== "daemon") {
    process.stderr.write(`butler: error: expected command but got "${command ?? ""}"\n`);
    return 1;
  }
  if (!flags.json) {
    process.stderr.write("butler daemon: Error: butlerd: Missing --json\n");
    return 1;
  }
  if (!flags.dbpath || flags.dbpath === true) {
    process.stdout.write(`${JSON.stringify({ type: "error", message: "butlerd: Missing --dbpath", time: unix() })}\n`);
    return 1;
  }
  if (flags.transport && flags.transport !== "tcp") {
    process.stdout.write(`${JSON.stringify({ type: "error", message: `unsupported transport ${flags.transport}`, time: unix() })}\n`);
    return 1;
  }

  const butler = new Butler({ dbpath: path.resolve(flags.dbpath) });
  const secret = randomBytes(32).toString("hex");
  recordSecret(process.env, "rpc-secret", secret);
  const keepAlive = Boolean(flags["keep-alive"]);
  let connections = 0;
  const server = net.createServer();
  const exit = (code = 0) => {
    server.close();
    setTimeout(() => process.exit(code), 20);
  };
  server.on("connection", (socket) => {
    connections += 1;
    serveConnection(socket, butler, secret, () => socket.end(() => exit(0)));
    socket.on("close", () => {
      connections -= 1;
      if (!keepAlive && connections === 0) exit(0);
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();

  const destiny = Number(flags["destiny-pid"]);
  if (destiny > 0) {
    setInterval(() => {
      try { process.kill(destiny, 0); } catch (err) {
        if (err.code === "ESRCH") exit(0);
      }
    }, 300).unref();
  }

  logLine(`fake butler ${VERSION} listening (db ${path.basename(flags.dbpath)})`);
  process.stdout.write(
    `${JSON.stringify({ type: "butlerd/listen-notification", secret, tcp: { address: `127.0.0.1:${port}` }, time: unix() })}\n`,
  );
  process.on("SIGTERM", () => exit(0));
  process.on("SIGINT", () => exit(0));
  return null;
}

function isMainModule() {
  return process.argv[1] && import.meta.url === `file://${process.argv[1]}`;
}

if (isMainModule()) {
  const code = await main(process.argv.slice(2));
  if (code !== null) process.exit(code);
}

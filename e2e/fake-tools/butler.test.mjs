// node --test e2e/fake-tools/butler.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import net from "node:net";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  parseArgs, slugOf, CLIENT_ID, CODE_API, CODE_CANCELLED, CODE_METHOD_NOT_FOUND, CODE_NO_SUCH_PROFILE,
  FAKE_TOKEN, GOOD_CODE, REDIRECT_URI, readReceipt,
} from "./butler.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const tool = path.join(here, "butler.mjs");
const BASE = "http://127.0.0.1:4400";
const USER_ID = 9100001;
const LANTERN = 71001;
const MOSS = 71002;
const BRINE = 71003;

const fresh = () => mkdtempSync(path.join(tmpdir(), "fake-butler-"));
const db = (dir) => path.join(dir, "stores", "butler", "butler.db");
const daemonArgs = (dir, extra = []) => [
  "daemon", "--json", "--transport", "tcp", "--keep-alive", "--dbpath", db(dir),
  "--address", "https://itch.io", "--user-agent", "GRID/test", ...extra,
];
const env = (extra = {}) => ({
  ...process.env, FAKE_BUTLER_STEP_MS: "5", GRID_LAUNCHER_E2E_ITCH_BASE: `${BASE}/`, ...extra,
});

/** Starts the daemon; resolves once the listen line is read. */
function start(dir, { extra = [], extraEnv = {} } = {}) {
  const child = spawn(process.execPath, [tool, ...daemonArgs(dir, extra)], { env: env(extraEnv), stdio: ["ignore", "pipe", "pipe"] });
  const lines = [];
  let buf = "";
  const exited = new Promise((resolve) => child.on("exit", (code) => resolve(code)));
  const listening = new Promise((resolve, reject) => {
    child.stdout.setEncoding("utf8");
    child.stdout.on("data", (chunk) => {
      buf += chunk;
      let nl;
      while ((nl = buf.indexOf("\n")) >= 0) {
        const line = buf.slice(0, nl);
        buf = buf.slice(nl + 1);
        lines.push(line);
        const obj = JSON.parse(line);
        if (obj.type === "butlerd/listen-notification") resolve(obj);
      }
    });
    child.on("exit", () => reject(new Error(`exited before listening: ${lines.join("\n")}`)));
  });
  return listening.then((listen) => ({ child, lines, listen, exited }));
}

/** A line-delimited JSON-RPC client over TCP. */
async function connect(address) {
  const [host, port] = address.split(":");
  const socket = net.connect(Number(port), host);
  await new Promise((resolve, reject) => { socket.once("connect", resolve); socket.once("error", reject); });
  const pending = new Map();
  const notifications = [];
  const order = [];
  /** Server requests seen, and what to answer them (method → result; else -32601). */
  const requests = [];
  const answers = {};
  let nextId = 1;
  let buf = "";
  socket.setEncoding("utf8");
  socket.on("data", (chunk) => {
    buf += chunk;
    let nl;
    while ((nl = buf.indexOf("\n")) >= 0) {
      const msg = JSON.parse(buf.slice(0, nl));
      buf = buf.slice(nl + 1);
      if (msg.method && msg.id !== undefined && msg.id !== null) {
        requests.push(msg);
        order.push(`q:${msg.method}`);
        const answer = Object.hasOwn(answers, msg.method)
          ? { result: answers[msg.method] }
          : { error: { code: CODE_METHOD_NOT_FOUND, message: "not answered" } };
        socket.write(`${JSON.stringify({ jsonrpc: "2.0", id: msg.id, ...answer })}\n`);
        continue;
      }
      if (msg.method) { notifications.push(msg); order.push(`n:${msg.method}`); continue; }
      order.push(`r:${msg.id}`);
      const p = pending.get(msg.id);
      pending.delete(msg.id);
      p?.(msg);
    }
  });
  const raw = (method, params) => {
    const id = nextId++;
    socket.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    return { id, reply: new Promise((resolve) => pending.set(id, resolve)) };
  };
  const call = async (method, params) => {
    const msg = await raw(method, params).reply;
    if (msg.error) {
      const err = new Error(msg.error.message);
      Object.assign(err, msg.error);
      throw err;
    }
    return msg.result;
  };
  return { socket, call, raw, notifications, order, requests, answers, close: () => socket.destroy() };
}

/** Starts, connects, authenticates. */
async function session(dir, opts) {
  const d = await start(dir, opts);
  const c = await connect(d.listen.tcp.address);
  await c.call("Meta.Authenticate", { secret: d.listen.secret });
  return { ...d, c };
}

async function stop(s) {
  s.c?.close();
  s.child.kill("SIGTERM");
  await s.exited;
}

async function signedIn(dir) {
  const s = await session(dir);
  await s.c.call("Profile.LoginWithAPIKey", { apiKey: FAKE_TOKEN });
  const games = path.join(dir, "games");
  mkdirSync(games, { recursive: true });
  const { installLocation } = await s.c.call("Install.Locations.Add", { path: games });
  return { ...s, games, location: installLocation };
}

async function install(s, gameId, uploadIndex = 0) {
  const { uploads, incompatibleUploads, game } = await s.c.call("Install.GetUploads", { gameId, profileId: USER_ID });
  const upload = [...uploads, ...incompatibleUploads][uploadIndex];
  const q = await s.c.call("Install.Queue", {
    game, upload, build: upload.build ?? null, installLocationId: s.location.id, reason: "install", profileId: USER_ID,
  });
  await s.c.call("Install.Perform", { id: q.id, stagingFolder: q.stagingFolder });
  return q;
}

test("flags parse with values and switches", () => {
  const { command, flags } = parseArgs(["daemon", "--json", "--dbpath", "/x/butler.db", "--destiny-pid=42", "--keep-alive"]);
  assert.equal(command, "daemon");
  assert.deepEqual(flags, { json: true, dbpath: "/x/butler.db", "destiny-pid": "42", "keep-alive": true });
  assert.equal(slugOf({ id: 1, url: "https://dev.itch.io/frog-game" }), "frog-game");
});

test("it refuses to run without --json or --dbpath", () => {
  const dir = fresh();
  const noJson = spawnSync(process.execPath, [tool, "daemon", "--dbpath", db(dir)], { env: env(), encoding: "utf8" });
  assert.equal(noJson.status, 1);
  const noDb = spawnSync(process.execPath, [tool, "daemon", "--json"], { env: env(), encoding: "utf8" });
  assert.equal(noDb.status, 1);
  assert.equal(existsSync(db(dir)), false);
});

test("a log line, then the listen line; the secret is printed once", async () => {
  const dir = fresh();
  const d = await start(dir);
  try {
    assert.equal(JSON.parse(d.lines[0]).type, "log");
    const { listen } = d;
    assert.match(listen.secret, /^[0-9a-f]{64}$/);
    assert.match(listen.tcp.address, /^127\.0\.0\.1:\d+$/);
    assert.equal(typeof listen.time, "number");
    assert.equal(d.lines.filter((l) => l.includes(listen.secret)).length, 1);
    assert.equal(statSync(db(dir)).mode & 0o777, 0o600);
  } finally {
    d.child.kill("SIGTERM");
    await d.exited;
  }
});

test("requests wait for Meta.Authenticate; a wrong secret is refused", async () => {
  const dir = fresh();
  const d = await start(dir);
  const c = await connect(d.listen.tcp.address);
  try {
    const early = c.raw("Profile.List", {});
    let answered = false;
    early.reply.then(() => { answered = true; });
    await new Promise((r) => setTimeout(r, 150));
    assert.equal(answered, false, "answered before authentication");
    await assert.rejects(c.call("Meta.Authenticate", { secret: "nope" }), /Invalid secret/);
    assert.equal(answered, false);
    assert.deepEqual(await c.call("Meta.Authenticate", { secret: d.listen.secret }), { ok: true });
    assert.deepEqual((await early.reply).result, { profiles: [] });
  } finally {
    await stop({ ...d, c });
  }
});

test("login by API key: the fake key signs in, others are butler's API error; Forget signs out", async () => {
  const dir = fresh();
  const s = await session(dir);
  try {
    const bad = await s.c.call("Profile.LoginWithAPIKey", { apiKey: "not-the-key" }).catch((e) => e);
    assert.equal(bad.code, CODE_API);
    assert.equal(bad.data.apiError.statusCode, 403);
    const empty = await s.c.call("Profile.LoginWithAPIKey", { apiKey: "" }).catch((e) => e);
    assert.match(empty.message, /apiKey cannot be empty/);
    const { profile } = await s.c.call("Profile.LoginWithAPIKey", { apiKey: FAKE_TOKEN });
    assert.equal(profile.id, USER_ID);
    assert.equal(profile.user.username, "grid-tester");
    assert.equal(profile.apiKey, undefined, "the key never goes on the wire");
    const { profiles } = await s.c.call("Profile.List", {});
    assert.deepEqual(profiles.map((p) => p.id), [USER_ID]);
    assert.equal((await s.c.call("Profile.UseSavedLogin", { profileId: USER_ID })).profile.id, USER_ID);
    const missing = await s.c.call("Profile.UseSavedLogin", { profileId: 1 }).catch((e) => e);
    assert.equal(missing.code, CODE_NO_SUCH_PROFILE);
    assert.deepEqual(await s.c.call("Profile.Forget", { profileId: USER_ID }), { success: true });
    assert.deepEqual(await s.c.call("Profile.List", {}), { profiles: [] });
  } finally {
    await stop(s);
  }
});

test("login by OAuth code: only the mock's code with GRID's client and redirect", async () => {
  const dir = fresh();
  const s = await session(dir);
  const params = { code: GOOD_CODE, codeVerifier: "v".repeat(43), redirectUri: REDIRECT_URI, clientId: CLIENT_ID };
  try {
    for (const over of [{ code: "other" }, { clientId: "x" }, { redirectUri: "urn:ietf:wg:oauth:2.0:oob" }, { codeVerifier: "" }]) {
      const err = await s.c.call("Profile.LoginWithOAuthCode", { ...params, ...over }).catch((e) => e);
      assert.equal(err.code, CODE_API, JSON.stringify(over));
    }
    const res = await s.c.call("Profile.LoginWithOAuthCode", params);
    assert.equal(res.profile.user.displayName, "Grid Tester");
  } finally {
    await stop(s);
  }
});

test("state survives a restart; the saved-login marker makes the key fail", async () => {
  const dir = fresh();
  const first = await signedIn(dir);
  await stop(first);
  const again = await session(dir);
  try {
    assert.deepEqual((await again.c.call("Profile.List", {})).profiles.map((p) => p.id), [USER_ID]);
    const { installLocations } = await again.c.call("Install.Locations.List", {});
    assert.equal(installLocations[0].path, first.games);
    assert.deepEqual(await again.c.call("Install.Locations.Add", { path: first.games }), {}, "an existing path is a no-op");
    writeFileSync(path.join(path.dirname(db(dir)), ".fake-saved-login-fail"), "");
    const err = await again.c.call("Profile.UseSavedLogin", { profileId: USER_ID }).catch((e) => e);
    assert.equal(err.data.apiError.statusCode, 401);
  } finally {
    await stop(again);
  }
});

test("owned keys page with limit and cursor and carry their games", async () => {
  const dir = fresh();
  const s = await signedIn(dir);
  try {
    const seen = [];
    let cursor;
    let pages = 0;
    do {
      const res = await s.c.call("Fetch.ProfileOwnedKeys", { profileId: USER_ID, limit: 3, cursor, fresh: true });
      assert.ok(res.items.length <= 3);
      seen.push(...res.items);
      cursor = res.nextCursor;
      pages += 1;
    } while (cursor);
    assert.equal(pages, 3);
    assert.equal(seen.length, 7);
    assert.equal(seen.filter((k) => k.gameId === MOSS).length, 2, "a duplicate key");
    const html = seen.find((k) => k.game.type === "html");
    assert.ok(html);
    assert.ok(seen.some((k) => k.game.classification === "soundtrack"));
    assert.equal(seen[0].game.coverUrl, `${BASE}/covers/${LANTERN}.png`);
    assert.equal(seen[0].game._comment, undefined);
    const nobody = await s.c.call("Fetch.ProfileOwnedKeys", { profileId: 5, limit: 3 }).catch((e) => e);
    assert.equal(nobody.code, CODE_NO_SUCH_PROFILE);
  } finally {
    await stop(s);
  }
});

test("collections answer stale from the cache until a fresh call, page, and carry their games", async () => {
  const dir = fresh();
  const s = await signedIn(dir);
  try {
    assert.deepEqual(await s.c.call("Fetch.ProfileCollections", { profileId: USER_ID }), { items: [], stale: true });
    const first = await s.c.call("Fetch.ProfileCollections", { profileId: USER_ID, limit: 1, fresh: true });
    assert.deepEqual(first.items.map((c) => [c.id, c.title, c.gamesCount]), [[51001, "Cozy picks", 5]]);
    assert.equal(first.items[0].gameIds, undefined);
    const second = await s.c.call("Fetch.ProfileCollections", { profileId: USER_ID, limit: 1, cursor: first.nextCursor });
    assert.deepEqual(second.items.map((c) => c.id), [51002]);
    assert.equal(second.nextCursor, undefined);

    const stale = await s.c.call("Fetch.Collection.Games", { profileId: USER_ID, collectionId: 51001 });
    assert.equal(stale.stale, true);
    const games = await s.c.call("Fetch.Collection.Games", { profileId: USER_ID, collectionId: 51001, fresh: true, limit: 50 });
    assert.deepEqual(games.items.map((g) => [g.gameId, g.position]), [[71001, 1], [71011, 2], [71012, 3], [71013, 4], [71006, 5]]);
    assert.equal(games.items[2].game.minPrice, 499);
    assert.equal(games.items[1].game.minPrice, undefined, "a free game has no price");
    const missing = await s.c.call("Fetch.Collection.Games", { profileId: USER_ID, collectionId: 1, fresh: true }).catch((e) => e);
    assert.equal(missing.code, CODE_API);

    // A paid game without a key has no files; a free one does.
    const paid = await s.c.call("Install.GetUploads", { gameId: 71012, profileId: USER_ID }).catch((e) => e);
    assert.equal(paid.data.apiError.statusCode, 403);
    const free = await s.c.call("Install.GetUploads", { gameId: 71011, profileId: USER_ID });
    assert.deepEqual(free.uploads.map((u) => u.id), [81011]);
  } finally {
    await stop(s);
  }
});

test("collections refuse an OAuth login (no collection:view scope)", async () => {
  const dir = fresh();
  const s = await session(dir);
  try {
    await s.c.call("Profile.LoginWithOAuthCode", { code: GOOD_CODE, codeVerifier: "v".repeat(43), redirectUri: REDIRECT_URI, clientId: CLIENT_ID });
    const err = await s.c.call("Fetch.ProfileCollections", { profileId: USER_ID, fresh: true }).catch((e) => e);
    assert.equal(err.code, CODE_API);
    assert.deepEqual(err.data.apiError.messages, ["invalid scope"]);
  } finally {
    await stop(s);
  }
});

test("uploads split by platform: a Windows-only game is all incompatible on Linux", async () => {
  const dir = fresh();
  const s = await signedIn(dir);
  try {
    const lantern = await s.c.call("Install.GetUploads", { gameId: LANTERN, profileId: USER_ID });
    assert.equal(lantern.game.id, LANTERN);
    assert.deepEqual(lantern.uploads.map((u) => u.id), [81001]);
    assert.deepEqual(lantern.incompatibleUploads.map((u) => u.id), [81002]);
    const moss = await s.c.call("Install.GetUploads", { gameId: MOSS, profileId: USER_ID });
    assert.deepEqual(moss.uploads, []);
    assert.equal(moss.incompatibleUploads[0].filename, "moss-courier-win64.zip");
  } finally {
    await stop(s);
  }
});

test("queue and perform: notifications, then the result, then one more notification", async () => {
  const dir = fresh();
  const s = await signedIn(dir);
  try {
    const q = await install(s, LANTERN);
    assert.equal(q.installFolder, path.join(s.games, "lantern-drift"));
    assert.equal(q.stagingFolder, path.join(s.games, "downloads", q.id));
    assert.match(q.caveId, /^[0-9a-f-]{36}$/);
    await new Promise((r) => setTimeout(r, 50));
    const methods = s.c.notifications.map((n) => n.method);
    assert.equal(methods[0], "TaskStarted");
    assert.ok(methods.filter((m) => m === "Progress").length >= 3);
    assert.ok(methods.includes("TaskSucceeded"));
    const progress = s.c.notifications.filter((n) => n.method === "Progress").map((n) => n.params.progress);
    assert.equal(progress.at(-1), 1);
    const performReply = s.c.order.lastIndexOf(s.c.order.filter((o) => o.startsWith("r:")).at(-1));
    assert.ok(s.c.order.slice(performReply + 1).some((o) => o.startsWith("n:")), "a notification after the response");
    const exe = path.join(q.installFolder, "lantern-drift.x86_64");
    assert.equal(statSync(exe).mode & 0o111, 0o111);
    assert.match(readFileSync(exe, "utf8"), /^#!\/bin\/sh/);
    assert.equal(existsSync(q.stagingFolder), false);
    const caves = await s.c.call("Fetch.Caves", {});
    assert.deepEqual(caves.items.map((c) => c.id), [q.caveId]);
    assert.equal(caves.items[0].installInfo.installFolder, q.installFolder);
  } finally {
    await stop(s);
  }
});

test("a Windows zip installs a fake .exe; a setup .exe is copied unchanged", async () => {
  const dir = fresh();
  const s = await signedIn(dir);
  try {
    const moss = await install(s, MOSS);
    assert.ok(existsSync(path.join(moss.installFolder, "MossCourier.exe")));
    const brine = await install(s, BRINE);
    assert.ok(existsSync(path.join(brine.installFolder, "BrineKeeperSetup.exe")));
    assert.deepEqual((await s.c.call("Launch.GetTargets", { caveId: moss.caveId })).targets, [], "no wine");
  } finally {
    await stop(s);
  }
});

test("Launch.GetTargets gives a native target for the Linux build", async () => {
  const dir = fresh();
  const s = await signedIn(dir);
  try {
    const q = await install(s, LANTERN);
    const { targets } = await s.c.call("Launch.GetTargets", { caveId: q.caveId });
    assert.equal(targets.length, 1);
    assert.equal(targets[0].strategy.strategy, "native");
    assert.equal(targets[0].strategy.fullTargetPath, path.join(q.installFolder, "lantern-drift.x86_64"));
    assert.equal(targets[0].strategy.candidate.flavor, "linux");
  } finally {
    await stop(s);
  }
});

test("CheckUpdate reports the flagged game until the update is applied", async () => {
  const dir = fresh();
  const s = await signedIn(dir);
  try {
    const lantern = await install(s, LANTERN);
    const moss = await install(s, MOSS);
    const res = await s.c.call("CheckUpdate", { caveIds: [lantern.caveId, moss.caveId, "missing"] });
    assert.equal(res.updates.length, 1);
    const [update] = res.updates;
    assert.equal(update.caveId, lantern.caveId);
    assert.equal(update.choices[0].build.id, 91002);
    assert.equal(res.warnings.length, 1);
    const q = await s.c.call("Install.Queue", {
      caveId: lantern.caveId, reason: "update", upload: update.choices[0].upload, build: update.choices[0].build,
    });
    assert.equal(q.caveId, lantern.caveId);
    assert.equal(q.installFolder, lantern.installFolder);
    await s.c.call("Install.Perform", { id: q.id, stagingFolder: q.stagingFolder });
    assert.match(readFileSync(path.join(q.installFolder, "lantern-drift.x86_64"), "utf8"), /1\.3\.0/);
    assert.deepEqual((await s.c.call("CheckUpdate", { caveIds: [lantern.caveId] })).updates, []);
  } finally {
    await stop(s);
  }
});

test("Install.Cancel stops a running perform", async () => {
  const dir = fresh();
  const d = await start(dir, { extraEnv: { FAKE_BUTLER_STEP_MS: "100", FAKE_BUTLER_STEPS: "10" } });
  const c = await connect(d.listen.tcp.address);
  const s = { ...d, c };
  try {
    await c.call("Meta.Authenticate", { secret: d.listen.secret });
    await c.call("Profile.LoginWithAPIKey", { apiKey: FAKE_TOKEN });
    const games = path.join(dir, "games");
    mkdirSync(games, { recursive: true });
    const { installLocation } = await c.call("Install.Locations.Add", { path: games });
    const { uploads, game } = await c.call("Install.GetUploads", { gameId: LANTERN, profileId: USER_ID });
    const q = await c.call("Install.Queue", { game, upload: uploads[0], installLocationId: installLocation.id, reason: "install" });
    const perform = c.call("Install.Perform", { id: q.id, stagingFolder: q.stagingFolder }).catch((e) => e);
    await new Promise((r) => setTimeout(r, 250));
    assert.deepEqual(await c.call("Install.Cancel", { id: q.id }), { didCancel: true });
    const err = await perform;
    assert.equal(err.code, CODE_CANCELLED);
    assert.deepEqual((await c.call("Fetch.Caves", {})).items, []);
    assert.deepEqual(await c.call("Install.Cancel", { id: q.id }), { didCancel: false });
  } finally {
    await stop(s);
  }
});

test("Uninstall.Perform removes the folder and forgets the cave", async () => {
  const dir = fresh();
  const s = await signedIn(dir);
  try {
    const q = await install(s, LANTERN);
    assert.deepEqual(await s.c.call("Uninstall.Perform", { caveId: q.caveId }), {});
    assert.equal(existsSync(q.installFolder), false);
    assert.deepEqual((await s.c.call("Fetch.Caves", {})).items, []);
  } finally {
    await stop(s);
  }
});

test("installs write a receipt; Install.Locations.Scan rebuilds lost caves from it", async () => {
  const dir = fresh();
  const first = await signedIn(dir);
  let lantern;
  let brine;
  try {
    lantern = await install(first, LANTERN);
    brine = await install(first, BRINE);
    const receipt = readReceipt(lantern.installFolder);
    assert.equal(receipt.game.id, LANTERN);
    assert.equal(receipt.upload.id, lantern.upload.id);
    assert.ok(receipt.files.includes("lantern-drift.x86_64"));
    assert.equal(readReceipt(brine.installFolder).installerName, "naked");
  } finally {
    await stop(first);
  }
  // Disconnect deletes butler's folder, db included.
  rmSync(path.dirname(db(dir)), { recursive: true, force: true });
  // A receipt outside every install location is never read.
  const stray = path.join(dir, "elsewhere", "lantern-drift");
  mkdirSync(path.join(stray, ".itch"), { recursive: true });
  writeFileSync(path.join(stray, ".itch", "receipt.json.gz"), readFileSync(path.join(lantern.installFolder, ".itch", "receipt.json.gz")));

  const s = await signedIn(dir);
  try {
    assert.deepEqual((await s.c.call("Fetch.Caves", {})).items, []);
    // Unanswered, ConfirmImport fails the scan and nothing is imported.
    const refused = await s.c.call("Install.Locations.Scan", {}).catch((e) => e);
    assert.equal(refused.code, CODE_METHOD_NOT_FOUND);
    assert.deepEqual((await s.c.call("Fetch.Caves", {})).items, []);

    s.c.answers["Install.Locations.Scan.ConfirmImport"] = { confirm: true };
    s.c.notifications.length = 0;
    const res = await s.c.call("Install.Locations.Scan", {});
    assert.deepEqual(res, { numFoundItems: 2, numImportedItems: 2 });
    const confirm = s.c.requests.at(-1);
    assert.equal(confirm.method, "Install.Locations.Scan.ConfirmImport");
    assert.deepEqual(confirm.params, { numItems: 2 });
    const yields = s.c.notifications.filter((n) => n.method === "Install.Locations.Scan.Yield").map((n) => n.params.game.id);
    assert.deepEqual(yields.sort(), [LANTERN, BRINE].sort());

    const caves = (await s.c.call("Fetch.Caves", {})).items;
    assert.equal(caves.length, 2);
    const back = caves.find((c) => c.game.id === LANTERN);
    assert.notEqual(back.id, lantern.caveId, "a rebuilt cave has a new id");
    assert.equal(back.installInfo.installFolder, lantern.installFolder);
    assert.equal(back.installInfo.installLocation, s.location.id);
    assert.equal(back.upload.id, lantern.upload.id);
    // Updates work again on the rebuilt cave.
    const { updates } = await s.c.call("CheckUpdate", { caveIds: [back.id] });
    assert.equal(updates.length, 1);
    assert.equal(updates[0].caveId, back.id);

    // A second scan finds nothing new and asks nothing.
    const asked = s.c.requests.length;
    assert.deepEqual(await s.c.call("Install.Locations.Scan", {}), { numFoundItems: 0, numImportedItems: 0 });
    assert.equal(s.c.requests.length, asked);
  } finally {
    await stop(s);
  }
});

test("an unknown method is -32601", async () => {
  const dir = fresh();
  const s = await session(dir);
  try {
    const err = await s.c.call("Launch", { caveId: "x" }).catch((e) => e);
    assert.equal(err.code, CODE_METHOD_NOT_FOUND);
  } finally {
    await stop(s);
  }
});

test("Meta.Shutdown exits; so does a dead destiny pid", async () => {
  const dir = fresh();
  const s = await session(dir);
  assert.deepEqual(await s.c.call("Meta.Shutdown", {}), {});
  assert.equal(await s.exited, 0);

  const parent = spawn(process.execPath, ["-e", "setTimeout(() => {}, 60000)"]);
  const d = await start(fresh(), { extra: ["--destiny-pid", String(parent.pid)] });
  parent.kill("SIGKILL");
  const code = await Promise.race([d.exited, new Promise((r) => setTimeout(() => r("timeout"), 5000))]);
  if (code === "timeout") d.child.kill("SIGKILL");
  assert.equal(code, 0);
});

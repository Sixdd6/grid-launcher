// Mock RomM server for the Rust rewrite's E2E harness.
//
// Plain node:http, ESM, no npm dependencies. Mirrors the endpoints the Rust
// client calls (see grid-core/src/romm/mod.rs, covers.rs, library/mod.rs):
//   GET  /api/users/me
//   GET  /api/platforms
//   GET  /api/roms?platform_ids=&limit=&offset=&with_char_index=&with_filter_values=
//        [&order_by=created_at|first_release_date&order_dir=asc|desc]
//        [&collection_id=<id>|&smart_collection_id=<id>]
//   GET  /api/collections, /api/collections/smart, /api/collections/virtual
//        (from the optional `collections.json`; see loadCollectionFixtures)
//   GET  /api/roms/:id
//   GET  /api/roms/:id/content/:file_name?file_ids=[&e2e_throttle=<ms-per-chunk>]
//   GET  /assets/romm/resources/roms/:id/cover/(small|large).png
//   GET  /assets/romm/resources/roms/:id/screenshots/:n.png
//   GET  /assets/romm/resources/roms/:platform/:id/badges/:badge.png
//
// RetroAchievements on the RomM account (grid-core/src/romm/achievements.rs),
// used by the `library` stage group's Achievements tab case. `/api/users/me`
// carries `ra_username` and an `ra_progression` for rom 101's `ra_id`:
//   PUT  /api/users/:id               (form-urlencoded; a non-empty
//                                       `ra_username` replaces the mock's,
//                                       an empty one is ignored like RomM)
//   POST /api/users/:id/ra/refresh    (202 {} — RomM 5.5 queues a job)
//
// Server firmware (grid-core/src/romm/mod.rs's `firmware`/`firmware_bytes`,
// used by the `firmware` stage group), served from an optional
// `firmware.json` fixture:
//   GET  /api/firmware?platform_id=<id>      ([{id, file_name}])
//   GET  /api/firmware/:id/content/:file_name (bytes)
//
// `GET/POST /__e2e__/offline` (outside `/api/`, no auth, not logged), used
// by the `images` stage group: POST { offline: true|false } sets whether
// every /api/ or /assets/ request gets its socket destroyed rather than
// answered (an unreachable server, from the client's point of view); GET
// reads the current value.
//
// `GET/POST /__e2e__/revoke` (same rules), used by the `connect-restore`
// stage group: POST { revoked: true|false } sets whether every /api/
// request answers 401 even with the fixture token (a token revoked on the
// server); GET reads the current value.
//
// Cloud save/state sync (grid-core/src/romm/cloud.rs), used by the
// `cloud-saves` stage group:
//   GET  /api/saves?rom_id=            (canned records, from saves.json)
//   GET  /api/saves/:id/content        (raw bytes for one canned record)
//   POST /api/saves                    (multipart upload — captured, the
//                                        full query included, so a spec
//                                        can read autocleanup params)
//   POST /api/saves/delete             ({"saves": [id, ...]})
//   A saves.json record with `"e2e_sync_channel": true` (mock-only, never
//   sent) acts like a RomM 5.5 save a sync channel holds: a delete batch
//   that names it, or an upload that would replace it (same rom, file name
//   and emulator), answers 409 with RomM's detail and changes nothing.
//   GET  /api/states?rom_id=           (always [] — no group needs seeded
//                                        state records; states are queried
//                                        as a side effect of the save-type
//                                        auto-restore/auto-upload flows)
//
// Play activity (grid-core/src/romm/play_sessions.rs), used by the
// `launch` stage group:
//   POST /api/play-sessions            ({"sessions": [...]} — 201 with one
//                                        result per entry: "created", or
//                                        "duplicate" for an exact repeat)
// `GET /__e2e__/play-sessions` (outside `/api/`, no auth, not logged)
// returns every session the mock has stored, each with its id, so a spec
// can assert on what reached the "server".
//
// `POST /__e2e__/hide-files` (outside `/api/`, no auth, not logged), used by
// the `gog-romm-installer` group's DLC spec: POST { rom_id, category, hidden }
// leaves that rom's files of that category out of its detail while hidden
// (DLC files the server didn't hold yet when the game was installed).
//
// `GET /__e2e__/requests` (outside `/api/`, no auth) returns the live
// request log as JSON so a spec can assert on what the mock received
// (query params, parsed multipart parts, JSON bodies) WHILE the mock is
// still running — the mock is a separate process from the wdio spec
// (scripts/e2e.sh's run_group_attempt), so the in-memory `requestLog`
// array plumbed through `startMockRomm`'s return value is only reachable
// by mock-romm/server.test.mjs's in-process tests, not by an E2E spec.
//
// The content endpoint's `e2e_throttle` query param (or the `defaultThrottleMs`
// / `--throttle-ms` server-wide default, used by e2e.sh for the `downloads`
// stage group) makes it stream the response in fixed-size chunks with a delay
// between each, instead of writing the whole buffer at once — this is what
// gives the downloads E2E spec a real, cancellable in-flight download.
//
// Usage as a library:
//   import { startMockRomm } from "./server.mjs";
//   const handle = await startMockRomm({ port: 0, fixturesDir, defaultThrottleMs: 0 });
//   // handle.port, handle.url, handle.requestLog, await handle.close()
//
// Standalone:
//   node server.mjs --port 8931 [--throttle-ms 100] [--fixtures-dir ../fixtures-x]
//                   [--cover-delay-ms 40]
//
// `--cover-delay-ms` (`coverDelayMs`) holds every cover response that long
// before answering, like a remote RomM: the `large-platform` group needs
// cover downloads that take real time, or a queue that serves the wrong
// cards first would still look instant against a local mock.
//
// `--fixtures-dir` exposes the library API's existing `fixturesDir` option on
// the command line (relative paths resolve against the process's working
// directory, which e2e.sh sets to e2e). The `emulator-catalog` stage
// group uses it for a fixture set with a "Sony PlayStation 2" platform, so
// the shared fixtures — and every assertion the other groups make about
// them — stay exactly as they are.

import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { readFile, writeFile } from "node:fs/promises";

import { buildStfs, buildZip } from "./archives.mjs";
import {
  buildLinuxDlcSh,
  buildLinuxSh,
  buildUnrecognisedExe,
  EMBER_PASS,
  HERON_GATE,
  KESTREL_REACH,
  LANTERN_ROW,
  NIGHT_MARKET,
  TIDE_LINES,
} from "../fake-tools/gog-installers.mjs";
import { PCSX2_APPIMAGE_BYTES, PCSX2_ASSET_NAME } from "./mock-forge.mjs";

export const FAKE_TOKEN = "FAKE-E2E-TOKEN-not-real";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DEFAULT_FIXTURES_DIR = path.join(__dirname, "../fixtures");

// --- deterministic dummy content --------------------------------------------

function dummyBytes(length, seed) {
  const buf = Buffer.alloc(length);
  for (let i = 0; i < length; i++) {
    buf[i] = (seed + i * 7) & 0xff;
  }
  return buf;
}

// 1x1 transparent PNG.
const PNG_1X1_BASE64 =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

/**
 * Content size of the "Big Arcade Game" fixture (rom 301): large enough that
 * throttled streaming (see THROTTLE_CHUNK_BYTES below) takes a comfortable,
 * multi-chunk amount of wall-clock time — long enough for the downloads E2E
 * spec to observe an in-flight download and cancel it before it completes.
 *
 * Sized at ~2MB (rather than the ~300KB this used to be) because the window
 * has to outlast a full second `install()` round-trip through the five-view
 * shell — nav click, view-displayed wait, card click, details-panel wait,
 * install click, close click, details-panel-gone wait, nav-downloads click,
 * downloads-view wait — which measured 1.3–1.7s end to end on a slow
 * WebKitGTK host even though no single step is slow on its own. At the old
 * 300KB size (~1.4s of effective throttle) that round-trip alone could race
 * the transfer to completion before the spec ever observed "Queued".
 */
const BIG_CONTENT_BYTES = 2 * 1024 * 1024;

/**
 * The PS3 title id every PS3 fixture carries, both as a directory name and
 * inside the `PARAM.SFO` bytes (grid-core's `detect_game_id_from_sfo` scans
 * the raw file for a game-id-shaped run, so the plain ASCII id is enough).
 */
const PS3_GAME_ID = "BLUS30336";
/** The PS4 title id the base and update archives share. */
const PS4_TITLE_ID = "CUSA12345";
/** The Xbox 360 title id and content type the STFS update package declares. */
const X360_TITLE_ID = 0x415608c3;
const X360_CONTENT_TYPE = 0x000b0000;

function buildContentFixtures() {
  const zipBytes = buildZip([{ name: "game.sfc", data: dummyBytes(320, 0xa5) }]);
  const bigZipBytes = buildZip([
    { name: "big.bin", data: dummyBytes(BIG_CONTENT_BYTES, 0x7e) },
  ]);
  const m3uBytes = Buffer.from("disc1.bin\ndisc2.bin\n", "utf8");
  const disc1Bytes = dummyBytes(256, 0x11);
  const disc2Bytes = dummyBytes(272, 0x22);
  const pngBytes = Buffer.from(PNG_1X1_BASE64, "base64");

  // PlayStation 3 (`ps3-install` group): the `<GAMEID>/PS3_GAME/…` shape
  // grid-core's `specials::ps3::classify` routes into `dev_hdd0/game/`.
  const ps3ZipBytes = buildZip([
    {
      name: `${PS3_GAME_ID}/PS3_GAME/USRDIR/EBOOT.BIN`,
      data: Buffer.from("E2E-EBOOT", "utf8"),
    },
    {
      name: `${PS3_GAME_ID}/PS3_GAME/PARAM.SFO`,
      data: Buffer.from(PS3_GAME_ID, "utf8"),
    },
  ]);

  // PlayStation 4 (`content` group): the base carries the title-id tree
  // `specials::ps4` detects; the update merges one new file into it and
  // rewrites `eboot.bin` so a "the update really landed" assertion has both
  // a new file and a changed one to look at.
  const ps4BaseZipBytes = buildZip([
    { name: `${PS4_TITLE_ID}/eboot.bin`, data: Buffer.from("EBOOT-BASE", "utf8") },
    {
      name: `${PS4_TITLE_ID}/sce_sys/param.sfo`,
      data: Buffer.from(PS4_TITLE_ID, "utf8"),
    },
  ]);
  const ps4UpdateZipBytes = buildZip([
    { name: `${PS4_TITLE_ID}/eboot.bin`, data: Buffer.from("EBOOT-UPDATED", "utf8") },
    { name: `${PS4_TITLE_ID}/patch.txt`, data: Buffer.from("PATCHED", "utf8") },
  ]);

  // Xbox 360 (`content` group): a plain base archive, and an update archive
  // holding ONE STFS package, which `specials::xenia` copies to
  // `<content root>/0000000000000000/<TitleID>/<ContentType>/tu00000001`.
  const x360ZipBytes = buildZip([
    { name: "default.xex", data: Buffer.from("XEX", "utf8") },
  ]);
  const x360UpdateZipBytes = buildZip([
    { name: "tu00000001", data: buildStfs("LIVE", X360_TITLE_ID, X360_CONTENT_TYPE) },
  ]);

  // Windows / native (`native` group). `mygame.exe` is a real `#!/bin/sh`
  // script, not a stub byte string: the native launch spawns it (through
  // the `wine` stub) and its argv is what the spec asserts on. `readme.txt`
  // is there so `executable_candidates` has something to filter out.
  const nativeZipBytes = buildZip([
    {
      name: "MyGame/mygame.exe",
      data: Buffer.from("#!/bin/sh\nexit 0\n", "utf8"),
    },
    { name: "readme.txt", data: Buffer.from("read me first\n", "utf8") },
  ]);
  // Linux / native (`native` group). A Linux-PLATFORM game is native too
  // (user ruling 2026-09-08) but takes no compat tool at all, so the app
  // spawns this script itself — the install's own `make_executable` on the
  // selected launch file (library/mod.rs) is what makes that possible, since
  // this writer stores no Unix mode. It sleeps so the session stays alive
  // long enough for the spec to see the playing state and press Stop.
  const linuxZipBytes = buildZip([
    { name: "TuxGame/tuxgame.sh", data: Buffer.from("#!/bin/sh\nsleep 30\n", "utf8") },
  ]);
  // Linux / native (`native` group, rom 705): TWO launchable scripts. The
  // automatic ranking alone picks `sidegame.sh` (exact title match); the
  // rom's game.json `launch` section names `launch.sh`, so only the sidecar
  // can make `launch.sh` run. `launch.sh` writes its working directory,
  // its own path and its argv one per line to `launch-argv.log` beside
  // itself, then sleeps so the session stays alive for Stop. `sidegame.sh`
  // writes nothing: a log proves launch.sh ran.
  const sideGameZipBytes = buildZip([
    {
      name: "SideGame/launch.sh",
      data: Buffer.from(
        '#!/bin/sh\n{ pwd; printf \'%s\\n\' "$0" "$@"; } > "$(dirname "$0")/launch-argv.log"\nsleep 30\n',
        "utf8",
      ),
    },
    { name: "SideGame/sidegame.sh", data: Buffer.from("#!/bin/sh\nsleep 30\n", "utf8") },
  ]);
  const gameJsonBytes = Buffer.from(
    JSON.stringify({ version: "1.0", year: 2004, tags: ["indie"] }),
    "utf8",
  );

  // PlayStation 1 (`firmware` group): the smallest possible installable
  // game — the install only exists to fire the per-game firmware pass.
  const ps1ZipBytes = buildZip([{ name: "game.bin", data: dummyBytes(256, 0x33) }]);

  // A server "Emulators"-platform package (`server-emulator` group): the
  // mock forge's PCSX2 AppImage stub, zipped under a folder. Its name
  // matches PCSX2's catalog match_tokens, so the app registers it as the
  // PCSX2 profile. This writer stores no Unix mode: the install's own
  // `make_executable` is what makes the AppImage runnable.
  const serverEmulatorZipBytes = buildZip([
    { name: `PCSX2/${PCSX2_ASSET_NAME}`, data: PCSX2_APPIMAGE_BYTES },
    { name: "PCSX2/readme.txt", data: Buffer.from("server package\n", "utf8") },
  ]);

  // RomM archives that hold a GOG offline installer (the gog stages,
  // fixtures-gog): a Linux `.sh`, and an `.exe` with no GOG game info.
  const gogShZipBytes = buildZip([{ name: "wren_hollow_1_0_3_12345.sh", data: buildLinuxSh() }]);
  const gogBadZipBytes = buildZip([{ name: "setup_iron_lullaby.exe", data: buildUnrecognisedExe() }]);
  // RomM games with a GOG installer and their own DLC files (category
  // `dlc`), each DLC file a zipped GOG Linux DLC installer
  // (gog-romm-installer group, gog-romm-dlc.spec.ts).
  const shZip = (file, bytes) => buildZip([{ name: file, data: bytes }]);
  const gogDlcBytes = {
    "kestrel_reach_gog.zip": shZip("kestrel_reach_1_2.sh", buildLinuxSh(KESTREL_REACH)),
    "ember pass.zip": shZip("kestrel_reach_ember_pass_1_0.sh", buildLinuxDlcSh(EMBER_PASS)),
    "tide lines.zip": shZip("kestrel_reach_tide_lines_1_0.sh", buildLinuxDlcSh(TIDE_LINES)),
    "heron_gate_gog.zip": shZip("heron_gate_0_9.sh", buildLinuxSh(HERON_GATE)),
    "night market.zip": shZip("heron_gate_night_market_1_0.sh", buildLinuxDlcSh(NIGHT_MARKET)),
    "lantern row.zip": shZip("heron_gate_lantern_row_1_0.sh", buildLinuxDlcSh(LANTERN_ROW)),
  };

  return {
    gogShZipBytes,
    gogBadZipBytes,
    gogDlcBytes,
    zipBytes,
    bigZipBytes,
    m3uBytes,
    disc1Bytes,
    disc2Bytes,
    pngBytes,
    ps3ZipBytes,
    ps4BaseZipBytes,
    ps4UpdateZipBytes,
    x360ZipBytes,
    x360UpdateZipBytes,
    nativeZipBytes,
    linuxZipBytes,
    sideGameZipBytes,
    gameJsonBytes,
    ps1ZipBytes,
    serverEmulatorZipBytes,
  };
}

/**
 * Picks the content buffer for one RomFile entry, by name. Names are the
 * contract between a fixture set's `rom-details.json` and the builders
 * above: a fixture that wants the PS3 tree names its file `game.zip`, one
 * that wants the Windows payload names it `mygame.zip`, and so on. Anything
 * unrecognized still gets a plausible archive (`.zip`) or 64 dummy bytes, so
 * a fixture set can carry filler files without teaching this function about
 * them.
 */
function contentForFile(fileName, content) {
  const lower = fileName.toLowerCase();
  if (fileName === "disc1.bin") return content.disc1Bytes;
  if (lower === "wren_hollow_gog.zip") return content.gogShZipBytes;
  if (lower === "iron_lullaby_gog.zip") return content.gogBadZipBytes;
  if (content.gogDlcBytes[lower]) return content.gogDlcBytes[lower];
  if (fileName === "disc2.bin") return content.disc2Bytes;
  if (lower.endsWith(".m3u")) return content.m3uBytes;
  if (lower === "big arcade game.zip") return content.bigZipBytes;
  if (lower === "big.zip") return content.bigZipBytes;
  if (lower === "game.json") return content.gameJsonBytes;
  if (lower === "game.zip") return content.ps3ZipBytes;
  if (lower === "ps4-base.zip") return content.ps4BaseZipBytes;
  if (lower === "ps4-update.zip") return content.ps4UpdateZipBytes;
  if (lower === "x360.zip") return content.x360ZipBytes;
  if (lower === "x360-update.zip") return content.x360UpdateZipBytes;
  if (lower === "mygame.zip") return content.nativeZipBytes;
  if (lower === "tuxgame.zip") return content.linuxZipBytes;
  if (lower === "sidegame.zip") return content.sideGameZipBytes;
  // The `updates` group's native update archive: the same Windows payload,
  // under the version-tagged name that makes it NEWER than the seeded
  // install (`mygame (v1.0.0).zip`). It has to carry `MyGame/mygame.exe`,
  // not the generic `game.sfc` zip, or the merge would leave the installed
  // executable untouched and prove nothing.
  if (lower === "mygame (v1.1.0).zip") return content.nativeZipBytes;
  if (lower === "ps1.zip") return content.ps1ZipBytes;
  if (lower === "pcsx2-server.zip") return content.serverEmulatorZipBytes;
  // Server PCSX2 builds named to docs/server-emulator-packages.md
  // (`PCSX2 (v2.0.2) (arch-linux).zip`): every version and system gets the
  // same stub; which file was fetched shows in the request log.
  if (lower.startsWith("pcsx2 (v") && lower.endsWith(".zip")) return content.serverEmulatorZipBytes;
  if (lower.endsWith(".zip")) return content.zipBytes;
  return dummyBytes(64, 0x00);
}

/**
 * The bytes `GET /api/firmware/:id/content/:file_name` serves for a
 * `firmware.json` record's `content_key`. Deterministic, and shaped just
 * enough that a spec can tell one apart from the other on disk:
 *
 * - `"bios"` — 512 dummy bytes, the size of a console BIOS image as far as
 *   anything in this harness cares.
 * - `"pup"`  — 1024 bytes opening with the ASCII `SCEUF` magic a real
 *   `PS3UPDAT.PUP` starts with.
 *
 * An unknown key falls back to 256 dummy bytes rather than throwing: a
 * fixture typo should show up as a failed assertion in the spec, not as a
 * 500 from the mock.
 */
export function firmwareBytesFor(contentKey) {
  switch (contentKey) {
    case "bios":
      return dummyBytes(512, 0x4b);
    case "pup": {
      const magic = Buffer.from("SCEUF", "ascii");
      return Buffer.concat([magic, dummyBytes(1024 - magic.length, 0x5e)]);
    }
    default:
      return dummyBytes(256, 0x00);
  }
}

// --- fixture loading ---------------------------------------------------------

/**
 * `saves.json` is optional — only `fixtures-cloud-saves/` has one. Each key
 * is a rom id (string); each value is an array of canned save records with
 * an extra `content` field (plain utf8 text) holding the bytes
 * `GET /api/saves/:id/content` serves for that record. `content` is
 * stripped from the record before it is ever sent to a client — the real
 * `GET /api/saves?rom_id=` response never inlines file bytes. A
 * mock-only `e2e_sync_channel: true` marks a record a RomM 5.5 sync channel
 * holds; it is stripped the same way.
 */
async function loadSaveFixtures(fixturesDir) {
  try {
    const raw = await readFile(path.join(fixturesDir, "saves.json"), "utf8");
    return JSON.parse(raw);
  } catch {
    return {};
  }
}

/**
 * `firmware.json` is optional — only `fixtures-firmware/` has one. Each key
 * is a platform id (string); each value is an array of firmware records
 * `{id, file_name, content_key}`. `content_key` never reaches a client: it
 * only picks which [`firmwareBytesFor`] buffer
 * `GET /api/firmware/:id/content/:file_name` serves, mirroring how
 * `saves.json`'s `content` field is stripped before its records go out.
 */
async function loadFirmwareFixtures(fixturesDir) {
  try {
    const raw = await readFile(path.join(fixturesDir, "firmware.json"), "utf8");
    return JSON.parse(raw);
  } catch {
    return {};
  }
}

/**
 * `collections.json` is optional — only the shared `fixtures/` has one:
 * `{handmade: [...], smart: [...], virtual: [...]}`, each record RomM's
 * `CollectionSchema` / `SmartCollectionSchema` / `VirtualCollectionSchema`
 * less the derived fields: `rom_count`, `path_covers_small` and
 * `path_covers_large` are filled in from `rom_ids` and the roms' covers
 * (`withCollectionCovers`), and `is_smart` / `is_virtual` from the list.
 */
async function loadCollectionFixtures(fixturesDir) {
  try {
    const raw = await readFile(path.join(fixturesDir, "collections.json"), "utf8");
    const parsed = JSON.parse(raw);
    return {
      handmade: parsed.handmade ?? [],
      smart: parsed.smart ?? [],
      virtual: parsed.virtual ?? [],
    };
  } catch {
    return { handmade: [], smart: [], virtual: [] };
  }
}

/** A collection record as RomM sends it: `rom_count` and the first four
 *  games' covers derived from `rom_ids`, like RomM's own mosaic source. */
export function withCollectionCovers(record, romsByPlatform, flags) {
  const byId = new Map(Object.values(romsByPlatform).flat().map((rom) => [rom.id, rom]));
  const roms = (record.rom_ids ?? []).map((id) => byId.get(id)).filter(Boolean);
  const covers = (key) =>
    roms
      .map((rom) => rom[key])
      .filter((p) => typeof p === "string" && p !== "")
      .slice(0, 4);
  return {
    path_cover_small: null,
    path_cover_large: null,
    created_at: "2026-11-01T00:00:00+00:00",
    updated_at: "2026-11-01T00:00:00+00:00",
    ...record,
    ...flags,
    rom_count: (record.rom_ids ?? []).length,
    path_covers_small: covers("path_cover_small"),
    path_covers_large: covers("path_cover_large"),
  };
}

// `roms.json` may give a platform `{"e2e_synthetic": <count>}` instead of a
// list: a mock-only directive that generates that many plain ROM summaries
// (ids from 10001, each with its own cover paths). The `large-platform`
// stage group uses it for a 2500-game platform without a 2500-entry fixture.
export function expandSyntheticRoms(romsByPlatform, platforms) {
  const out = {};
  for (const [platformId, value] of Object.entries(romsByPlatform)) {
    if (Array.isArray(value) || typeof value?.e2e_synthetic !== "number") {
      out[platformId] = value;
      continue;
    }
    const platform = platforms.find((p) => String(p.id) === platformId);
    const displayName = platform?.display_name ?? "";
    out[platformId] = Array.from({ length: value.e2e_synthetic }, (_, i) => {
      const id = 10001 + i;
      const name = `Synthetic Game ${String(i + 1).padStart(4, "0")}`;
      return {
        id,
        name,
        fs_name_no_ext: name,
        platform_id: Number(platformId),
        platform_display_name: displayName,
        metadatum: { rom_id: id, genres: [] },
        path_cover_small: `/assets/romm/resources/roms/${id}/cover/small.png`,
        path_cover_large: `/assets/romm/resources/roms/${id}/cover/large.png`,
      };
    });
  }
  return out;
}

const DAY_MS = 86_400_000;

// Mock-only date directives on a ROM summary, so Server › Discover's
// "released in the last six months" and "Added 3 days ago" stay true
// whatever day the suite runs: `e2e_released_days_ago` sets
// `metadatum.first_release_date` (milliseconds, as RomM sends it; negative
// is a future release) and `e2e_added_days_ago` sets `created_at` (ISO 8601
// with an offset, as RomM sends it). Both directives are removed.
export function applyRelativeDates(romsByPlatform, now = Date.now()) {
  for (const roms of Object.values(romsByPlatform)) {
    for (const rom of roms) {
      if (rom.e2e_released_days_ago !== undefined) {
        const released = now - Number(rom.e2e_released_days_ago) * DAY_MS;
        rom.metadatum = { ...(rom.metadatum ?? {}), first_release_date: released };
        delete rom.e2e_released_days_ago;
      }
      if (rom.e2e_added_days_ago !== undefined) {
        const added = new Date(now - Number(rom.e2e_added_days_ago) * DAY_MS);
        rom.created_at = added.toISOString().replace(/\.\d{3}Z$/, "+00:00");
        delete rom.e2e_added_days_ago;
      }
    }
  }
  return romsByPlatform;
}

// `order_by` for the two fields Discover asks for, like RomM: a value it
// does not know leaves the default order (RomM 5.4.1 ignores it silently).
// A ROM without the field sorts last either way.
export function orderRoms(pool, orderBy, orderDir) {
  const keyOf = {
    created_at: (rom) => (rom.created_at ? Date.parse(rom.created_at) : null),
    first_release_date: (rom) => rom.metadatum?.first_release_date ?? null,
  }[orderBy];
  if (!keyOf) return pool;
  const sign = orderDir === "desc" ? -1 : 1;
  return [...pool].sort((a, b) => {
    const ka = keyOf(a);
    const kb = keyOf(b);
    if (ka === null && kb === null) return 0;
    if (ka === null) return 1;
    if (kb === null) return -1;
    return sign * (ka - kb);
  });
}

async function loadFixtures(fixturesDir) {
  const [platforms, romsByPlatformRaw, romDetails, savesByRom, firmwareByPlatformRaw, collections] =
    await Promise.all([
      readFile(path.join(fixturesDir, "platforms.json"), "utf8").then(JSON.parse),
      readFile(path.join(fixturesDir, "roms.json"), "utf8").then(JSON.parse),
      readFile(path.join(fixturesDir, "rom-details.json"), "utf8").then(JSON.parse),
      loadSaveFixtures(fixturesDir),
      loadFirmwareFixtures(fixturesDir),
      loadCollectionFixtures(fixturesDir),
    ]);
  const romsByPlatform = applyRelativeDates(expandSyntheticRoms(romsByPlatformRaw, platforms));

  const saveContentById = new Map();
  const saveRecordsByRom = {};
  const syncChannelSaveIds = new Set();
  for (const [romId, records] of Object.entries(savesByRom)) {
    saveRecordsByRom[romId] = records.map((record) => {
      const { content, e2e_sync_channel: syncChannel, ...rest } = record;
      if (content !== undefined) {
        saveContentById.set(String(record.id), Buffer.from(content, "utf8"));
      }
      if (syncChannel === true) syncChannelSaveIds.add(String(record.id));
      return rest;
    });
  }

  const firmwareByPlatform = {};
  const firmwareBytesById = new Map();
  for (const [platformId, records] of Object.entries(firmwareByPlatformRaw)) {
    firmwareByPlatform[platformId] = records.map((record) => {
      const { content_key: contentKey, ...rest } = record;
      firmwareBytesById.set(String(record.id), firmwareBytesFor(contentKey));
      return rest;
    });
  }

  const content = buildContentFixtures();

  // Patch each file's declared size (and the rom's total) to match the bytes
  // actually served, so a client that checks Content-Length or an
  // already-downloaded file's size against the fixture never sees a mismatch.
  //
  // `e2e_throttle` on a fixture file entry is a mock-only directive, not part
  // of RomM's `RomFileSchema`: it names the per-chunk delay this ONE file's
  // content is streamed with, and is stripped from the detail before any
  // client sees it. That is how a single group can hold both instant
  // fixtures and one deliberately slow download (the `native` group's cancel
  // smoke) — a server-wide `--throttle-ms` would slow every install in the
  // group, and the app itself never sends the `?e2e_throttle=` query param.
  const contentByKey = new Map();
  const throttleByKey = new Map();
  for (const detail of Object.values(romDetails)) {
    let total = 0;
    for (const file of detail.files ?? []) {
      // `e2e_json` is a mock-only directive like `e2e_throttle`: the JSON
      // body THIS file serves (a per-rom `game.json`), stripped from the
      // detail. Without it, a file is served by name (`contentForFile`).
      let bytes;
      if (file.e2e_json !== undefined) {
        bytes = Buffer.from(JSON.stringify(file.e2e_json), "utf8");
        delete file.e2e_json;
      } else {
        bytes = contentForFile(file.file_name, content);
      }
      file.file_size_bytes = bytes.length;
      total += bytes.length;
      contentByKey.set(`${detail.id}:${file.file_name}`, bytes);
      if (file.e2e_throttle !== undefined) {
        throttleByKey.set(`${detail.id}:${file.file_name}`, Number(file.e2e_throttle));
        delete file.e2e_throttle;
      }
    }
    detail.fs_size_bytes = total;
  }

  return {
    platforms,
    romsByPlatform,
    romDetails,
    contentByKey,
    throttleByKey,
    pngBytes: content.pngBytes,
    saveRecordsByRom,
    saveContentById,
    syncChannelSaveIds,
    firmwareByPlatform,
    firmwareBytesById,
    collections: {
      handmade: collections.handmade.map((c) =>
        withCollectionCovers(c, romsByPlatform, { is_smart: false, is_virtual: false }),
      ),
      smart: collections.smart.map((c) =>
        withCollectionCovers(c, romsByPlatform, { is_smart: true, is_virtual: false }),
      ),
      virtual: collections.virtual,
    },
  };
}

/** RomM 5.5's 409 detail for a save a sync channel holds
 *  (`handler/asset_store.py frozen_conflict`). */
function syncChannelConflict(fileName) {
  return { detail: `${fileName} belongs to a sync channel and can't be changed directly` };
}

// --- HTTP helpers ------------------------------------------------------------

function sendJson(res, status, body) {
  const payload = Buffer.from(JSON.stringify(body), "utf8");
  res.writeHead(status, {
    "Content-Type": "application/json",
    "Content-Length": payload.length,
  });
  res.end(payload);
}

function sendBuffer(res, status, contentType, buf) {
  res.writeHead(status, {
    "Content-Type": contentType,
    "Content-Length": buf.length,
  });
  res.end(buf);
}

/** Chunk size for throttled content streaming (see sendBufferThrottled). */
const THROTTLE_CHUNK_BYTES = 20 * 1024;

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/**
 * Like sendBuffer, but writes `buf` in THROTTLE_CHUNK_BYTES-sized chunks,
 * awaiting `chunkMs` after every chunk (including the last, so even content
 * smaller than one chunk still measurably delays — this is what the mock
 * server's own unit test observes). Bails out cleanly if the client closes
 * the connection mid-stream (e.g. the app cancelling an in-flight download),
 * rather than throwing on a write to a destroyed socket.
 */
async function sendBufferThrottled(res, status, contentType, buf, chunkMs) {
  res.writeHead(status, {
    "Content-Type": contentType,
    "Content-Length": buf.length,
  });
  let aborted = false;
  res.once("close", () => {
    aborted = true;
  });
  for (let offset = 0; offset < buf.length; offset += THROTTLE_CHUNK_BYTES) {
    if (aborted || res.destroyed) return;
    const chunk = buf.subarray(offset, offset + THROTTLE_CHUNK_BYTES);
    const ok = res.write(chunk);
    if (!ok && !aborted && !res.destroyed) {
      await new Promise((resolve) => res.once("drain", resolve));
    }
    if (aborted || res.destroyed) return;
    await sleep(chunkMs);
  }
  if (!aborted && !res.destroyed) res.end();
}

const COVER_PATH_RE = /^\/assets\/romm\/resources\/roms\/\d+\/cover\/(small|large)\.png$/;
const SCREENSHOT_PATH_RE = /^\/assets\/romm\/resources\/roms\/\d+\/screenshots\/\d+\.png$/;
// Unlike path_cover_small/large (roms/<rom id>/...), RomM's fanart_path and
// path_video are relative to the resources root as roms/<platform id>/<rom
// id>/..., which is what resolve_image_url actually joins onto the base URL
// (grid-core/src/images/urls.rs, verified against a live server 2026-09-05)
// — hence two \d+ segments here, not one.
const FANART_PATH_RE = /^\/assets\/romm\/resources\/roms\/\d+\/\d+\/fanart\/fanart\.png$/;
// ScreenScraper's clear logo (`ss_metadata.logo_path`), resources-relative
// like fanart_path.
const LOGO_PATH_RE = /^\/assets\/romm\/resources\/roms\/\d+\/\d+\/logo\/logo\.png$/;
const VIDEO_PATH_RE =
  /^\/assets\/romm\/resources\/roms\/\d+\/\d+\/video_normalized\/video-normalized\.mp4$/;
// A minimal ISO-BMFF header: a 32-byte `ftyp` box (brand isom) and an empty
// `mdat`. `ensure_video` gates on Content-Type and the `ftyp` magic at
// offset 4, not on decodability, so the spec can assert the viewer got a
// local .mp4 path without shipping a real clip.
const MP4_BYTES = Buffer.concat([
  Buffer.from([0x00, 0x00, 0x00, 0x20]), Buffer.from("ftypisom"),
  Buffer.from([0x00, 0x00, 0x02, 0x00]), Buffer.from("isomiso2avc1mp41"),
  Buffer.from([0x00, 0x00, 0x00, 0x08]), Buffer.from("mdat"),
]);
// RomM's achievement badge_path is resources-relative, like fanart_path:
// roms/<platform id>/<rom id>/badges/<badge>.png.
const BADGE_PATH_RE = /^\/assets\/romm\/resources\/roms\/\d+\/\d+\/badges\/[\w-]+\.png$/;
const USER_ID_RE = /^\/api\/users\/(\d+)$/;
const USER_RA_REFRESH_RE = /^\/api\/users\/(\d+)\/ra\/refresh$/;

/** The fixture user's RA progress: rom 101 (`ra_id` 4242) has achievements
 *  9001 (softcore) and 9003 (hardcore) earned, 9002 locked. RomM 5.5 shape:
 *  `id` is the RA badge name (50001, 50003 in rom-details.json) and `ra_id`
 *  is the achievement's RA id. */
const RA_PROGRESSION = {
  total: 1,
  results: [
    {
      rom_ra_id: 4242,
      max_possible: 3,
      num_awarded: 2,
      num_awarded_hardcore: 1,
      most_recent_awarded_date: "2024-02-01 12:00:00",
      highest_award_kind: null,
      earned_achievements: [
        { id: "50001", ra_id: 9001, date: "2024-01-01 12:00:00" },
        {
          id: "50003",
          ra_id: 9003,
          date: "2024-02-01 12:00:00",
          date_hardcore: "2024-02-01 12:00:00",
        },
      ],
    },
  ],
};

const ROM_ID_RE = /^\/api\/roms\/(\d+)$/;
const ROM_CONTENT_RE = /^\/api\/roms\/(\d+)\/content\/(.+)$/;
const SAVE_CONTENT_RE = /^\/api\/saves\/([^/]+)\/content$/;
const FIRMWARE_CONTENT_RE = /^\/api\/firmware\/([^/]+)\/content\/(.+)$/;

/**
 * Which of a rom's files a content request is really asking for.
 *
 * RomM's content endpoint takes the game's own `fs_name` in the path and
 * names the actual file(s) in ONE `file_ids=<csv>` query pair — that is how
 * a PS4/Xbox 360 update is fetched from the same path as its base game
 * (grid-core/src/library/mod.rs's `content_job`). So the ids win when they
 * resolve to exactly one of the rom's files; the path's own file name is the
 * fallback, which is what a plain base install (one target per file, path
 * and id agreeing) and every pre-existing fixture already rely on.
 *
 * A multi-id request — the real server bundles those into one archive built
 * on the fly — has no single fixture buffer to serve, so it falls back to
 * the path name too. No E2E group needs a genuine multi-file bundle.
 */
function resolveContentKey(state, romId, pathFileName, fileIdsParam) {
  if (fileIdsParam) {
    const ids = fileIdsParam
      .split(",")
      .map((id) => id.trim())
      .filter((id) => id !== "");
    const files = state.romDetails[romId]?.files ?? [];
    const matched = files.filter((file) => ids.includes(String(file.id)));
    if (matched.length === 1) {
      return `${romId}:${matched[0].file_name}`;
    }
  }
  return `${romId}:${pathFileName}`;
}

/** Buffers a request body fully. Small fixture payloads only — no streaming. */
function readBody(req) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    req.on("data", (chunk) => chunks.push(chunk));
    req.on("end", () => resolve(Buffer.concat(chunks)));
    req.on("error", reject);
  });
}

/**
 * Minimal `multipart/form-data` parser for the cloud-saves E2E group's
 * `POST /api/saves` capture — plain node:http, no npm dependency. Handles
 * exactly the shape `reqwest::multipart::Form` produces
 * (grid-core/src/romm/cloud.rs's `build_multipart_form`): one or more parts,
 * each `Content-Disposition: form-data; name="..."; filename="..."` plus a
 * `Content-Type:` line, separated by `--<boundary>` markers and terminated
 * by `--<boundary>--`. Returns `[]` when `contentType` carries no boundary
 * (not multipart, or an empty body).
 */
function parseMultipart(buffer, contentType) {
  const boundaryMatch = /boundary=(?:"([^"]+)"|([^;]+))/i.exec(contentType ?? "");
  if (!boundaryMatch) return [];
  const boundary = boundaryMatch[1] ?? boundaryMatch[2];
  const marker = Buffer.from(`--${boundary}`);

  const parts = [];
  let cursor = buffer.indexOf(marker);
  while (cursor !== -1) {
    const next = buffer.indexOf(marker, cursor + marker.length);
    if (next === -1) break;

    let segment = buffer.subarray(cursor + marker.length, next);
    if (segment.subarray(0, 2).toString("latin1") === "\r\n") segment = segment.subarray(2);
    if (segment.subarray(-2).toString("latin1") === "\r\n") segment = segment.subarray(0, -2);

    const headerEnd = segment.indexOf("\r\n\r\n");
    if (headerEnd !== -1) {
      const headerText = segment.subarray(0, headerEnd).toString("utf8");
      const body = segment.subarray(headerEnd + 4);
      const nameMatch = /name="([^"]*)"/i.exec(headerText);
      const filenameMatch = /filename="([^"]*)"/i.exec(headerText);
      const contentTypeMatch = /Content-Type:\s*([^\r\n]+)/i.exec(headerText);
      parts.push({
        name: nameMatch ? nameMatch[1] : "",
        filename: filenameMatch ? filenameMatch[1] : undefined,
        contentType: contentTypeMatch ? contentTypeMatch[1].trim() : undefined,
        size: body.length,
        // Fixture payloads in this group are small text files — decoding
        // as utf8 unconditionally is fine for what these specs assert on.
        text: body.toString("utf8"),
      });
    }
    cursor = next;
  }
  return parts;
}

async function handleRequest(req, res, state) {
  const requestUrl = new URL(req.url, "http://127.0.0.1");
  const pathname = decodeURIComponent(requestUrl.pathname);

  // Live introspection (cloud-saves) and the offline toggle (images): both
  // live outside /api/, no auth, and are NOT recorded in requestLog — the
  // mock runs as a separate process from the wdio spec (scripts/e2e.sh's
  // run_group_attempt), so these are the only way a spec can see or steer
  // the mock WHILE it is still running, rather than only after close()
  // writes last-run-requests.log. These always work, even while "offline".
  if (pathname.startsWith("/__e2e__/")) {
    if (req.method === "GET" && pathname === "/__e2e__/requests") {
      sendJson(res, 200, state.requestLog);
      return;
    }
    if (req.method === "GET" && pathname === "/__e2e__/play-sessions") {
      sendJson(res, 200, state.playSessions);
      return;
    }
    if (req.method === "GET" && pathname === "/__e2e__/offline") {
      sendJson(res, 200, { offline: state.offline });
      return;
    }
    if (req.method === "POST" && pathname === "/__e2e__/offline") {
      const body = await readBody(req);
      let parsed = {};
      try {
        parsed = JSON.parse(body.toString("utf8"));
      } catch {
        parsed = {};
      }
      state.offline = Boolean(parsed.offline);
      sendJson(res, 200, { offline: state.offline });
      return;
    }
    if (req.method === "POST" && pathname === "/__e2e__/hide-files") {
      const body = await readBody(req);
      let parsed = {};
      try {
        parsed = JSON.parse(body.toString("utf8"));
      } catch {
        parsed = {};
      }
      const key = `${parsed.rom_id}:${String(parsed.category ?? "").toLowerCase()}`;
      if (parsed.hidden) state.hiddenFiles.add(key);
      else state.hiddenFiles.delete(key);
      sendJson(res, 200, { hidden: [...state.hiddenFiles] });
      return;
    }
    if (req.method === "GET" && pathname === "/__e2e__/revoke") {
      sendJson(res, 200, { revoked: state.revoked });
      return;
    }
    if (req.method === "POST" && pathname === "/__e2e__/revoke") {
      const body = await readBody(req);
      let parsed = {};
      try {
        parsed = JSON.parse(body.toString("utf8"));
      } catch {
        parsed = {};
      }
      state.revoked = Boolean(parsed.revoked);
      sendJson(res, 200, { revoked: state.revoked });
      return;
    }
    sendJson(res, 404, { detail: "not found" });
    return;
  }

  // "Offline" mode (images E2E group): every /api/ or /assets/ request is
  // answered by destroying the socket, not by an error status — this is
  // what an unreachable server looks like to reqwest (a connection error),
  // which is what the app's startup routing and Retry flow actually branch
  // on. Not logged to requestLog: nothing was really served.
  if (
    state.offline &&
    (pathname.startsWith("/api/") || pathname.startsWith("/assets/"))
  ) {
    req.socket.destroy();
    return;
  }

  const logEntry = { method: req.method, path: req.url };
  state.requestLog.push(logEntry);
  let body = Buffer.alloc(0);
  if (req.method === "POST" || req.method === "PUT") {
    body = await readBody(req);
  }

  // Static-style cover/screenshot asset: not under /api, no auth required —
  // mirrors RomM serving these images directly off disk.
  if (req.method === "GET" && (COVER_PATH_RE.test(pathname) || SCREENSHOT_PATH_RE.test(pathname))) {
    if (state.coverDelayMs > 0 && COVER_PATH_RE.test(pathname)) {
      await new Promise((resolve) => setTimeout(resolve, state.coverDelayMs));
    }
    sendBuffer(res, 200, "image/png", state.pngBytes);
    return;
  }
  if (req.method === "GET" && BADGE_PATH_RE.test(pathname)) {
    sendBuffer(res, 200, "image/png", state.pngBytes);
    return;
  }
  if (req.method === "GET" && (FANART_PATH_RE.test(pathname) || LOGO_PATH_RE.test(pathname))) {
    sendBuffer(res, 200, "image/png", state.pngBytes);
    return;
  }
  if (req.method === "GET" && VIDEO_PATH_RE.test(pathname)) {
    sendBuffer(res, 200, "video/mp4", MP4_BYTES);
    return;
  }

  if (!pathname.startsWith("/api/")) {
    sendJson(res, 404, { detail: "not found" });
    return;
  }

  const authHeader = req.headers["authorization"];
  if (state.revoked || authHeader !== `Bearer ${FAKE_TOKEN}`) {
    sendJson(res, 401, { detail: "Unauthorized" });
    return;
  }

  if (req.method === "GET" && pathname === "/api/users/me") {
    sendJson(res, 200, {
      id: 1,
      username: "e2euser",
      ra_username: state.raUsername,
      ra_progression: RA_PROGRESSION,
    });
    return;
  }

  const userIdMatch = pathname.match(USER_ID_RE);
  if (req.method === "PUT" && userIdMatch) {
    if (userIdMatch[1] !== "1") {
      sendJson(res, 404, { detail: "user not found" });
      return;
    }
    const form = new URLSearchParams(body.toString("utf8"));
    logEntry.form = Object.fromEntries(form);
    const name = form.get("ra_username");
    if (name) state.raUsername = name;
    sendJson(res, 200, { id: 1, username: "e2euser", ra_username: state.raUsername });
    return;
  }

  const raRefreshMatch = pathname.match(USER_RA_REFRESH_RE);
  if (req.method === "POST" && raRefreshMatch) {
    try {
      logEntry.bodyJson = JSON.parse(body.toString("utf8"));
    } catch {
      logEntry.bodyJson = null;
    }
    sendJson(res, 202, {});
    return;
  }

  // RomM answers both lists with the caller's collections plus other users'
  // public ones. The mock also sends the other user's PRIVATE handmade
  // collection (which RomM never would), so a spec can prove GRID's own
  // own-or-public filter hides it. Virtual collections are served only at
  // their own route, which GRID must never request (a spec checks the log).
  if (req.method === "GET" && pathname === "/api/collections") {
    sendJson(res, 200, state.collections.handmade);
    return;
  }
  if (req.method === "GET" && pathname === "/api/collections/smart") {
    sendJson(res, 200, state.collections.smart);
    return;
  }
  if (req.method === "GET" && pathname === "/api/collections/virtual") {
    sendJson(res, 200, state.collections.virtual);
    return;
  }

  if (req.method === "GET" && pathname === "/api/platforms") {
    sendJson(res, 200, state.platforms);
    return;
  }

  if (req.method === "GET" && pathname === "/api/roms") {
    const platformIds = requestUrl.searchParams.getAll("platform_ids");
    const limit = Number(requestUrl.searchParams.get("limit") ?? "200");
    const offset = Number(requestUrl.searchParams.get("offset") ?? "0");

    let pool;
    if (platformIds.length > 0) {
      pool = platformIds.flatMap((id) => state.romsByPlatform[id] ?? []);
    } else {
      pool = Object.values(state.romsByPlatform).flat();
    }
    // `collection_id` / `smart_collection_id` narrow to that collection's
    // `rom_ids` (an unknown id gives no games, like RomM's empty page).
    for (const [param, list] of [
      ["collection_id", state.collections.handmade],
      ["smart_collection_id", state.collections.smart],
    ]) {
      const raw = requestUrl.searchParams.get(param);
      if (raw === null) continue;
      const collection = list.find((c) => String(c.id) === raw);
      const ids = new Set(collection?.rom_ids ?? []);
      pool = pool.filter((rom) => ids.has(rom.id));
    }

    pool = orderRoms(
      pool,
      requestUrl.searchParams.get("order_by") ?? "",
      requestUrl.searchParams.get("order_dir") ?? "asc",
    );
    const items = pool.slice(offset, offset + limit);
    sendJson(res, 200, { items });
    return;
  }

  const romIdMatch = pathname.match(ROM_ID_RE);
  if (req.method === "GET" && romIdMatch) {
    const detail = state.romDetails[romIdMatch[1]];
    if (!detail) {
      sendJson(res, 404, { detail: "rom not found" });
      return;
    }
    const hidden = (file) =>
      state.hiddenFiles.has(`${detail.id}:${String(file.category ?? "").toLowerCase()}`);
    if ((detail.files ?? []).some(hidden)) {
      sendJson(res, 200, { ...detail, files: detail.files.filter((file) => !hidden(file)) });
      return;
    }
    sendJson(res, 200, detail);
    return;
  }

  const contentMatch = pathname.match(ROM_CONTENT_RE);
  if (req.method === "GET" && contentMatch) {
    const [, romId, fileName] = contentMatch;
    const key = resolveContentKey(
      state,
      romId,
      fileName,
      requestUrl.searchParams.get("file_ids"),
    );
    const bytes = state.contentByKey.get(key);
    if (!bytes) {
      sendJson(res, 404, { detail: "file not found" });
      return;
    }
    const servedName = key.slice(key.indexOf(":") + 1);
    const contentType = servedName.toLowerCase().endsWith(".zip")
      ? "application/zip"
      : "application/octet-stream";
    // Number(null) and Number("0") are both 0, so reading the param straight
    // into Number() cannot tell "absent" from "explicit ?e2e_throttle=0" —
    // the explicit-zero override then silently lost to defaultThrottleMs.
    // Keep "absent" as null through the parse so it only falls back to the
    // server-wide default when the caller genuinely supplied nothing.
    const rawThrottle = requestUrl.searchParams.get("e2e_throttle");
    let requestedThrottle = rawThrottle === null ? null : Number(rawThrottle);
    if (requestedThrottle !== null && Number.isNaN(requestedThrottle)) {
      requestedThrottle = null;
    }
    // Precedence: an explicit query param, then this file's own fixture
    // `e2e_throttle`, then the server-wide default.
    const fixtureThrottle = state.throttleByKey.get(key);
    const throttleMs =
      requestedThrottle !== null
        ? Math.max(0, requestedThrottle)
        : fixtureThrottle !== undefined && fixtureThrottle > 0
          ? fixtureThrottle
          : state.defaultThrottleMs > 0
            ? state.defaultThrottleMs
            : 0;
    if (throttleMs > 0) {
      sendBufferThrottled(res, 200, contentType, bytes, throttleMs).catch(() => {
        // The client (or a test) closing the connection mid-download is an
        // expected way for this to end, not a server bug — nothing to log.
      });
    } else {
      sendBuffer(res, 200, contentType, bytes);
    }
    return;
  }

  // --- server firmware (grid-core/src/firmware, romm/mod.rs) --------------

  if (req.method === "GET" && pathname === "/api/firmware") {
    const platformId = requestUrl.searchParams.get("platform_id") ?? "";
    logEntry.query = { platform_id: platformId };
    // An unknown platform gets `[]`, not a 404: that is what a real RomM
    // returns for a platform with no firmware, and `install_platform_firmware`
    // treats an empty list as "nothing to do" rather than an error.
    sendJson(res, 200, state.firmwareByPlatform[platformId] ?? []);
    return;
  }

  const firmwareContentMatch = pathname.match(FIRMWARE_CONTENT_RE);
  if (req.method === "GET" && firmwareContentMatch) {
    const bytes = state.firmwareBytesById.get(firmwareContentMatch[1]);
    if (!bytes) {
      sendJson(res, 404, { detail: "firmware not found" });
      return;
    }
    sendBuffer(res, 200, "application/octet-stream", bytes);
    return;
  }

  // --- cloud saves (grid-core/src/romm/cloud.rs) --------------------------

  if (req.method === "GET" && pathname === "/api/saves") {
    const romId = requestUrl.searchParams.get("rom_id") ?? "";
    logEntry.query = { rom_id: romId };
    sendJson(res, 200, state.saveRecordsByRom[romId] ?? []);
    return;
  }

  const saveContentMatch = pathname.match(SAVE_CONTENT_RE);
  if (req.method === "GET" && saveContentMatch) {
    const bytes = state.saveContentById.get(saveContentMatch[1]);
    if (!bytes) {
      sendJson(res, 404, { detail: "save content not found" });
      return;
    }
    sendBuffer(res, 200, "application/octet-stream", bytes);
    return;
  }

  if (req.method === "POST" && pathname === "/api/saves") {
    logEntry.query = Object.fromEntries(requestUrl.searchParams.entries());
    logEntry.multipart = parseMultipart(body, req.headers["content-type"]);
    const q = logEntry.query;
    const file = (logEntry.multipart ?? []).find((p) => p.filename !== undefined);
    const held = (state.saveRecordsByRom[String(q.rom_id ?? "")] ?? []).find(
      (r) =>
        state.syncChannelSaveIds.has(String(r.id)) &&
        r.file_name === file?.filename &&
        (r.emulator ?? "") === (q.emulator ?? ""),
    );
    if (held) {
      sendJson(res, 409, syncChannelConflict(held.file_name));
      return;
    }
    if (state.statefulSaves) {
      const record = {
        id: state.nextSaveId++,
        emulator: q.emulator ?? "",
        file_name: file?.filename ?? "upload.sav",
        slot: q.slot ?? null,
        updated_at: new Date().toISOString(),
      };
      const romId = String(q.rom_id ?? "");
      state.saveRecordsByRom[romId] = [record, ...(state.saveRecordsByRom[romId] ?? [])];
      sendJson(res, 200, record);
      return;
    }
    sendJson(res, 200, {});
    return;
  }

  if (req.method === "POST" && pathname === "/api/saves/delete") {
    try {
      logEntry.bodyJson = JSON.parse(body.toString("utf8"));
    } catch {
      logEntry.bodyJson = null;
    }
    const ids = Array.isArray(logEntry.bodyJson?.saves) ? logEntry.bodyJson.saves.map(String) : [];
    // RomM 5.5 checks the whole batch first: one held save refuses all of it.
    const heldId = ids.find((id) => state.syncChannelSaveIds.has(id));
    if (heldId !== undefined) {
      const held = Object.values(state.saveRecordsByRom)
        .flat()
        .find((r) => String(r.id) === heldId);
      sendJson(res, 409, syncChannelConflict(held?.file_name ?? `save ${heldId}`));
      return;
    }
    if (state.statefulSaves && ids.length > 0) {
      const gone = new Set(ids);
      for (const [romId, records] of Object.entries(state.saveRecordsByRom)) {
        state.saveRecordsByRom[romId] = records.filter((r) => !gone.has(String(r.id)));
      }
    }
    sendJson(res, 200, {});
    return;
  }

  // Play-session ingest, in the shape of the live probe: one result per
  // entry by index. An exact repeat (same four fields) is "duplicate" and
  // is not stored again, which is what makes a client retry safe.
  if (req.method === "POST" && pathname === "/api/play-sessions") {
    let parsed = null;
    try {
      parsed = JSON.parse(body.toString("utf8"));
    } catch {
      parsed = null;
    }
    logEntry.bodyJson = parsed;
    const sessions = Array.isArray(parsed?.sessions) ? parsed.sessions : null;
    if (!sessions) {
      sendJson(res, 422, { detail: "sessions is required" });
      return;
    }
    const results = sessions.map((s, index) => {
      const record = {
        rom_id: s.rom_id,
        start_time: s.start_time,
        end_time: s.end_time,
        duration_ms: s.duration_ms,
      };
      const known = state.playSessions.find(
        (p) =>
          p.rom_id === record.rom_id &&
          p.start_time === record.start_time &&
          p.end_time === record.end_time &&
          p.duration_ms === record.duration_ms,
      );
      if (known) {
        return { index, status: "duplicate", id: known.id };
      }
      const stored = { id: state.playSessions.length + 1, ...record };
      state.playSessions.push(stored);
      return { index, status: "created", id: stored.id };
    });
    const created = results.filter((r) => r.status === "created").length;
    sendJson(res, 201, {
      results,
      created_count: created,
      skipped_count: results.length - created,
    });
    return;
  }

  // States: no stage group seeds records, but the save-type auto-restore
  // and auto-upload flows always probe the state side too (grid-core
  // resolves save/state independently) — an empty list keeps that probe
  // harmless rather than a stray 404 in the mock log.
  if (req.method === "GET" && pathname === "/api/states") {
    sendJson(res, 200, []);
    return;
  }

  sendJson(res, 404, { detail: "not found" });
}

// --- public API --------------------------------------------------------------

/**
 * Starts the mock RomM server.
 *
 * @param {{port?: number, fixturesDir?: string, defaultThrottleMs?: number, coverDelayMs?: number}} [options]
 * @returns {Promise<{port: number, url: string, close: () => Promise<void>, requestLog: Array<{method: string, path: string}>}>}
 */
export async function startMockRomm({
  port = 0,
  fixturesDir = DEFAULT_FIXTURES_DIR,
  defaultThrottleMs = 0,
  coverDelayMs = 0,
  statefulSaves = false,
} = {}) {
  const state = await loadFixtures(fixturesDir);
  // `--stateful-saves` (the `tv-details` stage group): an uploaded save
  // joins its rom's records, newest first, and a deleted one leaves them,
  // so a list reloaded after either shows the change. Off by default: the
  // other groups assert on the canned records alone.
  state.statefulSaves = statefulSaves;
  state.nextSaveId = 50_000;
  state.requestLog = [];
  state.coverDelayMs = coverDelayMs;
  // Server-wide fallback used when a content request carries no explicit
  // ?e2e_throttle=: set by e2e.sh for the `downloads` stage group only, so
  // every content download made through this instance is throttled without
  // the live app needing to add the query param itself.
  state.defaultThrottleMs = defaultThrottleMs;
  // Toggled by POST /__e2e__/offline (the `images` stage group): while true,
  // every /api/ and /assets/ request gets its socket destroyed instead of a
  // response, simulating an unreachable server.
  state.offline = false;
  // Toggled by POST /__e2e__/revoke (the `connect-restore` stage group):
  // while true, every /api/ request answers 401 even with the fixture token
  // — a token revoked on the server.
  state.revoked = false;
  // `<rom id>:<category>` pairs POST /__e2e__/hide-files leaves out of a
  // rom's detail.
  state.hiddenFiles = new Set();
  // Every play session POST /api/play-sessions stored, oldest first. Read
  // through GET /__e2e__/play-sessions (the `launch` stage group).
  state.playSessions = [];
  // The fixture account's RA username on "RomM"; PUT /api/users/1 changes it.
  state.raUsername = "e2e-ra-player";

  const server = http.createServer((req, res) => {
    handleRequest(req, res, state).catch((err) => {
      if (!res.headersSent) sendJson(res, 500, { detail: String(err) });
    });
  });

  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", () => {
      server.removeListener("error", reject);
      resolve();
    });
  });

  const actualPort = server.address().port;

  async function close() {
    await writeRequestLog(fixturesDir, state.requestLog);
    await new Promise((resolve, reject) => {
      server.close((err) => (err ? reject(err) : resolve()));
    });
  }

  return {
    port: actualPort,
    url: `http://127.0.0.1:${actualPort}`,
    requestLog: state.requestLog,
    close,
  };
}

/** Best-effort: a read-only fixtures dir must not make close() throw. */
async function writeRequestLog(fixturesDir, requestLog) {
  try {
    const logPath = path.join(fixturesDir, "..", "last-run-requests.log");
    const lines = requestLog.map((entry) => JSON.stringify(entry)).join("\n");
    await writeFile(logPath, lines.length > 0 ? `${lines}\n` : "", "utf8");
  } catch {
    // Ignore — the request log is a debugging aid, not a hard requirement.
  }
}

// --- standalone entry point ---------------------------------------------

function isMainModule() {
  return process.argv[1] && import.meta.url === `file://${process.argv[1]}`;
}

if (isMainModule()) {
  const args = process.argv.slice(2);
  let port = 0;
  let defaultThrottleMs = 0;
  let coverDelayMs = 0;
  let fixturesDir = DEFAULT_FIXTURES_DIR;
  let statefulSaves = false;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--stateful-saves") {
      statefulSaves = true;
      continue;
    }
    if (args[i] === "--port" && args[i + 1]) {
      port = Number(args[i + 1]);
      i++;
    } else if (args[i] === "--throttle-ms" && args[i + 1]) {
      defaultThrottleMs = Number(args[i + 1]);
      i++;
    } else if (args[i] === "--cover-delay-ms" && args[i + 1]) {
      coverDelayMs = Number(args[i + 1]);
      i++;
    } else if (args[i] === "--fixtures-dir" && args[i + 1]) {
      fixturesDir = path.resolve(args[i + 1]);
      i++;
    }
  }

  const handle = await startMockRomm({ port, defaultThrottleMs, coverDelayMs, fixturesDir, statefulSaves });
  console.log(`mock RomM server listening at ${handle.url}`);

  const shutdown = async () => {
    await handle.close();
    process.exit(0);
  };
  process.on("SIGINT", shutdown);
  process.on("SIGTERM", shutdown);
}

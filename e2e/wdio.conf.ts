import { mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Options } from '@wdio/types';

const here = path.dirname(fileURLToPath(import.meta.url));

function required(name: string): string {
  const value = process.env[name];
  if (!value || value.trim() === '') {
    throw new Error(
      `${name} is not set. Run the E2E suite through scripts/e2e.sh, ` +
        'which builds the app and exports the per-stage environment.',
    );
  }
  return value;
}

// One stage = one spec file, one wdio run. The embedded WebDriver provider
// shares a single app process across every spec of a run and offers no
// restart, so per-app-instance isolation has to happen at the runner level.
const specFile = required('E2E_SPEC');
const appBinaryPath = required('E2E_APP_BINARY');
const dataDir = required('E2E_DATA_DIR');
const mockUrl = required('E2E_MOCK_URL');

// e2e.sh sets E2E_APP_ARGS (space-separated): `--tv` for the TV mode groups,
// so the app starts straight into TV mode. The embedded driver spawns the app
// with `wdio:tauriServiceOptions.appArgs`.
const appArgs = (process.env.E2E_APP_ARGS ?? '').split(' ').filter((a) => a !== '');

const appEnv: Record<string, string> = {
  // All app state (config.toml, grid-launcher.db, covers/) goes to the
  // stage's temp directory — never ~/.config/grid-launcher.
  GRID_LAUNCHER_DATA_DIR: dataDir,
  // WebKitGTK's DMABUF renderer cannot allocate GBM buffers under Xvfb.
  WEBKIT_DISABLE_DMABUF_RENDERER: '1',
  // Belt and braces with e2e.sh's own `unset WAYLAND_DISPLAY`: without this,
  // GTK prefers the session's real Wayland compositor over Xvfb's DISPLAY.
  GDK_BACKEND: 'x11',
  E2E_MOCK_URL: mockUrl,
  // The YouTube relay page loads YouTube's player script from here instead
  // (app youtube_relay.rs `player_api`, e2e feature only): a loopback port
  // nothing serves, so no run reaches YouTube and a trailer always takes the
  // fallback path (the poster and "Watch on YouTube").
  GRID_LAUNCHER_E2E_YOUTUBE_API: 'http://127.0.0.1:9/iframe_api',
  RUST_LOG: process.env.E2E_RUST_LOG ?? 'info',
  // The stage groups that run a mock forge (e2e.sh's group_needs_forge) set
  // this to it; every other group sets a dead loopback address, so no forge
  // request reaches the real forge. GRID_LAUNCHER_E2E_FORGE_BASE is what the app's `e2e`
  // build redirects forge requests to (grid-core launch/forge.rs); the app's
  // spawned emulators inherit GRID_E2E_ARGV_FILE and record their argv there.
  ...(process.env.E2E_FORGE_URL
    ? { GRID_LAUNCHER_E2E_FORGE_BASE: process.env.E2E_FORGE_URL }
    : {}),
  // GRID_LAUNCHER_E2E_UPDATE_CHECK re-enables the launcher's own self-update
  // check, which a dev build otherwise skips (app_update.rs `should_check`).
  // e2e.sh sets E2E_UPDATE_CHECK for the `updates` group only, so no other
  // group renders the banner strip. It requires a mock forge to be running —
  // without one the check would reach the real api.github.com.
  ...(process.env.E2E_UPDATE_CHECK ? { GRID_LAUNCHER_E2E_UPDATE_CHECK: '1' } : {}),
  // GRID_LAUNCHER_E2E_PLAY_SESSION_MIN_SECS lowers the 30 s play-activity
  // threshold (play_session_service.rs) so a stub game that runs for a
  // moment still reaches the mock's POST /api/play-sessions. e2e.sh sets
  // E2E_PLAY_SESSION_MIN_SECS for the `launch` group only.
  ...(process.env.E2E_PLAY_SESSION_MIN_SECS !== undefined
    ? { GRID_LAUNCHER_E2E_PLAY_SESSION_MIN_SECS: process.env.E2E_PLAY_SESSION_MIN_SECS }
    : {}),
  // GRID_LAUNCHER_E2E_FIRST_RUN_SETUP shows the first-run platform picker
  // after connecting (setup_status, e2e feature only). Every other group
  // connects a fresh profile and expects the shell straight after, so e2e.sh
  // sets E2E_FIRST_RUN_SETUP for the `first-run-setup` group only.
  ...(process.env.E2E_FIRST_RUN_SETUP ? { GRID_LAUNCHER_E2E_FIRST_RUN_SETUP: '1' } : {}),
  // GRID_LAUNCHER_E2E_FORCE_COPY_MOVE makes a library move copy every folder
  // instead of renaming it (grid-core library/relocate.rs `probe_strategy`,
  // e2e feature only). e2e.sh sets E2E_FORCE_COPY_MOVE for the
  // `library-move` group only.
  ...(process.env.E2E_FORCE_COPY_MOVE ? { GRID_LAUNCHER_E2E_FORCE_COPY_MOVE: '1' } : {}),
  // GRID_LAUNCHER_E2E_DRIVE_ROOTS replaces the removable-drive probe: every
  // child folder of these roots is a mounted drive (grid-core
  // backup/drives.rs, e2e feature only). e2e.sh sets E2E_DRIVE_ROOTS for the
  // `backups` group only; every other group keeps the OS probe.
  ...(process.env.E2E_DRIVE_ROOTS ? { GRID_LAUNCHER_E2E_DRIVE_ROOTS: process.env.E2E_DRIVE_ROOTS } : {}),
  // GRID_LAUNCHER_E2E_GOG_BASE points every GOG host at one server (app
  // stores_service.rs `gog_endpoints`, e2e feature only): the mock GOG for
  // the store groups (e2e.sh group_needs_gog), else a dead loopback address,
  // so no run reaches GOG. GRID_LAUNCHER_E2E_TOOL_GOGDL is the fake gogdl
  // (fake-tools/gogdl.mjs, run directly), read by grid-core
  // stores/tools.rs `installed_path` in e2e builds.
  GRID_LAUNCHER_E2E_GOG_BASE: process.env.E2E_GOG_URL ?? 'http://127.0.0.1:9',
  ...(process.env.E2E_FAKE_GOGDL ? { GRID_LAUNCHER_E2E_TOOL_GOGDL: process.env.E2E_FAKE_GOGDL } : {}),
  // The same for Epic: GRID_LAUNCHER_E2E_EPIC_BASE is the login page, the
  // finish redirect and the art origin (app stores_service/epic.rs
  // `epic_endpoints`, e2e feature only): the mock Epic for the epic groups
  // (e2e.sh group_needs_epic), else the dead loopback address.
  // GRID_LAUNCHER_E2E_TOOL_LEGENDARY is the fake legendary
  // (fake-tools/legendary.mjs, run directly; it also reads the base above
  // for its art URLs).
  GRID_LAUNCHER_E2E_EPIC_BASE: process.env.E2E_EPIC_URL ?? 'http://127.0.0.1:9',
  ...(process.env.E2E_FAKE_LEGENDARY ? { GRID_LAUNCHER_E2E_TOOL_LEGENDARY: process.env.E2E_FAKE_LEGENDARY } : {}),
  // The same for Amazon Games: GRID_LAUNCHER_E2E_AMAZON_BASE is the sign-in
  // page's origin (the fake nile prints <base>/ap/signin?… as the login
  // URL), the finish redirect (<base>/?openid.assoc_handle=…) and the art
  // origin (app stores_service/amazon.rs `amazon_endpoints`, e2e feature
  // only): the mock Amazon for the amazon groups (e2e.sh
  // group_needs_amazon), else the dead loopback address.
  // GRID_LAUNCHER_E2E_TOOL_NILE is the fake nile (fake-tools/nile.mjs, run
  // directly; it reads the base above for the login URL and the art).
  GRID_LAUNCHER_E2E_AMAZON_BASE: process.env.E2E_AMAZON_URL ?? 'http://127.0.0.1:9',
  ...(process.env.E2E_FAKE_NILE ? { GRID_LAUNCHER_E2E_TOOL_NILE: process.env.E2E_FAKE_NILE } : {}),
  // The same for Steam: GRID_LAUNCHER_E2E_STEAM_BASE is the Web API and the
  // art origin (app stores_service/steam.rs `steam_endpoints`, e2e feature
  // only): the mock Steam for the steam groups (e2e.sh group_needs_steam),
  // else the dead loopback address. GRID_LAUNCHER_E2E_STEAM_ROOT and
  // GRID_LAUNCHER_E2E_STEAM_EXE are the fake Steam root (seed/steam-seed.mjs)
  // and the fake steam client (fake-tools/steam.mjs, run directly; it reads
  // the root and E2E_STEAM_ARGV_FILE from the environment it inherits). An
  // e2e build with neither reads no Steam root at all.
  GRID_LAUNCHER_E2E_STEAM_BASE: process.env.E2E_STEAM_URL ?? 'http://127.0.0.1:9',
  ...(process.env.E2E_STEAM_ROOT ? { GRID_LAUNCHER_E2E_STEAM_ROOT: process.env.E2E_STEAM_ROOT } : {}),
  ...(process.env.E2E_FAKE_STEAM ? { GRID_LAUNCHER_E2E_STEAM_EXE: process.env.E2E_FAKE_STEAM } : {}),
  ...(process.env.E2E_STEAM_ARGV_FILE ? { E2E_STEAM_ARGV_FILE: process.env.E2E_STEAM_ARGV_FILE } : {}),
  // The same for itch.io: GRID_LAUNCHER_E2E_ITCH_BASE is the OAuth
  // authorize page's and the covers' origin (mock-romm/mock-itch.mjs): the
  // mock itch for the itch groups (e2e.sh group_needs_itch), else the dead
  // loopback address. GRID_LAUNCHER_E2E_TOOL_BUTLER is the fake butler
  // (fake-tools/butler.mjs, run directly as `butler daemon …`; it reads the
  // base above for the cover URLs and E2E_BUTLER_ARGV_FILE for its argv log).
  GRID_LAUNCHER_E2E_ITCH_BASE: process.env.E2E_ITCH_URL ?? 'http://127.0.0.1:9',
  ...(process.env.E2E_FAKE_BUTLER ? { GRID_LAUNCHER_E2E_TOOL_BUTLER: process.env.E2E_FAKE_BUTLER } : {}),
  ...(process.env.E2E_BUTLER_ARGV_FILE ? { E2E_BUTLER_ARGV_FILE: process.env.E2E_BUTLER_ARGV_FILE } : {}),
  // GRID_LAUNCHER_E2E_OPENED_URLS_FILE: an e2e build appends each URL it
  // would open in the system browser (itch.io's authorize page) to this file
  // instead (app commands/stores.rs `open_in_browser`); the itch specs read
  // it and follow the URL themselves. E2E_BUTLER_SECRETS_FILE and
  // E2E_ITCH_GAME_LOG are the fake butler's test aids (it inherits them
  // through the app): where it records the values GRID must never echo, and
  // where a Linux build's fake game logs its runs.
  ...(process.env.E2E_OPENED_URLS_FILE ? { GRID_LAUNCHER_E2E_OPENED_URLS_FILE: process.env.E2E_OPENED_URLS_FILE } : {}),
  ...(process.env.E2E_BUTLER_SECRETS_FILE ? { E2E_BUTLER_SECRETS_FILE: process.env.E2E_BUTLER_SECRETS_FILE } : {}),
  ...(process.env.E2E_ITCH_GAME_LOG ? { E2E_ITCH_GAME_LOG: process.env.E2E_ITCH_GAME_LOG } : {}),
  // GRID_LAUNCHER_E2E_FIRMWARE_KNOWN replaces the bundled firmware-known.json
  // (grid-core firmware/known.rs, e2e feature only) with a test table of fake
  // files: e2e.sh sets E2E_FIRMWARE_KNOWN for the systems-local groups.
  ...(process.env.E2E_FIRMWARE_KNOWN ? { GRID_LAUNCHER_E2E_FIRMWARE_KNOWN: process.env.E2E_FIRMWARE_KNOWN } : {}),
  // E2E_HOME (the tv-gog stage only) is the app's HOME: a folder in the
  // stage's data dir whose Downloads holds the fake GOG installers.
  ...(process.env.E2E_HOME ? { HOME: process.env.E2E_HOME } : {}),
  ...(process.env.GRID_E2E_ARGV_FILE
    ? { GRID_E2E_ARGV_FILE: process.env.GRID_E2E_ARGV_FILE }
    : {}),
  // The tauri service spawns the app with `{...process.env, ...options.env}`,
  // so anything named here REPLACES the inherited value rather than adding
  // to it — PATH has to be rebuilt explicitly, not just prefixed.
  //
  // E2E_STUB_BIN is set by e2e.sh for a stage group whose seed wrote
  // `<data>/stubs/bin`. Putting it first is what makes the app's own
  // `which()` lookups resolve to the stubs: grid-core's native launch
  // (launch/native.rs) runs `which("wine")`, and a developer's real Wine
  // must never be what an E2E launch spawns.
  PATH: process.env.E2E_STUB_BIN
    ? `${process.env.E2E_STUB_BIN}:${process.env.PATH ?? ''}`
    : (process.env.PATH ?? ''),
  // E2E_XDG_CONFIG_HOME is an EMPTY directory inside the stage's data dir,
  // set by e2e.sh for a group whose seed created `<data>/xdg-config`. Both
  // variables are RPCS3 config-root probes (autoconfig/readers.rs's
  // `rpcs3_data_root_candidates`), so pointing them here keeps a PS3
  // install's VFS resolution off the developer's real RPCS3 install.
  ...(process.env.E2E_XDG_CONFIG_HOME
    ? {
        XDG_CONFIG_HOME: process.env.E2E_XDG_CONFIG_HOME,
        RPCS3_CONFIG_DIR: process.env.E2E_XDG_CONFIG_HOME,
      }
    : {}),
  // The startup Python-config importer's source file. e2e.sh exports a
  // non-existent path for the whole run so no stage can import a
  // developer's real ~/.grid-launcher/config.json, and sets
  // E2E_PYTHON_CONFIG for the one group that has a fixture to import.
  GRID_LAUNCHER_PYTHON_CONFIG:
    process.env.E2E_PYTHON_CONFIG ??
    process.env.GRID_LAUNCHER_PYTHON_CONFIG ??
    '/nonexistent/python-config.json',
};

export const config: WebdriverIO.Config = {
  runner: 'local',
  tsConfigPath: path.join(here, 'tsconfig.json'),

  specs: [path.resolve(here, specFile)],

  // Embedded mode drives one app process; never run two at once.
  maxInstances: 1,
  maxInstancesPerCapability: 1,

  capabilities: [
    {
      browserName: 'tauri',
      // BiDi negotiation breaks the embedded server's session handshake.
      'wdio:enforceWebDriverClassic': true,
      'tauri:options': {
        application: appBinaryPath,
        args: appArgs,
      },
      'wdio:tauriServiceOptions': {
        appBinaryPath,
        appArgs,
        driverProvider: 'embedded',
        env: appEnv,
        captureBackendLogs: true,
        captureFrontendLogs: true,
        startTimeout: 60_000,
      },
    } as WebdriverIO.Capabilities,
  ],

  services: [['@wdio/tauri-service', { driverProvider: 'embedded' }]],

  // e2e.sh wraps the whole run in `xvfb-run -a` (inside `dbus-run-session`),
  // so wdio must not start a second Xvfb of its own.
  autoXvfb: false,

  // 'info', not 'warn': the tauri service forwards the app's backend and
  // frontend logs into this stream, and at 'warn' none of them appear — which
  // makes a failure dump that promises app logs deliver nothing.
  logLevel: (process.env.E2E_LOG_LEVEL as Options.Testrunner['logLevel']) ?? 'info',
  // e2e.sh points this at a per-stage directory and dumps its *.log files when
  // a stage fails, so the driver/service side of a failure is recoverable too.
  outputDir: process.env.E2E_WDIO_LOG_DIR,
  bail: 0,
  waitforTimeout: 5_000,
  connectionRetryTimeout: 90_000,
  connectionRetryCount: 3,

  // No specFileRetries on purpose. A spec leaves the app and the data
  // directory mutated, so retrying just the spec re-runs it against state the
  // failed attempt already changed and reports a misleading second error
  // (typically "the connect form never appeared", because the app is already
  // connected). e2e.sh retries at the stage-group level instead, from a fresh
  // data directory and a fresh mock server.

  framework: 'mocha',
  mochaOpts: {
    ui: 'bdd',
    timeout: 120_000,
  },

  reporters: ['spec'],
  // A failed test leaves a screenshot under ctr-out/failures/ (git-ignored),
  // named by its spec and title, for reading a failure without a rerun.
  afterTest: async (test, _context, result) => {
    if (result.passed) return;
    try {
      const dir = path.resolve(here, '..', 'ctr-out', 'failures');
      mkdirSync(dir, { recursive: true });
      const name = `${path.basename(specFile, '.spec.ts')}-${test.title}`.replace(/[^\w.-]+/g, '_').slice(0, 120);
      await browser.saveScreenshot(path.join(dir, `${name}.png`));
    } catch {
      // A screenshot is a convenience; the failure itself is already reported.
    }
  },
};

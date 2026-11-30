#!/usr/bin/env node
/**
 * Seeds an `itch*` stage group's data dir once, before its first spec
 * (scripts/e2e.sh runs `node itch-seed.mjs <data-dir>`). The group's specs
 * share the data dir after that: `itch-login-restart` and
 * `itch-login-expired` start the app again on what `itch-login` left.
 * `tv-itch` and `itch-rescope` are seeded before each spec (`node
 * itch-seed.mjs <data-dir> <spec>`); `tv-itch-welcome` gets a profile whose
 * welcome isn't done, and `itch-rescope-b` / `-c` keep the earlier spec's
 * data (see below).
 *
 * A profile used without a server (`offline = true`), itch.io not
 * connected, no store files: every spec signs in through the itch.io card
 * (the mock itch's authorize page and the fake butler,
 * docs/stores-itch-plan.md Phase 5). The default compatibility tool is
 * `GE-Proton9-20`, so a Windows build runs through `umu-run`.
 *
 * `stubs/bin` holds `umu-run` and `wine` stand-ins. Each run appends its
 * argv (one argument per line) and then a `---` line to
 * `<data>/itch-compat-argv.log`, and its WINEPREFIX, PROTONPATH and folder
 * (`CWD=`), then `---`, to `<data>/itch-compat-env.log`. A run of a setup
 * program (`*Setup.exe`: the fixture's BrineKeeperSetup.exe, which GRID
 * can't name, so only its window runs) stands for a person finishing its
 * setup window: after two seconds it writes `BrineKeeper.exe` into the
 * `game` folder beside the setup file (the folder GRID points a setup
 * program at) and exits 0. Any other run is the game: it stays up for two
 * seconds and exits 0.
 */
import { chmodSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const dataDir = process.argv[2];
if (!dataDir) {
  console.error('usage: itch-seed.mjs <data-dir> [<spec>]');
  process.exit(1);
}

// `itch-rescope` is seeded before each spec. `-a` gets the profile below;
// `-b` keeps what `-a` left (a browser sign-in with today's scopes) but
// rewrites the saved scopes to the ones GRID asked for before
// game:view:uploads, so the app starts on an older browser sign-in; `-c`
// keeps what `-b` left.
const spec = process.argv[3] ?? '';
if (spec === 'itch-rescope-c') process.exit(0);
if (spec === 'itch-rescope-b') {
  const file = path.join(dataDir, 'config.toml');
  const before = readFileSync(file, 'utf8');
  const after = before.replace(/^browser_scopes = ".*"$/m, 'browser_scopes = "profile:me profile:owned"');
  if (after === before) {
    console.error('itch-seed.mjs: config.toml has no browser_scopes to rewrite');
    process.exit(1);
  }
  writeFileSync(file, after);
  process.exit(0);
}

rmSync(dataDir, { recursive: true, force: true });
const library = path.join(dataDir, 'library');
mkdirSync(library, { recursive: true });

const stubs = path.join(dataDir, 'stubs', 'bin');
mkdirSync(stubs, { recursive: true });
const argvFile = path.join(dataDir, 'itch-compat-argv.log');
const envFile = path.join(dataDir, 'itch-compat-env.log');
for (const name of ['umu-run', 'wine']) {
  const file = path.join(stubs, name);
  writeFileSync(
    file,
    `#!/bin/sh
# e2e stand-in for ${name}: records the argv, the prefix, the compat tool and
# the folder it runs in.
for a in "$@"; do printf '%s\\n' "$a" >> ${JSON.stringify(argvFile)}; done
printf -- '---\\n' >> ${JSON.stringify(argvFile)}
env | grep -E '^(WINEPREFIX|PROTONPATH)=' | sort >> ${JSON.stringify(envFile)}
printf 'CWD=%s\\n' "$PWD" >> ${JSON.stringify(envFile)}
printf -- '---\\n' >> ${JSON.stringify(envFile)}
case "$1" in
  *Setup.exe)
    # Someone finishes the setup window: the game lands in ./game.
    sleep 2
    game="$(dirname "$1")/game"
    mkdir -p "$game"
    printf 'MZ fake game installed by its setup program\\n' > "$game/BrineKeeper.exe"
    exit 0
    ;;
esac
sleep 2
exit 0
`,
  );
  chmodSync(file, 0o755);
}

// `tv-itch-welcome`: a profile whose welcome isn't done (only the library
// folder), so `--tv` opens on the TV welcome.
const welcome = process.argv[3] === 'tv-itch-welcome';
writeFileSync(
  path.join(dataDir, 'config.toml'),
  `schema_version = 1
library_path = ${JSON.stringify(library)}
library_layout_version = 2
${welcome ? '' : 'offline = true\n'}default_compat_tool = "GE-Proton9-20"
`,
);

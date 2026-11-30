#!/usr/bin/env bash
#
# End-to-end test runner for the Rust rewrite.
#
# Runs WebdriverIO against a real, locally built Tauri binary that talks to a
# mock RomM server. Nothing here touches ~/.config/grid-launcher or the real
# OS keyring: every stage gets a temp GRID_LAUNCHER_DATA_DIR, and the whole
# run happens inside a private D-Bus session with its own gnome-keyring,
# XDG_DATA_HOME and XDG_RUNTIME_DIR, all under one temp run directory.
#
#   scripts/e2e.sh              # build, then run every stage
#   scripts/e2e.sh welcome      # run only the named stage groups
#   E2E_SKIP_BUILD=1 scripts/e2e.sh   # skips the Rust AND frontend
#                                             # builds: safe ONLY when nothing
#                                             # under app/src or the
#                                             # Rust crates has changed
#   E2E_KEEP=1 scripts/e2e.sh   # keep the temp run directory
#
# When naming groups, list `python-import` FIRST: it asserts the welcome with
# no RomM credential, and a group that connected earlier leaves one in the
# run's private keyring. The runner also clears that item with `secret-tool`
# before the group (a silent no-op when libsecret-tools is missing).
#
# Exit codes: 0 pass, 1 a stage group failed, 2 a prerequisite is missing or
# the binary cannot be trusted to be an e2e build.
#
# Behavior worth knowing before you read the code:
#
# * A failed stage group is RESET (fresh data dir, fresh mock server) and rerun
#   once before it counts as failed. Retrying at the group level rather than
#   per spec file is deliberate: a spec leaves the app and the data directory
#   mutated, so a bare spec-level retry re-runs against state the failed
#   attempt already changed and reports a misleading second error. Groups keep
#   their pairing semantics on retry — the whole group reruns from its first
#   spec.
# * A failing group does NOT stop the run; later groups still execute, and the
#   script exits nonzero at the end. This is a deliberate deviation from
#   "start strict": while specs are being written, seeing every group's result
#   in one pass is worth more than failing early.
# * Cleanup is a trap on EVERY exit path. D-Bus activates helpers (portals,
#   secret agents) inside the private bus that outlive `dbus-run-session`, so
#   the trap kills by run-directory marker rather than by process group.

set -uo pipefail

REPO_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
E2E_DIR="$REPO_DIR/e2e"
APP_DIR="$REPO_DIR/app"
# E2E_RELEASE=1 builds and runs an optimized e2e binary instead, for timing
# work: a debug build parses JSON several times slower than what ships.
E2E_PROFILE=debug
E2E_DEBUG_FLAG=--debug
if [[ "${E2E_RELEASE:-}" == "1" ]]; then E2E_PROFILE=release; E2E_DEBUG_FLAG=; fi
APP_BINARY="$REPO_DIR/target/$E2E_PROFILE/app"
BUILD_STAMP="$REPO_DIR/target/$E2E_PROFILE/.e2e-build-stamp"

# A stage group = "name:spec [spec...]". Each group gets one fresh data
# directory and one mock server; each spec inside it is a separate `wdio run`
# (and therefore a separate app process) sharing that state. That is how the
# restore pair works: (a) connects, (b) relaunches and must find the session.
STAGE_GROUPS=(
  # First on purpose: the run's gnome-keyring is shared by every stage, and
  # this is the one stage that needs it EMPTY (an imported profile has no
  # credential, so RomM's row must ask for the token). `run_group_attempt`
  # also clears the item when secret-tool is available, which is what makes
  # `e2e.sh welcome python-import` work too.
  "python-import:specs/python-import.spec.ts"
  # The first-run welcome (romm-storefront-plan Step 5) on a fresh profile:
  # the folder step, the storefront rows by name, RomM inline (a rejected
  # token, then the fixture token), Steam's form inline, Skip for now turning
  # into Continue, and Continue into the shell.
  "welcome:specs/welcome.spec.ts"
  # (a) connects RomM through the welcome, (b) relaunches and RomM's restore
  # finds the session, (c) a rejected token keeps the shell with Sign-in
  # expired.
  "connect-restore:specs/connect-restore-a.spec.ts specs/connect-restore-b.spec.ts specs/connect-restore-c.spec.ts"
  "library:specs/library.spec.ts specs/library-grid.spec.ts"
  # RomM as a storefront (romm-storefront-plan Step 3): (a) never connected,
  # nothing installed: no RomM group; (b) connected: Installed and the
  # platform rows, a platform merging server and installed games (NOT
  # LINKED, NOT ON ROMM); (c) relaunch, server unreachable: Installed only
  # with the ! flag and the Retry banner; (d) relaunch after Disconnect:
  # Installed only with the off flag. Its seed runs before every spec.
  "romm-library:specs/romm-library-a.spec.ts specs/romm-library-b.spec.ts specs/romm-library-c.spec.ts specs/romm-library-d.spec.ts"
  # RomM's Platforms and Collections (RommStorefront README § RomM ›
  # Platforms and Collections) on the shared fixtures' collections.json, a
  # fresh profile with Super Mario World installed (seed run once): (a) the
  # rail's Platforms and Collections rows (yours, the Public caption, the
  # friend's public one; the private stash and the virtual collection never
  # show nor are asked for), the Collections overview, a handmade, a smart
  # and a public collection, Collections folded while one shows; (b) a
  # relaunch keeps the fold, the Platforms overview, Disconnect falls back
  # to RomM › Installed.
  "romm-collections:specs/romm-collections-a.spec.ts specs/romm-collections-b.spec.ts"
  # The `discover` and `open-on` groups are gone with Discover and Open GRID
  # on (removed for now, 2026-11-17, pending the Discover rework).
  # install-c: Settings › Library — change the folder, Start fresh › Leave (Q2).
  "install:specs/install-a.spec.ts specs/install-b.spec.ts specs/install-c.spec.ts"
  "downloads:specs/downloads.spec.ts"
  "emulators:specs/emulators.spec.ts"
  "launch:specs/launch.spec.ts"
  "emulator-catalog:specs/emulator-catalog.spec.ts"
  # (b) Library › RomM › Emulators (RommStorefront README): the row, the
  # list, installs of an emulator and an Other file, uninstalls, and
  # Settings › Library's Config folder; (c) the same row and view in TV mode.
  "server-emulator:specs/server-emulator.spec.ts specs/romm-emulators.spec.ts specs/tv-romm-emulators.spec.ts"
  "cloud-saves:specs/cloud-saves.spec.ts"
  "images:specs/images-a.spec.ts specs/images-b.spec.ts"
  "ps3-install:specs/ps3-install.spec.ts"
  "content:specs/content.spec.ts"
  "native:specs/native.spec.ts"
  "firmware:specs/firmware.spec.ts"
  "updates:specs/updates.spec.ts"
  # Legacy library in, layout v2 out: the seed writes an UNVERSIONED config
  # and a flat library, and the spec reads the migrated tree off disk.
  "layout-migration:specs/layout-migration.spec.ts"
  # 9b: (a) Move existing files end to end, (b) resume an interrupted Copy
  # at startup, (c) the unreachable-library dialog's Relocate; 9c: (d)
  # moved-file detection (a moved game is re-pointed, a gone one is Missing
  # and Locate… finds its copy). Each spec
  # needs its own starting state, so its seed runs before every spec
  # (group_seeds_per_spec).
  "library-move:specs/library-move-a.spec.ts specs/library-move-b.spec.ts specs/library-move-c.spec.ts specs/library-move-d.spec.ts"
  # A 2500-game platform: covers load only near the visible area, a bounded
  # number at once, and the webview survives opening it (2026-10-20 crash).
  "large-platform:specs/large-platform.spec.ts"
  # First-run setup: a fresh profile connects, picks platforms in the
  # platform picker, and lands in the shell while their emulators install
  # from the mock forge (PCSX2, Redream). Its own fixtures: PS2, Dreamcast, a
  # platform with no emulator (Zeebo) and one only RetroArch serves (SNES).
  "first-run-setup:specs/first-run-setup.spec.ts"
  # Settings › Systems on a fresh profile: the first-run-setup fixtures plus
  # PS4 (fixtures-systems) and mock forge without the picker — row order,
  # picker groups, one-click and Download-pick installs, None and Installed
  # picks, the update check, ShadPS4 with its Qt launcher companion, the ⋯
  # menu near the bottom edge, two-click Remove, Install recommended (N) and
  # a manual add that sets no default.
  "systems:specs/systems.spec.ts"
  # Settings › Game stores' RomM card (romm-storefront-plan Step 4), on a
  # seeded profile past the welcome with RomM never connected: the cards by
  # name, the needs-RomM panels, a first connect from the card that opens
  # Choose your systems (first-run-setup fixtures, mock forge) and returns to
  # Game stores on Skip, Edit…, Reconnect, Can't reach and Retry, a 401
  # (Sign-in expired, the shell stays) and Sign in again…, and Disconnect.
  "settings-romm:specs/settings-romm.spec.ts"
  # Game backups (docs/superpowers/plans/2026-11-09-game-backups.md, Task
  # 21) on fake drives: every child folder of <data>/media is a mounted
  # drive (GRID_LAUNCHER_E2E_DRIVE_ROOTS, e2e feature only). (a) set up a
  # drive and back up two games with their emulator and firmware, (b) pull
  # the drive mid-backup, then plug it back in, (c) a fresh profile with
  # RomM never connected (the welcome's Skip for now) installs from a seeded
  # pack, (d) three installed games
  # (docs/superpowers/plans/2026-11-09-game-backups-local-copies.md §6.4)
  # are copied from this computer, one out of date, and one is restored
  # from the drive, (e) the same games backed up with RomM not connected
  # (docs/romm-storefront-plan.md Step 2), one restored. Seeded per spec.
  "backups:specs/backups-a.spec.ts specs/backups-b.spec.ts specs/backups-c.spec.ts specs/backups-d.spec.ts specs/backups-e.spec.ts"
  # TV mode's shell (docs/tv-mode/plan.md P5), on a profile past the welcome
  # with RomM not connected (seeded). A group whose name starts with `tv-` starts the app with
  # --tv (E2E_APP_ARGS, read by wdio.conf.ts); a spec opts out with an
  # `// e2e-app-args:` line. (a) --tv: bands, sizing, tabs, input, prompts and
  # assignments with injected controllers; (b) a desktop start: the TV button,
  # Switch to desktop mode on the same view; (c) a restart without --tv opens
  # the desktop; (d, P6) --tv again: overlays, the on-screen keyboard, the
  # Menu and the notification cards.
  "tv-shell:specs/tv-shell-a.spec.ts specs/tv-shell-b.spec.ts specs/tv-shell-c.spec.ts specs/tv-shell-d.spec.ts"
  # TV mode with RomM as a storefront (romm-storefront-plan Step 6) on the
  # Discover fixtures, --tv on a seeded profile whose welcome isn't done:
  # the welcome, the RomM sign-in page, Choose your systems, Library › RomM,
  # Settings › Game stores and the RomM page, Disconnect, needs-RomM; then
  # (tv-server's checks, the seed giving SNES a default emulator) the RomM
  # group's rows, a platform's header, search and X to install (Discover,
  # Search everything and Menu › Discover are removed for now, 2026-11-17). (b)
  # relaunches with the mock RomM dropping every request: Can't reach on the
  # rail, RomM › Installed's banner and Retry, the RomM page and Reconnect.
  "tv-romm:specs/tv-romm.spec.ts specs/tv-romm-b.spec.ts"
  # The same Platforms and Collections in TV mode (TVRommStorefront README
  # § Library › RomM › Platforms and Collections): (a) a desktop start
  # connects RomM on the romm-collections profile; (b) --tv: the rail with
  # its unfocusable PUBLIC caption, A folding Collections, Right into the
  # tiles, A on a tile opening the collection with focus in its grid, and
  # the collection headers' chips.
  "tv-romm-collections:specs/tv-romm-collections-a.spec.ts specs/tv-romm-collections-b.spec.ts"
  # TV mode's Library tab (docs/tv-mode/plan.md P8), RomM not connected
  # (seeded): three installed games on two platforms and a fake Backup drive
  # (<data>/media, like `backups`) with a two-game pack. The rail and its
  # folders, filtering at once, the header, sort, live search, Details,
  # Install from drive and an unplugged drive.
  "tv-library:specs/tv-library.spec.ts"
  # The Library rail's folding groups (RommStorefront README § Library rail ›
  # Folding groups) on the tv-library profile, desktop starts: (a) every group
  # open, RomM folded from its heading (flag, Installed count, holding the
  # selection), Enter / Space on Backup drives, each toggle written to
  # `[ui] rail_closed`; (b) relaunch: RomM still closed, then the TV button:
  # the same folder closed in TV mode, and A opens it in both.
  "rail-fold:specs/rail-fold-a.spec.ts specs/rail-fold-b.spec.ts"
  # TV mode's Details and its pages (docs/tv-mode/plan.md P9) on their own
  # fixtures (the cloud-saves games, a Windows game, a Nintendo 64 game with
  # no emulator) with saves that change when uploaded or deleted. (a)
  # connects on the desktop: Details' buttons, tabs, reading, the right
  # stick, Saves, Uninstall's confirmation, Playing and the gate; (b) --tv:
  # Link to a RomM game, Locate… through the folder browser, Game settings;
  # (c) --tv: the platform search rule and the
  # launch card's "Set up <Platform>"; (d) --tv: the media viewer's videos
  # (a trailer's offline fallback, a server video's seek and volume).
  "tv-details:specs/tv-details-a.spec.ts specs/tv-details-b.spec.ts specs/tv-details-c.spec.ts specs/tv-details-d.spec.ts"
  # TV mode's Downloads tab and Settings panes (docs/tv-mode/plan.md P10) on
  # the default fixtures with the `downloads` group's throttled content, so a
  # download stays in flight long enough to cancel. The spec connects on the
  # desktop and enters TV mode: Downloads' Cancel (asked first), Retry,
  # Dismiss and Y Clear completed with focus kept; the Settings rail, a
  # slider, Theme, Button prompts and assignments per injected controller,
  # Change library folder › Start fresh › Leave, and Game stores › RomM:
  # Edit sign-in… and Disconnect….
  "tv-settings:specs/tv-settings.spec.ts"
  # TV mode's Settings › Systems, System page and emulator form
  # (docs/tv-mode/plan.md P11) on the `systems` fixtures and the mock forge
  # (slowed while Install recommended runs, so "Installing N emulators…"
  # stays long enough to see). The spec connects on the desktop and enters
  # TV mode: row order and pills, Windows, a Download pick, the update
  # check, Remove, None, Add manually through the file-mode browser,
  # Install recommended with focus moving to the control in its place, and
  # a RomM platform header chip.
  "tv-systems:specs/tv-systems.spec.ts"
  # Systems and firmware without RomM (romm-storefront-plan Step 7), on a
  # profile that never connected RomM (seed/systems-local-seed.mjs): the
  # catalog systems with More systems, then Locate files with fake firmware
  # checked against the seed's test table (E2E_FIRMWARE_KNOWN) — installed
  # under its known name, a zip member, refusals and the folder count. The
  # tv- group does the same through the TV file browser's file mode.
  "systems-local:specs/systems-local.spec.ts"
  "tv-systems-local:specs/tv-systems-local.spec.ts"
  # Windowed TV grids (plan risk R8) on the 2500-game large-platform
  # fixtures: a RomM platform and a Library of 600 seeded installed games;
  # focus moves through them smoothly and covers load as they scroll in.
  "tv-large-platform:specs/tv-large-platform.spec.ts"
  # TV mode's startup screens (docs/tv-mode/plan.md P12) on the
  # first-run-setup fixtures and the mock forge, each spec on a profile of
  # its own (seeded per spec): (a) a fresh --tv start: the TV welcome, then
  # RomM's sign-in page through the on-screen keyboard (View pastes, a
  # rejected token comes back with the reason), then Choose your systems,
  # where Start skips; (b) an unreachable library: B does nothing, Relocate
  # through the folder browser, then the welcome; (c) Skip for now opens All
  # games with the Backup drive in the rail; (d) Install N emulators with the
  # setup card after a welcome connect; (e) the unreachable library's Close
  # sends the quit with no question.
  "tv-startup:specs/tv-startup-a.spec.ts specs/tv-startup-b.spec.ts specs/tv-startup-c.spec.ts specs/tv-startup-d.spec.ts specs/tv-startup-e.spec.ts"
  # TV mode's Game backups (docs/tv-mode/plan.md P13) on the `backups`
  # fixtures and fake drives (<data>/media), seeded per spec by
  # seed/backups-seed.mjs: (a) set up a drive with Start, RT select two
  # games, Y, Start backs them up, the Downloads rows; (b) the drive pulled
  # mid-backup; (c) RomM not connected: Install from drive with the
  # drive's emulator, Details from a drive, Remove from drive…; (d) Change…
  # refuses the last computer, Remove GRID files asks twice, Forget.
  "tv-backups:specs/tv-backups-a.spec.ts specs/tv-backups-b.spec.ts specs/tv-backups-c.spec.ts specs/tv-backups-d.spec.ts specs/tv-backups-e.spec.ts"
  # TV mode's layout sweep (docs/tv-mode/plan.md P14) on the `backups`
  # fixtures, the mock forge and a fake drive, seeded by backups-seed.mjs
  # `tv-layout` (backups-d's profile). A fresh --tv start: the welcome, its
  # storefronts and RomM's sign-in page, Choose your systems, then every tab, page and overlay, each at 1280x720,
  # 1920x1080 and 3840x2160 (E2E_WINDOW picks one size): no clipped focus
  # ring, no text under 0.85rem, no document scroll, the bands' rem heights.
  # E2E_TV_SCREENS=1 saves each screen under ctr-out/tv-screens/<size>/.
  "tv-layout:specs/tv-layout.spec.ts"
  # Game stores, GOG (docs/stores-phase1-plan.md package D) against the mock
  # GOG (mock-romm/mock-gog.mjs, every GOG host at one base through
  # GRID_LAUNCHER_E2E_GOG_BASE) and the fake gogdl (fake-tools/gogdl.mjs,
  # GRID_LAUNCHER_E2E_TOOL_GOGDL), on a profile past the welcome with RomM not connected, seeded
  # per spec by seed/gog-seed.mjs: (login) the login window signs in, is
  # cancelled, fails on the page and on the code, shows a network error and
  # takes TV mode's typed text; (secrets) after a login and an install no log
  # holds the fake store token.
  "gog:specs/gog-login.spec.ts specs/gog-secrets.spec.ts"
  # The welcome's GOG row on a fresh profile (seed/gog-seed.mjs writes no
  # config for it): the login window over the welcome, the connected row,
  # Continue into the Library with no emulator step.
  "gog-welcome:specs/gog-welcome.spec.ts"
  # Package E's desktop GOG specs, each on a profile of its own seeded by
  # seed/gog-seed.mjs: the connect form for the mock RomM (fixtures-gog: a
  # Linux platform whose archives hold a GOG .sh and an unrecognised .exe),
  # already signed in to GOG with two installed games. The variables they
  # read (E2E_GOG_INSTALLER_SH/_PKG, E2E_GOG_CONFLICT_KEY, E2E_GOG_ROMM_*) are
  # exported below. A spec file that is not in this checkout yet is skipped.
  "gog-library:specs/gog-library.spec.ts"
  "gog-cloud:specs/gog-cloud.spec.ts"
  "gog-offline:specs/gog-offline.spec.ts"
  # gog-romm-dlc: the game's own DLC files (RomM category `dlc`) install
  # after a fresh install, and Details' Install DLC adds the missing ones.
  "gog-romm-installer:specs/gog-romm-installer.spec.ts specs/gog-romm-dlc.spec.ts"
  "gog-backups:specs/gog-backups.spec.ts"
  # Package F's TV mode GOG specs (desktop start, then the TV button; see
  # their `// e2e-app-args:` line) on the same seeded profile. The app's HOME
  # is the stage's `home/`, so TV mode's folder browser opens its Downloads.
  "tv-gog:specs/tv-gog-a.spec.ts specs/tv-gog-b.spec.ts"
  # GOG Collections (GameStores README § Collections: Steam and GOG), seeded
  # per spec: (collections) the Collections row under Available, the tags A-Z
  # as GOG.com spells them with their counts, the overview's tiles and the
  # Galaxy line, a tag's games and its empty state, Lanternfall hidden on
  # GOG.com (the mock's /__e2e__/hide) and Refresh: Hidden games after a
  # hairline, the game gone from Available, its search and every tag, the
  # "1 hidden" chip opening Hidden games, Details' line and Open GOG.com
  # (recorded in E2E_OPENED_URLS_FILE); it leaves getFilteredProducts broken
  # for (fail): no tag list cached, "Couldn't load your collections", the
  # rail's "!", and Retry once the mock answers again.
  "gog-collections:specs/gog-collections.spec.ts specs/gog-collections-fail.spec.ts"
  # Game stores, Epic (docs/stores-phase2-plan.md "E2E plan") against the
  # mock Epic (mock-romm/mock-epic.mjs: the sign-in page, the launcher
  # redirect and the art at one base through GRID_LAUNCHER_E2E_EPIC_BASE)
  # and the fake legendary (fake-tools/legendary.mjs,
  # GRID_LAUNCHER_E2E_TOOL_LEGENDARY), on a profile past the welcome with RomM not connected,
  # seeded per spec by seed/epic-seed.mjs: (login) the login window signs
  # in, is cancelled, fails on the page and on the code, shows a network
  # error, refuses localhost and keeps pop-ups in itself; (secrets) after a
  # sign-in, an install, a launch and a cloud sync no log, payload or file
  # holds the fake store token. Package D's desktop specs and package E's TV
  # spec start signed in with two installed games (`epic-cloud` with a newer
  # cloud save). A spec file that is not in this checkout yet is skipped.
  "epic:specs/epic-login.spec.ts specs/epic-secrets.spec.ts"
  "epic-library:specs/epic-library.spec.ts"
  "epic-cloud:specs/epic-cloud.spec.ts"
  "tv-epic:specs/tv-epic.spec.ts"
  # Game stores, Amazon Games (docs/stores-phase3-plan.md "E2E plan") against
  # the mock Amazon (mock-romm/mock-amazon.mjs: the sign-in page nile's login
  # URL names, the finish redirect and the art at one base through
  # GRID_LAUNCHER_E2E_AMAZON_BASE) and the fake nile (fake-tools/nile.mjs,
  # GRID_LAUNCHER_E2E_TOOL_NILE), on a profile past the welcome with RomM not connected, seeded
  # per spec by seed/amazon-seed.mjs: (login) the window opens nile's login
  # URL, signs in, is cancelled, fails on the page and on the code, shows a
  # network error and loads Amazon's home page as an ordinary page;
  # (secrets) after a sign-in, an install, an update, a verify, a launch and
  # a Disconnect no log, payload or file holds the fake store token, and
  # nile's folder is owner-only. Package D's desktop and TV specs start
  # signed in with Fogline installed. A spec file that is not in this
  # checkout yet is skipped.
  "amazon:specs/amazon-login.spec.ts specs/amazon-secrets.spec.ts"
  "amazon-library:specs/amazon-library.spec.ts"
  "tv-amazon:specs/tv-amazon.spec.ts"
  # Game stores, Steam (docs/stores-phase4-plan.md "E2E plan") against the
  # mock Steam Web API (mock-romm/mock-steam.mjs: GetOwnedGames,
  # GetPlayerSummaries, GetItems and the art at one base through
  # GRID_LAUNCHER_E2E_STEAM_BASE), the fake Steam root
  # (fixtures-steam/, copied to <data>/steam by seed/steam-seed.mjs,
  # GRID_LAUNCHER_E2E_STEAM_ROOT) and the fake steam client
  # (fake-tools/steam.mjs, GRID_LAUNCHER_E2E_STEAM_EXE), on a profile past
  # the welcome with RomM not connected, seeded per spec: (connect) the client and the local
  # accounts, Test against every Web API answer, Connect, Remove key, Save,
  # Disconnect; (secrets, with RUST_LOG=debug) after a connect, a refresh,
  # an install, a launch, an uninstall and a Disconnect no log, event,
  # answer, file or page holds the fake Web API key or the Steam login name,
  # and the key reached only the mock's key calls. Package D's desktop and TV
  # specs start connected as SamPlays (they add the key through
  # helpers/steamSetup.ts `ensureSteamKey`). A spec file that is not in this
  # checkout yet is skipped.
  "steam:specs/steam-connect.spec.ts specs/steam-secrets.spec.ts"
  "steam-library:specs/steam-library.spec.ts"
  "tv-steam:specs/tv-steam.spec.ts"
  # Steam Collections (GameStores README § Collections: Steam and GOG), seeded
  # per spec with the key saved by the spec: no userdata folder for the
  # account ("Sign in to Steam on this computer", the rail's "!"), then the
  # fixture's collections file (helpers/steam.ts `installSteamCollections`):
  # the rail's Favorites (star), A-Z, the dynamic one's funnel and Hidden
  # games after a hairline; the overview's tiles and counts; Couch co-op's
  # "2 not shown"; the dynamic collection's chip and line; Signal Lost only in
  # Hidden games (gone from Available, All games and search; the "1 hidden"
  # chip and Details' line); Open Steam (the fake client's steam://nav/games);
  # the fold remembered; a broken file's "Couldn't read" and Retry.
  "steam-collections:specs/steam-collections.spec.ts"
  # TV mode's Steam Collections (TVStores README § Collections: Steam and
  # GOG), seeded per spec: the Steam folder's Collections row and its nested
  # rows, the overview, A on a tile into the collection's covers, Y Search,
  # the fold's A, holds, Hidden games with Open Steam, the "1 hidden" chip
  # and the game page's line, a broken file's "Couldn't read" and Retry.
  "tv-steam-collections:specs/tv-steam-collections.spec.ts"
  # Game stores, itch.io (docs/stores-itch-plan.md Phase 5) against the mock
  # itch.io (mock-romm/mock-itch.mjs: the OAuth authorize page and the covers
  # through GRID_LAUNCHER_E2E_ITCH_BASE) and the fake butlerd
  # (fake-tools/butler.mjs, GRID_LAUNCHER_E2E_TOOL_BUTLER). The app writes the
  # URL it would open in a browser to E2E_OPENED_URLS_FILE
  # (GRID_LAUNCHER_E2E_OPENED_URLS_FILE); a spec follows it to the mock and
  # the mock's redirect to GRID's real loopback listener. Seeded once per
  # group by seed/itch-seed.mjs (a profile used without a server, itch.io
  # not connected, the default compatibility tool GE-Proton9-20, umu-run /
  # wine stand-ins), so a group's later specs restart the app on what the
  # earlier ones left: (login) the browser sign-in, denied, cancelled, port
  # 41275 busy, the API key refused and accepted, Disconnect; (login-restart)
  # still connected after a restart, then butler's saved login set to fail;
  # (login-expired) Login expired, and a key signs in again; (library) the
  # owned list, installs of a Linux build, a Windows-only zip and a setup
  # program, Play, an update, uninstall, and an update after Disconnect and
  # a new sign-in; (secrets, with RUST_LOG=debug) no log, file or payload
  # holds the key, the OAuth code, the PKCE verifier or state, or butler's
  # RPC secret, and butler's folder is owner-only.
  "itch-login:specs/itch-login.spec.ts specs/itch-login-restart.spec.ts specs/itch-login-expired.spec.ts"
  "itch-library:specs/itch-library.spec.ts"
  "itch-secrets:specs/itch-secrets.spec.ts"
  # Collections (ItchStore README § Collections; docs/stores-itch-plan.md
  # "Collections contract"), seeded once: (collections) a browser sign-in's
  # "Collections need an API key" note, Use an API key and the card's key
  # form, "itch.io now uses your API key" · Show collections, the overview's
  # tiles, Cozy picks' counts and "1 not shown", Show games you don't own
  # (Glass Harbor NOT OWNED, Buy on itch.io recorded in
  # E2E_OPENED_URLS_FILE), the free Paper Kite installed through the Build
  # picker into itch.io › Installed; (restart) the switch is remembered.
  "itch-collections:specs/itch-collections.spec.ts specs/itch-collections-restart.spec.ts"
  # The game:view:uploads scope, seeded per spec: (a) a browser sign-in saves
  # today's scopes; (b, its saved scopes rewritten to the old ones by the
  # seed) Login expired without asking butler, and a browser sign-in again
  # asks for game:view:uploads; (c) still connected after a restart.
  "itch-rescope:specs/itch-rescope-a.spec.ts specs/itch-rescope-b.spec.ts specs/itch-rescope-c.spec.ts"
  # TV mode, seeded per spec: (tv-itch) Settings › Game stores › itch.io not
  # connected, port 41275 busy, the waiting page and B, the API key through
  # the masked on-screen keyboard, Available and the install page's Build
  # rows, a Linux build installed; (welcome, a profile whose welcome isn't
  # done) the welcome's itch.io row opens the itch.io page and the browser
  # sign-in connects.
  "tv-itch:specs/tv-itch.spec.ts specs/tv-itch-welcome.spec.ts"
  # TV mode's Collections, seeded once (a profile past the welcome): a
  # browser sign-in's note in the itch.io folder's Collections opens the API
  # key page; the key accepted, the overview's tiles, Cozy picks with its
  # chips, LT and its card, A on a NOT OWNED cover opening its page.
  "tv-itch-collections:specs/tv-itch-collections.spec.ts"
  # Measurement only, never part of a default run (OPT_IN_GROUPS): frame
  # times for load, scroll and hover on the same 2500-game platform, or on a
  # real server with E2E_LIVE_URL / E2E_LIVE_TOKEN / E2E_LIVE_PLATFORM.
  # BUILD.md "Performance probe" has how to run and read it.
  "large-platform-perf:specs/large-platform-perf.spec.ts"
  # Screenshots only, opt-in: the main views at background fade 0/30/60 in
  # both themes, under ctr-out/ui-screens/, against the mock or (with the
  # E2E_LIVE_* variables) a real server.
  "ui-screens:specs/ui-screens.spec.ts"
  # Screenshots only, opt-in: Choose your systems and every Settings page at
  # 1280x800 in both themes, under ctr-out/$E2E_SETTINGS_SHOTS (default
  # settings-screens/), on the first-run-setup fixtures and the mock forge.
  "settings-screens:specs/settings-screens.spec.ts"
)

# Groups that run only when named on the command line.
OPT_IN_GROUPS=(large-platform-perf ui-screens settings-screens)

# Run only the named groups by passing them as arguments, e.g.
# `scripts/e2e.sh library downloads` — already supported by the
# positional-arg filter below (group_matches). There is no separate
# E2E_ONLY variable; the positional form is the single way to select groups.

# Extra attempts for a failed group, each from a clean slate.
GROUP_RETRIES=1

die() { printf 'e2e: %s\n' "$*" >&2; exit 1; }
say() { printf '\n== %s\n' "$*"; }

# Identifies the e2e build: the config files that must be paired with the
# `e2e` cargo feature, plus the build command itself. Deliberately NOT the git
# HEAD — committing a spec file must not force a pointless rebuild.
build_fingerprint() {
  cat "$APP_DIR/src-tauri/tauri.conf.json" "$APP_DIR/src-tauri/tauri.e2e.conf.json" 2>/dev/null |
    sha256sum | cut -d' ' -f1
}

# ---------------------------------------------------------------------------
# Outer pass: preflight, build, then re-exec inside a private D-Bus session.
# ---------------------------------------------------------------------------
if [[ "${E2E_INNER:-}" != "1" ]]; then
  missing=()
  # sqlite3 is the `launch` group's seed-script dependency (see
  # seed_script_for_group / e2e/seed/launch-seed.mjs) — it writes
  # grid-launcher.db directly, matching the schema in
  # crates/grid-core/src/library/registry.rs, rather than going through the
  # UI (Ruling A in task-7-brief.md).
  for tool in xvfb-run dbus-run-session gnome-keyring-daemon node npm sqlite3; do
    command -v "$tool" >/dev/null 2>&1 || missing+=("$tool")
  done
  if (( ${#missing[@]} > 0 )); then
    printf 'e2e: missing prerequisite(s): %s\n' "${missing[*]}" >&2
    printf 'e2e: install them with:\n' >&2
    printf '  sudo dnf install -y xorg-x11-server-Xvfb dbus-daemon gnome-keyring nodejs npm sqlite\n' >&2
    exit 2
  fi

  if [[ "${E2E_SKIP_BUILD:-}" == "1" ]]; then
    # This skips the frontend build too, and nothing below detects a stale
    # `dist/`: the stamp checks only guard the Rust binary. Use it ONLY when
    # nothing under app/src or the Rust crates has changed since the
    # last full run, or the suite silently tests the previous frontend.
    #
    # A debug binary at this path proves nothing on its own: a plain
    # `cargo build -p app` writes the same file WITHOUT the e2e feature, and
    # the resulting run fails opaquely (the embedded WebDriver server never
    # comes up, so wdio just times out). Trust the stamp, not the binary.
    [[ -x "$APP_BINARY" ]] || die "no app binary at $APP_BINARY — run without E2E_SKIP_BUILD=1"
    if [[ ! -f "$BUILD_STAMP" ]]; then
      printf 'e2e: %s was not produced by this script (no build stamp).\n' "$APP_BINARY" >&2
      printf 'e2e: rerun without E2E_SKIP_BUILD=1.\n' >&2
      exit 2
    fi
    if [[ "$APP_BINARY" -nt "$BUILD_STAMP" ]]; then
      printf 'e2e: %s is newer than its e2e build stamp — it was rebuilt\n' "$APP_BINARY" >&2
      printf 'e2e: outside this script (probably without --features e2e).\n' >&2
      printf 'e2e: rerun without E2E_SKIP_BUILD=1.\n' >&2
      exit 2
    fi
    if ! grep -qx "fingerprint=$(build_fingerprint)" "$BUILD_STAMP" 2>/dev/null; then
      printf 'e2e: the Tauri config changed since the stamped e2e build.\n' >&2
      printf 'e2e: rerun without E2E_SKIP_BUILD=1.\n' >&2
      exit 2
    fi
  else
    if [[ ! -d "$APP_DIR/node_modules" ]]; then
      say "installing app dependencies"
      # `npx tauri build` below resolves `tauri` from app/node_modules; with
      # that directory missing (a fresh CI checkout) npx instead fetches
      # whatever the npm registry's unscoped `tauri` package is — an
      # unrelated, ancient v1 CLI — and the build fails confusingly far from
      # its real cause. Install first, same as the e2e/ deps just above.
      if [[ -f "$APP_DIR/package-lock.json" ]]; then
        ( cd "$APP_DIR" && npm ci --no-audit --no-fund ) || die "npm ci failed"
      else
        ( cd "$APP_DIR" && npm install --no-audit --no-fund ) || die "npm install failed"
      fi
    fi

    say "building the e2e app binary"
    # The ONLY supported e2e build. The cargo feature and the merge config are
    # a pair and must never be used apart:
    #   --features e2e        links tauri-plugin-wdio{,-webdriver} AND makes
    #                         build.rs glob capabilities/e2e.json
    #   --config ...e2e.conf  selects that capability at runtime and turns on
    #                         withGlobalTauri
    # Feature without config => "capability with identifier e2e not found".
    # Config without feature  => the same, from the other direction.
    # VITE_E2E=1 reaches the beforeBuildCommand (vite build) by inheritance
    # and is what pulls @wdio/tauri-plugin into the frontend bundle.
    rm -f "$BUILD_STAMP"
    ( cd "$APP_DIR" && VITE_E2E=1 npx tauri build \
        $E2E_DEBUG_FLAG --no-bundle --features e2e --config src-tauri/tauri.e2e.conf.json ) \
      || die "build failed"
    [[ -x "$APP_BINARY" ]] || die "the build reported success but $APP_BINARY is missing"
    {
      printf 'fingerprint=%s\n' "$(build_fingerprint)"
      printf 'git_head=%s\n' "$(git -C "$REPO_DIR" rev-parse HEAD 2>/dev/null || echo unknown)"
      printf 'built_at=%s\n' "$(date -Is)"
      printf 'command=VITE_E2E=1 npx tauri build %s --no-bundle --features e2e --config src-tauri/tauri.e2e.conf.json\n' "$E2E_DEBUG_FLAG"
    } > "$BUILD_STAMP"
  fi

  if [[ ! -d "$E2E_DIR/node_modules" ]]; then
    say "installing e2e dependencies"
    if [[ -f "$E2E_DIR/package-lock.json" ]]; then
      ( cd "$E2E_DIR" && npm ci --no-audit --no-fund ) || die "npm ci failed"
    else
      ( cd "$E2E_DIR" && npm install --no-audit --no-fund ) || die "npm install failed"
    fi
  fi

  RUN_DIR="$(mktemp -d -t grid-e2e-XXXXXXXX)"
  # Everything downstream — the teardown trap included — trusts RUN_DIR to be
  # a specific, freshly created directory before it ever greps /proc or runs
  # `rm -rf` on it. An empty or unexpected RUN_DIR (mktemp failing without a
  # nonzero exit under `set -o pipefail`-less command substitution, or some
  # future refactor) must be caught HERE, before the dbus-run-session re-exec
  # installs the cleanup trap — not discovered later as a sweep that kills
  # every readable /proc/*/environ matching an empty string, or an `rm -rf ""`
  # that resolves relative to the caller's cwd.
  if [[ -z "$RUN_DIR" || ! -d "$RUN_DIR" || "$RUN_DIR" != /tmp/grid-e2e-* ]]; then
    printf 'e2e: mktemp did not produce a usable run directory (got: %q)\n' "${RUN_DIR:-}" >&2
    exit 2
  fi
  export E2E_RUN_DIR="$RUN_DIR"
  # gnome-keyring stores its keyring files under XDG_DATA_HOME, and its control
  # socket under XDG_RUNTIME_DIR. Redirecting BOTH into the run directory keeps
  # the throwaway "test"-password keyring out of ~/.local/share/keyrings and
  # keeps its socket out of /run/user/$UID, where a surviving daemon could
  # otherwise hijack the real session's unlocks. XDG_CACHE_HOME is redirected
  # too — WebKit writes its disk cache there, the last real-home write path
  # left otherwise.
  export XDG_DATA_HOME="$RUN_DIR/xdg-data"
  export XDG_RUNTIME_DIR="$RUN_DIR/xdg-runtime"
  export XDG_CACHE_HOME="$RUN_DIR/xdg-cache"
  mkdir -p "$XDG_DATA_HOME" "$XDG_RUNTIME_DIR" "$XDG_CACHE_HOME"
  chmod 700 "$XDG_RUNTIME_DIR"
  export E2E_APP_BINARY="$APP_BINARY"
  export E2E_INNER=1
  exec dbus-run-session -- "${BASH_SOURCE[0]}" "$@"
fi

# ---------------------------------------------------------------------------
# Inner pass: private D-Bus session is live. Unlock a keyring, run the stages.
# ---------------------------------------------------------------------------
RUN_DIR="$E2E_RUN_DIR"
LOG_DIR="$RUN_DIR/logs"
mkdir -p "$LOG_DIR"
mock_pid=""
forge_pid=""
gog_pid=""
epic_pid=""
amazon_pid=""
steam_pid=""
itch_pid=""
# Set by the INT/TERM handler below so cleanup() can force a nonzero exit
# even when the interrupted command itself happened to leave $? at 0.
signal_caught=""

# The process sweep below matches by substring against every readable
# /proc/*/environ on the system, and cleanup() runs `rm -rf "$RUN_DIR"` — an
# empty or malformed RUN_DIR would turn the first into "kill every process
# whose environment is readable" and the second into an accidental `rm -rf`
# of an unintended path. Both must refuse to act unless RUN_DIR still looks
# like the one mktemp created for this run.
run_dir_is_safe() {
  [[ -n "$RUN_DIR" && -d "$RUN_DIR" && "$RUN_DIR" == /tmp/grid-e2e-* ]]
}

# GTK picks its backend by probing: with WAYLAND_DISPLAY set it connects to
# the session's real compositor through XDG_RUNTIME_DIR and ignores DISPLAY
# entirely — so the app would render on the developer's actual desktop instead
# of inside Xvfb, and it panics outright ("Failed to initialize GTK") once
# XDG_RUNTIME_DIR is redirected and that socket is gone. Pin the X11 backend
# and hide the Wayland socket so the run is genuinely headless.
unset WAYLAND_DISPLAY
export GDK_BACKEND=x11

# The startup Python-config importer reads `~/.grid-launcher/config.json`
# unless GRID_LAUNCHER_PYTHON_CONFIG names a different file (app
# python_import::python_config_path). Every stage gets a path that does not
# exist, so a throwaway profile can never import a developer's real Python
# settings; the `python-import` group overrides it with its own fixture.
export GRID_LAUNCHER_PYTHON_CONFIG="/nonexistent/python-config.json"

# Never signal ourselves or anything we are running inside.
protected_pids() {
  local p=$$
  while [[ -n "$p" && "$p" != "0" && "$p" != "1" ]]; do
    printf '%s\n' "$p"
    p="$(ps -o ppid= -p "$p" 2>/dev/null | tr -d ' ')"
  done
}

# D-Bus activates helpers inside the private bus (xdg-desktop-portal-*,
# ksecretd, gnome-keyring-daemon) that are children of the bus, not of this
# script, and they survive `dbus-run-session` returning. They all inherit
# XDG_DATA_HOME/XDG_RUNTIME_DIR/E2E_RUN_DIR pointing at this run's unique
# mktemp directory, so that path is a reliable marker for "belongs to this
# run" — safer than a process-group kill, which misses them entirely.
kill_run_processes() {
  local sig="$1" p protected
  if ! run_dir_is_safe; then
    printf 'e2e: refusing to sweep processes — RUN_DIR is not a valid e2e run directory (%q)\n' "${RUN_DIR:-}" >&2
    return 1
  fi
  protected="$(protected_pids)"
  for p in /proc/[0-9]*; do
    p="${p#/proc/}"
    printf '%s\n' "$protected" | grep -qx "$p" && continue
    [[ -r "/proc/$p/environ" ]] || continue
    if grep -qzF -- "$RUN_DIR" "/proc/$p/environ" 2>/dev/null; then
      kill "-$sig" "$p" 2>/dev/null
    fi
  done
  return 0
}

stop_mock() {
  [[ -n "$mock_pid" ]] || return 0
  kill -TERM "$mock_pid" 2>/dev/null
  wait "$mock_pid" 2>/dev/null
  mock_pid=""
}

stop_forge() {
  [[ -n "$forge_pid" ]] || return 0
  kill -TERM "$forge_pid" 2>/dev/null
  wait "$forge_pid" 2>/dev/null
  forge_pid=""
}

stop_gog() {
  [[ -n "$gog_pid" ]] || return 0
  kill -TERM "$gog_pid" 2>/dev/null
  wait "$gog_pid" 2>/dev/null
  gog_pid=""
}

stop_epic() {
  [[ -n "$epic_pid" ]] || return 0
  kill -TERM "$epic_pid" 2>/dev/null
  wait "$epic_pid" 2>/dev/null
  epic_pid=""
}

stop_amazon() {
  [[ -n "$amazon_pid" ]] || return 0
  kill -TERM "$amazon_pid" 2>/dev/null
  wait "$amazon_pid" 2>/dev/null
  amazon_pid=""
}

stop_steam() {
  [[ -n "$steam_pid" ]] || return 0
  kill -TERM "$steam_pid" 2>/dev/null
  wait "$steam_pid" 2>/dev/null
  steam_pid=""
}

stop_itch() {
  [[ -n "$itch_pid" ]] || return 0
  kill -TERM "$itch_pid" 2>/dev/null
  wait "$itch_pid" 2>/dev/null
  itch_pid=""
}

cleanup() {
  local rc=$?
  trap - EXIT INT TERM
  # An interrupted foreground command can still leave $? at 0 (e.g. the
  # signal arrived between commands), which would otherwise report success
  # for a run the user or CI killed on purpose.
  if [[ -n "$signal_caught" && "$rc" == "0" ]]; then
    case "$signal_caught" in
      INT) rc=130 ;;
      TERM) rc=143 ;;
      *) rc=1 ;;
    esac
  fi
  stop_mock
  stop_forge
  stop_gog
  stop_epic
  stop_amazon
  stop_steam
  stop_itch
  if run_dir_is_safe; then
    kill_run_processes TERM
    sleep 1
    kill_run_processes KILL
    sleep 1
  else
    printf 'e2e: RUN_DIR (%q) failed validation — skipping the process sweep and directory removal\n' "${RUN_DIR:-}" >&2
  fi
  if [[ "${E2E_KEEP:-}" == "1" ]]; then
    printf 'e2e: run directory kept at %s\n' "$RUN_DIR"
  elif (( rc != 0 )); then
    printf 'e2e: logs kept in %s\n' "$LOG_DIR" >&2
  elif run_dir_is_safe; then
    # Retry: a helper that ignored SIGTERM can recreate its data directory
    # after the first rm, which is how stale run dirs used to pile up.
    local i
    for i in 1 2 3; do
      rm -rf "$RUN_DIR"
      [[ -e "$RUN_DIR" ]] || break
      kill_run_processes KILL
      sleep 1
    done
    [[ -e "$RUN_DIR" ]] && printf 'e2e: warning: could not remove %s\n' "$RUN_DIR" >&2
  fi
  exit $rc
}
on_signal() {
  signal_caught="$1"
  cleanup
}
trap cleanup EXIT
trap 'on_signal INT' INT
trap 'on_signal TERM' TERM

say "unlocking a throwaway gnome-keyring"
echo -n 'test' | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1 \
  || die "gnome-keyring-daemon --unlock failed"

selected=("$@")
failed_groups=()
ran_any=0

group_matches() {
  local want
  if (( ${#selected[@]} == 0 )); then
    for want in "${OPT_IN_GROUPS[@]}"; do [[ "$want" == "$1" ]] && return 1; done
    return 0
  fi
  for want in "${selected[@]}"; do [[ "$want" == "$1" ]] && return 0; done
  return 1
}

dump_failure() {
  local stage="$1" wdio_log="$2" mock_log="$3" request_log="$4" wdio_out_dir="$5"
  local forge_log="${6:-}" forge_request_log="${7:-}"
  printf '\n---- FAILURE: stage %s ----\n' "$stage" >&2
  printf '\n-- wdio output (last 150 lines)\n' >&2
  tail -n 150 "$wdio_log" >&2 2>/dev/null || printf '(no wdio log)\n' >&2
  # The app's own stdout/stderr, forwarded by the tauri service's
  # captureBackendLogs/captureFrontendLogs and tagged [Tauri:Backend:N] /
  # [Tauri:Frontend:N]. Pulled out on their own because the same files also
  # hold thousands of lines of WebDriver protocol chatter that would bury them.
  printf '\n-- app stdout/stderr forwarded by the tauri service\n' >&2
  if [[ -d "$wdio_out_dir" ]] && compgen -G "$wdio_out_dir/*.log" >/dev/null; then
    if ! grep -hE '\[Tauri:(Backend|Frontend):[0-9]+\]' "$wdio_out_dir"/*.log >&2; then
      printf '(the app emitted nothing — it may have failed before starting)\n' >&2
    fi
    printf '\n-- wdio service/driver logs (tail of each file in %s)\n' "$wdio_out_dir" >&2
    local f
    for f in "$wdio_out_dir"/*.log; do
      printf '\n[%s]\n' "$(basename "$f")" >&2
      tail -n 40 "$f" >&2
    done
  else
    printf '(no wdio output-dir logs at %s)\n' "$wdio_out_dir" >&2
  fi
  printf '\n-- mock server stderr/stdout (last 40 lines)\n' >&2
  tail -n 40 "$mock_log" >&2 2>/dev/null || printf '(no mock log)\n' >&2
  printf '\n-- mock request log\n' >&2
  if [[ -s "$request_log" ]]; then cat "$request_log" >&2; else printf '(no requests recorded)\n' >&2; fi
  # Only the groups that run a mock forge (group_needs_forge) have these.
  if [[ -n "$forge_log" ]]; then
    printf '\n-- mock forge stderr/stdout (last 40 lines)\n' >&2
    tail -n 40 "$forge_log" >&2 2>/dev/null || printf '(no forge log)\n' >&2
    printf '\n-- mock forge request log\n' >&2
    if [[ -s "$forge_request_log" ]]; then
      cat "$forge_request_log" >&2
    else
      printf '(no forge requests recorded)\n' >&2
    fi
  fi
  printf '\n---- end failure dump for %s ----\n\n' "$stage" >&2
}

# Extra CLI args for this group's mock server instance. Only `downloads`
# needs a throttled content endpoint (100ms per ~20KB chunk — see
# mock-romm/server.mjs — comfortable against the "Big Arcade Game" fixture
# for a real, cancellable in-flight download); every other group gets the
# plain, unthrottled server so its installs stay fast.
mock_args_for_group() {
  case "$1" in
    downloads|tv-settings) printf -- '--throttle-ms 100' ;;
    # A fixture set of its own, with the "Sony PlayStation 2" platform the
    # catalog spec needs (PCSX2's platform_keywords match it). Kept separate
    # from e2e/fixtures so the shared set — and every assertion the other
    # groups and mock-romm/server.test.mjs make about it — stays untouched.
    emulator-catalog) printf -- '--fixtures-dir fixtures-emulator-catalog' ;;
    first-run-setup|settings-screens|tv-startup|settings-romm) printf -- '--fixtures-dir fixtures-first-run-setup' ;;
    # The first-run-setup set plus a "Sony PlayStation 4", whose ShadPS4
    # installs with its Qt launcher companion from the mock forge.
    systems|tv-systems) printf -- '--fixtures-dir fixtures-systems' ;;
    tv-romm) printf -- '--fixtures-dir fixtures-discover' ;;
    tv-details) printf -- '--fixtures-dir fixtures-tv-details --stateful-saves' ;;
    # An "Emulators" platform with one package (rom 801) that zips the mock
    # forge's PCSX2 AppImage stub, plus a PS2 platform for the defaults.
    server-emulator) printf -- '--fixtures-dir fixtures-server-emulator' ;;
    # A fixture set with three installed games and seeded server save
    # records (e2e/fixtures-cloud-saves/saves.json) the default set has no
    # equivalent for. Kept separate for the same reason as
    # fixtures-emulator-catalog above.
    cloud-saves) printf -- '--fixtures-dir fixtures-cloud-saves' ;;
    # The four milestone-8 install-specials groups. Each needs a platform
    # name the shared fixture set does not have — "PlayStation 3",
    # "PlayStation 4"/"Xbox 360", "Windows", "PlayStation"/"PlayStation 3" —
    # because grid-core routes these installs on the platform NAME
    # (library/platforms.rs). None is throttled server-wide: the one
    # deliberately slow download in the set (the `native` group's cancel
    # smoke) carries its own `e2e_throttle` on the fixture file entry, so
    # every other install in that group still runs at full speed.
    ps3-install) printf -- '--fixtures-dir fixtures-ps3-install' ;;
    content) printf -- '--fixtures-dir fixtures-content' ;;
    native) printf -- '--fixtures-dir fixtures-native' ;;
    firmware) printf -- '--fixtures-dir fixtures-firmware' ;;
    # A fixture set whose rom details are shaped to produce one update of
    # each kind (a timestamp-driven SNES one, a version-tag-driven Windows
    # one) plus two negatives — including rom 804, which is deliberately
    # ABSENT from rom-details.json so the mock answers 404 and the check
    # treats it as "no update".
    updates) printf -- '--fixtures-dir fixtures-updates' ;;
    # PlayStation 2 games (one multi-file, four whose files carry their own
    # `e2e_throttle` for the removal mid-backup), PS2 firmware, and an
    # Emulators platform whose `ps2` folder has PCSX2 builds for Linux and
    # Windows, so a backup never needs a forge.
    backups|tv-backups|tv-layout) printf -- '--fixtures-dir fixtures-backups' ;;
    # The GOG stages: a Linux platform whose archives hold GOG installers.
    gog|gog-*|tv-gog) printf -- '--fixtures-dir fixtures-gog' ;;
    # One "Arcade" platform of 2500 generated ROMs (`e2e_synthetic` in
    # roms.json; see mock-romm/server.mjs), with covers that take 40ms each
    # like a remote server's.
    large-platform|large-platform-perf|tv-large-platform) printf -- '--fixtures-dir fixtures-large-platform --cover-delay-ms 40' ;;
    *) printf '' ;;
  esac
}

# Stage groups that need the mock forge (mock-romm/mock-forge.mjs): the app,
# built with the `e2e` cargo feature, redirects every forge request to
# $GRID_LAUNCHER_E2E_FORGE_BASE (launch/forge.rs `effective_url`), so an
# emulator install can resolve and download without touching github.com.
# `updates` needs it for a different reason than `emulator-catalog`: the
# launcher's own self-update check (app_update.rs) asks GitHub for
# `Sixdd6/grid-launcher`'s latest release through the same ForgeClient, so
# the same redirect points it at the mock forge's release route.
# Where the groups that run no mock forge point forge requests: a loopback
# port nothing listens on, so a request fails at once and never leaves the
# machine.
DEAD_FORGE_URL="http://127.0.0.1:9"

# Stage groups that run the mock GOG (mock-romm/mock-gog.mjs). Every other
# group points GOG at the dead loopback address, so no e2e run reaches GOG.
group_needs_gog() {
  [[ "$1" == "gog" || "$1" == gog-* || "$1" == tv-gog* ]]
}

# Stage groups that run the mock Epic (mock-romm/mock-epic.mjs) and the fake
# legendary. Every other group points Epic at the dead loopback address.
group_needs_epic() {
  [[ "$1" == "epic" || "$1" == epic-* || "$1" == tv-epic* ]]
}

# Stage groups that run the mock Amazon (mock-romm/mock-amazon.mjs) and the
# fake nile. Every other group points Amazon at the dead loopback address.
group_needs_amazon() {
  [[ "$1" == "amazon" || "$1" == amazon-* || "$1" == tv-amazon* ]]
}

# Stage groups that run the mock Steam Web API (mock-romm/mock-steam.mjs),
# the fake Steam root and the fake steam client. Every other group points
# Steam at the dead loopback address and gives the app no Steam root (the
# e2e build then reads none, so no real Steam on the runner leaks in).
group_needs_steam() {
  [[ "$1" == "steam" || "$1" == steam-* || "$1" == tv-steam* ]]
}

# Stage groups that run the mock itch.io (mock-romm/mock-itch.mjs) and the
# fake butler. Every other group points itch at the dead loopback address.
# The desktop groups are itch-login, itch-library, itch-secrets,
# itch-collections and itch-rescope; tv-itch and tv-itch-collections come
# with TV mode's itch.io screens.
group_needs_itch() {
  [[ "$1" == "itch" || "$1" == itch-* || "$1" == tv-itch* ]]
}

group_needs_forge() {
  [[ "$1" == "emulator-catalog" || "$1" == "updates" || "$1" == "first-run-setup" || "$1" == "settings-romm" || "$1" == "systems" || "$1" == "tv-systems" || "$1" == "settings-screens" || "$1" == "tv-startup" || "$1" == "tv-layout" ]]
}

# The `launch` group's data dir is pre-seeded (Ruling A, task-7-brief.md):
# config.toml, grid-launcher.db, the "installed" ROM file, and the emulator
# stub scripts are all written by this Node script BEFORE the app starts, so
# launch.spec.ts never has to install anything through the UI (Task 6
# already covers that flow). Every other group starts from a bare data dir.
seed_script_for_group() {
  case "$1" in
    launch) printf '%s' "$E2E_DIR/seed/launch-seed.mjs" ;;
    # Their systems set to None, so Details' Install brings no emulator.
    install|downloads) printf '%s' "$E2E_DIR/seed/no-emulator-seed.mjs" ;;
    romm-library) printf '%s' "$E2E_DIR/seed/romm-library-seed.mjs" ;;
    romm-collections|tv-romm-collections) printf '%s' "$E2E_DIR/seed/romm-collections-seed.mjs" ;;
    emulator-catalog) printf '%s' "$E2E_DIR/seed/emulator-catalog-seed.mjs" ;;
    cloud-saves) printf '%s' "$E2E_DIR/seed/cloud-saves-seed.mjs" ;;
    images) printf '%s' "$E2E_DIR/seed/images-seed.mjs" ;;
    ps3-install) printf '%s' "$E2E_DIR/seed/ps3-install-seed.mjs" ;;
    content) printf '%s' "$E2E_DIR/seed/content-seed.mjs" ;;
    native) printf '%s' "$E2E_DIR/seed/native-seed.mjs" ;;
    firmware) printf '%s' "$E2E_DIR/seed/firmware-seed.mjs" ;;
    systems-local|tv-systems-local) printf '%s' "$E2E_DIR/seed/systems-local-seed.mjs" ;;
    updates) printf '%s' "$E2E_DIR/seed/updates-seed.mjs" ;;
    layout-migration) printf '%s' "$E2E_DIR/seed/layout-migration-seed.mjs" ;;
    library-move) printf '%s' "$E2E_DIR/seed/library-move-seed.mjs" ;;
    backups|tv-backups|tv-layout) printf '%s' "$E2E_DIR/seed/backups-seed.mjs" ;;
    tv-shell) printf '%s' "$E2E_DIR/seed/tv-shell-seed.mjs" ;;
    settings-romm) printf '%s' "$E2E_DIR/seed/settings-romm-seed.mjs" ;;
    tv-romm) printf '%s' "$E2E_DIR/seed/tv-romm-seed.mjs" ;;
    tv-library|rail-fold) printf '%s' "$E2E_DIR/seed/tv-library-seed.mjs" ;;
    tv-details) printf '%s' "$E2E_DIR/seed/tv-details-seed.mjs" ;;
    tv-settings) printf '%s' "$E2E_DIR/seed/tv-settings-seed.mjs" ;;
    tv-large-platform) printf '%s' "$E2E_DIR/seed/tv-large-platform-seed.mjs" ;;
    tv-startup) printf '%s' "$E2E_DIR/seed/tv-startup-seed.mjs" ;;
    gog|gog-*|tv-gog) printf '%s' "$E2E_DIR/seed/gog-seed.mjs" ;;
    epic|epic-*|tv-epic) printf '%s' "$E2E_DIR/seed/epic-seed.mjs" ;;
    amazon|amazon-*|tv-amazon) printf '%s' "$E2E_DIR/seed/amazon-seed.mjs" ;;
    steam|steam-*|tv-steam|tv-steam-*) printf '%s' "$E2E_DIR/seed/steam-seed.mjs" ;;
    # Once per group, not per spec (tv-itch excepted): itch-login's later
    # specs restart the app on what the first one left.
    itch|itch-*|tv-itch|tv-itch-collections) printf '%s' "$E2E_DIR/seed/itch-seed.mjs" ;;
    *) printf '' ;;
  esac
}

# A group listed here runs its seed script before EVERY spec instead of once
# before the first, as `node <seed> <data-dir> <spec base name>` (e.g.
# `library-move-b`). The specs of such a group share the data directory and
# the run's keyring, but each starts the app on the state its own seed
# variant writes.
group_seeds_per_spec() {
  [[ "$1" == "library-move" || "$1" == "romm-library" || "$1" == "backups" || "$1" == "tv-startup" || "$1" == "tv-backups" || "$1" == "tv-layout" || "$1" == gog || "$1" == gog-* || "$1" == tv-gog || "$1" == epic || "$1" == epic-* || "$1" == tv-epic || "$1" == amazon || "$1" == amazon-* || "$1" == tv-amazon || "$1" == steam || "$1" == steam-* || "$1" == tv-steam || "$1" == tv-steam-* || "$1" == tv-itch || "$1" == itch-rescope ]]
}

# Runs every spec of one group against a freshly created data dir and mock.
# Sets attempt_failed_stage / attempt_failed_log / attempt_out_dir on failure.
run_group_attempt() {
  local name="$1" specs="$2" attempt="$3"
  local data_dir="$RUN_DIR/$name/attempt-$attempt/data"
  attempt_failed_stage=""
  attempt_failed_log=""
  attempt_out_dir=""
  mkdir -p "$data_dir"

  # Set before the seed step (not just before the mock starts) so a seed
  # failure still leaves dump_failure() something meaningful — not a stale
  # log path left over from a previous group/attempt.
  attempt_mock_log="$LOG_DIR/$name-attempt-$attempt.mock.log"
  attempt_request_log="$E2E_DIR/last-run-requests.log"
  rm -f "$attempt_request_log" "$attempt_mock_log"
  # Empty for a group that runs no forge; dump_failure() skips its section.
  attempt_forge_log=""
  attempt_forge_request_log=""

  local seed_script
  seed_script="$(seed_script_for_group "$name")"
  if [[ -n "$seed_script" ]] && ! group_seeds_per_spec "$name"; then
    if ! node "$seed_script" "$data_dir" >"$attempt_mock_log" 2>&1; then
      printf 'e2e: seed script failed for stage %s\n' "$name" >&2
      tail -n 40 "$attempt_mock_log" >&2
      attempt_failed_stage="$name (seed script)"
      return 1
    fi
  fi

  local mock_args
  mock_args="$(mock_args_for_group "$name")"
  # Append (>>), not overwrite (>): the seed script above already wrote into
  # this same log file for a seeded group, and a plain `>` here would
  # silently discard that seed output right before a failure dump goes
  # looking for it.
  # shellcheck disable=SC2086 # mock_args is a small, script-controlled word list
  ( cd "$E2E_DIR" && exec node mock-romm/server.mjs --port 0 $mock_args ) >>"$attempt_mock_log" 2>&1 &
  mock_pid=$!

  local mock_url="" _
  for _ in $(seq 1 100); do
    mock_url="$(sed -n 's/.*listening at \(http[^ ]*\).*/\1/p' "$attempt_mock_log" 2>/dev/null | head -n1)"
    [[ -n "$mock_url" ]] && break
    kill -0 "$mock_pid" 2>/dev/null || break
    sleep 0.1
  done
  if [[ -z "$mock_url" ]]; then
    printf 'e2e: mock server did not report a URL\n' >&2
    tail -n 40 "$attempt_mock_log" >&2
    stop_mock
    attempt_failed_stage="$name (mock server)"
    return 1
  fi
  printf 'e2e: mock RomM at %s, data dir %s\n' "$mock_url" "$data_dir"

  # The `python-import` group is the only stage that gives the app something
  # to import. The fixture is written HERE rather than in a seed script
  # because `server_url` has to be this attempt's mock URL, which does not
  # exist until the server above is listening. It carries no `api_token` and
  # no RetroAchievements keys — the importer has no field for them, and
  # check_secret_hygiene.sh must stay clean.
  local python_config=""
  if [[ "$name" == "python-import" ]]; then
    # The keyring item is keyed by a FIXED service/account
    # (crates/grid-core/src/secrets.rs), so a credential an earlier group
    # saved into this run's shared gnome-keyring would let the app
    # reconnect and never ask for the token this stage asserts on.
    # Best effort — the group is also listed first, which covers a machine
    # with no secret-tool installed.
    if command -v secret-tool >/dev/null 2>&1; then
      secret-tool clear service grid-launcher username romm-credential >/dev/null 2>&1 || true
    fi
    python_config="$RUN_DIR/$name/attempt-$attempt/python-config.json"
    # Q4: three rows carry no rom id. "Super Mario World" has exactly one
    # match on the mock (rom 101), so the relink pass after connect links
    # it; "Mystery Cart" has none, so Details offers "Link to server game";
    # "Old Demo" is removed from the library and its folder (made here,
    # outside the library so the layout migration leaves it alone) stays.
    mkdir -p "$data_dir/kept/Old Demo"
    # A Python user's library folder exists on the machine they import on.
    # Without it the imported RetroArch entry points into a missing folder,
    # and the 9b unreachable-library check rightly blocks startup with its
    # dialog instead of the welcome.
    mkdir -p "$data_dir/library"
    printf 'demo' >"$data_dir/kept/Old Demo/demo.sfc"
    cat >"$python_config" <<EOF
{
  "server_url": "$mock_url",
  "username": "importer",
  "library_path": "$data_dir/library",
  "theme": "dark",
  "emulators": [
    { "name": "RetroArch", "path": "$data_dir/library/Emulators/retroarch", "args": "-L core \"%rom%\"" }
  ],
  "installed_games": [
    { "title": "Chrono Trigger", "platform": "SNES", "rom_id": "401" },
    { "title": "Super Metroid", "platform": "SNES", "rom_id": "402" },
    { "title": "Super Mario World", "platform": "SNES" },
    { "title": "Mystery Cart", "platform": "SNES" },
    { "title": "Old Demo", "platform": "SNES", "extracted_dir": "$data_dir/kept/Old Demo" }
  ]
}
EOF
  fi

  # The mock forge, for the groups that install emulators. Same lifecycle as
  # the mock RomM above: started per attempt, its URL scraped off stdout, and
  # stopped at the end of the attempt. It also inherits E2E_RUN_DIR, so the
  # teardown trap's run-directory process sweep covers it even if this script
  # dies before stop_forge().
  local forge_url=""
  if group_needs_forge "$name"; then
    attempt_forge_log="$LOG_DIR/$name-attempt-$attempt.forge.log"
    attempt_forge_request_log="$E2E_DIR/last-run-forge-requests.log"
    rm -f "$attempt_forge_log" "$attempt_forge_request_log"
    ( cd "$E2E_DIR" && exec node mock-romm/mock-forge.mjs --port 0 ) >"$attempt_forge_log" 2>&1 &
    forge_pid=$!

    for _ in $(seq 1 100); do
      forge_url="$(sed -n 's/^MOCK_FORGE_URL=\(http[^ ]*\).*/\1/p' "$attempt_forge_log" 2>/dev/null | head -n1)"
      [[ -n "$forge_url" ]] && break
      kill -0 "$forge_pid" 2>/dev/null || break
      sleep 0.1
    done
    if [[ -z "$forge_url" ]]; then
      printf 'e2e: mock forge did not report a URL\n' >&2
      tail -n 40 "$attempt_forge_log" >&2
      stop_forge
      stop_mock
      attempt_failed_stage="$name (mock forge)"
      return 1
    fi
    printf 'e2e: mock forge at %s\n' "$forge_url"
  fi

  # The mock GOG, for the store groups. Same lifecycle as the mock forge.
  local gog_url=""
  attempt_gog_log=""
  if group_needs_gog "$name"; then
    attempt_gog_log="$LOG_DIR/$name-attempt-$attempt.gog.log"
    rm -f "$attempt_gog_log" "$E2E_DIR/last-run-gog-requests.log"
    local gog_args=""
    # gog-cloud: Grey Meridian starts with a newer cloud save (a conflict).
    [[ "$name" == "gog-cloud" ]] && gog_args="--cloud-conflict"
    # shellcheck disable=SC2086 # a script-controlled flag
    ( cd "$E2E_DIR" && exec node mock-romm/mock-gog.mjs --port 0 $gog_args ) >"$attempt_gog_log" 2>&1 &
    gog_pid=$!
    for _ in $(seq 1 100); do
      gog_url="$(sed -n 's/^MOCK_GOG_URL=\(http[^ ]*\).*/\1/p' "$attempt_gog_log" 2>/dev/null | head -n1)"
      [[ -n "$gog_url" ]] && break
      kill -0 "$gog_pid" 2>/dev/null || break
      sleep 0.1
    done
    if [[ -z "$gog_url" ]]; then
      printf 'e2e: mock GOG did not report a URL\n' >&2
      tail -n 40 "$attempt_gog_log" >&2
      stop_gog
      stop_forge
      stop_mock
      attempt_failed_stage="$name (mock GOG)"
      return 1
    fi
    printf 'e2e: mock GOG at %s\n' "$gog_url"
  fi

  # The mock Epic, for the Epic groups. Same lifecycle as the mock GOG.
  local epic_url=""
  attempt_epic_log=""
  if group_needs_epic "$name"; then
    attempt_epic_log="$LOG_DIR/$name-attempt-$attempt.epic.log"
    rm -f "$attempt_epic_log" "$E2E_DIR/last-run-epic-requests.log"
    ( cd "$E2E_DIR" && exec node mock-romm/mock-epic.mjs --port 0 ) >"$attempt_epic_log" 2>&1 &
    epic_pid=$!
    for _ in $(seq 1 100); do
      epic_url="$(sed -n 's/^MOCK_EPIC_URL=\(http[^ ]*\).*/\1/p' "$attempt_epic_log" 2>/dev/null | head -n1)"
      [[ -n "$epic_url" ]] && break
      kill -0 "$epic_pid" 2>/dev/null || break
      sleep 0.1
    done
    if [[ -z "$epic_url" ]]; then
      printf 'e2e: mock Epic did not report a URL\n' >&2
      tail -n 40 "$attempt_epic_log" >&2
      stop_epic
      stop_gog
      stop_forge
      stop_mock
      attempt_failed_stage="$name (mock Epic)"
      return 1
    fi
    printf 'e2e: mock Epic at %s\n' "$epic_url"
  fi

  # The mock Amazon, for the Amazon groups. Same lifecycle as the mock Epic.
  local amazon_url=""
  attempt_amazon_log=""
  if group_needs_amazon "$name"; then
    attempt_amazon_log="$LOG_DIR/$name-attempt-$attempt.amazon.log"
    rm -f "$attempt_amazon_log" "$E2E_DIR/last-run-amazon-requests.log"
    ( cd "$E2E_DIR" && exec node mock-romm/mock-amazon.mjs --port 0 ) >"$attempt_amazon_log" 2>&1 &
    amazon_pid=$!
    for _ in $(seq 1 100); do
      amazon_url="$(sed -n 's/^MOCK_AMAZON_URL=\(http[^ ]*\).*/\1/p' "$attempt_amazon_log" 2>/dev/null | head -n1)"
      [[ -n "$amazon_url" ]] && break
      kill -0 "$amazon_pid" 2>/dev/null || break
      sleep 0.1
    done
    if [[ -z "$amazon_url" ]]; then
      printf 'e2e: mock Amazon did not report a URL\n' >&2
      tail -n 40 "$attempt_amazon_log" >&2
      stop_amazon
      stop_epic
      stop_gog
      stop_forge
      stop_mock
      attempt_failed_stage="$name (mock Amazon)"
      return 1
    fi
    printf 'e2e: mock Amazon at %s\n' "$amazon_url"
  fi

  # The mock Steam Web API, for the Steam groups. Same lifecycle as the mock
  # Amazon.
  local steam_url=""
  attempt_steam_log=""
  if group_needs_steam "$name"; then
    attempt_steam_log="$LOG_DIR/$name-attempt-$attempt.steam.log"
    rm -f "$attempt_steam_log" "$E2E_DIR/last-run-steam-requests.log"
    ( cd "$E2E_DIR" && exec node mock-romm/mock-steam.mjs --port 0 ) >"$attempt_steam_log" 2>&1 &
    steam_pid=$!
    for _ in $(seq 1 100); do
      steam_url="$(sed -n 's/^MOCK_STEAM_URL=\(http[^ ]*\).*/\1/p' "$attempt_steam_log" 2>/dev/null | head -n1)"
      [[ -n "$steam_url" ]] && break
      kill -0 "$steam_pid" 2>/dev/null || break
      sleep 0.1
    done
    if [[ -z "$steam_url" ]]; then
      printf 'e2e: mock Steam did not report a URL\n' >&2
      tail -n 40 "$attempt_steam_log" >&2
      stop_steam
      stop_amazon
      stop_epic
      stop_gog
      stop_forge
      stop_mock
      attempt_failed_stage="$name (mock Steam)"
      return 1
    fi
    printf 'e2e: mock Steam at %s\n' "$steam_url"
  fi

  # The mock itch.io, for the itch groups. Same lifecycle as the mock Steam.
  local itch_url=""
  attempt_itch_log=""
  if group_needs_itch "$name"; then
    attempt_itch_log="$LOG_DIR/$name-attempt-$attempt.itch.log"
    rm -f "$attempt_itch_log" "$E2E_DIR/last-run-itch-requests.log"
    ( cd "$E2E_DIR" && exec node mock-romm/mock-itch.mjs --port 0 ) >"$attempt_itch_log" 2>&1 &
    itch_pid=$!
    for _ in $(seq 1 100); do
      itch_url="$(sed -n 's/^MOCK_ITCH_URL=\(http[^ ]*\).*/\1/p' "$attempt_itch_log" 2>/dev/null | head -n1)"
      [[ -n "$itch_url" ]] && break
      kill -0 "$itch_pid" 2>/dev/null || break
      sleep 0.1
    done
    if [[ -z "$itch_url" ]]; then
      printf 'e2e: mock itch did not report a URL\n' >&2
      tail -n 40 "$attempt_itch_log" >&2
      stop_itch
      stop_steam
      stop_amazon
      stop_epic
      stop_gog
      stop_forge
      stop_mock
      attempt_failed_stage="$name (mock itch)"
      return 1
    fi
    printf 'e2e: mock itch at %s\n' "$itch_url"
  fi

  local spec stage wdio_log out_dir rc
  for spec in $specs; do
    stage="$name/$(basename "$spec")"
    # A group can name a spec another work package adds (the gog-* UI
    # specs); until it is in this checkout the stage is skipped.
    if [[ ! -f "$E2E_DIR/$spec" ]]; then
      printf 'e2e: %s is not in this checkout; skipped\n' "$spec"
      continue
    fi
    wdio_log="$LOG_DIR/$name-attempt-$attempt-$(basename "$spec").wdio.log"
    out_dir="$LOG_DIR/$name-attempt-$attempt-$(basename "$spec").wdio.d"
    say "running $stage (attempt $attempt)"
    # backups-c, -d and -e, tv-startup a, c and d, tv-backups c and e and tv-layout start from a fresh profile: the credential an
    # earlier spec saved in this run's private keyring must go too, or the
    # app would restore that session. Same best-effort clear as the
    # python-import group.
    if [[ "$spec" == */backups-[cde].spec.ts || "$spec" == */tv-startup-[acd].spec.ts || "$spec" == */tv-backups-[ce].spec.ts || "$spec" == */tv-layout.spec.ts || "$spec" == */tv-romm.spec.ts || "$spec" == */gog-*.spec.ts || "$spec" == */tv-gog-*.spec.ts || "$spec" == */epic-*.spec.ts || "$spec" == */tv-epic*.spec.ts || "$spec" == */amazon-*.spec.ts || "$spec" == */tv-amazon*.spec.ts || "$spec" == */steam-*.spec.ts || "$spec" == */tv-steam*.spec.ts || "$spec" == */itch-*.spec.ts || "$spec" == */tv-itch*.spec.ts ]] && command -v secret-tool >/dev/null 2>&1; then
      secret-tool clear service grid-launcher username romm-credential >/dev/null 2>&1 || true
    fi
    # Every Steam spec starts with an empty Steam Web API key slot (a spec
    # that needs the key saves it through the app, helpers/steamSetup.ts).
    if group_needs_steam "$name" && command -v secret-tool >/dev/null 2>&1; then
      secret-tool clear service grid-launcher username steam-web-api-key >/dev/null 2>&1 || true
    fi
    if [[ -n "$seed_script" ]] && group_seeds_per_spec "$name"; then
      # Appended to the mock log, which the failure dump already shows.
      # The Amazon seed writes nile's library.json with the art at the mock.
      if ! E2E_AMAZON_URL="$amazon_url" node "$seed_script" "$data_dir" "$(basename "$spec" .spec.ts)" >>"$attempt_mock_log" 2>&1; then
        printf 'e2e: seed script failed for stage %s\n' "$stage" >&2
        tail -n 40 "$attempt_mock_log" >&2
        attempt_failed_stage="$stage (seed script)"
        attempt_failed_log="$wdio_log"
        attempt_out_dir="$out_dir"
        break
      fi
    fi
    (
      cd "$E2E_DIR" || exit 1
      export E2E_SPEC="$spec"
      export E2E_DATA_DIR="$data_dir"
      export E2E_MOCK_URL="$mock_url"
      export E2E_STAGE="$stage"
      export E2E_WDIO_LOG_DIR="$out_dir"
      # TV mode groups (`tv-*`) start the app with --tv; wdio.conf.ts passes
      # E2E_APP_ARGS (space-separated) to the app. A spec overrides it with
      # an `// e2e-app-args: <args>` line, empty for a desktop start.
      export E2E_APP_ARGS=""
      if [[ "$name" == tv-* ]]; then E2E_APP_ARGS="--tv"; fi
      if grep -q '^// e2e-app-args:' "$spec"; then
        E2E_APP_ARGS="$(sed -n 's|^// e2e-app-args:[[:space:]]*\(.*\)$|\1|p' "$spec" | head -n1)"
      fi
      # The GOG base (wdio.conf.ts turns it into GRID_LAUNCHER_E2E_GOG_BASE,
      # read by e2e builds only): the mock GOG for the store groups, else the
      # dead loopback address. The fake gogdl stands in for the tool there.
      if [[ -n "$gog_url" ]]; then
        export E2E_GOG_URL="$gog_url"
        export E2E_FAKE_GOGDL="$E2E_DIR/fake-tools/gogdl.mjs"
        # What the GOG specs read (seed/gog-seed.mjs, fixtures-gog).
        export E2E_GOG_INSTALLER_SH="$data_dir/installers/wren_hollow_1_0_3_12345.sh"
        export E2E_GOG_INSTALLER_PKG="$data_dir/installers/quarry_nine_1_2_0_54321.pkg"
        export E2E_GOG_CONFLICT_KEY="gog:1580232252"
        export E2E_GOG_ROMM_PLATFORM=1
        export E2E_GOG_ROMM_SH_ROM=901
        export E2E_GOG_ROMM_BAD_ROM=902
        if [[ "$name" == "tv-gog" ]]; then
          export E2E_HOME="$data_dir/home"
        fi
      else
        export E2E_GOG_URL="$DEAD_FORGE_URL"
      fi
      # The Epic base (wdio.conf.ts turns it into GRID_LAUNCHER_E2E_EPIC_BASE):
      # the mock Epic for the Epic groups, else the dead loopback address.
      # The fake legendary stands in for the tool there.
      if [[ -n "$epic_url" ]]; then
        export E2E_EPIC_URL="$epic_url"
        export E2E_FAKE_LEGENDARY="$E2E_DIR/fake-tools/legendary.mjs"
        # What the Epic specs read (seed/epic-seed.mjs, fixtures-epic).
        export E2E_EPIC_CONFLICT_KEY="epic:Starlight"
        export E2E_EPIC_ARGV_FILE="$data_dir/epic-game-argv.log"
      else
        export E2E_EPIC_URL="$DEAD_FORGE_URL"
      fi
      # The Amazon base (wdio.conf.ts turns it into
      # GRID_LAUNCHER_E2E_AMAZON_BASE): the mock Amazon for the Amazon groups,
      # else the dead loopback address. The fake nile stands in for the tool.
      if [[ -n "$amazon_url" ]]; then
        export E2E_AMAZON_URL="$amazon_url"
        export E2E_FAKE_NILE="$E2E_DIR/fake-tools/nile.mjs"
        # What the Amazon specs read (seed/amazon-seed.mjs, fixtures-amazon).
        export E2E_AMAZON_ARGV_FILE="$data_dir/amazon-game-argv.log"
        export E2E_AMAZON_ENV_FILE="$data_dir/amazon-game-env.log"
        # The fake nile appends each run's argv here (fake-tools/nile.mjs).
        export E2E_NILE_ARGV_FILE="$data_dir/nile-argv.log"
      else
        export E2E_AMAZON_URL="$DEAD_FORGE_URL"
      fi
      # The Steam base (wdio.conf.ts turns it into
      # GRID_LAUNCHER_E2E_STEAM_BASE), root and client: the mock Steam, the
      # seeded fake root and the fake steam for the Steam groups; else the
      # dead loopback address and no root or client at all.
      if [[ -n "$steam_url" ]]; then
        export E2E_STEAM_URL="$steam_url"
        export E2E_FAKE_STEAM="$E2E_DIR/fake-tools/steam.mjs"
        # What the Steam specs read (seed/steam-seed.mjs, fixtures-steam).
        export E2E_STEAM_ROOT="$data_dir/steam/root"
        export E2E_STEAM_ARGV_FILE="$data_dir/steam-argv.log"
        # The secrets spec runs with debug prints on: no Steam log line at
        # any level may carry the key.
        if [[ "$spec" == */steam-secrets.spec.ts ]]; then
          export E2E_RUST_LOG=debug
        fi
      else
        export E2E_STEAM_URL="$DEAD_FORGE_URL"
        unset E2E_FAKE_STEAM E2E_STEAM_ROOT E2E_STEAM_ARGV_FILE
      fi
      # The itch base (wdio.conf.ts turns it into
      # GRID_LAUNCHER_E2E_ITCH_BASE) and butler: the mock itch and the fake
      # butler for the itch groups; else the dead loopback address and no
      # butler override.
      if [[ -n "$itch_url" ]]; then
        export E2E_ITCH_URL="$itch_url"
        export E2E_FAKE_BUTLER="$E2E_DIR/fake-tools/butler.mjs"
        # The fake butler appends each run's argv here (fake-tools/butler.mjs).
        export E2E_BUTLER_ARGV_FILE="$data_dir/butler-argv.log"
        # The URLs the app would open in a browser (wdio.conf.ts turns it
        # into GRID_LAUNCHER_E2E_OPENED_URLS_FILE), and the fake butler's
        # record of its RPC secrets and the PKCE verifiers it got: both
        # beside the data dir, not in it, so the secrets spec's scan of the
        # data dir and the logs never reads the values it looks for.
        export E2E_OPENED_URLS_FILE="$RUN_DIR/$name/attempt-$attempt/opened-urls.log"
        export E2E_BUTLER_SECRETS_FILE="$RUN_DIR/$name/attempt-$attempt/butler-secrets.log"
        # A Linux build's fake game logs each run here (fake-tools/butler.mjs).
        export E2E_ITCH_GAME_LOG="$data_dir/itch-game-argv.log"
        # The secrets spec runs with debug prints on: no itch.io log line at
        # any level may carry a secret.
        if [[ "$spec" == */itch-secrets.spec.ts ]]; then
          export E2E_RUST_LOG=debug
        fi
      else
        export E2E_ITCH_URL="$DEAD_FORGE_URL"
        unset E2E_FAKE_BUTLER E2E_BUTLER_ARGV_FILE E2E_OPENED_URLS_FILE E2E_BUTLER_SECRETS_FILE E2E_ITCH_GAME_LOG
      fi
      # GOG Collections' Open GOG.com: the page the app would open in a
      # browser is recorded, as itch.io's are.
      if [[ "$name" == "gog-collections" ]]; then
        export E2E_OPENED_URLS_FILE="$RUN_DIR/$name/attempt-$attempt/opened-urls.log"
      fi
      if [[ -n "$forge_url" ]]; then
        # wdio.conf.ts forwards both into the app process: the first is what
        # launch/forge.rs's e2e redirect reads, the second is where the
        # installed stub emulators record their argv.
        export E2E_FORGE_URL="$forge_url"
        export GRID_E2E_ARGV_FILE="$data_dir/emulator-argv.log"
      else
        # A group without a mock forge still gets the redirect, to a dead
        # loopback address (the discard port, which nothing serves), so no
        # forge request of its can ever reach the real forge.
        export E2E_FORGE_URL="$DEAD_FORGE_URL"
      fi
      # Only the `updates` group asserts the self-update banner, so only it
      # lifts the dev-build gate on the launcher's own release check
      # (wdio.conf.ts turns this into GRID_LAUNCHER_E2E_UPDATE_CHECK). Every
      # other forge-backed group would otherwise render the banner strip too.
      if [[ "$name" == "updates" ]]; then
        export E2E_UPDATE_CHECK=1
      fi
      # Only the `launch` group asserts play activity. Its stub game runs
      # for about a second, so the 30 s threshold drops to 0 (only a zero or
      # negative duration is skipped); wdio.conf.ts turns this into
      # GRID_LAUNCHER_E2E_PLAY_SESSION_MIN_SECS, read by the e2e build only.
      if [[ "$name" == "launch" ]]; then
        export E2E_PLAY_SESSION_MIN_SECS=0
      fi
      # Only the `first-run-setup` group sees the platform picker after
      # connecting (wdio.conf.ts turns this into
      # GRID_LAUNCHER_E2E_FIRST_RUN_SETUP, read by the e2e build only).
      if [[ "$name" == "first-run-setup" || "$name" == "settings-screens" || "$name" == "settings-romm" || "$name" == "tv-startup" || "$name" == "tv-layout" ]]; then
        export E2E_FIRST_RUN_SETUP=1
      fi
      # Only the `library-move` group: the whole run is on one disk, where
      # every library folder would move by rename. This forces the Copy path
      # (copy, verify, commit, delete the source); wdio.conf.ts turns it into
      # GRID_LAUNCHER_E2E_FORCE_COPY_MOVE, read by the e2e build only
      # (grid-core library/relocate.rs `probe_strategy`).
      if [[ "$name" == "library-move" ]]; then
        export E2E_FORCE_COPY_MOVE=1
      fi
      # Only the systems-local groups: Locate files checks fake firmware
      # against the seed's test table, not the bundled firmware-known.json
      # (wdio.conf.ts turns this into GRID_LAUNCHER_E2E_FIRMWARE_KNOWN).
      if [[ "$name" == "systems-local" || "$name" == "tv-systems-local" ]]; then
        export E2E_FIRMWARE_KNOWN="$data_dir/firmware-known.json"
      else
        unset E2E_FIRMWARE_KNOWN
      fi
      # Both of these are seed-script conventions rather than per-group
      # settings: a seed that writes the directory opts its group in, and
      # wdio.conf.ts turns each into an app-process environment variable.
      #
      # stubs/bin — prepended to PATH, so a `which()` lookup inside the app
      # (today: `wine`, for the `native` group's compat-tool launch) finds
      # the stub instead of whatever the developer has installed.
      #
      # xdg-config — an EMPTY directory used as both XDG_CONFIG_HOME and
      # RPCS3_CONFIG_DIR. The RPCS3 readers probe both for a `vfs.yml`
      # before falling back to the library VFS, so without this the
      # `ps3-install` group would route a PS3 install into a real RPCS3
      # install's dev_hdd0 on any machine that has one.
      # Only the `backups` group: its fake drives are the child folders of
      # <data>/media (wdio.conf.ts turns this into
      # GRID_LAUNCHER_E2E_DRIVE_ROOTS, read by the e2e build only; the
      # specs plug and unplug drives there, e2e/helpers/drives.ts).
      if [[ "$name" == "backups" || "$name" == "tv-library" || "$name" == "rail-fold" || "$name" == "tv-startup" || "$name" == "tv-backups" || "$name" == "tv-layout" || "$name" == "gog-backups" || "$name" == "tv-gog" ]]; then
        mkdir -p "$data_dir/media"
        export E2E_DRIVE_ROOTS="$data_dir/media"
      fi
      if [[ -d "$data_dir/stubs/bin" ]]; then
        export E2E_STUB_BIN="$data_dir/stubs/bin"
      fi
      if [[ -d "$data_dir/xdg-config" ]]; then
        export E2E_XDG_CONFIG_HOME="$data_dir/xdg-config"
      fi
      # Only the `python-import` group sets this; wdio.conf.ts turns it into
      # the app's GRID_LAUNCHER_PYTHON_CONFIG. Every other stage keeps the
      # non-existent default exported at the top of this script.
      if [[ -n "$python_config" ]]; then
        export E2E_PYTHON_CONFIG="$python_config"
      fi
      # A 4K screen, so a spec can size its window up to 3840x2160
      # (`E2E_WINDOW` in the perf probe and the screenshot group).
      exec xvfb-run -a -s '-screen 0 3840x2160x24' npx wdio run wdio.conf.ts
    ) 2>&1 | tee "$wdio_log"
    rc="${PIPESTATUS[0]}"
    if (( rc != 0 )); then
      attempt_failed_stage="$stage"
      attempt_failed_log="$wdio_log"
      attempt_out_dir="$out_dir"
      break # later specs in a group depend on the earlier ones
    fi
  done

  # The mock writes its request log from close(), so it has to be stopped
  # before any dump — otherwise every failure report says "no requests".
  stop_mock
  stop_forge
  stop_gog
  stop_epic
  stop_amazon
  stop_steam
  stop_itch
  [[ -n "$attempt_gog_log" && -f "$E2E_DIR/last-run-gog-requests.log" ]] &&
    cp "$E2E_DIR/last-run-gog-requests.log" "$LOG_DIR/$name-attempt-$attempt.gog-requests.log"
  [[ -n "$attempt_epic_log" && -f "$E2E_DIR/last-run-epic-requests.log" ]] &&
    cp "$E2E_DIR/last-run-epic-requests.log" "$LOG_DIR/$name-attempt-$attempt.epic-requests.log"
  [[ -n "$attempt_amazon_log" && -f "$E2E_DIR/last-run-amazon-requests.log" ]] &&
    cp "$E2E_DIR/last-run-amazon-requests.log" "$LOG_DIR/$name-attempt-$attempt.amazon-requests.log"
  [[ -n "$attempt_steam_log" && -f "$E2E_DIR/last-run-steam-requests.log" ]] &&
    cp "$E2E_DIR/last-run-steam-requests.log" "$LOG_DIR/$name-attempt-$attempt.steam-requests.log"
  [[ -n "$attempt_itch_log" && -f "$E2E_DIR/last-run-itch-requests.log" ]] &&
    cp "$E2E_DIR/last-run-itch-requests.log" "$LOG_DIR/$name-attempt-$attempt.itch-requests.log"
  [[ -f "$attempt_request_log" ]] && cp "$attempt_request_log" "$LOG_DIR/$name-attempt-$attempt.requests.log"
  [[ -n "$attempt_forge_request_log" && -f "$attempt_forge_request_log" ]] &&
    cp "$attempt_forge_request_log" "$LOG_DIR/$name-attempt-$attempt.forge-requests.log"
  [[ -z "$attempt_failed_stage" ]]
}

for group in "${STAGE_GROUPS[@]}"; do
  name="${group%%:*}"
  specs="${group#*:}"
  group_matches "$name" || continue
  ran_any=1

  say "stage group $name"
  attempt=1
  while true; do
    if run_group_attempt "$name" "$specs" "$attempt"; then
      break
    fi
    if (( attempt <= GROUP_RETRIES )); then
      printf '\ne2e: stage group %s failed at %s — resetting and retrying once\n' \
        "$name" "$attempt_failed_stage" >&2
      attempt=$(( attempt + 1 ))
      continue
    fi
    dump_failure "$attempt_failed_stage" "$attempt_failed_log" "$attempt_mock_log" \
      "$attempt_request_log" "$attempt_out_dir" "$attempt_forge_log" "$attempt_forge_request_log"
    failed_groups+=("$name (at $attempt_failed_stage)")
    break
  done
done

if (( ran_any == 0 )); then
  printf 'e2e: no stage group matched: %s\n' "${selected[*]}" >&2
  printf 'e2e: known groups:' >&2
  for group in "${STAGE_GROUPS[@]}"; do printf ' %s' "${group%%:*}" >&2; done
  printf '\n' >&2
  exit 2
fi

if (( ${#failed_groups[@]} > 0 )); then
  printf '\ne2e: FAILED stage groups: %s\n' "${failed_groups[*]}" >&2
  exit 1
fi

say "e2e: all stages passed"
exit 0

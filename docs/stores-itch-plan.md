# itch.io store plan

Started 2026-11-28. itch.io joins GOG, Epic, Amazon, Steam and RomM as a game store. Humble Bundle
follows it.

## User decisions

- **Sign-in:** OAuth 2 authorization code with PKCE (S256, no client secret) in the system browser.
  Redirect `http://127.0.0.1:41275/itch/callback` (the URI registered on itch.io); when that port is
  busy or the browser step fails, the user pastes a code (`urn:ietf:wg:oauth:2.0:oob`). A pasted itch
  API key is a further fallback. Scopes: `profile:me profile:owned` (plus `game:view:uploads` if
  needed). itch tokens don't expire and have no refresh token. The token lives in the keyring; Disconnect
  revokes it (best effort). The client ID is public; `ITCH_CLIENT_ID` is a placeholder until the
  maintainer registers the app, and the build offers only the API-key path until then.
- **Installs:** itch's official butler (MIT), run as butlerd (JSON-RPC over TCP), downloaded as a
  managed tool from broth (pinned version, sha256). Its db and logs live in `<data_dir>/stores/itch/`
  (0700 folder, 0600 files, deleted on Disconnect). butlerd output is never logged or forwarded; its
  RPC secret is a `SecretString`. No windows-arm64 build exists.
- **Launching:** GRID launches games itself: native, or Proton/umu for Windows-only uploads on Linux.
  Targets come from butler (manifest / configure verdict), not butlerd's own Launch.
- **Windows installers on Linux:** butler doesn't run them on Linux. GRID downloads the upload and runs
  it in the Proton prefix with the existing offline-installer path.
- **Library:** claimed games only (owned keys). No bundle claiming.
- **Hidden:** HTML5, Flash and other browser-only or non-installable entries.
- **HTML5 games:** a follow-up phase after the first itch.io release: downloadable HTML5 uploads in a
  separate, locked-down GRID window with no IPC access. Browser-only (hosted) games stay out.
- Backups to drive, cloud saves, DLC: not supported for itch in v1.

## Phases

0. **Spike + contracts.** Verify butlerd method names and params against
   `butler/butlerd/types.go`, the Install.Perform progress stream, and what butler does with a Windows
   installer on Linux. Add `StoreKind::Itch`, `StoreTool::Butler` (pinned broth assets), stub modules
   `crates/grid-core/src/stores/itch/` and `app/src-tauri/src/stores_service/itch.rs`, and `'itch'` in
   the TS source unions and fixtures.
1. In parallel: **A** itch web API + OAuth (`itch/auth.rs`, `api.rs`, `list.rs`); **B** butlerd client
   (`itch/butlerd.rs`); **C** mocks (`e2e/mock-romm/mock-itch.mjs`, `e2e/fake-tools/butler.mjs`,
   fixtures, seed).
2. Install, update check, uninstall, launch targets, registry rows (`itch/install.rs`, `update.rs`,
   `launch.rs`, `meta.rs`, `row.rs`).
3. Tauri: `stores_service/itch.rs`, OAuth commands (`itch_login_paste_code`, `itch_login_api_key`,
   `itch_open_login_browser`), loopback listener, e2e endpoint overrides.
4. UI, desktop and TV in parallel. New design: "Waiting for your browser" sign-in, paste-code and
   API-key forms, itch mark, "Windows build · runs with Proton" upload label.
5. e2e groups `itch-login`, `itch-library`, `itch-secrets`, `tv-itch`; SPEC, ARCHITECTURE and
   secret-hygiene updates.

## Contracts

- `GameKey::Store { source: itch, store_id: "<itch game id>" }`.
- `ItchMeta` (`store_meta`): `game_id, upload_id, build_id?, cave_id, download_key_id?, platform,
  via_installer, prefix?, launch_target {path, args?}, install_dir, version_label`.
- Generic `store_*` IPC commands with `source: "itch"`; a new connection sub-state
  `waitingForBrowser { canPaste }`.

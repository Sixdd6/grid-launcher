# itch.io store plan

Started 2026-11-28. itch.io joins GOG, Epic, Amazon, Steam and RomM as a game store. Humble Bundle
follows it.

## User decisions

- **Sign-in:** OAuth 2 authorization code with PKCE (S256, no client secret) in the system browser.
  Redirect `http://127.0.0.1:41275/itch/callback`, the only URI registered on itch.io (the form takes
  one; `urn:ietf:wg:oauth:2.0:oob` is NOT registered). When port 41275 is busy or the browser step fails,
  GRID says so plainly and offers the pasted itch API key. The oob paste-code path is not built unless a
  signed-in test shows itch accepts an unregistered oob URI (itch checks `redirect_uri` only after
  login, so it can't be tested logged out; try it during the end-of-phase login tests). Scopes: `profile:me profile:owned game:view:uploads` (the last added 2026-11-29; was "if
  needed"). itch tokens don't expire and have no refresh token. butler does the code exchange
  (`Profile.LoginWithOAuthCode`) and keeps the credential in its own `butler.db` (decision 2026-11-28,
  below), so GRID never holds the OAuth token; a pasted API key goes straight to `Profile.LoginWithAPIKey`.
  Disconnect calls `Profile.Forget` and deletes `<data_dir>/stores/butler/`. `ITCH_CLIENT_ID` is
  `5c627be71bdcab532d6ff92fe96b98b9` (public; registered by the maintainer 2026-11-28).
- **Credential storage (2026-11-28):** the store-token exception in AGENTS.md extends to butler: its
  credential lives only in `<data_dir>/stores/butler/butler.db` (0700 folder, 0600 files), butler's stdout,
  stderr and JSON-RPC traffic are never logged or forwarded, and Disconnect deletes the folder. AGENTS.md
  and `scripts/check_secret_hygiene.sh` are updated in Phase 5. Fixtures use `FAKE-STORE-TOKEN-not-real`.
- **Installs:** itch's official butler (MIT), run as butlerd (JSON-RPC over TCP), downloaded as a
  managed tool from broth (pinned version, sha256). Its db and logs live in `<data_dir>/stores/butler/`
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
- **Download scope (2026-11-29):** `ITCH_SCOPES` is `profile:me profile:owned game:view:uploads`
  (itch's docs: `game:view:uploads` is needed to download owned and free games' files; itch accepted it
  on the authorize page). No `profile:collections` (not needed, see Collections). Re-sign-in for older
  browser tokens: a browser sign-in saves the granted scopes in `[stores.itch] browser_scopes` (not
  secret; an API-key sign-in clears it, Disconnect clears it). At startup (`load`, `check_login`), a
  connected login whose `signed_in_with` isn't `api_key` and whose `browser_scopes` lack any scope in
  `ITCH_SCOPES` (`browser_scopes_cover`) loads as `expired`, without asking butler: the existing Sign in
  again path, once. Adding a scope later works the same way. An install's butler permission error is not
  mapped separately.
- **Collections (2026-11-29):** itch.io refuses the `collection:view` OAuth scope for third-party apps
  ("Invalid scope", verified 2026-11-29), and reading a collection's games needs it. So collections need
  an API-key sign-in (API keys are unscoped). After a browser sign-in GRID never calls a collection method
  and answers `needs_api_key`. A collection lists its games with the library's hide rules (`list::
  hidden_reason`: so a tool shows, as in the library), counting the rest as `hidden`. **installable** =
  owned (a key in the owned list, or installed) or free (`minPrice` absent/0). Paid games the user doesn't
  own come back too, not installable, with their store `url` ("Buy on itch.io"). An installable game the
  owned list doesn't have installs through `store_install` (`itch:<gameId>`, no download key): the
  service keeps the collection games (page and flags) in memory, and refuses a paid unowned one.

## Collections contract (2026-11-29)

- A limited API key (made by the itch app or butler) is refused for collections with HTTP 403 "api key does not permit `profile:collections`" (seen on a real account 2026-11-30). `butlerd::is_scope_refusal` spots it; the commands reject with code `key_limited`, and the UI offers a new key. Keys made on itch.io's API keys page are unscoped.

- butlerd: `Fetch.ProfileCollections {profileId, limit, cursor?, fresh}` → `{items: Collection[],
  nextCursor?, stale?}`; `Fetch.Collection.Games {profileId, collectionId, limit, cursor?, fresh}` →
  `{items: CollectionGame{collectionId, gameId, game, position, blurb}[], nextCursor?, stale?}`. Both read
  butler's cache: GRID calls without `fresh`, and again with `fresh: true` when the answer is `stale`
  (`Client::collections`, `Client::collection_games`; `fresh` from the UI goes straight to itch.io).
  Cursors are followed to the end. `Game` gained `minPrice` (cents) and `canBeBought`.
- IPC: `itch_collections` (no args) → `ItchCollections {state: "ok" | "needs_api_key" |
  "not_connected", collections: {id, title, games_count}[]}` in itch's order (`not_connected` also
  covers an expired login). `itch_collection_games {collectionId, fresh}` → `ItchCollectionGames
  {collection_id, games: {game: StoreGame, owned, free, installable, store_url}[], hidden}`; the
  `StoreGame` is the library's shape and key, installed state filled in.
- Errors reject as `ItchCollectionsError {code, message}`, code `not_connected` | `needs_api_key` |
  `network` | `butler_failed` | `other`, with GRID's fixed messages (never butler's or itch.io's text).
- No new event: a refresh or sign-in change emits `stores-changed` as before, and the UI reloads
  collections on it.
- e2e groups `itch-collections` (desktop), `tv-itch-collections` (TV) and `itch-rescope` (a browser
  sign-in saved without `game:view:uploads` reads Sign in again once).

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
3. Tauri: `stores_service/itch.rs`, OAuth commands (`itch_login_api_key`, `itch_open_login_browser`;
   `itch_login_paste_code` only if oob is confirmed), loopback listener, e2e endpoint overrides.
4. UI, desktop and TV in parallel. New design: "Waiting for your browser" sign-in, "port busy" message and
   API-key form, itch mark, "Windows build · runs with Proton" upload label.
5. e2e groups `itch-login`, `itch-library`, `itch-secrets`, `tv-itch`; SPEC, ARCHITECTURE and
   secret-hygiene updates.

## Contracts

- `GameKey::Store { source: itch, store_id: "<itch game id>" }`.
- `ItchMeta` (`store_meta`, `itch/meta.rs`): `game_id, upload_id, build_id?, cave_id, download_key_id?, platform
  ("linux" | "windows" | "macos"), via_installer, prefix?, launch_target {path (relative to install_dir,
  "/" separators), args?}, install_dir, version_label, build_file` (the upload's file name, 2026-11-29). The row
  holds the absolute exe path.
- Phase 2 (2026-11-28): setup installers run through `stores/offline` with an `InstallerFlavor` (Inno, NSIS
  `/S /D=`, MSI `msiexec /qn` + folder properties, Unknown → window only) into `<cave>/game`, prefix
  `<cave>/game/prefix`. Unverified against real NSIS/MSI packages; check in the end tests.
- Generic `store_*` IPC commands with `source: "itch"`; a new connection sub-state
  `waitingForBrowser` (plus `canPaste` only if oob is confirmed).

## Spike results (Phase 0, 2026-11-28)

Sources: `itchio/butler` at a1ede3a (2026-11-24), mainly `docs/launcher-integration.md` (itch's guide for
third-party launchers) and `butlerd/types.go`; `itchio/hush`, `go-itchio`, `dash`, `boar`; broth live.

**What changed against the decisions above**

- **butler runs no Windows installers on any OS.** hush has only two installer types, `archive` (zip, 7z,
  rar, tar.*) and `naked`. A setup `.exe` (NSIS, Inno) or `.msi` is copied unchanged into the install folder.
  So GRID runs it in the Proton prefix (or natively on Windows) with the offline-installer path, then finds
  the game itself. This is the same path on Windows and Linux.
- **`Launch.GetTargets {caveId}` returns targets without launching.** Each target is
  `{action, host{runtime, wrapper?}, strategy{strategy: native|html|url|shell|runtime, fullTargetPath,
  candidate{path, flavor, arch, ...}}}`, in host preference order. butler computes it live from the folder
  and `.itch.toml`; nothing is stored on disk. On Linux, Windows targets come back only when `wine` is on
  PATH, so GRID also needs its own scan (the GOG/offline exe finder) for Windows builds.
- **butler.db holds the itch credential in plain text.** `Profile.LoginWithAPIKey` and
  `Profile.LoginWithOAuthCode` store it in the `--dbpath` SQLite file, and later runs use
  `Profile.UseSavedLogin`.

**butlerd protocol**

- Start: `butler daemon --json --transport tcp --keep-alive --dbpath <dir>/butler.db --address https://itch.io
  --user-agent "GRID/<ver>" --destiny-pid <grid pid>`. Read stdout lines until
  `{"type":"butlerd/listen-notification","secret":"…","tcp":{"address":"127.0.0.1:PORT"}}` (other lines,
  `{"type":"log"}`, may come first; never log any of them). Connect, then `Meta.Authenticate {secret}`.
  Framing: JSON-RPC 2.0, one object per `\n`-terminated line, both ways. Stop with `Meta.Shutdown`.
- butler writes its 7-zip libraries next to its own executable when they are missing; ship them in the tool
  folder (the broth zip has them) or set `BUTLER_NO_DEPS=1`.
- Login: `Profile.LoginWithOAuthCode {code, codeVerifier, redirectUri, clientId}` (PKCE; butler does the token
  exchange) or `Profile.LoginWithAPIKey {apiKey}`; both return `{profile{id, user}}`. Later runs:
  `Profile.List` then `Profile.UseSavedLogin {profileId}` (5 s timeout). Disconnect: `Profile.Forget`.
- Locations: `Install.Locations.List` / `Add {path}` (result null when the path exists). Folders are
  `<location>/<url-slug>/`.
- Library: `Fetch.ProfileOwnedKeys {profileId, limit, cursor, fresh}` gives `DownloadKey{id, gameId, game}`;
  `Game{id, url, title, type: default|flash|unity|java|html, classification, coverUrl, stillCoverUrl,
  platforms{windows,linux,osx}}`. Hide `type` html/flash and classification other than game/tool.
  Installed state: `Fetch.Caves`.
- Uploads: `Install.GetUploads {gameId, profileId}` gives `{uploads, incompatibleUploads}` (use it to offer a
  Windows upload on Linux). `Upload{id, filename, displayName, size, channelName, buildId, type, platforms}`.
- Install: `Install.Queue {game, upload, build, installLocationId, reason: "install", profileId}` (always pass
  `upload`, so `PickUpload` never fires) → `{id, caveId, installFolder, stagingFolder}`; then
  `Install.Perform {id, stagingFolder}` with notifications `TaskStarted`, `Progress {progress 0..1, eta, bps}`,
  `TaskSucceeded`. `Install.Cancel {id}`. Optional `Install.PlanUpload` for disk space.
- Update: `CheckUpdate {caveIds}` → `{updates[{caveId, choices[{upload, build}]}]}`; apply with
  `Install.Queue {caveId, reason: "update", upload, build}` + `Install.Perform`.
- Uninstall: `Uninstall.Perform {caveId}`.
- Server-to-client requests: none during Perform, Uninstall or CheckUpdate; only `PickUpload` during Queue
  (avoided) and the Launch dialogs (not used). Answer any server request with a JSON-RPC error so nothing
  hangs.
- Lost caves (2026-11-29): Disconnect deletes `butler.db`, caves included. After a sign-in or a working
  saved login GRID registers its itch folder (and the parents of rows butler has no cave for), runs
  `Install.Locations.Scan {}` (no `legacyMarketPath`; it reads only `<location>/<folder>/.itch/receipt.json.gz`
  in registered locations and gives the new caves new ids), answers its one server request
  `Install.Locations.Scan.ConfirmImport {numItems}` with `{confirm: true}` (the only request GRID answers;
  `Install.Locations.Scan.Yield {game}` notifies each find), then re-links rows to caves by game id and
  install folder (`itch/relink.rs`).

**broth (managed tool)**

- Latest stable: 15.32.0 for linux-amd64, linux-arm64, windows-amd64 (`/butler/<os>-<arch>/LATEST`);
  windows-arm64 is 404. Archive: `https://broth.itch.zone/butler/<os>-<arch>/<version>/archive/default`
  (307 to a signed URL), a zip with `butler` + `7z.so` + `libc7zip.so` (`.dll` on Windows).
- broth publishes no SHA-256. GRID pins sha256 and size computed from the downloaded zips (2026-11-28), as
  for legendary and nile:

  | asset | size | sha256 |
  |---|---|---|
  | linux-amd64 | 10734695 | `2335971394ef6596f95ded0833e85ee28755e13761716ef4c91d6b11f69162f5` |
  | linux-arm64 | 9894472 | `4f2da37785fd9cbc15052427490e4e4f5cd735a019f21554d6273fa9a3490152` |
  | windows-amd64 | 10857018 | `5902c488b86bb3518ca00bf4e706d7687f229e3f0f28653cd943348ea9ec8878` |

  The Linux zips hold `butler`, `7z.so`, `libc7zip.so`; Windows holds `butler.exe`, `7z.dll`, `c7zip.dll`.
  The Linux binary is dynamically linked and needs glibc 2.29. `StoreTool` needs an archive variant: download, verify, extract into the tool folder.
- License: MIT (keep the notice). The 7-zip libraries are LGPL + unRAR, as for the bundled 7-Zip.

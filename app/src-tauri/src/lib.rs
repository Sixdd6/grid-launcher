mod app_update;
mod cli;
mod cloud_service;
mod commands;
mod config_write;
mod covers_dir;
mod drive_service;
mod firmware_service;
mod gamepad;
mod images;
mod library_move_service;
mod logging;
mod media_server;
mod platform_registry;
mod play_session_service;
mod python_import;
mod relink_service;
mod store_auth;
mod stores_service;
pub(crate) mod test_env;
mod update_service;
mod youtube_relay;

use commands::AppState;
use grid_core::autoconfig::RaCredentials;
use grid_core::config::Config;
use grid_core::launch::LaunchService;
use grid_core::library::registry::Registry;
use grid_core::library::InstallService;
use grid_core::secrets::{KeyringStore, RaTokenStore, SteamKeyStore};
use grid_core::session::SessionManager;
use std::sync::Arc;
use tauri::{Emitter, Manager};

/// The webview environment variables GRID sets on Linux, each only when the
/// user has not already chosen a value. The web process inherits them, so
/// they must be set before the first webview is created.
///
/// - `JSC_useDFGJIT=0`: on WebKitGTK 2.52.6 (Ubuntu 24.04's, which a bundle
///   built there ships) the web process aborts in a garbage-collector marker
///   thread (`WTFCrashWithInfo` <- `JSC::MarkedBlock::aboutToMarkSlow`) a few
///   seconds after a ~2000-game platform opens, leaving an empty window
///   (2026-10-20, twice). Another Tauri app hit the same stack on the same
///   build and A/B tested the JSC options: only turning off the DFG tier
///   (or the whole JIT) stopped it; concurrent GC off and a single marker did
///   not (xnmp/tauri-explorer#1026, #1136). No upstream fix is known. Set on
///   every WebKitGTK version, not just 2.52: the bug is unfixed upstream and
///   unbisected, and GRID's scripts are light enough that the Baseline JIT
///   costs nothing noticeable.
/// - `WEBKIT_DISABLE_DMABUF_RENDERER=1`, only when GPU rendering is off
///   ([`gpu_rendering`]). It was set on every machine until 2026-10-30
///   because the DMABUF renderer left the webview blank white on some
///   NVIDIA/Wayland stacks ("Failed to create GBM buffer ... Invalid
///   argument"). But it is also WebKitGTK's only GPU path on Wayland: with it
///   set, the webview painted and composited everything on the CPU, and a
///   2000-game platform scrolled at 4-8 frames a second on a 4K window.
///   GPU rendering is now the default, with Settings › Appearance › Hardware
///   acceleration and `GRID_LAUNCHER_HW_ACCEL=never` as the way back.
/// - No compositor override. v0.9.13 and v0.9.14 set
///   `WEBKIT_USE_SKIA_FOR_COMPOSITION=0` with the GPU on (TextureMapper, the
///   compositor 2.52 used) because 2.54's Skia compositor left TV mode's hint
///   bar stale during the background crossfade. On WebKitGTK 2.54.2 with
///   DMABUF on NVIDIA, TextureMapper in turn left desktop covers blank or
///   partly drawn until hovered (user tests 2026-11-11), and Skia does not.
///   GRID stays on Skia, WebKit's default, and has the hint bar redraw
///   itself for a moment after each change instead (`TvHintBar.svelte`).
#[cfg(any(target_os = "linux", test))]
fn webkit_env_overrides(gpu: bool) -> Vec<(&'static str, &'static str)> {
    let mut overrides = vec![("JSC_useDFGJIT", "0")];
    if !gpu {
        overrides.push(("WEBKIT_DISABLE_DMABUF_RENDERER", "1"));
    }
    overrides
}

/// Whether a workaround variable should be set: only if the user has not
/// already chosen a value (even an empty one).
#[cfg(any(target_os = "linux", test))]
fn webkit_override_needed(existing: Option<std::ffi::OsString>) -> bool {
    existing.is_none()
}

#[cfg(target_os = "linux")]
fn apply_webkit_workarounds(gpu: bool) {
    for (name, value) in webkit_env_overrides(gpu) {
        if webkit_override_needed(std::env::var_os(name)) {
            std::env::set_var(name, value);
        }
    }
}

/// Whether the webview renders on the GPU: `GRID_LAUNCHER_HW_ACCEL`
/// (`always` or `never`) when set, else the Hardware acceleration setting
/// (`ui.hardware_acceleration`, on by default). The variable exists for a
/// machine whose window comes up blank with the GPU on: there the setting
/// cannot be reached, but the variable can be set before starting.
#[cfg(any(target_os = "linux", test))]
fn gpu_rendering(env: Option<&str>, setting: bool) -> bool {
    match env.map(str::trim) {
        Some("always") => true,
        Some("never") => false,
        _ => setting,
    }
}

/// [`gpu_rendering`] for this run: the variable, then the setting read from
/// the config file directly (it is needed before anything else has started).
#[cfg(target_os = "linux")]
fn gpu_choice() -> bool {
    gpu_rendering(
        std::env::var("GRID_LAUNCHER_HW_ACCEL").ok().as_deref(),
        Config::load(&Config::default_path())
            .map(|config| config.ui.hardware_acceleration)
            .unwrap_or(true),
    )
}

/// Sets the webview's hardware-acceleration policy to match [`gpu_rendering`]
/// and logs the policy WebKitGTK actually took: it keeps `Never` when it
/// decides it cannot use the GPU, as a WebKitGTK older than 2.54 does with
/// NVIDIA on Wayland (2026-10-30).
#[cfg(target_os = "linux")]
fn apply_hardware_acceleration(window: &tauri::WebviewWindow, gpu: bool) {
    let _ = window.with_webview(move |webview| {
        use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
        let Some(settings) = WebViewExt::settings(&webview.inner()) else {
            return;
        };
        settings.set_hardware_acceleration_policy(if gpu {
            HardwareAccelerationPolicy::Always
        } else {
            HardwareAccelerationPolicy::Never
        });
        tracing::info!(
            "webview: hardware acceleration policy {:?} (GPU rendering {})",
            settings.hardware_acceleration_policy(),
            if gpu { "on" } else { "off" }
        );
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Must run before the webview process is created.
    #[cfg(target_os = "linux")]
    apply_webkit_workarounds(gpu_choice());
    // Logging policy (spec, normative): default filter carries no request or
    // header data anywhere; secrets are structurally unloggable (SecretString).
    // A config that cannot be read logs at the `debug_prints` default (true);
    // `RUST_LOG` still wins over both.
    let debug_prints = Config::load(&Config::default_path())
        .map(|c| c.debug_prints)
        .unwrap_or(true);
    logging::init(debug_prints);
    // `--tv` starts GRID in TV mode (applied in `.setup()`); nothing else on
    // the command line is read, and the mode is never persisted.
    let cli = cli::parse_cli(std::env::args());
    let cache_dir = covers_dir::covers_dir(grid_core::config::data_dir_override());
    let session = Arc::new(SessionManager::new(
        Config::default_path(),
        cache_dir,
        Arc::new(KeyringStore::new()),
    ));
    let cloud = cloud_service::CloudService::new();
    // A SECOND, independent keyring item from the RomM credential above
    // (secrets.rs): clearing one must never clear the other.
    let ra_store: Arc<dyn RaTokenStore> = Arc::new(KeyringStore::new());
    let config_path = Config::default_path();
    // Same directory as config.toml — never re-derive ProjectDirs separately.
    let db_path = config_path
        .parent()
        .expect("config path has a parent directory")
        .join("grid-launcher.db");
    // A registry open failure must not crash startup: it is carried into
    // AppState and surfaced to the UI the first time an install/launch
    // command runs. Opened once and shared: install and launch each get
    // their own Arc clone of the same registry, and on failure both hold
    // the same error string.
    let registry = Registry::open(&db_path)
        .map(Arc::new)
        .map_err(|e| e.to_string());
    // Carry a Python user's settings and library across on the first start
    // (spec 2026-09-10, Part 3). Before any service reads the config, and
    // after the registry is open because the import writes rows into it.
    // Counts only reach the log; no token is ever read.
    //
    // The logging filter above read `debug_prints` before this ran, from a
    // config that did not exist yet, so an imported `debug_prints = false`
    // takes effect from the next start — not this one. Intended, not a bug.
    //
    // `GRID_LAUNCHER_PYTHON_CONFIG` redirects the source file (see
    // `python_import::python_config_path`); the e2e harness sets it on every
    // stage so a throwaway profile never reads a developer's real
    // `~/.grid-launcher/config.json`.
    let python_import = match (&registry, python_import::python_config_path()) {
        (Ok(registry), Some(python_config)) => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            python_import::startup_import(&config_path, &python_config, registry, now)
        }
        _ => None,
    };
    // One-time repair for config entries still carrying an emulator default
    // the catalog has since replaced (e.g. Cemu gaining `-f`). Runs before
    // any service reads the config; a failure is logged and startup
    // continues with the old args.
    match grid_core::autoconfig::entry::migrate_legacy_args_in_config(
        &config_path,
        grid_core::launch::profiles::load_profiles(),
    ) {
        Ok(0) => {}
        Ok(count) => tracing::info!("migrated {count} emulator entries to current default args"),
        Err(e) => tracing::warn!("emulator args migration failed: {e}"),
    }
    // The library move (9b) and the unreachable-library rule. The gate
    // starts closed when a move record exists. Before anything writes into
    // the library, check that its root can be reached: an unreachable root
    // that GRID has stored something in blocks the app (the frontend shows
    // the unreachable-library dialog), and every library step below is
    // skipped, so nothing is written until the user relocates the library
    // or closes the app. A blank root is a first run and passes.
    let library_move = library_move_service::LibraryMoveService::new(config_path.clone());
    let library_reachable = match &registry {
        Ok(registry) => library_move.check_root_at_startup(registry),
        Err(_) => true,
    };
    // The one-shot move to the current library layout: v1's `games/`,
    // `emulators/`, `saves/` split, then v2's data-root repair (the
    // `user_data` links move to the directory the emulator really reads).
    // It runs before the services are built: they cache nothing at
    // construction and `InstallService` re-reads the config per call, but
    // `LaunchService` and the launch hooks must never see a half-moved tree.
    // A failure leaves the version unstamped and is carried to the UI as one
    // toast; grid-core already logged the warn line. The message holds
    // paths only. `relinked` names the entries whose config files the resync
    // below has to rewrite.
    let (layout_migration, relinked) = match &registry {
        Ok(registry) if library_reachable => match grid_core::library::layout_migration::run(
            &config_path,
            registry,
            grid_core::launch::profiles::load_profiles(),
        ) {
            grid_core::library::layout_migration::MigrationOutcome::Skipped => (None, Vec::new()),
            grid_core::library::layout_migration::MigrationOutcome::Completed {
                games_moved,
                emulators_renamed,
                links_changed,
                skipped_duplicates,
                skipped_missing,
                rows_rewritten,
                relinked,
            } => {
                tracing::info!(
                    games_moved,
                    emulators_renamed,
                    links_changed,
                    skipped_duplicates,
                    skipped_missing,
                    rows_rewritten,
                    relinked = relinked.len(),
                    "library moved to the current layout"
                );
                (None, relinked)
            }
            grid_core::library::layout_migration::MigrationOutcome::Failed { message } => {
                (Some(message), Vec::new())
            }
        },
        _ => (None, Vec::new()),
    };
    let install = registry
        .clone()
        .map(|registry| InstallService::new(registry, config_path.clone()));
    // External game stores (GOG, Epic, Amazon, Steam). Reads their config
    // sections and the owned caches now; the login checks (Steam: the first
    // scan) run from `.setup()`. Steam's Web API key slot is the OS keyring.
    let steam_keys: Arc<dyn SteamKeyStore> = Arc::new(KeyringStore::new());
    let stores = stores_service::StoresService::real(config_path.clone(), steam_keys);
    if let Ok(registry) = &registry {
        stores.set_registry(registry.clone());
    }
    // Steam's installs are Downloads rows the queue shows but Steam drives.
    if let Ok(install) = &install {
        stores.steam.set_install(install.clone());
    }
    stores.load();
    // A library move's space check leaves room for what queued installs and
    // backups still hold.
    if let Ok(install) = &install {
        library_move.set_space_ledger(install.space_ledger());
    }
    // The data-root repair moved these entries' user data to the directory
    // the emulator really reads. One full autoconfig pass per entry writes
    // the keys a sync manages into the config files found there.
    // `fresh_install` is false: a repair must not reseed a renderer the user
    // has since changed. A sync does NOT rewrite add-only keys: PCSX2's
    // `[Folders] Bios` is written only when the ini has none, so an
    // existing value stays as it is (the layout migration's own text
    // rewrite of the emulator config files is what repairs absolute paths).
    //
    // Logs carry the entry name only; the RetroAchievements credential stays
    // inside `RaCredentials` for the whole hop.
    if !relinked.is_empty() {
        let library_path = Config::load(&config_path)
            .map(|config| config.library_path)
            .unwrap_or_default();
        for name in &relinked {
            tracing::info!(emulator = %name, "resyncing emulator config after the library layout repair");
            commands::run_emulator_sync(
                name,
                &library_path,
                commands::SyncInputs::from_install(install.as_ref().ok()),
                false,
                grid_core::autoconfig::sync_new_emulator,
            );
        }
    }
    // A move interrupted in Commit is finished now, before any service
    // reads the config; Copy and Cleanup resume from `.setup()` below. The
    // resync is the managed-key pass for every emulator entry.
    if let (Ok(registry), true) = (&registry, library_reachable) {
        let install_for_resync = install.as_ref().ok().cloned();
        library_move.recover_at_startup(registry, &move |config: &Config| {
            commands::resync_all_emulators(config, install_for_resync.as_ref());
            Ok(())
        });
    }
    if let Ok(install) = &install {
        install.set_library_gate(library_move.gate().clone());
        // Moved-file detection (9c), once the layout migration and the
        // move recovery are done: a game moved inside the library is
        // re-pointed before any service reads its row. A no-op while the
        // root is unreachable or a move waits to resume (the gate is closed
        // and the journal exists); every Library refresh runs it again.
        if library_reachable {
            match install.reconcile_library() {
                Ok(report) => tracing::info!(
                    moved = report.moved,
                    missing = report.missing.len(),
                    "library: moved-file check at startup"
                ),
                Err(error) => tracing::warn!(%error, "library: moved-file check failed"),
            }
        }
    }
    cloud.set_library_gate(library_move.gate().clone());
    let firmware = firmware_service::FirmwareService::new();
    firmware.set_library_gate(library_move.gate().clone());
    let launch = registry.map(|registry| {
        let launch = LaunchService::new(registry, config_path);
        launch.set_library_gate(library_move.gate().clone());
        launch
    });
    // A game running right now is not copied from this computer by a
    // backup: its files may change while they are read. Weak, so the
    // install service never keeps the launch service alive.
    if let (Ok(install), Ok(launch)) = (&install, &launch) {
        let weak = Arc::downgrade(launch);
        install.set_running_check(Some(Arc::new(move |rom_id| {
            weak.upgrade().is_some_and(|launch| {
                launch
                    .snapshot()
                    .sessions
                    .iter()
                    .any(|session| session.rom_id == Some(rom_id))
            })
        })));
        // The same for store games, by game key (a running GOG game is not
        // backed up).
        let weak = Arc::downgrade(launch);
        install.set_store_running_check(Some(Arc::new(move |key: &grid_core::stores::GameKey| {
            weak.upgrade().is_some_and(|launch| {
                launch
                    .snapshot()
                    .sessions
                    .iter()
                    .any(|session| &session.key == key)
            })
        })));
    }
    let builder = tauri::Builder::default().manage(AppState {
        session,
        install,
        launch,
        ra_store,
        cloud,
        play_sessions: play_session_service::PlaySessionService::new(),
        images: images::ImageService::new(),
        firmware,
        library_move,
        updates: update_service::UpdateService::new(),
        app_update: app_update::AppUpdateState::new(),
        media_server: std::sync::OnceLock::new(),
        python_import,
        layout_migration,
        drives: drive_service::DriveService::new(),
        gamepad: gamepad::GamepadService::new(),
        ui_mode: commands::tv::UiModeState::new(cli.tv),
        stores: stores.clone(),
    });
    // Embedded WebDriver automation server, gated behind the `e2e` cargo
    // feature so it never ships in a release build (see
    // scripts/check_secret_hygiene.sh, which fails the build if
    // these plugins appear in the default dependency tree).
    #[cfg(feature = "e2e")]
    let builder = builder
        .plugin(tauri_plugin_wdio::init())
        .plugin(tauri_plugin_wdio_webdriver::init());
    // Window geometry across restarts — `_persist_window_geometry` /
    // `_restore_window_geometry` (grid-launcher.py:2362, 2372). The plugin
    // saves size, position and maximized state on exit and restores them
    // when the window is created, replacing Python's base64 blob in
    // config.toml with its own `.window-state.json`.
    //
    // NOT under the `e2e` feature: the plugin writes to Tauri's AppConfig
    // directory, which `GRID_LAUNCHER_DATA_DIR` does not redirect and
    // `scripts/e2e.sh` does not sandbox (it redirects XDG_DATA_HOME,
    // XDG_RUNTIME_DIR and XDG_CACHE_HOME only). Registering it under the
    // harness would write into the developer's real home and make the Xvfb
    // window size carry between stage groups.
    //
    // Fullscreen is neither saved nor restored: it is TV mode's, and the
    // mode is never persisted (a start without `--tv` is a desktop start).
    // `commands::tv::exit_app` leaves fullscreen before exiting, so the
    // exit save records the desktop size, not the screen's.
    #[cfg(not(feature = "e2e"))]
    let builder = builder.plugin(
        tauri_plugin_window_state::Builder::new()
            .with_state_flags(
                tauri_plugin_window_state::StateFlags::all()
                    - tauri_plugin_window_state::StateFlags::FULLSCREEN,
            )
            .build(),
    );
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // TV mode's controller gate follows the window's focus, and a close
        // from TV mode leaves fullscreen first (`commands::tv::exit_app`).
        .on_window_event(|window, event| {
            // The store login window opens over TV mode: while it has the
            // focus the controller still reaches GRID (its d-pad and the
            // on-screen keyboard drive the login page).
            if window.label() == store_auth::LOGIN_WINDOW_LABEL {
                if let tauri::WindowEvent::Focused(focused) = event {
                    let state = window.state::<AppState>();
                    let main_focused = window
                        .app_handle()
                        .get_webview_window("main")
                        .and_then(|main| main.is_focused().ok())
                        .unwrap_or(false);
                    state.gamepad.set_window_focused(*focused || main_focused);
                }
                return;
            }
            if window.label() != "main" {
                return;
            }
            let state = window.state::<AppState>();
            match event {
                tauri::WindowEvent::Focused(focused) => {
                    state.gamepad.set_window_focused(
                        *focused || store_auth::login_window_focused(window.app_handle()),
                    );
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    let mode = state.ui_mode.mode();
                    if mode == commands::tv::UiMode::Tv {
                        api.prevent_close();
                        commands::tv::exit_app(window.app_handle(), mode);
                    }
                }
                _ => {}
            }
        })
        .setup(move |app| {
            // The title carries the running version (doc 10): the About
            // surface and a bug report both read it from here.
            let version = app.package_info().version.to_string();
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title(&format!("GRID Launcher {version}"));
                #[cfg(target_os = "linux")]
                apply_hardware_acceleration(&window, gpu_choice());
            }
            app_update::spawn_check(
                app.handle().clone(),
                app.state::<AppState>().app_update.clone(),
            );
            // TV mode's controller reader sends every input as the
            // `gamepad` event; it starts with TV mode.
            let handle = app.handle().clone();
            app.state::<AppState>().gamepad.set_emitter(move |event| {
                let _ = handle.emit(gamepad::GAMEPAD_EVENT, event);
            });
            if cli.tv {
                if let Err(e) = commands::tv::apply_ui_mode(
                    app.handle(),
                    &app.state::<AppState>(),
                    commands::tv::UiMode::Tv,
                ) {
                    tracing::warn!("--tv: TV mode did not start: {e}");
                }
            }
            // Grant the asset protocol the exact directory the session caches
            // covers in. The static scope in tauri.conf.json is
            // `$CACHE/grid-launcher/covers`, which matches the `ProjectDirs`
            // cache directory only on Linux. On Windows
            // (`%LOCALAPPDATA%\Sixdd6\grid-launcher\cache\covers`) and macOS
            // (`~/Library/Caches/io.github.Sixdd6.grid-launcher/covers`) it
            // names a different place, so every cover request fails with
            // "asset protocol not configured to allow the path". Portable
            // installs and the E2E harness (`GRID_LAUNCHER_DATA_DIR`) move the
            // cache again. Reading the directory back from the session keeps
            // the cache and the scope on one value on every OS.
            let covers_dir =
                covers_dir::asset_scope_dir(&app.state::<AppState>().session).to_path_buf();
            if let Err(e) = app
                .asset_protocol_scope()
                .allow_directory(&covers_dir, true)
            {
                tracing::warn!(
                    "failed to extend asset protocol scope for {}: {e}",
                    covers_dir.display()
                );
            }
            // Store art (GOG covers and screenshots) is cached under
            // `<data_dir>/stores/art` (`ensure_image`'s store branch).
            let art_dir =
                grid_core::stores::art::art_dir(app.state::<AppState>().stores.data_dir());
            let _ = std::fs::create_dir_all(&art_dir);
            if let Err(e) = app.asset_protocol_scope().allow_directory(&art_dir, true) {
                tracing::warn!(
                    "failed to extend asset protocol scope for {}: {e}",
                    art_dir.display()
                );
            }
            let state = app.state::<AppState>();
            // Systems without RomM: the platform maps start from GRID's own
            // catalog (two small embedded JSON files, no keyring, no
            // network), so launch core resolution and firmware routing work
            // before (or without) a RomM platform fetch.
            platform_registry::record(&state, None);
            // RomM as a storefront: every status change (connect,
            // disconnect, reconnect, restore, a 401, a probe starting or
            // ending) reaches the frontend as `romm-changed`. The payload
            // has no secret.
            let handle = app.handle().clone();
            state.session.set_change_hook(Arc::new(move || {
                let state = handle.state::<AppState>();
                let status = commands::romm::status_of(&state);
                let _ = handle.emit(commands::romm::ROMM_CHANGED_EVENT, status);
            }));
            // Config only, never the keyring: the server URL for image
            // filtering, the account the card shows, and "connecting" while
            // a stored connection waits for `romm_restore`.
            if let Err(e) = state.session.prime() {
                tracing::warn!("RomM status: config not read: {e}");
            }
            // The media viewer's video source. Started here rather than at
            // `AppState` construction because it serves out of the image
            // cache directory and must be handed exactly the directory the
            // cache itself uses. A bind failure is not fatal to the app: the
            // slot stays empty and `video_url` says so, in a line that names
            // no port, path or nonce.
            match media_server::MediaServer::start(state.session.cache().dir().to_path_buf()) {
                Ok(server) => {
                    let _ = state.media_server.set(server);
                }
                Err(e) => tracing::warn!("local media server did not start: {e}"),
            }
            // R3: sweep synchronously before any image command can run.
            if let Ok(install) = &state.install {
                // A registry read failure must never turn into an empty
                // pinned set: that would let the sweep evict installed
                // games' covers. Skip the sweep and log only the error text
                // — never a path or URL — the hook still gets installed so
                // a later replenish/prefetch keeps working.
                match install.registry().all() {
                    Ok(rows) => {
                        let base = Config::load(&Config::default_path())
                            .map(|c| c.server_url)
                            .unwrap_or_default();
                        images::ImageService::sweep_at_startup(state.session.cache(), &rows, &base);
                    }
                    Err(e) => {
                        tracing::warn!("image cache sweep skipped: registry read failed: {e}");
                    }
                }
                let session = state.session.clone();
                install.set_image_hook(Arc::new(move |fields| {
                    images::ImageService::spawn_prefetch(session.clone(), fields);
                }));
            }
            if let Ok(install) = &state.install {
                let handle = app.handle().clone();
                let stores = state.stores.clone();
                install.set_notify(Arc::new(move |snapshot| {
                    stores.observe_downloads(&snapshot);
                    let _ = handle.emit("downloads-changed", snapshot);
                }));
                // Reads the keyring and the config so D1 (a newly installed
                // or newly added emulator) picks up an existing
                // RetroAchievements login automatically, with no separate
                // wiring at either call site.
                let ra_store = state.ra_store.clone();
                install.set_ra_provider(Arc::new(move || {
                    let token = ra_store.load().ok().flatten()?;
                    let username = Config::load(&Config::default_path())
                        .map(|c| c.retroachievements_username)
                        .unwrap_or_default();
                    Some(RaCredentials::new(username, token))
                }));

                // --- firmware triggers (Task 15) -------------------------
                // grid-core cannot spawn these itself: they need a live
                // `RommClient` out of the session and Tauri's async runtime.
                // Each hook body is deliberately trivial — every decision
                // lives in `FirmwareService`, which returns silently when
                // there is nothing to do.
                //
                // One hook, two effects: the firmware pass above, and the
                // update-set recompute below. grid-core fires this hook from
                // the base, update and native-update merge finalizes — every
                // path that lays a full registry row down, which is exactly
                // doc 10's post-install re-check trigger.
                let firmware = state.firmware.clone();
                let session = state.session.clone();
                let install_for_game = install.clone();
                let updates = state.updates.clone();
                let handle = app.handle().clone();
                let cloud_for_game = state.cloud.clone();
                install.set_game_finalized_hook(Arc::new(move |record| {
                    // Native games: look up PCGamingWiki save locations now,
                    // so auto-restore/auto-upload work from the first play
                    // without the save panel ever being opened.
                    cloud_for_game.spawn_pcgw_lookup(Config::default_path(), record.clone());
                    firmware.spawn_for_game(
                        handle.clone(),
                        session.clone(),
                        install_for_game.clone(),
                        record,
                        firmware_service::FirmwareTrigger::Install,
                    );
                    updates.spawn_refresh(
                        handle.clone(),
                        session.clone(),
                        install_for_game.clone(),
                    );
                }));

                let firmware = state.firmware.clone();
                let session = state.session.clone();
                let install_for_emulator = install.clone();
                let handle = app.handle().clone();
                let drives_for_emulator = state.drives.clone();
                install.set_emulator_installed_hook(Arc::new(move |installed| {
                    // First-run setup: the defaults the user chose for this
                    // emulator's platforms, applied now that its entry exists.
                    // Off the hook's thread: it loads and saves the config.
                    let setup_handle = handle.clone();
                    let setup_name = installed.name.clone();
                    let setup_fresh = installed.fresh;
                    let setup_source = installed.server_source.clone();
                    let setup_drives = drives_for_emulator.clone();
                    let setup_firmware = firmware.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        let outcomes = commands::setup::apply_after_install(
                            &Config::default_path(),
                            &setup_name,
                            setup_source.as_deref(),
                        );
                        // The completion toast, worded per `fresh` by the
                        // frontend: this is the only signal an install/update
                        // finished writing its entry. Sent once the defaults
                        // are applied, so it can name the systems that now
                        // use it ("Used for <system>").
                        let _ = setup_handle.emit(
                            commands::EMULATOR_INSTALLED_EVENT,
                            commands::EmulatorInstalledEvent {
                                name: setup_name.clone(),
                                fresh: setup_fresh,
                                used_for: commands::used_for(&outcomes),
                            },
                        );
                        if !outcomes.is_empty() {
                            let _ =
                                setup_handle.emit(commands::setup::SETUP_DEFAULTS_EVENT, outcomes);
                        }
                        // Firmware a drive install waited on: now that the
                        // defaults are applied, every platform whose
                        // emulator resolves gets the drive's firmware.
                        drive_service::install_waiting_firmware(
                            &setup_drives,
                            &setup_firmware,
                            &setup_handle,
                        );
                    });
                    // A REINSTALL over an existing entry keeps whatever
                    // firmware is already there; a managed compat tool has
                    // no firmware at all.
                    if !installed.fresh || installed.compat_tool {
                        return;
                    }
                    firmware.spawn_for_emulator(
                        session.clone(),
                        install_for_emulator.clone(),
                        installed.name,
                    );
                }));

                // The compat-tool picker's only refresh signal: a managed
                // install finishes in the background, with no command in
                // flight to return the new list on.
                let handle = app.handle().clone();
                install.set_compat_tools_hook(Arc::new(move || {
                    // Settings › Systems › Windows: a compat tool picked to
                    // download becomes the default once its record exists,
                    // before the picker is told to re-read.
                    commands::specials::apply_compat_default_after_install(&Config::default_path());
                    let _ = handle.emit(commands::specials::COMPAT_TOOLS_CHANGED_EVENT, ());
                }));
            }
            // External game stores: events to the frontend, TV mode's
            // silent-only installers, the login check, the update check.
            {
                let handle = app.handle().clone();
                state.stores.set_emitter(Arc::new(move |event| {
                    use commands::stores::{
                        STORES_CHANGED_EVENT, STORE_LOGIN_EVENT, STORE_NOTICE_EVENT,
                    };
                    use stores_service::StoreEvent;
                    let _ = match event {
                        StoreEvent::Changed(statuses) => {
                            handle.emit(STORES_CHANGED_EVENT, statuses)
                        }
                        StoreEvent::Login(login) => handle.emit(STORE_LOGIN_EVENT, login),
                        StoreEvent::Notice(notice) => handle.emit(STORE_NOTICE_EVENT, notice),
                    };
                }));
                if let Ok(install) = &state.install {
                    // A Windows installer's own setup window opens only in
                    // desktop mode (TVStores #3).
                    let handle = app.handle().clone();
                    install.set_wizard_allowed(Arc::new(move || {
                        handle.state::<AppState>().ui_mode.mode() != commands::tv::UiMode::Tv
                    }));
                    // itch.io's jobs run setup programs through their own
                    // context; the same rule holds.
                    state
                        .stores
                        .itch
                        .set_wizard_allowed(install.wizard_allowed());
                }
                if let Ok(launch) = &state.launch {
                    state.stores.install_session_finished_hook(launch);
                    // The stores' launch hook (`StoreLaunchRouter`): Epic's
                    // launch ticket, Amazon's FUEL environment.
                    state.stores.install_launch_hook(launch);
                }
                let stores = state.stores.clone();
                let updates = state.updates.clone();
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    stores.check_login().await;
                    // Steam's background scan of its libraries (every 15 s).
                    stores.steam.spawn_background();
                    updates.spawn_store_check(handle.clone(), stores.gog.clone());
                    updates.spawn_store_check(handle.clone(), stores.epic.clone());
                    updates.spawn_store_check(handle.clone(), stores.amazon.clone());
                    updates.spawn_store_check(handle, stores.itch.clone());
                });
            }
            if let Ok(launch) = &state.launch {
                let handle = app.handle().clone();
                let gamepad = state.gamepad.clone();
                launch.set_notify(Arc::new(move |snapshot| {
                    // The gate tracks running games. When the last one ends,
                    // GRID (minimized by "Back to the game") comes back to
                    // the front, focused, so the controller reaches it again.
                    let running = !snapshot.sessions.is_empty();
                    let was_running = gamepad.games_running();
                    gamepad.set_games_running(running);
                    if was_running && !running && gamepad.tv_active() {
                        if let Some(window) = handle.get_webview_window("main") {
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    let _ = handle.emit("sessions-changed", snapshot);
                }));
                // Settings sync before every emulated launch (doc 05
                // call-site table). `LaunchService` fires it only for a
                // RetroArch or RPCS3 entry, on its blocking pool, and it logs
                // its own failures — a bad sync never fails a launch.
                let install_for_sync = state.install.as_ref().ok().cloned();
                launch.set_pre_launch_hook(Arc::new(move |name: &str, _path: &str| {
                    commands::sync_emulator_settings(name, install_for_sync.as_ref());
                }));
                // Cloud auto-upload trigger: fires per reaped session,
                // after the notify emit above, with no lock held (see
                // `CloudService::install_session_finished_hook`).
                if let Ok(install) = &state.install {
                    state.cloud.install_session_finished_hook(
                        app.handle().clone(),
                        launch,
                        state.session.clone(),
                        install.clone(),
                        Config::default_path(),
                    );
                    // Play activity (Q10): a second listener on the same
                    // hook. It queues a finished session (>= 30 s) in the
                    // registry outbox and tries to send it; offline, it
                    // waits for the next connect (see play_session_service.rs).
                    state.play_sessions.install_session_finished_hook(
                        launch,
                        state.session.clone(),
                        install.registry(),
                    );
                }
                // `.setup` runs on the main thread with no tokio runtime
                // entered, but `spawn_poll_loop` calls `tokio::spawn`
                // internally, which panics ("there is no reactor running")
                // outside of one. Rule: any non-command Tauri code that
                // reaches `tokio::spawn` must go through
                // `tauri::async_runtime::spawn` (or otherwise run inside
                // Tauri's async runtime) first, so the inner `tokio::spawn`
                // inherits a valid context.
                let launch_for_loop = launch.clone();
                tauri::async_runtime::spawn(async move {
                    launch_for_loop.spawn_poll_loop();
                });
            }
            // Backup drives: the 2 s scan. Spawned through Tauri's runtime
            // for the same reason as the launch poll loop above.
            state
                .drives
                .spawn_poll_loop(app.handle().clone(), state.install.as_ref().ok().cloned());
            // 9b: a library move stopped in Copy or Cleanup (a crash or a
            // close) resumes in the background. The frontend reads
            // `resumed` from `library_move_status` and says "Resuming the
            // library move to <new>" once: this runs before it listens.
            if state.library_move.has_pending_resume() {
                match commands::library_move::move_context(&state, app.handle()) {
                    Ok(ctx) => match state.library_move.resume(&ctx) {
                        Ok(outcome) => tracing::info!("library move resume: {outcome:?}"),
                        Err(e) => tracing::warn!("library move not resumed: {e}"),
                    },
                    Err(e) => tracing::warn!("library move not resumed: {e}"),
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::tv::get_ui_mode,
            commands::tv::set_ui_mode,
            commands::tv::gamepad_list,
            commands::tv::tv_yield_to_game,
            commands::tv::quit_app,
            commands::tv::list_folder,
            commands::tv::read_clipboard_text,
            commands::tv::clipboard_has_text,
            #[cfg(feature = "e2e")]
            commands::tv::e2e_gamepad_inject,
            #[cfg(feature = "e2e")]
            commands::tv::e2e_clipboard_write,
            commands::romm::romm_status,
            commands::romm::romm_restore,
            commands::romm::romm_connect,
            commands::romm::romm_reconnect,
            commands::romm::romm_disconnect,
            commands::romm::romm_collections,
            commands::romm::romm_collection_games,
            commands::romm::romm_platform_covers,
            commands::welcome::welcome_status,
            commands::welcome::finish_welcome,
            commands::list_platforms,
            commands::list_games,
            commands::discover::discover_feed,
            commands::discover::discover_recently_added,
            commands::discover::image_dominant_shade,
            commands::get_rom_detail,
            commands::get_achievements,
            commands::ensure_image,
            commands::video_url,
            commands::ensure_background_variant,
            commands::open_youtube_video,
            commands::youtube_embed_url,
            commands::install_game,
            commands::cancel_install,
            commands::retry_install,
            commands::delete_failed_installer,
            commands::dismiss_download,
            commands::uninstall_game,
            commands::list_downloads,
            commands::list_installed,
            commands::get_library_path,
            commands::set_library_path,
            commands::library_path::check_library_path,
            commands::library_path::library_start_fresh_preview,
            commands::library_path::library_start_fresh_keep,
            commands::library_path::library_start_fresh_delete,
            commands::library_move::library_move_preview,
            commands::library_move::library_move_start,
            commands::library_move::library_move_cancel,
            commands::library_move::library_move_resume,
            commands::library_move::library_move_status,
            commands::library_move::library_unreachable_status,
            commands::library_move::library_relocate,
            commands::library_move::library_unreachable_close,
            commands::get_ui_settings,
            commands::set_ui_settings,
            commands::open_server_page,
            commands::open_config_folder,
            commands::config_folder_path,
            commands::romm_emulators::romm_emulators,
            commands::romm_emulators::romm_emulator_install,
            commands::romm_emulators::romm_emulator_file_install,
            commands::romm_emulators::romm_emulator_file_uninstall,
            commands::romm_emulators::open_emulators_folder,
            commands::romm_emulators::open_packaging_guide,
            commands::show_emulator_folder,
            commands::platform_firmware_status,
            commands::install_firmware_for_platform,
            commands::launch_game,
            commands::launch_game_key,
            commands::stop_game,
            commands::list_sessions,
            commands::list_emulators,
            commands::emulator_facts,
            commands::emulator_companions,
            commands::save_emulator,
            commands::delete_emulator,
            commands::launch_emulator,
            commands::list_profiles,
            commands::match_profile,
            commands::get_launch_defaults,
            commands::set_default_emulator,
            commands::compatible_emulators,
            commands::retroarch_core_options,
            commands::set_retroarch_core,
            commands::list_emulator_catalog,
            commands::install_emulator,
            commands::check_emulator_update,
            commands::update_emulator,
            commands::set_retroachievements_credentials,
            commands::retroachievements_login,
            commands::get_retroachievements_status,
            commands::clear_retroachievements_credentials,
            commands::sync_ra_username_to_romm,
            commands::cloud::cloud_panel_info,
            commands::cloud::cloud_records,
            commands::cloud::cloud_upload,
            commands::cloud::cloud_restore,
            commands::cloud::cloud_delete,
            commands::cloud::native_save_paths,
            commands::cloud::native_add_manual_save_path,
            commands::cloud::native_remove_save_path,
            commands::cloud::cloud_settings,
            commands::cloud::set_cloud_settings,
            commands::specials::install_content,
            commands::specials::install_native_update,
            commands::specials::content_availability,
            commands::specials::install_block_reason,
            commands::specials::native_game_settings,
            commands::specials::set_native_game_settings,
            commands::specials::reload_native_launch,
            commands::specials::list_compat_tools,
            commands::specials::set_default_compat_tool,
            commands::specials::list_compat_tool_catalog,
            commands::specials::install_compat_tool,
            commands::specials::install_compat_tool_as_default,
            commands::specials::install_umu_launcher,
            commands::specials::rpcs3_firmware_status,
            commands::specials::install_ps3_firmware,
            commands::specials::cancel_download_for_rom,
            commands::updates::list_updates,
            commands::updates::update_game,
            commands::updates::app_version,
            commands::updates::app_update_notice,
            commands::updates::python_import_notice,
            commands::updates::layout_migration_notice,
            commands::updates::open_release_page,
            commands::logging::get_debug_prints,
            commands::logging::set_debug_prints,
            commands::relink::list_server_roms_for_platform,
            commands::setup::setup_platform_options,
            commands::systems::system_platforms,
            commands::systems::firmware_expected,
            commands::systems::locate_firmware_files,
            commands::systems::locate_ps3_firmware,
            commands::library_path::suggested_library_path,
            commands::setup::setup_status,
            commands::setup::skip_platform_setup,
            commands::setup::start_platform_setup,
            commands::setup::install_for_systems,
            commands::relink::link_installed_row,
            commands::relink::remove_from_library,
            commands::relink::locate_installed_row,
            commands::backups::list_drives,
            commands::backups::setup_drive,
            commands::backups::rename_drive,
            commands::backups::set_drive_os,
            commands::backups::remove_grid_files_size,
            commands::backups::remove_grid_files,
            commands::backups::forget_drive,
            commands::backups::open_drive_folder,
            commands::backups::drive_games,
            commands::backups::drive_asset,
            commands::backups::plan_backup,
            commands::backups::start_backup,
            commands::backups::install_from_drive,
            commands::backups::remove_from_drive,
            commands::backups::get_backup_settings,
            commands::backups::set_backup_include_firmware,
            commands::stores::stores_status,
            commands::stores::store_library,
            commands::stores::store_refresh,
            commands::stores::store_check_updates,
            commands::stores::store_connect,
            commands::stores::store_cancel_login,
            commands::stores::store_disconnect,
            commands::stores::itch_open_login_browser,
            commands::stores::itch_cancel_login,
            commands::stores::itch_login_api_key,
            commands::stores::store_collections,
            commands::stores::itch_collections,
            commands::stores::itch_collection_games,
            commands::stores::itch_open_page,
            commands::stores::store_open_library,
            commands::stores::steam_test,
            commands::stores::steam_save,
            commands::stores::steam_remove_key,
            commands::stores::steam_recheck_client,
            commands::stores::steam_open,
            commands::stores::steam_stop_waiting,
            commands::stores::store_install_tool,
            commands::stores::store_login_type,
            commands::stores::store_set_install_dir,
            commands::stores::store_set_cloud_saves,
            commands::stores::store_install_options,
            commands::stores::store_install,
            commands::stores::store_update,
            commands::stores::store_repair,
            commands::stores::store_setup_steps,
            commands::stores::store_uninstall,
            commands::stores::store_install_dlc,
            commands::stores::store_remove_dlc,
            commands::stores::store_game_settings,
            commands::stores::store_set_game_settings,
            commands::stores::store_cloud_state,
            commands::stores::store_cloud_sync,
            commands::stores::store_cloud_resolve,
            commands::stores::offline_inspect,
            commands::stores::store_free_space,
            commands::stores::store_game_executables,
            commands::stores::offline_install,
            commands::stores::plan_store_backup,
            commands::stores::start_store_backup,
            commands::stores::drive_store_games,
            commands::stores::install_store_from_drive,
            commands::stores::remove_store_from_drive,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // GRID exits: itch.io's butler daemon stops gracefully
            // (`Meta.Shutdown`); its --destiny-pid ends it anyway if not.
            if let tauri::RunEvent::Exit = event {
                let stores = app.state::<AppState>().stores.clone();
                tauri::async_runtime::block_on(stores.shutdown());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{gpu_rendering, webkit_env_overrides, webkit_override_needed};

    #[test]
    fn gpu_rendering_follows_the_variable_then_the_setting() {
        assert!(gpu_rendering(None, true));
        assert!(!gpu_rendering(None, false));
        assert!(gpu_rendering(Some("always"), false));
        assert!(!gpu_rendering(Some(" never "), true));
        // Anything else leaves the setting in charge.
        assert!(gpu_rendering(Some("on"), true));
        assert!(!gpu_rendering(Some(""), false));
    }

    #[test]
    fn webkit_workarounds_apply_only_when_unset() {
        assert!(webkit_override_needed(None));
        assert!(!webkit_override_needed(Some("0".into())));
        assert!(!webkit_override_needed(Some("1".into())));
        assert!(!webkit_override_needed(Some(String::new().into())));
    }

    #[test]
    fn the_dfg_jit_is_always_off_and_dmabuf_only_without_the_gpu() {
        // No compositor override: 2.54's Skia compositor stays (desktop
        // covers went blank on TextureMapper).
        assert_eq!(webkit_env_overrides(true), vec![("JSC_useDFGJIT", "0")]);
        assert_eq!(
            webkit_env_overrides(false),
            vec![
                ("JSC_useDFGJIT", "0"),
                ("WEBKIT_DISABLE_DMABUF_RENDERER", "1")
            ]
        );
    }
}

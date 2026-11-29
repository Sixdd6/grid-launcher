//! itch.io installs, updates and uninstalls on top of butlerd
//! ([`super::butlerd::Client`]), as Downloads jobs shaped like the other
//! stores' (`library::queue::StoreJobRunner`).
//!
//! A job's download half makes sure GRID's itch folder is one of butler's
//! install locations, queues the upload (`Install.Queue`; an update queues
//! the cave with the chosen upload and build) and runs `Install.Perform`,
//! its `Progress` notifications feeding the Downloads row. A cancel asks
//! butler to stop (`Install.Cancel`) and ends the job as cancelled.
//!
//! The finalize half places the game: when butler left a Windows setup
//! program ([`super::installer::detect_setup`]) GRID runs it into the game
//! folder (in the game's Proton prefix off Windows); otherwise GRID asks
//! butler for launch targets (`Launch.GetTargets`) and picks one
//! ([`super::launch::choose_target`]). Then it writes the row through
//! [`super::row::itch_row`]. A fresh install that fails or is cancelled in
//! the finalize is uninstalled again (butler's cave and GRID's folder), so
//! a failed install leaves no row and no files, with one exception: a setup
//! program that couldn't run silently where its window may not open (TV
//! mode, [`LibraryError::InstallerSilentFailed`]) is moved to
//! [`KEPT_DIR`] under GRID's itch folder first, and the job reports it
//! ([`StoreJobRunner::kept_installer`]) for Downloads' Delete setup
//! program.
//!
//! The butlerd client is async and the job halves run on the blocking
//! pool: each half drives its calls on the app's runtime
//! ([`ItchJobCtx::runtime`]). Never call them from an async task.
//!
//! butler's output is never logged or forwarded; its errors reach the user
//! as butler's (or itch.io's) own words through [`StoreError`].

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::runtime::Handle;

use super::butlerd::{ButlerdError, Client, InstallEvent, Uploads};
use super::installer::{self, detect_setup, SetupRun, GAME_SUBDIR};
use super::launch::{choose_target, find_executable, Host, PickedTarget, TargetPlatform};
use super::meta::{ItchLaunchTarget, ItchMeta};
use super::row::{game_folder, itch_row, title_of};
use super::types::{Build, Game, InstallLocation, InstallQueueResult, Platforms, Upload};
use super::update::{version_label, ItchUpdate};
use crate::library::queue::{JobPhase, StoreJob, StoreJobRunner, StoreOp, StoreProgressSink};
use crate::library::registry::{InstalledGame, Registry};
use crate::library::specials::native::LAUNCH_SOURCE_USER;
use crate::library::LibraryError;
use crate::stores::gog::install::{dir_size, removal_refusal};
use crate::stores::offline::default_prefix;
use crate::stores::offline::exec::{self, InstallerSpawner, Watch};
use crate::stores::{StoreError, StoreKind};

/// How often the download half looks at the cancel flag.
const CANCEL_POLL: Duration = Duration::from_millis(100);
/// How long a cancelled `Install.Perform` has to wind down.
const CANCEL_WAIT: Duration = Duration::from_secs(10);

/// The folder under GRID's itch folder ([`ItchJobCtx::install_root`]) that
/// keeps a setup program which couldn't run silently, after its failed
/// fresh install was rolled back. Hidden, and holds no butler receipt, so
/// butler's location scan passes it by.
pub const KEPT_DIR: &str = ".grid-kept-setups";

/// Where a fresh install of `game_id` keeps its setup program `file_name`
/// ([`KEPT_DIR`]).
pub fn kept_setup_path(install_root: &Path, game_id: i64, file_name: &str) -> PathBuf {
    install_root
        .join(KEPT_DIR)
        .join(format!("{game_id}-{file_name}"))
}

/// The finished entry's warning when GRID found no program to start.
pub const NO_TARGET_WARNING: &str =
    "GRID couldn't find the game's program. Choose it in Game Settings.";

/// Upload types that are not a game to install.
pub const SKIPPED_UPLOAD_KINDS: [&str; 12] = [
    "html",
    "flash",
    "soundtrack",
    "audio_assets",
    "graphical_assets",
    "book",
    "video",
    "documentation",
    "mod",
    "sourcecode",
    "comic",
    "physical_game",
];

// --- picking an upload ---------------------------------------------------------

/// The build an upload gives GRID on `host`, and its tier (0: native, 1: a
/// Windows build through Proton); `None` when nothing in it runs here.
pub fn upload_platform(upload: &Upload, host: Host) -> Option<(TargetPlatform, u8)> {
    let native = host.native_platform();
    if native.listed_in(&upload.platforms) {
        return Some((native, 0));
    }
    if host.runs_windows_via_proton() && TargetPlatform::Windows.listed_in(&upload.platforms) {
        return Some((TargetPlatform::Windows, 1));
    }
    None
}

/// Whether an upload can be a game install at all: not a soundtrack,
/// book, video, document, mod, asset pack, source code or browser game,
/// and not a preorder.
pub fn is_installable(upload: &Upload) -> bool {
    let kind = upload.kind.trim().to_ascii_lowercase();
    !upload.preorder && !SKIPPED_UPLOAD_KINDS.contains(&kind.as_str())
}

/// How well an upload's arch for `platform` suits `host`: 0 for `all` or
/// the host's own, 1 for anything else (`386` on a 64-bit host).
fn upload_arch_rank(upload: &Upload, platform: TargetPlatform, host: Host) -> u8 {
    let arch = match platform {
        TargetPlatform::Linux => &upload.platforms.linux,
        TargetPlatform::Windows => &upload.platforms.windows,
        TargetPlatform::Macos => &upload.platforms.osx,
    };
    let arch = arch.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    let own = match host.arch {
        super::launch::HostArch::Amd64 => "amd64",
        super::launch::HostArch::X86 => "386",
        super::launch::HostArch::Arm64 => "arm64",
        super::launch::HostArch::Other => "",
    };
    u8::from(!(arch == "all" || arch.is_empty() || arch == own))
}

/// The upload GRID offers by default on `host`, from `Install.GetUploads`
/// (both its lists: butler files a Windows build under
/// `incompatibleUploads` on Linux). Rules, in order:
///
/// 1. only installable uploads ([`is_installable`]) with a build that runs
///    here ([`upload_platform`]);
/// 2. a native build before a Windows build through Proton;
/// 3. a full game before a demo;
/// 4. the host's own arch (or `all`) before another;
/// 5. the newest (the highest upload id), then the largest.
pub fn pick_default_upload(uploads: &Uploads, host: Host) -> Option<(Upload, TargetPlatform)> {
    uploads
        .uploads
        .iter()
        .chain(uploads.incompatible_uploads.iter())
        .filter(|upload| is_installable(upload))
        .filter_map(|upload| upload_platform(upload, host).map(|(p, tier)| (upload, p, tier)))
        .min_by_key(|(upload, platform, tier)| {
            (
                *tier,
                upload.demo,
                upload_arch_rank(upload, *platform, host),
                std::cmp::Reverse(upload.id),
                std::cmp::Reverse(upload.size),
            )
        })
        .map(|(upload, platform, _)| (upload.clone(), platform))
}

// --- install locations ------------------------------------------------------------

/// The id of butler's install location at `root`, comparing paths
/// component by component (a trailing separator doesn't matter).
pub fn location_id(locations: &[InstallLocation], root: &Path) -> Option<String> {
    locations
        .iter()
        .find(|location| Path::new(location.path.trim()) == root)
        .map(|location| location.id.clone())
        .filter(|id| !id.is_empty())
}

/// GRID's itch folder as one of butler's install locations: the existing
/// one, else a new one (the folder created first).
pub async fn ensure_location(client: &Client, root: &Path) -> Result<String, LibraryError> {
    if root.as_os_str().is_empty() {
        return Err(LibraryError::LibraryPathUnset);
    }
    let locations = client
        .install_locations_list()
        .await
        .map_err(butler_error)?;
    if let Some(id) = location_id(&locations, root) {
        return Ok(id);
    }
    fs::create_dir_all(root)?;
    let path = root.to_string_lossy();
    if let Some(added) = client
        .install_locations_add(&path)
        .await
        .map_err(butler_error)?
        .filter(|l| !l.id.is_empty())
    {
        return Ok(added.id);
    }
    let locations = client
        .install_locations_list()
        .await
        .map_err(butler_error)?;
    location_id(&locations, root).ok_or_else(|| {
        LibraryError::Extract("butler didn't add GRID's itch.io folder.".to_string())
    })
}

// --- progress ---------------------------------------------------------------------

/// Turns `Install.Perform`'s notifications into the Downloads row's
/// `(done, total, bytes per second)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressTracker {
    /// The bytes the task moves: `TaskStarted`'s size, else the upload's.
    pub total: u64,
}

impl ProgressTracker {
    /// The report for `event`, `None` for one that moves nothing.
    pub fn on(&mut self, event: &InstallEvent) -> Option<(u64, u64, f64)> {
        match event {
            InstallEvent::TaskStarted(started) => {
                if started.total_size > 0 {
                    self.total = started.total_size as u64;
                }
                Some((0, self.total, 0.0))
            }
            InstallEvent::Progress(progress) => {
                let fraction = if progress.progress.is_finite() {
                    progress.progress.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let done = (fraction * self.total as f64).round() as u64;
                let bps = if progress.bps.is_finite() && progress.bps > 0.0 {
                    progress.bps
                } else {
                    0.0
                };
                Some((done.min(self.total), self.total, bps))
            }
            InstallEvent::TaskSucceeded => Some((self.total, self.total, 0.0)),
        }
    }
}

/// butler's error as a Downloads failure, in butler's (itch.io's) words.
fn butler_error(error: ButlerdError) -> LibraryError {
    match StoreError::from(error) {
        StoreError::Library(inner) => inner,
        other => LibraryError::Extract(other.to_string()),
    }
}

/// Runs `Install.Perform`, feeding `progress`, until it ends or `cancel`
/// is set; a cancel asks butler to stop (`Install.Cancel`), gives the
/// perform [`CANCEL_WAIT`] to wind down, and is [`LibraryError::Cancelled`].
/// Returns the cave id.
pub async fn perform(
    client: &Client,
    queued: &InstallQueueResult,
    total_hint: u64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64, f64),
) -> Result<String, LibraryError> {
    let mut tracker = ProgressTracker { total: total_hint };
    progress(0, tracker.total, 0.0);
    let run = client.install_perform(&queued.id, &queued.staging_folder, |event| {
        if let Some((done, total, bps)) = tracker.on(&event) {
            progress(done, total, bps);
        }
    });
    tokio::pin!(run);
    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        tokio::select! {
            result = &mut run => {
                let cave = result.map_err(butler_error)?;
                return Ok(if cave.is_empty() { queued.cave_id.clone() } else { cave });
            }
            () = tokio::time::sleep(CANCEL_POLL) => {}
        }
    }
    let _ = client.install_cancel(&queued.id).await;
    let _ = tokio::time::timeout(CANCEL_WAIT, &mut run).await;
    Err(LibraryError::Cancelled)
}

// --- jobs -------------------------------------------------------------------------

/// What every itch job needs from the app.
#[derive(Clone)]
pub struct ItchJobCtx {
    pub registry: Arc<Registry>,
    /// The signed-in butlerd connection.
    pub client: Client,
    /// The runtime the client's calls run on (the jobs run on its blocking
    /// pool).
    pub runtime: Handle,
    /// butler's profile (the itch user id).
    pub profile_id: i64,
    /// GRID's itch.io games folder (`<library>/itch.io` unless configured):
    /// butler's install location.
    pub install_root: PathBuf,
    /// The compat tool a Windows build runs with when the user chose none.
    pub default_compat_tool: String,
    /// Whether a setup program's own window may open (desktop mode).
    pub wizard_allowed: Arc<dyn Fn() -> bool + Send + Sync>,
    /// What starts setup programs (tests script it).
    pub spawner: Arc<dyn InstallerSpawner>,
    pub watch: Watch,
    pub host: Host,
}

impl ItchJobCtx {
    /// A context with the real process spawner, the default timing and
    /// this computer as the host.
    pub fn new(
        registry: Arc<Registry>,
        client: Client,
        runtime: Handle,
        profile_id: i64,
        install_root: PathBuf,
        default_compat_tool: String,
        wizard_allowed: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> ItchJobCtx {
        ItchJobCtx {
            registry,
            client,
            runtime,
            profile_id,
            install_root,
            default_compat_tool,
            wizard_allowed,
            spawner: exec::system_spawner(),
            watch: Watch::default(),
            host: Host::current(),
        }
    }
}

/// What the user chose to install.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItchInstallRequest {
    /// The itch page (from `Install.GetUploads` or the owned key).
    pub game: Game,
    /// The upload ([`pick_default_upload`], or the user's pick).
    pub upload: Upload,
    /// The owned key, `None` for a free game.
    pub download_key_id: Option<i64>,
    /// The compat tool for a Windows build, `""` for the default.
    pub compat_tool: String,
}

/// What the download half left for the finalize.
#[derive(Debug, Clone)]
struct Performed {
    cave_id: String,
    install_dir: PathBuf,
}

/// One itch job.
struct ItchJob {
    ctx: ItchJobCtx,
    op: StoreOp,
    game: Game,
    upload: Upload,
    build: Option<Build>,
    download_key_id: Option<i64>,
    compat_tool: String,
    /// The installed row (an update).
    old_row: Option<InstalledGame>,
    performed: Mutex<Option<Performed>>,
    /// The setup program the last failed finalize kept
    /// ([`StoreJobRunner::kept_installer`]).
    kept_setup: Mutex<Option<PathBuf>>,
}

/// The install job for `req`.
pub fn install_job(req: ItchInstallRequest, ctx: ItchJobCtx) -> StoreJob {
    let build = req.upload.build.clone().filter(|b| b.id > 0);
    store_job(ItchJob {
        ctx,
        op: StoreOp::Install,
        game: req.game,
        upload: req.upload,
        build,
        download_key_id: req.download_key_id,
        compat_tool: req.compat_tool,
        old_row: None,
        performed: Mutex::new(None),
        kept_setup: Mutex::new(None),
    })
}

/// The update job that installs `update` over the installed `row`. A game
/// a setup program installed gets the new setup program run over the same
/// folder and prefix.
pub fn update_job(row: &InstalledGame, update: &ItchUpdate, ctx: ItchJobCtx) -> StoreJob {
    let meta = ItchMeta::from_json(&row.store_meta);
    let game_id = if meta.game_id > 0 {
        meta.game_id
    } else {
        row.store_id.trim().parse().unwrap_or(0)
    };
    store_job(ItchJob {
        ctx,
        op: StoreOp::Update,
        game: Game {
            id: game_id,
            title: row.title.clone(),
            short_text: row.description.clone(),
            ..Default::default()
        },
        upload: update.upload.clone(),
        build: update.build.clone().filter(|b| b.id > 0),
        download_key_id: meta.download_key_id,
        compat_tool: row.native_compat_tool.clone(),
        old_row: Some(row.clone()),
        performed: Mutex::new(None),
        kept_setup: Mutex::new(None),
    })
}

fn store_job(job: ItchJob) -> StoreJob {
    let store_id = if job.game.id > 0 {
        job.game.id.to_string()
    } else {
        job.old_row
            .as_ref()
            .map(|r| r.store_id.trim().to_string())
            .unwrap_or_default()
    };
    StoreJob {
        source: StoreKind::Itch,
        store_id,
        op: job.op,
        title: title_of(&job.game, job.game.id),
        drive: None,
        runner: Arc::new(job),
    }
}

/// The place a job found for the game: its meta and the entry's warning.
struct Placed {
    meta: ItchMeta,
    warning: String,
}

impl ItchJob {
    fn old_meta(&self) -> Option<ItchMeta> {
        self.old_row
            .as_ref()
            .map(|row| ItchMeta::from_json(&row.store_meta))
    }

    fn compat(&self) -> String {
        let chosen = self.compat_tool.trim();
        if chosen.is_empty() {
            self.ctx.default_compat_tool.trim().to_string()
        } else {
            chosen.to_string()
        }
    }

    /// The prefix a Windows build in `dir` uses: the installed row's when
    /// it has one, else `default`.
    fn prefix_or(&self, default: PathBuf) -> PathBuf {
        self.old_meta()
            .and_then(|meta| meta.prefix)
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .unwrap_or(default)
    }

    fn base_meta(&self, cave_id: &str, install_dir: &Path) -> ItchMeta {
        ItchMeta {
            game_id: self.game.id,
            upload_id: self.upload.id,
            build_id: self.build.as_ref().map(|b| b.id).filter(|id| *id > 0),
            cave_id: cave_id.to_string(),
            download_key_id: self.download_key_id,
            install_dir: install_dir.to_string_lossy().into_owned(),
            version_label: version_label(Some(&self.upload), self.build.as_ref()),
            // An update whose upload names no file keeps the old name.
            build_file: Some(self.upload.filename.trim())
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .or_else(|| self.old_meta().map(|meta| meta.build_file))
                .unwrap_or_default(),
            ..Default::default()
        }
    }

    /// Runs the setup program butler left, finds the game it installed,
    /// and fills the meta.
    fn place_via_setup(
        &self,
        setup: &installer::SetupFile,
        mut meta: ItchMeta,
        install_dir: &Path,
        sink: &mut dyn StoreProgressSink,
    ) -> Result<Placed, LibraryError> {
        let host = self.ctx.host;
        let game = installer::game_dir(install_dir);
        let prefix = TargetPlatform::Windows
            .needs_proton(host)
            .then(|| self.prefix_or(installer::prefix_for(&game)));
        installer::run_setup(
            &SetupRun {
                setup,
                install_dir,
                game_dir: &game,
                prefix: prefix.as_deref(),
                compat: &self.compat(),
                wizard_allowed: (self.ctx.wizard_allowed)(),
                spawner: self.ctx.spawner.as_ref(),
                watch: self.ctx.watch,
            },
            sink,
        )?;
        let windows = Platforms {
            windows: Some("all".to_string()),
            ..Default::default()
        };
        let skip: Vec<PathBuf> = prefix.iter().cloned().collect();
        let picked = find_executable(&game, &self.title(), host, &windows, &skip);
        meta.via_installer = true;
        meta.platform = TargetPlatform::Windows.as_str().to_string();
        meta.prefix = prefix.map(|p| p.to_string_lossy().into_owned());
        meta.launch_target = picked
            .map(|p| ItchLaunchTarget {
                path: format!("{GAME_SUBDIR}/{}", p.target.path),
                args: p.target.args,
            })
            .unwrap_or_default();
        Ok(self.placed(meta))
    }

    /// Asks butler for launch targets and picks one (else GRID's own
    /// find), and fills the meta.
    fn place_archive(&self, mut meta: ItchMeta, install_dir: &Path) -> Placed {
        let host = self.ctx.host;
        let own_prefix = default_prefix(install_dir);
        // A failed target query falls back to GRID's own find.
        let targets = self
            .ctx
            .runtime
            .block_on(self.ctx.client.launch_get_targets(&meta.cave_id))
            .unwrap_or_default();
        let picked: Option<PickedTarget> = choose_target(
            &targets,
            install_dir,
            &self.title(),
            host,
            &self.upload.platforms,
            std::slice::from_ref(&own_prefix),
        );
        let platform = picked
            .as_ref()
            .map(|p| p.platform)
            .or_else(|| upload_platform(&self.upload, host).map(|(p, _)| p))
            .unwrap_or(host.native_platform());
        meta.via_installer = false;
        meta.platform = platform.as_str().to_string();
        meta.prefix = platform
            .needs_proton(host)
            .then(|| self.prefix_or(own_prefix).to_string_lossy().into_owned());
        meta.launch_target = picked.map(|p| p.target).unwrap_or_default();
        self.placed(meta)
    }

    fn placed(&self, meta: ItchMeta) -> Placed {
        let warning = if meta.launch_target.path.is_empty() {
            NO_TARGET_WARNING.to_string()
        } else {
            String::new()
        };
        Placed { meta, warning }
    }

    fn title(&self) -> String {
        title_of(&self.game, self.game.id)
    }

    /// The row for a placed game: [`itch_row`], the prefix created, the
    /// installed row's art, play history and user-picked program kept, and
    /// the size.
    fn build_row(&self, meta: &ItchMeta) -> Result<InstalledGame, LibraryError> {
        let compat = self.compat();
        let mut row = itch_row(&self.game, meta, &compat, self.ctx.host);
        if !row.native_wineprefix.is_empty() {
            fs::create_dir_all(&row.native_wineprefix)?;
        }
        if let Some(old) = &self.old_row {
            let mut kept = old.clone();
            let user_pinned = old.native_launch_source == LAUNCH_SOURCE_USER
                && !old.native_executable_path.trim().is_empty();
            kept.extracted_dir = row.extracted_dir;
            kept.native_game_dir = row.native_game_dir;
            if !user_pinned {
                kept.native_executable_path = row.native_executable_path;
                kept.native_launch_parameters = row.native_launch_parameters;
                kept.native_working_dir = row.native_working_dir;
                kept.native_launch_source = row.native_launch_source;
            }
            if !row.native_compat_tool.is_empty() || kept.native_compat_tool.is_empty() {
                kept.native_compat_tool = row.native_compat_tool;
            }
            kept.native_wineprefix = row.native_wineprefix;
            kept.platform_slug = row.platform_slug;
            kept.revision = row.revision;
            kept.installed_at = row.installed_at;
            kept.store_meta = row.store_meta;
            if kept.title.trim().is_empty() {
                kept.title = row.title;
            }
            row = kept;
        }
        let folder = game_folder(meta);
        let prefix = meta.prefix.as_deref().map(Path::new);
        row.filesize_bytes = i64::try_from(dir_size(&folder, prefix)).unwrap_or(i64::MAX);
        Ok(row)
    }

    fn place(
        &self,
        performed: &Performed,
        sink: &mut dyn StoreProgressSink,
    ) -> Result<Placed, LibraryError> {
        let meta = self.base_meta(&performed.cave_id, &performed.install_dir);
        match detect_setup(&performed.install_dir, &self.upload) {
            Some(setup) => self.place_via_setup(&setup, meta, &performed.install_dir, sink),
            None => Ok(self.place_archive(meta, &performed.install_dir)),
        }
    }

    /// Keeps the setup program a failed finalize left in the install
    /// folder. A fresh install's is moved to [`kept_setup_path`] (its
    /// folder is about to be rolled back); an update's stays where it is,
    /// in the installed game's folder. Returns where it is now, `None` when
    /// there is none or it couldn't be moved.
    fn keep_setup(&self, performed: &Performed, fresh: bool) -> Option<PathBuf> {
        let setup = detect_setup(&performed.install_dir, &self.upload)?;
        if !fresh {
            return Some(setup.path);
        }
        let name = setup.path.file_name()?.to_string_lossy().into_owned();
        let kept = kept_setup_path(&self.ctx.install_root, self.game.id, &name);
        fs::create_dir_all(kept.parent()?).ok()?;
        if fs::rename(&setup.path, &kept).is_err() {
            // Another file system: copy it out instead.
            fs::copy(&setup.path, &kept).ok()?;
        }
        Some(kept)
    }

    /// Undoes a fresh install that failed in the finalize: butler's cave,
    /// then whatever GRID put in its folder.
    fn roll_back(&self, performed: &Performed) {
        let _ = self
            .ctx
            .runtime
            .block_on(self.ctx.client.uninstall_perform(&performed.cave_id));
        remove_inside(&performed.install_dir, &self.ctx.install_root);
    }
}

/// Removes `dir` when it is a folder strictly inside `root` (never `root`
/// itself or anything outside it).
fn remove_inside(dir: &Path, root: &Path) {
    if dir != root && dir.starts_with(root) && dir.is_dir() {
        let _ = fs::remove_dir_all(dir);
    }
}

impl StoreJobRunner for ItchJob {
    fn download(
        &self,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64, u64, f64),
    ) -> Result<(), LibraryError> {
        let client = &self.ctx.client;
        let old_meta = self.old_meta();
        let total_hint = u64::try_from(self.upload.size).unwrap_or(0);
        let run = async {
            let queued = match (&self.op, &old_meta) {
                (StoreOp::Update, Some(meta)) => client
                    .install_queue_update(&meta.cave_id, &self.upload, self.build.as_ref())
                    .await
                    .map_err(butler_error)?,
                _ => {
                    let location = ensure_location(client, &self.ctx.install_root).await?;
                    client
                        .install_queue(
                            &self.game,
                            &self.upload,
                            self.build.as_ref(),
                            &location,
                            self.ctx.profile_id,
                        )
                        .await
                        .map_err(butler_error)?
                }
            };
            let cave_id = perform(client, &queued, total_hint, cancel, progress).await?;
            let install_dir = if queued.install_folder.trim().is_empty() {
                old_meta
                    .as_ref()
                    .map(|m| PathBuf::from(m.install_dir.trim()))
                    .unwrap_or_default()
            } else {
                PathBuf::from(queued.install_folder.trim())
            };
            Ok::<_, LibraryError>(Performed {
                cave_id,
                install_dir,
            })
        };
        let performed = self.ctx.runtime.block_on(run)?;
        if performed.cave_id.is_empty() || performed.install_dir.as_os_str().is_empty() {
            return Err(LibraryError::Extract(
                "butler didn't say where it installed the game.".to_string(),
            ));
        }
        *self.performed.lock().unwrap() = Some(performed);
        Ok(())
    }

    fn finalize(&self, sink: &mut dyn StoreProgressSink) -> Result<String, LibraryError> {
        sink.phase(JobPhase::Installing);
        sink.progress(0, 1);
        let performed = self
            .performed
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| LibraryError::Extract("The download didn't finish.".to_string()))?;
        let fresh = self.op == StoreOp::Install;
        let placed = match self.place(&performed, sink) {
            Ok(placed) => placed,
            Err(error) => {
                // A setup program that couldn't run silently (TV mode) is
                // kept for Delete setup program, out of the folder a fresh
                // install's roll back removes.
                let kept = match &error {
                    LibraryError::InstallerSilentFailed { .. } => {
                        self.keep_setup(&performed, fresh)
                    }
                    _ => None,
                };
                let earlier =
                    std::mem::replace(&mut *self.kept_setup.lock().unwrap(), kept.clone());
                // A retry that failed another way: no row offers Delete for
                // the earlier attempt's kept setup program any more.
                if let Some(earlier) = earlier.filter(|p| fresh && Some(p) != kept.as_ref()) {
                    let _ = fs::remove_file(earlier);
                }
                if fresh {
                    self.roll_back(&performed);
                }
                if let LibraryError::InstallerSilentFailed { reason, .. } = error {
                    return Err(LibraryError::InstallerSilentFailed {
                        reason,
                        kept: kept.is_some(),
                    });
                }
                return Err(error);
            }
        };
        let row = match self.build_row(&placed.meta) {
            Ok(row) => row,
            Err(error) => {
                if fresh {
                    self.roll_back(&performed);
                }
                return Err(error);
            }
        };
        self.ctx.registry.upsert_store(&row)?;
        // A retry that installed: an earlier attempt's kept setup program
        // isn't needed any more.
        if let Some(kept) = self.kept_setup.lock().unwrap().take() {
            if fresh {
                let _ = fs::remove_file(kept);
            }
        }
        sink.progress(1, 1);
        Ok(placed.warning)
    }

    fn kept_installer(&self) -> Vec<PathBuf> {
        self.kept_setup.lock().unwrap().iter().cloned().collect()
    }
}

// --- uninstall ----------------------------------------------------------------------

/// Uninstalls an itch.io game: butler's `Uninstall.Perform` for its cave,
/// then what is left of its folder (GRID's game folder and the Proton
/// prefix inside it, as a GOG uninstall removes its folder and prefix)
/// through the library's removal guard, then the row. A cave butler no
/// longer knows doesn't stop the uninstall; a folder the guard refuses stays
/// on disk (the row still goes). Blocking: call it off the runtime's async
/// threads.
pub fn uninstall(ctx: &ItchJobCtx, store_id: &str) -> Result<(), StoreError> {
    let row = ctx
        .registry
        .find_store(StoreKind::Itch, store_id.trim())?
        .ok_or_else(|| StoreError::Refused("That game isn't installed.".to_string()))?;
    let meta = ItchMeta::from_json(&row.store_meta);
    let cave = meta.cave_id.trim();
    if !cave.is_empty() {
        match ctx.runtime.block_on(ctx.client.uninstall_perform(cave)) {
            Ok(()) | Err(ButlerdError::Rpc { .. }) => {}
            Err(other) => return Err(other.into()),
        }
    }
    let dir = PathBuf::from(meta.install_dir.trim());
    if !dir.as_os_str().is_empty() && dir.is_dir() {
        match removal_refusal(&row, &dir) {
            None => fs::remove_dir_all(&dir).map_err(|e| {
                StoreError::Refused(format!(
                    "Couldn't delete {} ({}).",
                    dir.to_string_lossy(),
                    e.kind()
                ))
            })?,
            Some(reason) => tracing::warn!(
                path = %dir.to_string_lossy(),
                reason,
                "itch.io uninstall kept a folder the removal guard refused"
            ),
        }
    }
    ctx.registry.remove_store(StoreKind::Itch, &row.store_id)?;
    Ok(())
}

#[cfg(test)]
mod tests;

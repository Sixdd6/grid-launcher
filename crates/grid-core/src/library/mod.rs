//! Library install pipeline.
//!
//! [`InstallService`] is the glue that turns the queue state machine, the
//! downloader, the extraction engine, launch-file selection, the path rules
//! and the SQLite registry into one install / uninstall flow. See
//! `docs/superpowers/specs/2026-08-31-install-pipeline-core-design.md`
//! ("InstallService", "Data flow for one install") and
//! `docs/porting/03-library-install.md` for the behavior this mirrors.

pub mod backup_job;
pub mod content;
pub mod download;
pub mod drive_copy;
pub mod drive_install;
pub mod drive_restore;
pub mod emulator_package;
pub mod emulator_removal;
pub mod extract;
pub mod launch_select;
pub mod layout_migration;
pub mod path_change;
pub mod paths;
pub mod platform_slug_backfill;
pub mod platforms;
pub mod queue;
pub mod reconcile;
pub mod registry;
pub mod relink;
pub mod relocate;
pub mod root_access;
pub mod server_emulator;
pub mod space;
pub mod specials;
pub mod update_detection;
pub mod user_data_links;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde_json::Value;

use crate::autoconfig::readers::{
    ps3_vfs_dev_hdd0_path, ps3_vfs_games_path, rpcs3_data_root, xenia_directory_settings,
};
use crate::autoconfig::rpcs3::update_games_yml;
use crate::autoconfig::{self, RaCredentials};
use crate::config::{CompatToolInstall, Config, EmulatorEntry, UmuLauncherInstall};
use crate::images::ImageFields;
use crate::launch::binary_target::{self, BinaryTarget};
use crate::launch::compat;
use crate::launch::emu_install::make_executable;
use crate::launch::forge::{ForgeClient, ForgeProvider, ResolvedDownload};
use crate::launch::profiles::{
    load_profiles, profile_available_on_host, profile_for_entry, EmulatorProfile,
};
use crate::launch::selection::{
    default_emulator_name_for_platform, emulator_entry_by_name, installed_core_resolver,
};
use crate::launch::source::HOST_PLATFORM;
use crate::launch::template::split_template;
use crate::launch::{catalog, emu_install, umu};
use crate::romm::{RomDetail, RomFile, RommClient};
use content::{content_file_ids, ContentKind};
use download::{download_targets, verify_sha256_digest, DigestOutcome, FileTarget, RommProvider};
use extract::{
    extract_archive, extract_iso_with_system_7z, is_extractable_archive, should_extract,
    which_on_path,
};
use launch_select::select_launch_file;
use paths::{
    archive_name, candidate_archives, candidate_extracted_dirs, extraction_dir, platform_dir,
    sanitize_component, saves_dir, SAVES_DIR,
};
use platforms::{
    is_native_platform, is_ps3_platform, is_ps4_platform, is_ps5_platform, is_windows_platform,
    is_xbox360_platform,
};
use queue::{
    Admission, CancelAction, DownloadStatus, DownloadsSnapshot, EntryMeta, JobKey, JobPhase,
    QueueState, StoreJob, StoreProgressSink,
};
use registry::{identity_key, installed_match, InstalledGame, Registry};
use relocate::LibraryGate;
use specials::ps3::Ps3Roots;
use update_detection::is_emulators_platform;
use user_data_links::{ensure_user_data_links, user_data_root};

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error(transparent)]
    Romm(#[from] crate::romm::RommError),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Config(#[from] crate::config::ConfigError),
    #[error("{0}")]
    Extract(String),
    #[error("Archive extracted but no ROM file was found")]
    NoLaunchFile,
    #[error("cancelled")]
    Cancelled,
    #[error("Set a library folder in Settings › Library before installing games")]
    LibraryPathUnset,
    #[error("registry: {0}")]
    Registry(String),
    /// The library gate is closed (a library move runs): the reason.
    #[error("{0}")]
    LibraryBusy(String),
    /// A backup drive went away mid-job: "<label> was removed".
    #[error("{0}")]
    DriveRemoved(String),
    /// An installer GRID found holds no GOG game info. Words from the
    /// GameStores card ("Failed · ...").
    #[error("Its archive holds an installer GRID doesn't recognise ({file} has no GOG game info). The download was removed.")]
    InstallerUnrecognised { file: String },
    /// A DLC installer whose base game is not installed.
    #[error("Its archive holds a DLC installer for {base_title}, which isn't installed. Install {base_title} first; the download was removed.")]
    InstallerDlcBaseMissing {
        base_title: String,
        base_gog_id: String,
    },
    /// The installer exited with this code.
    #[error("The installer stopped with an error (exit code {0}). The download was removed.")]
    InstallerExit(i32),
    /// A Windows installer whose silent runs (the full one, then the milder
    /// one) both failed where its setup window may not open (TV mode):
    /// why, read from its log and in GRID's words
    /// ([`INSTALLER_SILENT_FAILED_LEAD`] starts the text). `kept`: the
    /// installer (or the download holding it) stays for a retry.
    #[error("{INSTALLER_SILENT_FAILED_LEAD}{}.{}", reason.words(), if *kept { " The installer was kept." } else { "" })]
    InstallerSilentFailed {
        reason: crate::stores::offline::InstallerReason,
        kept: bool,
    },
    /// An installer GRID refuses, in GRID's words.
    #[error("{0}")]
    InstallerRefused(String),
    /// An emulator build whose program is for another computer: the whole
    /// message, and what the program is built for in the Emulators view's
    /// words ("Linux ARM64", [`binary_target::target_label`]).
    #[error("{message}")]
    WrongMachine { message: String, built_for: String },
}

// --- constants --------------------------------------------------------------

/// How [`LibraryError::InstallerSilentFailed`]'s text starts, word for word.
/// The UI and the store's notifier know the failure by its queue code
/// (`FailureCode::InstallerSilentFailed`), not by this text.
pub const INSTALLER_SILENT_FAILED_LEAD: &str = "Couldn't run the installer silently: ";

/// The key [`InstallService::remember_installer`] files a row's installer
/// under: `rom:<id>` for a RomM row (`job` `"game"`), else the row's game
/// key (`source_id`, `gog:<id>`).
pub fn installer_key(job: &str, rom_id: i64, source_id: &str) -> String {
    if job == "game" {
        format!("rom:{rom_id}")
    } else {
        source_id.to_string()
    }
}

/// Minimum gap between change notifications caused by download progress.
/// Status transitions ignore this and always notify.
const DOWNLOAD_NOTIFY_INTERVAL: Duration = Duration::from_millis(100);
/// Minimum gap between change notifications caused by install (extraction)
/// progress.
const INSTALL_NOTIFY_INTERVAL: Duration = Duration::from_millis(150);
/// Attempts and pause for the post-extract archive delete (doc 03: an
/// antivirus or indexer can hold the file open briefly after extraction).
const ARCHIVE_DELETE_ATTEMPTS: u32 = 20;
const ARCHIVE_DELETE_PAUSE: Duration = Duration::from_millis(250);
/// The metadata sidecar the server lists among a game's files. It is never a
/// download target.
const METADATA_FILE_NAME: &str = "game.json";
const NO_DOWNLOADABLE_FILE: &str = "the server lists no downloadable file for this game";
/// Why a PlayStation 5 game cannot be installed for KytyPS5: Kyty opens a
/// `.zar` in place, or GRID extracts a `.zip`/`.7z` and launches its
/// `eboot.bin`. Raised by [`plan_install`], before any byte is requested.
const KYTY_UNSUPPORTED_GAME: &str = "KytyPS5 needs a .zar archive, or a .zip/.7z that contains eboot.bin. .pkg files and folder games are not supported.";
/// The native (Windows) branch's own "nothing to install" message, which the
/// reference words differently from the generic one above.
const NO_NATIVE_DOWNLOADABLE_FILE: &str = "No downloadable file was found for this game";

/// The `platform` column an emulator entry shows in the downloads drawer.
/// Emulators are config entries, never registry rows, so this is a label
/// only — nothing looks a platform directory up from it.
const EMULATOR_PLATFORM: &str = "Emulator";
/// The `platform` column a managed compat-tool entry shows in the downloads
/// drawer.
const COMPAT_TOOL_PLATFORM: &str = "Compatibility Tool";
/// [`finalize_emulator`]'s message when a downloaded compat tool's tree
/// carries no `proton` entry point ([`compat::find_proton_dir`]).
const NO_PROTON_ENTRY_POINT: &str = "Downloaded compatibility tool has no `proton` entry point";
/// [`InstallService::install_compat_tool`]'s message when `source_id` names
/// no compat-tool catalog profile.
const UNKNOWN_COMPAT_TOOL_SOURCE: &str = "unknown compat tool source";
/// [`finalize_emulator`]'s message when a downloaded umu-launcher release
/// holds no `umu-run` ([`umu::find_umu_run`]).
const NO_UMU_RUN: &str = "Downloaded umu-launcher has no `umu-run`";
/// [`InstallService::install_umu_launcher`]'s refusal off Linux: umu-run
/// (and Proton) only run there.
const UMU_LINUX_ONLY: &str = "umu-launcher runs on Linux only";
/// Where an emulator archive is extracted before its contents are merged
/// into the install directory. A sibling of the archive inside the install
/// directory, so the merge is a rename and never a cross-device copy; the
/// extraction engine wipes its destination, which is why it cannot be the
/// install directory itself (that would delete the downloaded supplementals
/// sitting next to the archive).
const EXTRACT_TMP_DIR: &str = ".extract-tmp";
const NO_EMULATOR_EXECUTABLE: &str = "No launchable emulator executable was found after install";
/// The finalize warning when an Emulators-platform package holds no
/// executable for this system. The package and its row stay installed.
const NO_SERVER_EMULATOR_EXECUTABLE: &str =
    "No launchable emulator executable for this system was \
     found in the package. Add it in Settings › Systems › Add an emulator manually.";

/// The verbatim messages the update/DLC flows show. Worded as the
/// reference does (`install_mixin.py:364-383`,
/// `details_view_mixin.py:1559`, `:1849`); the drawer row shows them
/// unchanged, so they must not drift.
///
/// DEVIATION: the two Xbox 360 messages name "Xenia Canary or Xenia Edge"
/// rather than only Xenia Edge — Xenia Canary now ships a Linux AppImage
/// and is installable from the catalog here.
const XENIA_CONTENT_ROOT_UNKNOWN: &str =
    "Could not determine Xenia content directory. Is Xenia configured?";
const XBOX360_NEEDS_LINUX_EMULATOR: &str =
    "Xbox 360 content requires a Linux-compatible emulator such as Xenia Canary or Xenia Edge. \
     Install and configure one, then try again.";
const XBOX360_EMULATOR_WINDOWS_ONLY: &str =
    "The configured Xbox 360 emulator only runs on Windows. Install a \
     Linux-compatible emulator such as Xenia Canary or Xenia Edge to apply content.";
const CONTENT_UNSUPPORTED_PLATFORM: &str =
    "Update/DLC content is only supported for PS4 and Xbox 360 games";
/// A native update needs the directory it merges into.
const NO_NATIVE_INSTALL_DIR: &str =
    "Game install directory could not be found. Reinstall the game and try again.";
/// Install DLC on a game that wasn't installed by running its GOG installer
/// (and isn't a PS4 or Xbox 360 game).
const NO_GOG_DLC_FLOW: &str =
    "DLC installs only for games installed by running their GOG installer";
/// Install DLC when every DLC file the server holds is installed already.
const NO_GOG_DLC_FILES: &str =
    "No DLC files that aren't installed yet were found for this title in server metadata.";
/// What every "this game is not in the registry" failure says.
pub const NOT_INSTALLED: &str = "not installed";

/// [`InstallService::reload_native_launch`] for a row that is not a native
/// (Windows/Linux) game: only those read a `game.json` launch section.
pub const NOT_A_NATIVE_GAME: &str =
    "launch info from game.json applies only to Windows and Linux games";
/// `install_update` refuses native rows: those merge through
/// `install_native_update` instead of replacing the install.
pub const NATIVE_UPDATE_REQUIRED: &str = "Native games update through the merge path.";
/// Locate… refuses a row an install is writing right now.
const LOCATE_WHILE_INSTALLING: &str = "This game is installing. Wait for it to finish.";
/// Uninstall, update and Locate… refuse a game a backup is copying from
/// this computer.
pub const BACKING_UP_LOCAL: &str = "This game is being backed up. Wait for it to finish.";
/// Why a game that is running is not copied from this computer: its files
/// may change while they are read.
pub const RUNNING_NOW: &str = "It's running right now; close it to copy it";
/// Whether a game (by rom id) is running right now. Installed by the app
/// layer, which owns the launch sessions.
pub type RunningCheck = Arc<dyn Fn(i64) -> bool + Send + Sync>;
/// How long a plan-time scan of an installed game stays fresh
/// ([`InstallService::local_states`]).
const LOCAL_SCAN_TTL: Duration = Duration::from_secs(60);

/// One installed game as the Library lists it (9c): the registry row,
/// flattened, plus `missing` — its files are not on disk. Computed by the
/// reconcile pass on every listing, never stored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct InstalledRow {
    #[serde(flatten)]
    pub game: InstalledGame,
    pub missing: bool,
}

/// True while a live install, update or content job belongs to `row`
/// (same rom id, or same title/platform identity): the reconcile pass does
/// not judge it, and Locate… refuses it.
fn row_is_busy(snapshot: &DownloadsSnapshot, row: &InstalledGame) -> bool {
    let title = identity_key(&row.title);
    let platform = identity_key(&row.platform);
    row.rom_id
        .is_some_and(|rom_id| local_backup_live(snapshot, rom_id))
        || snapshot.entries.iter().any(|entry| {
            entry.status.is_live()
                && entry.job == "game"
                && (row.rom_id == Some(entry.rom_id)
                    || (identity_key(&entry.title) == title
                        && identity_key(&entry.platform) == platform))
        })
}

/// True while a live backup row copies `rom_id` from this computer's
/// install (queued, reading the server, or archiving).
fn local_backup_live(snapshot: &DownloadsSnapshot, rom_id: i64) -> bool {
    snapshot.entries.iter().any(|entry| {
        entry.status.is_live()
            && entry.kind == backup_job::LOCAL_GAME_KIND
            && entry.rom_id == rom_id
    })
}

/// Everything outside the RFC 3986 unreserved set (`ALPHA / DIGIT / - . _ ~`)
/// is percent-encoded. Applied to the file-name segment of a content URL so a
/// name containing a space, `#`, `?` or `/` can never change the shape of the
/// request.
const FILE_SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub(crate) fn encode_file_segment(name: &str) -> String {
    utf8_percent_encode(name, FILE_SEGMENT).to_string()
}

// --- install plan -----------------------------------------------------------

/// What one game job installs. Every job carries one; `Base` is the ordinary
/// "install this game" flow and the only mode this task's `plan_install`
/// produces. The rest name the add-on flows that install ON TOP of an
/// already installed game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallMode {
    Base,
    /// A non-native game re-installed over its existing install ("update"
    /// mode, install_mixin.py:1554): the base pipeline, minus the
    /// already-installed short-circuit.
    Update,
    Ps4Content,
    Xbox360Content,
    NativeUpdate,
    /// One server DLC file (RomM category `dlc`) of a game GRID installed by
    /// running its GOG installer: the file's own GOG installer runs into the
    /// installed game ([`specials::gog_installer::install_server_dlc`]).
    GogDlc,
}

impl InstallMode {
    /// The `kind` string the drawer row carries for this mode.
    pub fn kind(self) -> &'static str {
        match self {
            InstallMode::Base => "base",
            InstallMode::Update => "update",
            InstallMode::Ps4Content => "ps4_content",
            InstallMode::Xbox360Content => "xbox360_content",
            InstallMode::NativeUpdate => "native_update",
            InstallMode::GogDlc => "gog_dlc",
        }
    }
}

/// Everything one admitted install needs, computed once before admission so a
/// queued job can start later without re-fetching anything.
#[derive(Clone)]
struct InstallJob {
    rom_id: i64,
    /// What this job installs. Decides the finalize branch and the drawer
    /// row's `kind`.
    mode: InstallMode,
    /// The content category this job installs, for a `Ps4Content` /
    /// `Xbox360Content` mode; `None` for every other mode.
    content_kind: Option<ContentKind>,
    /// The server file ids this job downloads. For a base or native-update
    /// job that is one id per target, in target order; for a content job it
    /// is every file of the requested category, which the server bundles
    /// into ONE archive named by a single `file_ids` query pair.
    file_ids: Vec<i64>,
    detail: RomDetail,
    targets: Vec<FileTarget>,
    /// The primary downloaded file: the archive for a single-file install,
    /// the launch entry's path for a multi-file one.
    primary_archive: PathBuf,
    /// `Some` only for a multi-file game, which is never extracted.
    multi_file_game_dir: Option<PathBuf>,
    /// Server `file_name` of the primary file — recorded as `rom_file_name`,
    /// and for a multi-file game the launch entry's name.
    launch_entry: String,
    /// `Some` only for a native (Windows) game: the per-game directory the
    /// archive, the extracted `game/` tree and the Wine prefix all live
    /// under.
    native_game_dir: Option<PathBuf>,
    /// `Some` when the server listed a `game.json` sidecar for a native
    /// game: where that sidecar was downloaded to, so finalize can read the
    /// metadata back off disk.
    game_json_target: Option<PathBuf>,
    /// Where the bytes come from, carried on the job so a queued install can
    /// start after its caller has gone away.
    source: GameSource,
    /// `Some` only for an installed copy restored from a backup drive
    /// ([`drive_restore::plan_restore`]): the job then has no targets, and
    /// its download and finalize steps are the restore's own.
    restore: Option<drive_restore::RestorePlan>,
    /// The space this job holds in the library folder ([`space`]), set at
    /// admission and released with the job.
    space: Option<Arc<space::JobSpace>>,
}

/// Where an install's bytes come from. The plan and the finalize route are
/// the same for both; only the download step differs.
#[derive(Clone)]
pub enum GameSource {
    /// Download from the RomM server.
    Server(Arc<RommClient>),
    /// Copy from a backup drive's `gridpack/` folder.
    Drive(DriveSource),
}

/// A backup drive an install copies its files from.
#[derive(Clone, Debug)]
pub struct DriveSource {
    /// The drive key: the mount path, or the drive letter on Windows.
    pub drive_id: String,
    /// The drive's volume label, for "<label> was removed".
    pub label: String,
    /// The drive's mount root (the folder that holds `gridpack/`).
    pub mount: PathBuf,
    /// The absolute path on the drive of each backed-up file, keyed by its
    /// server file id (`PackFile::server_file_id`, resolved with
    /// `backup::pack::resolve`).
    pub files: BTreeMap<i64, PathBuf>,
    /// The server the backup came from (`PackSource::server`, without
    /// userinfo): recorded as the row's `source_server`.
    pub server: String,
    /// Whether the row keeps the pack's `rom_id`. `false` when a live session
    /// is connected to another server, whose ids mean other games; the
    /// relink pass can then match the row instead.
    pub keep_rom_id: bool,
    /// A Windows game's saves on the drive (`PackGame::saves`), put back
    /// when the install finalizes ([`drive_restore`]).
    pub saves: Option<DriveSaves>,
}

/// A Windows game's saves on a backup drive, as an install reads them.
#[derive(Clone, Debug, Default)]
pub struct DriveSaves {
    /// The save folders, Windows-token paths (`PackSaves::folders`).
    pub folders: Vec<String>,
    /// The saves archive's parts (resolved, absolute); empty when only the
    /// folders were recorded.
    pub parts: Vec<crate::backup::archive::PartSource>,
    /// The parts named a path the drive can't use: the saves are skipped
    /// with a warning.
    pub unusable: bool,
}

impl DriveSource {
    /// The copy list for a planned job: each target's source on the drive,
    /// its destination and its expected size. `file_ids` is one id per
    /// target, in target order (true of every base and native-update job).
    /// `Err` names the first file the drive has no copy of.
    fn copy_files(
        &self,
        file_ids: &[i64],
        targets: &[FileTarget],
    ) -> Result<Vec<drive_copy::CopyFile>, LibraryError> {
        if file_ids.len() != targets.len() {
            return Err(LibraryError::Extract(format!(
                "this install cannot be copied from {}",
                self.label
            )));
        }
        file_ids
            .iter()
            .zip(targets)
            .map(|(id, target)| {
                let src = self.files.get(id).ok_or_else(|| {
                    let name = target
                        .dest
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    LibraryError::Extract(format!(
                        "The backup on {} has no copy of {name}",
                        self.label
                    ))
                })?;
                let size = u64::try_from(target.expected_size).unwrap_or(0);
                Ok((src.clone(), target.dest.clone(), size))
            })
            .collect()
    }
}

/// Everything one admitted emulator acquisition needs. Unlike an
/// [`InstallJob`], the download plan is NOT computed before admission: the
/// forge round trips that resolve a release down to one asset happen inside
/// the download task, so a resolution failure lands on the drawer row
/// exactly like a download failure does (matching the reference, which
/// resolves inside `InstallDownloadWorker.run`).
struct EmulatorJob {
    source_id: String,
    profile_name: String,
    profile_args: String,
    /// The tag the catalog source block CONFIGURES
    /// ([`catalog::configured_tag`]) — `"latest"` when it pins nothing.
    ///
    /// This, not the tag the release resolves to, names the install
    /// directory and is recorded as `source_release_tag`
    /// (install_mixin.py:1444, emulator_ui_mixin.py:1168-1190). A
    /// `latest`-pinned emulator therefore reinstalls over one stable
    /// `<name>-latest` directory instead of leaving one directory per
    /// release behind.
    configured_tag: String,
    /// The profile's RAW `source` block. Supplemental specs are read from
    /// here, not from the normalized/merged map: `workers.py:128` reads
    /// `self.source_metadata`, and each spec carries its own
    /// `platform_overrides` that `_resolve_source_download` merges per-spec.
    raw_source: Value,
    /// The library root, already `~`-expanded by [`InstallService::library_root`].
    /// For a managed compat-tool job this is instead [`compat::managed_root`]
    /// — never expanded from the user's library, and never a game-facing
    /// path.
    library: PathBuf,
    forge: Arc<ForgeClient>,
    /// Filled in by the download task once the forge has resolved the
    /// release; consumed by finalize.
    resolved: Option<ResolvedPaths>,
    /// What this job installs. Decides which directory function names the
    /// install directory and which finalize branch runs.
    target: JobTarget,
    /// The `[[emulators]]` entry this job writes, and its install directory's
    /// name. The profile name for a catalog install; for a build from the
    /// RomM server it takes " (server)" when a catalog or hand-added entry
    /// already holds the plain name ([`InstallService::install_server_emulator`]).
    entry_name: String,
    /// Set for a build from the RomM server's Emulators platform: the one
    /// file to download from it instead of resolving a forge release.
    romm: Option<RommBuild>,
    /// Set for an emulator installed from a backup drive: the files to copy
    /// off the drive instead of downloading anything.
    local: Option<drive_install::LocalBuild>,
    /// The space this job holds in the library folder ([`space`]), set at
    /// admission and released with the job.
    space: Option<Arc<space::JobSpace>>,
}

impl EmulatorJob {
    /// Whether this job installs a build from the RomM server's Emulators
    /// platform, downloaded now or copied from a backup of one.
    fn server_build(&self) -> bool {
        self.romm.is_some() || self.source_id.starts_with(SERVER_SOURCE_PREFIX)
    }

    /// The drive this job copies from, for an install from a backup drive.
    fn drive_id(&self) -> Option<&str> {
        self.local.as_ref().map(|local| local.drive_id.as_str())
    }
}

/// The `source_id` prefix of an emulator installed from the RomM server's
/// Emulators platform ([`server_emulator_source_id`]).
const SERVER_SOURCE_PREFIX: &str = "romm:";

/// A build from the RomM server's Emulators platform
/// (`docs/server-emulator-packages.md`): one file of a platform folder.
#[derive(Clone)]
struct RommBuild {
    client: Arc<RommClient>,
    rom_id: i64,
    file_id: i64,
    file_name: String,
    /// The version from the file's `(v…)` tag.
    version: String,
    /// The folder (the ROM's `fs_name`): a platform slug, or `multi`.
    folder: String,
}

/// The `source_id` an emulator installed from the RomM server's Emulators
/// platform records: `romm:<folder>/<emulator>`, lower-case. Stable across
/// versions, so an update finds the entry it replaces, and distinct per
/// emulator, so two emulators in the shared `multi` folder never collide.
pub fn server_emulator_source_id(folder: &str, emulator: &str) -> String {
    format!(
        "romm:{}/{}",
        folder.trim().to_lowercase(),
        emulator.trim().to_lowercase()
    )
}

/// A request to install one server build ([`InstallService::install_server_emulator`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ServerEmulatorRequest {
    pub rom_id: i64,
    pub file_id: i64,
    pub file_name: String,
    pub version: String,
    pub folder: String,
    /// The GRID emulator profile the file name named.
    pub profile_name: String,
}

/// A request to install one file of the server's Emulators platform as a
/// plain file ([`InstallService::install_server_file`]): a file that does
/// not follow `docs/server-emulator-packages.md`, or names an emulator GRID
/// doesn't know (RommStorefront README, RomM › Emulators "Other files").
#[derive(Debug, Clone, PartialEq)]
pub struct ServerFileRequest {
    pub rom_id: i64,
    pub file_id: i64,
    pub file_name: String,
    /// The folder (the ROM's `fs_name`): a platform slug, or `multi`.
    pub folder: String,
}

/// The `source_id` of a plain-file install from the Emulators platform:
/// `romm-file:<rom_id>/<file_id>`. Not [`SERVER_SOURCE_PREFIX`]: nothing is
/// registered.
pub fn server_file_source_id(rom_id: i64, file_id: i64) -> String {
    format!("romm-file:{rom_id}/{file_id}")
}

/// The platform name the library's Emulators folder is named by.
pub const SERVER_FILES_PLATFORM: &str = "Emulators";

/// Where a plain file of the Emulators platform's `folder` lands:
/// `<library>/games/Emulators/<folder>` (the folder a whole-folder install
/// of the same ROM uses).
pub fn server_file_dir(library: &Path, folder: &str) -> PathBuf {
    platform_dir(library, SERVER_FILES_PLATFORM).join(sanitize_component(folder, "files"))
}

/// What a plain file occupies on disk: the file itself, kept as served, and
/// the folder it unpacks into. `None` for a name that is not one plain file.
fn server_file_paths(library: &Path, folder: &str, file_name: &str) -> Option<(PathBuf, PathBuf)> {
    let name = safe_file_name(file_name, file_name).ok()?;
    let file = server_file_dir(library, folder).join(name);
    let unpacked = extraction_dir(&file);
    Some((file, unpacked))
}

/// Whether a plain file of the Emulators platform is installed: the file is
/// there, or the folder it unpacks into.
pub fn server_file_installed(library: &Path, folder: &str, file_name: &str) -> bool {
    server_file_paths(library, folder, file_name)
        .is_some_and(|(file, unpacked)| file.is_file() || unpacked.is_dir())
}

/// What an [`EmulatorJob`] installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JobTarget {
    /// An ordinary emulator: [`emu_install::emulator_install_dir`], an
    /// `[[emulators]]` config entry.
    Emulator,
    /// A managed compat tool (Task 12):
    /// [`emu_install::compat_tool_install_dir`], a [`CompatToolInstall`]
    /// record.
    CompatTool,
    /// The managed umu-launcher: [`umu::install_dir`], the
    /// `Config.umu_launcher` record, and a checksum check before extraction.
    UmuLauncher,
    /// The Steam Linux Runtime from a backup drive, placed where umu-run
    /// looks for it ([`crate::backup::steam_runtime::place_runtime`]).
    /// `EmulatorJob::library` is umu's data folder.
    SteamRuntime,
    /// One file of the RomM server's Emulators platform as a plain file
    /// ([`InstallService::install_server_file`]): kept, or unpacked when it
    /// is an archive GRID knows, under [`server_file_dir`]. Never registered.
    ServerFile,
}

/// What the download task resolved an [`EmulatorJob`] down to.
struct ResolvedPaths {
    install_dir: PathBuf,
    /// The primary archive, inside `install_dir`.
    archive: PathBuf,
    /// Downloaded supplemental archives, siblings of `archive`.
    supplementals: Vec<PathBuf>,
    resolved: ResolvedDownload,
}

/// The two job kinds the queue drives. One `pending_jobs` map and one
/// download/finalize pair serve both, so an emulator acquisition and a game
/// install queue behind each other rather than racing for the same slot.
///
/// `InstallJob` carries the full `RomDetail` (needed at finalize time), so
/// it is naturally larger than `EmulatorJob`; boxing it would ripple through
/// every match site for no behavioural gain, so the size gap is accepted.
#[allow(clippy::large_enum_variant)]
enum JobPayload {
    Game(InstallJob),
    Emulator(EmulatorJob),
    /// One backup row (`backup_job`): download to staging, then write to
    /// the drive.
    Backup(Box<backup_job::BackupJob>),
    /// One store operation ([`StoreJob`]): its runner does both halves on
    /// the blocking pool.
    Store(StoreJob),
}

impl JobPayload {
    /// The space the job holds ([`space`]).
    fn space(&self) -> Option<&Arc<space::JobSpace>> {
        match self {
            JobPayload::Game(job) => job.space.as_ref(),
            JobPayload::Emulator(job) => job.space.as_ref(),
            JobPayload::Backup(job) => job.space.as_ref(),
            // A store tool checks its own space.
            JobPayload::Store(_) => None,
        }
    }
}

/// Whether a download from `provider` needs the GitHub API headers. Read
/// per download, not per job: a GitHub primary can carry a Gitea or direct
/// supplemental.
fn needs_github_headers(provider: &str) -> bool {
    provider == "github"
}

/// Whether the server lists `file` as something to download: a top-level
/// entry that is neither the metadata sidecar nor a nested path (the server
/// occasionally flags a nested entry as top-level; such a name would escape
/// the game directory).
fn is_download_candidate(file: &RomFile) -> bool {
    file.is_top_level
        && file.file_name != METADATA_FILE_NAME
        && !file.file_name.contains('/')
        && !file.file_name.contains('\\')
        && content::is_game_category(&file.category)
}

fn content_target(rom_id: i64, file: &RomFile, dest: PathBuf, expected_size: i64) -> FileTarget {
    FileTarget {
        url_path: format!(
            "/api/roms/{rom_id}/content/{}",
            encode_file_segment(&file.file_name)
        ),
        query: vec![("file_ids".to_string(), file.id.to_string())],
        dest,
        expected_size,
    }
}

/// Whether a PS5 game's download set is one KytyPS5 cannot run: a single
/// `.pkg` (no `.pkg` support anywhere), more than one file (a bare folder
/// game, whose nested files are never downloaded), or a single bare file
/// that is not a `.zar` or an extractable archive while `files` also lists
/// a nested game file (a folder game whose only top-level file is
/// `eboot.bin`). A `.zar`, an archive, or a truly single bare file (no
/// nested game files) is allowed. Any other platform, and an empty set
/// (reported as [`NO_DOWNLOADABLE_FILE`]), is `false`.
fn ps5_unsupported_download(platform: &str, candidates: &[&RomFile], files: &[RomFile]) -> bool {
    if !is_ps5_platform(platform) {
        return false;
    }
    match candidates {
        [] => false,
        [only] => {
            let path = Path::new(&only.file_name);
            let has_extension = |wanted: &str| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(wanted))
            };
            if has_extension("pkg") {
                return true;
            }
            if has_extension("zar") || should_extract("", platform, path) {
                return false;
            }
            files.iter().any(is_nested_game_file)
        }
        _ => true,
    }
}

/// Whether `file` is a game-category file below the game's top level: the
/// server flags it as nested, or its name carries a path separator.
fn is_nested_game_file(file: &RomFile) -> bool {
    content::is_game_category(&file.category)
        && (!file.is_top_level || file.file_name.contains('/') || file.file_name.contains('\\'))
}

/// Which of a game's server files an install downloads, before any
/// destination is chosen. Shared by [`plan_install`] and the backup planner,
/// so a backup holds exactly the files an install from it needs.
pub(crate) enum DownloadSet<'a> {
    /// One candidate: a single archive.
    Single(&'a RomFile),
    /// More than one candidate: a multi-file game. `launch` is the first
    /// `.m3u` if there is one, else the first candidate.
    Multi {
        files: Vec<&'a RomFile>,
        launch: &'a RomFile,
    },
    /// A native (Windows or Linux) game: its archive, and its `game.json`
    /// sidecar when the server lists one.
    Native {
        archive: &'a RomFile,
        sidecar: Option<&'a RomFile>,
    },
}

/// Picks the files [`plan_install`] downloads for `detail`. Pure.
///
/// A native game's archive is picked by [`specials::native::select_archive`],
/// not by the generic candidate filter: a native game's server payload
/// routinely lists artwork and soundtracks before the archive, and
/// `game.json` is a metadata sidecar rather than something to launch.
///
/// A PlayStation 5 `.pkg` or folder game is rejected here
/// ([`KYTY_UNSUPPORTED_GAME`]; see [`ps5_unsupported_download`]).
pub(crate) fn download_set(detail: &RomDetail) -> Result<DownloadSet<'_>, LibraryError> {
    // A native (Windows or Linux) game never becomes a multi-file install: the
    // server lists its archive next to a `game.json` sidecar and any number
    // of extras, and exactly one of those is the game.
    if is_native_platform(&detail.platform_slug, &detail.platform_name) {
        let Some(archive) = specials::native::select_archive(&detail.files) else {
            return Err(LibraryError::Extract(
                NO_NATIVE_DOWNLOADABLE_FILE.to_string(),
            ));
        };
        let sidecar = specials::native::has_game_json(&detail.files);
        return Ok(DownloadSet::Native { archive, sidecar });
    }

    let candidates: Vec<&RomFile> = detail
        .files
        .iter()
        .filter(|file| is_download_candidate(file))
        .collect();

    if ps5_unsupported_download(&detail.platform_name, &candidates, &detail.files) {
        return Err(LibraryError::Extract(KYTY_UNSUPPORTED_GAME.to_string()));
    }

    match candidates.as_slice() {
        [] => Err(LibraryError::Extract(NO_DOWNLOADABLE_FILE.to_string())),
        [only] => Ok(DownloadSet::Single(only)),
        many => {
            let launch = many
                .iter()
                .copied()
                .find(|file| file.file_name.to_lowercase().ends_with(".m3u"))
                .unwrap_or(many[0]);
            Ok(DownloadSet::Multi {
                files: many.to_vec(),
                launch,
            })
        }
    }
}

/// Computes the download plan for `detail` under `library`. Pure apart from
/// moving `source` onto the job: no I/O, no queue access.
///
/// One candidate ⇒ a single archive at `<platform dir>/<archive name>`.
/// More than one ⇒ a multi-file game: every candidate lands in
/// `<platform dir>/<safe title>/`. A native game lands in its own per-game
/// directory ([`plan_native_install`]). [`download_set`] picks the files.
///
/// The plan is the same whatever `source` is. For a
/// [`GameSource::Drive`], every planned file must have a copy on the drive.
fn plan_install(
    detail: &RomDetail,
    library: &Path,
    source: GameSource,
) -> Result<InstallJob, LibraryError> {
    let platform_root = platform_dir(library, &detail.platform_name);

    let job = match download_set(detail)? {
        DownloadSet::Native { archive, sidecar } => {
            plan_native_install(detail, &platform_root, archive, sidecar, source)
        }
        DownloadSet::Single(only) => {
            // Named from the FILE, not `detail.fs_name`: for a game stored in
            // a per-game folder on the server, `fs_name` is the folder name
            // with no extension. The file's name is what the record stores
            // as `rom_file_name` and what launch re-derives the path from.
            let dest = platform_root.join(archive_name(
                &only.file_name,
                &detail.name,
                &detail.platform_name,
            ));
            // A single-file game's own size is the better total when the file
            // entry does not carry one.
            let size = if only.file_size_bytes > 0 {
                only.file_size_bytes
            } else {
                detail.filesize_bytes
            };
            InstallJob {
                space: None,
                rom_id: detail.id,
                mode: InstallMode::Base,
                content_kind: None,
                file_ids: vec![only.id],
                detail: detail.clone(),
                targets: vec![content_target(detail.id, only, dest.clone(), size)],
                primary_archive: dest,
                multi_file_game_dir: None,
                launch_entry: only.file_name.clone(),
                native_game_dir: None,
                game_json_target: None,
                source,
                restore: None,
            }
        }
        DownloadSet::Multi { files, launch } => {
            let game_dir = platform_root.join(sanitize_component(&detail.name, "game"));
            let targets = files
                .iter()
                .map(|file| {
                    content_target(
                        detail.id,
                        file,
                        game_dir.join(&file.file_name),
                        file.file_size_bytes,
                    )
                })
                .collect();
            InstallJob {
                space: None,
                rom_id: detail.id,
                mode: InstallMode::Base,
                content_kind: None,
                file_ids: files.iter().map(|file| file.id).collect(),
                detail: detail.clone(),
                targets,
                primary_archive: game_dir.join(&launch.file_name),
                multi_file_game_dir: Some(game_dir),
                launch_entry: launch.file_name.clone(),
                native_game_dir: None,
                game_json_target: None,
                source,
                restore: None,
            }
        }
    };
    if let GameSource::Drive(drive) = &job.source {
        drive.copy_files(&job.file_ids, &job.targets)?;
    }
    Ok(job)
}

/// [`plan_install`]'s native (Windows) branch, for the `archive` and
/// `sidecar` [`download_set`] picked.
///
/// Everything is downloaded into `<platform dir>/<safe title>/` — the game's
/// own home directory, which later holds the extracted `game/` tree and (on
/// non-Windows hosts) the Wine prefix. Ports `_download_game_archive`'s
/// native branch (`install_mixin.py:977-1020`).
fn plan_native_install(
    detail: &RomDetail,
    platform_root: &Path,
    archive: &RomFile,
    sidecar: Option<&RomFile>,
    source: GameSource,
) -> InstallJob {
    let game_dir = platform_root.join(sanitize_component(&detail.name, "game"));
    let dest = game_dir.join(&archive.file_name);
    let size = if archive.file_size_bytes > 0 {
        archive.file_size_bytes
    } else {
        detail.filesize_bytes
    };

    let mut file_ids = vec![archive.id];
    let mut targets = vec![content_target(detail.id, archive, dest.clone(), size)];
    // The sidecar is fetched as its own request with its own `file_ids`:
    // asking for the content endpoint without one makes the server bundle
    // every listed file into a single zip.
    let game_json_target = sidecar.map(|sidecar| {
        let sidecar_dest = game_dir.join(METADATA_FILE_NAME);
        file_ids.push(sidecar.id);
        targets.push(content_target(
            detail.id,
            sidecar,
            sidecar_dest.clone(),
            sidecar.file_size_bytes,
        ));
        sidecar_dest
    });

    InstallJob {
        space: None,
        rom_id: detail.id,
        mode: InstallMode::Base,
        content_kind: None,
        file_ids,
        detail: detail.clone(),
        targets,
        primary_archive: dest,
        multi_file_game_dir: None,
        launch_entry: archive.file_name.clone(),
        native_game_dir: Some(game_dir),
        game_json_target,
        source,
        restore: None,
    }
}

/// Which finalize path a `Base`/`Update` job takes once the multi-file case
/// (which depends on the job, not the platform) has been ruled out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BaseRoute {
    /// A Windows/Linux game: [`InstallService::finalize_native_base`].
    Native,
    /// A PS3 install routed into RPCS3's VFS.
    Ps3,
    /// Extract, then rank `eboot.bin` first. `ps4` also records the title id
    /// the PS4 content flow needs; PS5 never does, so a PS5 row can never
    /// offer update/DLC content (see [`content_mode`]).
    Eboot { ps4: bool },
    /// Extract and pick the launch file by the generic ranking.
    Extract,
    /// Nothing to extract: the downloaded file is the install.
    Downloaded,
}

/// Whether `job` extracts its download next to it: a single-file game
/// whose route is not [`BaseRoute::Downloaded`], and every add-on mode (an
/// update or DLC archive is unpacked over the install).
fn job_extracts(job: &InstallJob) -> bool {
    if job.multi_file_game_dir.is_some() || job.restore.is_some() {
        return false;
    }
    match job.mode {
        InstallMode::Base | InstallMode::Update => {
            base_finalize_route(
                &job.detail.platform_slug,
                &job.detail.platform_name,
                &job.primary_archive,
            ) != BaseRoute::Downloaded
        }
        InstallMode::Ps4Content
        | InstallMode::Xbox360Content
        | InstallMode::NativeUpdate
        | InstallMode::GogDlc => true,
    }
}

/// What a game job adds to the library folder at its peak: the server's
/// file sizes (unknown when any is missing), plus as much again when it is
/// extracted. A restore needs its tree's size.
fn install_estimate(job: &InstallJob) -> space::Estimate {
    if let Some(plan) = &job.restore {
        return space::Estimate {
            download: Some(plan.installed.tree_bytes),
            existing: 0,
            extracts: false,
        };
    }
    let download = job.targets.iter().try_fold(0u64, |sum, target| {
        u64::try_from(target.expected_size)
            .ok()
            .filter(|size| *size > 0)
            .map(|size| sum.saturating_add(size))
    });
    // A destination that is already there is skipped when complete, or
    // truncated and replaced: either way it needs no new space.
    let existing = job
        .targets
        .iter()
        .filter_map(|target| fs::metadata(&target.dest).ok())
        .filter(fs::Metadata::is_file)
        .fold(0u64, |sum, meta| sum.saturating_add(meta.len()));
    space::Estimate {
        download: if job.targets.is_empty() {
            None
        } else {
            download
        },
        existing,
        extracts: job_extracts(job),
    }
}

/// What an emulator job adds: a release copied off a drive has known
/// sizes; a download's size is known only once its response arrives.
/// Either is extracted.
fn emulator_estimate(job: &EmulatorJob) -> space::Estimate {
    let download = job.local.as_ref().and_then(|local| {
        std::iter::once(&local.primary)
            .chain(&local.supplementals)
            .try_fold(0u64, |sum, path| {
                fs::metadata(path)
                    .ok()
                    .map(|meta| sum.saturating_add(meta.len()))
            })
    });
    space::Estimate {
        download,
        existing: 0,
        extracts: true,
    }
}

/// [`BaseRoute`] for `platform` and the downloaded `archive`. Pure, so the
/// routing decision is testable without a filesystem.
fn base_finalize_route(platform_slug: &str, platform: &str, archive: &Path) -> BaseRoute {
    if is_native_platform(platform_slug, platform) {
        BaseRoute::Native
    } else if is_ps3_platform(platform) {
        BaseRoute::Ps3
    } else if is_ps4_platform(platform) && should_extract(platform_slug, platform, archive) {
        BaseRoute::Eboot { ps4: true }
    } else if is_ps5_platform(platform) && should_extract(platform_slug, platform, archive) {
        BaseRoute::Eboot { ps4: false }
    } else if should_extract(platform_slug, platform, archive) {
        BaseRoute::Extract
    } else {
        BaseRoute::Downloaded
    }
}

/// The install mode an update/DLC job for `platform` runs in, or `None`
/// when that platform has no content flow at all.
fn content_mode(platform: &str) -> Option<InstallMode> {
    if is_ps4_platform(platform) {
        Some(InstallMode::Ps4Content)
    } else if is_xbox360_platform(platform) {
        Some(InstallMode::Xbox360Content)
    } else {
        None
    }
}

/// The verbatim "the server lists none of this" message for `mode`. The two
/// consoles share one wording and differ only in the console they name, so
/// the message follows the platform rather than the content kind
/// (`details_view_mixin.py:1559` for PS4, `:1640` for Xbox 360).
fn no_content_message(mode: InstallMode, kind: ContentKind) -> String {
    let console = if mode == InstallMode::Xbox360Content {
        "Xbox 360"
    } else {
        "PS4"
    };
    format!(
        "No {console} {} files were found for this title in server metadata.",
        kind.as_str()
    )
}

/// `ids` as the `file_ids` query value: a comma-separated list, in order.
fn file_ids_csv(ids: &[i64]) -> String {
    ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

/// Builds the update/DLC job for `detail`: the admission key, the drawer
/// row's title, and the payload.
///
/// ONE target, whatever `file_ids` holds: the content endpoint bundles every
/// requested file into a single archive, so the whole category arrives as
/// `<platform dir>/<safe title>-<kind>.zip`
/// (`install_mixin.py:319-328`). The URL's file-name segment is the game's
/// own `fs_name`, which is what the reference asks for too — the server
/// names the bundle, not the caller.
fn content_job(
    library: &Path,
    detail: &RomDetail,
    kind: ContentKind,
    mode: InstallMode,
    file_ids: Vec<i64>,
    client: Arc<RommClient>,
) -> (JobKey, String, JobPayload) {
    let fallback = if mode == InstallMode::Xbox360Content {
        "xbox360-content"
    } else {
        "ps4-content"
    };
    let dest = platform_dir(library, &detail.platform_name).join(format!(
        "{}-{}.zip",
        sanitize_component(&detail.name, fallback),
        kind.as_str()
    ));

    let mut job = InstallJob {
        space: None,
        rom_id: detail.id,
        mode,
        content_kind: Some(kind),
        file_ids,
        detail: detail.clone(),
        targets: Vec::new(),
        primary_archive: dest.clone(),
        multi_file_game_dir: None,
        // Nothing reads this for a content job — no registry row is
        // created — but the archive it names is what was downloaded.
        launch_entry: detail.fs_name.clone(),
        native_game_dir: None,
        game_json_target: None,
        source: GameSource::Server(client),
        restore: None,
    };
    job.targets.push(FileTarget {
        url_path: format!(
            "/api/roms/{}/content/{}",
            detail.id,
            encode_file_segment(&detail.fs_name)
        ),
        query: vec![("file_ids".to_string(), file_ids_csv(&job.file_ids))],
        dest,
        // The server builds the bundle on the fly, so its size is not
        // knowable before the response arrives.
        expected_size: 0,
    });

    let title = format!("{} ({})", detail.name, kind.as_str());
    (
        JobKey::Content(detail.id, kind),
        title,
        JobPayload::Game(job),
    )
}

/// Removes `dir` when it is an empty folder (`None`: nothing).
fn remove_empty_dir(dir: Option<&Path>) {
    if let Some(dir) = dir {
        let _ = fs::remove_dir(dir);
    }
}

/// Whether `row` is a RomM game GRID installed by running its GOG
/// installer, whose server DLC files install through
/// [`InstallMode::GogDlc`].
fn is_gog_installer_row(row: &InstalledGame) -> bool {
    row.installed_by_installer && !row.is_store() && row.is_native()
}

/// The game's own home directory (`<platform>/<title>`): the row's
/// `native_game_dir`, else its install folder's parent.
fn native_home(row: &InstalledGame) -> PathBuf {
    match row.native_game_dir.trim() {
        "" => Path::new(row.extracted_dir.trim())
            .parent()
            .unwrap_or(Path::new(""))
            .to_path_buf(),
        recorded => PathBuf::from(recorded),
    }
}

/// Where one DLC file of the game at `home` is downloaded: a folder of its
/// own under `<home>/dlc/`, so a DLC that installs while the next one
/// downloads never sees it, and uninstalling the game removes whatever a
/// failed run kept.
fn gog_dlc_dir(home: &Path, file: &RomFile) -> PathBuf {
    home.join("dlc").join(sanitize_component(
        &content::dlc_label(&file.file_name),
        "dlc",
    ))
}

/// Builds the job for one server DLC file of a game installed by running
/// its GOG installer ([`InstallMode::GogDlc`]): the admission key, the
/// Downloads row's title (`<game> (<file stem>)`, like the console content
/// rows' `<game> (dlc)`), and the payload. The file is fetched by its own
/// `file_ids`, so the server sends it as it is.
fn gog_dlc_job(
    detail: &RomDetail,
    file: &RomFile,
    home: &Path,
    source: GameSource,
) -> Result<(JobKey, String, JobPayload), LibraryError> {
    let dest = gog_dlc_dir(home, file).join(&file.file_name);
    let target = content_target(detail.id, file, dest.clone(), file.file_size_bytes);
    if let GameSource::Drive(drive) = &source {
        drive.copy_files(&[file.id], std::slice::from_ref(&target))?;
    }
    let job = InstallJob {
        space: None,
        rom_id: detail.id,
        mode: InstallMode::GogDlc,
        content_kind: Some(ContentKind::Dlc),
        file_ids: vec![file.id],
        detail: detail.clone(),
        targets: vec![target],
        primary_archive: dest,
        multi_file_game_dir: None,
        launch_entry: file.file_name.clone(),
        native_game_dir: Some(home.to_path_buf()),
        game_json_target: None,
        source,
        restore: None,
    };
    let title = format!("{} ({})", detail.name, content::dlc_label(&file.file_name));
    Ok((
        JobKey::GogDlc {
            rom_id: detail.id,
            file_id: file.id,
        },
        title,
        JobPayload::Game(job),
    ))
}

// --- service ----------------------------------------------------------------

type Listener = Arc<dyn Fn(DownloadsSnapshot) + Send + Sync>;

/// Supplies the RetroAchievements pair to the autoconfig hook. grid-core
/// never reads the keyring itself, so the app installs this.
pub type RaProvider = Arc<dyn Fn() -> Option<RaCredentials> + Send + Sync>;

/// Notified with a finalized game's image fields right after the registry
/// write. grid-core never imports Tauri, so the app installs this to trigger
/// its own post-install cover prefetch (D5).
pub type ImageHook = Arc<dyn Fn(ImageFields) + Send + Sync>;

/// Notified with a base install's finalized registry row, after the row and
/// (for PS3) `games.yml` have been written. The app hangs the follow-on
/// work that grid-core cannot do itself off this — auto-queuing Xbox 360
/// content, kicking off a firmware install — so nothing here imports Tauri.
pub type GameFinalizedHook = Arc<dyn Fn(InstalledGame) + Send + Sync>;

/// Notified (with no arguments) right after a managed compat-tool install
/// writes its `CompatToolInstall` config record. The app hangs its own
/// `compat-tools-changed` event emission off this (Task 15), so nothing here
/// imports Tauri.
pub type CompatToolsHook = Arc<dyn Fn() + Send + Sync>;

/// What [`EmulatorInstalledHook`] is notified with, right after an ordinary
/// emulator's config entry is written and autoconfig has run. Never fired
/// for a managed compat-tool install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmulatorInstalled {
    pub name: String,
    /// `true` when no `[[emulators]]` entry with this name existed before
    /// this write — i.e. this was not a reinstall over an existing entry.
    pub fresh: bool,
    /// Always `false` today: a managed compat-tool install returns from its
    /// own finalize branch before this hook is reached, so the hook is only
    /// ever fired for an ordinary emulator. Kept as a field, and checked by
    /// the app's hook (`app/src-tauri/src/lib.rs`), as defense in depth — a
    /// future compat-tool branch that starts firing the hook must not
    /// silently trigger a firmware pass for a compat tool.
    pub compat_tool: bool,
    /// For a build installed from the RomM server's Emulators platform, its
    /// [`server_emulator_source_id`]; `None` otherwise. First-run setup
    /// matches the defaults it chose for a server build by this, because the
    /// entry's name is only decided at install time (the " (server)" suffix).
    pub server_source: Option<String>,
}

/// Notified after an ordinary emulator install writes its config entry and
/// autoconfig has run. The app hangs its own follow-on work off this — a
/// fresh install can trigger a firmware install (Task 15) — so nothing here
/// imports Tauri.
pub type EmulatorInstalledHook = Arc<dyn Fn(EmulatorInstalled) + Send + Sync>;

/// One cached plan-time scan ([`InstallService::local_states`]).
struct LocalScan {
    at: Instant,
    root: PathBuf,
    for_windows: bool,
    state: crate::backup::plan::LocalState,
}

/// Owns the install queue and drives one download task and one finalize task
/// at a time. Every method takes `&self`; the async entry points take
/// `&Arc<Self>` because they spawn tasks that outlive the call.
pub struct InstallService {
    queue: Mutex<QueueState>,
    registry: Arc<Registry>,
    config_path: PathBuf,
    notify: RwLock<Option<Listener>>,
    /// One cooperative cancellation flag per active download, keyed by entry
    /// id and removed when that download ends.
    cancel_flags: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    /// Plans for entries that were admitted as `Queued` and are waiting for a
    /// free slot.
    pending_jobs: Mutex<HashMap<u64, JobPayload>>,
    /// The autoprofile catalog emulator `source_id`s resolve against.
    profiles: Cow<'static, [EmulatorProfile]>,
    /// Built on the first emulator install and shared by every later one, so
    /// all forge traffic goes through one connection pool. Deliberately not
    /// built in [`Self::new`]: constructing it can fail, and a process that
    /// never installs an emulator should never pay for it.
    forge: OnceLock<Arc<ForgeClient>>,
    last_emit: Mutex<Instant>,
    /// The assignable server platform names the last successful
    /// `list_platforms` saw — the only way grid-core learns the platform
    /// list, since it holds no session of its own.
    known_platforms: RwLock<Vec<String>>,
    /// Emulator entries a fresh install created while no platform list was
    /// known yet, so their platform defaults are still to be assigned.
    /// `list_platforms` drains them ([`Self::take_pending_defaults`]).
    pending_defaults: Mutex<Vec<String>>,
    /// `None` until the app installs one; autoconfig then writes no
    /// RetroAchievements credentials.
    ra_provider: RwLock<Option<RaProvider>>,
    /// `None` until the app installs one; a finalized game then triggers no
    /// cover prefetch.
    image_hook: RwLock<Option<ImageHook>>,
    /// `None` until the app installs one; a finalized base install then
    /// triggers no follow-on work.
    game_finalized_hook: RwLock<Option<GameFinalizedHook>>,
    /// Server platform name -> platform id, as the last successful platform
    /// fetch saw it. Firmware lookups need the id, and grid-core holds no
    /// session of its own to fetch it with.
    platform_ids: RwLock<BTreeMap<String, i64>>,
    /// Server platform name -> server platform slug, as the last successful
    /// platform fetch saw it. The autoconfig defaults backfill resolves
    /// RetroArch cores slug-first (D-RC-2) and grid-core holds no session of
    /// its own to fetch these with.
    platform_slugs: RwLock<BTreeMap<String, String>>,
    platform_labels: RwLock<BTreeMap<String, String>>,
    /// Every server-build request admitted this session, by its source id,
    /// so a failed one can be retried (`retry` has only the job key).
    server_requests: Mutex<HashMap<String, ServerEmulatorRequest>>,
    /// The plain-file installs from the Emulators platform, by source id, for
    /// a Retry ([`InstallService::install_server_file`]).
    server_files: Mutex<HashMap<String, ServerFileRequest>>,
    /// `None` until the app installs one; a finalized compat-tool install
    /// then triggers no notification.
    compat_tools_hook: RwLock<Option<CompatToolsHook>>,
    /// `None` until the app installs one; a finalized ordinary emulator
    /// install then triggers no follow-on work.
    emulator_installed_hook: RwLock<Option<EmulatorInstalledHook>>,
    /// Closed while a library move runs; every admission and removal
    /// checks it. Open by default until the app installs its own.
    library_gate: RwLock<LibraryGate>,
    /// The forge source a managed umu-launcher install resolves
    /// ([`umu::default_source`]; [`Self::set_umu_source`] in tests).
    umu_source: RwLock<Value>,
    /// Where a backup fetches the Steam Linux Runtime from
    /// ([`crate::backup::steam_runtime::DEFAULT_BASE`];
    /// [`Self::set_steam_runtime_base`] in tests).
    steam_runtime_base: RwLock<String>,
    /// The last backup batch id handed out ([`Self::start_backup`]).
    next_batch: AtomicU64,
    /// Drives [`Self::abort_drive`] marked removed, with the reason their
    /// rows fail with. Cleared by [`Self::drive_connected`] and by a new
    /// backup to the drive.
    removed_drives: Mutex<HashMap<String, String>>,
    /// Emulator release sizes, per name and OS, as a download or
    /// [`Self::resolve_emulator_sizes`] found them. Kept for the process, so
    /// the Backup dialog does not query a forge again.
    resolved_sizes: Mutex<HashMap<(String, crate::backup::pack::PackOs), u64>>,
    /// Every backup row admitted this session, by entry id: what `retry`
    /// rebuilds the row from.
    /// The origin is kept without its session ([`backup_job::BackupOrigin::detached`]).
    backup_rows: Mutex<
        HashMap<
            u64,
            (
                backup_job::DriveTarget,
                backup_job::BackupItem,
                backup_job::BackupOrigin,
            ),
        >,
    >,
    /// Every store job admitted this session, by entry id: what `retry`
    /// re-enqueues.
    store_rows: Mutex<HashMap<u64, StoreJob>>,
    /// The installer files of offline and RomM-archive installs, by the
    /// row's key ([`installer_key`]): what [`Self::delete_installer`]
    /// removes after a failed silent install.
    kept_installers: Mutex<HashMap<String, Vec<PathBuf>>>,
    /// Whether an installer may open its own setup window
    /// ([`Self::set_wizard_allowed`]; the app answers `!tv_mode`). Yes
    /// until the app installs its own.
    wizard_allowed: RwLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// What runs a GOG installer found in a RomM archive, and the
    /// supervisor's timing ([`Self::set_installer_runner`], a test seam).
    installer_runner: RwLock<(
        Arc<dyn crate::stores::offline::InstallerSpawner>,
        crate::stores::offline::Watch,
    )>,
    /// Test hook run before each file (and archive part) a backup writes
    /// to its drive.
    backup_write_hook: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Plan-time tree scans of installed games, by rom id
    /// ([`Self::local_states`]); fresh for [`LOCAL_SCAN_TTL`].
    local_scans: Mutex<HashMap<i64, LocalScan>>,
    /// Every install-from-drive row admitted this session, by entry id: what
    /// `retry` rebuilds the row from.
    drive_rows: Mutex<HashMap<u64, drive_install::DriveRow>>,
    /// Test hook run after each chunk an install copies off a drive.
    drive_copy_hook: RwLock<Option<drive_install::DriveCopyHook>>,
    /// Whether a game is running ([`Self::set_running_check`]). `None`
    /// (grid-core tests that do not opt in): nothing counts as running.
    running_check: RwLock<Option<RunningCheck>>,
    /// Whether a store game (by key) is running
    /// ([`Self::set_store_running_check`]). `None`: nothing counts as
    /// running.
    store_running_check: RwLock<Option<backup_job::StoreRunningCheck>>,
    /// The space promised to queued and running jobs ([`space`]).
    space: space::SpaceLedger,
    /// How a volume's free space and filesystem are read
    /// ([`Self::set_space_probe`] in tests).
    space_probe: RwLock<space::SpaceProbe>,
    /// Each admitted job's [`space::JobSpace`], by entry id, for the
    /// progress callbacks. Weak: the job's payload owns it.
    job_spaces: Mutex<HashMap<u64, std::sync::Weak<space::JobSpace>>>,
}

impl InstallService {
    pub fn new(registry: Arc<Registry>, config_path: PathBuf) -> Arc<Self> {
        Self::build(registry, config_path, Cow::Borrowed(load_profiles()))
    }

    /// [`Self::new`], but resolving emulator `source_id`s against `profiles`
    /// instead of the embedded autoprofile catalog. The integration tests use
    /// this to point a profile's `source` block at a local server; production
    /// code calls [`Self::new`].
    pub fn with_profiles(
        registry: Arc<Registry>,
        config_path: PathBuf,
        profiles: Vec<EmulatorProfile>,
    ) -> Arc<Self> {
        Self::build(registry, config_path, Cow::Owned(profiles))
    }

    fn build(
        registry: Arc<Registry>,
        config_path: PathBuf,
        profiles: Cow<'static, [EmulatorProfile]>,
    ) -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(QueueState::default()),
            registry,
            config_path,
            notify: RwLock::new(None),
            cancel_flags: Mutex::new(HashMap::new()),
            pending_jobs: Mutex::new(HashMap::new()),
            profiles,
            forge: OnceLock::new(),
            last_emit: Mutex::new(Instant::now()),
            known_platforms: RwLock::new(Vec::new()),
            pending_defaults: Mutex::new(Vec::new()),
            ra_provider: RwLock::new(None),
            image_hook: RwLock::new(None),
            game_finalized_hook: RwLock::new(None),
            platform_ids: RwLock::new(BTreeMap::new()),
            platform_slugs: RwLock::new(BTreeMap::new()),
            platform_labels: RwLock::new(BTreeMap::new()),
            server_requests: Mutex::new(HashMap::new()),
            server_files: Mutex::new(HashMap::new()),
            compat_tools_hook: RwLock::new(None),
            emulator_installed_hook: RwLock::new(None),
            library_gate: RwLock::new(LibraryGate::default()),
            umu_source: RwLock::new(umu::default_source()),
            steam_runtime_base: RwLock::new(crate::backup::steam_runtime::DEFAULT_BASE.to_string()),
            next_batch: AtomicU64::new(0),
            removed_drives: Mutex::new(HashMap::new()),
            resolved_sizes: Mutex::new(HashMap::new()),
            backup_rows: Mutex::new(HashMap::new()),
            store_rows: Mutex::new(HashMap::new()),
            kept_installers: Mutex::new(HashMap::new()),
            wizard_allowed: RwLock::new(Arc::new(|| true)),
            installer_runner: RwLock::new((
                Arc::new(crate::stores::offline::SystemSpawner),
                crate::stores::offline::Watch::default(),
            )),
            backup_write_hook: RwLock::new(None),
            local_scans: Mutex::new(HashMap::new()),
            drive_rows: Mutex::new(HashMap::new()),
            drive_copy_hook: RwLock::new(None),
            running_check: RwLock::new(None),
            store_running_check: RwLock::new(None),
            space: space::SpaceLedger::new(),
            space_probe: RwLock::new(space::SpaceProbe::system()),
            job_spaces: Mutex::new(HashMap::new()),
        })
    }

    /// Installs the change-notification callback. Called once by the UI
    /// layer; a second call replaces the first.
    pub fn set_notify(&self, f: Listener) {
        *self.notify.write().unwrap() = Some(f);
    }

    /// Records the assignable server platform names the app just fetched.
    /// Callers pass the list already run through
    /// [`autoconfig::entry::assignable_platforms`].
    pub fn set_known_platforms(&self, platforms: Vec<String>) {
        *self.known_platforms.write().unwrap() = platforms;
    }

    /// The platform names [`Self::set_known_platforms`] last recorded; empty
    /// until the app has fetched them once.
    pub fn known_platforms(&self) -> Vec<String> {
        self.known_platforms.read().unwrap().clone()
    }

    /// The emulator entries a fresh install created before any platform
    /// list was known, emptied by the call. The caller assigns their
    /// platform defaults ([`autoconfig::assign_install_defaults`]) once it
    /// has a list.
    pub fn take_pending_defaults(&self) -> Vec<String> {
        std::mem::take(&mut *self.pending_defaults.lock().unwrap())
    }

    /// Installs the RetroAchievements credential source the autoconfig hook
    /// reads. A second call replaces the first.
    pub fn set_ra_provider(&self, f: RaProvider) {
        *self.ra_provider.write().unwrap() = Some(f);
    }

    /// Installs the post-install image prefetch hook (D5). A second call
    /// replaces the first.
    pub fn set_image_hook(&self, f: ImageHook) {
        *self.image_hook.write().unwrap() = Some(f);
    }

    /// Installs the post-install follow-on hook. A second call replaces the
    /// first.
    pub fn set_game_finalized_hook(&self, f: GameFinalizedHook) {
        *self.game_finalized_hook.write().unwrap() = Some(f);
    }

    /// Installs the post-compat-tool-install notification hook. A second
    /// call replaces the first.
    pub fn set_compat_tools_hook(&self, f: CompatToolsHook) {
        *self.compat_tools_hook.write().unwrap() = Some(f);
    }

    /// Installs the post-emulator-install follow-on hook. A second call
    /// replaces the first.
    pub fn set_emulator_installed_hook(&self, f: EmulatorInstalledHook) {
        *self.emulator_installed_hook.write().unwrap() = Some(f);
    }

    /// Records the server platform name -> id map the app just fetched.
    pub fn set_platform_ids(&self, ids: BTreeMap<String, i64>) {
        *self.platform_ids.write().unwrap() = ids;
    }

    /// The platform ids [`Self::set_platform_ids`] last recorded; empty
    /// until the app has fetched them once.
    pub fn platform_ids(&self) -> BTreeMap<String, i64> {
        self.platform_ids.read().unwrap().clone()
    }

    /// Records the server platform slugs the app just fetched.
    pub fn set_platform_slugs(&self, slugs: BTreeMap<String, String>) {
        *self.platform_slugs.write().unwrap() = slugs;
    }

    /// The platform slugs [`Self::set_platform_slugs`] last recorded; empty
    /// until the app has fetched them once.
    pub fn platform_slugs(&self) -> BTreeMap<String, String> {
        self.platform_slugs.read().unwrap().clone()
    }

    /// Records server platform `name` → display label for the platforms whose
    /// label differs, so the autoconfig defaults are stored under the label
    /// (`autoconfig::SyncContext::platform_labels`).
    pub fn set_platform_labels(&self, labels: BTreeMap<String, String>) {
        *self.platform_labels.write().unwrap() = labels;
    }

    /// The map [`Self::set_platform_labels`] last recorded; empty until the
    /// app has fetched the platforms once.
    pub fn platform_labels(&self) -> BTreeMap<String, String> {
        self.platform_labels.read().unwrap().clone()
    }

    /// The current RetroAchievements pair, or `None` when no provider is
    /// installed or the user has no login.
    pub fn ra_credentials(&self) -> Option<RaCredentials> {
        let provider = self.ra_provider.read().unwrap();
        provider.as_ref().and_then(|f| f())
    }

    /// The current entry list, newest first.
    pub fn snapshot(&self) -> DownloadsSnapshot {
        self.queue.lock().unwrap().snapshot()
    }

    /// Every installed game in the registry.
    pub fn installed(&self) -> Result<Vec<InstalledGame>, LibraryError> {
        self.registry.all()
    }

    /// Every installed game with its Missing flag (9c): runs
    /// [`Self::reconcile_library`] first, so a moved game is already
    /// re-pointed in the rows this returns.
    pub fn installed_rows(&self) -> Result<Vec<InstalledRow>, LibraryError> {
        let report = self.reconcile_library()?;
        Ok(self
            .registry
            .all()?
            .into_iter()
            .map(|game| {
                let key = game.identity_keys();
                InstalledRow {
                    missing: report.missing.contains(&key),
                    game,
                }
            })
            .collect())
    }

    /// Moved-file detection (9c, [`reconcile`]): checks every installed
    /// row on disk, re-points a game that moved inside the library root,
    /// and reports the rows whose files are gone.
    ///
    /// A no-op (nothing re-pointed, nothing missing) while a library move
    /// holds the gate or waits to resume (its journal exists), when no
    /// library is set, and while the root cannot be reached — that case is
    /// the unreachable-library dialog's.
    ///
    /// Concurrency: a gate ticket is held for the whole pass, so a library
    /// move cannot start until it ends; a row an install, update or content
    /// job is writing is not judged; and each re-point is a compare-and-swap
    /// inside one registry transaction (only values still under the old
    /// path change), so an uninstall or reinstall that lands between the
    /// check and the write leaves the row as that job wrote it.
    pub fn reconcile_library(&self) -> Result<reconcile::ReconcileReport, LibraryError> {
        let mut report = reconcile::ReconcileReport::default();
        let gate = self.library_gate.read().unwrap().clone();
        let Ok(_ticket) = gate.enter() else {
            return Ok(report);
        };
        let config = Config::load(&self.config_path)?;
        let Some(root) = paths::library_root(&config) else {
            return Ok(report);
        };
        let home = crate::platform::home_dir();
        let home = home.as_deref();
        let move_pending = fs::symlink_metadata(relocate::journal_path(&self.config_path)).is_ok();
        let gate_state = if move_pending {
            reconcile::ReconcileGate::MoveActive
        } else if root_access::library_root_access(&config.library_path, home)
            != root_access::RootAccess::Reachable
        {
            reconcile::ReconcileGate::RootUnreachable
        } else {
            reconcile::ReconcileGate::Ready
        };

        let rows = self.registry.all()?;
        let snapshot = self.snapshot();
        let busy = |row: &InstalledGame| row_is_busy(&snapshot, row);
        let decisions = reconcile::plan(
            &rows,
            std::slice::from_ref(&root),
            gate_state,
            &busy,
            &reconcile::fs_probe,
            home,
        );
        for decision in decisions {
            let key = decision.identity.clone();
            match decision.state {
                reconcile::RowState::Moved { from, to } => {
                    let rewrite = |value: &str| reconcile::repoint(value, &from, &to, home);
                    match self.registry.rewrite_row_paths(
                        &decision.title,
                        &decision.platform,
                        &rewrite,
                    ) {
                        Ok(true) => {
                            tracing::info!(
                                title = %decision.title,
                                path = %to.display(),
                                "library: re-pointed a moved game"
                            );
                            report.moved += 1;
                        }
                        // Another writer changed the row first: theirs stands.
                        Ok(false) => {}
                        Err(error) => {
                            tracing::warn!(
                                title = %decision.title,
                                %error,
                                "library: a moved game could not be re-pointed"
                            );
                            report.missing.push(key);
                        }
                    }
                }
                reconcile::RowState::Missing => report.missing.push(key),
                reconcile::RowState::Present | reconcile::RowState::NotChecked => {}
            }
        }
        Ok(report)
    }

    /// Locate… (9c): points the row `(title, platform)` at the install in
    /// `folder`, which the user picked ([`reconcile::locate_target`]; it
    /// may lie outside the library). Registry only, one transaction; no
    /// file moves. Answers with the updated row.
    pub fn locate_row(
        &self,
        title: &str,
        platform: &str,
        folder: &Path,
    ) -> Result<InstalledGame, LibraryError> {
        self.check_library_gate()?;
        let row = self
            .registry
            .find(None, title, platform)?
            .ok_or_else(|| LibraryError::Registry(NOT_INSTALLED.to_string()))?;
        let snapshot = self.snapshot();
        if row
            .rom_id
            .is_some_and(|rom_id| local_backup_live(&snapshot, rom_id))
        {
            return Err(LibraryError::Extract(BACKING_UP_LOCAL.to_string()));
        }
        if row_is_busy(&snapshot, &row) {
            return Err(LibraryError::Extract(LOCATE_WHILE_INSTALLING.to_string()));
        }
        let home = crate::platform::home_dir();
        let home = home.as_deref();
        let target = reconcile::locate_target(&row, folder, &reconcile::fs_probe, home)
            .map_err(|refusal| LibraryError::Extract(refusal.message()))?;
        // `locate_target` found an anchor, so this is `Some`.
        let anchor = reconcile::anchor(&row, home)
            .ok_or_else(|| LibraryError::Registry(NOT_INSTALLED.to_string()))?;
        let rewrite = |value: &str| reconcile::repoint(value, &anchor.path, &target, home);
        if self.registry.rewrite_row_paths(title, platform, &rewrite)? {
            tracing::info!(
                title = %row.title,
                path = %target.display(),
                "library: located a missing game"
            );
        }
        self.registry
            .find(None, title, platform)?
            .ok_or_else(|| LibraryError::Registry(NOT_INSTALLED.to_string()))
    }

    /// The registry backing this service, for callers that need to write to
    /// it directly (e.g. the image replenish job's `update_images`).
    pub fn registry(&self) -> Arc<Registry> {
        self.registry.clone()
    }

    /// Starts (or queues) an install for `rom_id`.
    ///
    /// `Err` is returned only for failures before admission — no library
    /// path, an unreachable server, or a game the server lists no
    /// downloadable file for. Once an entry exists, every later failure shows
    /// up on that entry instead. A `rom_id` that is already downloading,
    /// finalizing or queued is ignored silently.
    pub async fn install(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        rom_id: i64,
    ) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        let library = self.library_root()?;
        let detail = client.rom_detail(rom_id).await?;
        // A folder on the Emulators platform packaged to the standard
        // (docs/server-emulator-packages.md) installs its emulators, each
        // from just its newest build for this system.
        if is_emulators_platform(&detail.platform_name) {
            let builds = self.standard_folder_builds(&detail);
            if !builds.is_empty() {
                for request in builds {
                    self.install_server_emulator(client.clone(), request)
                        .await?;
                }
                return Ok(());
            }
        }
        let job = plan_install(&detail, &library, GameSource::Server(client))?;
        let key = JobKey::Rom(job.rom_id);
        let title = job.detail.name.clone();
        let platform = job.detail.platform_name.clone();
        // An Emulators-platform package installs an emulator: its Downloads
        // row carries the Emulator badge (SPEC "Downloads").
        let kind = if job.mode == InstallMode::Base && is_emulators_platform(&platform) {
            "emulator"
        } else {
            job.mode.kind()
        };
        self.admit(key, &title, &platform, kind, JobPayload::Game(job))
    }

    /// Starts (or queues) an update or DLC install for an already installed
    /// PS4 or Xbox 360 game.
    ///
    /// The row is checked BEFORE anything is fetched: content is applied on
    /// top of an install and is meaningless without one. `Err` covers every
    /// pre-admission failure — no library path, no row, an unreachable
    /// server, a platform with no content flow, or a title the server lists
    /// no files of that kind for. Once the entry exists, every later failure
    /// shows up on it. A `(rom_id, kind)` pair that is already downloading,
    /// finalizing or queued is ignored silently; the same game's update and
    /// DLC queue side by side.
    pub async fn install_content(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        rom_id: i64,
        kind: ContentKind,
    ) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        let library = self.library_root()?;
        let row = self.current_row(rom_id)?;
        if kind == ContentKind::Dlc && is_gog_installer_row(&row) {
            return self.install_gog_dlc(client, rom_id, None).await;
        }
        let detail = client.rom_detail(rom_id).await?;
        let Some(mode) = content_mode(&detail.platform_name) else {
            return Err(LibraryError::Extract(
                CONTENT_UNSUPPORTED_PLATFORM.to_string(),
            ));
        };
        let file_ids = content_file_ids(&detail.files, kind);
        if file_ids.is_empty() {
            return Err(LibraryError::Extract(no_content_message(mode, kind)));
        }
        let (key, title, payload) = content_job(&library, &detail, kind, mode, file_ids, client);
        self.admit(key, &title, &detail.platform_name, mode.kind(), payload)
    }

    /// Queues the server DLC files of a game GRID installed by running its
    /// GOG installer that are not installed into it yet (every one, or only
    /// `only`, a file id: a retry), one job per file, in server order. Each
    /// runs its GOG installer into the game after the one before it.
    ///
    /// `Err` covers every pre-admission failure: no row, a row that was not
    /// installed by its GOG installer, an unreachable server, or no DLC file
    /// left to install. A file already queued is skipped silently.
    pub async fn install_gog_dlc(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        rom_id: i64,
        only: Option<i64>,
    ) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        self.refuse_while_backing_up(rom_id)?;
        let row = self.current_row(rom_id)?;
        if !is_gog_installer_row(&row) {
            return Err(LibraryError::Extract(NO_GOG_DLC_FLOW.to_string()));
        }
        let detail = client.rom_detail(rom_id).await?;
        let admitted = self.admit_gog_dlc(&row, &detail, &GameSource::Server(client), only)?;
        if admitted == 0 {
            return Err(LibraryError::Extract(NO_GOG_DLC_FILES.to_string()));
        }
        Ok(())
    }

    /// Admits one [`InstallMode::GogDlc`] job per DLC file of `detail` not
    /// yet installed into `row` (only `only`, when given), and returns how
    /// many it admitted or found already queued. From a backup drive, only
    /// the files the drive holds.
    fn admit_gog_dlc(
        self: &Arc<Self>,
        row: &InstalledGame,
        detail: &RomDetail,
        source: &GameSource,
        only: Option<i64>,
    ) -> Result<usize, LibraryError> {
        let installed = content::installed_dlc_names(&row.romm_dlc_files);
        let home = native_home(row);
        let mut admitted = 0;
        for file in content::dlc_files_to_install(&detail.files, &installed) {
            if only.is_some_and(|id| id != file.id) {
                continue;
            }
            if let GameSource::Drive(drive) = source {
                if !drive.files.contains_key(&file.id) {
                    continue;
                }
            }
            let (key, title, payload) = gog_dlc_job(detail, file, &home, source.clone())?;
            self.admit(
                key,
                &title,
                &detail.platform_name,
                InstallMode::GogDlc.kind(),
                payload,
            )?;
            admitted += 1;
        }
        Ok(admitted)
    }

    /// After a game installed by running its GOG installer: its server DLC
    /// files are queued behind it (the base still holds the finalize slot,
    /// so they run after it, one after another). Admission failures are
    /// logged, never surfaced: the game itself is installed.
    fn queue_gog_dlc(self: &Arc<Self>, job: &InstallJob, record: &InstalledGame) {
        if record.rom_id != Some(job.rom_id) {
            return;
        }
        if let Err(error) = self.admit_gog_dlc(record, &job.detail, &job.source, None) {
            tracing::warn!(%error, "the game's DLC was not queued");
        }
    }

    /// Starts (or queues) an update install for an already installed native
    /// (Windows) game. The new archive is MERGED into the existing install
    /// rather than replacing it, so saves and configs survive.
    ///
    /// `Err` covers every pre-admission failure: no row, a row that is not a
    /// native game or has lost its install directory, an unreachable server,
    /// or a payload with no archive in it.
    pub async fn install_native_update(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        rom_id: i64,
    ) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        self.refuse_while_backing_up(rom_id)?;
        let row = self.current_row(rom_id)?;
        let extracted_dir = row.extracted_dir.trim();
        if !row.is_native() || extracted_dir.is_empty() || !Path::new(extracted_dir).is_dir() {
            return Err(LibraryError::Extract(NO_NATIVE_INSTALL_DIR.to_string()));
        }

        let detail = client.rom_detail(rom_id).await?;
        let Some(archive) = specials::native::select_archive(&detail.files) else {
            return Err(LibraryError::Extract(
                NO_NATIVE_DOWNLOADABLE_FILE.to_string(),
            ));
        };
        // The game's own home directory, which already holds the extracted
        // tree: the update archive lands beside it so the merge never
        // crosses a filesystem.
        let native_game_dir = match row.native_game_dir.trim() {
            "" => Path::new(extracted_dir)
                .parent()
                .unwrap_or(Path::new(""))
                .to_path_buf(),
            recorded => PathBuf::from(recorded),
        };
        let dest = native_game_dir.join(&archive.file_name);
        let size = if archive.file_size_bytes > 0 {
            archive.file_size_bytes
        } else {
            detail.filesize_bytes
        };

        let mut file_ids = vec![archive.id];
        let mut targets = vec![content_target(rom_id, archive, dest.clone(), size)];
        // The update re-reads the sidecar too: its `launch` section can
        // change with the game (`finalize_native_update`). It replaces the
        // copy the base install left next to the game.
        let game_json_target = specials::native::has_game_json(&detail.files).map(|sidecar| {
            let sidecar_dest = native_game_dir.join(METADATA_FILE_NAME);
            file_ids.push(sidecar.id);
            targets.push(content_target(
                rom_id,
                sidecar,
                sidecar_dest.clone(),
                sidecar.file_size_bytes,
            ));
            sidecar_dest
        });

        let title = format!("{} (update)", detail.name);
        let platform = detail.platform_name.clone();
        let job = InstallJob {
            space: None,
            rom_id,
            mode: InstallMode::NativeUpdate,
            content_kind: None,
            file_ids,
            targets,
            primary_archive: dest,
            multi_file_game_dir: None,
            launch_entry: archive.file_name.clone(),
            native_game_dir: Some(native_game_dir),
            game_json_target,
            detail: detail.clone(),
            source: GameSource::Server(client),
            restore: None,
        };
        self.admit(
            JobKey::NativeUpdate(rom_id),
            &title,
            &platform,
            InstallMode::NativeUpdate.kind(),
            JobPayload::Game(job),
        )
    }

    /// Native Game Settings' "Reload launch info from server": fetches the
    /// ROM entry and its `game.json` NOW (never the local copy) and applies
    /// the `launch` section to the installed row, without a reinstall. A
    /// user's choice is never replaced ([`specials::native::apply_sidecar_launch`]).
    ///
    /// `Err` covers no row, a row that is not a native game, a busy library,
    /// and a server that cannot be reached; every other answer is a
    /// [`specials::native::SidecarOutcome`] the dialog words.
    pub async fn reload_native_launch(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        rom_id: i64,
    ) -> Result<specials::native::SidecarOutcome, LibraryError> {
        self.check_library_gate()?;
        let row = self.current_row(rom_id)?;
        if !row.is_native() {
            return Err(LibraryError::Extract(NOT_A_NATIVE_GAME.to_string()));
        }
        let detail = client.rom_detail(rom_id).await?;
        self.sidecar_launch_from_server(&client, rom_id, row, &detail, false)
            .await
    }

    /// The update check's automatic pickup, for a ROM entry the check has
    /// already fetched (`detail`). Cheap by design: a user's choice ends it
    /// before any request, and an unchanged sidecar (the local copy next to
    /// the game has the size the server lists) is read from disk instead of
    /// downloaded. A row that is not native answers `NoSidecar`.
    pub async fn pick_up_native_launch(
        &self,
        client: &RommClient,
        rom_id: i64,
        detail: &RomDetail,
    ) -> Result<specials::native::SidecarOutcome, LibraryError> {
        self.check_library_gate()?;
        let row = self.current_row(rom_id)?;
        if !row.is_native() {
            return Ok(specials::native::SidecarOutcome::NoSidecar);
        }
        self.sidecar_launch_from_server(client, rom_id, row, detail, true)
            .await
    }

    /// The shared body of [`Self::reload_native_launch`] and
    /// [`Self::pick_up_native_launch`]: reads the sidecar `detail` lists
    /// (from disk when `prefer_local` and the local copy matches the
    /// server's size, else from the server, saving it next to the game),
    /// applies its `launch` section to `row` against the game folder, and
    /// writes the launch columns only when they changed.
    async fn sidecar_launch_from_server(
        &self,
        client: &RommClient,
        rom_id: i64,
        row: InstalledGame,
        detail: &RomDetail,
        prefer_local: bool,
    ) -> Result<specials::native::SidecarOutcome, LibraryError> {
        use specials::native::{SidecarOutcome, LAUNCH_SOURCE_USER};

        let Some(file) = specials::native::has_game_json(&detail.files) else {
            return Ok(SidecarOutcome::NoSidecar);
        };
        if row.native_launch_source == LAUNCH_SOURCE_USER {
            return Ok(SidecarOutcome::KeptUserChoice);
        }

        let local = match row.native_game_dir.trim() {
            "" => None,
            home => Some(PathBuf::from(home).join(METADATA_FILE_NAME)),
        };
        let unchanged_local = local.as_ref().filter(|path| {
            prefer_local
                && file.file_size_bytes > 0
                && fs::metadata(path)
                    .is_ok_and(|meta| meta.is_file() && meta.len() == file.file_size_bytes as u64)
        });
        let bytes = match unchanged_local {
            Some(path) => fs::read(path)?,
            None => {
                let bytes = client.rom_file_bytes(rom_id, file).await?;
                if bytes.len() <= MAX_SIDECAR_BYTES {
                    if let Some(path) = local
                        .as_ref()
                        .filter(|p| p.parent().is_some_and(Path::is_dir))
                    {
                        if let Err(e) = fs::write(path, &bytes) {
                            tracing::debug!("game.json for rom {rom_id} not saved: {e}");
                        }
                    }
                }
                bytes
            }
        };
        if bytes.len() > MAX_SIDECAR_BYTES {
            return Ok(SidecarOutcome::Invalid(
                "game.json is larger than 1 MiB".to_string(),
            ));
        }
        let Some(parsed) = specials::native::parse_game_json(&bytes) else {
            return Ok(SidecarOutcome::Invalid(
                "game.json is not a JSON object".to_string(),
            ));
        };

        let archives = match self.library_root() {
            Ok(library) => candidate_archives(
                &library,
                &row.platform,
                &row.archive_path,
                &archive_name(&row.rom_file_name, &row.title, &row.platform),
                &row.native_game_dir,
            ),
            Err(_) => Vec::new(),
        };
        let Some(folder) = specials::native::install_dir(&row, &archives) else {
            return Ok(SidecarOutcome::Invalid(
                "the game folder was not found".to_string(),
            ));
        };
        let mut updated = row.clone();
        let outcome = specials::native::apply_sidecar_launch(&mut updated, &folder, Some(&parsed));
        if outcome == SidecarOutcome::Pinned {
            make_executable(Path::new(&updated.native_executable_path));
            let changed = updated.native_executable_path != row.native_executable_path
                || updated.native_launch_parameters != row.native_launch_parameters
                || updated.native_launch_source != row.native_launch_source
                || updated.native_working_dir != row.native_working_dir;
            if changed {
                self.registry.update_native_launch(
                    rom_id,
                    &updated.native_executable_path,
                    &updated.native_launch_parameters,
                    &updated.native_launch_source,
                    &updated.native_working_dir,
                )?;
            }
        }
        Ok(outcome)
    }

    /// Starts (or queues) a plain re-install of an already installed
    /// non-native game (Python "update" mode, doc 10 "Performing the update").
    /// Same plan as a base install, but the job is marked `Update` so
    /// `finish_download` never short-circuits on the existing row and
    /// `finalize_base` replaces it. Admitted under `JobKey::Rom`, so an update
    /// and a base install of the same rom can never run side by side.
    pub async fn install_update(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        rom_id: i64,
    ) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        self.refuse_while_backing_up(rom_id)?;
        let library = self.library_root()?;
        let row = self.current_row(rom_id)?;
        if row.is_native() {
            return Err(LibraryError::Extract(NATIVE_UPDATE_REQUIRED.to_string()));
        }
        let detail = client.rom_detail(rom_id).await?;
        let mut job = plan_install(&detail, &library, GameSource::Server(client))?;
        job.mode = InstallMode::Update;
        let key = JobKey::Rom(job.rom_id);
        let title = job.detail.name.clone();
        let platform = job.detail.platform_name.clone();
        self.admit(
            key,
            &title,
            &platform,
            InstallMode::Update.kind(),
            JobPayload::Game(job),
        )
    }

    /// Starts (or queues) an emulator acquisition for the catalog
    /// `source_id` (`"{owner}/{repo}"`).
    ///
    /// `Err` is returned only for failures before admission: no library
    /// path, or a `source_id` no catalog profile carries. Everything the
    /// forge is involved in — resolving the release, picking the asset,
    /// downloading, extracting — happens on the admitted entry, so those
    /// failures show up on the drawer row. A `source_id` that is already
    /// downloading, finalizing or queued is ignored silently.
    ///
    /// Nothing here touches the SQLite registry: an installed emulator is a
    /// config entry only.
    ///
    /// After the primary is admitted, every profile named by the catalog
    /// entry's `companions` that has no config entry yet is admitted behind
    /// it. A companion never affects this `Result`. [`Self::update_emulator`]
    /// re-installs through here, so an update also enqueues a missing
    /// companion.
    pub async fn install_emulator(self: &Arc<Self>, source_id: String) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        let library = self.library_root()?;
        fn unknown(source_id: &str) -> LibraryError {
            LibraryError::Registry(format!("unknown emulator: {source_id}"))
        }

        let profile =
            catalog::find_profile(&self.profiles, &source_id).ok_or_else(|| unknown(&source_id))?;
        self.admit_emulator_profile(profile, source_id.clone(), library.clone())?;
        self.admit_companions(profile, &library);
        Ok(())
    }

    /// Builds the [`EmulatorJob`] for `profile` and admits it. `Err` only
    /// before admission: a profile carrying no object `source` (impossible
    /// for a profile that came out of [`catalog::find_profile`], which
    /// requires an owner and a repo — the check keeps that assumption from
    /// turning into a panic) or a forge client that cannot be built.
    /// Starts (or queues) the install of one build from the RomM server's
    /// Emulators platform (`docs/server-emulator-packages.md`): only that
    /// file is downloaded, then it is unpacked (or kept, an AppImage) under
    /// `emulators/<entry name>` and registered as the profile its file name
    /// named, with `source_id` [`server_emulator_source_id`] and the version.
    ///
    /// The entry name is the profile's, unless a catalog or hand-added entry
    /// already holds it: then `<Name> (server)`, so neither is replaced. An
    /// entry this build already installed (same source id) keeps its name:
    /// that is an update. A build already downloading or queued is ignored.
    /// The builds a Server-view install of an Emulators-platform ROM
    /// installs, when it is a folder packaged to the standard; empty
    /// otherwise.
    fn standard_folder_builds(&self, detail: &RomDetail) -> Vec<ServerEmulatorRequest> {
        let package = crate::launch::setup::ServerPackage {
            rom_id: detail.id,
            folder: detail.fs_name.clone(),
            files: detail
                .files
                .iter()
                .map(|f| (f.id, f.file_name.clone()))
                .collect(),
        };
        let config = Config::load(&self.config_path).unwrap_or_default();
        crate::launch::setup::server_folder_builds(
            &package,
            &self.profiles,
            &config,
            HOST_PLATFORM,
            crate::launch::setup::recommendations(),
        )
    }

    pub async fn install_server_emulator(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        request: ServerEmulatorRequest,
    ) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        let library = self.library_root()?;
        let profile = self
            .profiles
            .iter()
            .find(|p| p.name == request.profile_name && !p.is_compat_tool)
            .ok_or_else(|| {
                LibraryError::Registry(format!("unknown emulator: {}", request.profile_name))
            })?;
        let source_id = server_emulator_source_id(&request.folder, &request.profile_name);
        let config = Config::load(&self.config_path)?;
        let entry_name = server_entry_name(&config, &profile.name, &source_id);

        self.server_requests
            .lock()
            .unwrap()
            .insert(source_id.clone(), request.clone());
        let job = EmulatorJob {
            space: None,
            source_id: source_id.clone(),
            profile_name: profile.name.clone(),
            profile_args: profile.args.clone(),
            configured_tag: request.version.clone(),
            raw_source: Value::Null,
            library,
            forge: self.forge()?,
            resolved: None,
            target: JobTarget::Emulator,
            entry_name: entry_name.clone(),
            local: None,
            romm: Some(RommBuild {
                client,
                rom_id: request.rom_id,
                file_id: request.file_id,
                file_name: request.file_name,
                version: request.version,
                folder: request.folder,
            }),
        };
        self.admit(
            JobKey::Emulator(source_id),
            &entry_name,
            EMULATOR_PLATFORM,
            "emulator",
            JobPayload::Emulator(job),
        )
    }

    /// Starts (or queues) the install of one Emulators-platform file as a
    /// plain file (RomM › Emulators "Other files"): only that file is
    /// downloaded, through the server-emulator download path, into
    /// [`server_file_dir`], and unpacked when it is an archive GRID knows.
    /// It is not registered as an emulator, gets no defaults and no updates.
    pub async fn install_server_file(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        request: ServerFileRequest,
    ) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        let library = self.library_root()?;
        safe_file_name(&request.file_name, &request.file_name)?;
        let source_id = server_file_source_id(request.rom_id, request.file_id);
        self.server_files
            .lock()
            .unwrap()
            .insert(source_id.clone(), request.clone());
        let job = EmulatorJob {
            space: None,
            source_id: source_id.clone(),
            profile_name: request.file_name.clone(),
            profile_args: String::new(),
            configured_tag: String::new(),
            raw_source: Value::Null,
            library,
            forge: self.forge()?,
            resolved: None,
            target: JobTarget::ServerFile,
            entry_name: request.file_name.clone(),
            local: None,
            romm: Some(RommBuild {
                client,
                rom_id: request.rom_id,
                file_id: request.file_id,
                file_name: request.file_name.clone(),
                version: String::new(),
                folder: request.folder,
            }),
        };
        self.admit(
            JobKey::Emulator(source_id),
            &request.file_name,
            EMULATOR_PLATFORM,
            "emulator",
            JobPayload::Emulator(job),
        )
    }

    /// Removes a plain file installed by [`Self::install_server_file`]: the
    /// file and the folder it unpacked into, inside [`server_file_dir`] only.
    /// `Ok(false)` when nothing was there.
    pub fn uninstall_server_file(
        &self,
        folder: &str,
        file_name: &str,
    ) -> Result<bool, LibraryError> {
        self.check_library_gate()?;
        let library = self.library_root()?;
        let Some((file, unpacked)) = server_file_paths(&library, folder, file_name) else {
            return Err(LibraryError::Extract(format!(
                "{file_name} does not name a plain file."
            )));
        };
        let mut removed = false;
        if unpacked.is_dir() {
            fs::remove_dir_all(&unpacked)?;
            removed = true;
        }
        if file.is_file() {
            fs::remove_file(&file)?;
            removed = true;
        }
        Ok(removed)
    }

    fn admit_emulator_profile(
        self: &Arc<Self>,
        profile: &EmulatorProfile,
        source_id: String,
        library: PathBuf,
    ) -> Result<(), LibraryError> {
        let raw_source = profile
            .source
            .clone()
            .ok_or_else(|| LibraryError::Registry(format!("unknown emulator: {source_id}")))?;
        let configured_tag = raw_source
            .as_object()
            .map(catalog::configured_tag)
            .unwrap_or_else(|| "latest".to_string());

        let job = EmulatorJob {
            space: None,
            source_id: source_id.clone(),
            profile_name: profile.name.clone(),
            profile_args: profile.args.clone(),
            configured_tag,
            raw_source,
            library,
            forge: self.forge()?,
            resolved: None,
            target: JobTarget::Emulator,
            entry_name: profile.name.clone(),
            romm: None,
            local: None,
        };
        let title = job.profile_name.clone();
        self.admit(
            JobKey::Emulator(source_id),
            &title,
            EMULATOR_PLATFORM,
            "emulator",
            JobPayload::Emulator(job),
        )
    }

    /// Admits every companion `profile` names that is not installed yet.
    ///
    /// The catalog rows apply the host `platforms` gate, so a companion that
    /// does not run on this host has no row and is skipped. A missing row, an
    /// unreadable config or a profile miss warns once (naming only the
    /// companion profile name) and continues: a companion never fails the
    /// primary's install.
    fn admit_companions(self: &Arc<Self>, profile: &EmulatorProfile, library: &Path) {
        if profile.companions.is_empty() {
            return;
        }
        let config = match Config::load(&self.config_path) {
            Ok(config) => config,
            Err(_) => {
                tracing::warn!(
                    companions = ?profile.companions,
                    "companion enqueue skipped: the config could not be loaded"
                );
                return;
            }
        };
        let rows = catalog::catalog_entries(&self.profiles);
        for name in &profile.companions {
            let Some(row) = rows.iter().find(|row| &row.name == name) else {
                tracing::warn!(companion = %name, "companion has no catalog row on this host");
                continue;
            };
            let mut row = [row.clone()];
            catalog::mark_installed(&mut row, &config);
            if row[0].installed {
                continue;
            }
            let source_id = row[0].source_id.clone();
            match catalog::find_profile(&self.profiles, &source_id) {
                Some(companion) => {
                    if let Err(error) =
                        self.admit_emulator_profile(companion, source_id, library.to_path_buf())
                    {
                        tracing::warn!(companion = %name, %error, "companion could not be admitted");
                    }
                }
                None => {
                    tracing::warn!(companion = %name, "companion profile could not be resolved")
                }
            }
        }
    }

    /// Starts (or queues) a managed compat-tool acquisition for the
    /// compat-tool catalog `source_id` (`"{owner}/{repo}"`).
    ///
    /// Unlike [`Self::install_emulator`], this never reads the configured
    /// library path: a managed compat tool installs under
    /// [`compat::managed_root`], independent of the user's game library
    /// (D15). `Err` is returned only for a `source_id` no compat-tool
    /// catalog profile carries; everything the forge is involved in shows up
    /// on the drawer row instead, exactly like an emulator acquisition. A
    /// `source_id` that is already downloading, finalizing or queued is
    /// ignored silently.
    pub async fn install_compat_tool(
        self: &Arc<Self>,
        source_id: String,
    ) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        fn unknown() -> LibraryError {
            LibraryError::Extract(UNKNOWN_COMPAT_TOOL_SOURCE.to_string())
        }

        let profile =
            catalog::find_compat_profile(&self.profiles, &source_id).ok_or_else(unknown)?;
        // `find_compat_profile` only matches a profile whose `source` is an
        // object carrying an owner and a repo, so this clone always
        // succeeds; the fallback keeps that assumption from turning into a
        // panic.
        let raw_source = profile.source.clone().ok_or_else(unknown)?;
        let configured_tag = raw_source
            .as_object()
            .map(catalog::configured_tag)
            .unwrap_or_else(|| "latest".to_string());

        let job = EmulatorJob {
            space: None,
            source_id: source_id.clone(),
            profile_name: profile.name.clone(),
            profile_args: profile.args.clone(),
            configured_tag,
            raw_source,
            library: compat::managed_root(),
            forge: self.forge()?,
            resolved: None,
            target: JobTarget::CompatTool,
            entry_name: profile.name.clone(),
            romm: None,
            local: None,
        };
        let title = job.profile_name.clone();
        self.admit(
            JobKey::Emulator(source_id),
            &title,
            COMPAT_TOOL_PLATFORM,
            "compat_tool",
            JobPayload::Emulator(job),
        )?;

        // A Proton tool runs through umu-run. With none available, queue
        // GRID's own copy behind the tool as its own row; its failure is
        // that row's, never this install's.
        if profile.compat_tool_type == "proton"
            && cfg!(target_os = "linux")
            && !self.umu_available()
        {
            if let Err(error) = self.install_umu_launcher().await {
                tracing::warn!(%error, "umu-launcher could not be queued");
            }
        }
        Ok(())
    }

    /// Whether a Proton launch would find a `umu-run` now
    /// ([`umu::locate`]): one on `PATH`, or the managed copy. An unreadable
    /// config counts as no managed copy.
    fn umu_available(&self) -> bool {
        let managed = Config::load(&self.config_path)
            .ok()
            .and_then(|config| umu::managed_umu_run(&config));
        umu::locate(&which_on_path, managed.as_deref()).is_some()
    }

    /// Starts (or queues) the managed umu-launcher install: the newest
    /// upstream zipapp release, under [`umu::install_dir`] of
    /// [`compat::managed_root`], as a `compat_tool` Downloads row. A
    /// reinstall resolves `latest` again and replaces the copy on disk.
    ///
    /// `Err` only before admission: off Linux, a closed library gate, or a
    /// forge client that cannot be built. An install that is already live is
    /// ignored silently.
    pub async fn install_umu_launcher(self: &Arc<Self>) -> Result<(), LibraryError> {
        self.check_library_gate()?;
        if !cfg!(target_os = "linux") {
            return Err(LibraryError::Extract(UMU_LINUX_ONLY.to_string()));
        }
        let job = EmulatorJob {
            space: None,
            source_id: umu::UMU_SOURCE_ID.to_string(),
            profile_name: umu::UMU_TITLE.to_string(),
            profile_args: String::new(),
            configured_tag: "latest".to_string(),
            raw_source: self.umu_source.read().unwrap().clone(),
            library: compat::managed_root(),
            forge: self.forge()?,
            resolved: None,
            target: JobTarget::UmuLauncher,
            entry_name: umu::UMU_TITLE.to_string(),
            romm: None,
            local: None,
        };
        self.admit(
            JobKey::Emulator(umu::UMU_SOURCE_ID.to_string()),
            umu::UMU_TITLE,
            COMPAT_TOOL_PLATFORM,
            "compat_tool",
            JobPayload::Emulator(job),
        )
    }

    /// Replaces the forge source [`Self::install_umu_launcher`] resolves
    /// (default [`umu::default_source`]). A test seam: the integration
    /// tests point it at a local server.
    pub fn set_umu_source(&self, source: Value) {
        *self.umu_source.write().unwrap() = source;
    }

    /// Replaces the host a backup fetches the Steam Linux Runtime from
    /// (default [`crate::backup::steam_runtime::DEFAULT_BASE`]). A test seam.
    pub fn set_steam_runtime_base(&self, base: &str) {
        *self.steam_runtime_base.write().unwrap() = base.to_string();
    }

    /// Cancels `entry_id`: an active download gets its flag flipped and ends
    /// as `Cancelled` once the task observes it; a queued entry is dropped
    /// immediately. A backup row writing to its drive gets its flag flipped
    /// too ([`CancelAction::ActiveWrite`]). Anything else is ignored.
    pub fn cancel(&self, entry_id: u64) {
        let action = self.queue.lock().unwrap().request_cancel(entry_id);
        match action {
            CancelAction::ActiveDownload | CancelAction::ActiveWrite => {
                if let Some(flag) = self.cancel_flags.lock().unwrap().get(&entry_id) {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            CancelAction::RemovedFromQueue => {
                self.pending_jobs.lock().unwrap().remove(&entry_id);
            }
            CancelAction::Ignored => return,
        }
        self.notify_now();
    }

    /// Cancels the oldest live (queued, downloading or finalizing) entry for
    /// `rom_id`. A game with no live entry is ignored, and a finalizing
    /// entry is left alone by [`Self::cancel`] itself — extraction is not
    /// cancellable.
    pub fn cancel_for_rom(&self, rom_id: i64) {
        let id = self.queue.lock().unwrap().first_live_for_rom(rom_id);
        if let Some(id) = id {
            self.cancel(id);
        }
    }

    // --- space ----------------------------------------------------------------

    /// The ledger of space promised to queued and running jobs. Every clone
    /// is the same ledger (the library move reads it).
    pub fn space_ledger(&self) -> space::SpaceLedger {
        self.space.clone()
    }

    /// Replaces how volumes are read (tests fake a small or full disk).
    pub fn set_space_probe(&self, probe: space::SpaceProbe) {
        *self.space_probe.write().unwrap() = probe;
    }

    fn space_probe(&self) -> space::SpaceProbe {
        self.space_probe.read().unwrap().clone()
    }

    /// What queued and running jobs still hold on the filesystem of `path`.
    pub fn reserved_at(&self, path: &Path) -> u64 {
        (self.space_probe().key)(path).map_or(0, |key| self.space.outstanding(&key))
    }

    /// What queued and running jobs hold on the drive at `mount`, less
    /// what the backup rows for `drive_key` whose items are in `exclude`
    /// hold: a plan that would write those items again must not count them
    /// twice (a start skips them).
    pub fn drive_reserved(
        &self,
        mount: &Path,
        drive_key: &str,
        exclude: &[queue::BackupItemKey],
    ) -> u64 {
        let total = self.reserved_at(mount);
        let rows = self.backup_rows.lock().unwrap();
        let spaces = self.job_spaces.lock().unwrap();
        let excluded = rows
            .iter()
            .filter(|(_, (drive, item, _))| drive.key == drive_key && exclude.contains(&item.key()))
            .filter_map(|(id, _)| spaces.get(id).and_then(std::sync::Weak::upgrade))
            .fold(0u64, |sum, space| {
                sum.saturating_add(space.drive_outstanding())
            });
        total.saturating_sub(excluded)
    }

    /// Checks and reserves an install's estimated peak in the library
    /// folder at `at`. Refused with "There isn't enough free space in the
    /// library folder for <Game> (needs X, Y available)". A volume that
    /// cannot be read is reserved without a check.
    fn reserve_install(
        &self,
        title: &str,
        at: &Path,
        estimate: space::Estimate,
    ) -> Result<Arc<space::JobSpace>, LibraryError> {
        let probe = self.space_probe();
        let reservation = match (probe.key)(at) {
            None => None,
            Some(key) => {
                let bytes = estimate.peak();
                match (probe.free)(at) {
                    None => Some(self.space.reserve(key, bytes)),
                    Some(free) => {
                        let request = space::Request { key, bytes, free };
                        match self.space.try_reserve(std::slice::from_ref(&request)) {
                            Ok(mut held) => held.pop(),
                            Err((_, shortfall)) => {
                                return Err(LibraryError::Extract(
                                    space::library_shortfall_message(title, shortfall),
                                ))
                            }
                        }
                    }
                }
            }
        };
        Ok(Arc::new(space::JobSpace::install(
            reservation,
            estimate,
            at.to_path_buf(),
            title,
            probe,
        )))
    }

    /// Gives a game or emulator job its reservation, unless it has one.
    /// A backup row is reserved by [`Self::start_backup_on`] instead.
    fn attach_space(&self, payload: &mut JobPayload) -> Result<(), LibraryError> {
        match payload {
            JobPayload::Game(job) if job.space.is_none() => {
                let at = match &job.restore {
                    Some(plan) => plan.dest.clone(),
                    None => job.primary_archive.clone(),
                };
                let estimate = install_estimate(job);
                job.space = Some(self.reserve_install(&job.detail.name, &at, estimate)?);
            }
            JobPayload::Emulator(job) if job.space.is_none() => {
                let estimate = emulator_estimate(job);
                job.space = Some(self.reserve_install(&job.entry_name, &job.library, estimate)?);
            }
            _ => {}
        }
        Ok(())
    }

    fn job_space(&self, id: u64) -> Option<Arc<space::JobSpace>> {
        self.job_spaces
            .lock()
            .unwrap()
            .get(&id)
            .and_then(std::sync::Weak::upgrade)
    }

    /// The archive is down: before extracting, read its real uncompressed
    /// size where that is cheap (a zip's central directory) and resize the
    /// job's reservation to it. When that no longer fits the download is
    /// removed and the job fails with the library-folder message.
    fn check_extract_space(&self, job: &InstallJob) -> Result<(), LibraryError> {
        let Some(space) = &job.space else {
            return Ok(());
        };
        if !job_extracts(job) {
            return Ok(());
        }
        let Some(extracted) = extract::zip_uncompressed_total(&job.primary_archive) else {
            return Ok(());
        };
        space.resize_for_extract(extracted).map_err(|message| {
            let _ = fs::remove_file(&job.primary_archive);
            LibraryError::Extract(message)
        })
    }

    // --- backups ------------------------------------------------------------

    /// Queues a backup to `drive`: one row per item, games first, then
    /// emulators, then firmware ([`crate::backup::plan::plan`] builds
    /// `items`). Every row shares one new batch id. Each row downloads into
    /// `<library>/.grid-staging/backup-<entry id>/` and is then written to the
    /// drive. An item already queued for the same drive is skipped.
    ///
    /// `Err` only before anything is queued: no library folder (staging lives
    /// there), or a library move running. Starting a backup to a drive
    /// clears an earlier removal mark for it: the caller resolved `drive`
    /// from the current scan.
    pub fn start_backup(
        self: &Arc<Self>,
        client: Arc<RommClient>,
        drive: backup_job::DriveTarget,
        items: crate::backup::plan::BackupItems,
    ) -> Result<crate::backup::plan::BackupQueued, LibraryError> {
        let free = (self.space_probe().free)(&drive.mount);
        self.start_backup_on(
            backup_job::BackupOrigin::connected(client),
            drive,
            items,
            free,
        )
    }

    /// [`Self::start_backup`] from `origin` (the live session, or none: a
    /// backup without RomM, whose games each name their own server and are
    /// copied from this computer), with the drive's free space as the
    /// caller's drive scan read it (`None` when unknown: nothing is checked
    /// on the drive).
    ///
    /// The rows' space is checked against the [`space`] ledger and reserved
    /// in one step, so two quick starts can never both pass: the bytes to
    /// write on the drive, and the staging space in the library folder.
    /// When the batch does not fit nothing is queued: "<label> doesn't have
    /// enough free space (needs X, Y available)". A row already queued for
    /// the drive is skipped before the check.
    pub fn start_backup_on(
        self: &Arc<Self>,
        origin: backup_job::BackupOrigin,
        drive: backup_job::DriveTarget,
        items: crate::backup::plan::BackupItems,
        drive_free: Option<u64>,
    ) -> Result<crate::backup::plan::BackupQueued, LibraryError> {
        self.check_library_gate()?;
        let library = self.library_root()?;
        self.drive_connected(&drive.key);
        let rows: Vec<backup_job::BackupItem> = items
            .games
            .into_iter()
            .map(backup_job::BackupItem::Game)
            .chain(
                items
                    .emulators
                    .into_iter()
                    .map(backup_job::BackupItem::Emulator),
            )
            .chain(
                items
                    .firmware
                    .into_iter()
                    .map(backup_job::BackupItem::Firmware),
            )
            .collect();
        let rows: Vec<backup_job::BackupItem> = {
            let queue = self.queue.lock().unwrap();
            rows.into_iter()
                .filter(|item| {
                    !queue.has_pending(&JobKey::Backup {
                        drive: drive.key.clone(),
                        item: item.key(),
                    })
                })
                .collect()
        };
        let spaces = self.reserve_backup(&drive, &library, &rows, drive_free)?;
        let batch = self.next_batch.fetch_add(1, Ordering::Relaxed) + 1;
        let mut queued = crate::backup::plan::BackupQueued {
            batch,
            ..Default::default()
        };
        for (item, space) in rows.into_iter().zip(spaces) {
            let admitted = self.admit_backup_item(
                &origin,
                drive.clone(),
                item.clone(),
                &library,
                batch,
                Some(space),
            )?;
            if admitted {
                match item {
                    backup_job::BackupItem::Game(_) | backup_job::BackupItem::Store(_) => {
                        queued.games += 1
                    }
                    backup_job::BackupItem::Emulator(_) => queued.emulators += 1,
                    backup_job::BackupItem::Firmware(_) => queued.firmware += 1,
                }
            }
        }
        Ok(queued)
    }

    /// Checks and reserves, in one step, the space `rows` need: each row's
    /// bytes on the drive (against `drive_free`) and its staging in the
    /// library folder. One [`space::JobSpace`] per row, in order.
    fn reserve_backup(
        &self,
        drive: &backup_job::DriveTarget,
        library: &Path,
        rows: &[backup_job::BackupItem],
        drive_free: Option<u64>,
    ) -> Result<Vec<Arc<space::JobSpace>>, LibraryError> {
        let probe = self.space_probe();
        let drive_key = (probe.key)(&drive.mount);
        let staging_key = (probe.key)(library);
        let staging_free = (probe.free)(library).unwrap_or(u64::MAX);
        let drive_free = drive_free.unwrap_or(u64::MAX);
        let mut requests: Vec<space::Request> = Vec::new();
        let mut on_drive_flags: Vec<bool> = Vec::new();
        let mut slots: Vec<(Option<usize>, Option<usize>)> = Vec::new();
        for item in rows {
            let mut push = |key: &Option<space::FsKey>, bytes: u64, free: u64, on_drive: bool| {
                key.clone().map(|key| {
                    requests.push(space::Request { key, bytes, free });
                    on_drive_flags.push(on_drive);
                    requests.len() - 1
                })
            };
            let on_drive = push(&drive_key, item.bytes(), drive_free, true);
            let staged = push(&staging_key, item.staging_bytes(), staging_free, false);
            slots.push((on_drive, staged));
        }
        let held = self
            .space
            .try_reserve(&requests)
            .map_err(|(index, shortfall)| {
                LibraryError::Extract(if on_drive_flags[index] {
                    space::drive_shortfall_message(&drive.label, shortfall)
                } else {
                    space::library_shortfall_message("this backup", shortfall)
                })
            })?;
        let mut held: Vec<Option<space::Reservation>> = held.into_iter().map(Some).collect();
        let mut take = |index: Option<usize>| index.and_then(|index| held[index].take());
        Ok(rows
            .iter()
            .zip(slots)
            .map(|(item, (on_drive, staged))| {
                let staging = take(staged);
                let on_drive = take(on_drive);
                Arc::new(space::JobSpace::backup(
                    staging,
                    on_drive,
                    &item.row().0,
                    probe.clone(),
                ))
            })
            .collect())
    }

    /// Admits one backup row and remembers it for `retry`. `false` for a
    /// duplicate.
    fn admit_backup_item(
        self: &Arc<Self>,
        origin: &backup_job::BackupOrigin,
        drive: backup_job::DriveTarget,
        item: backup_job::BackupItem,
        library: &Path,
        batch: u64,
        space: Option<Arc<space::JobSpace>>,
    ) -> Result<bool, LibraryError> {
        let (title, platform, kind) = item.row();
        let key = JobKey::Backup {
            drive: drive.key.clone(),
            item: item.key(),
        };
        let meta = EntryMeta {
            drive_id: drive.key.clone(),
            drive_name: drive.name.clone(),
            drive_label: drive.label.clone(),
            batch,
        };
        let mut job =
            backup_job::BackupJob::new(drive.clone(), item.clone(), origin, library.to_path_buf());
        job.space = space;
        let admitted = self.admit_meta(
            key,
            &title,
            &platform,
            kind,
            JobPayload::Backup(Box::new(job)),
            meta,
        )?;
        if let Some(id) = admitted {
            self.backup_rows
                .lock()
                .unwrap()
                .insert(id, (drive, item, origin.detached()));
        }
        Ok(admitted.is_some())
    }

    /// The drive `drive_id` is gone (the drive watcher saw it disappear, or a
    /// write found it missing):
    /// 1. it is marked removed, so every row for it fails with `reason`
    ///    ("SAMSUNG T7 was removed") instead of "cancelled";
    /// 2. the rows downloading or writing for it have their cancel flags
    ///    flipped;
    /// 3. every waiting row for it, backup and install-from-drive alike,
    ///    folds into one `backup_cancelled` row.
    ///
    /// The mark stays until [`Self::drive_connected`].
    pub fn abort_drive(&self, drive_id: &str, reason: &str) -> backup_job::AbortReport {
        if drive_id.is_empty() {
            return backup_job::AbortReport::default();
        }
        self.removed_drives
            .lock()
            .unwrap()
            .insert(drive_id.to_string(), reason.to_string());
        let (report, removed) = {
            let mut queue = self.queue.lock().unwrap();
            let snapshot = queue.snapshot();
            let mine = || snapshot.entries.iter().filter(|e| e.drive_id == drive_id);
            let active: Vec<u64> = mine()
                .filter(|e| e.status.is_live() && e.status != DownloadStatus::Queued)
                .map(|e| e.id)
                .collect();
            let written = mine()
                .filter(|e| e.status == DownloadStatus::Completed)
                .count();
            {
                let flags = self.cancel_flags.lock().unwrap();
                for id in &active {
                    if let Some(flag) = flags.get(id) {
                        flag.store(true, Ordering::Relaxed);
                    }
                }
            }
            let removed = queue.cancel_drive_queue(drive_id, reason);
            {
                let mut pending = self.pending_jobs.lock().unwrap();
                for id in &removed {
                    pending.remove(id);
                }
            }
            let report = backup_job::AbortReport {
                failed: active.len() as u32,
                cancelled: removed.len() as u32,
                written: written as u32,
            };
            (report, removed)
        };
        {
            let mut rows = self.backup_rows.lock().unwrap();
            for id in &removed {
                rows.remove(id);
            }
        }
        {
            let mut rows = self.drive_rows.lock().unwrap();
            for id in &removed {
                rows.remove(id);
            }
        }
        self.notify_now();
        report
    }

    /// The drive `drive_id` is connected again: rows queued for it from now
    /// on run normally.
    pub fn drive_connected(&self, drive_id: &str) {
        self.removed_drives.lock().unwrap().remove(drive_id);
    }

    /// The reason `drive_id`'s rows fail with, while it is marked removed.
    fn removed_reason(&self, drive_id: &str) -> Option<String> {
        self.removed_drives.lock().unwrap().get(drive_id).cloned()
    }

    /// Installs the check that tells whether a game is running. A running
    /// game is not copied from this computer ([`RUNNING_NOW`]): the plan
    /// lists it as downloading, and a queued copy fails.
    pub fn set_running_check(&self, check: Option<RunningCheck>) {
        *self.running_check.write().unwrap() = check;
    }

    /// Whether `rom_id` is running right now, per [`Self::set_running_check`].
    pub(crate) fn game_running(&self, rom_id: i64) -> bool {
        let check = self.running_check.read().unwrap().clone();
        check.is_some_and(|check| check(rom_id))
    }

    /// Installs a hook run before each file a backup writes to its drive.
    /// Tests use it to hold a write open; production never sets one.
    #[doc(hidden)]
    pub fn set_backup_write_hook(&self, hook: Option<Arc<dyn Fn() + Send + Sync>>) {
        *self.backup_write_hook.write().unwrap() = hook;
    }

    /// Records the size of the emulator `name`'s release for `os`.
    fn record_emulator_size(&self, name: &str, os: crate::backup::pack::PackOs, size: u64) {
        if size > 0 {
            self.resolved_sizes
                .lock()
                .unwrap()
                .insert((name.to_string(), os), size);
        }
    }

    /// Every emulator release size known this session, per name and OS: the
    /// `sizes` input of [`crate::backup::plan::plan`].
    pub fn emulator_sizes(&self) -> HashMap<(String, crate::backup::pack::PackOs), u64> {
        self.resolved_sizes.lock().unwrap().clone()
    }

    /// Looks up the sizes of the emulator rows `items` that are not known
    /// yet, best effort: a forge release (with its supplementals) for a
    /// catalog emulator, the server file for a server build (needs
    /// `client`), the program folder for a manual emulator (its archive is
    /// at most that). A lookup that fails leaves the size unknown. Results
    /// are cached for the process ([`Self::emulator_sizes`]).
    pub async fn resolve_emulator_sizes(
        &self,
        client: Option<Arc<RommClient>>,
        items: &[crate::backup::plan::EmulatorItem],
    ) {
        use crate::backup::plan::EmulatorSource;
        for item in items {
            let name = &item.pick.name;
            if self
                .resolved_sizes
                .lock()
                .unwrap()
                .contains_key(&(name.clone(), item.os))
            {
                continue;
            }
            let size = match &item.pick.source {
                EmulatorSource::Catalog { .. } => {
                    let Ok(forge) = self.forge() else { continue };
                    match backup_job::resolve_catalog(self, &forge, name, item.os).await {
                        Ok((primary, supplementals)) => {
                            let all = std::iter::once(&primary).chain(supplementals.iter());
                            if all.clone().any(|download| download.size <= 0) {
                                continue;
                            }
                            all.map(|download| download.size as u64).sum()
                        }
                        Err(_) => {
                            // The error can name a forge URL: not logged.
                            tracing::debug!(emulator = %name, "emulator size unknown");
                            continue;
                        }
                    }
                }
                EmulatorSource::Server { source_id } => {
                    let Some(client) = &client else { continue };
                    match backup_job::server_build(self, client, source_id, item.os).await {
                        Ok((_, size)) if size > 0 => size as u64,
                        _ => continue,
                    }
                }
                EmulatorSource::Local { program, .. } => {
                    let Some(folder) = program.parent().map(Path::to_path_buf) else {
                        continue;
                    };
                    let sized = tokio::task::spawn_blocking(move || folder_bytes(&folder)).await;
                    match sized {
                        Ok(size) if size > 0 => size,
                        _ => continue,
                    }
                }
            };
            self.record_emulator_size(name, item.os, size);
        }
    }

    /// The emulator each system of `games` takes in a backup
    /// ([`crate::backup::plan::choose_emulator`]), keyed by platform slug,
    /// and the compat tool Windows games take
    /// ([`crate::backup::plan::choose_compat_tool`]). Reads the config.
    pub fn backup_emulator_choices(
        &self,
        games: &[crate::backup::plan::PlanGame],
    ) -> (
        Vec<(String, crate::backup::plan::EmulatorChoice)>,
        Option<crate::backup::plan::EmulatorPick>,
    ) {
        let config = Config::load(&self.config_path).unwrap_or_default();
        let mut choices: Vec<(String, crate::backup::plan::EmulatorChoice)> = Vec::new();
        for game in games {
            if choices.iter().any(|(slug, _)| *slug == game.platform_slug) {
                continue;
            }
            let choice = crate::backup::plan::choose_emulator(
                &config,
                &self.profiles,
                &game.platform_label,
                &game.platform_slug,
                &game.platform_name,
            );
            choices.push((game.platform_slug.clone(), choice));
        }
        let compat = crate::backup::plan::choose_compat_tool(&config, &self.profiles);
        (choices, compat)
    }

    /// Retries a failed or cancelled backup row: the item it wrote, to the
    /// same drive, which must be connected (its index still readable at the
    /// mount path the row used, and not marked removed). The new row gets a
    /// batch of its own.
    async fn retry_backup(
        self: &Arc<Self>,
        client: Option<Arc<RommClient>>,
        entry_id: u64,
        drive_key: &str,
        item: queue::BackupItemKey,
    ) -> Result<(), LibraryError> {
        // Every backup row this session admitted is remembered (the queue
        // itself does not outlive the process).
        let remembered = self.backup_rows.lock().unwrap().get(&entry_id).cloned();
        let Some((mut drive, item, remembered)) =
            remembered.filter(|(_, known, _)| known.key() == item)
        else {
            return Err(LibraryError::Extract(
                "This backup can't be retried; backup again".to_string(),
            ));
        };
        // A store game needs no server; without RomM, a game copied from
        // this computer and a catalog or manual emulator retry from the
        // origin they were queued with.
        let origin = match (&item, client) {
            (backup_job::BackupItem::Store(_), _) => backup_job::BackupOrigin::default(),
            (_, Some(client)) => backup_job::BackupOrigin {
                art_cache: remembered.art_cache.clone(),
                ..backup_job::BackupOrigin::connected(client)
            },
            (item, None) if retries_without_romm(item) => remembered,
            (_, None) => return Err(LibraryError::Registry("not connected".to_string())),
        };
        let not_connected = || LibraryError::Extract(format!("Connect {} to retry", drive.label));
        if drive.key != drive_key || self.removed_reason(drive_key).is_some() {
            return Err(not_connected());
        }
        match crate::backup::pack::read_pack(&drive.mount) {
            Ok(crate::backup::pack::PackState::Ready(pack)) => drive.name = pack.name,
            _ => return Err(not_connected()),
        }
        let library = self.library_root()?;
        let free = (self.space_probe().free)(&drive.mount);
        let space = self
            .reserve_backup(&drive, &library, std::slice::from_ref(&item), free)?
            .pop();
        self.dismiss(entry_id);
        let batch = self.next_batch.fetch_add(1, Ordering::Relaxed) + 1;
        self.admit_backup_item(&origin, drive, item, &library, batch, space)?;
        Ok(())
    }

    /// Creates a drawer row for a transfer this service does NOT drive (the
    /// background firmware installer moves its own bytes). The returned id
    /// is handed back to [`Self::complete_external`] when that transfer
    /// ends. The row takes no queue slot, so it neither blocks nor is
    /// blocked by a real install.
    ///
    /// Refused with [`LibraryError::LibraryBusy`] while the library gate is
    /// closed: a firmware transfer writes into the emulators folder.
    pub fn admit_external(&self, title: &str, platform: &str) -> Result<u64, LibraryError> {
        let id = {
            let mut queue = self.queue.lock().unwrap();
            self.check_library_gate()?;
            queue.admit_external(title, platform)
        };
        self.notify_now();
        Ok(id)
    }

    /// Sets the gate a library move closes. The app calls this once with
    /// the gate it owns; until then the service has its own, always open.
    pub fn set_library_gate(&self, gate: LibraryGate) {
        *self.library_gate.write().unwrap() = gate;
    }

    /// [`LibraryError::LibraryBusy`] while the library gate is closed.
    fn check_library_gate(&self) -> Result<(), LibraryError> {
        self.library_gate
            .read()
            .unwrap()
            .check()
            .map_err(|busy| LibraryError::LibraryBusy(busy.reason))
    }

    /// True while a backup copies `rom_id` from this computer's install:
    /// a live `backup_game_local` row for it (queued, reading the server
    /// or archiving). Uninstall, update and Locate… refuse the game then.
    pub fn local_backup_busy(&self, rom_id: i64) -> bool {
        local_backup_live(&self.snapshot(), rom_id)
    }

    /// `Err(`[`BACKING_UP_LOCAL`]`)` while [`Self::local_backup_busy`].
    fn refuse_while_backing_up(&self, rom_id: i64) -> Result<(), LibraryError> {
        if self.local_backup_busy(rom_id) {
            return Err(LibraryError::Extract(BACKING_UP_LOCAL.to_string()));
        }
        Ok(())
    }

    /// Whether each of `rom_ids` can be copied from this computer's install
    /// ([`crate::backup::local::assess`]), for the Backup dialog's plan:
    /// - one registry pass ([`Self::installed_rows`], so Missing is fresh);
    /// - the row for each rom id judged by [`crate::backup::local::locate`]
    ///   against `live_server` (no userinfo needed);
    /// - an eligible tree scanned, or its scan reused when the same tree
    ///   was scanned for the same `for_windows` within the last minute (the
    ///   dialog plans every ready drive).
    ///
    /// A game running right now ([`Self::set_running_check`]) is
    /// [`LocalState::Ineligible`] with [`RUNNING_NOW`], unscanned.
    ///
    /// `outdated` is always `None`: the caller fills it from the update set.
    /// A rom id with no row is [`LocalState::NotInstalled`].
    pub fn local_states(
        &self,
        rom_ids: &[i64],
        live_server: &str,
        for_windows: bool,
    ) -> Result<HashMap<i64, crate::backup::plan::LocalState>, LibraryError> {
        self.local_states_by(rom_ids, |_| live_server.to_string(), for_windows)
    }

    /// [`Self::local_states`], each row judged against the server
    /// `server_of` names for it: a backup without RomM compares a row with
    /// its own pack identity server ([`crate::backup::local::identity_server`]).
    pub fn local_states_by(
        &self,
        rom_ids: &[i64],
        server_of: impl Fn(&InstalledGame) -> String,
        for_windows: bool,
    ) -> Result<HashMap<i64, crate::backup::plan::LocalState>, LibraryError> {
        use crate::backup::local::{self, Located};
        use crate::backup::plan::LocalState;
        let library = self.library_root()?;
        let rows = self.installed_rows()?;
        let home = crate::platform::home_dir();
        let home = home.as_deref();
        let now = Instant::now();
        let mut states = HashMap::new();
        for &rom_id in rom_ids {
            let row = rows.iter().find(|row| row.game.rom_id == Some(rom_id));
            let live_server = row.map(|row| server_of(&row.game)).unwrap_or_default();
            let located = local::locate(
                rom_id,
                row.map(|row| &row.game),
                row.is_some_and(|row| row.missing),
                &library,
                home,
                &live_server,
            );
            let state = match located {
                Located::NotInstalled => LocalState::NotInstalled,
                Located::Ineligible(reason) => LocalState::Ineligible { reason },
                Located::Eligible(_) if self.game_running(rom_id) => LocalState::Ineligible {
                    reason: RUNNING_NOW.to_string(),
                },
                Located::Eligible(source) => {
                    let cached = self
                        .local_scans
                        .lock()
                        .unwrap()
                        .get(&rom_id)
                        .filter(|scan| {
                            scan.root == source.root
                                && scan.for_windows == for_windows
                                && now.saturating_duration_since(scan.at) < LOCAL_SCAN_TTL
                        })
                        .map(|scan| scan.state.clone());
                    match cached {
                        Some(state) => state,
                        None => {
                            let state =
                                local::scanned_state(&local::scan_tree(&source, for_windows));
                            self.local_scans.lock().unwrap().insert(
                                rom_id,
                                LocalScan {
                                    at: now,
                                    root: source.root.clone(),
                                    for_windows,
                                    state: state.clone(),
                                },
                            );
                            state
                        }
                    }
                }
            };
            states.insert(rom_id, state);
        }
        Ok(states)
    }

    /// Creates the library move's Downloads row
    /// ([`QueueState::admit_library_move`]). `None` while one is live.
    pub fn begin_library_move(&self, title: &str, platform: &str) -> Option<u64> {
        let id = self
            .queue
            .lock()
            .unwrap()
            .admit_library_move(title, platform);
        if id.is_some() {
            self.notify_now();
        }
        id
    }

    /// Updates the library move row: its detail line and byte progress.
    /// Notifies at the install-progress rate, or at once when the detail
    /// line changed.
    pub fn set_library_move_progress(&self, id: u64, detail: &str, done: u64, total: u64) {
        let changed = {
            let mut queue = self.queue.lock().unwrap();
            let changed = queue.entry(id).is_some_and(|entry| entry.detail != detail);
            queue.set_detail(id, detail);
            // Both byte pairs: the row reads the download pair while it
            // copies (`Downloading`) and the install pair after.
            queue.set_progress(id, done, total, 0.0);
            queue.set_install_progress(id, done, total);
            changed
        };
        if changed {
            self.notify_now();
        } else {
            self.notify_throttled(INSTALL_NOTIFY_INTERVAL);
        }
    }

    /// Shows the move row as copying (cancellable) or committing
    /// ([`QueueState::set_library_move_copying`]).
    pub fn set_library_move_copying(&self, id: u64, copying: bool) {
        self.queue
            .lock()
            .unwrap()
            .set_library_move_copying(id, copying);
        self.notify_now();
    }

    /// Ends the library move row: a blank `error` completes it.
    pub fn finish_library_move(&self, id: u64, error: &str) {
        self.queue.lock().unwrap().finish_library_move(id, error);
        self.notify_now();
    }

    /// Ends the library move row as cancelled.
    pub fn cancel_library_move(&self, id: u64) {
        self.queue.lock().unwrap().cancel_library_move(id);
        self.notify_now();
    }

    /// Reports the outcome of an [`Self::admit_external`] row: a blank
    /// `error` completes it, anything else fails it with that text.
    pub fn complete_external(&self, id: u64, error: &str) {
        self.queue.lock().unwrap().finish_external(id, error);
        self.notify_now();
    }

    /// Creates the Downloads row of a store install the store's own client
    /// drives (Steam; [`queue::QueueState::admit_store_external`]). It takes
    /// no slot and is not behind the library gate: the store writes into
    /// its own libraries, never GRID's. `None` while a live row for the
    /// product exists. `waiting`: the row waits for the store to start
    /// ([`queue::JobPhase::WaitingForStore`]) until its first progress.
    pub fn admit_store_external(
        &self,
        source: crate::stores::StoreKind,
        store_id: &str,
        title: &str,
        waiting: bool,
    ) -> Option<u64> {
        let id = self
            .queue
            .lock()
            .unwrap()
            .admit_store_external(source, store_id, title, waiting);
        if id.is_some() {
            self.notify_now();
        }
        id
    }

    /// The progress of a store-external row, as the store reports it (the
    /// row no longer waits).
    pub fn store_external_progress(&self, id: u64, done: u64, total: u64) {
        self.queue
            .lock()
            .unwrap()
            .store_external_progress(id, done, total);
        self.notify_now();
    }

    /// Stop waiting on a store-external row of `source` that still waits
    /// for the store ([`queue::QueueState::stop_waiting_store_external`]).
    /// `false`, and nothing changes, for any other row.
    pub fn stop_waiting_store_external(&self, id: u64, source: crate::stores::StoreKind) -> bool {
        let stopped = self
            .queue
            .lock()
            .unwrap()
            .stop_waiting_store_external(id, source);
        if stopped {
            self.notify_now();
        }
        stopped
    }

    /// Ends a store-external row.
    pub fn finish_store_external(&self, id: u64, outcome: queue::ExternalOutcome) {
        self.queue
            .lock()
            .unwrap()
            .finish_store_external(id, outcome);
        self.notify_now();
    }

    /// Retries a failed or cancelled entry: the old entry is dismissed and a
    /// fresh install starts for the same rom or emulator. Any other entry is
    /// ignored.
    ///
    /// `client` is `None` when no RomM session is connected. An emulator
    /// retry never needs one — the forge client is separate and
    /// unauthenticated — so only a game retry fails with `"not connected"`,
    /// and it fails BEFORE the entry is dismissed so the row survives for a
    /// later attempt.
    pub async fn retry(
        self: &Arc<Self>,
        client: Option<Arc<RommClient>>,
        entry_id: u64,
    ) -> Result<(), LibraryError> {
        let retryable = self.queue.lock().unwrap().retryable(entry_id);
        // An install from a backup drive retries from the drive, never from
        // the server.
        if retryable.is_some() {
            let row = self.drive_rows.lock().unwrap().get(&entry_id).cloned();
            if let Some(row) = row {
                return self.retry_drive_row(entry_id, row);
            }
        }
        match retryable {
            Some(JobKey::Rom(rom_id)) => {
                let client =
                    client.ok_or_else(|| LibraryError::Registry("not connected".to_string()))?;
                self.dismiss(entry_id);
                self.install(client, rom_id).await
            }
            // A source_id cannot name both an ordinary emulator and a
            // compat tool (`find_profile`/`find_compat_profile` partition
            // the catalog by `is_compat_tool`), so this dispatch is
            // unambiguous.
            Some(JobKey::Emulator(source_id)) => {
                let server = self
                    .server_requests
                    .lock()
                    .unwrap()
                    .get(&source_id)
                    .cloned();
                if let Some(request) = server {
                    let client = client
                        .ok_or_else(|| LibraryError::Registry("not connected".to_string()))?;
                    self.dismiss(entry_id);
                    return self.install_server_emulator(client, request).await;
                }
                let file = self.server_files.lock().unwrap().get(&source_id).cloned();
                if let Some(request) = file {
                    let client = client
                        .ok_or_else(|| LibraryError::Registry("not connected".to_string()))?;
                    self.dismiss(entry_id);
                    return self.install_server_file(client, request).await;
                }
                self.dismiss(entry_id);
                if source_id == umu::UMU_SOURCE_ID {
                    self.install_umu_launcher().await
                } else if catalog::find_compat_profile(&self.profiles, &source_id).is_some() {
                    self.install_compat_tool(source_id).await
                } else {
                    self.install_emulator(source_id).await
                }
            }
            // A content / native-update retry re-plans through the same
            // entry point the first attempt used, so the row and the server
            // metadata are read fresh: the game may have been updated, or
            // uninstalled, since the failed attempt.
            Some(JobKey::Content(rom_id, kind)) => {
                let client =
                    client.ok_or_else(|| LibraryError::Registry("not connected".to_string()))?;
                self.dismiss(entry_id);
                self.install_content(client, rom_id, kind).await
            }
            Some(JobKey::NativeUpdate(rom_id)) => {
                let client =
                    client.ok_or_else(|| LibraryError::Registry("not connected".to_string()))?;
                self.dismiss(entry_id);
                self.install_native_update(client, rom_id).await
            }
            Some(JobKey::GogDlc { rom_id, file_id }) => {
                let client =
                    client.ok_or_else(|| LibraryError::Registry("not connected".to_string()))?;
                self.dismiss(entry_id);
                self.install_gog_dlc(client, rom_id, Some(file_id)).await
            }
            // An external entry is somebody else's transfer: this service
            // never moved its bytes and has no plan to restart. The owner
            // re-requests it instead, which creates a new row.
            Some(JobKey::External(_)) => Ok(()),
            // Never retryable (the store restarts its own installs).
            Some(JobKey::StoreExternal { .. }) => Ok(()),
            // A library move is resumed or restarted by its own service.
            Some(JobKey::LibraryMove) => Ok(()),
            Some(JobKey::Backup { drive, item }) => {
                self.retry_backup(client, entry_id, &drive, item).await
            }
            // A summary row is never retryable.
            Some(JobKey::BackupSummary(_)) => Ok(()),
            // Re-enqueued with the same runner; one from an earlier session
            // has none, and is left for the store's own page to restart.
            Some(JobKey::Store { .. }) => {
                let row = self.store_rows.lock().unwrap().get(&entry_id).cloned();
                let Some(job) = row else {
                    return Ok(());
                };
                self.dismiss(entry_id);
                self.enqueue_store_job(job).map(|_| ())
            }
            None => Ok(()),
        }
    }

    /// Removes `entry_id` from the list. An entry that still owns the
    /// download or finalize slot is left alone (the queue refuses it), so
    /// this is a no-op for anything still running.
    pub fn dismiss(&self, entry_id: u64) {
        // Bound to a `let` so the queue lock is definitely released before
        // `notify_now` below takes it again to build the snapshot.
        let removed = self.queue.lock().unwrap().dismiss(entry_id);
        if !removed {
            return;
        }
        self.pending_jobs.lock().unwrap().remove(&entry_id);
        self.cancel_flags.lock().unwrap().remove(&entry_id);
        self.backup_rows.lock().unwrap().remove(&entry_id);
        self.drive_rows.lock().unwrap().remove(&entry_id);
        self.store_rows.lock().unwrap().remove(&entry_id);
        self.notify_now();
    }

    /// Queues a store operation ([`StoreJob`]) behind the same download and
    /// finalize slots as every other job, with the same progress, cancel
    /// and retry handling. The drawer row's title is the job's; the
    /// platform is the store's name; a restore's row names its drive.
    /// Returns the new entry id, or `None` when the same product already
    /// has this op queued or running. Refused while a library move holds
    /// the gate, like any admission.
    pub fn enqueue_store_job(self: &Arc<Self>, job: StoreJob) -> Result<Option<u64>, LibraryError> {
        let key = job.job_key();
        let kind = job.op.kind();
        let platform = job.source.platform_name();
        let title = job.title.clone();
        let meta = job
            .drive
            .as_ref()
            .map(|drive| EntryMeta {
                drive_id: drive.key.clone(),
                drive_name: drive.name.clone(),
                drive_label: drive.label.clone(),
                batch: 0,
            })
            .unwrap_or_default();
        let remembered = job.clone();
        let admitted =
            self.admit_meta(key, &title, platform, kind, JobPayload::Store(job), meta)?;
        if let Some(id) = admitted {
            self.store_rows.lock().unwrap().insert(id, remembered);
        }
        Ok(admitted)
    }

    /// Installs the check an installer asks before it opens its own setup
    /// window (the app: not in TV mode). A second call replaces the first.
    pub fn set_wizard_allowed(&self, f: Arc<dyn Fn() -> bool + Send + Sync>) {
        *self.wizard_allowed.write().unwrap() = f;
    }

    /// The check [`Self::set_wizard_allowed`] installed, for a job to ask
    /// when it needs to.
    pub fn wizard_allowed(&self) -> Arc<dyn Fn() -> bool + Send + Sync> {
        self.wizard_allowed.read().unwrap().clone()
    }

    /// Remembers the installer files of the row keyed `key`
    /// ([`installer_key`]), for [`Self::delete_installer`]. A second call
    /// replaces the first.
    pub fn remember_installer(&self, key: String, files: Vec<PathBuf>) {
        self.kept_installers.lock().unwrap().insert(key, files);
    }

    /// Deletes the installer a failed silent install kept (TV mode's
    /// Delete installer) and dismisses its row. Only a failed row whose
    /// error is [`LibraryError::InstallerSilentFailed`]'s qualifies; its
    /// files are the ones [`Self::remember_installer`] recorded (a local
    /// installer's `.exe` and `.bin` parts, a RomM row's kept download).
    pub fn delete_installer(&self, entry_id: u64) -> Result<(), LibraryError> {
        let snapshot = self.snapshot();
        let entry = snapshot
            .entries
            .iter()
            .find(|entry| entry.id == entry_id)
            .ok_or_else(|| LibraryError::InstallerRefused("That download is gone.".to_string()))?;
        let silent = entry
            .failure
            .as_ref()
            .is_some_and(|failure| failure.code == queue::FailureCode::InstallerSilentFailed);
        if entry.status != DownloadStatus::Failed || !silent {
            return Err(LibraryError::InstallerRefused(
                "Only an installer that couldn't run silently can be deleted here.".to_string(),
            ));
        }
        let key = installer_key(entry.job, entry.rom_id, &entry.source_id);
        let files = self.kept_installers.lock().unwrap().remove(&key);
        let Some(files) = files else {
            return Err(LibraryError::InstallerRefused(
                "GRID doesn't know where this installer is any more.".to_string(),
            ));
        };
        for file in &files {
            match fs::remove_file(file) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    // Keep what is left, so a second try can finish.
                    self.kept_installers.lock().unwrap().insert(key, files);
                    return Err(LibraryError::Io(error));
                }
            }
        }
        self.dismiss(entry_id);
        Ok(())
    }

    /// Replaces what runs a GOG installer found in a RomM archive, and the
    /// stall timing. A test seam: the default spawns the real process.
    pub fn set_installer_runner(
        &self,
        spawner: Arc<dyn crate::stores::offline::InstallerSpawner>,
        watch: crate::stores::offline::Watch,
    ) {
        *self.installer_runner.write().unwrap() = (spawner, watch);
    }

    /// Entry `id` moved to `phase`: its row shows it at once.
    pub fn on_install_phase(&self, id: u64, phase: JobPhase) {
        self.queue.lock().unwrap().set_phase(id, phase);
        self.notify_now();
    }

    /// Deletes an installed game's files and its registry row.
    ///
    /// What gets removed depends on the platform ([`uninstall_steps`]): a
    /// PS3 game gives up its ISO, its trophy directories and its routed
    /// directories; a native game its whole home directory; a multi-file
    /// game its directory; anything else every existing candidate archive
    /// and extraction directory.
    ///
    /// D11: every step runs even after an earlier one failed, and the
    /// failures come back as one error listing them all. The row is deleted
    /// only when nothing failed, so a partial removal leaves the game
    /// installed rather than orphaning it.
    ///
    /// The report lists every existing path the [`RemovalGuard`] kept on
    /// disk, with its reason, so the user is told what stayed.
    pub fn uninstall(&self, rom_id: i64) -> Result<UninstallReport, LibraryError> {
        self.check_library_gate()?;
        self.refuse_while_backing_up(rom_id)?;
        let library = self.library_root()?;
        // `find` falls back to the (title, platform) identity when no row
        // carries the rom id, but never for this call: title and platform
        // are passed blank, so `find` itself refuses the fallback and this
        // only succeeds on a genuine rom_id match. `installed_match` then
        // has the final word on what comes back — a null-rom_id row is
        // still accepted (matching the frontend's `matchesInstalled`), but
        // a row that carries a *different* rom_id is rejected.
        let record = self
            .registry
            .find(Some(rom_id), "", "")?
            .filter(|found| installed_match(found, rom_id))
            .ok_or_else(|| LibraryError::Registry(NOT_INSTALLED.to_string()))?;

        self.uninstall_record(&record, &library)
    }

    /// [`Self::uninstall`] for a row already looked up: every removal step
    /// (through [`RemovalGuard`]), then the row, only when nothing failed.
    /// A failure's error also names the paths the guard kept.
    fn uninstall_record(
        &self,
        record: &InstalledGame,
        library: &Path,
    ) -> Result<UninstallReport, LibraryError> {
        let home = crate::platform::home_dir();
        let roots = self.protected_roots()?;
        let plan = uninstall_steps(record, library, &roots, home.as_deref());
        let mut failures = run_removals(&plan.steps, &mut apply_removal);
        if !failures.is_empty() {
            failures.extend(skipped_lines(&plan.skipped));
            return Err(LibraryError::Registry(failures.join("\n")));
        }

        self.registry.remove(&record.title, &record.platform)?;
        if let Some(rom_id) = record.rom_id {
            self.local_scans.lock().unwrap().remove(&rom_id);
        }
        Ok(UninstallReport {
            skipped: plan.skipped,
        })
    }

    /// Uninstalls the hidden Emulators-platform rows whose package holds
    /// `entry`'s executable ([`emulator_removal::server_package_rows`]),
    /// through the same removal path as [`Self::uninstall`] — so the
    /// [`RemovalGuard`] applies. Returns how many rows went, and every
    /// path the guard kept on disk across them.
    ///
    /// Ports `_uninstall_emulator_files` (install_mixin.py:1117-1138): the
    /// Settings › Systems's delete takes the server package with the entry.
    /// No configured library means nothing managed can exist: 0 rows. Every
    /// row is attempted; the failures come back as one error.
    pub fn uninstall_server_emulator_rows(
        &self,
        entry: &EmulatorEntry,
        others: &[EmulatorEntry],
    ) -> Result<(usize, UninstallReport), LibraryError> {
        self.check_library_gate()?;
        let library = match self.library_root() {
            Ok(library) => library,
            Err(LibraryError::LibraryPathUnset) => return Ok((0, UninstallReport::default())),
            Err(e) => return Err(e),
        };
        let rows = emulator_removal::server_package_rows(entry, others, &self.registry.all()?);
        let mut failures = Vec::new();
        let mut removed = 0;
        let mut report = UninstallReport::default();
        for row in &rows {
            match self.uninstall_record(row, &library) {
                Ok(row_report) => {
                    removed += 1;
                    report.skipped.extend(row_report.skipped);
                }
                Err(e) => failures.push(e.to_string()),
            }
        }
        if !failures.is_empty() {
            return Err(LibraryError::Registry(failures.join("\n")));
        }
        Ok((removed, report))
    }

    // --- library path change (Q2) -------------------------------------------

    /// What Start fresh › Delete would remove from the library at
    /// `old_root`: one entry per row [`path_change::start_fresh_rows`]
    /// picks, with the paths its guarded uninstall removes inside
    /// `old_root` and their size on disk. Reads only.
    pub fn start_fresh_preview(
        &self,
        old_root: &Path,
    ) -> Result<path_change::StartFreshPreview, LibraryError> {
        let plan = self.start_fresh_plan(old_root)?;
        let mut left_outside: Vec<String> = Vec::new();
        let games: Vec<path_change::StartFreshGame> = plan
            .into_iter()
            .map(|entry| {
                for path in &entry.outside {
                    let text = path_string(path);
                    if !left_outside.contains(&text) {
                        left_outside.push(text);
                    }
                }
                path_change::StartFreshGame {
                    bytes: entry
                        .inside
                        .iter()
                        .map(|step| path_change::disk_usage(&step.path))
                        .sum(),
                    paths: entry
                        .inside
                        .iter()
                        .map(|step| path_string(&step.path))
                        .collect(),
                    title: entry.row.title,
                    platform: entry.row.platform,
                }
            })
            .collect();
        Ok(path_change::StartFreshPreview {
            old_root: path_string(old_root),
            total_bytes: games.iter().map(|game| game.bytes).sum(),
            games,
            left_outside,
        })
    }

    /// Start fresh › Leave: removes the registry rows that live under
    /// `old_root` ([`path_change::start_fresh_rows`]). No file is touched.
    pub fn start_fresh_forget(
        &self,
        old_root: &Path,
    ) -> Result<path_change::StartFreshReport, LibraryError> {
        self.check_library_gate()?;
        let home = crate::platform::home_dir();
        let rows = path_change::start_fresh_rows(&self.registry.all()?, old_root, home.as_deref());
        let mut report = path_change::StartFreshReport::default();
        for row in &rows {
            if self.registry.remove(&row.title, &row.platform)? {
                report.rows_removed += 1;
            }
        }
        Ok(report)
    }

    /// Start fresh › Delete: uninstalls the rows that live under
    /// `old_root` through the guarded uninstall path ([`uninstall_steps`],
    /// so every [`RemovalGuard`] rule applies, with the current and every
    /// former root protected), restricted further to the steps strictly
    /// inside `old_root`: a recorded path outside it stays on disk. A row is
    /// removed only when all of its steps succeeded (D11), so a failure
    /// leaves that game in the library instead of orphaning its files.
    pub fn start_fresh_delete(
        &self,
        old_root: &Path,
    ) -> Result<path_change::StartFreshReport, LibraryError> {
        self.check_library_gate()?;
        let mut report = path_change::StartFreshReport::default();
        for entry in self.start_fresh_plan(old_root)? {
            for skip in entry.skipped {
                if !report.skipped.iter().any(|seen| seen.path == skip.path) {
                    report.skipped.push(skip);
                }
            }
            let failures = run_removals(&entry.inside, &mut apply_removal);
            if failures.is_empty() {
                if self
                    .registry
                    .remove(&entry.row.title, &entry.row.platform)?
                {
                    report.rows_removed += 1;
                }
            } else {
                report.failures.extend(failures);
            }
        }
        Ok(report)
    }

    /// For each row [`path_change::start_fresh_rows`] picks: its guarded
    /// uninstall steps split into those strictly inside `old_root` (a step
    /// inside another listed step dropped, so nothing is counted twice) and
    /// the paths outside it.
    fn start_fresh_plan(&self, old_root: &Path) -> Result<Vec<StartFreshEntry>, LibraryError> {
        let home = crate::platform::home_dir();
        let home = home.as_deref();
        let roots = self.protected_roots()?;
        let rows = path_change::start_fresh_rows(&self.registry.all()?, old_root, home);
        Ok(rows
            .into_iter()
            .map(|row| {
                let plan = uninstall_steps(&row, old_root, &roots, home);
                let (inside, outside): (Vec<Removal>, Vec<Removal>) = plan
                    .steps
                    .into_iter()
                    .partition(|step| path_change::is_strictly_inside(&step.path, old_root, home));
                // A recorded path and a computed candidate can name one
                // folder in two spellings (`/` and `\` on Windows): keep the
                // first, so the second removal never fails on a missing path.
                let mut seen: Vec<Option<Vec<String>>> = Vec::new();
                let inside = inside
                    .iter()
                    .filter(|step| {
                        !inside.iter().any(|other| {
                            path_change::is_strictly_inside(&step.path, &other.path, home)
                        })
                    })
                    .filter(|step| {
                        let key = removal_key(&step.path, home);
                        let fresh = !seen.contains(&key);
                        seen.push(key);
                        fresh
                    })
                    .cloned()
                    .collect();
                StartFreshEntry {
                    row,
                    inside,
                    outside: outside.into_iter().map(|step| step.path).collect(),
                    skipped: plan.skipped,
                }
            })
            .collect())
    }

    // --- internals ----------------------------------------------------------

    /// Every library root the [`RemovalGuard`] protects beside the one an
    /// uninstall runs against: the current root and each former root (Q2).
    /// Read from the config at call time, so a path change made a moment
    /// ago is already protected.
    fn protected_roots(&self) -> Result<Vec<PathBuf>, LibraryError> {
        let config = Config::load(&self.config_path)?;
        Ok(path_change::protected_library_roots(&config))
    }

    /// The configured library root, with a leading `~/` expanded.
    fn library_root(&self) -> Result<PathBuf, LibraryError> {
        let config = Config::load(&self.config_path)?;
        if config.library_path.trim().is_empty() {
            return Err(LibraryError::LibraryPathUnset);
        }
        Ok(paths::expand_home(&config.library_path))
    }

    /// The shared forge client, built on first use. Separate from every RomM
    /// client in the process and never given a credential.
    fn forge(&self) -> Result<Arc<ForgeClient>, LibraryError> {
        if let Some(client) = self.forge.get() {
            return Ok(client.clone());
        }
        let built = Arc::new(ForgeClient::new().map_err(|e| LibraryError::Extract(e.0))?);
        // A concurrent caller may have won the race; whichever client is
        // stored is the one everybody uses.
        Ok(self.forge.get_or_init(|| built).clone())
    }

    /// Admits a planned job: starts it, stashes it for a free slot, or drops
    /// it as a duplicate.
    ///
    /// The stash happens while the queue lock is still held. Releasing it
    /// first would let a finishing download's [`Self::pump`] pop the brand
    /// new id out of `waiting` before its job exists, fail the entry as lost
    /// and leave the job stranded in `pending_jobs`.
    fn admit(
        self: &Arc<Self>,
        key: JobKey,
        title: &str,
        platform: &str,
        kind: &'static str,
        payload: JobPayload,
    ) -> Result<(), LibraryError> {
        self.admit_meta(key, title, platform, kind, payload, EntryMeta::default())
            .map(|_| ())
    }

    /// [`Self::admit`], with the drive and batch the row belongs to.
    /// Returns the new entry's id, or `None` for a duplicate.
    fn admit_meta(
        self: &Arc<Self>,
        key: JobKey,
        title: &str,
        platform: &str,
        kind: &'static str,
        payload: JobPayload,
        meta: EntryMeta,
    ) -> Result<Option<u64>, LibraryError> {
        let mut payload = payload;
        {
            // A duplicate is ignored before its space is checked: the live
            // job already holds it.
            let queue = self.queue.lock().unwrap();
            self.check_library_gate()?;
            if queue.has_pending(&key) {
                return Ok(None);
            }
        }
        self.attach_space(&mut payload)?;
        let space = payload.space().map(Arc::downgrade);
        let (admitted, start) = {
            let mut queue = self.queue.lock().unwrap();
            // Under the queue lock: a library move closes the gate first and
            // then reads the queue under this same lock, so an admission can
            // never slip in between.
            self.check_library_gate()?;
            let server_rom = match &payload {
                JobPayload::Emulator(job) => job.romm.as_ref().map(|build| build.rom_id),
                _ => None,
            };
            let admission = queue.admit_with(key, title, platform, kind, meta);
            if let (Some(rom_id), Admission::Start(id) | Admission::Queued(id)) =
                (server_rom, &admission)
            {
                queue.set_rom_id(*id, rom_id);
            }
            match admission {
                Admission::Start(id) => (Some(id), Some((id, payload))),
                Admission::Queued(id) => {
                    self.pending_jobs.lock().unwrap().insert(id, payload);
                    (Some(id), None)
                }
                Admission::Duplicate => (None, None),
            }
        };
        // Nothing below runs under the queue lock: `spawn_download` takes it
        // again, and the listener must never see it held.
        let Some(admitted) = admitted else {
            return Ok(None);
        };
        if let Some(space) = space {
            let mut spaces = self.job_spaces.lock().unwrap();
            spaces.retain(|_, held| held.strong_count() > 0);
            spaces.insert(admitted, space);
        }
        if let Some((id, payload)) = start {
            self.spawn_download(id, payload);
        }
        self.notify_now();
        Ok(Some(admitted))
    }

    /// Starts the download task for `id`, registering its cancellation flag
    /// before the task exists so an immediate `cancel` is never lost.
    fn spawn_download(self: &Arc<Self>, id: u64, payload: JobPayload) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flags.lock().unwrap().insert(id, cancel.clone());
        // A cancel that arrived after the entry took the download slot but
        // before the flag above existed found nothing to flip. The
        // `Cancelling` status it left behind is the record of it, so honour
        // that here instead of downloading a file nobody wants.
        let cancelled = matches!(
            self.queue.lock().unwrap().entry(id).map(|e| e.status),
            Some(DownloadStatus::Cancelling)
        );
        if cancelled {
            cancel.store(true, Ordering::Relaxed);
        }
        let service = self.clone();
        tokio::spawn(async move {
            // The fallible half runs in its own task so a panic anywhere in
            // it — including inside the caller's notify listener, reached
            // through `on_download_progress` — comes back as a `JoinError`
            // instead of leaving the download slot taken forever.
            let reporter = service.clone();
            let owner = service.clone();
            let worker = tokio::spawn(async move {
                let mut payload = payload;
                let stop = cancel.clone();
                let mut on_progress = move |downloaded, total, speed| {
                    if reporter.on_download_progress(id, downloaded, total, speed) {
                        stop.store(true, Ordering::Relaxed);
                    }
                };
                let result = match &mut payload {
                    JobPayload::Game(job) => match &job.source {
                        GameSource::Server(client) => {
                            download_targets(
                                &RommProvider(client),
                                &job.targets,
                                &cancel,
                                &mut on_progress,
                            )
                            .await
                        }
                        GameSource::Drive(drive) => match &job.restore {
                            Some(plan) => {
                                drive_restore::restore_from_drive(
                                    drive,
                                    &job.detail.name,
                                    plan,
                                    cancel.clone(),
                                    owner.drive_copy_hook(),
                                    on_progress,
                                )
                                .await
                            }
                            None => {
                                copy_from_drive(
                                    drive,
                                    job,
                                    cancel.clone(),
                                    owner.drive_copy_hook(),
                                    on_progress,
                                )
                                .await
                            }
                        },
                    },
                    JobPayload::Emulator(job) if job.local.is_some() => {
                        drive_install::copy_local_emulator(
                            job,
                            cancel.clone(),
                            owner.drive_copy_hook(),
                            on_progress,
                        )
                        .await
                    }
                    JobPayload::Emulator(job) => {
                        download_emulator(job, &cancel, &mut on_progress).await
                    }
                    JobPayload::Store(job) => {
                        let runner = job.runner.clone();
                        let phase = runner.download_phase();
                        if phase != JobPhase::None {
                            owner.on_install_phase(id, phase);
                        }
                        let cancel = cancel.clone();
                        tokio::task::spawn_blocking(move || {
                            runner.download(&cancel, &mut on_progress)
                        })
                        .await
                        .unwrap_or_else(|e| {
                            Err(LibraryError::Extract(format!(
                                "the store download did not finish: {e}"
                            )))
                        })
                    }
                    JobPayload::Backup(job) => {
                        job.staging = backup_job::staging_dir(&job.library, id);
                        match owner.removed_reason(&job.drive.key) {
                            Some(reason) => Err(LibraryError::DriveRemoved(reason)),
                            None => {
                                backup_job::download(&owner, job, &cancel, &mut on_progress).await
                            }
                        }
                    }
                };
                (payload, result)
            });
            let outcome = worker.await;
            service.cancel_flags.lock().unwrap().remove(&id);
            match outcome {
                Ok((payload, result)) => service.finish_download(id, payload, result).await,
                Err(e) => service.fail_download(
                    id,
                    LibraryError::Extract(format!("the download did not finish: {e}")),
                ),
            }
        });
    }

    /// Fails `id` with no job in hand — the download task itself died, so
    /// there is nothing left to finalize. Frees the download slot so the
    /// queue keeps moving instead of wedging on a task that will never
    /// report back.
    fn fail_download(self: &Arc<Self>, id: u64, error: LibraryError) {
        self.queue
            .lock()
            .unwrap()
            .download_finished(id, Err(error), false);
        self.pump();
        self.notify_now();
    }

    /// Records the download outcome, starts finalizing when there is
    /// something to finalize, and lets the queue move on. Called exactly once
    /// by the task that owns the download slot.
    async fn finish_download(
        self: &Arc<Self>,
        id: u64,
        payload: JobPayload,
        result: Result<(), LibraryError>,
    ) {
        // doc 03 §1 step 4: a game that is already in the registry completes
        // straight away — the bytes are on disk, nothing needs installing.
        // An emulator never short-circuits: the registry is games-only, so
        // there is no "already installed" row to find, and the extract /
        // config-write half still has to run.
        // A content / native-update job applies ON TOP of an installed
        // game, so "already installed" is its precondition, not a reason to
        // skip: only a base install short-circuits here. An `Update` job
        // exists precisely to bypass this.
        let skip_finalize = match &payload {
            JobPayload::Game(job) => {
                job.mode == InstallMode::Base
                    && result.is_ok()
                    && self.already_installed(&job.detail).await
            }
            // A backup never short-circuits: its write phase decides whether
            // the item is already on the drive. A store job's runner decides
            // for itself.
            JobPayload::Emulator(_) | JobPayload::Backup(_) | JobPayload::Store(_) => false,
        };
        // A row whose drive was removed fails with the removal, whether its
        // download was cancelled by `abort_drive` or finished just before.
        let drive = match &payload {
            JobPayload::Backup(job) => Some(job.drive.key.as_str()),
            JobPayload::Game(InstallJob {
                source: GameSource::Drive(drive),
                ..
            }) => Some(drive.drive_id.as_str()),
            JobPayload::Emulator(job) => job.drive_id(),
            // A store restore copies from a drive.
            JobPayload::Store(job) => job.drive.as_ref().map(|drive| drive.key.as_str()),
            _ => None,
        };
        let result = match (drive.and_then(|key| self.removed_reason(key)), result) {
            (Some(reason), Ok(()) | Err(LibraryError::Cancelled)) => {
                Err(LibraryError::DriveRemoved(reason))
            }
            (_, result) => result,
        };
        // A download stopped because the job no longer fits fails with why.
        let result = match (result, payload.space().and_then(|space| space.shortfall())) {
            (Err(LibraryError::Cancelled), Some(message)) => Err(LibraryError::Extract(message)),
            (result, _) => result,
        };
        if let (JobPayload::Backup(job), Err(_)) = (&payload, &result) {
            backup_job::remove_staging(&job.staging);
        }
        // A restore that will not be finalized leaves no temporary tree.
        if let JobPayload::Game(InstallJob {
            restore: Some(plan),
            ..
        }) = &payload
        {
            if skip_finalize || result.is_err() {
                drive_restore::remove_path(&plan.tmp);
            }
        }
        // A cancel that lands after the last chunk arrived is too late: the
        // download succeeded, so `Cancelling` gives way to `Installing` here
        // and the entry finishes. Extraction is not cancellable (doc 03 §1).
        let finalize = {
            let mut queue = self.queue.lock().unwrap();
            queue.download_finished(id, result, skip_finalize);
            matches!(
                queue.entry(id).map(|entry| entry.status),
                Some(DownloadStatus::Installing)
            )
        };
        if finalize {
            self.spawn_finalize(id, payload);
        }
        self.pump();
        self.notify_now();
    }

    /// Registry lookup on the blocking pool. A lookup error is treated as
    /// "not installed": finalizing again is harmless, and the same error will
    /// surface from the upsert with a real message.
    ///
    /// `find`'s title/platform fallback can return a row for a different game
    /// that merely shares a title and platform; `installed_match` is what
    /// keeps that row from being reported as this rom_id's install (doc 03
    /// identity rules; mirrored in the frontend's `matchesInstalled`).
    async fn already_installed(&self, detail: &RomDetail) -> bool {
        let registry = self.registry.clone();
        let rom_id = detail.id;
        let title = detail.name.clone();
        let platform = detail.platform_name.clone();
        tokio::task::spawn_blocking(move || registry.find(Some(rom_id), &title, &platform))
            .await
            .ok()
            .and_then(Result::ok)
            .flatten()
            .is_some_and(|row| installed_match(&row, rom_id))
    }

    /// Starts the finalize task for `id`. Called exactly once by the task
    /// that owns the finalize slot.
    fn spawn_finalize(self: &Arc<Self>, id: u64, payload: JobPayload) {
        // Only a backup's write is cancellable ([`CancelAction::ActiveWrite`]):
        // it gets a fresh flag, registered before the task exists. A cancel
        // that landed between the download ending and this point left
        // `Cancelling` behind; honour it.
        // A running installer (a store installer job, or a RomM archive
        // that holds one) is cancellable too, once it reports its phase
        // (`JobPhase::is_cancellable_install`); its flag is registered here.
        let cancel = Arc::new(AtomicBool::new(false));
        if matches!(
            payload,
            JobPayload::Backup(_) | JobPayload::Store(_) | JobPayload::Game(_)
        ) {
            self.cancel_flags.lock().unwrap().insert(id, cancel.clone());
            let cancelling = matches!(
                self.queue.lock().unwrap().entry(id).map(|e| e.status),
                Some(DownloadStatus::Cancelling)
            );
            if cancelling {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        let service = self.clone();
        tokio::spawn(async move {
            let worker = service.clone();
            let (result, warning) =
                match tokio::task::spawn_blocking(move || worker.finalize(id, &payload, &cancel))
                    .await
                {
                    Ok(outcome) => outcome,
                    Err(e) => (
                        Err(LibraryError::Extract(format!(
                            "the install step did not finish: {e}"
                        ))),
                        String::new(),
                    ),
                };
            service.cancel_flags.lock().unwrap().remove(&id);
            service
                .queue
                .lock()
                .unwrap()
                .finalize_finished(id, result, &warning);
            service.pump();
            service.notify_now();
        });
    }

    /// Starts the next ready job when both slots are free.
    ///
    /// Taking the job out of `pending_jobs` under the queue lock is what
    /// makes the "no stashed plan" branch below unreachable: every id in
    /// `waiting` had its job stashed inside the same critical section that
    /// put it there. The lock ordering — queue first, `pending_jobs` second,
    /// never the reverse — is shared with [`Self::admit`].
    fn pump(self: &Arc<Self>) {
        loop {
            let start = {
                let mut queue = self.queue.lock().unwrap();
                let Some(id) = queue.next_ready() else {
                    return;
                };
                match self.pending_jobs.lock().unwrap().remove(&id) {
                    Some(payload) => Some((id, payload)),
                    None => {
                        // Defensive: a queued entry with no stashed plan can
                        // never run. Fail it so the slot frees and the queue
                        // keeps moving instead of wedging.
                        queue.download_finished(
                            id,
                            Err(LibraryError::Extract(
                                "the queued install was lost".to_string(),
                            )),
                            false,
                        );
                        None
                    }
                }
            };
            // `spawn_download` takes the queue lock itself, so it can only be
            // called once the guard above has been released.
            if let Some((id, payload)) = start {
                self.spawn_download(id, payload);
                return;
            }
        }
    }

    /// The blocking half of finalizing: extraction, launch selection,
    /// registry write and archive cleanup. Returns the outcome plus a
    /// warning string that is empty unless the install succeeded with a
    /// caveat.
    fn finalize(
        self: &Arc<Self>,
        id: u64,
        payload: &JobPayload,
        cancel: &AtomicBool,
    ) -> (Result<(), LibraryError>, String) {
        let mut warning = String::new();
        let result = match payload {
            JobPayload::Game(job) => self
                .check_extract_space(job)
                .and_then(|()| self.finalize_inner(id, job, &mut warning)),
            JobPayload::Emulator(job) => self.finalize_emulator(id, job, &mut warning),
            JobPayload::Backup(job) => self.finalize_backup(id, job, cancel, &mut warning),
            JobPayload::Store(job) => job
                .runner
                .finalize(&mut ServiceSink {
                    service: self,
                    id,
                    cancel: Some(cancel),
                })
                .map(|message| {
                    warning = message;
                    let detail = job.runner.detail();
                    if !detail.is_empty() {
                        self.queue.lock().unwrap().set_detail(id, &detail);
                    }
                })
                .inspect_err(|error| {
                    // What Delete installer removes (an itch.io setup
                    // program its silent runs couldn't install, TV mode).
                    if matches!(
                        error,
                        LibraryError::InstallerSilentFailed { kept: true, .. }
                    ) {
                        let files = job.runner.kept_installer();
                        if !files.is_empty() {
                            self.remember_installer(job.game_key().to_string(), files);
                        }
                    }
                }),
        };
        (result, warning)
    }

    /// The write phase of a backup row ([`backup_job::write`]). Staging is
    /// deleted whatever happens. A drive found removed here aborts the
    /// drive's whole queue ([`Self::abort_drive`]), exactly as the drive
    /// watcher would; a write cancelled because the drive was removed fails
    /// with the removal.
    fn finalize_backup(
        self: &Arc<Self>,
        id: u64,
        job: &backup_job::BackupJob,
        cancel: &AtomicBool,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        let mut warnings = job.warnings.clone();
        let hook = self.backup_write_hook.read().unwrap().clone();
        let before_file = || {
            if let Some(hook) = &hook {
                hook();
            }
        };
        // A game copied from this computer reads the library while it
        // writes: a gate ticket held for the whole write keeps a library
        // move from starting under it. So does one whose saves are copied
        // out of its Wine prefix.
        let reads_library = job.copies_saves()
            || matches!(&job.item, backup_job::BackupItem::Game(game) if game.local)
            || matches!(&job.item, backup_job::BackupItem::Store(_));
        let running = match &job.item {
            backup_job::BackupItem::Game(game) if game.local => self.game_running(game.rom_id),
            backup_job::BackupItem::Store(item) => self.store_running(&item.key),
            _ => false,
        };
        // A downloaded game that is running here is still backed up, but
        // its saves stay in the prefix: they may be mid-write.
        let copy_saves = match &job.item {
            backup_job::BackupItem::Game(game) => !self.game_running(game.rom_id),
            backup_job::BackupItem::Store(item) => !self.store_running(&item.key),
            _ => false,
        };
        let running_reason = match &job.item {
            backup_job::BackupItem::Store(item) => {
                crate::backup::store::running_refusal(&item.name)
            }
            _ => RUNNING_NOW.to_string(),
        };
        let gate = self.library_gate.read().unwrap().clone();
        let result = match self.removed_reason(&job.drive.key) {
            Some(reason) => Err(LibraryError::DriveRemoved(reason)),
            // Launched while it waited for the write slot.
            None if running => Err(LibraryError::Extract(running_reason)),
            None => match reads_library.then(|| gate.enter()).transpose() {
                Err(busy) => Err(LibraryError::LibraryBusy(busy.reason)),
                Ok(_ticket) => backup_job::write(
                    job,
                    cancel,
                    &mut |done, total| self.on_install_progress(id, done, total),
                    &before_file,
                    copy_saves,
                    &mut warnings,
                ),
            },
        };
        backup_job::remove_staging(&job.staging);
        if let Some(space) = &job.space {
            space.release_staging();
        }
        for line in &warnings {
            append_warning(warning, line);
        }
        match result {
            Err(LibraryError::DriveRemoved(message)) => {
                let reason = self.removed_reason(&job.drive.key).unwrap_or(message);
                self.abort_drive(&job.drive.key, &reason);
                Err(LibraryError::DriveRemoved(reason))
            }
            Err(LibraryError::Cancelled) => match self.removed_reason(&job.drive.key) {
                Some(reason) => Err(LibraryError::DriveRemoved(reason)),
                None => Err(LibraryError::Cancelled),
            },
            other => other,
        }
    }

    /// Routes a game job to its mode's finalize. `Base` and `Update` lay a
    /// registry row down; the other two modify the row an earlier install
    /// left.
    fn finalize_inner(
        self: &Arc<Self>,
        id: u64,
        job: &InstallJob,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        match job.mode {
            InstallMode::Base | InstallMode::Update => self.finalize_base(id, job, warning),
            InstallMode::Ps4Content => self.finalize_ps4_content(id, job, warning),
            InstallMode::Xbox360Content => self.finalize_xbox360_content(id, job, warning),
            InstallMode::NativeUpdate => self.finalize_native_update(id, job, warning),
            InstallMode::GogDlc => self.finalize_gog_dlc(id, job, warning),
        }
    }

    fn finalize_base(
        self: &Arc<Self>,
        id: u64,
        job: &InstallJob,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        if let Some(plan) = &job.restore {
            return self.finalize_restore(job, plan, warning);
        }
        let detail = &job.detail;
        let platform = detail.platform_name.as_str();
        let mut record = new_record(detail, &job.launch_entry);
        if let GameSource::Drive(drive) = &job.source {
            record.source_server = drive.server.clone();
            if !drive.keep_rom_id {
                record.rom_id = None;
            }
        }
        let archive = job.primary_archive.as_path();
        let archive_to_delete: Option<&Path>;

        if let Some(game_dir) = &job.multi_file_game_dir {
            // A multi-file game is already laid out on disk: the files are
            // the install, and the launch entry is what gets started.
            record.multi_file_game_dir = path_string(game_dir);
            record.extracted_path = path_string(&job.primary_archive);
            archive_to_delete = None;
        } else {
            match base_finalize_route(&detail.platform_slug, platform, archive) {
                BaseRoute::Native => {
                    archive_to_delete = self.finalize_native_base(id, job, &mut record, warning)?;
                }
                BaseRoute::Ps3 => {
                    archive_to_delete = self.finalize_ps3_base(id, job, &mut record)?;
                }
                BaseRoute::Eboot { ps4: true } => {
                    archive_to_delete = self.finalize_ps4_base(id, job, &mut record)?;
                }
                BaseRoute::Eboot { ps4: false } => {
                    archive_to_delete = self.finalize_ps5_base(id, job, &mut record)?;
                }
                BaseRoute::Extract => {
                    let dest = extraction_dir(archive);
                    let mut progress =
                        |processed, total| self.on_install_progress(id, processed, total);
                    extract_archive(archive, &dest, &mut progress)?;
                    let Some(launch) = select_launch_file(&dest, &archive_stem(archive)) else {
                        let _ = fs::remove_dir_all(&dest);
                        return Err(LibraryError::NoLaunchFile);
                    };
                    make_executable(&launch);
                    record.extracted_path = path_string(&launch);
                    record.extracted_dir = path_string(&dest);
                    archive_to_delete = Some(archive);
                }
                BaseRoute::Downloaded => {
                    // Nothing to extract: the downloaded file is the install.
                    if is_appimage(archive) {
                        make_executable(archive);
                    }
                    record.archive_path = path_string(archive);
                    archive_to_delete = None;
                }
            }
        }

        self.registry.upsert(&record)?;

        // A Windows game installed from a drive: its saves, before the
        // finalized hook looks its save folders up.
        if job.mode == InstallMode::Base {
            self.restore_drive_saves(job, &record, warning);
        }

        // Bound to a `let` first so the read lock is released before the
        // hook runs — an `if let` scrutinee would keep the temporary guard
        // alive for the whole body, holding the lock across arbitrary hook
        // code.
        let hook = self.image_hook.read().unwrap().clone();
        if let Some(hook) = hook {
            hook(ImageFields {
                cover_small_path: record.cover_small_path.clone(),
                cover_large_path: record.cover_large_path.clone(),
                screenshot_urls: record.screenshot_urls.clone(),
                fanart_urls: record.fanart_urls.clone(),
            });
        }

        // RPCS3 only sees a routed game once `games.yml` names it, so this
        // runs on every PS3 install that produced an id — never on a failed
        // one, and never before the row exists (install_mixin.py:120).
        if is_ps3_platform(platform) && !record.ps3_game_id.trim().is_empty() {
            self.write_games_yml(&record);
        }

        // Same lock discipline as the image hook above. `finalize_native_update`
        // fires the same hook for the merge path, so every finalize that
        // writes a full registry row reports one.
        let finalized = self.game_finalized_hook.read().unwrap().clone();
        if let Some(finalized) = finalized {
            finalized(record.clone());
        }

        if is_xbox360_platform(platform) {
            self.queue_xbox360_content(job);
        }

        // A game installed by running its GOG installer: its DLC files on
        // the server (or on the backup drive) install after it.
        if is_gog_installer_row(&record) {
            self.queue_gog_dlc(job, &record);
        }

        // An Emulators-platform package is an emulator build: register and
        // configure it now, while a served-as-is archive still exists. The
        // registry row above stays — cloud scope reads it.
        if is_emulators_platform(platform) {
            self.register_server_emulator(&record, archive, warning);
        }

        // Only after a successful write, and only when the archive has been
        // superseded by an extraction — a finalize failure keeps the archive
        // so a retry skips the re-download (doc 03 invariant 5).
        if let Some(archive) = archive_to_delete {
            if !delete_with_retry(archive) {
                append_warning(
                    warning,
                    &format!("could not delete archive: {}", archive.display()),
                );
            }
        }
        Ok(())
    }

    /// D16 / doc 03 §13: after a base Xbox 360 install finishes, its update
    /// and then its DLC are queued automatically and silently.
    ///
    /// The file ids come from the base job's OWN `detail`, so no server
    /// round trip happens here, and admission failures are not surfaced: a
    /// duplicate (the user asked for the same content by hand a moment ago)
    /// is simply dropped by the queue. This runs while the base entry still
    /// owns the finalize slot, so both content jobs are queued rather than
    /// started, and the FIFO gives base -> update -> DLC.
    ///
    /// Only for a server install: the content comes from the server, and a
    /// game installed from a backup drive has no server to ask.
    fn queue_xbox360_content(self: &Arc<Self>, job: &InstallJob) {
        let GameSource::Server(client) = &job.source else {
            return;
        };
        let Ok(library) = self.library_root() else {
            return;
        };
        for kind in [ContentKind::Update, ContentKind::Dlc] {
            let file_ids = content_file_ids(&job.detail.files, kind);
            if file_ids.is_empty() {
                continue;
            }
            let (key, title, payload) = content_job(
                &library,
                &job.detail,
                kind,
                InstallMode::Xbox360Content,
                file_ids,
                client.clone(),
            );
            if let Err(e) = self.admit(
                key,
                &title,
                &job.detail.platform_name,
                InstallMode::Xbox360Content.kind(),
                payload,
            ) {
                tracing::warn!(error = %e, "Xbox 360 content was not queued");
            }
        }
    }

    /// Applies a PS4 update/DLC archive to the game's installed title-id
    /// tree and records what was applied.
    ///
    /// No new registry row, no image hook and no game-finalized hook: this
    /// modifies an existing install rather than creating one. The archive is
    /// deleted by [`specials::ps4::apply_content`] itself, which is also
    /// where a delete failure becomes a warning.
    fn finalize_ps4_content(
        &self,
        id: u64,
        job: &InstallJob,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        let row = self.current_row(job.rom_id)?;
        let archive = job.primary_archive.as_path();
        let staging = extraction_dir(archive);
        // Always `Some` for a content job (`content_job` sets it); the
        // fallback keeps a malformed job from panicking.
        let kind = job.content_kind.unwrap_or(ContentKind::Update);
        let extract = self.extract_fn(id);

        let applied = specials::ps4::apply_content(&row, archive, kind, &staging, &extract)
            .map_err(LibraryError::Extract)?;
        self.registry
            .update_ps4_content(job.rom_id, &applied.game_id, &applied.content_json)?;
        if !applied.warning.is_empty() {
            append_warning(warning, &applied.warning);
        }
        Ok(())
    }

    /// Runs one server DLC file's GOG installer into the installed game
    /// ([`InstallMode::GogDlc`]) and records the file on the game's row.
    ///
    /// The file is unpacked next to itself when it is an archive (else it is
    /// the installer), the installer runs with the Downloads row showing its
    /// phases, and the unpacked copy is removed whatever happens. On success
    /// the download goes too. A failure never touches the game: an
    /// unrecognised installer or one whose setup window exited with an error
    /// removes the download, any other failure keeps it in the game's
    /// folder, and the error shows on the row.
    fn finalize_gog_dlc(
        &self,
        id: u64,
        job: &InstallJob,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        let row = self.current_row(job.rom_id)?;
        if !is_gog_installer_row(&row) {
            return Err(LibraryError::Extract(NO_GOG_DLC_FLOW.to_string()));
        }
        let archive = job.primary_archive.as_path();
        let folder = archive.parent().unwrap_or(Path::new("")).to_path_buf();
        let staging = folder.join("installer");
        let _ = fs::remove_dir_all(&staging);
        let installer = if is_extractable_archive(archive) {
            let mut progress = |processed, total| self.on_install_progress(id, processed, total);
            extract_archive(archive, &staging, &mut progress)?;
            crate::stores::offline::detect_in_dir(&staging)
        } else {
            crate::stores::offline::detect_in_dir(&folder)
        };
        let Some(installer) = installer else {
            let _ = fs::remove_dir_all(&folder);
            remove_empty_dir(folder.parent());
            return Err(LibraryError::InstallerUnrecognised {
                file: job.launch_entry.clone(),
            });
        };
        let compat = Config::load(&self.config_path)
            .map(|config| config.default_compat_tool)
            .unwrap_or_default();
        let (spawner, watch) = self.installer_runner.read().unwrap().clone();
        let cancel = self.cancel_flags.lock().unwrap().get(&id).cloned();
        let wizard_allowed = (self.wizard_allowed())();
        let mut sink = ServiceSink {
            service: self,
            id,
            cancel: cancel.as_deref(),
        };
        let result = specials::gog_installer::install_server_dlc(
            &specials::gog_installer::DlcRun {
                installer: &installer,
                base: &row,
                compat: &compat,
                wizard_allowed,
                spawner: spawner.as_ref(),
                watch,
            },
            &mut sink,
        );
        let _ = fs::remove_dir_all(&staging);
        if let Err(error) = result {
            if specials::gog_installer::removes_download(&error) {
                let _ = fs::remove_dir_all(&folder);
                remove_empty_dir(folder.parent());
            }
            return Err(error);
        }
        // Read again: another DLC of the game may have been recorded since
        // this job started.
        let current = self.current_row(job.rom_id)?;
        let files = content::with_installed_dlc(&current.romm_dlc_files, &job.launch_entry);
        self.registry.update_romm_dlc_files(job.rom_id, &files)?;
        if fs::remove_dir_all(&folder).is_err() && folder.exists() {
            append_warning(
                warning,
                &format!("could not delete archive: {}", archive.display()),
            );
        }
        remove_empty_dir(folder.parent());
        Ok(())
    }

    /// Copies every STFS package in an Xbox 360 update/DLC archive into
    /// Xenia's content directory.
    ///
    /// Nothing is written to the registry: Xenia finds its content by
    /// scanning that directory, so the install IS the copy. D16: the archive
    /// is deleted here, after a successful apply, exactly like a base
    /// install's is.
    fn finalize_xbox360_content(
        &self,
        id: u64,
        job: &InstallJob,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        let row = self.current_row(job.rom_id)?;
        let content_root = self
            .xenia_content_root(&row.platform)
            .map_err(LibraryError::Extract)?;
        let archive = job.primary_archive.as_path();
        let staging = extraction_dir(archive);
        let extract = self.extract_fn(id);

        // The expected title id is left blank: the reference passes none
        // either, so a package for a different title is copied under its own
        // id rather than rejected.
        let (_applied, apply_warning) =
            specials::xenia::apply_content_archive(archive, &content_root, &staging, "", &extract)
                .map_err(LibraryError::Extract)?;
        if !apply_warning.is_empty() {
            append_warning(warning, &apply_warning);
        }
        if !delete_with_retry(archive) {
            append_warning(
                warning,
                &format!("could not delete archive: {}", archive.display()),
            );
        }
        Ok(())
    }

    /// Merges a native (Windows) game's update archive into its existing
    /// install and re-registers the resulting row.
    fn finalize_native_update(
        &self,
        id: u64,
        job: &InstallJob,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        let row = self.current_row(job.rom_id)?;
        let archive = job.primary_archive.as_path();
        let temp_dir = specials::native::update_temp_dir(&row);
        let extract = self.extract_fn(id);

        let mut updated =
            specials::native::apply_update(&row, &job.detail, archive, &temp_dir, &extract)
                .map_err(LibraryError::Extract)?;
        // The server's sidecar, fetched with the update: a pin it set is
        // kept (or moved to its new file), a user's choice is never touched,
        // and no sidecar leaves the row's launch fields as they are.
        if let Some(sidecar) = &job.game_json_target {
            let parsed = fs::read(sidecar)
                .ok()
                .and_then(|bytes| specials::native::parse_game_json(&bytes));
            let home = job
                .native_game_dir
                .clone()
                .unwrap_or_else(|| PathBuf::from(updated.row.native_game_dir.trim()));
            let folder = sidecar_game_folder(&updated.row, &home);
            apply_sidecar_launch_to(&mut updated.row, &folder, parsed.as_ref(), warning);
        }
        self.registry.upsert(&updated.row)?;
        if !updated.warning.is_empty() {
            append_warning(warning, &updated.warning);
        }

        // The merged row replaces the installed one, so the app's follow-on
        // work (firmware, the update-set recompute) has to run here too —
        // `finalize_base` never sees a native update. Same lock discipline:
        // the guard is dropped before the hook runs.
        let finalized = self.game_finalized_hook.read().unwrap().clone();
        if let Some(finalized) = finalized {
            finalized(updated.row.clone());
        }
        Ok(())
    }

    /// The registry row for `rom_id` as it stands RIGHT NOW.
    ///
    /// Every content job reads this at finalize time rather than trusting
    /// the plan: an install can finish, or be uninstalled, between admission
    /// and the moment the archive is applied. `find`'s title/platform
    /// fallback is skipped (both are passed blank) and `installed_match` has
    /// the final word, so this only ever returns a row that genuinely
    /// belongs to `rom_id`.
    fn current_row(&self, rom_id: i64) -> Result<InstalledGame, LibraryError> {
        self.registry
            .find(Some(rom_id), "", "")?
            .filter(|row| installed_match(row, rom_id))
            .ok_or_else(|| LibraryError::Registry(NOT_INSTALLED.to_string()))
    }

    /// The extraction callback the specials take, bound to entry `id`'s
    /// install-progress sink.
    fn extract_fn(&self, id: u64) -> impl Fn(&Path, &Path) -> Result<(), LibraryError> + '_ {
        move |archive: &Path, dest: &Path| {
            let mut progress = |processed, total| self.on_install_progress(id, processed, total);
            extract_archive(archive, dest, &mut progress)
        }
    }

    /// Xenia's content directory for `platform`, or the verbatim message the
    /// drawer row shows when it cannot be resolved.
    ///
    /// On a non-Windows host the emulator has to exist and has to be able to
    /// run here first: a Windows-only Xenia build cannot apply anything, and
    /// saying so is more use than "content directory not found". Ports
    /// `_apply_xenia_content_archive_without_ui`'s preamble
    /// (`install_mixin.py:348-383`).
    fn xenia_content_root(&self, platform: &str) -> Result<PathBuf, String> {
        let config =
            Config::load(&self.config_path).map_err(|_| XENIA_CONTENT_ROOT_UNKNOWN.to_string())?;
        let name = default_emulator_name_for_platform(
            &config.emulators,
            &config.default_emulators,
            platform,
            &self.profiles,
            &installed_core_resolver,
        );
        let entry = emulator_entry_by_name(&config.emulators, &name);
        let path = entry.map(|e| e.path.as_str()).unwrap_or("");

        if !cfg!(windows) {
            if name.trim().is_empty() {
                return Err(XBOX360_NEEDS_LINUX_EMULATOR.to_string());
            }
            let profile = profile_for_entry(&name, path, &self.profiles);
            if profile.is_some_and(|profile| !profile_available_on_host(profile, HOST_PLATFORM)) {
                return Err(XBOX360_EMULATOR_WINDOWS_ONLY.to_string());
            }
        }

        let args = entry
            .map(|e| split_template(&e.args).unwrap_or_default())
            .unwrap_or_default();
        // Defensive, and deliberately kept: today no branch of
        // `xenia_directory_settings` can yield a blank content root (every
        // storage-root branch is non-empty and the config override falls back
        // to the literal "content"), but the reference checks it and a future
        // reader change must not silently install into "".
        let content_root = xenia_directory_settings(path, &args).content_root;
        if content_root.trim().is_empty() {
            return Err(XENIA_CONTENT_ROOT_UNKNOWN.to_string());
        }
        Ok(PathBuf::from(content_root))
    }

    /// Finalizes a native (Windows) base install into the game's own home
    /// directory: `<home>/game/` holds the extracted tree, `<home>/prefix`
    /// the Wine prefix on a non-Windows host, and the `game.json` sidecar
    /// downloaded next to the archive supplies the metadata the server did
    /// not. Ports `InstallFinalizeWorker.run`'s native branch
    /// (`workers.py:576-587`) plus `native_extracted_dir_for_archive_path`
    /// (`archive_preparation.py:846`).
    fn finalize_native_base<'a>(
        &self,
        id: u64,
        job: &'a InstallJob,
        record: &mut InstalledGame,
        warning: &mut String,
    ) -> Result<Option<&'a Path>, LibraryError> {
        let archive = job.primary_archive.as_path();
        // Always `Some` for a native job (`plan_native_install` sets it);
        // the archive's own parent IS that directory, so the fallback keeps
        // the layout right rather than guarding with an error.
        let game_dir = job
            .native_game_dir
            .as_deref()
            .or_else(|| archive.parent())
            .unwrap_or(archive);
        record.native_game_dir = path_string(game_dir);

        let mut archive_to_delete = None;
        // An archive holding a GOG offline installer: its launch comes from
        // the installed game info, not from `game.json`'s launch section.
        let mut ran_installer = false;
        // D13: a bare disc image or loose executable served under a native
        // platform is not an archive, whatever `should_extract`'s table says.
        let extracts = should_extract(
            &job.detail.platform_slug,
            &job.detail.platform_name,
            archive,
        ) && is_extractable_archive(archive);
        // Fixed at `<home>/game` whatever the archive is called, so every
        // native install has the same shape.
        let dest = game_dir.join("game");
        if extracts {
            let mut progress = |processed, total| self.on_install_progress(id, processed, total);
            extract_archive(archive, &dest, &mut progress)?;
            if let Some(installer) = crate::stores::offline::detect_in_dir(&dest) {
                archive_to_delete =
                    self.finalize_installer_archive(id, job, record, game_dir, &dest, &installer)?;
                ran_installer = true;
            }
        }
        if ran_installer {
            // The installer laid the game down; nothing more to pick.
        } else if extracts {
            let Some(launch) = select_launch_file(&dest, &archive_stem(archive)) else {
                let _ = fs::remove_dir_all(&dest);
                return Err(LibraryError::NoLaunchFile);
            };
            make_executable(&launch);
            record.extracted_path = path_string(&launch);
            record.extracted_dir = path_string(&dest);
            #[cfg(not(windows))]
            {
                // A Windows game on a non-Windows host launches through
                // Wine/Proton, which needs a prefix of its own. Created
                // here so the first launch does not have to.
                let prefix = game_dir.join("prefix");
                if fs::create_dir_all(&prefix).is_ok() {
                    record.native_wineprefix = path_string(&prefix);
                }
            }
            archive_to_delete = Some(archive);
        } else {
            // D13: a native payload this engine cannot extract (a disc
            // image, a bare executable) IS the install, exactly as for any
            // other platform's non-extractable download.
            if is_appimage(archive) {
                make_executable(archive);
            }
            record.archive_path = path_string(archive);
        }

        if let Some(sidecar) = &job.game_json_target {
            if let Ok(bytes) = fs::read(sidecar) {
                if let Some(parsed) = specials::native::parse_game_json(&bytes) {
                    specials::native::apply_game_json(record, &parsed);
                    if !ran_installer {
                        let folder = sidecar_game_folder(record, game_dir);
                        apply_sidecar_launch_to(record, &folder, Some(&parsed), warning);
                    }
                }
            }
        }
        Ok(archive_to_delete)
    }

    /// A native archive that holds a GOG offline installer
    /// ([`specials::gog_installer`]): the extracted archive moves aside to
    /// `<home>/installer`, the installer runs into `<home>/game` (a DLC:
    /// into its base game), and the row stays a RomM row with the installed
    /// game's launch. The Downloads row shows the installer's phases, and a
    /// running installer can be cancelled.
    ///
    /// The extracted installer is removed whatever happens. On success the
    /// archive goes like any extracted archive's; an unrecognised installer,
    /// a DLC without its base, or an installer error removes it too ("The
    /// download was removed."); a silent install that failed where no
    /// setup window may open (TV mode), or a cancel, keeps it, so a retry
    /// installs without downloading again (or Delete installer removes it,
    /// [`Self::delete_installer`]).
    fn finalize_installer_archive<'a>(
        &self,
        id: u64,
        job: &'a InstallJob,
        record: &mut InstalledGame,
        game_dir: &Path,
        extracted: &Path,
        installer: &Path,
    ) -> Result<Option<&'a Path>, LibraryError> {
        let archive = job.primary_archive.as_path();
        let staging = game_dir.join("installer");
        let _ = fs::remove_dir_all(&staging);
        fs::rename(extracted, &staging)?;
        let installer = staging.join(installer.strip_prefix(extracted).unwrap_or(installer));
        let compat = Config::load(&self.config_path)
            .map(|config| config.default_compat_tool)
            .unwrap_or_default();
        let (spawner, watch) = self.installer_runner.read().unwrap().clone();
        let cancel = self.cancel_flags.lock().unwrap().get(&id).cloned();
        let wizard_allowed = (self.wizard_allowed())();
        let mut sink = ServiceSink {
            service: self,
            id,
            cancel: cancel.as_deref(),
        };
        let result = specials::gog_installer::install(
            &specials::gog_installer::ArchiveRun {
                installer: &installer,
                game_dir,
                windows_platform: is_windows_platform(
                    &job.detail.platform_slug,
                    &job.detail.platform_name,
                ),
                registry: &self.registry,
                compat: &compat,
                wizard_allowed,
                spawner: spawner.as_ref(),
                watch,
            },
            &mut sink,
        );
        let _ = fs::remove_dir_all(&staging);
        let key = installer_key("game", job.rom_id, "");
        let installed = match result {
            Ok(installed) => installed,
            Err(error) => {
                if specials::gog_installer::removes_download(&error) {
                    let _ = fs::remove_file(archive);
                } else if matches!(error, LibraryError::InstallerSilentFailed { .. }) {
                    // TV mode's Delete installer removes the kept download.
                    self.remember_installer(key, vec![archive.to_path_buf()]);
                }
                return Err(error);
            }
        };
        self.kept_installers.lock().unwrap().remove(&key);
        record.extracted_dir = path_string(&installed.extracted_dir);
        record.extracted_path = installed.executable.clone();
        record.native_executable_path = installed.executable;
        record.native_launch_parameters = installed.arguments;
        record.native_working_dir = installed.working_dir;
        record.native_wineprefix = installed.wineprefix;
        record.native_compat_tool = installed.compat_tool;
        record.native_launch_source = specials::native::LAUNCH_SOURCE_SIDECAR.to_string();
        record.installed_by_installer = true;
        Ok(Some(archive))
    }

    /// Finalizes a PlayStation 3 base install.
    ///
    /// An extractable archive is unpacked into a staging directory and then
    /// either short-circuited (a lone ISO, which RPCS3 boots directly, is
    /// moved next to the archive) or routed into RPCS3's `dev_hdd0` VFS by
    /// [`specials::ps3::route`]. A non-extractable one is the install, and a
    /// bare `.iso` is additionally recorded as `ps3_iso_path`. Ports
    /// `prepare_installed_game_without_ui`'s PS3 branches
    /// (`archive_preparation.py:1135-1229`).
    fn finalize_ps3_base<'a>(
        &self,
        id: u64,
        job: &'a InstallJob,
        record: &mut InstalledGame,
    ) -> Result<Option<&'a Path>, LibraryError> {
        let archive = job.primary_archive.as_path();
        let title = job.detail.name.as_str();

        if !should_extract(
            &job.detail.platform_slug,
            &job.detail.platform_name,
            archive,
        ) {
            if is_appimage(archive) {
                make_executable(archive);
            }
            record.archive_path = path_string(archive);
            if lowercase_suffix(archive).as_deref() == Some("iso") {
                record.ps3_iso_path = path_string(archive);
            }
            return Ok(None);
        }

        let staging = extraction_dir(archive);
        let mut progress = |processed, total| self.on_install_progress(id, processed, total);
        extract_archive(archive, &staging, &mut progress)?;
        // The PS3 branch does not pick a launch file, so this is the only
        // check that an archive of nothing but empty directories cannot
        // pass for an install.
        if !contains_regular_file(&staging) {
            let _ = fs::remove_dir_all(&staging);
            return Err(LibraryError::NoLaunchFile);
        }

        if let Some(iso) = specials::ps3::iso_only_file(&staging) {
            let destination = archive
                .parent()
                .unwrap_or(Path::new(""))
                .join(iso.file_name().unwrap_or_default());
            if destination != iso {
                if destination.exists() {
                    fs::remove_file(&destination)?;
                }
                move_file(&iso, &destination)?;
            }
            record.extracted_path = path_string(&destination);
            record.extracted_dir = String::new();
            record.ps3_iso_path = path_string(&destination);
            let _ = fs::remove_dir_all(&staging);
            return Ok(Some(archive));
        }

        let roots = self
            .ps3_roots(&job.detail.platform_name, title)
            .map_err(LibraryError::Extract)?;
        let outcome = specials::ps3::route(&staging, &roots, title, &|iso, dest| {
            extract_iso_with_system_7z(iso, dest)
        })
        .map_err(LibraryError::Extract)?;

        record.ps3_game_id = outcome.game_id;
        record.ps3_trophy_paths = outcome.trophy_paths_json;
        record.extracted_path = outcome.extracted_path;
        record.extracted_dir = outcome.extracted_dir;
        Ok(Some(archive))
    }

    /// Finalizes a PlayStation 4 base install: the generic extract-and-pick
    /// path, but `eboot.bin` under a title-id root wins over whatever the
    /// generic ranking would have chosen, and the title id detected from the
    /// resulting layout is recorded. Ports the PS4 hooks in
    /// `select_extracted_launch_file` (`archive_preparation.py:990`) and
    /// `prepare_installed_game_without_ui` (`archive_preparation.py:1177`).
    fn finalize_ps4_base<'a>(
        &self,
        id: u64,
        job: &'a InstallJob,
        record: &mut InstalledGame,
    ) -> Result<Option<&'a Path>, LibraryError> {
        let archive = job.primary_archive.as_path();
        let (dest, launch) = self.finalize_eboot_base(id, job, record)?;
        record.ps4_game_id = specials::ps4::detect_title_id(&dest, &launch, archive);
        Ok(Some(archive))
    }

    /// A PS5 base install: the same extract-and-rank as PS4, with no title
    /// id. `ps4_game_id` stays blank on purpose — [`content_mode`] has no
    /// PS5 arm, so a PS5 row never enters update/DLC content mode and
    /// nothing would read the id.
    fn finalize_ps5_base<'a>(
        &self,
        id: u64,
        job: &'a InstallJob,
        record: &mut InstalledGame,
    ) -> Result<Option<&'a Path>, LibraryError> {
        self.finalize_eboot_base(id, job, record)?;
        Ok(Some(job.primary_archive.as_path()))
    }

    /// The body PS4 and PS5 base installs share: extract the archive, pick
    /// the launch file with the `eboot.bin`-first ranking (falling back to
    /// the generic one), mark it executable and fill `record`'s
    /// `extracted_path`/`extracted_dir`. Returns `(extraction dir, launch
    /// file)` for the PS4 caller's title-id detection. On no launch file the
    /// extraction is removed and `NoLaunchFile` is returned.
    fn finalize_eboot_base(
        &self,
        id: u64,
        job: &InstallJob,
        record: &mut InstalledGame,
    ) -> Result<(PathBuf, PathBuf), LibraryError> {
        let archive = job.primary_archive.as_path();
        let dest = extraction_dir(archive);
        let mut progress = |processed, total| self.on_install_progress(id, processed, total);
        extract_archive(archive, &dest, &mut progress)?;

        let pool = regular_files_under(&dest);
        let launch = specials::ps4::select_ps4_launch_file(&dest, &pool)
            .or_else(|| select_launch_file(&dest, &archive_stem(archive)));
        let Some(launch) = launch else {
            let _ = fs::remove_dir_all(&dest);
            return Err(LibraryError::NoLaunchFile);
        };

        make_executable(&launch);
        record.extracted_path = path_string(&launch);
        record.extracted_dir = path_string(&dest);
        Ok((dest, launch))
    }

    /// The RPCS3 VFS roots a PS3 install for `platform` routes into.
    ///
    /// `Err` carries the verbatim message the drawer row shows when no
    /// `dev_hdd0` can be resolved at all — neither from a configured
    /// emulator's `vfs.yml` nor from the library's own `.vfs` fallback.
    fn ps3_roots(&self, platform: &str, title: &str) -> Result<Ps3Roots, String> {
        let config = Config::load(&self.config_path).map_err(|_| no_dev_hdd0_message(title))?;
        ps3_roots_from_config(&config, &self.profiles, platform, title)
    }

    /// Names the just-installed PS3 game in RPCS3's `games.yml`, so the
    /// emulator lists it without a rescan. Silent when RPCS3 is not
    /// configured, or when its data root / `dev_hdd0` cannot be resolved:
    /// this never fails an install (`install_mixin.py:512-525`).
    fn write_games_yml(&self, record: &InstalledGame) {
        let Ok(roots) = self.ps3_roots(&record.platform, &record.title) else {
            return;
        };
        let Some(data_root) = roots.data_root.as_deref() else {
            return;
        };
        update_games_yml(
            data_root,
            &record.ps3_game_id,
            &roots.dev_hdd0,
            roots.games_root.as_deref(),
        );
    }

    /// The blocking half of finalizing an emulator: extraction into the
    /// install directory, supplemental merges, executable selection, the
    /// config entry, and archive cleanup. Ports the emulator half of the
    /// reference's post-download install path (`install_mixin.py:690-780`,
    /// `autoconfig.py:19-87`); nothing here writes to the SQLite registry.
    /// A primary AppImage is the executable; an update removes the AppImage
    /// the entry pointed at before (`superseded_appimage`).
    fn finalize_emulator(
        &self,
        id: u64,
        job: &EmulatorJob,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        // Unreachable: the download task fills `resolved` in before it can
        // succeed, and only a successful download reaches finalize.
        let Some(paths) = job.resolved.as_ref() else {
            return Err(LibraryError::Extract(
                "the emulator download plan was lost".to_string(),
            ));
        };
        let install_dir = paths.install_dir.as_path();
        let archive = paths.archive.as_path();
        if job.target == JobTarget::SteamRuntime {
            let mut progress = |processed, total| self.on_install_progress(id, processed, total);
            let placed =
                crate::backup::steam_runtime::place_runtime(archive, &job.library, &mut progress);
            let _ = fs::remove_dir_all(install_dir);
            if !placed? {
                append_warning(warning, "A Steam Linux Runtime was already in place");
            }
            return Ok(());
        }
        if job.target == JobTarget::ServerFile {
            return self.finalize_server_file(id, archive, warning);
        }
        if job.target == JobTarget::UmuLauncher {
            check_umu_digest(archive, &paths.resolved)?;
        }
        let mut progress = |processed, total| self.on_install_progress(id, processed, total);
        // Archives that have been superseded by their extracted contents.
        // Anything left out of this list stays on disk: an AppImage IS the
        // install, and a failure before this point must keep every archive so
        // a retry skips the finished downloads (doc 03 invariant 5).
        let mut extracted_archives: Vec<&Path> = Vec::new();
        // Canonical only when the tree already exists — on a fresh install
        // there is nothing to protect yet, and no earlier run could have
        // left a user data link behind for `merge_tree_into` to find.
        let protected_root = fs::canonicalize(job.library.join(SAVES_DIR)).ok();

        if should_extract("", EMULATOR_PLATFORM, archive) {
            let staging = install_dir.join(EXTRACT_TMP_DIR);
            extract_archive(archive, &staging, &mut progress)?;
            let merged = merge_tree_into(&staging, install_dir, protected_root.as_deref());
            let _ = fs::remove_dir_all(&staging);
            merged?;
            extracted_archives.push(archive);
        }

        for (index, supplemental) in paths.supplementals.iter().enumerate() {
            if !supplemental.is_file() {
                continue;
            }
            // A supplemental that is not an archive (an AppImage, a firmware
            // blob) is already where it belongs: a sibling of the primary.
            if !should_extract("", EMULATOR_PLATFORM, supplemental) {
                continue;
            }
            // Numbered by position in the downloaded list, which is a
            // scratch name only — the file names themselves carry the
            // reference's spec index, assigned when the plan was built.
            let staging = install_dir.join(format!(".supp-tmp-{}", index + 1));
            extract_archive(supplemental, &staging, &mut progress)?;
            let merged = merge_tree_into(&staging, install_dir, protected_root.as_deref());
            let _ = fs::remove_dir_all(&staging);
            merged?;
            extracted_archives.push(supplemental);
        }

        if job.target != JobTarget::Emulator {
            if job.target == JobTarget::UmuLauncher {
                let Some(umu_run) = umu::find_umu_run(install_dir) else {
                    return Err(LibraryError::Extract(NO_UMU_RUN.to_string()));
                };
                make_executable(&umu_run);
                self.write_umu_launcher_record(&umu_run, &paths.resolved.release_tag)?;
            } else {
                let Some(proton_dir) = compat::find_proton_dir(install_dir) else {
                    return Err(LibraryError::Extract(NO_PROTON_ENTRY_POINT.to_string()));
                };
                self.write_compat_tool_entry(job, &proton_dir, &paths.resolved.release_tag)?;
            }

            // Only after a successful config write, matching the game path.
            for path in extracted_archives {
                if !delete_with_retry(path) {
                    append_warning(
                        warning,
                        &format!("could not delete archive: {}", path.display()),
                    );
                }
            }

            // Bound to a `let` first so the read lock is released before the
            // hook runs — never invoked under a lock.
            let hook = self.compat_tools_hook.read().unwrap().clone();
            if let Some(hook) = hook {
                hook();
            }
            return Ok(());
        }

        // The entry's executable BEFORE this install, matched by exact name
        // like `write_emulator_entry`. An update deletes it below once the new
        // entry is saved, if it is the AppImage this install replaced.
        let previous_path = Config::load(&self.config_path).ok().and_then(|config| {
            config
                .emulators
                .iter()
                .find(|existing| existing.name == job.entry_name)
                .map(|existing| existing.path.clone())
        });

        // A primary AppImage IS the new install. Scanning the directory would
        // rank it against the AppImage it replaces — both carry the title
        // token, so the casefolded-path tie-break can pick the OLD one
        // (`…-2609-…` sorts before `…-2612-…`).
        // A build from the RomM server may have been zipped without Unix
        // permissions (on Windows, say): its emulator's own executable names
        // get their executable bit back before the pick, which only counts an
        // extensionless file that has one.
        if job.server_build() {
            if let Some(profile) = self.profiles.iter().find(|p| p.name == job.profile_name) {
                mark_profile_executables(install_dir, profile);
            }
        }
        let manual = job.local.as_ref().and_then(|local| local.manual.as_ref());
        let selected = if let Some(manual) = manual {
            // An archived manual emulator names its own program.
            Some(drive_install::manual_program(
                install_dir,
                &manual.program,
                &job.entry_name,
            )?)
        } else if !should_extract("", EMULATOR_PLATFORM, archive)
            && is_appimage(archive)
            && archive.is_file()
        {
            Some(archive.to_path_buf())
        } else if job.server_build() {
            // Only this host's binaries: a build may carry a stray `.exe`.
            emu_install::select_package_executable(
                &job.profile_name,
                install_dir,
                archive,
                cfg!(windows),
            )
        } else {
            emu_install::select_executable(&job.profile_name, install_dir, archive)
        };
        // A build for another processor (a Raspberry Pi zip on a PC) would
        // only fail at launch with the kernel's "Exec format error": refuse
        // it here, and say why.
        let Some(exe) = selected else {
            let other_machine = if job.server_build() {
                emu_install::package_executable_for_another_machine(
                    &job.profile_name,
                    install_dir,
                    archive,
                    cfg!(windows),
                )
            } else {
                None
            };
            return Err(match other_machine {
                Some((path, target)) => wrong_machine_error(job, &path, &target),
                None => LibraryError::Extract(NO_EMULATOR_EXECUTABLE.to_string()),
            });
        };
        if let Some(target) = binary_target::host_mismatch(&exe) {
            return Err(wrong_machine_error(job, &exe, &target));
        }
        make_executable(&exe);

        // Links go in BEFORE the config entry and autoconfig run — a save
        // writer reads through the link and must see the moved directory,
        // not the fresh extracted one it would otherwise overwrite.
        //
        // At the emulator's DATA root (`user_data_root`): beside the
        // EXECUTABLE for every emulator but the PCSX2 AppImage, which reads
        // `<exe dir>/PCSX2` and nothing else. Never the install root — every
        // reader derives its directory from the executable, and
        // `select_executable` legally picks a nested binary.
        // A server build's source id is not a catalog one: its profile is
        // found by the name its file gave.
        let job_profile = catalog::find_profile(&self.profiles, &job.source_id).or_else(|| {
            self.profiles
                .iter()
                .find(|p| job.server_build() && p.name == job.profile_name)
        });
        // An archived manual emulator is matched the way a hand-added one is.
        let job_profile = job_profile.or_else(|| {
            manual.and_then(|_| {
                profile_for_entry(&job.entry_name, &path_string(&exe), &self.profiles)
            })
        });
        if let Some(profile) = job_profile {
            if !profile.user_data.is_empty() {
                let root = user_data_root(profile, &exe);
                if let Err(e) = std::fs::create_dir_all(&root) {
                    append_warning(warning, &format!("user data links: {e}"));
                } else if let Err(e) = ensure_user_data_links(
                    &root,
                    &saves_dir(&job.library, &job.profile_name),
                    &profile.user_data,
                ) {
                    append_warning(warning, &format!("user data links: {e}"));
                }
            }
        }

        let fresh = self.write_emulator_entry(job, &paths.resolved, &exe)?;
        self.sync_autoconfig(&job.entry_name, fresh, warning);

        // Only after a successful config write, matching the game path.
        for path in extracted_archives {
            if !delete_with_retry(path) {
                append_warning(
                    warning,
                    &format!("could not delete archive: {}", path.display()),
                );
            }
        }

        // Only after the new entry is saved: a failure before this point
        // keeps the old AppImage launchable.
        if let Some(old) = previous_path
            .as_deref()
            .and_then(|path| superseded_appimage(path, install_dir, &exe))
        {
            if !delete_with_retry(&old) {
                append_warning(
                    warning,
                    &format!("could not delete the replaced AppImage: {}", old.display()),
                );
            }
        }

        // Bound to a `let` first so the read lock is released before the
        // hook runs — never invoked under a lock.
        let hook = self.emulator_installed_hook.read().unwrap().clone();
        if let Some(hook) = hook {
            hook(EmulatorInstalled {
                name: job.entry_name.clone(),
                fresh,
                compat_tool: false,
                server_source: job.server_build().then(|| job.source_id.clone()),
            });
        }
        Ok(())
    }

    /// A plain file from the Emulators platform: unpacked beside itself
    /// ([`extraction_dir`]) when it is an archive GRID knows, the archive
    /// then deleted; else kept as served (an AppImage made executable).
    /// Nothing is registered.
    fn finalize_server_file(
        &self,
        id: u64,
        archive: &Path,
        warning: &mut String,
    ) -> Result<(), LibraryError> {
        if should_extract("", EMULATOR_PLATFORM, archive) {
            let dest = extraction_dir(archive);
            let mut progress = |processed, total| self.on_install_progress(id, processed, total);
            if let Err(e) = extract_archive(archive, &dest, &mut progress) {
                let _ = fs::remove_dir_all(&dest);
                return Err(e);
            }
            if !delete_with_retry(archive) {
                append_warning(
                    warning,
                    &format!("could not delete archive: {}", archive.display()),
                );
            }
        } else if is_appimage(archive) {
            make_executable(archive);
        }
        Ok(())
    }

    /// Registers the emulator a finalized Emulators-platform package carries
    /// (`_auto_configure_installed_emulator`, grid-launcher.py:3622-3664):
    /// picks this host's executable ([`emu_install::select_package_executable`]),
    /// plans the entry ([`server_emulator::plan_server_emulator`]: bundled
    /// profile or ROM-title fallback, `(server)` suffix on a name clash),
    /// links the profile's `user_data` into `saves/<Profile>` at the data
    /// root, writes the entry, runs [`autoconfig::sync_new_emulator`] and
    /// fires the emulator-installed hook — the catalog finalize's order.
    ///
    /// Never fails the install: the package is on disk and its row is
    /// written. A missing executable or a config error appends one line to
    /// the finalize warning instead, naming paths and emulators only.
    fn register_server_emulator(
        &self,
        record: &InstalledGame,
        archive: &Path,
        warning: &mut String,
    ) {
        let package_dir = (!record.extracted_dir.trim().is_empty())
            .then(|| PathBuf::from(record.extracted_dir.trim()));
        let scan_dir = package_dir.clone().unwrap_or_default();
        let Some(exe) = emu_install::select_package_executable(
            &record.title,
            &scan_dir,
            archive,
            cfg!(windows),
        ) else {
            append_warning(warning, NO_SERVER_EMULATOR_EXECUTABLE);
            return;
        };
        make_executable(&exe);

        let mut config = match Config::load(&self.config_path) {
            Ok(config) => config,
            Err(e) => {
                append_warning(warning, &format!("emulator registration: {e}"));
                return;
            }
        };
        let plan = server_emulator::plan_server_emulator(
            &record.title,
            &exe,
            package_dir.as_deref(),
            &config.emulators,
            &self.profiles,
        );

        // Links before the entry and autoconfig, as in the catalog finalize:
        // a writer must write THROUGH the link into saves/.
        if let Some(profile) = plan.profile.filter(|p| !p.user_data.is_empty()) {
            match self.library_root() {
                Ok(library) => {
                    let root = user_data_root(profile, &exe);
                    let linked = fs::create_dir_all(&root)
                        .map_err(|e| e.to_string())
                        .and_then(|()| {
                            ensure_user_data_links(
                                &root,
                                &saves_dir(&library, &profile.name),
                                &profile.user_data,
                            )
                            .map_err(|e| e.to_string())
                        });
                    if let Err(e) = linked {
                        append_warning(warning, &format!("user data links: {e}"));
                    }
                }
                Err(e) => append_warning(warning, &format!("user data links: {e}")),
            }
        }

        let fresh = server_emulator::write_server_emulator_entry(&mut config, &plan, &exe);
        if let Err(e) = config.save(&self.config_path) {
            append_warning(warning, &format!("emulator registration: {e}"));
            return;
        }
        self.sync_autoconfig(&plan.name, fresh, warning);

        // Same lock discipline as the catalog finalize's hook call.
        let hook = self.emulator_installed_hook.read().unwrap().clone();
        if let Some(hook) = hook {
            hook(EmulatorInstalled {
                name: plan.name,
                fresh,
                compat_tool: false,
                server_source: None,
            });
        }
    }

    /// D1 call site A: runs [`autoconfig::sync_new_emulator`] for the entry
    /// the install just wrote, before the archive cleanup.
    ///
    /// `fresh_install` is [`Self::write_emulator_entry`]'s answer: `true`
    /// when this install CREATED the entry, `false` for an update or a
    /// reinstall — the renderer seed runs only on the former. A fresh
    /// install also assigns the entry's platform defaults
    /// ([`autoconfig::assign_install_defaults`]), or, with no platform list
    /// known yet, queues the entry for `list_platforms` to assign later.
    ///
    /// Autoconfig NEVER fails an install. A config error, or any writer that
    /// reached nothing, appends ONE line to the finalize warning — exactly
    /// like a failed archive delete — and the install still reports
    /// `Completed`. No credential can appear in that line: the report names
    /// emulators and writers only.
    fn sync_autoconfig(&self, entry_name: &str, fresh_install: bool, warning: &mut String) {
        let library_path = Config::load(&self.config_path)
            .map(|config| config.library_path)
            .unwrap_or_default();
        let platforms = self.known_platforms();
        let platform_slugs = self.platform_slugs();
        let platform_labels = self.platform_labels();
        let ctx = autoconfig::SyncContext {
            config_path: &self.config_path,
            platforms: &platforms,
            platform_slugs: &platform_slugs,
            platform_labels: &platform_labels,
            ps3_library_path: autoconfig::ps3_library_path(&library_path),
            ra: self.ra_credentials(),
            profiles: &self.profiles,
            fresh_install,
        };
        match autoconfig::sync_new_emulator(entry_name, &ctx) {
            Ok(report) if !report.warnings.is_empty() => append_warning(
                warning,
                &format!("emulator autoconfig: {}", report.warnings.join("; ")),
            ),
            Ok(_) => {}
            Err(e) => append_warning(warning, &format!("emulator autoconfig: {e}")),
        }
        if !fresh_install {
            return;
        }
        if platforms.is_empty() {
            let mut pending = self.pending_defaults.lock().unwrap();
            if !pending.iter().any(|name| name == entry_name) {
                pending.push(entry_name.to_string());
            }
            return;
        }
        if let Err(e) = autoconfig::assign_install_defaults(&[entry_name.to_string()], &ctx) {
            append_warning(warning, &format!("emulator defaults: {e}"));
        }
    }

    /// Writes (or replaces) `job`'s emulator entry in the config file.
    /// Returns whether this was a FRESH install: `true` when no
    /// `[[emulators]]` entry with this name existed before the write.
    ///
    /// An existing entry with the same name is replaced AT ITS INDEX, so the
    /// user's ordering survives a reinstall; the match is exact, mirroring
    /// the `save_emulator` command's replace rule.
    fn write_emulator_entry(
        &self,
        job: &EmulatorJob,
        resolved: &ResolvedDownload,
        exe: &Path,
    ) -> Result<bool, LibraryError> {
        let mut config = Config::load(&self.config_path)?;
        let position = config
            .emulators
            .iter()
            .position(|existing| existing.name == job.entry_name);
        // An update starts from the EXISTING entry, so everything the user
        // owns — their edited `args`, and the cloud-save fields
        // `autoconfig::entry` and the save panel fill in — survives it.
        // Only the fields the install itself decides are overwritten.
        let mut entry = match position {
            Some(index) => config.emulators[index].clone(),
            None => EmulatorEntry {
                args: job.profile_args.clone(),
                ..Default::default()
            },
        };
        entry.name = job.entry_name.clone();
        entry.path = path_string(exe);
        entry.source_id = job.source_id.clone();
        entry.source_provider = resolved.provider.clone();
        entry.source_owner = resolved.owner.clone();
        entry.source_repo = resolved.repo.clone();
        // The CONFIGURED tag, not the resolved one — a `latest` pin is
        // recorded as `latest` so the entry keeps meaning "track the
        // newest release" (emulator_ui_mixin.py:1168-1175). The resolved
        // tag is recorded beside it, as the version actually on disk.
        entry.source_release_tag = job.configured_tag.clone();
        entry.source_installed_tag = resolved.release_tag.clone();
        // An archived manual emulator from a backup drive is a manual entry
        // again: it has no update source.
        if job
            .local
            .as_ref()
            .is_some_and(|local| local.manual.is_some())
        {
            entry.source_id.clear();
            entry.source_provider.clear();
            entry.source_owner.clear();
            entry.source_repo.clear();
            entry.source_release_tag.clear();
            entry.source_installed_tag.clear();
        }
        let fresh = match position {
            Some(index) => {
                config.emulators[index] = entry;
                false
            }
            None => {
                config.emulators.push(entry);
                true
            }
        };
        config.save(&self.config_path)?;
        Ok(fresh)
    }

    /// Writes (or replaces) `job`'s [`CompatToolInstall`] config record.
    ///
    /// An existing record for the same `source_id` is replaced AT ITS INDEX
    /// — the compat-tool counterpart of [`Self::write_emulator_entry`]'s
    /// by-name replace rule, matched by `source_id` instead because a
    /// compat tool's `name` is not guaranteed unique the way an emulator
    /// entry's is.
    ///
    /// `release_tag` is the RESOLVED tag the forge actually downloaded
    /// (`ResolvedDownload::release_tag`), NOT `job.configured_tag`: a
    /// `latest`-pinned compat tool must record which concrete release is on
    /// disk, unlike an ordinary emulator entry's `source_release_tag` (which
    /// deliberately keeps recording the pin itself, so it keeps tracking the
    /// newest release on a later reinstall).
    fn write_compat_tool_entry(
        &self,
        job: &EmulatorJob,
        proton_dir: &Path,
        release_tag: &str,
    ) -> Result<(), LibraryError> {
        let mut config = Config::load(&self.config_path)?;
        let entry = CompatToolInstall {
            name: job.profile_name.clone(),
            path: path_string(proton_dir),
            source_id: job.source_id.clone(),
            release_tag: release_tag.to_string(),
        };
        match config
            .compat_tool_installs
            .iter()
            .position(|existing| existing.source_id == entry.source_id)
        {
            Some(index) => config.compat_tool_installs[index] = entry,
            None => config.compat_tool_installs.push(entry),
        }
        config.save(&self.config_path)?;
        Ok(())
    }

    /// Records the managed umu-launcher: `umu_run` and the RESOLVED
    /// release tag, replacing any earlier record.
    fn write_umu_launcher_record(
        &self,
        umu_run: &Path,
        release_tag: &str,
    ) -> Result<(), LibraryError> {
        let mut config = Config::load(&self.config_path)?;
        config.umu_launcher = Some(UmuLauncherInstall {
            path: path_string(umu_run),
            release_tag: release_tag.to_string(),
        });
        config.save(&self.config_path)?;
        Ok(())
    }

    /// Records download progress. `true` when the job no longer fits in the
    /// library folder ([`space::JobSpace::on_download`]) and must stop.
    fn on_download_progress(&self, id: u64, downloaded: u64, total: u64, speed: f64) -> bool {
        let stop = self
            .job_space(id)
            .is_some_and(|space| space.on_download(downloaded, total));
        self.queue
            .lock()
            .unwrap()
            .set_progress(id, downloaded, total, speed);
        self.notify_throttled(DOWNLOAD_NOTIFY_INTERVAL);
        stop
    }

    pub(crate) fn on_install_progress(&self, id: u64, processed: u64, total: u64) {
        if let Some(space) = self.job_space(id) {
            space.on_finalize(processed);
        }
        self.queue
            .lock()
            .unwrap()
            .set_install_progress(id, processed, total);
        self.notify_throttled(INSTALL_NOTIFY_INTERVAL);
    }

    /// Notifies only when at least `min_gap` has passed since the last
    /// notification, so a fast download cannot flood the UI.
    fn notify_throttled(&self, min_gap: Duration) {
        let due = {
            let mut last = self.last_emit.lock().unwrap();
            let due = last.elapsed() >= min_gap;
            if due {
                *last = Instant::now();
            }
            due
        };
        if due {
            self.emit();
        }
    }

    /// Notifies unconditionally — used for every status transition.
    fn notify_now(&self) {
        *self.last_emit.lock().unwrap() = Instant::now();
        self.emit();
    }

    /// Hands the snapshot to the listener with NO lock held: the callback is
    /// arbitrary UI code and must never be able to block a state change.
    fn emit(&self) {
        let listener = self.notify.read().unwrap().clone();
        let Some(listener) = listener else {
            return;
        };
        let snapshot = self.snapshot();
        listener(snapshot);
    }
}

// --- emulator download ------------------------------------------------------

/// Resolves `job` against its forge and downloads the primary asset plus
/// every supplemental, recording the resulting paths on `job` for finalize.
///
/// Ports `InstallDownloadWorker.run`'s resolve-then-download order
/// (`workers.py:57-138`): the release lookups happen here, inside the
/// download task, so a resolution failure ends up on the drawer row.
async fn download_emulator(
    job: &mut EmulatorJob,
    cancel: &AtomicBool,
    on_progress: &mut (dyn FnMut(u64, u64, f64) + Send),
) -> Result<(), LibraryError> {
    if let Some(build) = job.romm.clone() {
        return download_server_build(job, &build, cancel, on_progress).await;
    }
    let forge = job.forge.clone();
    let primary = forge
        .resolve(&job.raw_source, &job.profile_name)
        .await
        .map_err(|e| LibraryError::Extract(e.0))?;
    // A cancel that arrived while the forge was being queried must not turn
    // into a download.
    if cancel.load(Ordering::Relaxed) {
        return Err(LibraryError::Cancelled);
    }

    let supplementals = resolve_supplementals(&forge, job).await?;

    // An ordinary emulator's install directory is named from the PROFILE
    // alone (v1 library layout: no release tag in the directory name under
    // `<library>/emulators`). A compat tool is unaffected — it lives under
    // `compat::managed_root`, entirely outside the library's games/emulators/
    // saves split — so it keeps the CONFIGURED-tag-qualified name
    // (`_archive_name_override` with no asset suffix applied, then its stem;
    // emulator_ui_mixin.py:1186-1190 + install_mixin.py:1444). Either way,
    // the asset-suffix rewrite below renames only the file INSIDE that
    // already-fixed directory.
    // `job.library` already IS the managed compat-tools root for a compat
    // job ([`InstallService::install_compat_tool`]), so only the directory
    // FUNCTION differs — never an extra path segment on top.
    // The managed umu-launcher has one fixed directory: every Proton launch
    // shares the one copy, and a reinstall replaces it in place.
    let install_dir = match job.target {
        JobTarget::CompatTool => {
            let dir_name =
                emu_install::archive_file_name(&job.profile_name, &job.configured_tag, "");
            emu_install::compat_tool_install_dir(&job.library, &file_stem_of(&dir_name))
        }
        JobTarget::UmuLauncher => umu::install_dir(&job.library),
        JobTarget::SteamRuntime => crate::backup::steam_runtime::download_dir(&job.library),
        JobTarget::Emulator | JobTarget::ServerFile => {
            emu_install::emulator_install_dir(&job.library, &job.entry_name)
        }
    };

    let archive_name =
        emu_install::archive_file_name(&job.profile_name, &job.configured_tag, &primary.asset_name);
    let archive = install_dir.join(safe_file_name(&archive_name, &primary.asset_name)?);

    // A primary that is not an archive (an AppImage) IS the install: it stays
    // at this path, and an update of the same source reuses this directory and
    // this file name. Left in place it would make `download_targets` skip the
    // download whenever the new asset happens to have the same length, so the
    // old binary would silently be recorded under the new tag. Unlinking first
    // also keeps a RUNNING AppImage on its old inode while the new bytes are
    // written beside it. An extractable primary is left alone: finalize deletes
    // it after extraction, so a leftover one means the previous run failed and
    // skipping it is the retry shortcut of doc 03 invariant 5.
    if !should_extract("", EMULATOR_PLATFORM, &archive) {
        let _ = fs::remove_file(&archive);
    }

    // Every destination name is validated before ANY request goes out, so a
    // hostile asset name cannot write a byte anywhere.
    let mut supplemental_paths = Vec::new();
    for (index, supplemental) in &supplementals {
        let name = emu_install::supplemental_file_name(&archive, *index, &supplemental.asset_name);
        supplemental_paths.push(install_dir.join(safe_file_name(&name, &supplemental.asset_name)?));
    }

    let mut targets = vec![FileTarget {
        url_path: primary.download_url.clone(),
        query: Vec::new(),
        dest: archive.clone(),
        expected_size: primary.size,
    }];
    let mut github_headers = vec![(
        primary.download_url.clone(),
        needs_github_headers(&primary.provider),
    )];

    for ((_, supplemental), dest) in supplementals.iter().zip(&supplemental_paths) {
        targets.push(FileTarget {
            url_path: supplemental.download_url.clone(),
            query: Vec::new(),
            dest: dest.clone(),
            expected_size: supplemental.size,
        });
        github_headers.push((
            supplemental.download_url.clone(),
            needs_github_headers(&supplemental.provider),
        ));
    }

    job.resolved = Some(ResolvedPaths {
        install_dir,
        archive,
        supplementals: supplemental_paths,
        resolved: primary,
    });

    let provider = ForgeProvider::new(&forge, github_headers);
    download_targets(&provider, &targets, cancel, on_progress).await
}

/// Downloads one build from the RomM server's Emulators platform: just that
/// file (`file_ids`), into `emulators/<entry name>/` under its own name, and
/// records it for finalize as a resolved download from provider `romm`.
async fn download_server_build(
    job: &mut EmulatorJob,
    build: &RommBuild,
    cancel: &AtomicBool,
    on_progress: &mut (dyn FnMut(u64, u64, f64) + Send),
) -> Result<(), LibraryError> {
    let install_dir = if job.target == JobTarget::ServerFile {
        server_file_dir(&job.library, &build.folder)
    } else {
        emu_install::emulator_install_dir(&job.library, &job.entry_name)
    };
    let archive = install_dir.join(safe_file_name(&build.file_name, &build.file_name)?);
    // As for a forge AppImage: a kept file must not be reused by size.
    if !should_extract("", EMULATOR_PLATFORM, &archive) {
        let _ = fs::remove_file(&archive);
    }
    let url_path = format!(
        "/api/roms/{}/content/{}",
        build.rom_id,
        encode_file_segment(&build.file_name)
    );
    job.resolved = Some(ResolvedPaths {
        install_dir,
        archive: archive.clone(),
        supplementals: Vec::new(),
        resolved: ResolvedDownload {
            provider: "romm".to_string(),
            owner: String::new(),
            repo: build.folder.clone(),
            release_tag: build.version.clone(),
            asset_name: build.file_name.clone(),
            download_url: url_path.clone(),
            size: 0,
            digest: String::new(),
        },
    });
    let targets = vec![FileTarget {
        url_path,
        query: vec![("file_ids".to_string(), build.file_id.to_string())],
        dest: archive,
        expected_size: 0,
    }];
    download_targets(&RommProvider(&build.client), &targets, cancel, on_progress).await
}

/// The download step of an install from a backup drive: copies the job's
/// targets off the drive on the blocking pool ([`drive_copy::copy_targets`]).
async fn copy_from_drive(
    drive: &DriveSource,
    job: &InstallJob,
    cancel: Arc<AtomicBool>,
    hook: Option<drive_install::DriveCopyHook>,
    on_progress: impl FnMut(u64, u64, f64) + Send + 'static,
) -> Result<(), LibraryError> {
    let files = drive.copy_files(&job.file_ids, &job.targets)?;
    drive_install::copy_off_drive(&drive.mount, &drive.label, files, cancel, hook, on_progress)
        .await
}

/// The install error for a build whose program cannot run on this computer.
/// A server build points at its file name's tag, which is what was wrong.
fn wrong_machine_error(job: &EmulatorJob, exe: &Path, target: &BinaryTarget) -> LibraryError {
    LibraryError::WrongMachine {
        message: wrong_machine_message(job, exe, target),
        built_for: binary_target::target_label(target),
    }
}

fn wrong_machine_message(job: &EmulatorJob, exe: &Path, target: &BinaryTarget) -> String {
    let why = binary_target::mismatch_message(exe, target);
    match &job.romm {
        Some(build) => format!(
            "This {} build can't run on this computer: {why} Check the (arch-…) tag of \"{}\" on your server.",
            job.profile_name, build.file_name
        ),
        None => format!(
            "This {} build can't run on this computer: {why}",
            job.profile_name
        ),
    }
}

/// Sets the executable bit (unix) on every file under `dir` whose name is
/// one of `profile`'s executable names (`match_tokens`, exact or glob). A
/// no-op on Windows, and for anything that is already executable.
fn mark_profile_executables(dir: &Path, profile: &EmulatorProfile) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(read) = fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                mark_profile_executables(&path, profile);
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let named = profile.match_tokens.iter().any(|token| {
                crate::launch::profiles::token_matches_executable(&token.to_lowercase(), &name)
            });
            if !named {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                let mut perms = meta.permissions();
                if perms.mode() & 0o111 == 0 {
                    perms.set_mode(perms.mode() | 0o755);
                    let _ = fs::set_permissions(&path, perms);
                }
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (dir, profile);
    }
}

/// The entry name a server build registers under: the one an entry with the
/// same `source_id` already has (an update), else the profile's own name if
/// free, else `<Name> (server)`.
pub fn server_entry_name(config: &Config, profile_name: &str, source_id: &str) -> String {
    if let Some(existing) = config.emulators.iter().find(|e| e.source_id == source_id) {
        return existing.name.clone();
    }
    let taken = config
        .emulators
        .iter()
        .any(|e| e.name.trim().eq_ignore_ascii_case(profile_name.trim()));
    if taken {
        format!("{profile_name}{}", server_emulator::SERVER_SUFFIX)
    } else {
        profile_name.to_string()
    }
}

/// The managed umu-launcher's checksum check, before anything is
/// extracted: the archive must match the release API's SHA-256 `digest`. A
/// mismatch (or an unreadable archive) deletes the archive, so a Retry
/// downloads it again instead of reusing it by size. A release with no
/// digest is accepted with a warning.
fn check_umu_digest(archive: &Path, resolved: &ResolvedDownload) -> Result<(), LibraryError> {
    match verify_sha256_digest(archive, &resolved.digest) {
        Ok(DigestOutcome::Verified) => Ok(()),
        Ok(DigestOutcome::Unavailable) => {
            tracing::warn!(
                release = %resolved.release_tag,
                asset = %resolved.asset_name,
                "umu-launcher release has no SHA-256 digest; installing it unchecked"
            );
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_file(archive);
            Err(error)
        }
    }
}

/// Resolves every `supplemental_downloads` entry of `job`'s RAW source,
/// paired with its 1-based index (`_download_supplemental_archives`,
/// workers.py:124-138).
///
/// The reference numbers the entries BEFORE skipping the unusable ones, so
/// a skipped spec still consumes its index and the file names of the
/// supplementals after it do not shift. A spec that resolves to no download
/// URL is skipped; a spec that fails to resolve fails the whole install.
async fn resolve_supplementals(
    forge: &ForgeClient,
    job: &EmulatorJob,
) -> Result<Vec<(usize, ResolvedDownload)>, LibraryError> {
    let Some(Value::Array(specs)) = job.raw_source.get("supplemental_downloads") else {
        return Ok(Vec::new());
    };
    let mut resolved = Vec::new();
    for (index, spec) in specs.iter().enumerate() {
        if !spec.is_object() {
            continue;
        }
        let supplemental = forge
            .resolve(spec, &job.profile_name)
            .await
            .map_err(|e| LibraryError::Extract(e.0))?;
        if supplemental.download_url.trim().is_empty() {
            continue;
        }
        resolved.push((index + 1, supplemental));
    }
    Ok(resolved)
}

/// `name`'s file stem, or the whole name when it has none.
fn file_stem_of(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string())
}

/// Returns `name` when it is a single, ordinary file name, and an error
/// naming the offending asset otherwise.
///
/// The naming helpers copy a release asset's own name into the result (whole
/// for an AppImage, its suffix otherwise), and that name is remote data: it
/// comes from a release payload served by whatever host a `gitea` or
/// `direct` source's `base_url`/`page_url` points at. Joining `../../x` onto
/// the install directory would write outside the library, so it is rejected
/// here, in the wiring, before the path is built.
///
/// The reference gets this for free — `Path.with_name`/`with_suffix` raise
/// `ValueError` on a name containing a separator (workers.py:147-163) — so
/// failing the job is also the reference's behavior. Both separators are
/// rejected on every platform: a config written on one OS is read on the
/// other.
fn safe_file_name<'a>(name: &'a str, asset_name: &str) -> Result<&'a str, LibraryError> {
    let is_plain_component = !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && Path::new(name).file_name().is_some_and(|only| only == name);
    if is_plain_component {
        return Ok(name);
    }
    Err(LibraryError::Extract(format!(
        "Refusing to install release asset '{asset_name}': it does not name a plain file."
    )))
}

// --- uninstall ---------------------------------------------------------------

/// What kind of thing one uninstall step removes. The variant decides both
/// how the removal is done and the verbatim message a failure produces
/// (`install_cleanup.py:19-91`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RemovalLabel {
    /// A plain file — an archive, or a PS3 ISO.
    File,
    /// A PS3 trophy directory, which the reference names separately.
    TrophyDir,
    /// Any other directory: an extraction directory, a native game's home
    /// directory, a multi-file game's directory.
    Folder,
}

impl RemovalLabel {
    fn message(self, path: &Path, error: &str) -> String {
        let what = match self {
            RemovalLabel::File => "Could not remove file",
            RemovalLabel::TrophyDir => "Could not remove PS3 trophy directory",
            RemovalLabel::Folder => "Could not remove folder",
        };
        format!("{what}: {}\n{error}", path.display())
    }
}

/// One thing an uninstall removes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Removal {
    pub(crate) path: PathBuf,
    pub(crate) label: RemovalLabel,
}

/// A path an uninstall left on disk because [`RemovalGuard`] refused it.
/// The frontend names each one, with its reason, after the uninstall.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SkippedRemoval {
    pub path: String,
    /// Why the guard refused it, in words for the user
    /// ([`RefusalReason::text`]).
    pub reason: String,
}

/// What an uninstall did beyond removing the files and the row.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct UninstallReport {
    /// Paths the record named that the guard kept on disk.
    pub skipped: Vec<SkippedRemoval>,
}

/// The removal plan for one record ([`uninstall_steps`]): what goes, and
/// what the guard keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct UninstallPlan {
    pub(crate) steps: Vec<Removal>,
    pub(crate) skipped: Vec<SkippedRemoval>,
}

/// One line per skipped path, appended to an uninstall error so the
/// skipped paths are not lost when the uninstall fails.
fn skipped_lines(skipped: &[SkippedRemoval]) -> Vec<String> {
    skipped
        .iter()
        .map(|skip| format!("Left on disk: {} ({})", skip.path, skip.reason))
        .collect()
}

/// One row of [`InstallService::start_fresh_plan`]: the row, its guarded
/// removal steps inside the old root, and the recorded paths outside it
/// that Start fresh leaves on disk.
struct StartFreshEntry {
    row: InstalledGame,
    inside: Vec<Removal>,
    outside: Vec<PathBuf>,
    skipped: Vec<SkippedRemoval>,
}

/// Runs every removal in order, CONTINUING past a failure, and returns one
/// message line per failure (D11).
///
/// The remover is injected so the aggregation itself is testable without a
/// filesystem that can be made to fail on demand.
pub(crate) fn run_removals(
    steps: &[Removal],
    remove: &mut dyn FnMut(&Removal) -> Result<(), String>,
) -> Vec<String> {
    let mut failures = Vec::new();
    for step in steps {
        if let Err(error) = remove(step) {
            failures.push(step.label.message(&step.path, &error));
        }
    }
    failures
}

/// The production remover: a file is unlinked, a directory is removed whole.
pub(crate) fn apply_removal(step: &Removal) -> Result<(), String> {
    match step.label {
        RemovalLabel::File => fs::remove_file(&step.path).map_err(|e| e.to_string()),
        RemovalLabel::TrophyDir | RemovalLabel::Folder => {
            remove_dir_tree(&step.path).map_err(|e| e.to_string())
        }
    }
}

/// The ordered removal plan for `record`, branching by platform exactly as
/// `remove_game_files` does (`install_cleanup.py:7-91`).
///
/// Every step's path is checked to exist in the expected shape here rather
/// than at removal time: the reference skips a missing or wrong-shaped path
/// silently, and nothing else is touching these paths between the two
/// points. The reference's early `return`s become "stop adding steps": a
/// native game whose home directory exists never falls through to the
/// candidate extraction directories, and neither does a multi-file game.
///
/// Two safety rules the reference lacks (G9). Both only ever drop a step:
/// - when `rom_file_name` does not end in one plain component
///   ([`paths::is_plain_component`]), no candidate is built from it, so a
///   name like `..` can never turn into the library root or a platform dir;
/// - every step passes [`RemovalGuard`], which refuses the filesystem root,
///   `home`, the library root and its ancestors, the library's own top-level
///   directories, platform directories, and ancestors of `native_game_dir`.
///   `other_roots` (the current root and every former root, Q2) get the
///   same protection as `library`. An existing path the guard refuses goes
///   into the plan's `skipped` list with its reason, so the user is told
///   (a missing path stays silent).
fn uninstall_steps(
    record: &InstalledGame,
    library: &Path,
    other_roots: &[PathBuf],
    home: Option<&Path>,
) -> UninstallPlan {
    let guard = RemovalGuard::new(record, library, other_roots, home);
    let mut steps = Vec::new();
    let mut skipped: Vec<SkippedRemoval> = Vec::new();
    let mut push = |path: &Path, label: RemovalLabel| {
        let shape_ok = match label {
            RemovalLabel::File => path.is_file(),
            RemovalLabel::TrophyDir | RemovalLabel::Folder => path.is_dir(),
        };
        if !shape_ok {
            return;
        }
        match guard.refusal(path) {
            None => steps.push(Removal {
                path: path.to_path_buf(),
                label,
            }),
            Some(reason) => {
                let path = path_string(path);
                if !skipped.iter().any(|skip| skip.path == path) {
                    skipped.push(SkippedRemoval {
                        path,
                        reason: reason.text().to_string(),
                    });
                }
            }
        }
    };

    let name = archive_name(&record.rom_file_name, &record.title, &record.platform);
    let archives = if paths::is_plain_component(&name) {
        candidate_archives(
            library,
            &record.platform,
            &record.archive_path,
            &name,
            &record.native_game_dir,
        )
    } else if record.archive_path.trim().is_empty() {
        Vec::new()
    } else {
        vec![paths::expand_home(&record.archive_path)]
    };
    let extracted =
        candidate_extracted_dirs(&archives, &record.extracted_dir, &record.native_game_dir);

    if is_ps3_platform(&record.platform) {
        let iso = record.ps3_iso_path.trim();
        if !iso.is_empty() {
            push(Path::new(iso), RemovalLabel::File);
        }
        for trophy in parse_trophy_paths(&record.ps3_trophy_paths) {
            push(&trophy, RemovalLabel::TrophyDir);
        }
        for dir in &extracted {
            push(dir, RemovalLabel::Folder);
        }
        return UninstallPlan { steps, skipped };
    }

    if record.is_native() {
        let game_dir = record.native_game_dir.trim();
        if !game_dir.is_empty() && Path::new(game_dir).is_dir() {
            push(Path::new(game_dir), RemovalLabel::Folder);
            return UninstallPlan { steps, skipped };
        }
        for dir in &extracted {
            push(dir, RemovalLabel::Folder);
        }
        return UninstallPlan { steps, skipped };
    }

    let multi_file = record.multi_file_game_dir.trim();
    if !multi_file.is_empty() && Path::new(multi_file).is_dir() {
        push(Path::new(multi_file), RemovalLabel::Folder);
        return UninstallPlan { steps, skipped };
    }

    for archive in &archives {
        push(archive, RemovalLabel::File);
    }
    for dir in &extracted {
        push(dir, RemovalLabel::Folder);
    }
    UninstallPlan { steps, skipped }
}

/// The deny-list every uninstall step passes (G9): directories no game's
/// uninstall may ever remove, whatever its record says.
///
/// Pure: it never touches the filesystem or the environment. Paths are
/// compared lexically ([`removal_key`]): a leading `~` component becomes
/// `home`, `.` is dropped, `..` pops a component, and a trailing separator
/// is ignored. On Windows every component is also case-folded with
/// trailing dots and spaces removed (NTFS ignores case and Win32 drops
/// those characters), and a `\\?\` disk or UNC prefix compares equal to
/// its plain form. Elsewhere components compare exactly.
///
/// A path is refused when it:
/// - holds a `..` component, or is not absolute once `~` is expanded;
/// - is a filesystem root (a drive or share root on Windows);
/// - is `home` or an ancestor of it;
/// - is the library root or an ancestor of it;
/// - is `<library>/games`, `<library>/emulators`, `<library>/Emulators` or
///   `<library>/saves`;
/// - is a platform dir: any direct child of `<library>/games`, or the
///   record's legacy `<library>/<platform>`;
/// - is a strict ancestor of the record's `native_game_dir`.
///
/// Every rule that names the library root applies to each root in
/// `other_roots` too: the current root when `library` is an old one, and
/// every former root (`Config::former_library_paths`, Q2). A library folder
/// the user moved away from keeps its protection, so a stale or edited row
/// can never take a whole old library with it. It is a list, not one
/// "former root", so several library folders can be protected at once.
///
/// It is a deny-list on purpose. "Inside the library" would be wrong: PS3
/// routed dirs live under `dev_hdd0`, and a native row may live anywhere.
pub(crate) struct RemovalGuard {
    home: Option<PathBuf>,
    /// `home`: refused, and so is every ancestor.
    home_with_ancestors: Vec<Vec<String>>,
    /// Each library root: refused, and so is every ancestor.
    roots_with_ancestors: Vec<Vec<String>>,
    /// Each root's top-level folders (`games`, `emulators`, `saves`):
    /// refused only as themselves.
    library_dirs: Vec<Vec<String>>,
    /// The record's platform dirs: refused only as themselves.
    platform_dirs: Vec<Vec<String>>,
    /// Every direct child is refused (a platform dir under `games`).
    parents_of_protected: Vec<Vec<String>>,
    /// Every strict ancestor is refused; the path itself is not.
    ancestors_only: Vec<Vec<String>>,
}

/// Why [`RemovalGuard`] refused a path. [`Self::text`] is the reason the
/// user sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefusalReason {
    ParentDir,
    NotAbsolute,
    FilesystemRoot,
    Home,
    LibraryRoot,
    LibraryFolder,
    PlatformFolder,
    HoldsGameFolder,
}

impl RefusalReason {
    pub(crate) fn text(self) -> &'static str {
        match self {
            RefusalReason::ParentDir => "\"..\" in the path",
            RefusalReason::NotAbsolute => "not an absolute path",
            RefusalReason::FilesystemRoot => "a drive or filesystem root",
            RefusalReason::Home => "the home folder or a folder that holds it",
            RefusalReason::LibraryRoot => "a library folder or a folder that holds one",
            RefusalReason::LibraryFolder => "a top-level folder of the library",
            RefusalReason::PlatformFolder => "a platform folder",
            RefusalReason::HoldsGameFolder => "a folder that holds the game's install folder",
        }
    }
}

impl RemovalGuard {
    pub(crate) fn new(
        record: &InstalledGame,
        library: &Path,
        other_roots: &[PathBuf],
        home: Option<&Path>,
    ) -> Self {
        let key = |path: &Path| removal_key(path, home);
        let home_with_ancestors: Vec<Vec<String>> = home.and_then(key).into_iter().collect();
        let mut roots_with_ancestors = Vec::new();
        let mut library_dirs = Vec::new();
        let mut platform_dirs = Vec::new();
        let mut parents_of_protected = Vec::new();
        let roots = std::iter::once(library).chain(other_roots.iter().map(PathBuf::as_path));
        for root in roots {
            let games = root.join(paths::GAMES_DIR);
            roots_with_ancestors.extend(key(root));
            library_dirs.extend(
                [
                    games.clone(),
                    paths::emulators_dir(root),
                    paths::legacy_emulators_dir(root),
                    root.join(paths::SAVES_DIR),
                ]
                .iter()
                .filter_map(|path| key(path)),
            );
            platform_dirs.extend(
                [
                    platform_dir(root, &record.platform),
                    paths::legacy_platform_dir(root, &record.platform),
                ]
                .iter()
                .filter_map(|path| key(path)),
            );
            parents_of_protected.extend(key(&games));
        }
        let native = record.native_game_dir.trim();
        let ancestors_only = if native.is_empty() {
            Vec::new()
        } else {
            key(Path::new(native)).into_iter().collect()
        };
        RemovalGuard {
            home: home.map(Path::to_path_buf),
            home_with_ancestors,
            roots_with_ancestors,
            library_dirs,
            platform_dirs,
            parents_of_protected,
            ancestors_only,
        }
    }

    /// True when `path` must not be removed.
    #[cfg(test)]
    pub(crate) fn refuses(&self, path: &Path) -> bool {
        self.refusal(path).is_some()
    }

    /// Why `path` must not be removed, or `None` when it may be. When
    /// several rules match, the first in this order wins: `..`, not
    /// absolute, a root, home, a library root, a top-level library folder,
    /// a platform folder, an ancestor of the native game dir.
    pub(crate) fn refusal(&self, path: &Path) -> Option<RefusalReason> {
        if path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return Some(RefusalReason::ParentDir);
        }
        let Some(key) = removal_key(path, self.home.as_deref()) else {
            return Some(RefusalReason::NotAbsolute);
        };
        // The first slot is the prefix; nothing after it means a root.
        if key.len() < 2 {
            return Some(RefusalReason::FilesystemRoot);
        }
        let is_or_holds = |protected: &Vec<String>| protected.starts_with(&key);
        if self.home_with_ancestors.iter().any(is_or_holds) {
            return Some(RefusalReason::Home);
        }
        if self.roots_with_ancestors.iter().any(is_or_holds) {
            return Some(RefusalReason::LibraryRoot);
        }
        if self.library_dirs.contains(&key) {
            return Some(RefusalReason::LibraryFolder);
        }
        if self.platform_dirs.contains(&key)
            || self
                .parents_of_protected
                .iter()
                .any(|parent| key.len() == parent.len() + 1 && key.starts_with(parent))
        {
            return Some(RefusalReason::PlatformFolder);
        }
        if self
            .ancestors_only
            .iter()
            .any(|protected| protected.len() > key.len() && protected.starts_with(&key))
        {
            return Some(RefusalReason::HoldsGameFolder);
        }
        None
    }
}

/// [`RemovalGuard`]'s comparable form of `path`: the prefix (empty off
/// Windows) followed by one entry per normal component, after `~`
/// expansion and lexical normalization. `None` when the path is not
/// absolute: a relative path resolves against whatever the working
/// directory is, so the guard refuses it outright.
pub(crate) fn removal_key(path: &Path, home: Option<&Path>) -> Option<Vec<String>> {
    use std::path::Component;

    let expanded;
    let path = match path.components().next() {
        Some(Component::Normal(first)) if first == "~" => {
            let rest: PathBuf = path.components().skip(1).collect();
            expanded = home?.join(rest);
            expanded.as_path()
        }
        _ => path,
    };

    let mut prefix = None;
    let mut rooted = false;
    let mut names: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix_component) => {
                prefix = Some(prefix_key(prefix_component.kind()));
            }
            Component::RootDir => rooted = true,
            Component::CurDir => {}
            Component::ParentDir => {
                if names.pop().is_none() && !rooted {
                    return None;
                }
            }
            Component::Normal(name) => names.extend(component_key(name)),
        }
    }
    // Windows needs both a drive (or share) and a root: `\x` and `C:x`
    // both depend on process state.
    let absolute = rooted && (prefix.is_some() || !cfg!(windows));
    if !absolute {
        return None;
    }
    let mut key = Vec::with_capacity(names.len() + 1);
    key.push(prefix.unwrap_or_default());
    key.extend(names);
    Some(key)
}

/// One normal component as [`removal_key`] compares it. On Windows it is
/// lower-cased with trailing dots and spaces removed, and a component made
/// only of those names its parent, so it yields nothing.
fn component_key(name: &std::ffi::OsStr) -> Option<String> {
    let text = name.to_string_lossy();
    if cfg!(windows) {
        let trimmed = text.trim_end_matches(['.', ' ']);
        (!trimmed.is_empty()).then(|| trimmed.to_lowercase())
    } else {
        Some(text.into_owned())
    }
}

/// A Windows path prefix as [`removal_key`] compares it: the verbatim
/// (`\\?\`) and plain forms of a disk or share are the same key, and case
/// is folded. Prefixes only exist on Windows.
fn prefix_key(prefix: std::path::Prefix<'_>) -> String {
    use std::path::Prefix;
    match prefix {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
            format!("{}:", char::from(drive).to_ascii_lowercase())
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
            r"\\{}\{}",
            server.to_string_lossy(),
            share.to_string_lossy()
        )
        .to_lowercase(),
        Prefix::Verbatim(name) => format!(r"\\?\{}", name.to_string_lossy()).to_lowercase(),
        Prefix::DeviceNS(name) => format!(r"\\.\{}", name.to_string_lossy()).to_lowercase(),
    }
}

/// The trophy directories a record's `ps3_trophy_paths` JSON names. Lenient:
/// anything that is not a JSON array of strings yields no paths, matching
/// the reference's `except (ValueError, TypeError): trophy_paths = []`.
fn parse_trophy_paths(raw: &str) -> Vec<PathBuf> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    serde_json::from_str::<Vec<String>>(raw)
        .map(|paths| paths.into_iter().map(PathBuf::from).collect())
        .unwrap_or_default()
}

// --- PS3 VFS roots -----------------------------------------------------------

/// The message a PS3 install fails with when no `dev_hdd0` can be resolved.
fn no_dev_hdd0_message(title: &str) -> String {
    format!("No PS3 VFS dev_hdd0 path configured for {title}")
}

/// [`InstallService::ps3_roots`]'s pure core: resolves the RPCS3 VFS roots
/// from an already-loaded config.
///
/// The `dev_hdd0` and `games` roots come from the default PS3 emulator's
/// `vfs.yml` when there is one, and from `<library>/PlayStation 3/.vfs/...`
/// when there is not — so a PS3 game installs into a usable layout before
/// RPCS3 is ever configured. The data root (D4) is only ever the configured
/// emulator's: with no entry there is nowhere to write `games.yml`.
fn ps3_roots_from_config(
    config: &Config,
    profiles: &[EmulatorProfile],
    platform: &str,
    title: &str,
) -> Result<Ps3Roots, String> {
    let ps3_library = autoconfig::ps3_library_path(&config.library_path);
    let name = default_emulator_name_for_platform(
        &config.emulators,
        &config.default_emulators,
        platform,
        profiles,
        &installed_core_resolver,
    );
    let entry = emulator_entry_by_name(&config.emulators, &name);
    let path = entry.map(|e| e.path.as_str()).unwrap_or("");
    let args = entry
        .map(|e| split_template(&e.args).unwrap_or_default())
        .unwrap_or_default();

    let dev_hdd0 = ps3_vfs_dev_hdd0_path(path, &args, &ps3_library)
        .ok_or_else(|| no_dev_hdd0_message(title))?;
    Ok(Ps3Roots {
        dev_hdd0,
        games_root: ps3_vfs_games_path(path, &args, &ps3_library),
        data_root: entry.and_then(|e| rpcs3_data_root(&e.path)),
    })
}

// --- record + filesystem helpers --------------------------------------------

/// `archive`'s file stem, or an empty string when it has none. The stem is
/// what launch-file ranking scores a candidate's name against.
fn archive_stem(archive: &Path) -> String {
    archive
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `path`'s extension, lowercased, without the leading dot.
fn lowercase_suffix(path: &Path) -> Option<String> {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
}

/// Whether `root` holds at least one regular file, at any depth. Symlinked
/// directories are not descended into, so the walk can never leave the tree.
fn contains_regular_file(root: &Path) -> bool {
    let Ok(entries) = fs::read_dir(root) else {
        return false;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_file() {
            return true;
        }
        if file_type.is_dir() && contains_regular_file(&entry.path()) {
            return true;
        }
    }
    false
}

/// Every regular file under `root`, at any depth, in filesystem order.
/// Symlinked directories are not descended into.
fn regular_files_under(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_regular_files(root, &mut files);
    files
}

fn collect_regular_files(root: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_file() {
            into.push(entry.path());
        } else if file_type.is_dir() {
            collect_regular_files(&entry.path(), into);
        }
    }
}

/// Moves `from` to `to`, falling back to copy-then-delete when the two are
/// on different filesystems (a rename cannot cross a mount point).
fn move_file(from: &Path, to: &Path) -> Result<(), LibraryError> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(from, to)?;
            let _ = fs::remove_file(from);
            Ok(())
        }
    }
}

/// The folder a `game.json` `launch` section's paths are relative to: the
/// extracted tree (`<home>/game`) when there is one, else the game's own
/// home directory (a payload installed as a bare file).
fn sidecar_game_folder(record: &InstalledGame, game_dir: &Path) -> PathBuf {
    match record.extracted_dir.trim() {
        "" => game_dir.to_path_buf(),
        extracted => PathBuf::from(extracted),
    }
}

/// [`specials::native::apply_sidecar_launch`] for a finalize: a pinned
/// script gets its execute bit (an archive carries no Unix mode), and an
/// invalid section becomes one finalize warning line.
fn apply_sidecar_launch_to(
    record: &mut InstalledGame,
    game_folder: &Path,
    parsed: Option<&specials::native::GameJson>,
    warning: &mut String,
) -> specials::native::SidecarOutcome {
    let outcome = specials::native::apply_sidecar_launch(record, game_folder, parsed);
    if outcome == specials::native::SidecarOutcome::Pinned {
        make_executable(Path::new(&record.native_executable_path));
    }
    let line = outcome.warning();
    if !line.is_empty() {
        append_warning(warning, &line);
    }
    outcome
}

/// The largest `game.json` the launch pickup reads. A metadata sidecar is
/// a few hundred bytes; anything this size is not one.
const MAX_SIDECAR_BYTES: usize = 1024 * 1024;

/// Appends `line` to `warning`, keeping any warning already there.
/// The bytes of every regular file under `folder`; links are not followed.
fn folder_bytes(folder: &Path) -> u64 {
    let mut total: u64 = 0;
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.path().symlink_metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

fn append_warning(warning: &mut String, line: &str) {
    if !warning.is_empty() {
        warning.push('\n');
    }
    warning.push_str(line);
}

/// Merges every entry of `src` into `dest`: directories are created (and
/// recursed into when they already exist), files overwrite their
/// counterparts, and anything in `dest` the tree does not carry is left
/// alone — the merge semantics of doc 03 / `_merge_tree`
/// (`archive_preparation.py:258-267`).
///
/// Entries are MOVED rather than copied. `src` is always a staging directory
/// inside `dest` that is deleted immediately afterwards, so a rename cannot
/// cross a filesystem boundary and the result is identical to a copy with
/// half the writes.
///
/// A symlink already at `dest` is normally REPLACED like any other entry —
/// an archive itself may ship one (a `.so.1 -> .so.1.2` a tar unpacks), and
/// an update repointing it must win, exactly as a dangling link loses to
/// the real file the new archive now provides. The one carve-out is
/// `protected_root`: a `dest` link whose target canonicalizes to somewhere
/// inside it is left alone, and the archive's own copy of that path is
/// discarded instead — this is what keeps a user data link (Task 5, which
/// always points inside `<library>/saves`) from being overwritten by a
/// reinstall's bundled defaults. `None` protects nothing (every call site
/// outside the emulator install/update path). A dangling link never
/// canonicalizes, so it is never protected regardless of `protected_root`.
fn merge_tree_into(
    src: &Path,
    dest: &Path,
    protected_root: Option<&Path>,
) -> Result<(), LibraryError> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        // `file_type` does not follow symlinks, so a symlink is moved as
        // itself rather than being descended into.
        let from_is_dir = entry.file_type()?.is_dir();

        if is_protected_link(&to, protected_root) {
            if from_is_dir {
                fs::remove_dir_all(&from)?;
            } else {
                fs::remove_file(&from)?;
            }
            continue;
        }

        if from_is_dir && to.is_dir() {
            merge_tree_into(&from, &to, protected_root)?;
            // Now empty; a failure to remove the husk is not worth failing
            // the install for, and the whole staging tree is deleted next.
            let _ = fs::remove_dir(&from);
            continue;
        }
        if to.is_dir() {
            remove_dir_tree(&to)?;
        } else if to.exists() {
            fs::remove_file(&to)?;
        }
        fs::rename(&from, &to)?;
    }
    Ok(())
}

/// [`merge_tree_into`]'s carve-out check: whether `to` is a symlink whose
/// target canonicalizes to somewhere inside `protected_root` (itself
/// already canonical). `protected_root` being `None`, `to` not being a
/// link, or `to` being a dangling link (canonicalize fails) all answer
/// `false`.
fn is_protected_link(to: &Path, protected_root: Option<&Path>) -> bool {
    let Some(root) = protected_root else {
        return false;
    };
    if !user_data_links::is_link(to) {
        return false;
    }
    fs::canonicalize(to).is_ok_and(|target| target.starts_with(root))
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A registry record carrying every metadata field from `detail`. The path
/// fields are left empty for the finalize branch to fill in.
fn new_record(detail: &RomDetail, rom_file_name: &str) -> InstalledGame {
    InstalledGame {
        title: detail.name.clone(),
        platform: detail.platform_name.clone(),
        platform_slug: detail.platform_slug.clone(),
        rom_id: Some(detail.id),
        rom_file_name: rom_file_name.to_string(),
        description: detail.description.clone(),
        rating: detail.rating.clone(),
        genres: detail.genres.clone(),
        regions: detail.regions.clone(),
        languages: detail.languages.clone(),
        tags: detail.tags.clone(),
        revision: detail.revision.clone(),
        companies: detail.companies.clone(),
        first_release_date: detail.first_release_date.clone(),
        filesize_bytes: detail.filesize_bytes,
        server_updated_at: detail.server_updated_at.clone(),
        installed_at: unix_now(),
        cover_small_path: detail.cover_small_path.clone(),
        cover_large_path: detail.cover_large_path.clone(),
        screenshot_urls: detail.screenshot_urls.join("\n"),
        fanart_urls: detail.fanart_urls.join("\n"),
        ..Default::default()
    }
}

fn is_appimage(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("appimage"))
}

/// The AppImage an emulator install replaced: the entry's PREVIOUS
/// executable, when it is a regular AppImage file (not a link, not a
/// directory) sitting directly inside `install_dir` and is not `new_exe`.
/// `None` for anything else — a blank or missing path, a file outside the
/// install directory or nested below it, a non-AppImage, the file this
/// install just wrote (by file identity on Unix, so a hard link to it
/// counts), or any case where `new_exe` cannot be read. Only this one file is ever deleted after an update;
/// user data, links and every other file stay.
fn superseded_appimage(previous_path: &str, install_dir: &Path, new_exe: &Path) -> Option<PathBuf> {
    let trimmed = previous_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let previous = crate::library::paths::expand_home(trimmed);
    if !is_appimage(&previous) {
        return None;
    }
    let previous_meta = fs::symlink_metadata(&previous).ok()?;
    if !previous_meta.file_type().is_file() {
        return None;
    }
    let previous_dir = fs::canonicalize(previous.parent()?).ok()?;
    if previous_dir != fs::canonicalize(install_dir).ok()? {
        return None;
    }
    // An unreadable new file means "same file" cannot be ruled out: keep
    // the previous one.
    let new_meta = fs::metadata(new_exe).ok()?;
    (!is_same_file(&previous, &previous_meta, new_exe, &new_meta)).then_some(previous)
}

/// Whether `a` and `b` are one file. On Unix this is file identity
/// (device and inode), so a hard link under another name counts as the
/// same file; elsewhere the canonical paths are compared, and a path that
/// cannot be canonicalized counts as the same file.
#[cfg(unix)]
fn is_same_file(_a: &Path, a_meta: &fs::Metadata, _b: &Path, b_meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a_meta.dev() == b_meta.dev() && a_meta.ino() == b_meta.ino()
}

#[cfg(not(unix))]
fn is_same_file(a: &Path, _a_meta: &fs::Metadata, b: &Path, _b_meta: &fs::Metadata) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => true,
    }
}

/// Deletes `path`, retrying every [`ARCHIVE_DELETE_PAUSE`] for up to
/// [`ARCHIVE_DELETE_ATTEMPTS`] attempts. Returns whether the file is gone.
/// Blocking — only ever called from the finalize task's blocking half.
fn delete_with_retry(path: &Path) -> bool {
    for attempt in 0..ARCHIVE_DELETE_ATTEMPTS {
        match fs::remove_file(path) {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => {}
        }
        if attempt + 1 < ARCHIVE_DELETE_ATTEMPTS {
            std::thread::sleep(ARCHIVE_DELETE_PAUSE);
        }
    }
    false
}

/// Removes a directory tree. A read-only directory inside the tree makes the
/// first attempt fail with `PermissionDenied`; that case chmods everything in
/// the tree writable once and retries.
fn remove_dir_tree(dir: &Path) -> Result<(), LibraryError> {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            make_tree_writable(dir);
            fs::remove_dir_all(dir).map_err(LibraryError::Io)
        }
        Err(e) => Err(LibraryError::Io(e)),
    }
}

/// Adds owner write (and, for directories, traverse) permission to every
/// entry under `dir`, `dir` itself included. Symlinks are skipped so the
/// walk can never change permissions outside the tree. Best effort: an entry
/// that cannot be changed is left as it is and the retry reports it.
#[cfg(unix)]
fn make_tree_writable(dir: &Path) {
    add_mode(dir, 0o700);
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            make_tree_writable(&path);
        } else {
            add_mode(&path, 0o600);
        }
    }
}

#[cfg(unix)]
fn add_mode(path: &Path, extra: u32) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let mode = meta.permissions().mode();
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode | extra));
    }
}

#[cfg(not(unix))]
fn make_tree_writable(_dir: &Path) {}

/// A store job's (or an installer archive's) finalize sink: progress and
/// phase go to its row; `cancel` is the entry's finalize flag.
struct ServiceSink<'a> {
    service: &'a InstallService,
    id: u64,
    cancel: Option<&'a AtomicBool>,
}

impl StoreProgressSink for ServiceSink<'_> {
    fn progress(&mut self, done: u64, total: u64) {
        self.service.on_install_progress(self.id, done, total);
    }

    fn phase(&mut self, phase: JobPhase) {
        self.service.on_install_phase(self.id, phase);
    }

    fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
    }
}

/// Whether a backup row can run again with no RomM session: a game copied
/// from this computer, or an emulator from GRID's catalog or a manual one.
/// A download, a server-hosted emulator build and firmware need RomM.
fn retries_without_romm(item: &backup_job::BackupItem) -> bool {
    use crate::backup::plan::EmulatorSource;
    match item {
        backup_job::BackupItem::Game(game) => game.local,
        backup_job::BackupItem::Emulator(emulator) => {
            !matches!(emulator.pick.source, EmulatorSource::Server { .. })
        }
        backup_job::BackupItem::Firmware(_) => false,
        backup_job::BackupItem::Store(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::Credential;
    use secrecy::SecretString;

    fn client() -> Arc<RommClient> {
        Arc::new(
            RommClient::new(
                "http://localhost:1",
                Credential::Token(SecretString::from("FAKE-TEST-TOKEN-not-real")),
            )
            .unwrap(),
        )
    }

    fn rom_file(id: i64, file_name: &str, top_level: bool) -> RomFile {
        RomFile {
            id,
            file_name: file_name.to_string(),
            file_size_bytes: 10,
            is_top_level: top_level,
            last_modified: String::new(),
            category: String::new(),
            md5_hash: String::new(),
            sha1_hash: String::new(),
        }
    }

    fn detail(files: Vec<RomFile>) -> RomDetail {
        RomDetail {
            id: 42,
            name: "Chrono Trigger".to_string(),
            platform_id: 7,
            platform_name: "SNES".to_string(),
            platform_slug: "snes".to_string(),
            fs_name: "chrono.zip".to_string(),
            description: String::new(),
            regions: String::new(),
            languages: String::new(),
            tags: String::new(),
            revision: String::new(),
            rating: String::new(),
            genres: String::new(),
            companies: String::new(),
            first_release_date: String::new(),
            franchises: String::new(),
            game_modes: String::new(),
            player_count: String::new(),
            filesize_bytes: 999,
            server_updated_at: String::new(),
            files,
            cover_small_path: String::new(),
            cover_large_path: String::new(),
            screenshot_urls: Vec::new(),
            fanart_urls: Vec::new(),
            youtube_video_id: String::new(),
            video_path: String::new(),
            is_identified: false,
            related: Vec::new(),
            achievement_count: 0,
            logo_url: String::new(),
        }
    }

    // --- encode_file_segment ------------------------------------------------

    #[test]
    fn encodes_everything_but_the_unreserved_set() {
        assert_eq!(encode_file_segment("game.zip"), "game.zip");
        assert_eq!(encode_file_segment("A-b_c.~d"), "A-b_c.~d");
        assert_eq!(encode_file_segment("my game.zip"), "my%20game.zip");
        assert_eq!(
            encode_file_segment("a/b?c#d&e.zip"),
            "a%2Fb%3Fc%23d%26e.zip"
        );
        assert_eq!(encode_file_segment("naïve.zip"), "na%C3%AFve.zip");
    }

    // --- plan_install --------------------------------------------------------

    #[test]
    fn plan_rejects_a_game_with_no_downloadable_file() {
        let detail = detail(vec![
            rom_file(1, "game.json", true),
            rom_file(2, "nested/rom.bin", true),
            rom_file(3, "inner.bin", false),
        ]);
        let Err(err) = plan_install(&detail, Path::new("/library"), GameSource::Server(client()))
        else {
            panic!("expected an error");
        };
        assert!(
            matches!(&err, LibraryError::Extract(msg) if msg == NO_DOWNLOADABLE_FILE),
            "unexpected error: {err}"
        );
    }

    /// RomM stores some single-file games inside a per-game folder
    /// (`roms/wiiu/<Title (igdb-7346)>/<Title>.wua`). The ROM's `fs_name` is
    /// then the FOLDER name, with no extension; only the file entry carries
    /// the real name. The archive must be named from the file, so it keeps
    /// its extension and matches the `rom_file_name` the record stores.
    #[test]
    fn plan_single_file_in_a_folder_rom_is_named_from_the_file_not_the_folder() {
        let mut detail = detail(vec![rom_file(
            4401,
            "The Legend of Zelda - Breath of the Wild (USA) (DLC) (v208).wua",
            true,
        )]);
        detail.fs_name = "The Legend of Zelda - Breath of the Wild (igdb-7346)".to_string();
        detail.platform_name = "Wii U".to_string();
        let job =
            plan_install(&detail, Path::new("/library"), GameSource::Server(client())).unwrap();

        assert_eq!(
            job.primary_archive,
            PathBuf::from(
                "/library/games/Wii U/The Legend of Zelda - Breath of the Wild (USA) (DLC) (v208).wua"
            )
        );
        assert_eq!(job.targets[0].dest, job.primary_archive);
    }

    #[test]
    fn plan_single_file_targets_the_platform_dir_archive() {
        let detail = detail(vec![rom_file(11, "chrono.zip", true)]);
        let job =
            plan_install(&detail, Path::new("/library"), GameSource::Server(client())).unwrap();

        assert_eq!(job.rom_id, 42);
        assert!(job.multi_file_game_dir.is_none());
        assert_eq!(job.launch_entry, "chrono.zip");
        assert_eq!(
            job.primary_archive,
            PathBuf::from("/library/games/SNES/chrono.zip")
        );
        assert_eq!(job.targets.len(), 1);
        assert_eq!(job.targets[0].url_path, "/api/roms/42/content/chrono.zip");
        assert_eq!(
            job.targets[0].query,
            vec![("file_ids".to_string(), "11".to_string())]
        );
        assert_eq!(job.targets[0].dest, job.primary_archive);
        assert_eq!(job.targets[0].expected_size, 10);
    }

    #[test]
    fn plan_single_file_falls_back_to_the_game_size() {
        let mut detail = detail(vec![rom_file(11, "chrono.zip", true)]);
        detail.files[0].file_size_bytes = 0;
        let job =
            plan_install(&detail, Path::new("/library"), GameSource::Server(client())).unwrap();
        assert_eq!(job.targets[0].expected_size, 999);
    }

    #[test]
    fn plan_multi_file_uses_a_game_dir_and_prefers_the_m3u() {
        let detail = detail(vec![
            rom_file(21, "disc1.bin", true),
            rom_file(22, "Game.M3U", true),
            rom_file(23, "game.json", true),
        ]);
        let job =
            plan_install(&detail, Path::new("/library"), GameSource::Server(client())).unwrap();

        let game_dir = PathBuf::from("/library/games/SNES/Chrono Trigger");
        assert_eq!(job.multi_file_game_dir, Some(game_dir.clone()));
        assert_eq!(job.launch_entry, "Game.M3U");
        assert_eq!(job.primary_archive, game_dir.join("Game.M3U"));
        assert_eq!(job.targets.len(), 2);
        assert_eq!(job.targets[0].dest, game_dir.join("disc1.bin"));
        assert_eq!(job.targets[1].dest, game_dir.join("Game.M3U"));
        assert_eq!(job.targets[1].url_path, "/api/roms/42/content/Game.M3U");
    }

    #[test]
    fn plan_multi_file_without_an_m3u_launches_the_first_candidate() {
        let detail = detail(vec![
            rom_file(21, "disc1.bin", true),
            rom_file(22, "disc2.bin", true),
        ]);
        let job =
            plan_install(&detail, Path::new("/library"), GameSource::Server(client())).unwrap();
        assert_eq!(job.launch_entry, "disc1.bin");
    }

    // --- plan_install: PS5 ------------------------------------------------------

    fn ps5_detail(files: Vec<RomFile>) -> RomDetail {
        let mut detail = detail(files);
        detail.name = "Astro Bot".to_string();
        detail.platform_name = "PlayStation 5".to_string();
        detail
    }

    #[test]
    fn plan_rejects_a_ps5_pkg_before_any_download() {
        for name in ["Astro Bot.pkg", "ASTRO BOT.PKG"] {
            let Err(err) = plan_install(
                &ps5_detail(vec![rom_file(1, name, true)]),
                Path::new("/library"),
                GameSource::Server(client()),
            ) else {
                panic!("a PS5 {name} must be rejected");
            };
            assert_eq!(
                err.to_string(),
                "KytyPS5 needs a .zar archive, or a .zip/.7z that contains eboot.bin. .pkg files and folder games are not supported."
            );
        }
    }

    #[test]
    fn plan_rejects_a_ps5_folder_game() {
        let Err(err) = plan_install(
            &ps5_detail(vec![
                rom_file(1, "eboot.bin", true),
                rom_file(2, "libSceFios2.prx", true),
            ]),
            Path::new("/library"),
            GameSource::Server(client()),
        ) else {
            panic!("a bare PS5 folder must be rejected");
        };
        assert_eq!(err.to_string(), KYTY_UNSUPPORTED_GAME);
    }

    #[test]
    fn plan_accepts_a_single_ps5_zar_and_routes_it_as_downloaded() {
        // The metadata sidecar is not a download candidate, so it does not
        // turn a .zar game into a "folder".
        let job = plan_install(
            &ps5_detail(vec![
                rom_file(1, "Astro Bot.zar", true),
                rom_file(2, "game.json", true),
            ]),
            Path::new("/library"),
            GameSource::Server(client()),
        )
        .unwrap();
        assert_eq!(
            job.primary_archive,
            PathBuf::from("/library/games/PlayStation 5/Astro Bot.zar")
        );
        assert_eq!(job.file_ids, vec![1]);
        assert_eq!(
            base_finalize_route("", "PlayStation 5", &job.primary_archive),
            BaseRoute::Downloaded,
            "a .zar is opened in place by Kyty; it must never be extracted"
        );
        assert_eq!(
            base_finalize_route("", "PlayStation 5", Path::new("ASTRO.ZAR")),
            BaseRoute::Downloaded
        );
    }

    /// A folder game whose only top-level file is `eboot.bin`: the nested
    /// files would never download, so Kyty could not run it.
    #[test]
    fn plan_rejects_a_ps5_folder_game_with_a_single_top_level_file() {
        for nested in ["sce_sys/param.json", "sce_sys\\param.json"] {
            let Err(err) = plan_install(
                &ps5_detail(vec![
                    rom_file(1, "eboot.bin", true),
                    rom_file(2, nested, false),
                ]),
                Path::new("/library"),
                GameSource::Server(client()),
            ) else {
                panic!("a PS5 folder game ({nested}) must be rejected");
            };
            assert_eq!(err.to_string(), KYTY_UNSUPPORTED_GAME);
        }
    }

    #[test]
    fn plan_accepts_a_ps5_zar_or_archive_with_nested_extras() {
        for name in ["Astro Bot.zar", "Astro Bot.zip", "Astro Bot.7z"] {
            let job = plan_install(
                &ps5_detail(vec![
                    rom_file(1, name, true),
                    rom_file(2, "extras/readme.txt", false),
                ]),
                Path::new("/library"),
                GameSource::Server(client()),
            )
            .unwrap_or_else(|e| panic!("{name} must be accepted: {e}"));
            assert_eq!(job.file_ids, vec![1]);
        }
    }

    /// User ruling (2026-10-08): a PS5 game whose only candidate is a bare
    /// executable (an `eboot.bin` / ELF) is allowed and installed as-is.
    #[test]
    fn plan_accepts_a_single_bare_ps5_executable_and_routes_it_as_downloaded() {
        let job = plan_install(
            &ps5_detail(vec![rom_file(1, "eboot.bin", true)]),
            Path::new("/library"),
            GameSource::Server(client()),
        )
        .unwrap();
        assert_eq!(
            job.primary_archive,
            PathBuf::from("/library/games/PlayStation 5/eboot.bin")
        );
        assert_eq!(
            base_finalize_route("", "PlayStation 5", &job.primary_archive),
            BaseRoute::Downloaded
        );
    }

    #[test]
    fn plan_keeps_the_ps5_zip_eboot_route() {
        let job = plan_install(
            &ps5_detail(vec![rom_file(1, "Astro Bot.zip", true)]),
            Path::new("/library"),
            GameSource::Server(client()),
        )
        .unwrap();
        assert_eq!(
            base_finalize_route("", "PlayStation 5", &job.primary_archive),
            BaseRoute::Eboot { ps4: false }
        );
    }

    #[test]
    fn plan_rejection_applies_to_ps5_only() {
        let mut ps4 = detail(vec![rom_file(1, "game.pkg", true)]);
        ps4.platform_name = "PlayStation 4".to_string();
        assert!(plan_install(&ps4, Path::new("/library"), GameSource::Server(client())).is_ok());

        let snes = detail(vec![
            rom_file(1, "disc1.bin", true),
            rom_file(2, "disc2.bin", true),
        ]);
        assert!(plan_install(&snes, Path::new("/library"), GameSource::Server(client())).is_ok());

        // A multi-file game on another PlayStation platform still installs.
        let mut ps4_multi = detail(vec![
            rom_file(1, "eboot.bin", true),
            rom_file(2, "sce_sys.dat", true),
        ]);
        ps4_multi.platform_name = "PlayStation 4".to_string();
        assert!(plan_install(
            &ps4_multi,
            Path::new("/library"),
            GameSource::Server(client())
        )
        .is_ok());
    }

    // --- install modes -------------------------------------------------------

    #[test]
    fn install_mode_kinds_are_the_drawer_strings() {
        assert_eq!(InstallMode::Base.kind(), "base");
        assert_eq!(InstallMode::Update.kind(), "update");
        assert_eq!(InstallMode::Ps4Content.kind(), "ps4_content");
        assert_eq!(InstallMode::Xbox360Content.kind(), "xbox360_content");
        assert_eq!(InstallMode::NativeUpdate.kind(), "native_update");
    }

    // --- plan_install: native ------------------------------------------------

    fn native_detail(files: Vec<RomFile>) -> RomDetail {
        let mut detail = detail(files);
        detail.name = "My Game".to_string();
        detail.platform_name = "Windows".to_string();
        detail
    }

    #[test]
    fn plan_native_downloads_the_archive_into_the_game_home_dir() {
        let detail = native_detail(vec![
            rom_file(1, "artwork.png", true),
            rom_file(2, "mygame.zip", true),
        ]);
        let job =
            plan_install(&detail, Path::new("/library"), GameSource::Server(client())).unwrap();

        let game_dir = PathBuf::from("/library/games/Windows/My Game");
        assert_eq!(job.mode, InstallMode::Base);
        assert_eq!(job.native_game_dir, Some(game_dir.clone()));
        assert!(job.multi_file_game_dir.is_none());
        assert_eq!(job.game_json_target, None);
        assert_eq!(job.launch_entry, "mygame.zip");
        assert_eq!(job.primary_archive, game_dir.join("mygame.zip"));
        assert_eq!(job.file_ids, vec![2]);
        assert_eq!(job.targets.len(), 1);
        assert_eq!(
            job.targets[0].query,
            vec![("file_ids".to_string(), "2".to_string())]
        );
    }

    #[test]
    fn plan_native_adds_a_second_target_for_the_game_json_sidecar() {
        let detail = native_detail(vec![
            rom_file(1, "mygame.zip", true),
            rom_file(2, "game.json", true),
        ]);
        let job =
            plan_install(&detail, Path::new("/library"), GameSource::Server(client())).unwrap();

        let game_dir = PathBuf::from("/library/games/Windows/My Game");
        assert_eq!(job.game_json_target, Some(game_dir.join("game.json")));
        assert_eq!(job.file_ids, vec![1, 2]);
        assert_eq!(job.targets.len(), 2);
        assert_eq!(job.targets[1].dest, game_dir.join("game.json"));
        assert_eq!(
            job.targets[1].query,
            vec![("file_ids".to_string(), "2".to_string())]
        );
    }

    /// User bug 2026-10-10: RomM platform 52 — slug `win`, display name
    /// "PC Fangames & Ports". Its game installs on the native path, and its
    /// finalize route is the native one.
    #[test]
    fn plan_native_follows_the_slug_for_a_custom_named_windows_platform() {
        let mut detail = detail(vec![
            rom_file(1, "artwork.png", true),
            rom_file(2, "TamrielRebuilt.zip", true),
            rom_file(3, "readme.txt", true),
        ]);
        detail.name = "Tamriel Rebuilt".to_string();
        detail.platform_name = "PC Fangames & Ports".to_string();
        detail.platform_slug = "win".to_string();
        let job =
            plan_install(&detail, Path::new("/library"), GameSource::Server(client())).unwrap();

        let game_dir = PathBuf::from("/library/games/PC Fangames & Ports/Tamriel Rebuilt");
        assert_eq!(job.native_game_dir, Some(game_dir.clone()));
        assert!(job.multi_file_game_dir.is_none());
        assert_eq!(job.primary_archive, game_dir.join("TamrielRebuilt.zip"));
        assert_eq!(
            base_finalize_route(
                &detail.platform_slug,
                &detail.platform_name,
                &job.primary_archive
            ),
            BaseRoute::Native
        );
        assert_eq!(
            new_record(&detail, "TamrielRebuilt.zip").platform_slug,
            "win"
        );
    }

    #[test]
    fn plan_native_rejects_a_payload_of_nothing_but_a_sidecar() {
        let detail = native_detail(vec![rom_file(1, "game.json", true)]);
        let Err(err) = plan_install(&detail, Path::new("/library"), GameSource::Server(client()))
        else {
            panic!("expected an error");
        };
        assert_eq!(
            err.to_string(),
            "No downloadable file was found for this game"
        );
    }

    // --- plan_install: from a backup ----------------------------------------

    use crate::backup::pack::{pack_game_detail, resolve, PackGame};

    /// The gridpack entry a backup of `detail` writes when it holds `files`.
    fn pack_entry(detail: &RomDetail, files: &[RomFile]) -> PackGame {
        let files: Vec<serde_json::Value> = files
            .iter()
            .map(|file| {
                serde_json::json!({
                    "path": format!("games/{}/{}", detail.platform_slug, file.id),
                    "size": file.file_size_bytes,
                    "server_file_id": file.id,
                    "name": file.file_name,
                    "category": file.category,
                    "top_level": file.is_top_level,
                })
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "platform": detail.platform_slug,
            "platform_name": detail.platform_name,
            "source": {
                "server": "http://romm.local",
                "rom_id": detail.id,
                "fs_name": detail.fs_name,
            },
            "name": detail.name,
            "size": detail.filesize_bytes,
            "files": files,
            "added": "2026-11-09T00:00:00Z",
        }))
        .unwrap()
    }

    /// The files [`download_set`] picks for `detail`, owned.
    fn planned_files(detail: &RomDetail) -> Vec<RomFile> {
        match download_set(detail).unwrap() {
            DownloadSet::Single(file) => vec![file.clone()],
            DownloadSet::Multi { files, .. } => files.into_iter().cloned().collect(),
            DownloadSet::Native { archive, sidecar } => {
                std::iter::once(archive).chain(sidecar).cloned().collect()
            }
        }
    }

    /// `detail` → gridpack entry → `pack_game_detail` → `plan_install` gives
    /// the server install's plan, whether the pack holds every server file
    /// or only the ones the install downloads.
    fn assert_round_trip(detail: &RomDetail) {
        let library = Path::new("/library");
        let server = plan_install(detail, library, GameSource::Server(client())).unwrap();
        let targets = |job: &InstallJob| {
            job.targets
                .iter()
                .map(|t| {
                    (
                        t.url_path.clone(),
                        t.query.clone(),
                        t.dest.clone(),
                        t.expected_size,
                    )
                })
                .collect::<Vec<_>>()
        };
        let route = |job: &InstallJob| {
            base_finalize_route(
                &job.detail.platform_slug,
                &job.detail.platform_name,
                &job.primary_archive,
            )
        };
        for files in [detail.files.clone(), planned_files(detail)] {
            let restored = pack_game_detail(&pack_entry(detail, &files));
            let job = plan_install(&restored, library, GameSource::Server(client())).unwrap();
            assert_eq!(targets(&job), targets(&server));
            assert_eq!(job.file_ids, server.file_ids);
            assert_eq!(job.primary_archive, server.primary_archive);
            assert_eq!(job.multi_file_game_dir, server.multi_file_game_dir);
            assert_eq!(job.native_game_dir, server.native_game_dir);
            assert_eq!(job.game_json_target, server.game_json_target);
            assert_eq!(job.launch_entry, server.launch_entry);
            assert_eq!(route(&job), route(&server));
        }
    }

    #[test]
    fn a_backed_up_single_file_game_plans_like_the_server_install() {
        assert_round_trip(&detail(vec![
            rom_file(11, "chrono.zip", true),
            rom_file(12, "game.json", true),
        ]));
        // No size on the file entry: the game's own size is the total.
        let mut no_size = detail(vec![rom_file(11, "chrono.zip", true)]);
        no_size.files[0].file_size_bytes = 0;
        assert_round_trip(&no_size);
    }

    #[test]
    fn a_backed_up_multi_file_game_plans_like_the_server_install() {
        let mut detail = detail(vec![
            rom_file(1, "Disc 1.cue", true),
            rom_file(2, "Disc 1.bin", true),
            rom_file(3, "Game.m3u", true),
            rom_file(4, "inner.bin", false),
        ]);
        detail.platform_name = "PlayStation".to_string();
        detail.platform_slug = "psx".to_string();
        assert_round_trip(&detail);
    }

    #[test]
    fn a_backed_up_native_game_plans_like_the_server_install() {
        assert_round_trip(&native_detail(vec![
            rom_file(1, "artwork.png", true),
            rom_file(2, "mygame.zip", true),
            rom_file(3, "game.json", true),
        ]));
        let mut fangame = detail(vec![
            rom_file(1, "TamrielRebuilt.zip", true),
            rom_file(2, "readme.txt", true),
        ]);
        fangame.platform_name = "PC Fangames & Ports".to_string();
        fangame.platform_slug = "win".to_string();
        assert_round_trip(&fangame);
    }

    /// The drive source for `game` on a drive mounted at `mount`.
    fn drive_source(mount: &Path, game: &PackGame) -> DriveSource {
        DriveSource {
            drive_id: mount.display().to_string(),
            label: "SAMSUNG T7".to_string(),
            mount: mount.to_path_buf(),
            files: game
                .files
                .iter()
                .map(|file| (file.server_file_id, resolve(mount, &file.path).unwrap()))
                .collect(),
            server: game.source.server.clone(),
            keep_rom_id: true,
            saves: None,
        }
    }

    #[test]
    fn a_drive_install_copies_each_target_from_its_backed_up_file() {
        let detail = native_detail(vec![
            rom_file(1, "mygame.zip", true),
            rom_file(2, "game.json", true),
        ]);
        let mount = Path::new("/media/T7");
        let game = pack_entry(&detail, &detail.files);
        let drive = drive_source(mount, &game);
        let job = plan_install(
            &pack_game_detail(&game),
            Path::new("/library"),
            GameSource::Drive(drive.clone()),
        )
        .unwrap();

        let game_dir = PathBuf::from("/library/games/Windows/My Game");
        assert_eq!(
            drive.copy_files(&job.file_ids, &job.targets).unwrap(),
            vec![
                (
                    mount.join("gridpack/games/snes/1"),
                    game_dir.join("mygame.zip"),
                    10
                ),
                (
                    mount.join("gridpack/games/snes/2"),
                    game_dir.join("game.json"),
                    10
                ),
            ]
        );
    }

    #[test]
    fn a_drive_install_refuses_a_backup_missing_a_planned_file() {
        let detail = detail(vec![
            rom_file(1, "Disc 1.cue", true),
            rom_file(2, "Disc 1.bin", true),
        ]);
        let game = pack_entry(&detail, &detail.files);
        let mut drive = drive_source(Path::new("/media/T7"), &game);
        drive.files.remove(&2);
        let Err(err) = plan_install(
            &pack_game_detail(&game),
            Path::new("/library"),
            GameSource::Drive(drive),
        ) else {
            panic!("expected an error");
        };
        assert_eq!(
            err.to_string(),
            "The backup on SAMSUNG T7 has no copy of Disc 1.bin"
        );
    }

    #[tokio::test]
    async fn a_drive_install_copies_the_files_into_the_library() {
        let tmp = tempfile::tempdir().unwrap();
        let mount = tmp.path().join("T7");
        let library = tmp.path().join("library");
        let detail = detail(vec![
            rom_file(1, "Disc 1.cue", true),
            rom_file(2, "Disc 1.bin", true),
        ]);
        let game = pack_entry(&detail, &detail.files);
        for file in &game.files {
            let path = resolve(&mount, &file.path).unwrap();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            // Each name is 10 bytes, the size the entry records.
            fs::write(&path, file.name.as_bytes()).unwrap();
        }
        let drive = drive_source(&mount, &game);
        let job = plan_install(
            &pack_game_detail(&game),
            &library,
            GameSource::Drive(drive.clone()),
        )
        .unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        copy_from_drive(
            &drive,
            &job,
            Arc::new(AtomicBool::new(false)),
            None,
            move |copied, total, _| sink.lock().unwrap().push((copied, total)),
        )
        .await
        .unwrap();

        let game_dir = library.join("games").join("SNES").join("Chrono Trigger");
        assert_eq!(
            fs::read(game_dir.join("Disc 1.cue")).unwrap(),
            b"Disc 1.cue"
        );
        assert_eq!(
            fs::read(game_dir.join("Disc 1.bin")).unwrap(),
            b"Disc 1.bin"
        );
        assert_eq!(*seen.lock().unwrap().last().unwrap(), (20, 20));
    }

    // --- ps3_roots_from_config -----------------------------------------------

    fn config_with_library(library_path: &str) -> Config {
        Config {
            library_path: library_path.to_string(),
            ..Default::default()
        }
    }

    /// Points every environment-driven RPCS3 data-root candidate
    /// (`readers::rpcs3_data_root_candidates`) at an empty temp directory.
    ///
    /// With no emulator entry configured, the reader probes
    /// `$RPCS3_CONFIG_DIR` and `$XDG_CONFIG_HOME/rpcs3` for a `vfs.yml`
    /// BEFORE it reaches the `<library>/PlayStation 3/.vfs` fallback these
    /// tests are about. On a machine with a real RPCS3 the fallback would
    /// never be reached and the test would read the developer's own config.
    /// Callers must hold `test_env::lock()` for the guard's lifetime.
    fn empty_rpcs3_env(dir: &Path) -> crate::test_env::EnvGuard {
        let config_dir = dir.join("no-rpcs3-config");
        let xdg = dir.join("no-xdg-config");
        fs::create_dir_all(&config_dir).unwrap();
        fs::create_dir_all(&xdg).unwrap();
        crate::test_env::EnvGuard::set(&[
            ("RPCS3_CONFIG_DIR", Some(&config_dir.to_string_lossy())),
            ("XDG_CONFIG_HOME", Some(&xdg.to_string_lossy())),
        ])
    }

    #[test]
    fn ps3_roots_falls_back_to_the_library_vfs_when_no_emulator_is_configured() {
        let _lock = crate::test_env::lock();
        let dir = tempfile::tempdir().unwrap();
        let _env = empty_rpcs3_env(dir.path());
        let library = dir.path().join("library");
        fs::create_dir_all(library.join("PlayStation 3")).unwrap();
        let config = config_with_library(&library.to_string_lossy());

        let roots = ps3_roots_from_config(&config, &[], "PlayStation 3", "Demon's Souls").unwrap();
        assert!(
            roots.dev_hdd0.ends_with("PlayStation 3/.vfs/dev_hdd0"),
            "unexpected dev_hdd0: {}",
            roots.dev_hdd0.display()
        );
        assert!(roots
            .games_root
            .as_ref()
            .is_some_and(|p| p.ends_with("PlayStation 3/.vfs/games")));
        assert_eq!(
            roots.data_root, None,
            "with no emulator entry there is nowhere to write games.yml"
        );
    }

    #[test]
    fn ps3_roots_without_a_library_or_an_emulator_reports_the_verbatim_message() {
        let _lock = crate::test_env::lock();
        let dir = tempfile::tempdir().unwrap();
        let _env = empty_rpcs3_env(dir.path());
        let config = config_with_library("");
        let Err(message) = ps3_roots_from_config(&config, &[], "PlayStation 3", "Demon's Souls")
        else {
            panic!("expected an error");
        };
        assert_eq!(
            message,
            "No PS3 VFS dev_hdd0 path configured for Demon's Souls"
        );
    }

    // --- uninstall aggregation (D11) -----------------------------------------

    #[test]
    fn run_removals_continues_past_failures_and_reports_every_one() {
        let steps = vec![
            Removal {
                path: PathBuf::from("/x/game.iso"),
                label: RemovalLabel::File,
            },
            Removal {
                path: PathBuf::from("/x/trophy"),
                label: RemovalLabel::TrophyDir,
            },
            Removal {
                path: PathBuf::from("/x/dir"),
                label: RemovalLabel::Folder,
            },
        ];
        let mut attempted = Vec::new();
        let failures = run_removals(&steps, &mut |step| {
            attempted.push(step.path.clone());
            if step.label == RemovalLabel::Folder {
                Ok(())
            } else {
                Err("Permission denied".to_string())
            }
        });

        assert_eq!(
            attempted.len(),
            3,
            "a failed step must not stop the ones after it"
        );
        assert_eq!(
            failures,
            vec![
                "Could not remove file: /x/game.iso\nPermission denied".to_string(),
                "Could not remove PS3 trophy directory: /x/trophy\nPermission denied".to_string(),
            ]
        );
    }

    #[test]
    fn run_removals_reports_nothing_when_every_step_succeeds() {
        let steps = vec![Removal {
            path: PathBuf::from("/x/dir"),
            label: RemovalLabel::Folder,
        }];
        assert!(run_removals(&steps, &mut |_| Ok(())).is_empty());
    }

    #[test]
    fn uninstall_steps_for_native_stops_at_the_game_dir() {
        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path().join("Windows/My Game");
        fs::create_dir_all(game_dir.join("game")).unwrap();
        let record = InstalledGame {
            title: "My Game".to_string(),
            platform: "Windows".to_string(),
            native_game_dir: game_dir.to_string_lossy().into_owned(),
            extracted_dir: game_dir.join("game").to_string_lossy().into_owned(),
            ..Default::default()
        };

        let steps = uninstall_steps(&record, dir.path(), &[], None).steps;
        assert_eq!(
            steps,
            vec![Removal {
                path: game_dir,
                label: RemovalLabel::Folder,
            }]
        );
    }

    #[test]
    fn uninstall_steps_for_ps3_covers_iso_trophies_and_routed_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let iso = dir.path().join("game.iso");
        fs::write(&iso, b"iso").unwrap();
        let trophy = dir.path().join("trophy/NPWR12345");
        fs::create_dir_all(&trophy).unwrap();
        let routed = dir.path().join("dev_hdd0/game/BLUS30336");
        fs::create_dir_all(&routed).unwrap();

        let record = InstalledGame {
            title: "Demon's Souls".to_string(),
            platform: "PlayStation 3".to_string(),
            ps3_iso_path: iso.to_string_lossy().into_owned(),
            ps3_trophy_paths: serde_json::to_string(&vec![
                trophy.to_string_lossy().into_owned(),
                dir.path().join("missing").to_string_lossy().into_owned(),
            ])
            .unwrap(),
            extracted_dir: routed.to_string_lossy().into_owned(),
            ..Default::default()
        };

        let steps = uninstall_steps(&record, dir.path(), &[], None).steps;
        assert_eq!(
            steps,
            vec![
                Removal {
                    path: iso,
                    label: RemovalLabel::File,
                },
                Removal {
                    path: trophy,
                    label: RemovalLabel::TrophyDir,
                },
                Removal {
                    path: routed,
                    label: RemovalLabel::Folder,
                },
            ],
            "a trophy path that is not a directory is skipped, not reported"
        );
    }

    // --- uninstall guard (G9) ------------------------------------------------

    fn snes_record() -> InstalledGame {
        InstalledGame {
            title: "Game".to_string(),
            platform: "SNES".to_string(),
            rom_file_name: "Game.zip".to_string(),
            ..Default::default()
        }
    }

    /// A library with its `games/SNES` and legacy `SNES` platform dirs on
    /// disk, so every protected directory exists and would pass `is_dir`.
    fn library_with_platform_dirs() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("games/SNES")).unwrap();
        fs::create_dir_all(dir.path().join("games/Other")).unwrap();
        fs::create_dir_all(dir.path().join("SNES")).unwrap();
        fs::create_dir_all(dir.path().join("emulators")).unwrap();
        fs::create_dir_all(dir.path().join("saves")).unwrap();
        dir
    }

    #[test]
    fn uninstall_steps_ignore_a_rom_file_name_that_is_not_one_plain_component() {
        let library = library_with_platform_dirs();
        for rom_file_name in ["..", ".", "sub/..", "sub\\..", "..."] {
            let record = InstalledGame {
                rom_file_name: rom_file_name.to_string(),
                ..snes_record()
            };
            let steps = uninstall_steps(&record, library.path(), &[], None).steps;
            assert!(
                steps.is_empty(),
                "rom_file_name {rom_file_name:?} must not reach the library root or a platform dir: {steps:?}"
            );
        }
    }

    #[test]
    fn uninstall_steps_refuse_an_extracted_dir_at_a_protected_library_dir() {
        let library = library_with_platform_dirs();
        let root = library.path();
        let protected = [
            root.to_path_buf(),
            root.join(""),
            root.join("games"),
            root.join("games/SNES"),
            root.join("games/Other"),
            root.join("SNES"),
            root.join("emulators"),
            root.join("saves"),
            root.join("games/SNES/.."),
            root.join("games/SNES/."),
        ];
        for extracted_dir in protected {
            let record = InstalledGame {
                extracted_dir: extracted_dir.to_string_lossy().into_owned(),
                ..snes_record()
            };
            let steps = uninstall_steps(&record, root, &[], None).steps;
            assert!(
                steps.is_empty(),
                "extracted_dir {extracted_dir:?} must be refused: {steps:?}"
            );
        }
    }

    #[test]
    fn uninstall_steps_refuse_an_ancestor_of_the_library_root() {
        let outer = tempfile::tempdir().unwrap();
        let library = outer.path().join("Library");
        fs::create_dir_all(library.join("games/SNES")).unwrap();
        let record = InstalledGame {
            extracted_dir: outer.path().to_string_lossy().into_owned(),
            ..snes_record()
        };
        let steps = uninstall_steps(&record, &library, &[], None).steps;
        assert!(steps.is_empty(), "{steps:?}");
    }

    /// NTFS matches names without regard to case, and Win32 drops a
    /// trailing dot, so neither may slip a protected dir past the guard.
    #[cfg(windows)]
    #[test]
    fn uninstall_steps_refuse_the_library_root_in_another_case_on_windows() {
        let library = library_with_platform_dirs();
        let root = library.path().to_string_lossy().into_owned();
        for extracted_dir in [
            root.to_uppercase(),
            root.to_lowercase(),
            root.replace('\\', "/"),
            format!("{root}."),
            format!("{}\\GAMES\\snes", root.to_uppercase()),
        ] {
            let record = InstalledGame {
                extracted_dir: extracted_dir.clone(),
                ..snes_record()
            };
            let steps = uninstall_steps(&record, library.path(), &[], None).steps;
            assert!(
                steps.is_empty(),
                "extracted_dir {extracted_dir:?} must be refused: {steps:?}"
            );
        }
    }

    #[test]
    fn uninstall_steps_refuse_an_extracted_dir_at_home() {
        let _lock = crate::test_env::lock();
        let home = tempfile::tempdir().unwrap();
        let _guard =
            crate::test_env::EnvGuard::set(&[("HOME", Some(home.path().to_str().unwrap()))]);
        let library = library_with_platform_dirs();
        for extracted_dir in ["~", "~/", "~/."] {
            let record = InstalledGame {
                extracted_dir: extracted_dir.to_string(),
                ..snes_record()
            };
            let steps = uninstall_steps(&record, library.path(), &[], Some(home.path())).steps;
            assert!(
                steps.is_empty(),
                "extracted_dir {extracted_dir:?} must be refused: {steps:?}"
            );
        }
    }

    #[test]
    fn uninstall_steps_refuse_an_ancestor_of_the_native_game_dir() {
        let library = library_with_platform_dirs();
        let other = tempfile::tempdir().unwrap();
        let native = other.path().join("Games/My Game");
        fs::create_dir_all(&native).unwrap();
        for extracted_dir in [other.path().join("Games"), other.path().to_path_buf()] {
            let record = InstalledGame {
                native_game_dir: native.to_string_lossy().into_owned(),
                extracted_dir: extracted_dir.to_string_lossy().into_owned(),
                ..snes_record()
            };
            let steps = uninstall_steps(&record, library.path(), &[], None).steps;
            assert!(
                steps.is_empty(),
                "extracted_dir {extracted_dir:?} must be refused: {steps:?}"
            );
        }
    }

    #[test]
    fn uninstall_steps_remove_the_game_inside_its_platform_dir() {
        let library = library_with_platform_dirs();
        let archive = library.path().join("games/SNES/Game.zip");
        fs::write(&archive, b"zip").unwrap();
        let extracted = library.path().join("games/SNES/Game");
        fs::create_dir_all(&extracted).unwrap();

        let steps = uninstall_steps(&snes_record(), library.path(), &[], None).steps;
        assert_eq!(
            steps,
            vec![
                Removal {
                    path: archive,
                    label: RemovalLabel::File,
                },
                Removal {
                    path: extracted,
                    label: RemovalLabel::Folder,
                },
            ]
        );
    }

    /// `install_paths.py:38-41`, `:82-87`: the archive under
    /// `native_game_dir` and the same extraction dir name under it are
    /// candidates too, so uninstall removes them.
    #[test]
    fn uninstall_steps_remove_the_archive_and_extraction_under_native_game_dir() {
        let library = library_with_platform_dirs();
        let archive = library.path().join("games/SNES/Game.zip");
        fs::write(&archive, b"zip").unwrap();
        let extracted = library.path().join("games/SNES/Game");
        fs::create_dir_all(&extracted).unwrap();
        let other = tempfile::tempdir().unwrap();
        let native = other.path().join("Native");
        fs::create_dir_all(native.join("Game")).unwrap();
        fs::write(native.join("Game.zip"), b"zip").unwrap();

        let record = InstalledGame {
            native_game_dir: native.to_string_lossy().into_owned(),
            ..snes_record()
        };
        let steps = uninstall_steps(&record, library.path(), &[], None).steps;
        assert_eq!(
            steps,
            vec![
                Removal {
                    path: archive,
                    label: RemovalLabel::File,
                },
                Removal {
                    path: native.join("Game.zip"),
                    label: RemovalLabel::File,
                },
                Removal {
                    path: extracted,
                    label: RemovalLabel::Folder,
                },
                Removal {
                    path: native.join("Game"),
                    label: RemovalLabel::Folder,
                },
            ]
        );
    }

    /// An absolute path root for the pure guard tests: `C:\` on Windows,
    /// `/` elsewhere.
    fn abs(rest: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:/{rest}"))
        } else {
            PathBuf::from(format!("/{rest}"))
        }
    }

    fn guard_for_tests() -> RemovalGuard {
        let record = InstalledGame {
            native_game_dir: abs("n/a/My Game").to_string_lossy().into_owned(),
            ..snes_record()
        };
        RemovalGuard::new(&record, &abs("lib"), &[], Some(&abs("home/u")))
    }

    #[test]
    fn removal_guard_refuses_every_protected_path() {
        let guard = guard_for_tests();
        let refused = [
            abs(""),
            abs("home/u"),
            abs("home/u/"),
            abs("home"),
            abs("lib"),
            abs("lib/"),
            abs("lib/./"),
            abs("lib/games"),
            abs("lib/games/SNES"),
            abs("lib/games/Other"),
            abs("lib/SNES"),
            abs("lib/emulators"),
            abs("lib/Emulators"),
            abs("lib/saves"),
            abs("lib/games/SNES/Game/../.."),
            abs("lib/x/../games"),
            abs(".."),
            // Any `..` is refused, even one that resolves to a game's own
            // dir: through a symlink the OS may resolve it elsewhere.
            abs("lib/emulators/RetroArch/../../games/SNES/Game"),
            abs("n/a"),
            abs("n"),
            PathBuf::from("relative/dir"),
            PathBuf::from("~"),
            PathBuf::from("~/"),
            PathBuf::from(""),
            PathBuf::from("."),
        ];
        for path in refused {
            assert!(guard.refuses(&path), "{path:?} must be refused");
        }
    }

    /// Q2: every former library root gets the current root's protection —
    /// the root and its ancestors, its top-level folders and every platform
    /// dir — while a game inside it can still be removed.
    #[test]
    fn removal_guard_refuses_former_roots() {
        let guard = RemovalGuard::new(
            &snes_record(),
            &abs("lib"),
            &[abs("old/one"), abs("old/two")],
            None,
        );
        for root in ["old/one", "old/two"] {
            for rest in [
                "",
                "/games",
                "/games/SNES",
                "/games/Other",
                "/SNES",
                "/emulators",
                "/Emulators",
                "/saves",
            ] {
                let path = abs(&format!("{root}{rest}"));
                assert!(guard.refuses(&path), "{path:?} must be refused");
            }
            let game = abs(&format!("{root}/games/SNES/Game"));
            assert!(!guard.refuses(&game), "{game:?} must be allowed");
        }
        assert!(guard.refuses(&abs("old")), "an ancestor of a former root");
    }

    #[test]
    fn removal_guard_allows_a_game_s_own_paths() {
        let guard = guard_for_tests();
        let allowed = [
            abs("lib/games/SNES/Game"),
            abs("lib/games/SNES/Game.zip"),
            abs("lib/SNES/Game"),
            abs("lib/Game"),
            abs("lib/Game.zip"),
            abs("n/a/My Game"),
            abs("n/a/My Game/Game"),
            abs("n/b"),
            abs("home/u/Games/Game"),
        ];
        for path in allowed {
            assert!(!guard.refuses(&path), "{path:?} must be allowed");
        }
    }

    #[test]
    fn removal_guard_refusal_reason_table() {
        use RefusalReason::*;
        let guard = guard_for_tests();
        let cases = [
            (abs("lib/emulators/RetroArch/../../x"), Some(ParentDir)),
            (PathBuf::from("relative/dir"), Some(NotAbsolute)),
            (abs(""), Some(FilesystemRoot)),
            (abs("home/u"), Some(Home)),
            (abs("home"), Some(Home)),
            (abs("lib"), Some(LibraryRoot)),
            (abs("lib/games"), Some(LibraryFolder)),
            (abs("lib/emulators"), Some(LibraryFolder)),
            (abs("lib/Emulators"), Some(LibraryFolder)),
            (abs("lib/saves"), Some(LibraryFolder)),
            (abs("lib/games/SNES"), Some(PlatformFolder)),
            (abs("lib/games/Other"), Some(PlatformFolder)),
            (abs("lib/SNES"), Some(PlatformFolder)),
            (abs("n/a"), Some(HoldsGameFolder)),
            (abs("lib/games/SNES/Game"), None),
            (abs("n/a/My Game"), None),
        ];
        for (path, expected) in cases {
            assert_eq!(guard.refusal(&path), expected, "{path:?}");
        }
    }

    #[test]
    fn uninstall_steps_report_a_refused_path_with_its_reason() {
        let library = library_with_platform_dirs();
        let platform = library.path().join("games/SNES");
        let record = InstalledGame {
            extracted_dir: platform.to_string_lossy().into_owned(),
            ..snes_record()
        };
        let plan = uninstall_steps(&record, library.path(), &[], None);
        assert!(plan.steps.is_empty(), "{:?}", plan.steps);
        assert_eq!(
            plan.skipped,
            vec![SkippedRemoval {
                path: platform.to_string_lossy().into_owned(),
                reason: "a platform folder".to_string(),
            }]
        );
    }

    #[test]
    fn uninstall_steps_report_nothing_skipped_for_a_plain_game() {
        let library = library_with_platform_dirs();
        fs::write(library.path().join("games/SNES/Game.zip"), b"zip").unwrap();
        fs::create_dir_all(library.path().join("games/SNES/Game")).unwrap();
        let plan = uninstall_steps(&snes_record(), library.path(), &[], None);
        assert_eq!(plan.steps.len(), 2);
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
    }

    /// `~` in a recorded path expands to the home the guard was given.
    #[test]
    fn removal_guard_refuses_tilde_forms_of_home() {
        let guard = guard_for_tests();
        assert!(guard.refuses(Path::new("~")));
        assert!(guard.refuses(Path::new("~/")));
        assert!(!guard.refuses(Path::new("~/Games/Game")));
    }

    #[cfg(windows)]
    #[test]
    fn removal_guard_compares_without_case_on_windows() {
        let guard = guard_for_tests();
        for path in [
            "C:\\LIB",
            "c:\\lib",
            "C:\\Lib\\GAMES",
            "C:\\lib\\games\\snes",
            "C:\\lib.",
            "C:\\lib\\games ",
            "\\\\?\\C:\\lib",
            "C:\\HOME\\U",
            "C:\\N\\A",
            "C:\\",
            "\\\\server\\share\\",
            "\\lib",
            "C:lib",
        ] {
            assert!(guard.refuses(Path::new(path)), "{path:?} must be refused");
        }
        assert!(!guard.refuses(Path::new("C:\\LIB\\GAMES\\SNES\\Game")));
    }

    /// Off Windows names are case-sensitive, so a different case is a
    /// different directory.
    #[cfg(not(windows))]
    #[test]
    fn removal_guard_compares_exactly_off_windows() {
        let guard = guard_for_tests();
        assert!(!guard.refuses(Path::new("/LIB")));
        assert!(!guard.refuses(Path::new("/lib/Games")));
        assert!(guard.refuses(Path::new("/lib/games")));
    }

    #[test]
    fn parse_trophy_paths_is_lenient_about_junk() {
        assert!(parse_trophy_paths("").is_empty());
        assert!(parse_trophy_paths("   ").is_empty());
        assert!(parse_trophy_paths("not json").is_empty());
        assert!(parse_trophy_paths("{\"a\": 1}").is_empty());
        assert_eq!(
            parse_trophy_paths("[\"/a\", \"/b\"]"),
            vec![PathBuf::from("/a"), PathBuf::from("/b")]
        );
    }

    // --- filesystem helpers --------------------------------------------------

    #[test]
    fn contains_regular_file_looks_all_the_way_down() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b/c")).unwrap();
        assert!(!contains_regular_file(dir.path()));
        fs::write(dir.path().join("a/b/c/rom.bin"), b"x").unwrap();
        assert!(contains_regular_file(dir.path()));
    }

    #[test]
    fn regular_files_under_lists_every_file_once() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("CUSA12345/sce_sys")).unwrap();
        fs::write(dir.path().join("CUSA12345/eboot.bin"), b"x").unwrap();
        fs::write(dir.path().join("CUSA12345/sce_sys/param.sfo"), b"x").unwrap();
        let mut found = regular_files_under(dir.path());
        found.sort();
        assert_eq!(
            found,
            vec![
                dir.path().join("CUSA12345/eboot.bin"),
                dir.path().join("CUSA12345/sce_sys/param.sfo"),
            ]
        );
    }

    // --- merge_tree_into: protected_root --------------------------------------

    #[cfg(unix)]
    #[test]
    fn merge_keeps_a_link_into_the_protected_root() {
        let temp = tempfile::tempdir().unwrap();
        let dest = temp.path().join("install");
        let saves = temp.path().join("saves");
        fs::create_dir_all(&dest).unwrap();
        fs::create_dir_all(saves.join("memcards")).unwrap();
        fs::write(saves.join("memcards/slot1.mcd"), b"MINE").unwrap();
        std::os::unix::fs::symlink(saves.join("memcards"), dest.join("memcards")).unwrap();

        let src = temp.path().join("staging");
        fs::create_dir_all(src.join("memcards")).unwrap();
        fs::write(src.join("memcards/slot1.mcd"), b"DEFAULT").unwrap();

        let protected_root = fs::canonicalize(&saves).unwrap();
        merge_tree_into(&src, &dest, Some(&protected_root)).unwrap();

        assert!(
            user_data_links::is_link(&dest.join("memcards")),
            "the link must survive"
        );
        assert_eq!(
            fs::read(saves.join("memcards/slot1.mcd")).unwrap(),
            b"MINE",
            "the archive's own copy must never overwrite the saved file"
        );
    }

    #[cfg(unix)]
    #[test]
    fn merge_replaces_an_archive_shipped_symlink_on_update() {
        let temp = tempfile::tempdir().unwrap();
        let dest = temp.path().join("install");
        fs::create_dir_all(dest.join("lib")).unwrap();
        fs::write(dest.join("lib/a"), b"a").unwrap();
        fs::write(dest.join("lib/b"), b"b").unwrap();
        std::os::unix::fs::symlink("a", dest.join("lib/foo.so.1")).unwrap();

        let src = temp.path().join("staging");
        fs::create_dir_all(src.join("lib")).unwrap();
        std::os::unix::fs::symlink("b", src.join("lib/foo.so.1")).unwrap();

        // No `saves/` involved: nothing is protected.
        merge_tree_into(&src, &dest, None).unwrap();

        assert_eq!(
            fs::read_link(dest.join("lib/foo.so.1")).unwrap(),
            Path::new("b"),
            "the update must repoint the symlink"
        );
    }

    #[cfg(unix)]
    #[test]
    fn merge_replaces_a_dangling_link_with_the_archive_file() {
        let temp = tempfile::tempdir().unwrap();
        let dest = temp.path().join("install");
        fs::create_dir_all(&dest).unwrap();
        std::os::unix::fs::symlink("nowhere", dest.join("x")).unwrap();

        let src = temp.path().join("staging");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("x"), b"real file").unwrap();

        // Even protected against a `saves/` root, a dangling link never
        // canonicalizes, so it is never protected.
        let saves = temp.path().join("saves");
        fs::create_dir_all(&saves).unwrap();
        let protected_root = fs::canonicalize(&saves).unwrap();
        merge_tree_into(&src, &dest, Some(&protected_root)).unwrap();

        assert!(!user_data_links::is_link(&dest.join("x")));
        assert_eq!(fs::read(dest.join("x")).unwrap(), b"real file");
    }

    #[cfg(unix)]
    #[test]
    fn merge_with_no_protected_root_keeps_dest_loses_for_links() {
        let temp = tempfile::tempdir().unwrap();
        let dest = temp.path().join("install");
        let saves = temp.path().join("saves");
        fs::create_dir_all(&dest).unwrap();
        fs::create_dir_all(saves.join("memcards")).unwrap();
        fs::write(saves.join("memcards/slot1.mcd"), b"MINE").unwrap();
        std::os::unix::fs::symlink(saves.join("memcards"), dest.join("memcards")).unwrap();

        let src = temp.path().join("staging");
        fs::create_dir_all(src.join("memcards")).unwrap();
        fs::write(src.join("memcards/slot1.mcd"), b"DEFAULT").unwrap();

        merge_tree_into(&src, &dest, None).unwrap();

        // A directory-shaped link is recursed INTO rather than replaced (it
        // is followed, like any other directory), so the link node itself
        // survives either way — what `protected_root` controls is whether
        // the file inside is protected from the archive's overwrite.
        assert!(user_data_links::is_link(&dest.join("memcards")));
        assert_eq!(
            fs::read(saves.join("memcards/slot1.mcd")).unwrap(),
            b"DEFAULT",
            "with no protected root, the archive's file must win over the saved one"
        );
    }

    // --- helpers -------------------------------------------------------------

    #[test]
    fn appimage_detection_ignores_case() {
        assert!(is_appimage(Path::new("/x/Game.AppImage")));
        assert!(is_appimage(Path::new("/x/game.appimage")));
        assert!(!is_appimage(Path::new("/x/game.zip")));
    }

    #[test]
    fn a_server_file_is_installed_kept_or_unpacked_in_the_emulators_folder() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let folder = server_file_dir(library, "xbox");
        assert_eq!(folder, library.join("games").join("Emulators").join("xbox"));
        assert!(!server_file_installed(library, "xbox", "xemu.AppImage"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("xemu.AppImage"), b"x").unwrap();
        assert!(server_file_installed(library, "xbox", "xemu.AppImage"));
        // An archive counts once it is unpacked beside itself.
        assert!(!server_file_installed(library, "xbox", "ares.zip"));
        fs::create_dir_all(folder.join("ares")).unwrap();
        assert!(server_file_installed(library, "xbox", "ares.zip"));
        // A name that is not one plain file is never installed.
        assert!(!server_file_installed(
            library,
            "xbox",
            "../xbox/xemu.AppImage"
        ));
        assert_eq!(server_file_source_id(3, 31), "romm-file:3/31");
    }

    #[test]
    fn safe_file_name_accepts_a_plain_component() {
        for name in [
            "Test Emu-v1.0.zip",
            "eden-linux.AppImage",
            ".hidden",
            "no-extension",
            "spaced out name.zip",
        ] {
            assert_eq!(safe_file_name(name, "asset").unwrap(), name);
        }
    }

    #[test]
    fn safe_file_name_rejects_anything_that_is_not_one_file_name() {
        for name in [
            "../../evil.AppImage",
            "../evil.zip",
            "a/b.zip",
            "/abs.zip",
            "dir/",
            "a\\b.zip",
            "..",
            ".",
            "",
        ] {
            let Err(err) = safe_file_name(name, "hostile-asset") else {
                panic!("expected {name:?} to be rejected");
            };
            assert_eq!(
                err.to_string(),
                "Refusing to install release asset 'hostile-asset': it does not name a plain file."
            );
        }
    }

    #[test]
    fn file_stem_of_drops_only_the_last_extension() {
        assert_eq!(file_stem_of("Test Emu-v1.0.zip"), "Test Emu-v1.0");
        assert_eq!(file_stem_of("no-extension"), "no-extension");
    }

    #[test]
    fn delete_with_retry_reports_success_for_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(delete_with_retry(&dir.path().join("nope.zip")));
    }

    #[test]
    fn delete_with_retry_removes_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("archive.zip");
        fs::write(&path, b"bytes").unwrap();
        assert!(delete_with_retry(&path));
        assert!(!path.exists());
    }

    // --- superseded_appimage ---------------------------------------------------

    fn appimage_install() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let install = dir.path().join("emulators").join("Dolphin (GameCube, Wii)");
        fs::create_dir_all(&install).unwrap();
        (dir, install)
    }

    #[test]
    fn superseded_appimage_is_the_previous_appimage_in_the_install_dir() {
        let (_dir, install) = appimage_install();
        let old = install.join("Dolphin_Emulator-2609-anylinux-x86_64.AppImage");
        let new = install.join("Dolphin_Emulator-2612-anylinux-x86_64.AppImage");
        fs::write(&old, b"old").unwrap();
        fs::write(&new, b"new").unwrap();

        assert_eq!(
            superseded_appimage(&old.to_string_lossy(), &install, &new),
            Some(old.clone())
        );
        // The file the update just wrote is never "superseded".
        assert_eq!(
            superseded_appimage(&new.to_string_lossy(), &install, &new),
            None
        );
        assert_eq!(superseded_appimage("   ", &install, &new), None);
        // Already gone: nothing to delete.
        fs::remove_file(&old).unwrap();
        assert_eq!(
            superseded_appimage(&old.to_string_lossy(), &install, &new),
            None
        );
    }

    #[test]
    fn superseded_appimage_never_reaches_past_the_install_dir_or_a_non_appimage_file() {
        let (dir, install) = appimage_install();
        let new = install.join("Dolphin_Emulator-2612-anylinux-x86_64.AppImage");
        fs::write(&new, b"new").unwrap();

        // An AppImage the user keeps elsewhere.
        let outside = dir
            .path()
            .join("Dolphin_Emulator-2609-anylinux-x86_64.AppImage");
        fs::write(&outside, b"mine").unwrap();
        assert_eq!(
            superseded_appimage(&outside.to_string_lossy(), &install, &new),
            None
        );

        // Not an AppImage.
        let exe = install.join("Dolphin.exe");
        fs::write(&exe, b"exe").unwrap();
        assert_eq!(
            superseded_appimage(&exe.to_string_lossy(), &install, &new),
            None
        );

        // A directory with an AppImage name.
        let folder = install.join("folder.AppImage");
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(
            superseded_appimage(&folder.to_string_lossy(), &install, &new),
            None
        );

        // Nested one level down: not the install's own primary.
        let nested = install.join("sub").join("Old.AppImage");
        fs::create_dir_all(nested.parent().unwrap()).unwrap();
        fs::write(&nested, b"x").unwrap();
        assert_eq!(
            superseded_appimage(&nested.to_string_lossy(), &install, &new),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn superseded_appimage_never_follows_a_link() {
        let (dir, install) = appimage_install();
        let new = install.join("New.AppImage");
        fs::write(&new, b"new").unwrap();
        let target = dir.path().join("Target.AppImage");
        fs::write(&target, b"user").unwrap();
        let link = install.join("Linked.AppImage");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(
            superseded_appimage(&link.to_string_lossy(), &install, &new),
            None
        );
    }

    /// A hard link to the new file under another name is the same file, so
    /// it is never "superseded".
    #[cfg(unix)]
    #[test]
    fn superseded_appimage_treats_a_hard_link_to_the_new_file_as_the_same_file() {
        let (_dir, install) = appimage_install();
        let new = install.join("Dolphin_Emulator-2612-anylinux-x86_64.AppImage");
        fs::write(&new, b"new").unwrap();
        let previous = install.join("Dolphin_Emulator-2609-anylinux-x86_64.AppImage");
        fs::hard_link(&new, &previous).unwrap();
        assert_eq!(
            superseded_appimage(&previous.to_string_lossy(), &install, &new),
            None
        );
    }

    #[test]
    fn superseded_appimage_keeps_the_previous_file_when_the_new_one_is_unreadable() {
        let (_dir, install) = appimage_install();
        let previous = install.join("Dolphin_Emulator-2609-anylinux-x86_64.AppImage");
        fs::write(&previous, b"old").unwrap();
        let missing = install.join("Dolphin_Emulator-2612-anylinux-x86_64.AppImage");
        assert_eq!(
            superseded_appimage(&previous.to_string_lossy(), &install, &missing),
            None
        );
    }

    #[test]
    fn known_platforms_defaults_to_empty_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Arc::new(Registry::open(&dir.path().join("registry.db")).unwrap());
        let service =
            InstallService::with_profiles(registry, dir.path().join("config.toml"), Vec::new());

        assert!(
            service.known_platforms().is_empty(),
            "grid-core has no session of its own, so the list starts empty"
        );

        service.set_known_platforms(vec!["SNES".to_string(), "Sony PlayStation 2".to_string()]);
        assert_eq!(
            service.known_platforms(),
            vec!["SNES".to_string(), "Sony PlayStation 2".to_string()]
        );

        service.set_known_platforms(Vec::new());
        assert!(service.known_platforms().is_empty());
        assert!(service.take_pending_defaults().is_empty());
    }

    // --- content job planning -----------------------------------------------

    fn content_detail(platform: &str, files: Vec<RomFile>) -> RomDetail {
        RomDetail {
            platform_name: platform.to_string(),
            ..detail(files)
        }
    }

    fn content_file(id: i64, category: &str) -> RomFile {
        RomFile {
            category: category.to_string(),
            ..rom_file(id, &format!("file{id}.zip"), true)
        }
    }

    #[test]
    fn content_mode_follows_the_platform() {
        assert_eq!(content_mode("PlayStation 4"), Some(InstallMode::Ps4Content));
        assert_eq!(content_mode("ps4"), Some(InstallMode::Ps4Content));
        assert_eq!(
            content_mode("Microsoft Xbox 360"),
            Some(InstallMode::Xbox360Content)
        );
        assert_eq!(content_mode("SNES"), None);
        assert_eq!(content_mode(""), None);
    }

    #[test]
    fn base_route_sends_ps5_through_the_eboot_branch_without_a_title_id() {
        assert_eq!(
            base_finalize_route("", "PlayStation 5", Path::new("game.zip")),
            BaseRoute::Eboot { ps4: false }
        );
        assert_eq!(
            base_finalize_route("", "PlayStation 4", Path::new("game.zip")),
            BaseRoute::Eboot { ps4: true }
        );
        // Nothing to extract: the download itself is the install.
        assert_eq!(
            base_finalize_route("", "PlayStation 5", Path::new("game.bin")),
            BaseRoute::Downloaded
        );
        // A PS5 row never offers update/DLC content.
        assert_eq!(content_mode("PlayStation 5"), None);
    }

    #[test]
    fn no_content_message_words_each_console_differently() {
        assert_eq!(
            no_content_message(InstallMode::Ps4Content, ContentKind::Dlc),
            "No PS4 dlc files were found for this title in server metadata."
        );
        assert_eq!(
            no_content_message(InstallMode::Xbox360Content, ContentKind::Update),
            "No Xbox 360 update files were found for this title in server metadata."
        );
    }

    #[test]
    fn file_ids_csv_joins_in_order() {
        assert_eq!(file_ids_csv(&[3, 1, 2]), "3,1,2");
        assert_eq!(file_ids_csv(&[7]), "7");
        assert_eq!(file_ids_csv(&[]), "");
    }

    #[test]
    fn content_job_builds_one_target_with_one_file_ids_pair() {
        let detail = content_detail(
            "PlayStation 4",
            vec![content_file(1, "game"), content_file(2, "update")],
        );
        let library = Path::new("/lib");
        let (key, title, payload) = content_job(
            library,
            &detail,
            ContentKind::Update,
            InstallMode::Ps4Content,
            vec![2, 3],
            client(),
        );

        assert_eq!(key, JobKey::Content(42, ContentKind::Update));
        assert_eq!(title, "Chrono Trigger (update)");
        let JobPayload::Game(job) = payload else {
            panic!("a content job is a game job");
        };
        assert_eq!(job.mode, InstallMode::Ps4Content);
        assert_eq!(job.content_kind, Some(ContentKind::Update));
        assert_eq!(job.file_ids, vec![2, 3]);
        assert_eq!(
            job.targets.len(),
            1,
            "the server bundles the whole category"
        );
        assert_eq!(job.targets[0].url_path, "/api/roms/42/content/chrono.zip");
        assert_eq!(
            job.targets[0].query,
            vec![("file_ids".to_string(), "2,3".to_string())]
        );
        assert_eq!(
            job.targets[0].dest,
            Path::new("/lib/games/PlayStation 4/Chrono Trigger-update.zip")
        );
        assert_eq!(job.primary_archive, job.targets[0].dest);
        assert!(job.multi_file_game_dir.is_none());
        assert!(job.native_game_dir.is_none());
    }

    #[test]
    fn content_job_names_the_xbox_archive_by_kind() {
        let detail = content_detail("Xbox 360", vec![content_file(9, "dlc")]);
        let (key, title, payload) = content_job(
            Path::new("/lib"),
            &detail,
            ContentKind::Dlc,
            InstallMode::Xbox360Content,
            vec![9],
            client(),
        );

        assert_eq!(key, JobKey::Content(42, ContentKind::Dlc));
        assert_eq!(title, "Chrono Trigger (dlc)");
        let JobPayload::Game(job) = payload else {
            panic!("a content job is a game job");
        };
        assert_eq!(
            job.targets[0].dest,
            Path::new("/lib/games/Xbox 360/Chrono Trigger-dlc.zip")
        );
        assert_eq!(
            job.targets[0].expected_size, 0,
            "the bundle is built on the fly, so its size is unknown upfront"
        );
    }

    /// The file-name segment of a content URL is percent-encoded, so a
    /// hostile `fs_name` cannot add a path segment or a second query pair.
    #[test]
    fn content_job_encodes_the_file_name_segment() {
        let mut detail = content_detail("PlayStation 4", vec![content_file(1, "update")]);
        detail.fs_name = "a b/../c?x=1.zip".to_string();
        let (_, _, payload) = content_job(
            Path::new("/lib"),
            &detail,
            ContentKind::Update,
            InstallMode::Ps4Content,
            vec![1],
            client(),
        );
        let JobPayload::Game(job) = payload else {
            panic!("a content job is a game job");
        };
        assert_eq!(
            job.targets[0].url_path,
            "/api/roms/42/content/a%20b%2F..%2Fc%3Fx%3D1.zip"
        );
        assert_eq!(job.targets[0].query.len(), 1);
    }

    // --- xenia_content_root -------------------------------------------------

    /// Builds a service whose config file holds exactly `config_toml`.
    /// Resolves emulator profiles against the embedded catalog, because the
    /// Xenia profiles' Windows-only gating is what these tests exercise.
    fn service_with_config(dir: &Path, config_toml: &str) -> Arc<InstallService> {
        let config_path = dir.join("config.toml");
        fs::write(&config_path, config_toml).unwrap();
        let registry = Arc::new(Registry::open(&dir.join("registry.db")).unwrap());
        InstallService::new(registry, config_path)
    }

    #[cfg(unix)]
    #[test]
    fn xenia_content_root_without_an_emulator_reports_the_linux_message() {
        let dir = tempfile::tempdir().unwrap();
        let service = service_with_config(dir.path(), "schema_version = 1\n");

        let Err(message) = service.xenia_content_root("Xbox 360") else {
            panic!("no configured Xbox 360 emulator must not resolve a content root");
        };
        assert_eq!(
            message,
            "Xbox 360 content requires a Linux-compatible emulator such as Xenia Canary or Xenia Edge. \
             Install and configure one, then try again."
        );
    }

    /// A configured emulator whose catalog profile is Windows-only gets its
    /// own message: the content root could be resolved, but nothing on this
    /// host could ever read it.
    #[cfg(unix)]
    #[test]
    fn xenia_content_root_rejects_a_windows_only_emulator() {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("xenia.exe");
        fs::write(&executable, b"MZ").unwrap();
        // Xenia master is the one profile still in `WINDOWS_ONLY_SLUGS`.
        // `portable.txt` would make the reader resolve a content root, which
        // this test must NOT reach: the host gate comes first.
        let service = service_with_config(
            dir.path(),
            &format!(
                "schema_version = 1\n\n\
                 [default_emulators]\n\"Xbox 360\" = \"Xenia (Xbox 360)\"\n\n\
                 [[emulators]]\nname = \"Xenia (Xbox 360)\"\npath = {:?}\nargs = \"\"\n",
                executable.to_string_lossy()
            ),
        );

        let Err(message) = service.xenia_content_root("Xbox 360") else {
            panic!("a Windows-only emulator must not resolve a content root");
        };
        assert_eq!(
            message,
            "The configured Xbox 360 emulator only runs on Windows. Install a \
             Linux-compatible emulator such as Xenia Canary or Xenia Edge to apply content."
        );
    }

    /// Xenia Canary's Linux AppImage passes the host gate and resolves its
    /// content root under the XDG data root: the AppImage's own directory is
    /// a read-only squashfs mount, so Canary is never portable on Linux.
    // linux-only: the XDG storage root is a Linux branch of
    // `xenia_default_user_storage_root` (macOS uses Application Support).
    #[cfg(target_os = "linux")]
    #[test]
    fn xenia_content_root_accepts_a_linux_canary_appimage() {
        let _lock = crate::test_env::lock();
        let dir = tempfile::tempdir().unwrap();
        let xdg = dir.path().join("xdg");
        fs::create_dir_all(&xdg).unwrap();
        let _env = crate::test_env::EnvGuard::set(&[
            ("XDG_DATA_HOME", Some(&xdg.to_string_lossy())),
            ("HOME", Some(&dir.path().to_string_lossy())),
        ]);
        let executable = dir.path().join("xenia_canary_linux.AppImage");
        fs::write(&executable, b"\x7fELF").unwrap();
        let service = service_with_config(
            dir.path(),
            &format!(
                "schema_version = 1\n\n\
                 [default_emulators]\n\"Xbox 360\" = \"Xenia Canary (Xbox 360)\"\n\n\
                 [[emulators]]\nname = \"Xenia Canary (Xbox 360)\"\npath = {:?}\nargs = \"\"\n",
                executable.to_string_lossy()
            ),
        );

        let content_root = service
            .xenia_content_root("Xbox 360")
            .expect("a Linux Canary AppImage resolves a content root");

        assert_eq!(
            content_root,
            crate::autoconfig::paths::resolve_best_effort(&xdg)
                .join("Xenia")
                .join("content")
        );
    }

    /// The only reachable route to the "could not determine" message: the
    /// config file itself will not parse, so there is no emulator list to
    /// resolve anything from. `xenia_directory_settings` cannot produce a
    /// blank `content_root` — every branch of its storage root is non-empty
    /// and the override path defaults to the literal `"content"` — so a
    /// blank-root test would assert on an unreachable state.
    #[test]
    fn xenia_content_root_reports_the_unknown_message_when_the_config_will_not_load() {
        let dir = tempfile::tempdir().unwrap();
        let service = service_with_config(dir.path(), "this is not = = valid toml [[[");

        let Err(message) = service.xenia_content_root("Xbox 360") else {
            panic!("an unreadable config must not resolve a content root");
        };
        assert_eq!(
            message,
            "Could not determine Xenia content directory. Is Xenia configured?"
        );
    }

    // --- moved-file detection (9c) -----------------------------------------

    const SNES: &str = "Super Nintendo Entertainment System";

    /// A service whose config stores `root` as a layout-v2 library.
    fn service_for_root(dir: &Path, root: &Path) -> Arc<InstallService> {
        service_with_config(
            dir,
            &format!(
                "schema_version = 1\nlibrary_path = {:?}\nlibrary_layout_version = 2\n",
                root.to_string_lossy()
            ),
        )
    }

    /// An extracted SNES row at `dir` with its launch file `game.sfc`.
    fn extracted_snes_row(title: &str, rom_id: i64, dir: &Path) -> InstalledGame {
        InstalledGame {
            title: title.to_string(),
            platform: SNES.to_string(),
            rom_id: Some(rom_id),
            rom_file_name: "game.zip".to_string(),
            extracted_dir: path_string(dir),
            extracted_path: path_string(&dir.join("game.sfc")),
            installed_at: 1,
            ..Default::default()
        }
    }

    fn write_file(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"rom").unwrap();
    }

    #[test]
    fn installed_rows_re_points_a_moved_game_and_flags_a_gone_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let service = service_for_root(dir.path(), &root);
        let recorded = root.join("games").join(SNES).join("Mario");
        let moved = root.join(SNES).join("Mario");
        write_file(&moved.join("game.sfc"));
        let present = root.join("games").join(SNES).join("Zelda");
        write_file(&present.join("game.sfc"));
        let registry = service.registry();
        registry
            .upsert(&extracted_snes_row("Mario", 1, &recorded))
            .unwrap();
        registry
            .upsert(&extracted_snes_row("Zelda", 2, &present))
            .unwrap();
        registry
            .upsert(&extracted_snes_row(
                "Gone",
                3,
                &root.join("games").join(SNES).join("Gone"),
            ))
            .unwrap();

        let rows = service.installed_rows().unwrap();
        let by_title = |t: &str| rows.iter().find(|r| r.game.title == t).unwrap();
        assert!(!by_title("Mario").missing);
        assert_eq!(by_title("Mario").game.extracted_dir, path_string(&moved));
        assert_eq!(
            by_title("Mario").game.extracted_path,
            path_string(&moved.join("game.sfc"))
        );
        assert!(!by_title("Zelda").missing);
        assert!(by_title("Gone").missing);
        // The re-point is stored, not just reported.
        let stored = registry.find(Some(1), "", "").unwrap().unwrap();
        assert_eq!(stored.extracted_dir, path_string(&moved));
    }

    #[test]
    fn reconcile_is_a_no_op_while_the_library_gate_is_closed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let service = service_for_root(dir.path(), &root);
        let recorded = root.join("games").join(SNES).join("Mario");
        write_file(&root.join(SNES).join("Mario").join("game.sfc"));
        service
            .registry()
            .upsert(&extracted_snes_row("Mario", 1, &recorded))
            .unwrap();
        service.set_library_gate(LibraryGate::closed(relocate::LIBRARY_MOVE_BUSY));

        let rows = service.installed_rows().unwrap();
        assert!(!rows[0].missing, "no row is called missing during a move");
        assert_eq!(rows[0].game.extracted_dir, path_string(&recorded));
    }

    #[test]
    fn reconcile_is_a_no_op_while_a_move_record_exists() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let service = service_for_root(dir.path(), &root);
        fs::create_dir_all(&root).unwrap();
        let recorded = root.join("games").join(SNES).join("Gone");
        service
            .registry()
            .upsert(&extracted_snes_row("Gone", 1, &recorded))
            .unwrap();
        fs::write(
            relocate::journal_path(&dir.path().join("config.toml")),
            "{}",
        )
        .unwrap();

        let rows = service.installed_rows().unwrap();
        assert!(!rows[0].missing);
    }

    #[test]
    fn reconcile_is_a_no_op_while_the_root_is_unreachable() {
        let dir = tempfile::tempdir().unwrap();
        // The root folder itself is not there.
        let root = dir.path().join("library");
        let service = service_for_root(dir.path(), &root);
        service
            .registry()
            .upsert(&extracted_snes_row(
                "Gone",
                1,
                &root.join("games").join(SNES).join("Gone"),
            ))
            .unwrap();

        let rows = service.installed_rows().unwrap();
        assert!(!rows[0].missing, "an unreachable root is the dialog's case");
    }

    #[test]
    fn locate_row_points_the_row_at_the_chosen_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        fs::create_dir_all(&root).unwrap();
        let service = service_for_root(dir.path(), &root);
        let recorded = root.join("games").join(SNES).join("Mario");
        service
            .registry()
            .upsert(&extracted_snes_row("Mario", 1, &recorded))
            .unwrap();
        let elsewhere = dir.path().join("backup");
        fs::create_dir_all(&elsewhere).unwrap();

        // Refused: the folder does not hold the game.
        let err = service
            .locate_row("Mario", SNES, &elsewhere)
            .unwrap_err()
            .to_string();
        assert!(err.contains("does not contain “Mario”"), "{err}");

        // Accepted: a copy outside the library, chosen by the user.
        write_file(&elsewhere.join("Mario").join("game.sfc"));
        let row = service.locate_row("Mario", SNES, &elsewhere).unwrap();
        assert_eq!(row.extracted_dir, path_string(&elsewhere.join("Mario")));
        assert_eq!(
            row.extracted_path,
            path_string(&elsewhere.join("Mario").join("game.sfc"))
        );
        let rows = service.installed_rows().unwrap();
        assert!(!rows[0].missing);

        // Refused while a library move holds the gate.
        service.set_library_gate(LibraryGate::closed(relocate::LIBRARY_MOVE_BUSY));
        assert!(matches!(
            service.locate_row("Mario", SNES, &elsewhere),
            Err(LibraryError::LibraryBusy(_))
        ));
    }

    #[test]
    fn installed_row_serializes_flat_with_a_missing_flag() {
        let row = InstalledRow {
            game: InstalledGame {
                title: "T".into(),
                ..Default::default()
            },
            missing: true,
        };
        let json = serde_json::to_value(&row).unwrap();
        assert_eq!(json["title"], "T");
        assert_eq!(json["missing"], true);
        assert!(json.get("game").is_none());
    }
}

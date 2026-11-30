use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EmulatorEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub args: String,
    /// The catalog `"{owner}/{repo}"` this entry was installed from, when
    /// it was installed from the catalog rather than added by hand — read
    /// by `launch::catalog::mark_installed`. Blank for hand-added entries
    /// and for entries installed before this field existed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_id: String,
    /// The remaining source-catalog fields below are set together with
    /// `source_id` when an entry is installed from the catalog; all are
    /// blank for hand-added entries. Kept as plain strings, matching
    /// `source_id`, rather than the richer `SourceMap` — this is a record
    /// of what was installed, not something `launch::source` re-resolves.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_provider: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_owner: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_repo: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_release_tag: String,
    /// The tag that is actually ON DISK — the release the forge resolved
    /// `source_release_tag` to at install time
    /// (`ResolvedDownload::release_tag`). A `latest` pin therefore still has
    /// a concrete version to compare a newer release against, which the
    /// reference cannot do (it shows `unknown` for a `latest` pin); see the
    /// deviation note in `docs/porting/04-emulator-launch.md`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_installed_tag: String,
    /// The five fields below are written by `autoconfig::entry`'s layer-1
    /// pass (autoconfig.py:524-554) and read by the cloud-save code. They
    /// follow the `source_*` serde pattern — defaulted on load, omitted on
    /// save when blank — so a config written before they existed round-trips
    /// byte-identically.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub save_strategy: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ignore_files: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ignore_extensions: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub save_paths: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state_paths: String,
}

/// One compat tool (e.g. GE-Proton, Proton-CachyOS) GRID installed and
/// manages, recorded so the app can offer it as a launch option and detect
/// it is already present without re-downloading. All fields default to `""`
/// so a config saved before this type existed round-trips unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CompatToolInstall {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub source_id: String,
    #[serde(default)]
    pub release_tag: String,
}

/// The umu-launcher (`umu-run`) copy GRID downloaded and manages, shared by
/// every Proton launch when no system `umu-run` is on PATH. `path` is the
/// `umu-run` zipapp itself; `release_tag` is the resolved upstream tag on
/// disk. Both default to `""` so a hand-edited table missing a key loads.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UmuLauncherInstall {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub release_tag: String,
}

/// Desktop-shell appearance settings (design §4, §10 Appearance). Both
/// fields default so a config written before this table existed loads
/// unchanged, and `Config::save` emits `[ui]` after every scalar key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiSettings {
    /// `"system"` (follow `prefers-color-scheme`), `"dark"` or `"light"`.
    /// Stored as a plain string rather than an enum so an unknown value
    /// written by a newer build round-trips instead of failing the whole
    /// config load; the app layer normalizes on write and the frontend
    /// normalizes on read.
    #[serde(default = "default_theme")]
    pub theme: String,
    /// How far the background art is faded toward the window background, in
    /// percent, 0–100 (design §3): 0 shows the art at full strength, 100
    /// fades it away entirely, which turns the art off (nothing is fetched
    /// or built). The art's opacity is `1 - fade / 100`. Clamped on write by
    /// `normalize_ui_settings`; read sites clamp again. Configs written
    /// before 2026-11-07 stored the art's opacity (0–60, 0 = off) here;
    /// [`Config::load`] converts them once (`background_fade_inverted`).
    #[serde(default = "default_background_fade")]
    pub background_fade: u8,
    /// Background-art blur sigma, 0-40, applied at the variant's 960px scale
    /// (`images::background`). Baked into the variant's file name, so a
    /// change never serves a stale blur. Clamped on write by
    /// `normalize_ui_settings`.
    #[serde(default = "default_background_blur")]
    pub background_blur: u8,
    /// Library grid card size: `"small"`, `"medium"` or `"large"`
    /// (design §5, D-UI-9 "remembered per view"). Stored as a plain string
    /// for the same forward-compatibility reason as `theme`: an unknown
    /// value written by a newer build round-trips instead of failing the
    /// whole config load, and both the app layer and the frontend
    /// normalize it.
    #[serde(default = "default_card_size")]
    pub card_size_library: String,
    /// Server grid card size. Independent of `card_size_library`: the two
    /// grids are browsed differently and D-UI-9 remembers them per view.
    #[serde(default = "default_card_size")]
    pub card_size_server: String,
    /// When the grids show each game's title label: `"always"` (a small
    /// label under every cover) or `"hover"` (only on hover or keyboard
    /// focus). Settings › Appearance "Game labels" (look-and-feel plan
    /// 2026-10-30). A plain string for the same reason as `theme`.
    #[serde(default = "default_card_labels")]
    pub card_labels: String,
    /// How the grids size each card to its artwork: `"rows"` (Equal height:
    /// justified rows) or `"columns"` (Equal width: masonry columns).
    /// Settings › Appearance "Game card display".
    #[serde(default = "default_card_display")]
    pub card_display: String,
    /// TV mode's own card size (TV Settings › Appearance › Card size):
    /// `"small"`, `"medium"` or `"large"`, one size for every TV grid.
    /// Independent of `card_size_library` and `card_size_server`: changing
    /// one mode never changes the other (user decision 2026-11-14). A plain
    /// string for the same reason as `theme`.
    #[serde(default = "default_card_size")]
    pub tv_card_size: String,
    /// TV mode's own game labels (TV Settings › Appearance › Game labels):
    /// `"always"` (the title under every cover) or `"focus"` (only the
    /// focused cover's, as a floating pill). Independent of `card_labels`.
    #[serde(default = "default_card_labels")]
    pub tv_card_labels: String,
    /// Whether the webview renders on the GPU (Settings › Appearance ›
    /// Hardware acceleration). Read once at startup, before the window
    /// exists, so a change applies after a restart. `GRID_LAUNCHER_HW_ACCEL`
    /// overrides it (the app's `gpu_rendering`).
    #[serde(default = "default_hardware_acceleration")]
    pub hardware_acceleration: bool,
    /// Where GRID opens, in desktop and TV mode alike (Settings › Appearance
    /// › Open GRID on): `"automatic"` (Server › Discover when connected to a
    /// RomM server, the Library when not), `"discover"` or `"library"`. A
    /// plain string for the same reason as `theme`.
    #[serde(default = "default_open_on")]
    pub open_on: String,
    /// TV mode's button prompts (Settings › TV mode › Button prompts):
    /// `"match"` (follow the controller and its assignment), `"xbox"`,
    /// `"ps"`, `"nintendo"` or `"8bitdo"`. A plain string, like `theme`.
    #[serde(default = "default_tv_prompts")]
    pub tv_prompts: String,
    /// Whether TV mode's "Welcome to TV mode" card has been shown. It shows
    /// the first time TV mode opens, then only from Menu › Controls.
    #[serde(default)]
    pub tv_welcomed: bool,
    /// The video players' own volume, 0–100 (the media viewer's YouTube
    /// player and server videos, desktop and TV mode alike). Separate from
    /// the system volume; every player opens at it and a change stores it.
    #[serde(default = "default_video_volume")]
    pub video_volume: u8,
    /// The Library rail's closed groups, shared by desktop and TV mode
    /// (RommStorefront README § Library rail › Folding groups › Memory): ids
    /// such as `"drives"`, `"gog"`, `"romm"`, in any order. A group whose id
    /// is not listed is open. Ids this build doesn't know round-trip
    /// untouched (a future store). A value that isn't a list of strings
    /// reads as empty (every group open) instead of failing the load. An
    /// inline array, so it sits among the scalar keys; omitted while empty.
    #[serde(
        default,
        deserialize_with = "lenient_string_list",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub rail_closed: Vec<String>,
    /// itch.io collections' "Show games you don't own" (ItchStore README §
    /// Collections): paid games in a collection that the user doesn't own
    /// show too, with Buy on itch.io. One switch for every collection,
    /// desktop and TV mode alike. Off by default.
    #[serde(default)]
    pub itch_show_unowned: bool,
    /// TV mode's button assignments, per controller: the controller's key
    /// (its gilrs UUID as hex; two pads of one model share a key) →
    /// `"xbox"` or `"nintendo"`. A controller with no entry starts on the
    /// style of its own layout. Last in the struct and omitted while empty:
    /// it is a TOML table, so it must follow every scalar `[ui]` key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tv_assignments: BTreeMap<String, String>,
}

fn default_theme() -> String {
    "system".to_string()
}

fn default_background_fade() -> u8 {
    50
}

fn default_background_blur() -> u8 {
    2
}

fn default_card_size() -> String {
    "medium".to_string()
}

fn default_card_labels() -> String {
    "always".to_string()
}

fn default_card_display() -> String {
    "rows".to_string()
}

fn default_hardware_acceleration() -> bool {
    true
}

fn default_open_on() -> String {
    "automatic".to_string()
}

fn default_tv_prompts() -> String {
    "match".to_string()
}

fn default_video_volume() -> u8 {
    50
}

/// A list of strings, or empty for anything else (a string, a number, a
/// table, a list holding a non-string): a hand edit or a newer build's shape
/// never fails the whole config load.
fn lenient_string_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Lenient {
        List(Vec<String>),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Lenient::deserialize(deserializer)? {
        Lenient::List(list) => list,
        Lenient::Other(_) => Vec::new(),
    })
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            background_fade: default_background_fade(),
            background_blur: default_background_blur(),
            card_size_library: default_card_size(),
            card_size_server: default_card_size(),
            card_labels: default_card_labels(),
            card_display: default_card_display(),
            tv_card_size: default_card_size(),
            tv_card_labels: default_card_labels(),
            hardware_acceleration: default_hardware_acceleration(),
            open_on: default_open_on(),
            tv_prompts: default_tv_prompts(),
            tv_welcomed: false,
            video_volume: default_video_volume(),
            rail_closed: Vec::new(),
            itch_show_unowned: false,
            tv_assignments: BTreeMap::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("config io: {0}")]
    Io(#[from] std::io::Error),
    #[error("config parse: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("config serialize: {0}")]
    Serialize(#[from] toml::ser::Error),
}

/// First-run emulator setup state (`[setup]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupState {
    /// The platform picker was finished or skipped; it is not shown again on
    /// its own (Settings › Systems carries on from it).
    #[serde(default)]
    pub completed: bool,
    /// Platform label → the default setup will apply once that platform's
    /// emulator has installed. An entry stays until its emulator installs,
    /// so a failed install that is retried still gets its default. Not
    /// written while empty, so a finished setup leaves no empty table.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pending: BTreeMap<String, PendingDefault>,
    /// The catalog `source_id` of a compat tool the user picked to download
    /// as the default for Windows games (Settings › Systems › Windows). It
    /// becomes `default_compat_tool` once that install records itself, and
    /// stays until then, so a failed install that is retried still gets it
    /// (`launch::compat::apply_pending_compat_default`). Blank when none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pending_compat: String,
    /// The first-run welcome (library folder, then the storefronts) was
    /// finished or skipped. While false GRID opens on the welcome; it is
    /// never shown because of RomM's state. Not written while false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub welcomed: bool,
}

/// One default first-run setup is waiting to apply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDefault {
    /// The emulator profile name the user chose.
    pub emulator: String,
    /// The platform's raw server name and slug: the RetroArch core check
    /// resolves cores from them, as the launch path does.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slug: String,
    /// The choice is RetroArch: assign it only if a core is on disk.
    #[serde(default)]
    pub retroarch: bool,
    /// The choice is a build from the server's Emulators platform: applied
    /// when THIS build's install finishes (its `romm:<folder>/<emulator>`
    /// source id), whatever name its entry gets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_source: Option<String>,
}

/// Game backup settings (`[backup]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupSettings {
    /// Whether the Backup dialog's "Include firmware" box starts ticked.
    #[serde(default = "default_true")]
    pub include_firmware: bool,
    /// Every drive GRID has set up, so Settings can list it while it is
    /// unplugged. Keyed by `mount`.
    #[serde(default)]
    pub drives: Vec<RememberedDrive>,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            include_firmware: true,
            drives: Vec::new(),
        }
    }
}

/// A set-up backup drive GRID has seen (`[[backup.drives]]`). A pack has no
/// id: the drive is keyed by its mount path, or its drive letter on Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RememberedDrive {
    /// The drive key: the mount path, or the drive letter on Windows.
    pub mount: String,
    /// The pack name the user gave the drive.
    #[serde(default)]
    pub name: String,
    /// The volume label.
    #[serde(default)]
    pub label: String,
    /// The display file system name: `FAT32`, `exFAT`, `NTFS`, `ext4`…
    #[serde(default)]
    pub fs: String,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub game_count: u32,
    /// When the drive was last connected, RFC 3339 UTC.
    #[serde(default)]
    pub last_seen: String,
}

/// External game stores (`[stores]`). Never a token: the store tools keep
/// their own token files under `<data_dir>/stores/` (AGENTS.md).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoresConfig {
    #[serde(default)]
    pub gog: GogConfig,
    /// Not written while default, so a GOG-only config keeps its shape.
    #[serde(default, skip_serializing_if = "EpicConfig::is_default")]
    pub epic: EpicConfig,
    /// Not written while default, like Epic.
    #[serde(default, skip_serializing_if = "AmazonConfig::is_default")]
    pub amazon: AmazonConfig,
    /// Not written while default, like Epic.
    #[serde(default, skip_serializing_if = "SteamConfig::is_default")]
    pub steam: SteamConfig,
    /// RomM as a storefront (`[stores.romm]`). Not written while default.
    /// The server URL and username stay top-level (`Config::server_url`,
    /// `Config::username`): the Python importer and older builds read them
    /// there.
    #[serde(default, skip_serializing_if = "RommConfig::is_default")]
    pub romm: RommConfig,
    /// itch.io (`[stores.itch]`). Not written while default, like Epic.
    #[serde(default, skip_serializing_if = "ItchConfig::is_default")]
    pub itch: ItchConfig,
}

/// RomM (`[stores.romm]`). Never a credential: the RomM token or password
/// lives only in the OS keyring (`secrets.rs`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RommConfig {
    /// GRID probes RomM at startup with the keyring credential. False: no
    /// probe and no keyring read at startup (RomM "Not connected").
    #[serde(default)]
    pub connected: bool,
}

impl RommConfig {
    /// Whether nothing differs from the defaults.
    pub fn is_default(&self) -> bool {
        self == &RommConfig::default()
    }
}

impl StoresConfig {
    /// Whether nothing differs from the defaults (then `[stores]` is not
    /// written, so an older config round-trips unchanged).
    pub fn is_default(&self) -> bool {
        self == &StoresConfig::default()
    }
}

/// GOG (`[stores.gog]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GogConfig {
    /// The user connected GOG (gogdl's token file decides whether the
    /// login is still good).
    #[serde(default)]
    pub connected: bool,
    /// The GOG account name, for Settings. Not a secret.
    #[serde(default)]
    pub username: String,
    /// Where GOG games install; `""` = `<library>/GOG`.
    #[serde(default)]
    pub install_dir: String,
    /// Whether GOG cloud saves sync before launch and after exit.
    #[serde(default = "default_true")]
    pub cloud_saves: bool,
}

impl Default for GogConfig {
    fn default() -> Self {
        Self {
            connected: false,
            username: String::new(),
            install_dir: String::new(),
            cloud_saves: true,
        }
    }
}

/// Epic Games Store (`[stores.epic]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpicConfig {
    /// The user connected Epic (legendary's `user.json` decides whether
    /// the login is still good).
    #[serde(default)]
    pub connected: bool,
    /// The Epic display name, for Settings. Not a secret.
    #[serde(default)]
    pub username: String,
    /// Where Epic games install; `""` = `<library>/Epic Games`.
    #[serde(default)]
    pub install_dir: String,
    /// Whether Epic cloud saves sync before launch and after exit.
    #[serde(default = "default_true")]
    pub cloud_saves: bool,
}

impl Default for EpicConfig {
    fn default() -> Self {
        Self {
            connected: false,
            username: String::new(),
            install_dir: String::new(),
            cloud_saves: true,
        }
    }
}

impl EpicConfig {
    /// Whether nothing differs from the defaults.
    pub fn is_default(&self) -> bool {
        self == &EpicConfig::default()
    }
}

/// Amazon Games (`[stores.amazon]`). No cloud saves switch: Amazon has
/// none in nile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmazonConfig {
    /// The user connected Amazon Games (nile's token file decides whether
    /// the login is still good).
    #[serde(default)]
    pub connected: bool,
    /// The Amazon given name nile reports, for Settings. Not a secret.
    #[serde(default)]
    pub username: String,
    /// Where Amazon games install; `""` = `<library>/Amazon Games`.
    #[serde(default)]
    pub install_dir: String,
}

impl AmazonConfig {
    /// Whether nothing differs from the defaults.
    pub fn is_default(&self) -> bool {
        self == &AmazonConfig::default()
    }
}

/// itch.io (`[stores.itch]`). Never a credential: butler keeps the itch
/// login in its own `butler.db` under `<data_dir>/stores/butler/`; GRID
/// keeps only the profile id (the itch user id), the username and the way
/// the user signed in, none of them a secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItchConfig {
    /// The user connected itch.io (butler's saved login decides whether it
    /// still works).
    #[serde(default)]
    pub connected: bool,
    /// The itch.io username, for Settings. Not a secret.
    #[serde(default)]
    pub username: String,
    /// butler's profile id for the saved login (the itch user id).
    #[serde(default)]
    pub profile_id: i64,
    /// How the saved login was made: `"browser"` (OAuth) or `"api_key"`;
    /// `""` unknown. Only the way, never the key: not a secret.
    #[serde(default)]
    pub signed_in_with: String,
    /// The OAuth scopes the last browser sign-in was granted
    /// (space-separated, `itch::ITCH_SCOPES` at the time); `""` after an
    /// API-key sign-in and for a browser sign-in from before GRID saved
    /// them. When it lacks a scope GRID now asks for, itch.io shows Sign in
    /// again (`itch::browser_scopes_cover`). Not a secret.
    #[serde(default)]
    pub browser_scopes: String,
    /// Where itch.io games install; `""` = `<library>/itch.io`.
    #[serde(default)]
    pub install_dir: String,
}

impl ItchConfig {
    /// Whether nothing differs from the defaults.
    pub fn is_default(&self) -> bool {
        self == &ItchConfig::default()
    }
}

/// Steam (`[stores.steam]`). No key field, ever: the Steam Web API key lives
/// only in the OS keyring (`secrets::SteamKeyStore`), and the hygiene script
/// refuses a key-named field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteamConfig {
    /// The user connected Steam (a SteamID64 and a key Steam answered for).
    #[serde(default)]
    pub connected: bool,
    /// The SteamID64, the public profile number. Not a secret.
    #[serde(default)]
    pub steam_id: String,
    /// The Steam persona name, for Settings. Not a secret (never the login
    /// name).
    #[serde(default)]
    pub persona: String,
}

impl SteamConfig {
    /// Whether nothing differs from the defaults.
    pub fn is_default(&self) -> bool {
        self == &SteamConfig::default()
    }
}

/// App configuration. Secrets are NEVER part of this struct — they live in
/// the OS keyring only (see secrets.rs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub schema_version: u32,
    #[serde(default)]
    pub server_url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub library_path: String,
    #[serde(default)]
    pub emulators: Vec<EmulatorEntry>,
    #[serde(default)]
    pub default_emulators: BTreeMap<String, String>,
    #[serde(default)]
    pub retroarch_cores: BTreeMap<String, String>,
    #[serde(default)]
    pub launch_args: String,
    /// The RetroAchievements account name the `ensure_*` writers log the
    /// emulator in with. Plain, non-secret: the matching token lives in the
    /// OS keyring only (see `secrets.rs`) and never in this struct.
    #[serde(default)]
    pub retroachievements_username: String,
    /// Whether cloud save/state restore runs automatically before launch.
    /// `grid-launcher.py:2212`.
    #[serde(default = "default_true")]
    pub auto_cloud_save_download_on_launch: bool,
    /// Whether an auto upload is scheduled after a session ends.
    /// `grid-launcher.py:2215`.
    #[serde(default = "default_true")]
    pub auto_cloud_save_upload_on_exit: bool,
    /// Whether the pre-launch save restore skips downloading when the local
    /// copy is already newer than the server's. `grid-launcher.py:2218`.
    #[serde(default = "default_true")]
    pub auto_cloud_save_skip_download_if_local_newer: bool,
    /// Seconds to wait after a session ends before the auto upload runs;
    /// `0` means immediate. Read sites clamp this to `0..=60`
    /// (`grid-launcher.py:2221`'s `max(0, min(value, 60))`) — the stored
    /// value itself is not clamped on write.
    #[serde(default = "default_upload_delay_seconds")]
    pub auto_cloud_save_upload_delay_seconds: u64,
    /// How many server save records to keep per rom and slot; `0` keeps all.
    /// A slotted upload sends it as the server's `autocleanup_limit`; a
    /// null-slot group is pruned by `cloud::retention` after the upload.
    /// Q9: the default is 10 (Python hardcoded 3). A stored 3 (the old
    /// default) moves to 10 once, in [`Config::load`]; every other stored
    /// value is kept.
    #[serde(default = "default_save_retention_limit")]
    pub cloud_save_retention_limit: u32,
    /// Q9 one-time migration marker: `true` once [`Config::load`] has
    /// checked the old default 3. Absent in an older config (`false`), so the
    /// check runs once; after that a user who chooses 3 keeps 3. States
    /// have no limit: RomM replaces a state uploaded under the same file
    /// name, so each state slot file has one cloud record.
    #[serde(default)]
    pub cloud_retention_default_migrated: bool,
    /// One-time migration marker for `ui.background_fade`, which used to
    /// store the art's opacity (0–60, 0 = off) and now stores its fade
    /// (0–100, 100 = off). Absent in an older config (`false`), so
    /// [`Config::load`] converts the stored value once; a new config starts
    /// `true`.
    #[serde(default)]
    pub background_fade_inverted: bool,
    /// One-time migration marker for RomM as a storefront: `true` once
    /// [`Config::load`] has turned the old `offline` flag into
    /// `stores.romm.connected` and `setup.welcomed`. Absent in an older
    /// config (`false`), so the migration runs once; a new config starts
    /// `true`.
    #[serde(default)]
    pub romm_store_migrated: bool,
    /// Raw per-game cloud sync state, keyed by `cloud::state::game_key`.
    /// Stored as an untyped TOML table (not `SyncStateEntry`s) so foreign/
    /// future keys and mistyped fields round-trip byte-for-byte through a
    /// plain load/save; `cloud::state::normalize_sync_state` is the
    /// tolerant read-side view. See doc 06 "Sync state entry".
    #[serde(default)]
    pub cloud_sync_state: toml::value::Table,
    /// User-entered native (non-emulator) save directories, keyed by the
    /// same cache key scheme as `_pcgw_paths_cache`'s `"<key>__manual"`
    /// entries. `grid-launcher.py:434`.
    #[serde(default)]
    pub native_manual_save_paths: BTreeMap<String, Vec<String>>,
    /// Save paths the user removed from a native game's save-location list,
    /// keyed exactly like `native_manual_save_paths`. Filtered out of the
    /// PCGamingWiki list every time it is read, so a removed PCGW row does
    /// not come back on the next lookup.
    ///
    /// Deliberate improvement over the reference, which mutated only the
    /// in-memory `_pcgw_paths_cache` (`_pcgw_remove_path_for_game`,
    /// details_view_mixin.py:1218-1230) and therefore forgot the removal as
    /// soon as the cache was rebuilt. Adding a path back through
    /// `native_add_manual_save_path` clears it from here, so a removal is
    /// never permanent.
    #[serde(default)]
    pub native_removed_save_paths: BTreeMap<String, Vec<String>>,
    /// PCGamingWiki-discovered save locations per native game, keyed
    /// exactly like `native_manual_save_paths`. Written by the app's
    /// `CloudService::ensure_pcgw_paths` after a successful lookup (an
    /// empty result is stored too — it records that the wiki was asked),
    /// and read by every cloud path that needs a native game's save
    /// directories: the panel, upload, restore, auto-restore on launch and
    /// auto-upload on exit.
    ///
    /// Deliberate improvement over the reference, whose lookup result lived
    /// only in the details view's in-memory `_pcgw_paths_cache`, so the
    /// automatic sync paths saw no directories until the user opened the
    /// save panel once per session (user ruling 2026-09-08: install and
    /// play must be enough). A failed lookup writes nothing, so it is
    /// retried at the next opportunity.
    #[serde(default)]
    pub native_pcgw_save_paths: BTreeMap<String, Vec<String>>,
    /// The compat tool (by name) offered as the default for Windows-only
    /// content on Linux/macOS, e.g. `"GE-Proton"`. Blank when unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_compat_tool: String,
    /// Compat tools GRID has installed and manages, keyed by nothing in
    /// particular — matched by `name` at read sites. Empty when none are
    /// installed, so a config saved before this field existed round-trips
    /// unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compat_tool_installs: Vec<CompatToolInstall>,
    /// Whether the app logs at `debug` rather than `info`
    /// (`grid-launcher.py:2150-2156`). `RUST_LOG` wins when it is set.
    #[serde(default = "default_true")]
    pub debug_prints: bool,
    /// The library root layout version: `0` is the flat legacy layout
    /// (games and emulator installs share the library root), `1` is the
    /// `games/`/`emulators/`/`saves/` split. Set by `set_library_path` via
    /// `library::paths::layout_version_for_library_path`; defaults to `0`
    /// so an older config keeps behaving as it always has.
    #[serde(default)]
    pub library_layout_version: u32,
    /// Library roots the user changed away from in Settings › Library (Q2),
    /// oldest first, never the current `library_path`. The uninstall
    /// `RemovalGuard` protects each one like the current root, so a row that
    /// still names an old library can never remove that library's own
    /// folders. A list, not one value: a later milestone adds several
    /// library folders. Absent in an older config (empty), and not written
    /// while empty, so such a config round-trips unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub former_library_paths: Vec<String>,
    /// The old "Use without a server" flag. Read only by the one-time
    /// RomM storefront migration in [`Config::load`], which clears it, so it
    /// leaves the file on the next save. Nothing else reads or sets it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub offline: bool,
    /// The GRID-managed umu-launcher, `None` until one is installed. A TOML
    /// table, so it must stay after every scalar key in this struct; not
    /// written while `None`, so an older config round-trips unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub umu_launcher: Option<UmuLauncherInstall>,
    /// Desktop shell appearance. A TOML table, so it must stay after every
    /// scalar key in this struct.
    #[serde(default)]
    pub ui: UiSettings,
    /// First-run emulator setup (`launch::setup`). A TOML table, so it stays
    /// after every scalar key too.
    #[serde(default)]
    pub setup: SetupState,
    /// Game backups (`[backup]`): the firmware default and the drives GRID
    /// has set up. A TOML table, so it stays after every scalar key too.
    #[serde(default)]
    pub backup: BackupSettings,
    /// External game stores (`[stores]`). A TOML table, so it stays after
    /// every scalar key too; not written while it holds only defaults.
    #[serde(default, skip_serializing_if = "StoresConfig::is_default")]
    pub stores: StoresConfig,
    /// Unknown keys survive load/save round trips for forward compatibility.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

fn default_true() -> bool {
    true
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn default_upload_delay_seconds() -> u64 {
    3
}

fn default_save_retention_limit() -> u32 {
    10
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 1,
            server_url: String::new(),
            username: String::new(),
            library_path: String::new(),
            emulators: Vec::new(),
            default_emulators: BTreeMap::new(),
            retroarch_cores: BTreeMap::new(),
            launch_args: String::new(),
            retroachievements_username: String::new(),
            auto_cloud_save_download_on_launch: true,
            auto_cloud_save_upload_on_exit: true,
            auto_cloud_save_skip_download_if_local_newer: true,
            auto_cloud_save_upload_delay_seconds: 3,
            cloud_save_retention_limit: default_save_retention_limit(),
            cloud_retention_default_migrated: true,
            background_fade_inverted: true,
            romm_store_migrated: true,
            cloud_sync_state: toml::value::Table::new(),
            native_manual_save_paths: BTreeMap::new(),
            native_removed_save_paths: BTreeMap::new(),
            native_pcgw_save_paths: BTreeMap::new(),
            default_compat_tool: String::new(),
            compat_tool_installs: Vec::new(),
            debug_prints: true,
            library_layout_version: 0,
            former_library_paths: Vec::new(),
            offline: false,
            umu_launcher: None,
            ui: UiSettings::default(),
            setup: SetupState::default(),
            backup: BackupSettings::default(),
            stores: StoresConfig::default(),
            extra: BTreeMap::new(),
        }
    }
}

/// Test/portable override: when `GRID_LAUNCHER_DATA_DIR` is set and
/// non-empty, all app state (config.toml, grid-launcher.db, covers/) lives
/// under it. Trims whitespace; unset, empty, or whitespace-only yields
/// `None` so callers fall back to the platform `ProjectDirs` location.
pub fn data_dir_override() -> Option<PathBuf> {
    let value = std::env::var("GRID_LAUNCHER_DATA_DIR").ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

impl Config {
    pub fn default_path() -> PathBuf {
        if let Some(dir) = data_dir_override() {
            return dir.join("config.toml");
        }
        directories::ProjectDirs::from("io.github", "Sixdd6", "grid-launcher")
            .expect("home directory must exist")
            .config_dir()
            .join("config.toml")
    }

    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let mut config = match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.into()),
        };
        // Filter out emulators with blank names
        config.emulators.retain(|e| !e.name.trim().is_empty());
        config.migrate_retention_default();
        config.migrate_background_fade();
        config.migrate_romm_store();
        Ok(config)
    }

    /// One-time migration to RomM as a storefront (romm-storefront-plan
    /// 0.4). A connected user keeps probing at startup and never sees the
    /// welcome; an offline user ("Use without a server") goes straight to
    /// the shell with RomM not connected, and nothing reads the keyring.
    /// The marker persists with the next [`Config::save`], and `offline`
    /// is cleared so it leaves the file then.
    fn migrate_romm_store(&mut self) {
        if self.romm_store_migrated {
            return;
        }
        let has_server = !self.server_url.trim().is_empty();
        self.stores.romm.connected = !self.offline && has_server;
        self.setup.welcomed = self.offline || (has_server && !self.library_path.trim().is_empty());
        self.offline = false;
        self.romm_store_migrated = true;
    }

    /// Q9 one-time migration: a stored `cloud_save_retention_limit` of 3
    /// (the old default) without the marker becomes 10. The marker is set
    /// for every value, so the check runs once: it persists with the next
    /// [`Config::save`], and a user who later chooses 3 keeps 3.
    fn migrate_retention_default(&mut self) {
        if self.cloud_retention_default_migrated {
            return;
        }
        if self.cloud_save_retention_limit == 3 {
            self.cloud_save_retention_limit = default_save_retention_limit();
        }
        self.cloud_retention_default_migrated = true;
    }

    /// One-time migration of `ui.background_fade` from the art's opacity
    /// (0–60, 0 = off) to its fade (0–100, 100 = off): opacity `v` becomes
    /// fade `100 - v`, so the art looks the same, and off stays off. The
    /// marker persists with the next [`Config::save`].
    fn migrate_background_fade(&mut self) {
        if self.background_fade_inverted {
            return;
        }
        let opacity = self.ui.background_fade.min(60);
        self.ui.background_fade = if opacity == 0 { 100 } else { 100 - opacity };
        self.background_fade_inverted = true;
    }

    /// Atomic + durable: write `<path>.tmp`, fsync it, then rename over the
    /// target.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("toml.tmp");
        let text = toml::to_string_pretty(self)?;
        // fsync the tmp file before renaming: a rename alone can land in the
        // directory while the file's contents are still only in the page
        // cache, so a crash would leave an empty/truncated config.
        let mut file = File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_settings_default_to_system_and_a_50_percent_fade() {
        let ui = UiSettings::default();
        assert_eq!(ui.theme, "system");
        assert_eq!(ui.background_fade, 50);
        assert_eq!(ui.background_blur, 2);
        assert_eq!(Config::default().ui, ui);
    }

    #[test]
    fn a_config_written_before_the_ui_table_existed_loads_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\nserver_url = \"https://romm.example\"\n",
        )
        .unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.theme, "system");
        assert_eq!(loaded.ui.background_fade, 50);
        assert_eq!(loaded.ui.background_blur, 2);
    }

    #[test]
    fn ui_settings_round_trip_through_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            ui: UiSettings {
                theme: "dark".to_string(),
                background_fade: 60,
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[ui]"), "written config:\n{written}");
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.theme, "dark");
        assert_eq!(loaded.ui.background_fade, 60);
    }

    #[test]
    fn a_config_without_debug_prints_loads_true_and_save_writes_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "schema_version = 1\n").unwrap();
        let loaded = Config::load(&path).unwrap();
        assert!(loaded.debug_prints);

        let off = Config {
            debug_prints: false,
            ..Default::default()
        };
        off.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("debug_prints = false"),
            "written config:\n{text}"
        );
        assert!(!Config::load(&path).unwrap().debug_prints);
    }

    #[test]
    fn round_trips_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            schema_version: 1,
            server_url: "https://romm.example".into(),
            username: "six".into(),
            library_path: String::new(),
            emulators: Vec::new(),
            default_emulators: BTreeMap::new(),
            retroarch_cores: BTreeMap::new(),
            launch_args: String::new(),
            retroachievements_username: String::new(),
            extra: Default::default(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), cfg);
    }

    #[test]
    fn missing_file_yields_default() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::load(&dir.path().join("nope.toml")).unwrap();
        assert_eq!(cfg.schema_version, 1);
        assert_eq!(cfg.server_url, "");
    }

    #[test]
    fn preserves_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\nserver_url = \"s\"\nusername = \"u\"\nfuture_key = \"kept\"\n",
        )
        .unwrap();
        let cfg = Config::load(&path).unwrap();
        cfg.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("future_key"));
    }

    #[test]
    fn backup_settings_default_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "schema_version = 1\n").unwrap();
        let loaded = Config::load(&path).unwrap();
        assert!(!loaded.offline);
        assert!(loaded.backup.include_firmware);
        assert!(loaded.backup.drives.is_empty());
        assert_eq!(loaded.backup, Config::default().backup);

        // A `[backup]` table without `include_firmware` still defaults it on.
        std::fs::write(&path, "schema_version = 1\n[backup]\n").unwrap();
        assert!(Config::load(&path).unwrap().backup.include_firmware);
    }

    #[test]
    fn backup_settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            backup: BackupSettings {
                include_firmware: false,
                drives: vec![RememberedDrive {
                    mount: "/run/media/samm/SAMSUNG T7".into(),
                    name: "Couch kit".into(),
                    label: "SAMSUNG T7".into(),
                    fs: "exFAT".into(),
                    total_bytes: 1_000_204_886_016,
                    game_count: 12,
                    last_seen: "2026-11-09T10:00:00Z".into(),
                }],
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[backup]"), "written:\n{written}");
        assert!(written.contains("[[backup.drives]]"), "written:\n{written}");
        assert_eq!(Config::load(&path).unwrap(), cfg);
    }

    #[test]
    fn stores_default_and_are_not_written_while_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "schema_version = 1\n").unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.stores, StoresConfig::default());
        assert!(!loaded.stores.gog.connected);
        assert!(loaded.stores.gog.cloud_saves, "cloud saves default on");
        assert_eq!(loaded.stores.gog.install_dir, "");
        assert!(!loaded.stores.epic.connected);
        assert!(
            loaded.stores.epic.cloud_saves,
            "Epic cloud saves default on"
        );
        assert_eq!(loaded.stores.epic.install_dir, "");
        assert_eq!(loaded.stores.amazon, AmazonConfig::default());
        assert_eq!(loaded.stores.steam, SteamConfig::default());
        loaded.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("stores"), "written:\n{written}");

        // A `[stores.gog]` table without `cloud_saves` still defaults it on.
        std::fs::write(
            &path,
            "schema_version = 1\n[stores.gog]\nconnected = true\n",
        )
        .unwrap();
        let loaded = Config::load(&path).unwrap();
        assert!(loaded.stores.gog.connected);
        assert!(loaded.stores.gog.cloud_saves);
    }

    #[test]
    fn stores_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            stores: StoresConfig {
                gog: GogConfig {
                    connected: true,
                    username: "geralt".into(),
                    install_dir: "/games/GOG".into(),
                    cloud_saves: false,
                },
                epic: EpicConfig::default(),
                amazon: AmazonConfig::default(),
                steam: SteamConfig::default(),
                romm: RommConfig::default(),
                itch: ItchConfig::default(),
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[stores.gog]"), "written:\n{written}");
        assert!(
            !written.contains("epic"),
            "a default Epic is not written:\n{written}"
        );
        assert!(
            !written.contains("amazon"),
            "a default Amazon is not written:\n{written}"
        );
        assert!(
            !written.to_lowercase().contains("token"),
            "written:\n{written}"
        );
        assert_eq!(Config::load(&path).unwrap(), cfg);

        let cfg = Config {
            stores: StoresConfig {
                epic: EpicConfig {
                    connected: true,
                    username: "SamPlays".into(),
                    install_dir: String::new(),
                    cloud_saves: false,
                },
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[stores.epic]"), "written:\n{written}");
        assert!(
            !written.to_lowercase().contains("token"),
            "written:\n{written}"
        );
        assert_eq!(Config::load(&path).unwrap(), cfg);

        let cfg = Config {
            stores: StoresConfig {
                amazon: AmazonConfig {
                    connected: true,
                    username: "sam.plays".into(),
                    install_dir: "/games/Amazon Games".into(),
                },
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[stores.amazon]"), "written:\n{written}");
        assert!(!written.contains("epic"), "written:\n{written}");
        assert!(!written.contains("steam"), "written:\n{written}");
        assert!(
            !written.to_lowercase().contains("token"),
            "written:\n{written}"
        );
        assert_eq!(Config::load(&path).unwrap(), cfg);

        let cfg = Config {
            stores: StoresConfig {
                itch: ItchConfig {
                    connected: true,
                    username: "frogdev".into(),
                    profile_id: 4242,
                    signed_in_with: "browser".into(),
                    browser_scopes: "profile:me profile:owned game:view:uploads".into(),
                    install_dir: "/games/itch.io".into(),
                },
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[stores.itch]"), "written:\n{written}");
        assert!(!written.contains("amazon"), "written:\n{written}");
        for word in ["token", "api_key", "secret", "verifier"] {
            assert!(
                !written.to_lowercase().contains(word),
                "{word} in written:\n{written}"
            );
        }
        assert_eq!(Config::load(&path).unwrap(), cfg);

        let cfg = Config {
            stores: StoresConfig {
                steam: SteamConfig {
                    connected: true,
                    steam_id: "76561198000000001".into(),
                    persona: "SamPlays".into(),
                },
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[stores.steam]"), "written:\n{written}");
        assert!(
            !written.to_lowercase().contains("key"),
            "no key field, ever:\n{written}"
        );
        assert_eq!(Config::load(&path).unwrap(), cfg);
    }

    #[test]
    fn save_leaves_no_tmp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        Config::default().save(&path).unwrap();
        assert!(!dir.path().join("config.toml.tmp").exists());
        assert!(path.exists());
    }

    #[test]
    fn library_layout_version_defaults_to_zero_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "schema_version = 1\n").unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.library_layout_version, 0);

        let cfg = Config {
            library_layout_version: 1,
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let ui_pos = text.find("[ui]").expect("written config:\n{text}");
        let field_pos = text
            .find("library_layout_version = 1")
            .unwrap_or_else(|| panic!("written config:\n{text}"));
        assert!(field_pos < ui_pos, "written config:\n{text}");
        assert_eq!(Config::load(&path).unwrap().library_layout_version, 1);
    }

    /// Q2: `former_library_paths` is absent from an older config (empty),
    /// is not written while empty, and round-trips in order once set.
    #[test]
    fn former_library_paths_default_empty_and_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "schema_version = 1\n").unwrap();
        let loaded = Config::load(&path).unwrap();
        assert!(loaded.former_library_paths.is_empty());
        loaded.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("former_library_paths"), "{text}");

        let cfg = Config {
            former_library_paths: vec!["/old/one".into(), "/old/two".into()],
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let ui_pos = text.find("[ui]").expect("written config has a [ui] table");
        let field_pos = text
            .find("former_library_paths")
            .unwrap_or_else(|| panic!("written config:\n{text}"));
        assert!(field_pos < ui_pos, "written config:\n{text}");
        assert_eq!(
            Config::load(&path).unwrap().former_library_paths,
            vec!["/old/one".to_string(), "/old/two".to_string()]
        );
    }

    #[test]
    fn library_path_defaults_to_empty() {
        let cfg = Config::default();
        assert_eq!(cfg.library_path, "");
    }

    #[test]
    fn library_path_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            schema_version: 1,
            server_url: "https://romm.example".into(),
            username: "six".into(),
            library_path: "/path/to/library".into(),
            emulators: Vec::new(),
            default_emulators: BTreeMap::new(),
            retroarch_cores: BTreeMap::new(),
            launch_args: String::new(),
            retroachievements_username: String::new(),
            extra: Default::default(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.library_path, "/path/to/library");
    }

    #[test]
    fn library_path_field_not_in_extra() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\nserver_url = \"s\"\nusername = \"u\"\nlibrary_path = \"/lib\"\nfuture_key = \"kept\"\n",
        )
        .unwrap();
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.library_path, "/lib");
        assert!(!cfg.extra.contains_key("library_path"));
        assert!(cfg.extra.contains_key("future_key"));
    }

    #[test]
    fn emulator_array_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let emulators = vec![
            EmulatorEntry {
                name: "emulator1".into(),
                path: "/path/to/emu1".into(),
                args: "--arg1 --arg2".into(),
                ..Default::default()
            },
            EmulatorEntry {
                name: "emulator2".into(),
                path: "/path/to/emu2".into(),
                args: String::new(),
                ..Default::default()
            },
        ];
        let cfg = Config {
            schema_version: 1,
            server_url: String::new(),
            username: String::new(),
            library_path: String::new(),
            emulators,
            default_emulators: BTreeMap::new(),
            retroarch_cores: BTreeMap::new(),
            launch_args: String::new(),
            retroachievements_username: String::new(),
            extra: BTreeMap::new(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.emulators.len(), 2);
        assert_eq!(loaded.emulators[0].name, "emulator1");
        assert_eq!(loaded.emulators[0].path, "/path/to/emu1");
        assert_eq!(loaded.emulators[0].args, "--arg1 --arg2");
        assert_eq!(loaded.emulators[1].name, "emulator2");
        assert_eq!(loaded.emulators[1].path, "/path/to/emu2");
        assert_eq!(loaded.emulators[1].args, "");
    }

    #[test]
    fn emulator_entry_without_source_fields_writes_no_source_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            schema_version: 1,
            server_url: String::new(),
            username: String::new(),
            library_path: String::new(),
            emulators: vec![EmulatorEntry {
                name: "emulator1".into(),
                path: "/path/to/emu1".into(),
                args: "--arg1 --arg2".into(),
                ..Default::default()
            }],
            default_emulators: BTreeMap::new(),
            retroarch_cores: BTreeMap::new(),
            launch_args: String::new(),
            retroachievements_username: String::new(),
            extra: BTreeMap::new(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("source_id"));
        assert!(!written.contains("source_provider"));
        assert!(!written.contains("source_owner"));
        assert!(!written.contains("source_repo"));
        assert!(!written.contains("source_release_tag"));
    }

    #[test]
    fn emulator_entry_source_fields_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            schema_version: 1,
            server_url: String::new(),
            username: String::new(),
            library_path: String::new(),
            emulators: vec![EmulatorEntry {
                name: "PCSX2".into(),
                path: "/path/to/pcsx2".into(),
                args: String::new(),
                source_id: "PCSX2/pcsx2".into(),
                source_provider: "github".into(),
                source_owner: "PCSX2".into(),
                source_repo: "pcsx2".into(),
                source_release_tag: "v2.1.0".into(),
                ..Default::default()
            }],
            default_emulators: BTreeMap::new(),
            retroarch_cores: BTreeMap::new(),
            launch_args: String::new(),
            retroachievements_username: String::new(),
            extra: BTreeMap::new(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        let entry = &loaded.emulators[0];
        assert_eq!(entry.source_id, "PCSX2/pcsx2");
        assert_eq!(entry.source_provider, "github");
        assert_eq!(entry.source_owner, "PCSX2");
        assert_eq!(entry.source_repo, "pcsx2");
        assert_eq!(entry.source_release_tag, "v2.1.0");
    }

    #[test]
    fn config_round_trips_the_five_new_emulator_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            emulators: vec![EmulatorEntry {
                name: "RetroArch".into(),
                path: "/x/retroarch".into(),
                args: "-L %core% %rom%".into(),
                save_strategy: "folder".into(),
                ignore_files: "thumbs.db".into(),
                ignore_extensions: ".jpg;\n.png".into(),
                save_paths: "~/saves;\n~/more".into(),
                state_paths: "~/states".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        let entry = &loaded.emulators[0];
        assert_eq!(entry.save_strategy, "folder");
        assert_eq!(entry.ignore_files, "thumbs.db");
        assert_eq!(entry.ignore_extensions, ".jpg;\n.png");
        assert_eq!(entry.save_paths, "~/saves;\n~/more");
        assert_eq!(entry.state_paths, "~/states");
    }

    #[test]
    fn config_without_the_new_fields_writes_no_new_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            emulators: vec![EmulatorEntry {
                name: "emulator1".into(),
                path: "/path/to/emu1".into(),
                args: "--arg1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        // Match the field as a TOML key assignment (`"\n<key> ="`), not a
        // bare substring: `native_manual_save_paths` (added alongside the
        // other new Config-level fields) legitimately contains "save_paths"
        // as a substring, which a bare `contains` would false-positive on.
        for key in [
            "save_strategy",
            "ignore_files",
            "ignore_extensions",
            "save_paths",
            "state_paths",
        ] {
            let needle = format!("\n{key} =");
            assert!(!written.contains(&needle), "unexpected {key} in {written}");
        }
    }

    #[test]
    fn config_round_trips_retroachievements_username() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            retroachievements_username: "sixdd6".into(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.retroachievements_username, "sixdd6");
        assert!(!loaded.extra.contains_key("retroachievements_username"));
    }

    #[test]
    fn blank_name_emulator_dropped_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\n[[emulators]]\nname = \"valid\"\npath = \"/path\"\nargs = \"\"\n[[emulators]]\nname = \"\"\npath = \"/path\"\nargs = \"\"\n[[emulators]]\nname = \"   \"\npath = \"/path\"\nargs = \"\"\n",
        )
        .unwrap();
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.emulators.len(), 1);
        assert_eq!(cfg.emulators[0].name, "valid");
    }

    #[test]
    fn native_removed_save_paths_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut removed = BTreeMap::new();
        removed.insert(
            "my game|windows".to_string(),
            vec!["%APPDATA%\\MyGame\\saves".to_string()],
        );
        let cfg = Config {
            native_removed_save_paths: removed,
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(
            loaded.native_removed_save_paths.get("my game|windows"),
            Some(&vec!["%APPDATA%\\MyGame\\saves".to_string()])
        );
    }

    #[test]
    fn native_pcgw_save_paths_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut pcgw = BTreeMap::new();
        pcgw.insert(
            "My Game__manual".to_string(),
            vec!["%APPDATA%\\MyGame\\saves".to_string()],
        );
        let cfg = Config {
            native_pcgw_save_paths: pcgw,
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(
            loaded.native_pcgw_save_paths.get("My Game__manual"),
            Some(&vec!["%APPDATA%\\MyGame\\saves".to_string()])
        );
    }

    #[test]
    fn native_pcgw_save_paths_defaults_to_empty_for_an_older_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "schema_version = 1\n").unwrap();
        let cfg = Config::load(&path).unwrap();
        assert!(cfg.native_pcgw_save_paths.is_empty());
    }

    #[test]
    fn native_removed_save_paths_defaults_to_empty_for_an_older_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "schema_version = 1\n").unwrap();
        let cfg = Config::load(&path).unwrap();
        assert!(cfg.native_removed_save_paths.is_empty());
    }

    #[test]
    fn default_emulators_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut default_emulators = BTreeMap::new();
        default_emulators.insert("n64".into(), "mupen64plus".into());
        default_emulators.insert("snes".into(), "snes9x".into());
        let cfg = Config {
            schema_version: 1,
            server_url: String::new(),
            username: String::new(),
            library_path: String::new(),
            emulators: Vec::new(),
            default_emulators,
            retroarch_cores: BTreeMap::new(),
            launch_args: String::new(),
            retroachievements_username: String::new(),
            extra: BTreeMap::new(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(
            loaded.default_emulators.get("n64").map(|s| s.as_str()),
            Some("mupen64plus")
        );
        assert_eq!(
            loaded.default_emulators.get("snes").map(|s| s.as_str()),
            Some("snes9x")
        );
    }

    #[test]
    fn retroarch_cores_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut retroarch_cores = BTreeMap::new();
        retroarch_cores.insert("n64".into(), "mupen64plus_next".into());
        retroarch_cores.insert("gba".into(), "mgba".into());
        let cfg = Config {
            schema_version: 1,
            server_url: String::new(),
            username: String::new(),
            library_path: String::new(),
            emulators: Vec::new(),
            default_emulators: BTreeMap::new(),
            retroarch_cores,
            launch_args: String::new(),
            retroachievements_username: String::new(),
            extra: BTreeMap::new(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(
            loaded.retroarch_cores.get("n64").map(|s| s.as_str()),
            Some("mupen64plus_next")
        );
        assert_eq!(
            loaded.retroarch_cores.get("gba").map(|s| s.as_str()),
            Some("mgba")
        );
    }

    #[test]
    fn launch_args_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            schema_version: 1,
            server_url: String::new(),
            username: String::new(),
            library_path: String::new(),
            emulators: Vec::new(),
            default_emulators: BTreeMap::new(),
            retroarch_cores: BTreeMap::new(),
            launch_args: "--fullscreen --no-menu".into(),
            retroachievements_username: String::new(),
            extra: BTreeMap::new(),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.launch_args, "--fullscreen --no-menu");
    }

    #[test]
    fn new_fields_not_in_extra() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\nemulators = []\ndefault_emulators = {}\nretroarch_cores = {}\nlaunch_args = \"\"\nfuture_key = \"kept\"\n",
        )
        .unwrap();
        let cfg = Config::load(&path).unwrap();
        assert!(!cfg.extra.contains_key("emulators"));
        assert!(!cfg.extra.contains_key("default_emulators"));
        assert!(!cfg.extra.contains_key("retroarch_cores"));
        assert!(!cfg.extra.contains_key("launch_args"));
        assert!(cfg.extra.contains_key("future_key"));
    }

    #[test]
    fn config_defaults_for_the_seven_new_fields() {
        let cfg = Config::default();
        assert!(cfg.auto_cloud_save_download_on_launch);
        assert!(cfg.auto_cloud_save_upload_on_exit);
        assert!(cfg.auto_cloud_save_skip_download_if_local_newer);
        assert_eq!(cfg.auto_cloud_save_upload_delay_seconds, 3);
        assert_eq!(cfg.cloud_save_retention_limit, 10);
        assert!(cfg.cloud_sync_state.is_empty());
        assert!(cfg.native_manual_save_paths.is_empty());
    }

    #[test]
    fn seven_new_fields_round_trip_and_preserve_unknown_cloud_sync_state_junk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut native_manual_save_paths = BTreeMap::new();
        native_manual_save_paths.insert(
            "Chrono Trigger__manual".to_string(),
            vec!["/mnt/saves/ct".to_string()],
        );
        let cfg = Config {
            auto_cloud_save_download_on_launch: false,
            auto_cloud_save_upload_on_exit: false,
            auto_cloud_save_skip_download_if_local_newer: false,
            auto_cloud_save_upload_delay_seconds: 45,
            cloud_save_retention_limit: 7,
            native_manual_save_paths,
            ..Default::default()
        };
        cfg.save(&path).unwrap();

        // Simulate foreign/future junk landing in cloud_sync_state between
        // saves: an entry with an extra unknown key alongside known ones,
        // and a wrong-typed field. A plain load/save round trip must
        // preserve it byte-for-byte — only `normalize_sync_state` (a
        // read-side transform, not part of Config::load/save) is tolerant.
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str(
            "\n[cloud_sync_state.\"rom:abc\"]\nlast_downloaded_save_id = \"srv-1\"\nfrom_the_future = \"kept\"\nlast_server_timestamp = \"not-a-number\"\n",
        );
        std::fs::write(&path, &text).unwrap();

        let loaded = Config::load(&path).unwrap();
        assert!(!loaded.auto_cloud_save_download_on_launch);
        assert!(!loaded.auto_cloud_save_upload_on_exit);
        assert!(!loaded.auto_cloud_save_skip_download_if_local_newer);
        assert_eq!(loaded.auto_cloud_save_upload_delay_seconds, 45);
        assert_eq!(loaded.cloud_save_retention_limit, 7);
        assert_eq!(
            loaded
                .native_manual_save_paths
                .get("Chrono Trigger__manual")
                .map(|v| v.as_slice()),
            Some(["/mnt/saves/ct".to_string()].as_slice())
        );

        loaded.save(&path).unwrap();
        let rewritten = std::fs::read_to_string(&path).unwrap();
        assert!(
            rewritten.contains("from_the_future"),
            "unknown field in a sync-state entry round-trips"
        );
        assert!(
            rewritten.contains("not-a-number"),
            "wrong-typed field round-trips raw, unnormalized"
        );
        assert!(!loaded.extra.contains_key("cloud_sync_state"));
    }

    #[test]
    fn compat_tool_config_defaults() {
        let cfg = Config::default();
        assert_eq!(cfg.default_compat_tool, "");
        assert!(cfg.compat_tool_installs.is_empty());
    }

    #[test]
    fn config_without_compat_tool_fields_writes_no_new_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            emulators: vec![EmulatorEntry {
                name: "emulator1".into(),
                path: "/path/to/emu1".into(),
                args: "--arg1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("\ndefault_compat_tool ="));
        assert!(!written.contains("\ncompat_tool_installs"));
    }

    #[test]
    fn compat_tool_install_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            default_compat_tool: "GE-Proton".into(),
            compat_tool_installs: vec![CompatToolInstall {
                name: "GE-Proton".into(),
                path: "/home/six/.local/share/compat-tools/GE-Proton9-20".into(),
                source_id: "GloriousEggroll/proton-ge-custom".into(),
                release_tag: "GE-Proton9-20".into(),
            }],
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.default_compat_tool, "GE-Proton");
        assert_eq!(loaded.compat_tool_installs.len(), 1);
        let install = &loaded.compat_tool_installs[0];
        assert_eq!(install.name, "GE-Proton");
        assert_eq!(
            install.path,
            "/home/six/.local/share/compat-tools/GE-Proton9-20"
        );
        assert_eq!(install.source_id, "GloriousEggroll/proton-ge-custom");
        assert_eq!(install.release_tag, "GE-Proton9-20");
    }

    #[test]
    fn a_config_without_a_umu_launcher_writes_no_table() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config::default();
        assert!(cfg.umu_launcher.is_none());
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            !written.contains("umu_launcher"),
            "written config:\n{written}"
        );
    }

    #[test]
    fn umu_launcher_install_round_trips_next_to_the_scalar_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            library_layout_version: 1,
            umu_launcher: Some(UmuLauncherInstall {
                path: "/data/compat-tools/umu-launcher/umu/umu-run".into(),
                release_tag: "1.4.4".into(),
            }),
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.contains("[umu_launcher]"),
            "written config:\n{written}"
        );
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.library_layout_version, 1);
        let umu = loaded.umu_launcher.expect("the umu-launcher record loads");
        assert_eq!(umu.path, "/data/compat-tools/umu-launcher/umu/umu-run");
        assert_eq!(umu.release_tag, "1.4.4");
        assert!(!loaded.extra.contains_key("umu_launcher"));
    }

    #[test]
    fn card_sizes_default_to_medium_for_both_views() {
        let ui = UiSettings::default();
        assert_eq!(ui.card_size_library, "medium");
        assert_eq!(ui.card_size_server, "medium");
    }

    #[test]
    fn a_ui_table_written_before_the_card_sizes_existed_loads_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\n\n[ui]\ntheme = \"dark\"\nbackground_fade = 40\n",
        )
        .unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.theme, "dark");
        // An old opacity of 40 is a fade of 60 (`migrate_background_fade`).
        assert_eq!(loaded.ui.background_fade, 60);
        assert_eq!(loaded.ui.card_size_library, "medium");
        assert_eq!(loaded.ui.card_size_server, "medium");
        assert_eq!(loaded.ui.card_labels, "always");
        assert_eq!(loaded.ui.card_display, "rows");
        assert_eq!(loaded.ui.tv_card_size, "medium");
        assert_eq!(loaded.ui.tv_card_labels, "always");
        assert!(
            loaded.ui.hardware_acceleration,
            "GPU rendering is on unless turned off"
        );
    }

    /// A `[ui]` table written before the blur setting existed loads the
    /// default rather than failing: `background_blur` is `serde(default)`.
    #[test]
    fn a_ui_table_written_before_the_blur_existed_loads_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\n\n[ui]\ntheme = \"dark\"\nbackground_fade = 40\n",
        )
        .unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.background_blur, 2);
    }

    #[test]
    fn the_background_blur_round_trips_through_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            ui: UiSettings {
                background_blur: 30,
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.contains("background_blur"),
            "written config:\n{written}"
        );
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.background_blur, 30);
    }

    #[test]
    fn card_sizes_round_trip_through_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            ui: UiSettings {
                theme: "system".to_string(),
                background_fade: 50,
                background_blur: 2,
                card_size_library: "large".to_string(),
                card_size_server: "small".to_string(),
                card_labels: "hover".to_string(),
                card_display: "columns".to_string(),
                hardware_acceleration: false,
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.card_size_library, "large");
        assert_eq!(loaded.ui.card_size_server, "small");
        assert_eq!(loaded.ui.card_labels, "hover");
        assert_eq!(loaded.ui.card_display, "columns");
        assert!(!loaded.ui.hardware_acceleration);
    }

    /// TV mode's own card size and game labels are stored apart from the
    /// desktop's: each round-trips without touching the other mode's keys
    /// (user decision 2026-11-14).
    #[test]
    fn tv_card_size_and_labels_round_trip_apart_from_the_desktop_keys() {
        let ui = UiSettings::default();
        assert_eq!(ui.tv_card_size, "medium");
        assert_eq!(ui.tv_card_labels, "always");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let cfg = Config {
            ui: UiSettings {
                tv_card_size: "large".to_string(),
                tv_card_labels: "focus".to_string(),
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.contains("tv_card_size = \"large\"")
                && written.contains("tv_card_labels = \"focus\""),
            "written config:\n{written}"
        );
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.tv_card_size, "large");
        assert_eq!(loaded.ui.tv_card_labels, "focus");
        assert_eq!(loaded.ui.card_size_library, "medium");
        assert_eq!(loaded.ui.card_size_server, "medium");
        assert_eq!(loaded.ui.card_labels, "always");
    }

    /// The TV mode keys and Open GRID on round-trip, the assignment map as a
    /// `[ui.tv_assignments]` table after the scalar `[ui]` keys.
    #[test]
    fn open_on_and_the_tv_keys_round_trip_through_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut assignments = BTreeMap::new();
        assignments.insert(
            "030000005e0400000b0b000000000000".to_string(),
            "nintendo".to_string(),
        );
        assignments.insert(
            "050000007e0500000920000001800000".to_string(),
            "xbox".to_string(),
        );
        let cfg = Config {
            ui: UiSettings {
                open_on: "library".to_string(),
                tv_prompts: "8bitdo".to_string(),
                tv_welcomed: true,
                video_volume: 80,
                tv_assignments: assignments.clone(),
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.contains("[ui.tv_assignments]"),
            "written config:\n{written}"
        );
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.open_on, "library");
        assert_eq!(loaded.ui.tv_prompts, "8bitdo");
        assert!(loaded.ui.tv_welcomed);
        assert_eq!(loaded.ui.video_volume, 80);
        assert_eq!(loaded.ui.tv_assignments, assignments);
    }

    /// A `[ui]` table written before Open GRID on and TV mode existed loads
    /// the defaults, and an empty assignment map writes no table.
    #[test]
    fn a_ui_table_without_the_tv_keys_loads_their_defaults() {
        let loaded = load_text("schema_version = 1\n\n[ui]\ntheme = \"dark\"\n");
        assert_eq!(loaded.ui.open_on, "automatic");
        assert_eq!(loaded.ui.tv_prompts, "match");
        assert!(!loaded.ui.tv_welcomed);
        assert_eq!(loaded.ui.video_volume, 50);
        assert!(loaded.ui.tv_assignments.is_empty());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        Config::default().save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            !written.contains("tv_assignments"),
            "written config:\n{written}"
        );
        assert!(
            written.contains("open_on = \"automatic\""),
            "written config:\n{written}"
        );
    }

    /// The rail's closed groups round-trip as an inline list among the
    /// scalar `[ui]` keys, ahead of the assignments table, unknown ids kept.
    #[test]
    fn rail_closed_round_trips_with_unknown_ids() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut assignments = BTreeMap::new();
        assignments.insert("abc".to_string(), "xbox".to_string());
        let cfg = Config {
            ui: UiSettings {
                rail_closed: vec![
                    "gog".to_string(),
                    "drives".to_string(),
                    "future-store".to_string(),
                ],
                tv_assignments: assignments,
                ..Default::default()
            },
            ..Default::default()
        };
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        let list = written
            .find("rail_closed = [")
            .expect("written config has the list");
        let table = written.find("[ui.tv_assignments]").unwrap();
        assert!(list < table, "written config:\n{written}");
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.ui.rail_closed, vec!["gog", "drives", "future-store"]);
    }

    /// An older config (no key) and an empty list both mean every group
    /// open; an empty list writes no key.
    #[test]
    fn a_missing_rail_closed_loads_empty_and_an_empty_one_writes_nothing() {
        let loaded = load_text("schema_version = 1\n\n[ui]\ntheme = \"dark\"\n");
        assert!(loaded.ui.rail_closed.is_empty());
        assert_eq!(loaded.ui.theme, "dark");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        Config::default().save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            !written.contains("rail_closed"),
            "written config:\n{written}"
        );
    }

    /// A value that isn't a list of strings reads as empty and the rest of
    /// the config still loads.
    #[test]
    fn a_malformed_rail_closed_reads_as_empty_without_failing_the_load() {
        for value in [
            "\"gog\"",
            "3",
            "[1, 2]",
            "[\"gog\", 2]",
            "{ gog = true }",
            "true",
        ] {
            let loaded = load_text(&format!(
                "schema_version = 1\n\n[ui]\ntheme = \"dark\"\nrail_closed = {value}\nvideo_volume = 70\n"
            ));
            assert!(loaded.ui.rail_closed.is_empty(), "{value}");
            assert_eq!(loaded.ui.theme, "dark", "{value}");
            assert_eq!(loaded.ui.video_volume, 70, "{value}");
        }
    }

    fn load_text(text: &str) -> Config {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, text).unwrap();
        Config::load(&path).unwrap()
    }

    /// The fade used to store the art's opacity (0–60, 0 = off). An old
    /// config converts once, so the art looks the same and off stays off.
    #[test]
    fn an_old_background_opacity_becomes_the_same_looking_fade() {
        for (opacity, fade) in [(50, 50), (30, 70), (60, 40), (1, 99), (0, 100), (90, 40)] {
            let cfg = load_text(&format!(
                "schema_version = 1\n\n[ui]\nbackground_fade = {opacity}\n"
            ));
            assert_eq!(cfg.ui.background_fade, fade, "opacity {opacity}");
            assert!(cfg.background_fade_inverted);
        }
    }

    #[test]
    fn a_converted_fade_is_left_alone() {
        let cfg = load_text(
            "schema_version = 1\nbackground_fade_inverted = true\n\n[ui]\nbackground_fade = 0\n",
        );
        assert_eq!(cfg.ui.background_fade, 0);
    }

    #[test]
    fn a_new_config_needs_no_fade_conversion() {
        let cfg = Config::default();
        assert!(cfg.background_fade_inverted);
        assert_eq!(cfg.ui.background_fade, 50);
    }

    #[test]
    fn the_fade_conversion_runs_once_across_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "schema_version = 1\n\n[ui]\nbackground_fade = 20\n").unwrap();
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.ui.background_fade, 80);
        cfg.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap().ui.background_fade, 80);
    }

    /// Q9: the save retention default is 10 when the key is absent.
    #[test]
    fn save_retention_defaults_to_10_when_absent() {
        let cfg = load_text("schema_version = 1\n");
        assert_eq!(cfg.cloud_save_retention_limit, 10);
        assert!(cfg.cloud_retention_default_migrated);
    }

    /// Q9 one-time migration: a stored 3 (the old default) without the
    /// marker moves to 10 and sets the marker.
    #[test]
    fn stored_old_default_3_moves_to_10_once() {
        let cfg = load_text("schema_version = 1\ncloud_save_retention_limit = 3\n");
        assert_eq!(cfg.cloud_save_retention_limit, 10);
        assert!(cfg.cloud_retention_default_migrated);
    }

    /// Q9: after the migration, a user who sets 3 again keeps 3.
    #[test]
    fn stored_3_with_the_marker_stays_3() {
        let cfg = load_text(
            "schema_version = 1\ncloud_save_retention_limit = 3\ncloud_retention_default_migrated = true\n",
        );
        assert_eq!(cfg.cloud_save_retention_limit, 3);
        assert!(cfg.cloud_retention_default_migrated);
    }

    /// Q9: any other stored value is untouched; the marker is still set.
    #[test]
    fn stored_non_default_value_is_untouched_and_marked() {
        for stored in [0u32, 1, 7, 10] {
            let cfg = load_text(&format!(
                "schema_version = 1\ncloud_save_retention_limit = {stored}\n"
            ));
            assert_eq!(cfg.cloud_save_retention_limit, stored);
            assert!(cfg.cloud_retention_default_migrated);
        }
    }

    /// Q9: the migration result persists through save, so it runs once:
    /// after a save, setting 3 again survives every later load.
    #[test]
    fn migration_persists_and_never_runs_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\ncloud_save_retention_limit = 3\n",
        )
        .unwrap();

        let mut cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.cloud_save_retention_limit, 10);
        cfg.cloud_save_retention_limit = 3;
        cfg.save(&path).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("cloud_retention_default_migrated = true"),
            "{text}"
        );
        assert_eq!(Config::load(&path).unwrap().cloud_save_retention_limit, 3);
    }

    /// A fresh install needs no migration.
    #[test]
    fn default_config_is_already_migrated() {
        let cfg = Config::default();
        assert_eq!(cfg.cloud_save_retention_limit, 10);
        assert!(cfg.cloud_retention_default_migrated);
    }

    /// The dropped state limit key from a pre-release build still loads;
    /// it is kept as an unknown key.
    #[test]
    fn a_stray_state_retention_key_still_loads() {
        let cfg = load_text(
            "schema_version = 1\ncloud_save_retention_limit = 7\ncloud_state_retention_limit = 5\n",
        );
        assert_eq!(cfg.cloud_save_retention_limit, 7);
        assert!(cfg.extra.contains_key("cloud_state_retention_limit"));
    }

    /// RomM storefront migration (plan 0.4): (text, connected, welcomed).
    #[test]
    fn the_romm_store_migration_matrix() {
        let cases = [
            // Connected: a server and a library, not offline.
            (
                "schema_version = 1\nserver_url = \"https://romm.test\"\nusername = \"u\"\nlibrary_path = \"/lib\"\n",
                true,
                true,
            ),
            // Offline ("Use without a server"), with a server stored.
            (
                "schema_version = 1\nserver_url = \"https://romm.test\"\nlibrary_path = \"/lib\"\noffline = true\n",
                false,
                true,
            ),
            // Offline with no server at all.
            (
                "schema_version = 1\nlibrary_path = \"/lib\"\noffline = true\n",
                false,
                true,
            ),
            // Fresh: nothing stored.
            ("schema_version = 1\n", false, false),
            // Partly filled: a server but no library folder yet.
            (
                "schema_version = 1\nserver_url = \"https://romm.test\"\n",
                true,
                false,
            ),
            // Partly filled: a library folder but no server.
            ("schema_version = 1\nlibrary_path = \"/lib\"\n", false, false),
        ];
        for (text, connected, welcomed) in cases {
            let cfg = load_text(text);
            assert_eq!(cfg.stores.romm.connected, connected, "{text}");
            assert_eq!(cfg.setup.welcomed, welcomed, "{text}");
            assert!(!cfg.offline, "{text}");
            assert!(cfg.romm_store_migrated, "{text}");
        }
    }

    #[test]
    fn the_romm_store_migration_runs_once_and_drops_offline_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "schema_version = 1\nserver_url = \"https://romm.test\"\nlibrary_path = \"/lib\"\noffline = true\n",
        )
        .unwrap();
        let cfg = Config::load(&path).unwrap();
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("offline"), "written:\n{written}");
        assert!(
            written.contains("romm_store_migrated = true"),
            "written:\n{written}"
        );
        assert!(written.contains("welcomed = true"), "written:\n{written}");
        // Idempotent: a later load keeps what the user changed since.
        let mut again = Config::load(&path).unwrap();
        assert_eq!(again, cfg);
        again.stores.romm.connected = true;
        again.setup.welcomed = false;
        again.save(&path).unwrap();
        let third = Config::load(&path).unwrap();
        assert!(third.stores.romm.connected);
        assert!(!third.setup.welcomed);
    }

    #[test]
    fn an_already_migrated_config_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut cfg = Config {
            server_url: "https://romm.test".into(),
            username: "player".into(),
            library_path: "/lib".into(),
            ..Default::default()
        };
        cfg.stores.romm.connected = true;
        cfg.setup.welcomed = true;
        cfg.save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[stores.romm]"), "written:\n{written}");
        assert_eq!(Config::load(&path).unwrap(), cfg);
        // A not-connected, not-welcomed config writes neither key.
        Config::default().save(&path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("romm]"), "written:\n{written}");
        // (`ui.tv_welcomed` is TV mode's own first-visit flag.)
        assert!(
            !written.lines().any(|l| l.starts_with("welcomed")),
            "written:\n{written}"
        );
        assert_eq!(Config::load(&path).unwrap(), Config::default());
    }
}

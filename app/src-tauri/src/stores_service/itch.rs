//! itch.io in the app: the itch.io [`StoreBackend`] (`docs/stores-itch-plan.md`
//! Phase 3). grid-core's `stores::itch` does the store work through butlerd;
//! this backend owns what the app adds around it, the way `amazon.rs` does
//! for Amazon:
//!
//! - **butlerd's lifecycle** ([`Butler`]): one `butler daemon` per app
//!   session, started lazily the first time itch.io needs it (the login
//!   check, a sign-in, a refresh, an install), with its database in the
//!   butler tool folder `<data_dir>/stores/butler/` and GRID as its destiny
//!   pid. A dropped connection starts a new one on the next call.
//!   `Meta.Shutdown` on Disconnect and when GRID exits
//!   ([`super::StoresService::shutdown`]).
//! - **the connection state machine**: not connected → waiting for your
//!   browser → completing → connected; expired when butler refuses the saved
//!   login at startup. The system browser signs in (OAuth 2 with PKCE, the
//!   loopback callback on 127.0.0.1:41275); a pasted API key is the
//!   fallback. There is no login window: the generic `store_connect` refuses
//!   itch.io ([`ITCH_SIGNS_IN_IN_BROWSER`]), as Steam's refuses Steam.
//! - the owned list (owned keys + caves, `list::library`), itch.io's
//!   `StoreStatus` and `StoreGame`s, the install dialog's upload list
//!   ([`upload_options`]), the jobs (installs, updates) and uninstalls.
//! - the background `store-notice` cards ([`notice`]).
//!
//! The store calls go through [`ItchApi`], a seam the unit tests fake.
//!
//! Launching needs nothing here: an itch.io row is a plain native row
//! (grid-core's `itch::row`), so the launch router launches it as it is.
//!
//! Secrets: the OAuth code, the PKCE verifier and a pasted API key are
//! [`SecretString`]s that go straight to butler (`Profile.LoginWithOAuthCode`,
//! `Profile.LoginWithAPIKey`); butler keeps the itch credential in its own
//! `butler.db` (the store-token exception in AGENTS.md, extended to butler on
//! 2026-11-28), which Disconnect deletes with the tool folder. GRID's config
//! holds only the profile id and the username. Nothing here logs a code, a
//! key, the authorize URL, or butler's output; every error shown to the user
//! is GRID's (or itch.io's) own words.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use grid_core::config::{Config, ItchConfig};
use grid_core::library::queue::{
    DownloadStatus, DownloadsSnapshot, StoreJob, StoreJobRunner, StoreOp, StoreProgressSink,
};
use grid_core::library::registry::{InstalledGame, Registry};
use grid_core::library::specials::native::LAUNCH_SOURCE_USER;
use grid_core::library::LibraryError;
use grid_core::stores::gog::install::removal_refusal;
use grid_core::stores::itch::auth::{self, ItchAuthError, ItchLogin, CALLBACK_TIMEOUT};
use grid_core::stores::itch::butlerd::{
    self as butlerd, ButlerdError, Client, Daemon, DaemonConfig, Uploads, ITCH_ADDRESS,
};
use grid_core::stores::itch::collections::{self as itch_collections, ItchCollectionEntry};
use grid_core::stores::itch::install::{
    self as itch_install, is_installable, pick_default_upload, upload_platform, ItchInstallRequest,
    ItchJobCtx,
};
use grid_core::stores::itch::installer::looks_like_setup;
use grid_core::stores::itch::launch::{Host, TargetPlatform};
use grid_core::stores::itch::list::{self, ItchGame, ItchHidden};
use grid_core::stores::itch::relink::{self, Relink};
use grid_core::stores::itch::types::{Collection, CollectionGame, Game, Profile, Upload};
use grid_core::stores::itch::update::{self, ItchUpdate};
use grid_core::stores::itch::{
    browser_scopes_cover, ItchMeta, ITCH_CLIENT_ID, ITCH_FOLDER, ITCH_REDIRECT_URI, ITCH_SCOPES,
};
use grid_core::stores::offline::default_prefix;
use grid_core::stores::paths;
use grid_core::stores::tools::{self, StoreTool};
use grid_core::stores::{GameKey, StoreError, StoreKind, SyncMode};
use secrecy::SecretString;
use serde::Serialize;

use super::{default_install_dir, BoxFut, JobCtx, StoreBackend, StoreEvent, StoreShared};
use crate::commands::stores::{
    ItchCard, ItchCollection, ItchCollectionGame, ItchCollectionGames, ItchCollections,
    ItchCollectionsState, ItchGameFacts, ItchHiddenCounts, OwnedState, StoreCloudState,
    StoreConnection, StoreGame, StoreGameSettings, StoreInstallOptions, StoreInstallRequest,
    StoreLibrary, StoreLoginEvent, StoreNotice, StoreSaveConflict, StoreStatus, StoreVersionOption,
    ToolState, ToolStatus,
};
use crate::store_auth::LoginSpec;

/// The store id.
pub const SOURCE: &str = "itch";
const STORE_NAME: &str = "itch.io";
const TOOL_NAME: &str = "butler";
/// `StoreGame.origin` for a game GRID installed through butler.
const ORIGIN: &str = "butler";

/// The generic `store_connect`'s answer: itch.io has no login window.
pub const ITCH_SIGNS_IN_IN_BROWSER: &str =
    "itch.io signs in through your web browser, from Settings \u{203a} Stores.";

/// The install dialog's note on a Windows upload that runs through Proton
/// (the plan's wording).
pub const PROTON_NOTE: &str = "Windows build \u{b7} runs with Proton";

/// What a verify answers: butler has no file check.
pub const NO_VERIFY: &str = "GRID can\u{2019}t verify itch.io games\u{2019} files.";

/// The e2e build's itch.io base URL variable (`e2e/mock-romm/mock-itch.mjs`):
/// the authorize page is `<base>/user/oauth` and butler's `--address`.
#[cfg(feature = "e2e")]
pub const E2E_ITCH_BASE_ENV: &str = "GRID_LAUNCHER_E2E_ITCH_BASE";

/// butler's JSON-RPC error code for "no Internet connection".
const BUTLER_NETWORK_CODE: i64 = 9000;

/// How long GRID waits for butler's graceful stop when it exits.
const EXIT_SHUTDOWN_LIMIT: Duration = Duration::from_secs(6);

/// The machine-readable reasons a sign-in failed: [`ItchLoginError::code`]
/// and the `store-login` event's `code` (the UI words each one itself and
/// shows `message` for [`login_code::OTHER`]).
pub mod login_code {
    /// Another app holds port 41275 (nothing opened).
    pub const PORT_BUSY: &str = "port_busy";
    /// The user didn't allow GRID on itch.io.
    pub const DENIED: &str = "denied";
    /// The browser didn't come back within the wait.
    pub const TIMED_OUT: &str = "timed_out";
    /// itch.io couldn't be reached during a browser sign-in.
    pub const NETWORK: &str = "network";
    /// butler couldn't be installed.
    pub const BUTLER_FAILED: &str = "butler_failed";
    /// itch.io (or GRID's own check) refused a pasted API key.
    pub const KEY_REJECTED: &str = "key_rejected";
    /// itch.io couldn't be reached while checking a pasted API key.
    pub const KEY_NETWORK: &str = "key_network";
    /// GRID stopped waiting for the browser (the `cancelled` outcome).
    pub const CANCELLED: &str = "cancelled";
    /// Anything else: `message` says what.
    pub const OTHER: &str = "other";
}

/// Which way a sign-in went: the `store-login` event's `via`, and what the
/// config keeps as `signed_in_with`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginVia {
    Browser,
    ApiKey,
}

impl LoginVia {
    pub fn as_str(self) -> &'static str {
        match self {
            LoginVia::Browser => "browser",
            LoginVia::ApiKey => "api_key",
        }
    }
}

/// A refused itch.io sign-in command (`itch_open_login_browser`,
/// `itch_login_api_key`): the words the user reads and a [`login_code`] the
/// UI acts on. Never the key, nor any part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItchLoginError {
    pub code: &'static str,
    pub message: String,
}

impl ItchLoginError {
    fn new(code: &'static str, message: impl Into<String>) -> ItchLoginError {
        ItchLoginError {
            code,
            message: message.into(),
        }
    }

    fn other(message: impl Into<String>) -> ItchLoginError {
        ItchLoginError::new(login_code::OTHER, message)
    }
}

/// What the UI acts on when `itch_collections` / `itch_collection_games`
/// refuse ([`ItchCollectionsError::code`]).
pub mod collections_code {
    /// itch.io isn't signed in (or needs signing in again).
    pub const NOT_CONNECTED: &str = "not_connected";
    /// Signed in through the browser: collections need an API key.
    pub const NEEDS_API_KEY: &str = "needs_api_key";
    /// itch.io couldn't be reached.
    pub const NETWORK: &str = "network";
    /// butler is missing or didn't answer.
    pub const BUTLER_FAILED: &str = "butler_failed";
    /// itch.io refused the API key's scope: a limited key (one the itch
    /// app or butler made) that can't read collections.
    pub const KEY_LIMITED: &str = "key_limited";
    /// Anything else (itch.io refused): the message says.
    pub const OTHER: &str = "other";
}

/// A refused collections command: GRID's own fixed words and a
/// [`collections_code`], never butler's or itch.io's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItchCollectionsError {
    pub code: &'static str,
    pub message: String,
}

impl ItchCollectionsError {
    fn new(code: &'static str, message: &str) -> ItchCollectionsError {
        ItchCollectionsError {
            code,
            message: message.to_string(),
        }
    }
}

const COLLECTIONS_NOT_CONNECTED: &str = "Sign in to itch.io first.";
const COLLECTIONS_NEED_KEY: &str =
    "itch.io shows your collections to GRID only when you sign in with an API key.";
const COLLECTIONS_NETWORK: &str = "GRID couldn\u{2019}t reach itch.io. Check your connection.";
const COLLECTIONS_BUTLER: &str = "butler isn\u{2019}t working. Try again in a moment.";
const COLLECTIONS_KEY_LIMITED: &str = "itch.io doesn\u{2019}t let this API key read collections.";
/// What [`RealItch`] reports for a scope refusal ([`butlerd::is_scope_refusal`]),
/// so the service can tell it apart without reading itch.io's words.
const SCOPE_REFUSED: &str = "itch.io API key scope refused";
const COLLECTIONS_OTHER: &str = "itch.io couldn\u{2019}t load your collections. Try again later.";
const COLLECTION_OTHER: &str = "itch.io couldn\u{2019}t load this collection. Try again later.";

/// A browser sign-in from before GRID asked for every scope in
/// `ITCH_SCOPES` (or one whose way in isn't known): itch.io shows Sign in
/// again. An API key has no scopes.
fn needs_new_scopes(config: &ItchConfig) -> bool {
    config.connected
        && config.signed_in_with != LoginVia::ApiKey.as_str()
        && !browser_scopes_cover(&config.browser_scopes)
}

/// The code for a browser sign-in's own error, or a pasted key GRID
/// refused before butler saw it.
fn auth_code(error: &ItchAuthError) -> &'static str {
    match error {
        ItchAuthError::PortBusy => login_code::PORT_BUSY,
        ItchAuthError::Denied | ItchAuthError::Refused => login_code::DENIED,
        ItchAuthError::TimedOut => login_code::TIMED_OUT,
        ItchAuthError::Cancelled => login_code::CANCELLED,
        ItchAuthError::EmptyApiKey | ItchAuthError::BadApiKey => login_code::KEY_REJECTED,
        ItchAuthError::Listen
        | ItchAuthError::NoRandom
        | ItchAuthError::StateMismatch
        | ItchAuthError::BadCallback => login_code::OTHER,
    }
}

/// The code for butler's answer to a login: the network, a refused API
/// key, or anything else.
fn login_error_code(error: &StoreError, via: LoginVia) -> &'static str {
    match (error, via) {
        (StoreError::Network(_), LoginVia::Browser) => login_code::NETWORK,
        (StoreError::Network(_), LoginVia::ApiKey) => login_code::KEY_NETWORK,
        (StoreError::Refused(_), LoginVia::ApiKey) => login_code::KEY_REJECTED,
        _ => login_code::OTHER,
    }
}

/// butler's login failure as a [`StoreError`]: its "no Internet
/// connection" answer is the network (so the UI can say so), everything
/// else as usual.
fn login_failure(error: ButlerdError) -> StoreError {
    match error {
        ButlerdError::Rpc { code, .. } if code == BUTLER_NETWORK_CODE => {
            StoreError::Network(STORE_NAME.to_string())
        }
        other => other.into(),
    }
}

/// A failed collections call: a scope refusal as [`SCOPE_REFUSED`], else as
/// any other butler call.
fn collections_failure(error: ButlerdError) -> StoreError {
    if butlerd::is_scope_refusal(&error) {
        StoreError::Refused(SCOPE_REFUSED.to_string())
    } else {
        login_failure(error)
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Runs `future` to its end from synchronous code: on a blocking thread of
/// the app's runtime (`store_disconnect` and `store_uninstall` call through
/// `spawn_blocking`), else on a runtime of its own (tests).
fn block_on<F: Future>(future: F) -> F::Output {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => handle.block_on(future),
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| runtime.block_on(future))
            .unwrap_or_else(|e| panic!("no runtime for an itch.io call: {e}")),
    }
}

// --- endpoints --------------------------------------------------------------------

/// Where itch.io is for this run: the authorize page and butler's server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItchEndpoints {
    /// The OAuth authorize endpoint.
    pub authorize: String,
    /// butler's `--address`.
    pub address: String,
    /// Art origins besides itch.io's own image hosts (the e2e mock).
    pub art_origins: Vec<tauri::Url>,
}

impl ItchEndpoints {
    pub fn real() -> ItchEndpoints {
        ItchEndpoints {
            authorize: auth::ITCH_AUTHORIZE_URL.to_string(),
            address: ITCH_ADDRESS.to_string(),
            art_origins: Vec::new(),
        }
    }

    /// Every address at `base` (the e2e mock itch).
    #[cfg_attr(not(any(test, feature = "e2e")), allow(dead_code))]
    pub fn at(base: &str) -> ItchEndpoints {
        let base = base.trim().trim_end_matches('/').to_string();
        ItchEndpoints {
            authorize: format!("{base}/user/oauth"),
            art_origins: tauri::Url::parse(&base).ok().into_iter().collect(),
            address: base,
        }
    }
}

/// The itch.io endpoints for this run: itch.io's own, or (e2e builds only)
/// `GRID_LAUNCHER_E2E_ITCH_BASE` for every address.
pub fn itch_endpoints() -> ItchEndpoints {
    #[cfg(feature = "e2e")]
    if let Some(base) = std::env::var(E2E_ITCH_BASE_ENV)
        .ok()
        .filter(|value| tauri::Url::parse(value.trim()).is_ok())
    {
        return ItchEndpoints::at(&base);
    }
    ItchEndpoints::real()
}

// --- butlerd ----------------------------------------------------------------------

/// The one `butler daemon` of this app session. Started lazily by
/// [`Butler::client`]; a connection that dropped is replaced by a new
/// daemon on the next call.
pub struct Butler {
    data_dir: PathBuf,
    address: String,
    daemon: tokio::sync::Mutex<Option<Daemon>>,
}

impl Butler {
    pub fn new(data_dir: PathBuf, address: String) -> Butler {
        Butler {
            data_dir,
            address,
            daemon: tokio::sync::Mutex::new(None),
        }
    }

    /// butler's tool folder, which also holds `butler.db` (its database:
    /// the itch credential, the install locations, the caves).
    pub fn db_dir(&self) -> PathBuf {
        paths::tool_dir(&self.data_dir, StoreTool::Butler)
    }

    /// The connection to the running daemon; starts one when none runs (or
    /// the last one's connection dropped).
    pub async fn client(&self) -> Result<Client, StoreError> {
        let mut daemon = self.daemon.lock().await;
        if let Some(running) = daemon.as_ref() {
            if !running.client().is_closed() {
                return Ok(running.client().clone());
            }
        }
        // A dead daemon is killed when dropped.
        daemon.take();
        let exe = tools::installed_path(&self.data_dir, StoreTool::Butler)
            .ok_or(StoreError::ToolMissing(TOOL_NAME))?;
        let config = DaemonConfig {
            address: self.address.clone(),
            ..DaemonConfig::new(exe, self.db_dir(), env!("CARGO_PKG_VERSION"))
        };
        let started = Daemon::start(&config).await.map_err(StoreError::from)?;
        let client = started.client().clone();
        *daemon = Some(started);
        Ok(client)
    }

    /// Whether a daemon runs now (no start).
    pub async fn running(&self) -> bool {
        self.daemon
            .lock()
            .await
            .as_ref()
            .is_some_and(|daemon| !daemon.client().is_closed())
    }

    /// `Meta.Shutdown`, then the process is gone (`Daemon::shutdown`). No-op
    /// when none runs.
    pub async fn shutdown(&self) {
        let daemon = self.daemon.lock().await.take();
        if let Some(daemon) = daemon {
            daemon.shutdown().await;
        }
    }
}

// --- the API seam -------------------------------------------------------------------

/// An itch.io account as GRID keeps it: butler's profile id and the
/// username. Neither is a secret.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItchAccount {
    pub profile_id: i64,
    pub username: String,
}

impl ItchAccount {
    fn from_profile(profile: &Profile) -> ItchAccount {
        let username = profile
            .user
            .as_ref()
            .map(|user| {
                let name = user.username.trim();
                if name.is_empty() {
                    user.display_name.trim().to_string()
                } else {
                    name.to_string()
                }
            })
            .unwrap_or_default();
        ItchAccount {
            profile_id: profile.id,
            username,
        }
    }
}

/// What the startup login check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedLogin {
    /// butler's saved login works.
    Valid(ItchAccount),
    /// butler has no saved login for the profile, or itch.io refused it.
    Gone,
    /// It couldn't be checked (no network, butler didn't start): the state
    /// stays as it was.
    Unchecked(String),
}

/// The owned list as butler answers it: GRID's entries and the itch pages
/// they came from (`Install.Queue` takes the page butler handed out).
#[derive(Debug, Clone, Default)]
pub struct ItchOwned {
    pub games: Vec<ItchGame>,
    /// What the list hides, by reason (the card's "Not shown" row).
    pub hidden: ItchHidden,
    pub pages: HashMap<String, Game>,
}

/// Waits for the browser's callback: `(state, timeout, cancel)`.
pub type CallbackWait = Box<
    dyn FnOnce(
            String,
            Duration,
            BoxFut<'static, ()>,
        ) -> BoxFut<'static, Result<SecretString, ItchAuthError>>
        + Send,
>;

/// What the app asks of itch.io. [`RealItch`] forwards to butlerd and
/// grid-core's `itch` module; the unit tests fake it.
pub trait ItchApi: Send + Sync {
    fn endpoints(&self) -> ItchEndpoints;
    fn tool_installed(&self) -> bool;
    fn install_tool<'a>(
        &'a self,
        progress: Box<dyn FnMut(u64, u64) + Send + 'a>,
    ) -> BoxFut<'a, Result<(), StoreError>>;
    /// Binds the loopback callback listener (127.0.0.1:41275).
    fn bind_callback(&self) -> BoxFut<'_, Result<CallbackWait, ItchAuthError>>;
    /// A fresh PKCE verifier, state and authorize URL.
    fn begin_login(&self) -> Result<ItchLogin, ItchAuthError>;
    /// `Profile.LoginWithOAuthCode`.
    fn login_oauth(
        &self,
        code: SecretString,
        verifier: SecretString,
    ) -> BoxFut<'_, Result<ItchAccount, StoreError>>;
    /// `Profile.LoginWithAPIKey`.
    fn login_api_key(&self, key: SecretString) -> BoxFut<'_, Result<ItchAccount, StoreError>>;
    /// `Profile.List`, then `Profile.UseSavedLogin` (5 s).
    fn saved_login(&self, profile_id: i64) -> BoxFut<'_, SavedLogin>;
    /// Every owned key (fresh) and every cave, as GRID's library.
    fn owned(&self, profile_id: i64) -> BoxFut<'_, Result<ItchOwned, StoreError>>;
    /// `Install.GetUploads`.
    fn uploads(&self, game_id: i64, profile_id: i64) -> BoxFut<'_, Result<Uploads, StoreError>>;
    /// The profile's collections (`Fetch.ProfileCollections`, cached, then
    /// fresh when stale). Only after an API-key sign-in.
    fn collections(&self, profile_id: i64) -> BoxFut<'_, Result<Vec<Collection>, StoreError>>;
    /// A collection's games (`Fetch.Collection.Games`, cached, then fresh
    /// when stale; `fresh`: from itch.io). Only after an API-key sign-in.
    fn collection_games(
        &self,
        profile_id: i64,
        collection_id: i64,
        fresh: bool,
    ) -> BoxFut<'_, Result<Vec<CollectionGame>, StoreError>>;
    /// The updates butler has for the itch rows among `rows`.
    fn check_updates(
        &self,
        rows: Vec<InstalledGame>,
    ) -> BoxFut<'_, Result<Vec<ItchUpdate>, StoreError>>;
    /// The running daemon's connection (started when needed), for a job.
    fn client(&self) -> BoxFut<'_, Result<Client, StoreError>>;
    /// The relinks for itch rows whose cave butler doesn't know: the
    /// install locations registered (GRID's itch folder `root` and the
    /// rows' parents), `Install.Locations.Scan` run when needed, and the
    /// rows matched to butler's caves (`relink::restore`).
    fn relink(
        &self,
        root: PathBuf,
        rows: Vec<InstalledGame>,
    ) -> BoxFut<'_, Result<Vec<Relink>, StoreError>>;
    /// Disconnect: `Profile.Forget` (best effort), `Meta.Shutdown`, then the
    /// butler folder (its database with the credential, and butler).
    fn disconnect(&self, profile_id: i64) -> BoxFut<'_, io::Result<()>>;
    /// `Meta.Shutdown` (GRID exits).
    fn shutdown(&self) -> BoxFut<'_, ()>;
}

/// [`ItchApi`] over butlerd.
pub struct RealItch {
    data_dir: PathBuf,
    http: reqwest::Client,
    endpoints: ItchEndpoints,
    butler: Butler,
}

impl RealItch {
    pub fn new(data_dir: PathBuf, http: reqwest::Client, endpoints: ItchEndpoints) -> Self {
        let butler = Butler::new(data_dir.clone(), endpoints.address.clone());
        RealItch {
            data_dir,
            http,
            endpoints,
            butler,
        }
    }
}

/// A saved-login answer: a refusal from itch.io (or butler not knowing the
/// profile) is a gone login; no network or no butler leaves it unchecked.
fn saved_login_of(result: Result<Profile, ButlerdError>) -> SavedLogin {
    match result {
        Ok(profile) => SavedLogin::Valid(ItchAccount::from_profile(&profile)),
        Err(ButlerdError::Rpc { code, .. }) if code == BUTLER_NETWORK_CODE => {
            SavedLogin::Unchecked("no Internet connection".to_string())
        }
        Err(ButlerdError::Rpc { .. }) => SavedLogin::Gone,
        Err(other) => SavedLogin::Unchecked(butler_error_kind(&other).to_string()),
    }
}

/// A butlerd failure as a fixed phrase for the log: never butler's or
/// itch.io's own message (part of the JSON-RPC traffic, which GRID never
/// logs).
fn butler_error_kind(error: &ButlerdError) -> &'static str {
    match error {
        ButlerdError::Folder(_) => "butler's folder isn't usable",
        ButlerdError::Spawn(_) | ButlerdError::ExitedEarly | ButlerdError::StartTimeout => {
            "butler didn't start"
        }
        ButlerdError::BadListenLine | ButlerdError::BadResponse(_) | ButlerdError::Encode(_) => {
            "butler sent something GRID didn't expect"
        }
        ButlerdError::Connect(_) | ButlerdError::AuthRejected | ButlerdError::Disconnected => {
            "GRID lost its connection to butler"
        }
        ButlerdError::Rpc { .. } => "butler refused the request",
        ButlerdError::Timeout(_) => "butler didn't answer in time",
    }
}

impl ItchApi for RealItch {
    fn endpoints(&self) -> ItchEndpoints {
        self.endpoints.clone()
    }
    fn tool_installed(&self) -> bool {
        tools::installed_path(&self.data_dir, StoreTool::Butler).is_some()
    }
    fn install_tool<'a>(
        &'a self,
        mut progress: Box<dyn FnMut(u64, u64) + Send + 'a>,
    ) -> BoxFut<'a, Result<(), StoreError>> {
        Box::pin(async move {
            tools::install_tool(
                &self.http,
                &self.data_dir,
                StoreTool::Butler,
                &mut *progress,
            )
            .await
            .map(|_| ())
        })
    }
    fn bind_callback(&self) -> BoxFut<'_, Result<CallbackWait, ItchAuthError>> {
        Box::pin(async {
            let listener = auth::CallbackListener::bind().await?;
            let wait: CallbackWait = Box::new(move |state, timeout, cancel| {
                Box::pin(async move { listener.wait(&state, timeout, cancel).await })
            });
            Ok(wait)
        })
    }
    fn begin_login(&self) -> Result<ItchLogin, ItchAuthError> {
        auth::begin_login_at(&self.endpoints.authorize)
    }
    fn login_oauth(
        &self,
        code: SecretString,
        verifier: SecretString,
    ) -> BoxFut<'_, Result<ItchAccount, StoreError>> {
        Box::pin(async move {
            let client = self.butler.client().await?;
            let profile = client
                .profile_login_with_oauth_code(&code, &verifier, ITCH_REDIRECT_URI, ITCH_CLIENT_ID)
                .await
                .map_err(login_failure)?;
            Ok(ItchAccount::from_profile(&profile))
        })
    }
    fn login_api_key(&self, key: SecretString) -> BoxFut<'_, Result<ItchAccount, StoreError>> {
        Box::pin(async move {
            let client = self.butler.client().await?;
            let profile = client
                .profile_login_with_api_key(&key)
                .await
                .map_err(login_failure)?;
            Ok(ItchAccount::from_profile(&profile))
        })
    }
    fn saved_login(&self, profile_id: i64) -> BoxFut<'_, SavedLogin> {
        Box::pin(async move {
            let client = match self.butler.client().await {
                Ok(client) => client,
                Err(_) => return SavedLogin::Unchecked("butler didn't start".to_string()),
            };
            match client.profile_list().await {
                Ok(profiles) if !profiles.iter().any(|p| p.id == profile_id) => {
                    return SavedLogin::Gone
                }
                Ok(_) => {}
                Err(e) => return SavedLogin::Unchecked(butler_error_kind(&e).to_string()),
            }
            saved_login_of(client.profile_use_saved_login(profile_id).await)
        })
    }
    fn owned(&self, profile_id: i64) -> BoxFut<'_, Result<ItchOwned, StoreError>> {
        Box::pin(async move {
            let client = self.butler.client().await?;
            let keys = client.fetch_all_owned_keys(profile_id, true).await?;
            let caves = client.fetch_all_caves(None).await?;
            let mut pages: HashMap<String, Game> = HashMap::new();
            for game in keys
                .keys
                .iter()
                .filter_map(|key| key.game.as_ref())
                .chain(caves.iter().filter_map(|cave| cave.game.as_ref()))
                .filter(|game| game.id > 0)
            {
                pages
                    .entry(game.id.to_string())
                    .or_insert_with(|| game.clone());
            }
            let library = list::library(&keys.keys, &caves, Host::current());
            Ok(ItchOwned {
                games: library.games,
                hidden: library.hidden,
                pages,
            })
        })
    }
    fn uploads(&self, game_id: i64, profile_id: i64) -> BoxFut<'_, Result<Uploads, StoreError>> {
        Box::pin(async move {
            let client = self.butler.client().await?;
            Ok(client.install_get_uploads(game_id, profile_id).await?)
        })
    }
    fn collections(&self, profile_id: i64) -> BoxFut<'_, Result<Vec<Collection>, StoreError>> {
        Box::pin(async move {
            let client = self.butler.client().await?;
            client
                .collections(profile_id)
                .await
                .map_err(collections_failure)
        })
    }
    fn collection_games(
        &self,
        profile_id: i64,
        collection_id: i64,
        fresh: bool,
    ) -> BoxFut<'_, Result<Vec<CollectionGame>, StoreError>> {
        Box::pin(async move {
            let client = self.butler.client().await?;
            client
                .collection_games(profile_id, collection_id, fresh)
                .await
                .map_err(collections_failure)
        })
    }
    fn check_updates(
        &self,
        rows: Vec<InstalledGame>,
    ) -> BoxFut<'_, Result<Vec<ItchUpdate>, StoreError>> {
        Box::pin(async move {
            if update::cave_ids(&rows).is_empty() {
                return Ok(Vec::new());
            }
            let client = self.butler.client().await?;
            update::check_updates(&client, &rows).await
        })
    }
    fn client(&self) -> BoxFut<'_, Result<Client, StoreError>> {
        Box::pin(self.butler.client())
    }
    fn relink(
        &self,
        root: PathBuf,
        rows: Vec<InstalledGame>,
    ) -> BoxFut<'_, Result<Vec<Relink>, StoreError>> {
        Box::pin(async move {
            let client = self.butler.client().await?;
            Ok(relink::restore(&client, &root, &rows).await?)
        })
    }
    fn disconnect(&self, profile_id: i64) -> BoxFut<'_, io::Result<()>> {
        Box::pin(async move {
            // butler forgets the login first (best effort): the folder
            // delete below takes butler.db, and the credential with it, in
            // any case.
            if profile_id > 0 && (self.butler.running().await || self.tool_installed()) {
                if let Ok(client) = self.butler.client().await {
                    let _ = client.profile_forget(profile_id).await;
                }
            }
            self.butler.shutdown().await;
            paths::remove_tool_dir(&self.data_dir, StoreTool::Butler)
        })
    }
    fn shutdown(&self) -> BoxFut<'_, ()> {
        Box::pin(self.butler.shutdown())
    }
}

// --- state --------------------------------------------------------------------

/// Where a sign-in stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginPhase {
    Idle,
    /// The browser is open on itch.io; GRID waits for its callback.
    WaitingForBrowser,
    /// butler signs in (the code exchange, or the API key).
    Completing,
}

/// butler's state, with its download progress.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ToolPhase {
    NotInstalled,
    Installing { done: u64, total: u64 },
    Installed,
    Failed(String),
}

#[derive(Debug, Clone)]
struct ItchState {
    connection: StoreConnection,
    username: String,
    profile_id: i64,
    tool: ToolPhase,
    owned: OwnedState,
    owned_error: String,
    games: Vec<ItchGame>,
    /// What the owned list hides, by reason.
    hidden: ItchHidden,
    /// The itch pages by game id, for `Install.Queue`.
    pages: HashMap<String, Game>,
    /// The collections' games by game id (every collection opened since
    /// the sign-in), so a game the owned list doesn't have installs too.
    collection_games: HashMap<String, ItchCollectionEntry>,
    refreshed_at: i64,
    last_error: String,
    login: LoginPhase,
    /// The default upload's size by game id, once the install dialog asked.
    sizes: HashMap<String, u64>,
    /// The uploads by game id, from the last install dialog.
    uploads: HashMap<String, Uploads>,
    /// The last update check's updates by store id.
    updates: HashMap<String, ItchUpdate>,
    /// Games whose update finished since the last update check.
    updated: HashSet<String>,
}

impl Default for ItchState {
    fn default() -> Self {
        ItchState {
            connection: StoreConnection::NotConnected,
            username: String::new(),
            profile_id: 0,
            tool: ToolPhase::NotInstalled,
            owned: OwnedState::Idle,
            owned_error: String::new(),
            games: Vec::new(),
            hidden: ItchHidden::default(),
            pages: HashMap::new(),
            collection_games: HashMap::new(),
            refreshed_at: 0,
            last_error: String::new(),
            login: LoginPhase::Idle,
            sizes: HashMap::new(),
            uploads: HashMap::new(),
            updates: HashMap::new(),
            updated: HashSet::new(),
        }
    }
}

/// Opens a URL in the system browser (the app's opener; e2e records it).
pub type Opener = Box<dyn FnOnce(&str) -> Result<(), String> + Send>;
/// Runs after a sign-in connects (the commands start the update check).
pub type AfterConnect = Box<dyn FnOnce(Arc<ItchStore>) + Send>;

/// The itch.io backend.
pub struct ItchStore {
    api: Arc<dyn ItchApi>,
    endpoints: ItchEndpoints,
    config_path: PathBuf,
    state: Mutex<ItchState>,
    /// Stops the browser wait in progress (dropping it stops it too).
    cancel: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    /// The authorize URL of the sign-in in progress (no secret in it: the
    /// state and the S256 challenge), opened again when the user asks to
    /// sign in while GRID waits.
    login_url: Mutex<Option<String>>,
    /// How long GRID waits for the browser.
    callback_timeout: Duration,
    /// Whether a setup program's own window may open (desktop mode).
    wizard_allowed: Mutex<Arc<dyn Fn() -> bool + Send + Sync>>,
    shared: Arc<StoreShared>,
    /// Downloads entries whose finish already had its card.
    announced: Mutex<HashSet<u64>>,
}

impl ItchStore {
    pub fn new(api: Arc<dyn ItchApi>, config_path: PathBuf, shared: Arc<StoreShared>) -> Arc<Self> {
        let endpoints = api.endpoints();
        Arc::new(ItchStore {
            api,
            endpoints,
            config_path,
            state: Mutex::new(ItchState::default()),
            cancel: Mutex::new(None),
            login_url: Mutex::new(None),
            callback_timeout: CALLBACK_TIMEOUT,
            wizard_allowed: Mutex::new(Arc::new(|| true)),
            shared,
            announced: Mutex::new(HashSet::new()),
        })
    }

    /// The real itch.io backend for this run.
    pub fn real(
        data_dir: PathBuf,
        config_path: PathBuf,
        http: reqwest::Client,
        shared: Arc<StoreShared>,
    ) -> Arc<Self> {
        let api = Arc::new(RealItch::new(data_dir, http, itch_endpoints()));
        ItchStore::new(api, config_path, shared)
    }

    /// The check a setup program's own window asks (TV mode keeps it shut).
    pub fn set_wizard_allowed(&self, allowed: Arc<dyn Fn() -> bool + Send + Sync>) {
        *self.wizard_allowed.lock().unwrap() = allowed;
    }

    pub fn registry(&self) -> Option<Arc<Registry>> {
        self.shared.registry()
    }

    fn emit(&self, event: StoreEvent) {
        self.shared.emit(event);
    }

    fn notify(&self, notice: StoreNotice) {
        self.emit(StoreEvent::Notice(notice));
    }

    pub fn notice(&self, notice: StoreNotice) {
        self.notify(notice);
    }

    /// Emits `stores-changed` with every store's status.
    pub fn changed(&self) {
        self.shared.changed();
    }

    fn itch_config(&self) -> ItchConfig {
        Config::load(&self.config_path)
            .map(|config| config.stores.itch)
            .unwrap_or_default()
    }

    fn write_itch_config(&self, change: impl FnOnce(&mut ItchConfig)) {
        if let Err(e) = crate::config_write::modify_config(&self.config_path, |config| {
            change(&mut config.stores.itch);
            Ok(())
        }) {
            tracing::warn!("stores: config write failed: {e}");
        }
    }

    // --- startup ----------------------------------------------------------------

    /// Startup: butler on disk and the config's connection. The owned list
    /// comes with the login check ([`Self::check_login`]).
    pub fn load(&self) {
        let config = self.itch_config();
        let tool = self.tool_phase_now();
        let mut state = self.state.lock().unwrap();
        state.tool = tool;
        if config.connected && config.profile_id > 0 {
            state.connection = if needs_new_scopes(&config) {
                StoreConnection::Expired
            } else {
                StoreConnection::Connected
            };
            state.username = config.username.clone();
            state.profile_id = config.profile_id;
        }
    }

    /// Asks butler whether the saved login still works (`Profile.List`, then
    /// `Profile.UseSavedLogin`), then loads the owned list. A login butler
    /// lost or itch.io refused is the expired state, quietly (no card): the
    /// store shows Sign in again. No network keeps the saved state.
    pub async fn check_login(self: &Arc<Self>) {
        let config = self.itch_config();
        if !config.connected || config.profile_id <= 0 || !self.api.tool_installed() {
            return;
        }
        if needs_new_scopes(&config) {
            // A browser sign-in from before GRID asked for every scope it
            // needs now (downloads): Sign in again, once, quietly as for a
            // login butler lost. butler isn't asked.
            {
                let mut state = self.state.lock().unwrap();
                if state.login != LoginPhase::Idle {
                    return;
                }
                state.connection = StoreConnection::Expired;
            }
            self.changed();
            return;
        }
        let found = self.api.saved_login(config.profile_id).await;
        let refresh = {
            let mut state = self.state.lock().unwrap();
            if state.login != LoginPhase::Idle {
                // A sign-in started meanwhile; it decides.
                return;
            }
            match &found {
                SavedLogin::Valid(account) => {
                    state.connection = StoreConnection::Connected;
                    if !account.username.is_empty() {
                        state.username = account.username.clone();
                    }
                    true
                }
                SavedLogin::Gone => {
                    state.connection = StoreConnection::Expired;
                    false
                }
                SavedLogin::Unchecked(why) => {
                    tracing::info!("stores: itch.io login not checked: {why}");
                    false
                }
            }
        };
        self.changed();
        if refresh {
            self.relink_caves().await;
            self.refresh_owned(false).await;
        }
    }

    /// After a sign-in or a working saved login: points every itch row whose
    /// cave butler doesn't know (butler.db was deleted on Disconnect, or
    /// lost) at butler's cave for the same game and folder, rebuilding the
    /// caves from the install folders' receipts first when needed
    /// ([`ItchApi::relink`]). Only the rows' `store_meta` changes. Best
    /// effort and quiet: a failure is one log line without butler's words,
    /// and a row that matches nothing keeps launching and uninstalling as
    /// before.
    async fn relink_caves(&self) {
        let Some(registry) = self.registry() else {
            return;
        };
        let rows = self.installed_rows();
        if !relink::needs_rescan(&rows, &[]) {
            return;
        }
        let root = PathBuf::from(self.install_base_dir());
        let relinks = match self.api.relink(root, rows).await {
            Ok(relinks) => relinks,
            Err(_) => {
                tracing::info!("stores: itch.io games not re-linked to butler's installs");
                return;
            }
        };
        let mut count = 0usize;
        for relink in &relinks {
            let Ok(Some(mut row)) = registry.find_store(StoreKind::Itch, &relink.store_id) else {
                continue;
            };
            let mut meta = ItchMeta::from_json(&row.store_meta);
            if !relink::apply(&mut meta, relink) {
                continue;
            }
            row.store_meta = meta.to_json();
            if registry.upsert_store(&row).is_ok() {
                count += 1;
            }
        }
        if count > 0 {
            tracing::info!(
                count,
                "stores: itch.io games re-linked to butler's installs"
            );
        }
    }

    // --- status -------------------------------------------------------------------

    pub fn status(&self) -> StoreStatus {
        let config = self.itch_config();
        let rows = self.installed_rows();
        let state = self.state.lock().unwrap().clone();
        assemble_status(&state, &config, &rows, &self.install_base_dir_for(&config))
    }

    fn installed_rows(&self) -> Vec<InstalledGame> {
        self.registry()
            .and_then(|registry| registry.store_rows(StoreKind::Itch).ok())
            .unwrap_or_default()
    }

    /// Where itch.io games install (butler's install location): the
    /// configured folder, else `<library>/itch.io`; `""` when neither is set.
    fn install_base_dir_for(&self, itch: &ItchConfig) -> String {
        default_install_dir(&self.config_path, &itch.install_dir, ITCH_FOLDER)
    }

    pub fn install_base_dir(&self) -> String {
        self.install_base_dir_for(&self.itch_config())
    }

    /// The connection as the UI sees it: waiting for the browser while a
    /// browser sign-in is open.
    pub fn connection(&self) -> StoreConnection {
        let state = self.state.lock().unwrap();
        shown_connection(&state)
    }

    fn tool_phase_now(&self) -> ToolPhase {
        if self.api.tool_installed() {
            ToolPhase::Installed
        } else {
            ToolPhase::NotInstalled
        }
    }

    fn profile_id(&self) -> i64 {
        let id = self.state.lock().unwrap().profile_id;
        if id > 0 {
            id
        } else {
            self.itch_config().profile_id
        }
    }

    #[cfg(test)]
    pub fn login_phase(&self) -> LoginPhase {
        self.state.lock().unwrap().login
    }

    // --- sign-in: the browser -------------------------------------------------------

    /// `itch_open_login_browser`: binds the loopback listener first (a busy
    /// port is said before itch.io opens, and the UI offers the API key),
    /// makes this attempt's PKCE values, opens the authorize page with
    /// `open`, and waits for the browser on a task. butler installs
    /// meanwhile when it is missing. The outcome comes as a `store-login`
    /// event; `after` runs once connected. While GRID already waits, the
    /// same page opens again.
    pub async fn open_login_browser(
        self: &Arc<Self>,
        open: Opener,
        after: AfterConnect,
    ) -> Result<(), ItchLoginError> {
        let phase = self.state.lock().unwrap().login;
        match phase {
            LoginPhase::Completing => return Err(finishing_sign_in()),
            LoginPhase::WaitingForBrowser => {
                let url = self.login_url.lock().unwrap().clone();
                if let Some(url) = url {
                    return open(&url).map_err(|e| ItchLoginError::other(browser_failed(&e)));
                }
            }
            LoginPhase::Idle => {}
        }
        let wait = match self.api.bind_callback().await {
            Ok(wait) => wait,
            Err(error) => {
                let refused = ItchLoginError::new(auth_code(&error), error.to_string());
                return Err(self.refuse_sign_in(refused));
            }
        };
        let login = match self.api.begin_login() {
            Ok(login) => login,
            Err(error) => {
                let refused = ItchLoginError::new(auth_code(&error), error.to_string());
                return Err(self.refuse_sign_in(refused));
            }
        };
        let tool = if self.api.tool_installed() {
            None
        } else {
            let this = self.clone();
            Some(tokio::spawn(async move {
                this.install_tool_then(false, true).await;
            }))
        };
        if let Err(e) = open(&login.url) {
            return Err(self.refuse_sign_in(ItchLoginError::other(browser_failed(&e))));
        }
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        *self.cancel.lock().unwrap() = Some(stop);
        *self.login_url.lock().unwrap() = Some(login.url.clone());
        {
            let mut state = self.state.lock().unwrap();
            state.login = LoginPhase::WaitingForBrowser;
            state.last_error.clear();
        }
        self.changed();
        let this = self.clone();
        tokio::spawn(async move {
            this.finish_browser_login(wait, login, stopped, tool, after)
                .await;
        });
        Ok(())
    }

    /// A sign-in that never started: the error stays on the card (the UI
    /// offers the API key), the connection is as it was.
    fn refuse_sign_in(&self, refused: ItchLoginError) -> ItchLoginError {
        self.state.lock().unwrap().last_error = format!(
            "Couldn\u{2019}t sign in to {STORE_NAME}: {}",
            refused.message
        );
        self.changed();
        refused
    }

    async fn finish_browser_login(
        self: Arc<Self>,
        wait: CallbackWait,
        login: ItchLogin,
        stopped: tokio::sync::oneshot::Receiver<()>,
        tool: Option<tokio::task::JoinHandle<()>>,
        after: AfterConnect,
    ) {
        let cancel: BoxFut<'static, ()> = Box::pin(async move {
            let _ = stopped.await;
        });
        let ItchLogin {
            state: expected,
            verifier,
            ..
        } = login;
        let result = wait(expected, self.callback_timeout, cancel).await;
        self.cancel.lock().unwrap().take();
        self.login_url.lock().unwrap().take();
        let code = match result {
            Ok(code) => code,
            Err(ItchAuthError::Cancelled) => {
                self.state.lock().unwrap().login = LoginPhase::Idle;
                self.emit(StoreEvent::Login(login_event(
                    "cancelled",
                    String::new(),
                    LoginVia::Browser,
                    Some(ItchLoginError::new(login_code::CANCELLED, "")),
                )));
                self.changed();
                return;
            }
            Err(error) => {
                self.state.lock().unwrap().login = LoginPhase::Idle;
                let failed = ItchLoginError::new(auth_code(&error), error.to_string());
                self.fail_login(&failed, LoginVia::Browser);
                return;
            }
        };
        self.state.lock().unwrap().login = LoginPhase::Completing;
        self.changed();
        if let Some(tool) = tool {
            let _ = tool.await;
        }
        if let Err(problem) = self.ready_tool().await {
            self.state.lock().unwrap().login = LoginPhase::Idle;
            self.fail_login(&problem, LoginVia::Browser);
            return;
        }
        let result = self.api.login_oauth(code, verifier).await;
        if self.signed_in(result, LoginVia::Browser).is_ok() {
            self.relink_caves().await;
            self.refresh_owned(true).await;
            after(self.clone());
        }
    }

    /// `itch_cancel_login` (and the generic Cancel): stops the browser wait;
    /// its task reports `cancelled`.
    pub fn cancel_login(&self) {
        if let Some(stop) = self.cancel.lock().unwrap().take() {
            let _ = stop.send(());
        }
    }

    // --- sign-in: the API key --------------------------------------------------------

    /// `itch_login_api_key`: the pasted key, trimmed and checked
    /// (`normalize_api_key`), goes to `Profile.LoginWithAPIKey`; butler
    /// installs first when it is missing. A browser sign-in in progress
    /// stops. `Ok` once connected (a `store-login` `connected` event too;
    /// the owned list loads on a task), `Err` with the reason and its code.
    /// A key itch.io refused (or that couldn't be checked) also emits a
    /// `store-login` `failed` with `via: "api_key"`, so it never reads as
    /// the browser's sign-in failing.
    pub async fn login_api_key(self: &Arc<Self>, pasted: &str) -> Result<(), ItchLoginError> {
        let key = auth::normalize_api_key(pasted)
            .map_err(|e| ItchLoginError::new(auth_code(&e), e.to_string()))?;
        if self.state.lock().unwrap().login == LoginPhase::Completing {
            return Err(finishing_sign_in());
        }
        self.cancel_login();
        if let Err(problem) = self.ready_tool().await {
            return Err(self.refuse_sign_in(problem));
        }
        self.state.lock().unwrap().login = LoginPhase::Completing;
        self.changed();
        let result = self.api.login_api_key(key).await;
        self.signed_in(result, LoginVia::ApiKey)?;
        // Before the caller's update check, which needs the caves.
        self.relink_caves().await;
        let this = self.clone();
        tokio::spawn(async move { this.refresh_owned(true).await });
        Ok(())
    }

    /// butler on disk: installed now when it is missing (the "Installing
    /// butler…" card). `Err` with the reason ([`login_code::BUTLER_FAILED`])
    /// when it isn't there.
    async fn ready_tool(self: &Arc<Self>) -> Result<(), ItchLoginError> {
        if !self.api.tool_installed() {
            self.install_tool_then(false, true).await;
        } else {
            let phase = self.tool_phase_now();
            self.state.lock().unwrap().tool = phase;
        }
        let tool = self.state.lock().unwrap().tool.clone();
        let problem = match tool {
            ToolPhase::Installed => return Ok(()),
            ToolPhase::Failed(problem) => problem,
            _ => StoreError::ToolMissing(TOOL_NAME).to_string(),
        };
        Err(ItchLoginError::new(login_code::BUTLER_FAILED, problem))
    }

    /// A sign-in's end: connected (the config keeps the profile id, the
    /// username and `via`) or failed. `Err` carries the message and code.
    fn signed_in(
        &self,
        result: Result<ItchAccount, StoreError>,
        via: LoginVia,
    ) -> Result<(), ItchLoginError> {
        match result {
            Ok(account) => {
                {
                    let mut state = self.state.lock().unwrap();
                    state.login = LoginPhase::Idle;
                    state.connection = StoreConnection::Connected;
                    state.username = account.username.clone();
                    state.profile_id = account.profile_id;
                    state.last_error.clear();
                    state.tool = ToolPhase::Installed;
                }
                let saved = account.clone();
                self.write_itch_config(move |itch| {
                    itch.connected = true;
                    itch.username = saved.username;
                    itch.profile_id = saved.profile_id;
                    itch.signed_in_with = via.as_str().to_string();
                    itch.browser_scopes = match via {
                        LoginVia::Browser => ITCH_SCOPES.to_string(),
                        LoginVia::ApiKey => String::new(),
                    };
                });
                self.emit(StoreEvent::Login(login_event(
                    "connected",
                    account.username,
                    via,
                    None,
                )));
                self.changed();
                Ok(())
            }
            Err(error) => {
                self.state.lock().unwrap().login = LoginPhase::Idle;
                let failed = ItchLoginError::new(login_error_code(&error, via), error.to_string());
                self.fail_login(&failed, via);
                Err(failed)
            }
        }
    }

    fn fail_login(&self, failed: &ItchLoginError, via: LoginVia) {
        self.state.lock().unwrap().last_error = format!(
            "Couldn\u{2019}t sign in to {STORE_NAME}: {}",
            failed.message
        );
        self.emit(StoreEvent::Login(login_event(
            "failed",
            String::new(),
            via,
            Some(failed.clone()),
        )));
        self.changed();
    }

    // --- disconnect -----------------------------------------------------------------

    /// Disconnect: butler forgets the login (`Profile.Forget`, best effort)
    /// and stops (`Meta.Shutdown`), then its whole folder goes (`butler.db`
    /// with the credential, and butler itself, as Amazon's Disconnect
    /// deletes nile's folder). Installed games stay, with their rows, and
    /// still play.
    pub fn disconnect(&self) -> Result<(), String> {
        self.cancel_login();
        let profile_id = self.profile_id();
        if let Err(e) = block_on(self.api.disconnect(profile_id)) {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(format!(
                    "Couldn\u{2019}t delete {STORE_NAME}\u{2019}s login: {e}"
                ));
            }
        }
        self.write_itch_config(|itch| {
            itch.connected = false;
            itch.username.clear();
            itch.profile_id = 0;
            itch.signed_in_with.clear();
            itch.browser_scopes.clear();
        });
        {
            let mut state = self.state.lock().unwrap();
            let login = state.login;
            *state = ItchState {
                login,
                tool: self.tool_phase_now(),
                ..ItchState::default()
            };
        }
        self.changed();
        Ok(())
    }

    /// GRID exits: butler stops gracefully.
    pub async fn shutdown(&self) {
        let _ = tokio::time::timeout(EXIT_SHUTDOWN_LIMIT, self.api.shutdown()).await;
    }

    // --- tool -----------------------------------------------------------------------

    pub async fn install_tool(self: &Arc<Self>) {
        self.install_tool_then(true, false).await;
    }

    /// Installs butler (pinned, SHA-256 checked, extracted). `load_owned`:
    /// loads the owned list after when it never loaded; `announce`: the
    /// "Installing butler…" card (before a sign-in).
    async fn install_tool_then(self: &Arc<Self>, load_owned: bool, announce: bool) {
        {
            let mut state = self.state.lock().unwrap();
            if matches!(state.tool, ToolPhase::Installing { .. }) {
                return;
            }
            state.tool = ToolPhase::Installing { done: 0, total: 0 };
        }
        if announce {
            self.notify(notice::tool_installing(tool_size_bytes()));
        }
        self.changed();
        let this = self.clone();
        let mut last_emit = std::time::Instant::now();
        let progress = Box::new(move |done: u64, total: u64| {
            this.state.lock().unwrap().tool = ToolPhase::Installing { done, total };
            if last_emit.elapsed() >= Duration::from_millis(250) || done == total {
                last_emit = std::time::Instant::now();
                this.changed();
            }
        });
        let result = self.api.install_tool(progress).await;
        match result {
            Ok(()) => {
                self.state.lock().unwrap().tool = ToolPhase::Installed;
                self.notify(notice::tool_installed());
                self.changed();
                if load_owned && self.connection() == StoreConnection::Connected {
                    let loaded = self.state.lock().unwrap().owned == OwnedState::Ready;
                    if !loaded {
                        self.refresh_owned(true).await;
                    }
                }
            }
            Err(error) => {
                let message = error.to_string();
                self.state.lock().unwrap().tool = ToolPhase::Failed(message.clone());
                self.notify(notice::tool_failed(&message));
                self.changed();
            }
        }
    }

    // --- owned list -------------------------------------------------------------------

    /// Every owned key (fresh from itch.io) and every cave, mapped by
    /// `list::library`. `announce`: the "N games found" card.
    pub async fn refresh_owned(self: &Arc<Self>, announce: bool) {
        let profile_id = {
            let mut state = self.state.lock().unwrap();
            if state.connection != StoreConnection::Connected || state.owned == OwnedState::Loading
            {
                return;
            }
            if state.tool != ToolPhase::Installed {
                state.owned = OwnedState::Error;
                state.owned_error = StoreError::ToolMissing(TOOL_NAME).to_string();
                drop(state);
                self.changed();
                return;
            }
            state.owned = OwnedState::Loading;
            state.owned_error.clear();
            state.profile_id
        };
        self.changed();
        let result = self.api.owned(profile_id).await;
        match result {
            Ok(owned) => {
                let installed: HashSet<String> = self
                    .installed_rows()
                    .into_iter()
                    .map(|row| row.store_id)
                    .collect();
                let count = owned.games.len();
                let to_install = owned
                    .games
                    .iter()
                    .filter(|game| !installed.contains(&game.game_id))
                    .count();
                {
                    let mut state = self.state.lock().unwrap();
                    state.games = owned.games;
                    state.hidden = owned.hidden;
                    state.pages = owned.pages;
                    state.refreshed_at = now();
                    state.owned = OwnedState::Ready;
                }
                if announce {
                    self.notify(notice::games_found(count, to_install));
                }
            }
            Err(StoreError::LoginExpired) => {
                {
                    let mut state = self.state.lock().unwrap();
                    state.connection = StoreConnection::Expired;
                    state.owned = OwnedState::Error;
                    state.owned_error = StoreError::LoginExpired.to_string();
                }
                self.notify(notice::login_expired());
            }
            Err(error) => {
                let mut state = self.state.lock().unwrap();
                state.owned = OwnedState::Error;
                state.owned_error = error.to_string();
            }
        }
        self.changed();
    }

    /// An owned game, else a game from a collection opened since sign-in.
    pub fn game(&self, game_id: &str) -> Option<ItchGame> {
        let state = self.state.lock().unwrap();
        state
            .games
            .iter()
            .find(|game| game.game_id == game_id)
            .or_else(|| state.collection_games.get(game_id).map(|entry| &entry.game))
            .cloned()
    }

    // --- collections ------------------------------------------------------------------

    /// Why collections can't be read now: `None` when they can (signed in
    /// with an API key, butler ready), else the state the UI shows or the
    /// refusal. A browser (OAuth) sign-in never asks butler: itch.io gives
    /// third-party apps no `collection:view` scope.
    fn collections_gate(&self) -> Result<i64, Result<ItchCollectionsState, ItchCollectionsError>> {
        let (connection, tool, profile_id) = {
            let state = self.state.lock().unwrap();
            (state.connection, state.tool.clone(), state.profile_id)
        };
        if connection != StoreConnection::Connected || profile_id <= 0 {
            return Err(Ok(ItchCollectionsState::NotConnected));
        }
        if self.itch_config().signed_in_with != LoginVia::ApiKey.as_str() {
            return Err(Ok(ItchCollectionsState::NeedsApiKey));
        }
        if tool != ToolPhase::Installed {
            return Err(Err(ItchCollectionsError::new(
                collections_code::BUTLER_FAILED,
                COLLECTIONS_BUTLER,
            )));
        }
        Ok(profile_id)
    }

    /// A failed collections call as GRID's fixed words, the login state kept
    /// in step; one log line without butler's words.
    fn collections_error(&self, error: StoreError, other: &str) -> ItchCollectionsError {
        let refused = match error {
            StoreError::Network(_) => {
                ItchCollectionsError::new(collections_code::NETWORK, COLLECTIONS_NETWORK)
            }
            StoreError::ToolMissing(_) | StoreError::ToolFailed { .. } => {
                ItchCollectionsError::new(collections_code::BUTLER_FAILED, COLLECTIONS_BUTLER)
            }
            StoreError::LoginExpired | StoreError::NotSignedIn => {
                let _ = self.store_error(StoreError::LoginExpired);
                ItchCollectionsError::new(
                    collections_code::NOT_CONNECTED,
                    COLLECTIONS_NOT_CONNECTED,
                )
            }
            StoreError::Refused(why) if why == SCOPE_REFUSED => {
                ItchCollectionsError::new(collections_code::KEY_LIMITED, COLLECTIONS_KEY_LIMITED)
            }
            _ => ItchCollectionsError::new(collections_code::OTHER, other),
        };
        tracing::info!("stores: itch.io collections not loaded ({})", refused.code);
        refused
    }

    /// `itch_collections`: the user's collections in itch.io's order, or
    /// why there are none to show (`not_connected`, `needs_api_key`).
    pub async fn collections(&self) -> Result<ItchCollections, ItchCollectionsError> {
        let profile_id = match self.collections_gate() {
            Ok(id) => id,
            Err(Ok(state)) => {
                return Ok(ItchCollections {
                    state,
                    collections: Vec::new(),
                })
            }
            Err(Err(refused)) => return Err(refused),
        };
        let found = self
            .api
            .collections(profile_id)
            .await
            .map_err(|e| self.collections_error(e, COLLECTIONS_OTHER))?;
        Ok(ItchCollections {
            state: ItchCollectionsState::Ok,
            collections: found
                .into_iter()
                .filter(|c| c.id > 0)
                .map(|c| ItchCollection {
                    id: c.id,
                    title: c.title.trim().to_string(),
                    games_count: c.games_count.max(0),
                })
                .collect(),
        })
    }

    /// `itch_collection_games`: a collection's downloadable games
    /// (`itch::collections`), each with its installed state, and how many
    /// the hide rules left out. The games are kept, so one the owned list
    /// doesn't have can install (`store_install`, `itch:<id>`, no key).
    pub async fn collection_games(
        &self,
        collection_id: i64,
        fresh: bool,
    ) -> Result<ItchCollectionGames, ItchCollectionsError> {
        let profile_id = match self.collections_gate() {
            Ok(id) => id,
            Err(Ok(ItchCollectionsState::NeedsApiKey)) => {
                return Err(ItchCollectionsError::new(
                    collections_code::NEEDS_API_KEY,
                    COLLECTIONS_NEED_KEY,
                ))
            }
            Err(Ok(_)) => {
                return Err(ItchCollectionsError::new(
                    collections_code::NOT_CONNECTED,
                    COLLECTIONS_NOT_CONNECTED,
                ))
            }
            Err(Err(refused)) => return Err(refused),
        };
        let items = self
            .api
            .collection_games(profile_id, collection_id, fresh)
            .await
            .map_err(|e| self.collections_error(e, COLLECTION_OTHER))?;
        let rows = self.installed_rows();
        let mut state = self.state.lock().unwrap();
        let owned_keys: HashMap<i64, i64> = state
            .games
            .iter()
            .filter_map(|game| {
                let id = game.game_id.parse::<i64>().ok()?;
                Some((id, game.download_key_id?))
            })
            .collect();
        let installed: HashSet<i64> = rows
            .iter()
            .filter_map(|row| row.store_id.parse::<i64>().ok())
            .chain(
                state
                    .games
                    .iter()
                    .filter(|game| game.installed.is_some())
                    .filter_map(|game| game.game_id.parse::<i64>().ok()),
            )
            .collect();
        let view =
            itch_collections::collection_view(&items, &owned_keys, &installed, Host::current());
        let updates: HashMap<String, String> = state
            .updates
            .iter()
            .map(|(id, update)| (id.clone(), update_version(update)))
            .collect();
        let host = Host::current();
        let games = view
            .games
            .iter()
            .map(|entry| {
                let id = entry.game.game_id.as_str();
                let game = match rows.iter().find(|row| row.store_id == id) {
                    Some(row) => {
                        installed_store_game(row, Some(&entry.game), &updates, &state, host)
                    }
                    None => available_store_game(&entry.game, &state, host),
                };
                ItchCollectionGame {
                    game,
                    owned: entry.owned,
                    free: entry.free,
                    installable: entry.installable,
                    store_url: entry.store_url.clone(),
                }
            })
            .collect();
        for entry in view.games {
            state
                .collection_games
                .insert(entry.game.game_id.clone(), entry);
        }
        Ok(ItchCollectionGames {
            collection_id,
            games,
            hidden: view.hidden,
        })
    }

    /// A collection game GRID may not install: a paid game the user doesn't
    /// own ("Buy on itch.io"). Owned games and games no collection listed
    /// pass.
    fn refuse_unowned(&self, store_id: &str) -> Result<(), String> {
        let state = self.state.lock().unwrap();
        let owned = state.games.iter().any(|game| game.game_id == store_id);
        match state.collection_games.get(store_id) {
            Some(entry) if !owned && !entry.installable => Err(format!(
                "Buy {} on itch.io first, then install it here.",
                entry.game.title
            )),
            _ => Ok(()),
        }
    }

    // --- updates ----------------------------------------------------------------------

    /// butler's updates for the itch rows among `rows` (`CheckUpdate`),
    /// kept for the update jobs. A new check forgets which updates finished
    /// since the last one.
    pub async fn find_updates(
        &self,
        rows: Vec<InstalledGame>,
    ) -> Result<Vec<ItchUpdate>, StoreError> {
        let found = self.api.check_updates(rows).await?;
        let mut state = self.state.lock().unwrap();
        state.updated.clear();
        state.updates = found
            .iter()
            .map(|update| (update.store_id.clone(), update.clone()))
            .collect();
        Ok(found)
    }

    /// Signed in, with butler ready (the update check runs then).
    pub fn ready(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.connection == StoreConnection::Connected && state.tool == ToolPhase::Installed
    }

    /// The `StoreError` a command returns, with the login state kept in
    /// step: an expired login flips the card to Login expired.
    pub fn store_error(&self, error: StoreError) -> String {
        if matches!(error, StoreError::LoginExpired) {
            let changed = {
                let mut state = self.state.lock().unwrap();
                let changed = state.connection == StoreConnection::Connected;
                state.connection = StoreConnection::Expired;
                changed
            };
            if changed {
                self.changed();
            }
        }
        error.to_string()
    }

    // --- library ----------------------------------------------------------------------

    pub fn library(&self, updates: &HashMap<String, String>) -> StoreLibrary {
        let config = self.itch_config();
        let rows = self.installed_rows();
        let state = self.state.lock().unwrap().clone();
        let status = assemble_status(&state, &config, &rows, &self.install_base_dir_for(&config));
        let (installed, available) = assemble_games(&state, &rows, updates, Host::current());
        StoreLibrary {
            status,
            installed,
            available,
            hidden_keys: Vec::new(),
        }
    }

    // --- Downloads ----------------------------------------------------------------------

    /// Every Downloads snapshot: an itch.io job that just finished gets its
    /// card, a failed one its error card, and the counts change.
    pub fn observe_downloads(&self, snapshot: &DownloadsSnapshot) {
        self.observe_rows(
            snapshot
                .entries
                .iter()
                .map(|entry| JobRow {
                    id: entry.id,
                    store: entry.job == "store",
                    kind: entry.kind,
                    key: entry.source_id.clone(),
                    title: entry.title.clone(),
                    completed: matches!(entry.status, DownloadStatus::Completed),
                    failed: matches!(entry.status, DownloadStatus::Failed),
                    error: entry.error.clone(),
                    silent_failed: entry.failure.as_ref().is_some_and(|failure| {
                        failure.code
                            == grid_core::library::queue::FailureCode::InstallerSilentFailed
                    }),
                })
                .collect(),
        );
    }

    fn observe_rows(&self, rows: Vec<JobRow>) {
        let prefix = format!("{SOURCE}:");
        let mut finished = Vec::new();
        {
            let mut announced = self.announced.lock().unwrap();
            for entry in &rows {
                if !entry.store
                    || !entry.key.starts_with(&prefix)
                    || !(entry.completed || entry.failed)
                {
                    continue;
                }
                if announced.insert(entry.id) {
                    finished.push(entry);
                }
            }
            let live: HashSet<u64> = rows.iter().map(|entry| entry.id).collect();
            announced.retain(|id| live.contains(id));
        }
        for entry in &finished {
            // A setup program fails silently only where GRID may not open
            // its window (TV mode), which words that card itself ("Couldn't
            // install <title> silently"), as for GOG.
            if entry.failed && entry.silent_failed {
                continue;
            }
            if entry.completed && entry.kind == "store_update" {
                let id = entry.key[prefix.len()..].to_string();
                let mut state = self.state.lock().unwrap();
                state.updates.remove(&id);
                state.updated.insert(id);
            }
            let card = if entry.completed {
                notice::finished(entry.kind, &entry.title, &entry.key)
            } else {
                notice::failed(entry.kind, &entry.title, &entry.error)
            };
            if let Some(card) = card {
                self.notify(card);
            }
        }
        if !finished.is_empty() {
            self.changed();
        }
    }

    // --- settings ----------------------------------------------------------------------

    pub fn set_install_dir(&self, path: &str) {
        let path = path.trim().to_string();
        self.write_itch_config(move |itch| itch.install_dir = path);
        self.changed();
    }

    /// Refuses an install while signed out or without butler.
    pub fn ensure_can_install(&self) -> Result<(), String> {
        let (connection, tool) = {
            let state = self.state.lock().unwrap();
            (state.connection, state.tool.clone())
        };
        match connection {
            StoreConnection::Connected => {}
            StoreConnection::Expired => return Err(StoreError::LoginExpired.to_string()),
            StoreConnection::NotConnected | StoreConnection::WaitingForBrowser => {
                return Err(StoreError::NotSignedIn.to_string())
            }
        }
        if let ToolPhase::Failed(problem) = &tool {
            return Err(problem.clone());
        }
        if tool != ToolPhase::Installed {
            return Err(StoreError::ToolMissing(TOOL_NAME).to_string());
        }
        Ok(())
    }

    /// Whether `url` is itch.io art the UI may load (itch.io's image hosts,
    /// the e2e mock's origin).
    pub fn is_art_url(&self, url: &str) -> bool {
        is_itch_art_url(url, &self.endpoints.art_origins)
    }

    // --- the commands' itch.io work ----------------------------------------------------

    /// `store_install_options` for itch.io: the game's uploads that can run
    /// here (`Install.GetUploads`, both lists), the default one
    /// recommended, and the install folder (butler's install location).
    async fn install_options_for(&self, store_id: &str) -> Result<StoreInstallOptions, String> {
        self.ensure_can_install()?;
        let game_id = game_id_of(store_id)?;
        self.refuse_unowned(store_id)?;
        let uploads = self
            .api
            .uploads(game_id, self.profile_id())
            .await
            .map_err(|e| self.store_error(e))?;
        let host = Host::current();
        let versions = upload_options(&uploads, host);
        if versions.is_empty() {
            return Err(no_upload_message(host));
        }
        {
            let mut state = self.state.lock().unwrap();
            let size = versions
                .iter()
                .find(|v| v.recommended)
                .map_or(0, |v| v.download_bytes);
            state.sizes.insert(store_id.to_string(), size);
            state.uploads.insert(store_id.to_string(), uploads);
        }
        let compat = Config::load(&self.config_path)
            .map(|config| config.default_compat_tool)
            .unwrap_or_default();
        let base = self.install_base_dir();
        tokio::task::spawn_blocking(move || install_options_ipc(versions, &base, &compat))
            .await
            .map_err(|e| e.to_string())
    }

    /// `store_install` for itch.io: the chosen upload (the request's
    /// `upload_id`, else the default one) as a Downloads job.
    async fn install_job_for(
        &self,
        store_id: String,
        request: StoreInstallRequest,
        ctx: JobCtx,
    ) -> Result<StoreJob, String> {
        self.ensure_can_install()?;
        let game_id = game_id_of(&store_id)?;
        self.refuse_unowned(&store_id)?;
        let profile_id = self.profile_id();
        let cached = self.state.lock().unwrap().uploads.get(&store_id).cloned();
        let uploads = match cached {
            Some(uploads) => uploads,
            None => self
                .api
                .uploads(game_id, profile_id)
                .await
                .map_err(|e| self.store_error(e))?,
        };
        let host = Host::current();
        let upload = choose_upload(&uploads, request.upload_id.trim(), host)?;
        let install_root = if request.install_dir.trim().is_empty() {
            self.install_base_dir()
        } else {
            request.install_dir.trim().to_string()
        };
        if install_root.is_empty() {
            return Err("Choose a library folder in Settings \u{203a} Library first.".to_string());
        }
        let (page, key) = {
            let state = self.state.lock().unwrap();
            // An owned page first, else the collection's (a free game the
            // owned list doesn't have installs without a key).
            let page = state.pages.get(&store_id).cloned().or_else(|| {
                state
                    .collection_games
                    .get(&store_id)
                    .map(|entry| entry.page.clone())
            });
            let key = state
                .games
                .iter()
                .find(|game| game.game_id == store_id)
                .and_then(|game| game.download_key_id);
            (page, key)
        };
        let game = page
            .or_else(|| uploads.game.clone())
            .filter(|game| game.id > 0)
            .unwrap_or_else(|| Game {
                id: game_id,
                title: self.game(&store_id).map(|g| g.title).unwrap_or_default(),
                ..Default::default()
            });
        let client = self.api.client().await.map_err(|e| self.store_error(e))?;
        let job_ctx = ItchJobCtx::new(
            ctx.registry,
            client,
            tokio::runtime::Handle::current(),
            profile_id,
            PathBuf::from(install_root),
            ctx.default_compat_tool,
            self.wizard_allowed.lock().unwrap().clone(),
        );
        Ok(itch_install::install_job(
            ItchInstallRequest {
                game,
                upload,
                download_key_id: key,
                compat_tool: request.compat_tool,
            },
            job_ctx,
        ))
    }

    /// `store_update` for itch.io: a job that, when it runs, takes the
    /// update the last check found (else checks this game again) and
    /// installs it over the row (`install::update_job`).
    fn update_job_for(&self, row: &InstalledGame, ctx: JobCtx) -> StoreJob {
        let found = self
            .state
            .lock()
            .unwrap()
            .updates
            .get(&row.store_id)
            .cloned();
        StoreJob {
            source: StoreKind::Itch,
            store_id: row.store_id.clone(),
            op: StoreOp::Update,
            title: row.title.clone(),
            drive: None,
            runner: Arc::new(UpdateRunner {
                api: self.api.clone(),
                runtime: tokio::runtime::Handle::try_current().ok(),
                row: row.clone(),
                found,
                ctx,
                profile_id: self.profile_id(),
                install_root: PathBuf::from(self.install_base_dir()),
                wizard_allowed: self.wizard_allowed.lock().unwrap().clone(),
                job: OnceLock::new(),
            }),
        }
    }

    /// Uninstall: butler's `Uninstall.Perform`, the folder and the row
    /// (`install::uninstall`). Without butler (after a Disconnect deleted
    /// it) GRID removes the folder and the row itself. Blocking.
    fn uninstall_row(&self, store_id: &str) -> Result<(), StoreError> {
        let registry = self
            .registry()
            .ok_or_else(|| StoreError::Refused("The library isn't open.".to_string()))?;
        let client = if self.api.tool_installed() {
            block_on(self.api.client()).ok()
        } else {
            None
        };
        let result = match client {
            Some(client) => {
                let ctx = ItchJobCtx::new(
                    registry.clone(),
                    client,
                    tokio::runtime::Handle::current(),
                    self.profile_id(),
                    PathBuf::from(self.install_base_dir()),
                    String::new(),
                    self.wizard_allowed.lock().unwrap().clone(),
                );
                itch_install::uninstall(&ctx, store_id)
            }
            None => uninstall_without_butler(&registry, store_id),
        };
        if result.is_ok() {
            let mut state = self.state.lock().unwrap();
            state.updated.remove(store_id);
            state.updates.remove(store_id);
        }
        result
    }
}

/// The UI's connection: waiting for the browser while a browser sign-in is
/// open, else the store's.
fn shown_connection(state: &ItchState) -> StoreConnection {
    if state.login == LoginPhase::WaitingForBrowser {
        StoreConnection::WaitingForBrowser
    } else {
        state.connection
    }
}

/// A second sign-in while the first one finishes.
fn finishing_sign_in() -> ItchLoginError {
    ItchLoginError::other(format!("GRID is finishing the sign-in to {STORE_NAME}."))
}

/// itch.io's `store-login` event: `outcome`, the username when connected,
/// the way in, and what went wrong (its words and code) when it didn't.
fn login_event(
    outcome: &str,
    username: String,
    via: LoginVia,
    failed: Option<ItchLoginError>,
) -> StoreLoginEvent {
    let (code, error) = failed.map_or((String::new(), String::new()), |failed| {
        (failed.code.to_string(), failed.message)
    });
    StoreLoginEvent {
        source: SOURCE.to_string(),
        outcome: outcome.to_string(),
        username,
        error,
        code,
        via: via.as_str().to_string(),
    }
}

fn browser_failed(error: &str) -> String {
    format!(
        "GRID couldn\u{2019}t open your web browser ({error}). Sign in with an API key instead."
    )
}

/// An itch.io store id as butler's game id.
fn game_id_of(store_id: &str) -> Result<i64, String> {
    store_id
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| "That isn\u{2019}t an itch.io game.".to_string())
}

fn no_upload_message(host: Host) -> String {
    if host.runs_windows_via_proton() {
        "This game has no Linux or Windows download GRID can install.".to_string()
    } else {
        "This game has no download GRID can install on this computer.".to_string()
    }
}

/// Removes an itch.io game GRID installed when butler is gone: its folder
/// (through the library's removal guard) and its row.
fn uninstall_without_butler(registry: &Registry, store_id: &str) -> Result<(), StoreError> {
    let row = registry
        .find_store(StoreKind::Itch, store_id.trim())?
        .ok_or_else(|| StoreError::Refused("That game isn't installed.".to_string()))?;
    let meta = ItchMeta::from_json(&row.store_meta);
    let dir = PathBuf::from(meta.install_dir.trim());
    if !dir.as_os_str().is_empty() && dir.is_dir() {
        match removal_refusal(&row, &dir) {
            None => std::fs::remove_dir_all(&dir).map_err(|e| {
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
    registry.remove_store(StoreKind::Itch, &row.store_id)?;
    Ok(())
}

/// Whether `url` is itch.io art: `https` on itch.io's hosts
/// (`img.itch.zone`, `*.itch.io`), or one of `extra_origins` (the e2e mock).
pub fn is_itch_art_url(url: &str, extra_origins: &[tauri::Url]) -> bool {
    let Ok(parsed) = tauri::Url::parse(url.trim()) else {
        return false;
    };
    if extra_origins
        .iter()
        .any(|origin| parsed.origin() == origin.origin())
    {
        return true;
    }
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    ["itch.zone", "itch.io"]
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

/// An upload's name in the dialog: its display name, else its file name,
/// with "(demo)" for a demo.
fn upload_label(upload: &Upload) -> String {
    let name = [upload.display_name.trim(), upload.filename.trim()]
        .into_iter()
        .find(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Upload {}", upload.id));
    if upload.demo {
        format!("{name} (demo)")
    } else {
        name
    }
}

/// An upload's own version: its build's user version (`1.2`), `None` when
/// itch.io names none (an upload without builds).
fn upload_version(upload: &Upload) -> Option<String> {
    upload
        .build
        .as_ref()
        .map(|build| build.user_version.trim())
        .filter(|version| !version.is_empty())
        .map(str::to_string)
}

/// The StorePlatform word for a build GRID runs (`linux` | `windows`; a
/// macOS build reads `macos`).
fn platform_word(platform: TargetPlatform) -> String {
    platform.as_str().to_string()
}

/// The install dialog's choices: every installable upload (both of
/// `Install.GetUploads`' lists) with a build that runs on `host`, the
/// default one ([`pick_default_upload`]) first and recommended, then
/// native builds before Windows builds through Proton, full games before
/// demos, newest first. A Windows build through Proton carries
/// [`PROTON_NOTE`].
pub fn upload_options(uploads: &Uploads, host: Host) -> Vec<StoreVersionOption> {
    let default = pick_default_upload(uploads, host).map(|(upload, _)| upload.id);
    let mut seen = HashSet::new();
    let mut options: Vec<(u8, bool, std::cmp::Reverse<i64>, StoreVersionOption)> = uploads
        .uploads
        .iter()
        .chain(uploads.incompatible_uploads.iter())
        .filter(|upload| upload.id > 0 && seen.insert(upload.id))
        .filter(|upload| is_installable(upload))
        .filter_map(|upload| {
            let (platform, tier) = upload_platform(upload, host)?;
            let recommended = Some(upload.id) == default;
            let size = u64::try_from(upload.size).unwrap_or(0);
            let option = StoreVersionOption {
                platform: platform_word(platform),
                recommended,
                download_bytes: size,
                disk_bytes: size,
                upload_id: Some(upload.id.to_string()),
                label: Some(upload_label(upload)),
                note: platform.needs_proton(host).then(|| PROTON_NOTE.to_string()),
                file_name: Some(upload.filename.trim().to_string()).filter(|f| !f.is_empty()),
                version: upload_version(upload),
                setup: Some(looks_like_setup(upload)),
            };
            let rank = if recommended { 0 } else { tier + 1 };
            Some((rank, upload.demo, std::cmp::Reverse(upload.id), option))
        })
        .collect();
    options.sort_by_key(|a| (a.0, a.1, a.2));
    options
        .into_iter()
        .map(|(_, _, _, option)| option)
        .collect()
}

/// The upload a confirmed install takes: the one named by `upload_id`
/// (when it can run here), else the default one.
pub fn choose_upload(uploads: &Uploads, upload_id: &str, host: Host) -> Result<Upload, String> {
    if upload_id.is_empty() {
        return pick_default_upload(uploads, host)
            .map(|(upload, _)| upload)
            .ok_or_else(|| no_upload_message(host));
    }
    let wanted: i64 = upload_id
        .parse()
        .map_err(|_| "GRID doesn\u{2019}t know that download.".to_string())?;
    let upload = uploads
        .uploads
        .iter()
        .chain(uploads.incompatible_uploads.iter())
        .find(|upload| upload.id == wanted)
        .ok_or_else(|| "That download isn\u{2019}t on itch.io any more.".to_string())?;
    if !is_installable(upload) || upload_platform(upload, host).is_none() {
        return Err("GRID can\u{2019}t install that download on this computer.".to_string());
    }
    Ok(upload.clone())
}

/// `StoreInstallOptions` for the install dialog: the uploads, no language
/// or DLC choice, and butler's install location (`<library>/itch.io`;
/// butler makes the game's own folder inside it).
pub fn install_options_ipc(
    versions: Vec<StoreVersionOption>,
    base_dir: &str,
    compat_tool: &str,
) -> StoreInstallOptions {
    let probe = (!base_dir.is_empty()).then(|| PathBuf::from(base_dir));
    let free_bytes = probe
        .as_deref()
        .and_then(grid_core::library::relocate::free_space)
        .unwrap_or(0);
    let volume = probe
        .as_deref()
        .and_then(|path| path.ancestors().find(|dir| dir.is_dir()))
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    StoreInstallOptions {
        versions,
        languages: Vec::new(),
        default_language: String::new(),
        dlc: Vec::new(),
        install_dir: base_dir.to_string(),
        free_bytes,
        volume,
        compat_tool: compat_tool.to_string(),
    }
}

// --- the update job -------------------------------------------------------------------

/// `store_update`'s runner: the trait builds the job synchronously, so the
/// butlerd connection and the update are found when it runs (on the
/// blocking pool), then `install::update_job` does the work.
struct UpdateRunner {
    api: Arc<dyn ItchApi>,
    runtime: Option<tokio::runtime::Handle>,
    row: InstalledGame,
    found: Option<ItchUpdate>,
    ctx: JobCtx,
    profile_id: i64,
    install_root: PathBuf,
    wizard_allowed: Arc<dyn Fn() -> bool + Send + Sync>,
    job: OnceLock<StoreJob>,
}

impl UpdateRunner {
    fn resolve(&self) -> Result<StoreJob, LibraryError> {
        let runtime = self
            .runtime
            .clone()
            .or_else(|| tokio::runtime::Handle::try_current().ok())
            .ok_or_else(|| LibraryError::Extract("GRID couldn't reach butler.".to_string()))?;
        let refused = |e: StoreError| LibraryError::Extract(e.to_string());
        let (client, update) = runtime.block_on(async {
            let client = self.api.client().await.map_err(refused)?;
            let update = match &self.found {
                Some(update) => Some(update.clone()),
                None => update::check_updates(&client, std::slice::from_ref(&self.row))
                    .await
                    .map_err(refused)?
                    .into_iter()
                    .find(|update| update.store_id == self.row.store_id),
            };
            Ok::<_, LibraryError>((client, update))
        })?;
        let update = update
            .ok_or_else(|| LibraryError::Extract(format!("{} is up to date.", self.row.title)))?;
        let ctx = ItchJobCtx::new(
            self.ctx.registry.clone(),
            client,
            runtime,
            self.profile_id,
            self.install_root.clone(),
            self.ctx.default_compat_tool.clone(),
            self.wizard_allowed.clone(),
        );
        Ok(itch_install::update_job(&self.row, &update, ctx))
    }
}

impl StoreJobRunner for UpdateRunner {
    fn download(
        &self,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64, u64, f64),
    ) -> Result<(), LibraryError> {
        let job = match self.job.get() {
            Some(job) => job.clone(),
            None => {
                let job = self.resolve()?;
                let _ = self.job.set(job.clone());
                job
            }
        };
        job.runner.download(cancel, progress)
    }

    fn finalize(&self, sink: &mut dyn StoreProgressSink) -> Result<String, LibraryError> {
        match self.job.get() {
            Some(job) => job.runner.finalize(sink),
            None => Err(LibraryError::Extract(
                "The download didn't finish.".to_string(),
            )),
        }
    }
}

/// A verify: butler has no file check.
struct NoVerify;

impl StoreJobRunner for NoVerify {
    fn download(
        &self,
        _cancel: &AtomicBool,
        _progress: &mut dyn FnMut(u64, u64, f64),
    ) -> Result<(), LibraryError> {
        Err(LibraryError::Extract(NO_VERIFY.to_string()))
    }
    fn finalize(&self, _sink: &mut dyn StoreProgressSink) -> Result<String, LibraryError> {
        Err(LibraryError::Extract(NO_VERIFY.to_string()))
    }
}

impl StoreBackend for ItchStore {
    fn kind(&self) -> StoreKind {
        StoreKind::Itch
    }
    fn status(&self) -> StoreStatus {
        ItchStore::status(self)
    }
    fn connection(&self) -> StoreConnection {
        ItchStore::connection(self)
    }
    fn changed(&self) {
        ItchStore::changed(self)
    }
    fn load(&self) {
        ItchStore::load(self)
    }
    fn run_login_check(self: Arc<Self>) -> BoxFut<'static, ()> {
        Box::pin(async move { ItchStore::check_login(&self).await })
    }
    fn observe_downloads(&self, snapshot: &DownloadsSnapshot) {
        ItchStore::observe_downloads(self, snapshot)
    }
    fn login_spec(&self) -> LoginSpec {
        // Never opened: `begin_login` and `prepare_login` refuse first.
        let url = tauri::Url::parse(&self.endpoints.authorize)
            .or_else(|_| tauri::Url::parse(auth::ITCH_AUTHORIZE_URL))
            .expect("a valid authorize URL");
        LoginSpec {
            store_name: STORE_NAME.to_string(),
            login_url: url.clone(),
            finish: url,
            finish_query: None,
            code_param: "code",
            user_agent: None,
        }
    }
    fn begin_login(&self) -> Result<(), String> {
        Err(ITCH_SIGNS_IN_IN_BROWSER.to_string())
    }
    fn prepare_login(self: Arc<Self>) -> BoxFut<'static, Result<LoginSpec, String>> {
        Box::pin(async { Err(ITCH_SIGNS_IN_IN_BROWSER.to_string()) })
    }
    fn login_window_failed(&self, _error: &str) {}
    fn login_cancelled(&self) {
        // The generic Cancel: stops the browser wait.
        self.cancel_login();
    }
    fn login_redirect_failed(&self) {}
    fn run_finish_login(self: Arc<Self>, _code: SecretString) -> BoxFut<'static, ()> {
        // No login window ever hands itch.io a code.
        Box::pin(async {})
    }
    fn disconnect(&self) -> Result<(), String> {
        ItchStore::disconnect(self)
    }
    fn run_install_tool(self: Arc<Self>) -> BoxFut<'static, ()> {
        Box::pin(async move { ItchStore::install_tool(&self).await })
    }
    fn run_refresh(self: Arc<Self>, announce: bool) -> BoxFut<'static, ()> {
        Box::pin(async move { ItchStore::refresh_owned(&self, announce).await })
    }
    fn library(&self, updates: &HashMap<String, String>) -> StoreLibrary {
        ItchStore::library(self, updates)
    }
    fn check_updates(self: Arc<Self>, app: tauri::AppHandle) {
        use tauri::Manager as _;
        let updates = app.state::<crate::commands::AppState>().updates.clone();
        updates.spawn_store_check(app, self);
    }
    fn set_install_dir(&self, path: &str) {
        ItchStore::set_install_dir(self, path)
    }
    fn set_cloud_saves(&self, _on: bool) {
        // itch.io has no cloud saves.
    }
    fn ensure_can_install(&self) -> Result<(), String> {
        ItchStore::ensure_can_install(self)
    }
    fn install_options(
        self: Arc<Self>,
        store_id: String,
    ) -> BoxFut<'static, Result<StoreInstallOptions, String>> {
        Box::pin(async move { self.install_options_for(&store_id).await })
    }
    fn install_job(
        self: Arc<Self>,
        store_id: String,
        request: StoreInstallRequest,
        ctx: JobCtx,
    ) -> BoxFut<'static, Result<StoreJob, String>> {
        Box::pin(async move { self.install_job_for(store_id, request, ctx).await })
    }
    fn update_job(&self, row: &InstalledGame, ctx: JobCtx) -> StoreJob {
        self.update_job_for(row, ctx)
    }
    fn repair_job(&self, row: &InstalledGame, _ctx: JobCtx) -> StoreJob {
        StoreJob {
            source: StoreKind::Itch,
            store_id: row.store_id.clone(),
            op: StoreOp::Repair,
            title: row.title.clone(),
            drive: None,
            runner: Arc::new(NoVerify),
        }
    }
    fn dlc_job(
        self: Arc<Self>,
        _row: InstalledGame,
        _dlc_id: String,
        _ctx: JobCtx,
    ) -> BoxFut<'static, Result<StoreJob, String>> {
        Box::pin(async { Err(format!("{STORE_NAME} games have no DLC in GRID.")) })
    }
    fn remove_dlc(
        &self,
        _registry: &Registry,
        _row: &InstalledGame,
        _dlc_id: &str,
    ) -> Result<(), StoreError> {
        Err(StoreError::Refused(format!(
            "{STORE_NAME} games have no DLC in GRID."
        )))
    }
    fn uninstall(&self, _registry: &Registry, store_id: &str) -> Result<(), StoreError> {
        self.uninstall_row(store_id)
    }
    fn game_settings(&self, row: &InstalledGame) -> StoreGameSettings {
        StoreGameSettings {
            install_dir: row.native_game_dir.clone(),
            executable: row.native_executable_path.clone(),
            exe_user_pinned: row.native_launch_source == LAUNCH_SOURCE_USER,
            launch_parameters: row.native_launch_parameters.clone(),
            compat_tool: row.native_compat_tool.clone(),
            wineprefix: row.native_wineprefix.clone(),
            cloud_saves: false,
        }
    }
    fn apply_game_settings(
        &self,
        row: InstalledGame,
        settings: &StoreGameSettings,
    ) -> InstalledGame {
        apply_game_settings(row, settings, Host::current())
    }
    fn windows_version(&self, row: &InstalledGame) -> bool {
        is_windows_build(row)
    }
    fn executable_builds(&self, row: &InstalledGame) -> Vec<bool> {
        executable_builds(row, Host::current())
    }
    fn cloud_enabled(&self, _row: &InstalledGame) -> bool {
        false
    }
    fn cloud_state<'a>(
        &'a self,
        _row: &'a InstalledGame,
    ) -> BoxFut<'a, Result<StoreCloudState, String>> {
        Box::pin(async {
            Ok(StoreCloudState {
                state: "none".to_string(),
                synced_at: 0,
                locations: Vec::new(),
                conflict: None,
            })
        })
    }
    fn cloud_sync<'a>(
        &'a self,
        _registry: &'a Registry,
        _row: &'a InstalledGame,
        _mode: SyncMode,
    ) -> BoxFut<'a, Result<StoreCloudState, String>> {
        Box::pin(async { Err(format!("{STORE_NAME} has no cloud saves.")) })
    }
    fn sync_before_launch<'a>(
        &'a self,
        _registry: &'a Registry,
        _row: &'a InstalledGame,
    ) -> BoxFut<'a, Result<(), StoreSaveConflict>> {
        Box::pin(async { Ok(()) })
    }
    fn sync_after_session<'a>(
        &'a self,
        _registry: &'a Registry,
        _row: &'a InstalledGame,
    ) -> BoxFut<'a, ()> {
        Box::pin(async {})
    }
    fn is_art_url(&self, url: &str) -> bool {
        ItchStore::is_art_url(self, url)
    }
}

/// Whether the installed build is a Windows one (its meta's platform).
fn is_windows_build(row: &InstalledGame) -> bool {
    ItchMeta::from_json(&row.store_meta).platform == TargetPlatform::Windows.as_str()
}

/// Game Settings' executable list for an itch row, best first: the
/// installed build's programs, then (on a Linux host, where a Windows build
/// runs through Proton) the other build's, so a game whose build GRID
/// guessed wrong can be switched by picking its program.
fn executable_builds(row: &InstalledGame, host: Host) -> Vec<bool> {
    let windows = is_windows_build(row);
    if host.runs_windows_via_proton() {
        vec![windows, !windows]
    } else {
        vec![windows]
    }
}

/// Whether `path` is a Windows program (`.exe`).
fn is_exe(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

/// The row as `platform`'s build: the meta's platform, the registry slug,
/// and the Wine prefix (the game's own, made on first launch) for a Windows
/// build that runs through Proton; none for a native one.
fn switch_build(mut row: InstalledGame, platform: TargetPlatform, host: Host) -> InstalledGame {
    let mut meta = ItchMeta::from_json(&row.store_meta);
    meta.platform = platform.as_str().to_string();
    if platform.needs_proton(host) {
        let prefix = meta
            .prefix
            .clone()
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| {
                default_prefix(Path::new(row.native_game_dir.trim()))
                    .to_string_lossy()
                    .into_owned()
            });
        meta.prefix = Some(prefix.clone());
        row.native_wineprefix = prefix;
    } else {
        row.native_wineprefix = String::new();
    }
    row.platform_slug = platform.slug().to_string();
    row.store_meta = meta.to_json();
    row
}

/// The row after Game Settings' Save: a different executable becomes the
/// user's pin (an update keeps it). On a Linux host a picked `.exe` makes
/// the row its Windows build (through Proton), and a picked Linux program
/// its Linux build. The compat tool only for a Windows build. No cloud
/// saves.
pub(crate) fn apply_game_settings(
    mut row: InstalledGame,
    settings: &StoreGameSettings,
    host: Host,
) -> InstalledGame {
    let executable = settings.executable.trim();
    if !executable.is_empty() && executable != row.native_executable_path {
        row.native_executable_path = executable.to_string();
        row.native_launch_source = LAUNCH_SOURCE_USER.to_string();
        if host.runs_windows_via_proton() && is_exe(executable) != is_windows_build(&row) {
            let platform = if is_exe(executable) {
                TargetPlatform::Windows
            } else {
                TargetPlatform::Linux
            };
            row = switch_build(row, platform, host);
        }
    }
    row.native_launch_parameters = settings.launch_parameters.trim().to_string();
    row.native_compat_tool = if is_windows_build(&row) || !row.native_wineprefix.is_empty() {
        settings.compat_tool.trim().to_string()
    } else {
        String::new()
    };
    row
}

/// The parts of a Downloads entry [`ItchStore::observe_downloads`] reads.
struct JobRow {
    id: u64,
    store: bool,
    kind: &'static str,
    key: String,
    title: String,
    completed: bool,
    failed: bool,
    error: String,
    /// Its setup program's silent runs failed where GRID may not open the
    /// setup window (TV mode).
    silent_failed: bool,
}

/// butler's download size for the cards.
fn tool_size_bytes() -> u64 {
    tools::host_asset(StoreTool::Butler).map_or(0, |asset| asset.size)
}

// --- status and library assembly (pure) --------------------------------------------

fn assemble_status(
    state: &ItchState,
    config: &ItchConfig,
    rows: &[InstalledGame],
    install_dir: &str,
) -> StoreStatus {
    let pin = tools::pin(StoreTool::Butler);
    let (tool_state, error, done, total) = match &state.tool {
        ToolPhase::NotInstalled => (ToolState::NotInstalled, String::new(), 0, 0),
        ToolPhase::Installing { done, total } => {
            (ToolState::Installing, String::new(), *done, *total)
        }
        ToolPhase::Installed => (ToolState::Installed, String::new(), 0, 0),
        ToolPhase::Failed(message) => (ToolState::Failed, message.clone(), 0, 0),
    };
    let connection = shown_connection(state);
    let installed_count = rows.len() as u32;
    let installed_bytes = rows
        .iter()
        .map(|row| row.filesize_bytes.max(0) as u64)
        .sum();
    let in_rail = state.connection != StoreConnection::NotConnected || installed_count > 0;
    let username = if state.connection == StoreConnection::NotConnected {
        String::new()
    } else if state.username.is_empty() {
        config.username.clone()
    } else {
        state.username.clone()
    };
    StoreStatus {
        source: SOURCE.to_string(),
        connection,
        username,
        tool: ToolStatus {
            name: TOOL_NAME.to_string(),
            version: pin.version.to_string(),
            state: tool_state,
            size_bytes: tool_size_bytes(),
            error,
            license: pin.license.to_string(),
            source_url: pin.source_url.to_string(),
            done,
            total,
        },
        owned: state.owned,
        owned_error: state.owned_error.clone(),
        owned_count: state.games.len() as u32,
        installed_count,
        installed_bytes,
        refreshed_at: state.refreshed_at,
        cloud_saves: false,
        install_dir: install_dir.to_string(),
        in_rail,
        last_error: state.last_error.clone(),
        steam: None,
        itch: Some(itch_card(state, config)),
    }
}

/// The card's "Signed in with" and "Not shown" facts: the way in while
/// signed in (connected or expired), the hidden counts from the last owned
/// list (zero before one loads, and after Disconnect).
fn itch_card(state: &ItchState, config: &ItchConfig) -> ItchCard {
    let signed_in_with = match config.signed_in_with.as_str() {
        _ if state.connection == StoreConnection::NotConnected => "",
        via @ ("browser" | "api_key") => via,
        _ => "",
    };
    let hidden = &state.hidden;
    ItchCard {
        signed_in_with: signed_in_with.to_string(),
        hidden: ItchHiddenCounts {
            browser: hidden.browser,
            macos_only: hidden.macos_only,
            not_game: hidden.not_game,
        },
    }
}

/// The StorePlatforms of an owned game (`linux` | `windows`; macOS builds
/// aren't a GRID platform).
fn game_platforms(game: &ItchGame) -> Vec<String> {
    let mut platforms = Vec::new();
    if game.linux {
        platforms.push(TargetPlatform::Linux.as_str().to_string());
    }
    if game.windows {
        platforms.push(TargetPlatform::Windows.as_str().to_string());
    }
    platforms
}

/// Why an owned game can't install on `host` (`""` when it can).
fn not_supported(game: &ItchGame, host: Host) -> String {
    let runs = match host.native_platform() {
        TargetPlatform::Linux => game.linux || (host.runs_windows_via_proton() && game.windows),
        TargetPlatform::Windows => game.windows,
        TargetPlatform::Macos => game.macos,
    };
    if runs {
        String::new()
    } else if host.runs_windows_via_proton() {
        "No Linux or Windows version".to_string()
    } else {
        "No version for this computer".to_string()
    }
}

fn assemble_games(
    state: &ItchState,
    rows: &[InstalledGame],
    updates: &HashMap<String, String>,
    host: Host,
) -> (Vec<StoreGame>, Vec<StoreGame>) {
    // The owned list's facts, else a collection's (a game installed from a
    // collection the owned list doesn't have).
    let mut games: HashMap<&str, &ItchGame> = state
        .collection_games
        .iter()
        .map(|(id, entry)| (id.as_str(), &entry.game))
        .collect();
    games.extend(state.games.iter().map(|game| (game.game_id.as_str(), game)));
    let installed: Vec<StoreGame> = rows
        .iter()
        .map(|row| {
            let game = games.get(row.store_id.as_str()).copied();
            installed_store_game(row, game, updates, state, host)
        })
        .collect();
    let installed_ids: HashSet<&str> = rows.iter().map(|row| row.store_id.as_str()).collect();
    let available = state
        .games
        .iter()
        .filter(|game| !game.game_id.is_empty())
        .filter(|game| !installed_ids.contains(game.game_id.as_str()))
        .map(|game| available_store_game(game, state, host))
        .collect();
    (installed, available)
}

/// An installed itch.io row as a `StoreGame`, with the itch.io facts of
/// `game` when GRID has them.
fn installed_store_game(
    row: &InstalledGame,
    game: Option<&ItchGame>,
    updates: &HashMap<String, String>,
    state: &ItchState,
    host: Host,
) -> StoreGame {
    let meta = ItchMeta::from_json(&row.store_meta);
    let update = updates
        .get(&row.store_id)
        .filter(|_| !state.updated.contains(&row.store_id));
    let installed_platform = TargetPlatform::parse(&meta.platform)
        .map(platform_word)
        .or_else(|| Some(platform_word(host.native_platform())));
    StoreGame {
        key: GameKey::store(StoreKind::Itch, row.store_id.clone()).to_string(),
        source: SOURCE.to_string(),
        store_id: row.store_id.clone(),
        title: row.title.clone(),
        installed: true,
        cover: game
            .map(|game| game.cover.clone())
            .filter(|cover| !cover.is_empty())
            .unwrap_or_else(|| row.cover_large_path.clone()),
        screenshots: Vec::new(),
        description: game
            .map(|game| game.short_text.clone())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| row.description.clone()),
        developer: game
            .map(|game| game.developer.clone())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| row.companies.clone()),
        genres: Vec::new(),
        year: String::new(),
        platforms: game
            .map(game_platforms)
            .unwrap_or_else(|| installed_platform.clone().into_iter().collect::<Vec<_>>()),
        installed_platform,
        download_bytes: 0,
        disk_bytes: row.filesize_bytes.max(0) as u64,
        version: meta.version_label.clone(),
        update_version: update.cloned().unwrap_or_default(),
        origin: Some(ORIGIN.to_string()),
        not_supported: String::new(),
        dlc: Vec::new(),
        cloud: "none".to_string(),
        last_sync: 0,
        install_dir: row.native_game_dir.clone(),
        compat_tool: row.native_compat_tool.clone(),
        itch: Some(ItchGameFacts {
            build_file: meta.build_file.clone(),
            via_installer: meta.via_installer,
        }),
    }
}

/// An itch.io game that isn't installed as a `StoreGame`.
fn available_store_game(game: &ItchGame, state: &ItchState, host: Host) -> StoreGame {
    let size = state.sizes.get(&game.game_id).copied().unwrap_or(0);
    StoreGame {
        key: GameKey::store(StoreKind::Itch, game.game_id.clone()).to_string(),
        source: SOURCE.to_string(),
        store_id: game.game_id.clone(),
        title: game.title.clone(),
        installed: false,
        cover: game.cover.clone(),
        screenshots: Vec::new(),
        description: game.short_text.clone(),
        developer: game.developer.clone(),
        genres: Vec::new(),
        year: String::new(),
        platforms: game_platforms(game),
        installed_platform: None,
        download_bytes: size,
        disk_bytes: size,
        version: String::new(),
        update_version: String::new(),
        origin: None,
        not_supported: not_supported(game, host),
        dlc: Vec::new(),
        cloud: "none".to_string(),
        last_sync: 0,
        install_dir: String::new(),
        compat_tool: String::new(),
        itch: None,
    }
}

// --- notices --------------------------------------------------------------------------

/// itch.io's `store-notice` cards, in the GameStores card's words. Only what
/// happens in the background, as Amazon's.
pub mod notice {
    use super::{StoreNotice, STORE_NAME, TOOL_NAME};
    use crate::commands::stores::StoreNoticeAction;

    fn card(message: String, error: bool, action: Option<StoreNoticeAction>) -> StoreNotice {
        StoreNotice {
            source: Some(super::SOURCE.to_string()),
            message,
            detail: String::new(),
            error,
            action,
        }
    }

    fn action(kind: &str, key: Option<&str>, title: Option<&str>) -> Option<StoreNoticeAction> {
        Some(StoreNoticeAction {
            kind: kind.to_string(),
            key: key.map(str::to_string),
            title: title.map(str::to_string),
        })
    }

    /// butler starts installing before a sign-in.
    pub fn tool_installing(size: u64) -> StoreNotice {
        let size = crate::stores_service::gog::notice::size_label(size);
        let size = if size.is_empty() {
            String::new()
        } else {
            format!(" ({size})")
        };
        card(
            format!("Installing {TOOL_NAME}{size} for {STORE_NAME}\u{2026}"),
            false,
            None,
        )
    }

    pub fn tool_installed() -> StoreNotice {
        card(format!("{TOOL_NAME} installed"), false, None)
    }

    pub fn tool_failed(why: &str) -> StoreNotice {
        card(
            format!("Couldn\u{2019}t install {TOOL_NAME}: {why}"),
            true,
            action("install_tool", None, None),
        )
    }

    pub fn games_found(count: usize, to_install: usize) -> StoreNotice {
        let games = if count == 1 { "game" } else { "games" };
        card(
            format!("{STORE_NAME}: {count} {games} found \u{b7} {to_install} to install"),
            false,
            None,
        )
    }

    pub fn login_expired() -> StoreNotice {
        card(
            format!("Your {STORE_NAME} login expired. Sign in again to install and update games."),
            true,
            action("sign_in", None, None),
        )
    }

    pub fn installed(title: &str, key: &str) -> StoreNotice {
        card(
            format!("{title} installed"),
            false,
            action("play", Some(key), Some(title)),
        )
    }

    /// "Frog Quest: update 1.2 is available", or without a version when
    /// butler names none.
    pub fn update_available(title: &str, version: &str) -> StoreNotice {
        let message = if version.trim().is_empty() {
            format!("{title}: an update is available")
        } else {
            format!("{title}: update {} is available", version.trim())
        };
        card(message, false, action("show_updates", None, None))
    }

    pub fn finished(kind: &str, title: &str, key: &str) -> Option<StoreNotice> {
        match kind {
            "store_install" => Some(installed(title, key)),
            "store_update" => Some(card(
                format!("{title} updated"),
                false,
                action("play", Some(key), Some(title)),
            )),
            _ => None,
        }
    }

    pub fn failed(kind: &str, title: &str, error: &str) -> Option<StoreNotice> {
        let what = match kind {
            "store_install" => "install",
            "store_update" => "update",
            _ => return None,
        };
        let mut notice = card(
            format!("Couldn\u{2019}t {what} {title}"),
            true,
            action("open_downloads", None, None),
        );
        notice.detail = error.to_string();
        Some(notice)
    }
}

/// The version an update shows: butler's label, else "latest" (the UI
/// needs it non-empty).
pub fn update_version(update: &ItchUpdate) -> String {
    let label = update.version_label.trim();
    if label.is_empty() {
        "latest".to_string()
    } else {
        label.to_string()
    }
}

/// What tells two builds apart: the build id, else the upload id.
pub fn update_build_id(update: &ItchUpdate) -> String {
    update
        .build
        .as_ref()
        .map(|b| b.id)
        .filter(|id| *id > 0)
        .map(|id| format!("build-{id}"))
        .unwrap_or_else(|| format!("upload-{}", update.upload.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_core::stores::itch::launch::{HostArch, HostOs};
    use grid_core::stores::itch::types::{Build, Platforms};
    use grid_core::stores::GameSource;
    use tokio::sync::oneshot;

    const FAKE: &str = "FAKE-STORE-TOKEN-not-real";
    const LINUX: Host = Host {
        os: HostOs::Linux,
        arch: HostArch::Amd64,
    };
    const WINDOWS: Host = Host {
        os: HostOs::Windows,
        arch: HostArch::Amd64,
    };

    /// A scripted itch.io.
    #[derive(Default)]
    struct FakeItch {
        tool: Mutex<bool>,
        tool_result: Mutex<Option<Result<(), String>>>,
        bind_error: Mutex<Option<ItchAuthError>>,
        binds: Mutex<u32>,
        /// What the browser's callback answers (the test sends it).
        callback: Mutex<Option<oneshot::Receiver<Result<SecretString, ItchAuthError>>>>,
        oauth: Mutex<Option<Result<ItchAccount, &'static str>>>,
        /// Whether each `login_oauth` got a well-formed verifier (never the
        /// value itself).
        oauth_verified: Mutex<Vec<bool>>,
        key: Mutex<Option<Result<ItchAccount, &'static str>>>,
        keys_sent: Mutex<u32>,
        saved: Mutex<Option<SavedLogin>>,
        saved_calls: Mutex<Vec<i64>>,
        owned: Mutex<Option<Result<ItchOwned, &'static str>>>,
        uploads: Mutex<Option<Uploads>>,
        updates: Mutex<Option<Result<Vec<ItchUpdate>, &'static str>>>,
        disconnects: Mutex<Vec<i64>>,
        disconnect_error: Mutex<Option<io::ErrorKind>>,
        shutdowns: Mutex<u32>,
        /// What `relink` answers (default: nothing to relink).
        relinks: Mutex<Option<Result<Vec<Relink>, &'static str>>>,
        /// Each `relink` call: the itch folder and the rows' store ids.
        relink_calls: Mutex<Vec<(PathBuf, Vec<String>)>>,
        /// What `collections` answers (default: none), and its calls.
        collections: Mutex<Option<Result<Vec<Collection>, &'static str>>>,
        collections_calls: Mutex<Vec<i64>>,
        /// What `collection_games` answers (default: none), and each
        /// call's `(profile, collection, fresh)`.
        collection_items: Mutex<Option<Result<Vec<CollectionGame>, &'static str>>>,
        collection_calls: Mutex<Vec<(i64, i64, bool)>>,
    }

    fn err_of(text: &str) -> StoreError {
        match text {
            "expired" => StoreError::LoginExpired,
            "network" => StoreError::Network("itch.io".to_string()),
            other => StoreError::Refused(other.to_string()),
        }
    }

    impl ItchApi for FakeItch {
        fn endpoints(&self) -> ItchEndpoints {
            ItchEndpoints::at("http://127.0.0.1:4500")
        }
        fn tool_installed(&self) -> bool {
            *self.tool.lock().unwrap()
        }
        fn install_tool<'a>(
            &'a self,
            mut progress: Box<dyn FnMut(u64, u64) + Send + 'a>,
        ) -> BoxFut<'a, Result<(), StoreError>> {
            let result = self.tool_result.lock().unwrap().take().unwrap_or(Ok(()));
            Box::pin(async move {
                progress(100, 100);
                match result {
                    Ok(()) => {
                        *self.tool.lock().unwrap() = true;
                        Ok(())
                    }
                    Err(e) => Err(StoreError::Refused(e)),
                }
            })
        }
        fn bind_callback(&self) -> BoxFut<'_, Result<CallbackWait, ItchAuthError>> {
            *self.binds.lock().unwrap() += 1;
            let error = self.bind_error.lock().unwrap().take();
            let answer = self.callback.lock().unwrap().take();
            Box::pin(async move {
                if let Some(error) = error {
                    return Err(error);
                }
                let wait: CallbackWait = Box::new(move |state, _timeout, cancel| {
                    Box::pin(async move {
                        assert!(!state.is_empty());
                        let Some(answer) = answer else {
                            cancel.await;
                            return Err(ItchAuthError::Cancelled);
                        };
                        tokio::select! {
                            got = answer => got.unwrap_or(Err(ItchAuthError::Cancelled)),
                            () = cancel => Err(ItchAuthError::Cancelled),
                        }
                    })
                });
                Ok(wait)
            })
        }
        fn begin_login(&self) -> Result<ItchLogin, ItchAuthError> {
            auth::begin_login_at(&self.endpoints().authorize)
        }
        fn login_oauth(
            &self,
            _code: SecretString,
            verifier: SecretString,
        ) -> BoxFut<'_, Result<ItchAccount, StoreError>> {
            // A Debug of a SecretString is redacted: only its presence is
            // checked here.
            self.oauth_verified
                .lock()
                .unwrap()
                .push(format!("{verifier:?}").contains("REDACTED"));
            let result = self
                .oauth
                .lock()
                .unwrap()
                .take()
                .unwrap_or(Err("no script"));
            Box::pin(async move { result.map_err(err_of) })
        }
        fn login_api_key(&self, _key: SecretString) -> BoxFut<'_, Result<ItchAccount, StoreError>> {
            *self.keys_sent.lock().unwrap() += 1;
            let result = self.key.lock().unwrap().take().unwrap_or(Err("no script"));
            Box::pin(async move { result.map_err(err_of) })
        }
        fn saved_login(&self, profile_id: i64) -> BoxFut<'_, SavedLogin> {
            self.saved_calls.lock().unwrap().push(profile_id);
            let found = self
                .saved
                .lock()
                .unwrap()
                .take()
                .unwrap_or(SavedLogin::Gone);
            Box::pin(async move { found })
        }
        fn owned(&self, _profile_id: i64) -> BoxFut<'_, Result<ItchOwned, StoreError>> {
            let result = self
                .owned
                .lock()
                .unwrap()
                .take()
                .unwrap_or(Ok(ItchOwned::default()));
            Box::pin(async move { result.map_err(err_of) })
        }
        fn uploads(&self, _game_id: i64, _p: i64) -> BoxFut<'_, Result<Uploads, StoreError>> {
            let uploads = self.uploads.lock().unwrap().clone();
            Box::pin(async move { uploads.ok_or(StoreError::Refused("invalid game".into())) })
        }
        fn collections(&self, profile_id: i64) -> BoxFut<'_, Result<Vec<Collection>, StoreError>> {
            self.collections_calls.lock().unwrap().push(profile_id);
            let result = self
                .collections
                .lock()
                .unwrap()
                .take()
                .unwrap_or(Ok(Vec::new()));
            Box::pin(async move { result.map_err(err_of) })
        }
        fn collection_games(
            &self,
            profile_id: i64,
            collection_id: i64,
            fresh: bool,
        ) -> BoxFut<'_, Result<Vec<CollectionGame>, StoreError>> {
            self.collection_calls
                .lock()
                .unwrap()
                .push((profile_id, collection_id, fresh));
            let result = self
                .collection_items
                .lock()
                .unwrap()
                .take()
                .unwrap_or(Ok(Vec::new()));
            Box::pin(async move { result.map_err(err_of) })
        }
        fn check_updates(
            &self,
            _rows: Vec<InstalledGame>,
        ) -> BoxFut<'_, Result<Vec<ItchUpdate>, StoreError>> {
            let result = self
                .updates
                .lock()
                .unwrap()
                .take()
                .unwrap_or(Ok(Vec::new()));
            Box::pin(async move { result.map_err(err_of) })
        }
        fn client(&self) -> BoxFut<'_, Result<Client, StoreError>> {
            Box::pin(async { Err(StoreError::ToolMissing("butler")) })
        }
        fn relink(
            &self,
            root: PathBuf,
            rows: Vec<InstalledGame>,
        ) -> BoxFut<'_, Result<Vec<Relink>, StoreError>> {
            self.relink_calls
                .lock()
                .unwrap()
                .push((root, rows.iter().map(|r| r.store_id.clone()).collect()));
            let result = self
                .relinks
                .lock()
                .unwrap()
                .take()
                .unwrap_or(Ok(Vec::new()));
            Box::pin(async move { result.map_err(err_of) })
        }
        fn disconnect(&self, profile_id: i64) -> BoxFut<'_, io::Result<()>> {
            self.disconnects.lock().unwrap().push(profile_id);
            let error = *self.disconnect_error.lock().unwrap();
            if error.is_none() {
                *self.tool.lock().unwrap() = false;
            }
            Box::pin(async move {
                match error {
                    Some(kind) => Err(io::Error::from(kind)),
                    None => Ok(()),
                }
            })
        }
        fn shutdown(&self) -> BoxFut<'_, ()> {
            *self.shutdowns.lock().unwrap() += 1;
            Box::pin(async {})
        }
    }

    struct Harness {
        service: Arc<ItchStore>,
        fake: Arc<FakeItch>,
        events: Arc<Mutex<Vec<StoreEvent>>>,
        opened: Arc<Mutex<Vec<String>>>,
        dir: tempfile::TempDir,
    }

    fn harness() -> Harness {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.toml");
        let config = Config {
            library_path: dir.path().join("library").to_string_lossy().into_owned(),
            ..Config::default()
        };
        config.save(&config_path).unwrap();
        let fake = Arc::new(FakeItch::default());
        let shared = StoreShared::new();
        shared.set_registry(Arc::new(
            Registry::open(&dir.path().join("registry.db")).unwrap(),
        ));
        let service = ItchStore::new(fake.clone(), config_path, shared.clone());
        shared.register(service.clone());
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        shared.set_emitter(Arc::new(move |event| sink.lock().unwrap().push(event)));
        Harness {
            service,
            fake,
            events,
            opened: Arc::new(Mutex::new(Vec::new())),
            dir,
        }
    }

    fn account() -> ItchAccount {
        ItchAccount {
            profile_id: 4242,
            username: "frogdev".into(),
        }
    }

    fn owned_game(id: &str, title: &str) -> ItchGame {
        ItchGame {
            game_id: id.into(),
            title: title.into(),
            short_text: format!("{title} is a game."),
            cover: format!("https://img.itch.zone/{id}/cover.png"),
            developer: "Frog Studio".into(),
            page_url: format!("https://frog.itch.io/{id}"),
            linux: true,
            windows: true,
            download_key_id: Some(7),
            ..Default::default()
        }
    }

    fn three() -> ItchOwned {
        let mut mac = owned_game("3", "Apple Orchard");
        mac.linux = false;
        mac.windows = false;
        mac.macos = true;
        ItchOwned {
            games: vec![
                owned_game("1", "Frog Quest"),
                owned_game("2", "Kettle"),
                mac,
            ],
            hidden: ItchHidden {
                browser: 2,
                macos_only: 1,
                not_game: 1,
            },
            pages: HashMap::new(),
        }
    }

    impl Harness {
        fn notices(&self) -> Vec<String> {
            self.events
                .lock()
                .unwrap()
                .iter()
                .filter_map(|event| match event {
                    StoreEvent::Notice(notice) => Some(notice.message.clone()),
                    _ => None,
                })
                .collect()
        }
        fn logins(&self) -> Vec<StoreLoginEvent> {
            self.events
                .lock()
                .unwrap()
                .iter()
                .filter_map(|event| match event {
                    StoreEvent::Login(login) => Some(login.clone()),
                    _ => None,
                })
                .collect()
        }
        fn config(&self) -> ItchConfig {
            Config::load(&self.dir.path().join("config.toml"))
                .unwrap()
                .stores
                .itch
        }
        fn connect_config(&self) {
            crate::config_write::modify_config(&self.dir.path().join("config.toml"), |c| {
                c.stores.itch.connected = true;
                c.stores.itch.username = "frogdev".into();
                c.stores.itch.profile_id = 4242;
                c.stores.itch.signed_in_with = "api_key".into();
                Ok(())
            })
            .unwrap();
        }
        fn opener(&self) -> Opener {
            let opened = self.opened.clone();
            Box::new(move |url: &str| {
                opened.lock().unwrap().push(url.to_string());
                Ok(())
            })
        }
        fn registry(&self) -> Arc<Registry> {
            self.service.registry().unwrap()
        }
        fn config_text(&self) -> String {
            std::fs::read_to_string(self.dir.path().join("config.toml")).unwrap()
        }
        /// Everything the frontend could see: events, status, library.
        fn everything_shown(&self) -> String {
            format!(
                "{:?} {} {}",
                self.events.lock().unwrap(),
                serde_json::to_string(&self.service.status()).unwrap(),
                serde_json::to_string(&self.service.library(&HashMap::new())).unwrap()
            )
        }
    }

    fn no_after() -> AfterConnect {
        Box::new(|_| {})
    }

    async fn until(what: impl Fn() -> bool) {
        for _ in 0..500 {
            if what() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("timed out waiting");
    }

    fn job_ctx(h: &Harness) -> JobCtx {
        JobCtx {
            registry: h.registry(),
            library: h.dir.path().join("library"),
            default_compat_tool: String::new(),
        }
    }

    // --- status -------------------------------------------------------------------

    #[test]
    fn the_card_starts_not_connected_with_butler() {
        let h = harness();
        h.service.load();
        let card = h.service.status();
        assert_eq!(card.source, "itch");
        assert_eq!(card.connection, StoreConnection::NotConnected);
        assert_eq!(card.tool.name, "butler");
        assert_eq!(card.tool.state, ToolState::NotInstalled);
        assert_eq!(card.tool.license, "MIT");
        assert_eq!(card.owned, OwnedState::Idle);
        assert!(!card.in_rail);
        assert!(!card.cloud_saves);
        assert!(card.steam.is_none());
        assert!(
            card.install_dir.ends_with("itch.io"),
            "{}",
            card.install_dir
        );
    }

    #[test]
    fn load_takes_the_configs_connection() {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        h.service.load();
        let card = h.service.status();
        assert_eq!(card.connection, StoreConnection::Connected);
        assert_eq!(card.username, "frogdev");
        assert_eq!(card.tool.state, ToolState::Installed);
        assert!(card.in_rail);
    }

    #[test]
    fn the_install_folder_is_the_configured_one() {
        let h = harness();
        h.service.set_install_dir("  /games/itch  ");
        assert_eq!(h.config().install_dir, "/games/itch");
        assert_eq!(h.service.status().install_dir, "/games/itch");
    }

    // --- the login check ------------------------------------------------------------

    #[tokio::test]
    async fn a_working_saved_login_loads_the_owned_list() {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.saved.lock().unwrap() = Some(SavedLogin::Valid(ItchAccount {
            profile_id: 4242,
            username: "frog_renamed".into(),
        }));
        *h.fake.owned.lock().unwrap() = Some(Ok(three()));
        h.service.load();
        h.service.check_login().await;
        assert_eq!(*h.fake.saved_calls.lock().unwrap(), [4242]);
        let card = h.service.status();
        assert_eq!(card.connection, StoreConnection::Connected);
        assert_eq!(card.username, "frog_renamed");
        assert_eq!(card.owned, OwnedState::Ready);
        assert_eq!(card.owned_count, 3);
        assert!(card.refreshed_at > 0);
        // No "N games found" card for the quiet startup refresh.
        assert!(h.notices().is_empty(), "{:?}", h.notices());
    }

    #[tokio::test]
    async fn a_lost_saved_login_is_expired_quietly() {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.saved.lock().unwrap() = Some(SavedLogin::Gone);
        h.service.load();
        h.service.check_login().await;
        let card = h.service.status();
        assert_eq!(card.connection, StoreConnection::Expired);
        assert_eq!(card.owned, OwnedState::Idle);
        assert!(h.notices().is_empty());
        assert!(h.logins().is_empty());
        assert_eq!(
            h.service.ensure_can_install().unwrap_err(),
            StoreError::LoginExpired.to_string()
        );
    }

    #[tokio::test]
    async fn an_unchecked_login_keeps_the_saved_state() {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.saved.lock().unwrap() = Some(SavedLogin::Unchecked("offline".into()));
        h.service.load();
        h.service.check_login().await;
        assert_eq!(h.service.status().connection, StoreConnection::Connected);
        assert_eq!(h.service.status().owned, OwnedState::Idle);
    }

    #[tokio::test]
    async fn no_check_while_not_connected_or_without_butler() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        h.service.check_login().await;
        h.connect_config();
        *h.fake.tool.lock().unwrap() = false;
        h.service.check_login().await;
        assert!(h.fake.saved_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn saved_login_answers_are_classified() {
        let profile = Profile {
            id: 9,
            user: Some(grid_core::stores::itch::types::User {
                username: "frog".into(),
                display_name: "Frog".into(),
                ..Default::default()
            }),
        };
        assert_eq!(
            saved_login_of(Ok(profile)),
            SavedLogin::Valid(ItchAccount {
                profile_id: 9,
                username: "frog".into()
            })
        );
        let rpc = |code| ButlerdError::Rpc {
            method: "Profile.UseSavedLogin".into(),
            code,
            message: "nope".into(),
            api_messages: vec!["invalid key".into()],
        };
        assert_eq!(saved_login_of(Err(rpc(12000))), SavedLogin::Gone);
        assert_eq!(saved_login_of(Err(rpc(20000))), SavedLogin::Gone);
        assert!(matches!(
            saved_login_of(Err(rpc(9000))),
            SavedLogin::Unchecked(_)
        ));
        assert!(matches!(
            saved_login_of(Err(ButlerdError::StartTimeout)),
            SavedLogin::Unchecked(_)
        ));
    }

    // --- the browser sign-in --------------------------------------------------------

    #[tokio::test]
    async fn a_busy_port_refuses_before_the_browser_opens() {
        let h = harness();
        *h.fake.bind_error.lock().unwrap() = Some(ItchAuthError::PortBusy);
        let error = h
            .service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap_err();
        assert_eq!(
            error,
            ItchLoginError::new(login_code::PORT_BUSY, ItchAuthError::PortBusy.to_string())
        );
        assert!(error.message.contains("API key"), "{error:?}");
        assert_eq!(
            serde_json::to_value(&error).unwrap()["code"],
            serde_json::json!("port_busy")
        );
        assert!(h.opened.lock().unwrap().is_empty());
        let card = h.service.status();
        assert_eq!(card.connection, StoreConnection::NotConnected);
        assert!(
            card.last_error.contains("port 41275"),
            "{}",
            card.last_error
        );
        assert_eq!(h.service.login_phase(), LoginPhase::Idle);
    }

    #[tokio::test]
    async fn the_browser_sign_in_connects_and_loads_the_library() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        let (answer, callback) = oneshot::channel();
        *h.fake.callback.lock().unwrap() = Some(callback);
        *h.fake.oauth.lock().unwrap() = Some(Ok(account()));
        *h.fake.owned.lock().unwrap() = Some(Ok(three()));
        h.registry()
            .upsert_store(&installed_row("48", "linux"))
            .unwrap();
        *h.fake.relinks.lock().unwrap() = Some(Ok(vec![relink_to("48", "cave-48", "cave-new-48")]));
        let after_ran = Arc::new(Mutex::new(false));
        let flag = after_ran.clone();
        h.service
            .open_login_browser(h.opener(), Box::new(move |_| *flag.lock().unwrap() = true))
            .await
            .unwrap();
        // The authorize page opened, on the configured endpoint, and GRID
        // waits for the browser.
        let opened = h.opened.lock().unwrap().clone();
        assert_eq!(opened.len(), 1);
        assert!(
            opened[0].starts_with("http://127.0.0.1:4500/user/oauth?"),
            "{}",
            opened[0]
        );
        assert!(opened[0].contains("code_challenge_method=S256"));
        assert_eq!(
            h.service.status().connection,
            StoreConnection::WaitingForBrowser
        );
        assert_eq!(h.service.connection(), StoreConnection::WaitingForBrowser);

        answer
            .send(Ok(SecretString::from("FAKE-ITCH-CODE-not-real")))
            .unwrap();
        until(|| *after_ran.lock().unwrap()).await;
        assert_eq!(*h.fake.oauth_verified.lock().unwrap(), [true]);
        // butler's caves were rebuilt and the row re-linked before the
        // update check (`after`) ran.
        assert_eq!(cave_of(&h, "48").cave_id, "cave-new-48");
        let card = h.service.status();
        assert_eq!(card.connection, StoreConnection::Connected);
        assert_eq!(card.username, "frogdev");
        assert_eq!(card.owned_count, 3);
        assert_eq!(card.last_error, "");
        let config = h.config();
        assert!(config.connected);
        assert_eq!(config.username, "frogdev");
        assert_eq!(config.profile_id, 4242);
        assert_eq!(config.signed_in_with, "browser");
        let logins = h.logins();
        assert_eq!(logins.len(), 1);
        assert_eq!(logins[0].outcome, "connected");
        assert_eq!(logins[0].username, "frogdev");
        assert_eq!(
            (logins[0].via.as_str(), logins[0].code.as_str()),
            ("browser", "")
        );
        // The card says how, and what the list hides.
        assert_eq!(
            card.itch,
            Some(ItchCard {
                signed_in_with: "browser".into(),
                hidden: ItchHiddenCounts {
                    browser: 2,
                    macos_only: 1,
                    not_game: 1,
                },
            })
        );
        assert!(h
            .notices()
            .contains(&"itch.io: 3 games found \u{b7} 3 to install".to_string()));
        // The code never reaches config, events, status or the library.
        assert!(!h.config_text().contains("FAKE-ITCH-CODE"));
        assert!(!h.everything_shown().contains("FAKE-ITCH-CODE"));
    }

    #[tokio::test]
    async fn butler_installs_while_the_browser_is_open() {
        let h = harness();
        let (answer, callback) = oneshot::channel();
        *h.fake.callback.lock().unwrap() = Some(callback);
        *h.fake.oauth.lock().unwrap() = Some(Ok(account()));
        h.service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap();
        answer.send(Ok(SecretString::from("code"))).unwrap();
        until(|| h.service.status().connection == StoreConnection::Connected).await;
        assert!(*h.fake.tool.lock().unwrap());
        let notices = h.notices();
        assert!(
            notices
                .iter()
                .any(|n| n.starts_with("Installing butler") && n.ends_with("for itch.io\u{2026}")),
            "{notices:?}"
        );
        assert!(notices.contains(&"butler installed".to_string()));
    }

    #[tokio::test]
    async fn cancel_stops_the_wait_and_restores_the_connection() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        h.service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap();
        assert_eq!(h.service.login_phase(), LoginPhase::WaitingForBrowser);
        StoreBackend::login_cancelled(h.service.as_ref());
        until(|| h.service.login_phase() == LoginPhase::Idle).await;
        assert_eq!(h.service.status().connection, StoreConnection::NotConnected);
        let logins = h.logins();
        assert_eq!(logins.len(), 1);
        assert_eq!(logins[0].outcome, "cancelled");
        assert_eq!(
            (logins[0].code.as_str(), logins[0].via.as_str()),
            ("cancelled", "browser")
        );
        assert!(h.fake.oauth_verified.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_expired_store_stays_expired_after_a_cancelled_sign_in() {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.saved.lock().unwrap() = Some(SavedLogin::Gone);
        h.service.load();
        h.service.check_login().await;
        h.service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap();
        assert_eq!(
            h.service.status().connection,
            StoreConnection::WaitingForBrowser
        );
        h.service.cancel_login();
        until(|| h.service.login_phase() == LoginPhase::Idle).await;
        assert_eq!(h.service.status().connection, StoreConnection::Expired);
    }

    #[tokio::test]
    async fn a_denied_sign_in_fails_in_plain_words() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        let (answer, callback) = oneshot::channel();
        *h.fake.callback.lock().unwrap() = Some(callback);
        h.service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap();
        answer.send(Err(ItchAuthError::Denied)).unwrap();
        until(|| h.service.login_phase() == LoginPhase::Idle).await;
        let logins = h.logins();
        assert_eq!(logins.len(), 1);
        assert_eq!(logins[0].outcome, "failed");
        assert_eq!(logins[0].error, ItchAuthError::Denied.to_string());
        assert_eq!(
            (logins[0].code.as_str(), logins[0].via.as_str()),
            ("denied", "browser")
        );
        let card = h.service.status();
        assert_eq!(card.connection, StoreConnection::NotConnected);
        assert_eq!(
            card.last_error,
            "Couldn\u{2019}t sign in to itch.io: You cancelled the itch.io sign-in."
        );
    }

    #[tokio::test]
    async fn a_refused_code_exchange_fails_with_itchs_words() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        let (answer, callback) = oneshot::channel();
        *h.fake.callback.lock().unwrap() = Some(callback);
        *h.fake.oauth.lock().unwrap() = Some(Err("invalid grant"));
        h.service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap();
        answer.send(Ok(SecretString::from("code"))).unwrap();
        until(|| !h.logins().is_empty()).await;
        assert_eq!(h.logins()[0].outcome, "failed");
        assert_eq!(h.logins()[0].error, "invalid grant");
        assert_eq!(h.logins()[0].code, "other");
        assert_eq!(h.service.status().connection, StoreConnection::NotConnected);
        assert!(!h.config().connected);
    }

    #[tokio::test]
    async fn asking_again_while_waiting_reopens_the_same_page() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        h.service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap();
        h.service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap();
        let opened = h.opened.lock().unwrap().clone();
        assert_eq!(opened.len(), 2);
        assert_eq!(opened[0], opened[1]);
        assert_eq!(*h.fake.binds.lock().unwrap(), 1);
        h.service.cancel_login();
        until(|| h.service.login_phase() == LoginPhase::Idle).await;
    }

    #[tokio::test]
    async fn a_browser_that_wont_open_offers_the_api_key() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        let error = h
            .service
            .open_login_browser(Box::new(|_| Err("no handler".into())), no_after())
            .await
            .unwrap_err();
        assert!(error.message.contains("no handler"), "{error:?}");
        assert!(error.message.contains("API key"), "{error:?}");
        assert_eq!(error.code, login_code::OTHER);
        assert_eq!(h.service.login_phase(), LoginPhase::Idle);
        assert_eq!(h.service.status().connection, StoreConnection::NotConnected);
    }

    #[test]
    fn the_generic_login_window_is_refused() {
        let h = harness();
        assert_eq!(
            StoreBackend::begin_login(h.service.as_ref()).unwrap_err(),
            ITCH_SIGNS_IN_IN_BROWSER
        );
        let refused = block_on(StoreBackend::prepare_login(h.service.clone()));
        assert_eq!(refused.unwrap_err(), ITCH_SIGNS_IN_IN_BROWSER);
        assert_eq!(h.service.login_spec().store_name, "itch.io");
    }

    // --- the API key -----------------------------------------------------------------

    #[tokio::test]
    async fn a_pasted_api_key_signs_in() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.key.lock().unwrap() = Some(Ok(account()));
        *h.fake.owned.lock().unwrap() = Some(Ok(three()));
        h.service
            .login_api_key(&format!("  {FAKE}\n"))
            .await
            .unwrap();
        assert_eq!(*h.fake.keys_sent.lock().unwrap(), 1);
        assert_eq!(h.service.status().connection, StoreConnection::Connected);
        assert_eq!(h.config().profile_id, 4242);
        assert_eq!(h.config().signed_in_with, "api_key");
        assert_eq!(h.logins()[0].outcome, "connected");
        assert_eq!(h.logins()[0].via, "api_key");
        assert_eq!(h.service.status().itch.unwrap().signed_in_with, "api_key");
        until(|| h.service.status().owned == OwnedState::Ready).await;
        assert!(!h.config_text().contains(FAKE));
        assert!(!h.everything_shown().contains(FAKE));
    }

    #[tokio::test]
    async fn a_blank_or_odd_api_key_never_reaches_butler() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        assert_eq!(
            h.service.login_api_key("   ").await.unwrap_err(),
            ItchLoginError::new(
                login_code::KEY_REJECTED,
                ItchAuthError::EmptyApiKey.to_string()
            )
        );
        assert_eq!(
            h.service.login_api_key("two words").await.unwrap_err(),
            ItchLoginError::new(
                login_code::KEY_REJECTED,
                ItchAuthError::BadApiKey.to_string()
            )
        );
        assert_eq!(*h.fake.keys_sent.lock().unwrap(), 0);
        assert!(h.logins().is_empty());
    }

    #[tokio::test]
    async fn a_refused_api_key_says_why_and_stays_signed_out() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.key.lock().unwrap() = Some(Err("invalid key"));
        let error = h.service.login_api_key(FAKE).await.unwrap_err();
        assert_eq!(
            error,
            ItchLoginError::new(login_code::KEY_REJECTED, "invalid key")
        );
        // Its store-login says it was the key, not the browser.
        let logins = h.logins();
        assert_eq!(logins.len(), 1);
        assert_eq!(
            (
                logins[0].outcome.as_str(),
                logins[0].via.as_str(),
                logins[0].code.as_str()
            ),
            ("failed", "api_key", "key_rejected")
        );
        let card = h.service.status();
        assert_eq!(card.connection, StoreConnection::NotConnected);
        assert_eq!(
            card.last_error,
            "Couldn\u{2019}t sign in to itch.io: invalid key"
        );
        assert!(!h.config().connected);
        assert!(!h.everything_shown().contains(FAKE));
    }

    #[tokio::test]
    async fn an_api_key_itch_couldnt_check_is_the_network() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.key.lock().unwrap() = Some(Err("network"));
        let error = h.service.login_api_key(FAKE).await.unwrap_err();
        assert_eq!(error.code, login_code::KEY_NETWORK);
        assert_eq!(error.message, "couldn't reach itch.io");
        assert_eq!(h.logins()[0].code, "key_network");
    }

    #[test]
    fn butlers_no_internet_answer_is_the_network() {
        let offline = login_failure(ButlerdError::Rpc {
            method: "Profile.LoginWithAPIKey".into(),
            code: BUTLER_NETWORK_CODE,
            message: "no internet".into(),
            api_messages: Vec::new(),
        });
        assert!(matches!(offline, StoreError::Network(_)), "{offline:?}");
        assert_eq!(
            login_error_code(&offline, LoginVia::Browser),
            login_code::NETWORK
        );
        let refused = login_failure(ButlerdError::Rpc {
            method: "Profile.LoginWithAPIKey".into(),
            code: 2000,
            message: "invalid key".into(),
            api_messages: Vec::new(),
        });
        assert_eq!(
            login_error_code(&refused, LoginVia::ApiKey),
            login_code::KEY_REJECTED
        );
        assert_eq!(
            login_error_code(&refused, LoginVia::Browser),
            login_code::OTHER
        );
        assert_eq!(auth_code(&ItchAuthError::TimedOut), login_code::TIMED_OUT);
        assert_eq!(auth_code(&ItchAuthError::Refused), login_code::DENIED);
        assert_eq!(auth_code(&ItchAuthError::StateMismatch), login_code::OTHER);
    }

    #[tokio::test]
    async fn a_failed_butler_install_stops_the_api_key_sign_in() {
        let h = harness();
        *h.fake.tool_result.lock().unwrap() = Some(Err("no network".into()));
        let error = h.service.login_api_key(FAKE).await.unwrap_err();
        assert!(error.message.contains("no network"), "{error:?}");
        assert_eq!(error.code, login_code::BUTLER_FAILED);
        assert_eq!(*h.fake.keys_sent.lock().unwrap(), 0);
        assert_eq!(h.service.status().tool.state, ToolState::Failed);
    }

    // --- disconnect -----------------------------------------------------------------

    fn installed_row(id: &str, platform: &str) -> InstalledGame {
        let meta = ItchMeta {
            game_id: id.parse().unwrap(),
            upload_id: 100,
            cave_id: format!("cave-{id}"),
            platform: platform.into(),
            install_dir: format!("/games/itch.io/{id}"),
            version_label: "1.0".into(),
            build_file: format!("frog-{id}-{platform}.zip"),
            ..Default::default()
        };
        InstalledGame {
            title: "Frog Quest".into(),
            platform: "itch.io".into(),
            source: GameSource::Store(StoreKind::Itch),
            store_id: id.into(),
            store_meta: meta.to_json(),
            native_game_dir: format!("/games/itch.io/{id}"),
            extracted_dir: format!("/games/itch.io/{id}"),
            filesize_bytes: 1000,
            ..Default::default()
        }
    }

    fn relink_to(store_id: &str, from: &str, to: &str) -> Relink {
        Relink {
            store_id: store_id.into(),
            from_cave: from.into(),
            cave_id: to.into(),
            upload_id: Some(101),
            build_id: Some(9001),
        }
    }

    fn cave_of(h: &Harness, store_id: &str) -> ItchMeta {
        let row = h
            .registry()
            .find_store(StoreKind::Itch, store_id)
            .unwrap()
            .unwrap();
        ItchMeta::from_json(&row.store_meta)
    }

    #[tokio::test]
    async fn an_api_key_sign_in_relinks_rows_to_butlers_new_caves() {
        let h = harness();
        h.registry()
            .upsert_store(&installed_row("48", "linux"))
            .unwrap();
        h.registry()
            .upsert_store(&installed_row("49", "linux"))
            .unwrap();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.key.lock().unwrap() = Some(Ok(account()));
        // Row 48 matched a rebuilt cave; row 49 matched nothing; a relink
        // planned from a cave the row no longer has is ignored.
        *h.fake.relinks.lock().unwrap() = Some(Ok(vec![
            relink_to("48", "cave-48", "cave-new-48"),
            relink_to("49", "cave-other", "cave-new-49"),
        ]));
        h.service.login_api_key(FAKE).await.unwrap();
        let calls = h.fake.relink_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, PathBuf::from(h.service.install_base_dir()));
        let mut ids = calls[0].1.clone();
        ids.sort();
        assert_eq!(ids, ["48", "49"]);
        let meta = cave_of(&h, "48");
        assert_eq!(meta.cave_id, "cave-new-48");
        assert_eq!(meta.upload_id, 101);
        assert_eq!(meta.build_id, Some(9001));
        assert_eq!(meta.install_dir, "/games/itch.io/48");
        assert_eq!(cave_of(&h, "49").cave_id, "cave-49");
        // The rest of the row is untouched.
        let row = h
            .registry()
            .find_store(StoreKind::Itch, "48")
            .unwrap()
            .unwrap();
        assert_eq!(row.title, "Frog Quest");
        assert_eq!(row.filesize_bytes, 1000);
    }

    #[tokio::test]
    async fn a_working_saved_login_relinks_and_a_failed_relink_is_quiet() {
        let h = harness();
        h.registry()
            .upsert_store(&installed_row("48", "linux"))
            .unwrap();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.saved.lock().unwrap() = Some(SavedLogin::Valid(account()));
        *h.fake.relinks.lock().unwrap() = Some(Ok(vec![relink_to("48", "cave-48", "cave-new-48")]));
        h.service.load();
        h.service.check_login().await;
        assert_eq!(cave_of(&h, "48").cave_id, "cave-new-48");
        assert_eq!(h.service.status().owned, OwnedState::Ready);

        // A relink that fails never breaks the sign-in.
        *h.fake.key.lock().unwrap() = Some(Ok(account()));
        *h.fake.relinks.lock().unwrap() = Some(Err("butler fell over"));
        h.service.login_api_key(FAKE).await.unwrap();
        assert_eq!(h.service.status().connection, StoreConnection::Connected);
        assert_eq!(cave_of(&h, "48").cave_id, "cave-new-48");
        assert_eq!(h.fake.relink_calls.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn no_itch_rows_means_no_relink() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        *h.fake.key.lock().unwrap() = Some(Ok(account()));
        h.service.login_api_key(FAKE).await.unwrap();
        assert!(h.fake.relink_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn disconnect_forgets_the_login_and_keeps_installed_games() {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        h.registry()
            .upsert_store(&installed_row("1", "linux"))
            .unwrap();
        h.service.load();
        assert_eq!(h.service.status().itch.unwrap().signed_in_with, "api_key");
        h.service.disconnect().unwrap();
        assert_eq!(*h.fake.disconnects.lock().unwrap(), [4242]);
        let card = h.service.status();
        assert_eq!(
            card.itch,
            Some(ItchCard {
                signed_in_with: String::new(),
                hidden: ItchHiddenCounts::default(),
            })
        );
        assert_eq!(card.connection, StoreConnection::NotConnected);
        assert_eq!(card.username, "");
        assert_eq!(card.tool.state, ToolState::NotInstalled);
        assert_eq!(card.installed_count, 1);
        assert!(card.in_rail, "an installed game keeps itch.io in the rail");
        let config = h.config();
        assert!(!config.connected);
        assert_eq!(config.username, "");
        assert_eq!(config.profile_id, 0);
        assert_eq!(config.signed_in_with, "");
        assert!(h
            .registry()
            .find_store(StoreKind::Itch, "1")
            .unwrap()
            .is_some());

        // The folder was already gone: still disconnected.
        *h.fake.disconnect_error.lock().unwrap() = Some(io::ErrorKind::NotFound);
        h.service.disconnect().unwrap();
        *h.fake.disconnect_error.lock().unwrap() = Some(io::ErrorKind::PermissionDenied);
        let error = h.service.disconnect().unwrap_err();
        assert!(
            error.starts_with("Couldn\u{2019}t delete itch.io\u{2019}s login"),
            "{error}"
        );
    }

    #[test]
    fn the_real_disconnect_deletes_the_butler_folder() {
        let dir = tempfile::tempdir().unwrap();
        let butler = paths::tool_dir(dir.path(), StoreTool::Butler);
        std::fs::create_dir_all(&butler).unwrap();
        std::fs::write(butler.join("butler.db"), FAKE).unwrap();
        std::fs::write(butler.join("butler.db-wal"), FAKE).unwrap();
        let other = paths::tool_dir(dir.path(), StoreTool::Nile);
        std::fs::create_dir_all(&other).unwrap();
        let api = RealItch::new(
            dir.path().to_path_buf(),
            reqwest::Client::new(),
            ItchEndpoints::real(),
        );
        // No butler installed: nothing to start, the folder still goes.
        block_on(api.disconnect(4242)).unwrap();
        assert!(!butler.exists());
        assert!(other.exists(), "only butler's folder goes");
        // Again, with nothing left: no error.
        block_on(api.disconnect(0)).unwrap();
    }

    #[tokio::test]
    async fn shutdown_stops_butler() {
        let h = harness();
        h.service.shutdown().await;
        assert_eq!(*h.fake.shutdowns.lock().unwrap(), 1);
    }

    // --- uninstall ------------------------------------------------------------------

    #[test]
    fn without_butler_an_uninstall_removes_the_folder_and_the_row() {
        let h = harness();
        let mut row = installed_row("1", "linux");
        let folder = h
            .dir
            .path()
            .join("library")
            .join("itch.io")
            .join("frog-quest");
        std::fs::create_dir_all(folder.join("data")).unwrap();
        std::fs::write(folder.join("frog.x86_64"), "x").unwrap();
        let mut meta = ItchMeta::from_json(&row.store_meta);
        meta.install_dir = folder.to_string_lossy().into_owned();
        row.store_meta = meta.to_json();
        row.native_game_dir = meta.install_dir.clone();
        row.extracted_dir = meta.install_dir.clone();
        h.registry().upsert_store(&row).unwrap();
        StoreBackend::uninstall(h.service.as_ref(), &h.registry(), "1").unwrap();
        assert!(!folder.exists());
        assert!(h
            .registry()
            .find_store(StoreKind::Itch, "1")
            .unwrap()
            .is_none());
        let again = StoreBackend::uninstall(h.service.as_ref(), &h.registry(), "1");
        assert!(again.is_err());
    }

    // --- installs ----------------------------------------------------------------------

    fn upload(id: i64, name: &str, platforms: Platforms) -> Upload {
        Upload {
            id,
            display_name: name.into(),
            filename: format!("{}.zip", name.to_lowercase().replace(' ', "-")),
            size: id * 1000,
            kind: "default".into(),
            platforms,
            ..Default::default()
        }
    }

    fn linux() -> Platforms {
        Platforms {
            linux: Some("all".into()),
            ..Default::default()
        }
    }

    fn windows() -> Platforms {
        Platforms {
            windows: Some("all".into()),
            ..Default::default()
        }
    }

    fn mac() -> Platforms {
        Platforms {
            osx: Some("all".into()),
            ..Default::default()
        }
    }

    fn frog_uploads() -> Uploads {
        let mut demo = upload(5, "Frog Quest Linux", linux());
        demo.demo = true;
        let mut soundtrack = upload(6, "Soundtrack", linux());
        soundtrack.kind = "soundtrack".into();
        Uploads {
            game: None,
            uploads: vec![upload(2, "Frog Quest Linux", linux()), demo, soundtrack],
            incompatible_uploads: vec![
                upload(3, "Frog Quest Windows", windows()),
                upload(4, "Frog Quest Mac", mac()),
            ],
        }
    }

    #[test]
    fn upload_options_on_linux_offer_native_then_proton_builds() {
        let options = upload_options(&frog_uploads(), LINUX);
        let ids: Vec<&str> = options
            .iter()
            .map(|o| o.upload_id.as_deref().unwrap())
            .collect();
        assert_eq!(ids, ["2", "5", "3"], "no soundtrack, no Mac build");
        assert!(options[0].recommended);
        assert!(options[1..].iter().all(|o| !o.recommended));
        assert_eq!(options[0].platform, "linux");
        assert_eq!(options[0].label.as_deref(), Some("Frog Quest Linux"));
        assert_eq!(options[0].note, None);
        assert_eq!(options[0].download_bytes, 2000);
        assert_eq!(options[1].label.as_deref(), Some("Frog Quest Linux (demo)"));
        assert_eq!(options[2].platform, "windows");
        assert_eq!(options[2].note.as_deref(), Some(PROTON_NOTE));
        assert_eq!(PROTON_NOTE, "Windows build \u{b7} runs with Proton");
        assert_eq!(
            options[0].file_name.as_deref(),
            Some("frog-quest-linux.zip")
        );
        assert_eq!(options[0].version, None);
        assert_eq!(options[0].setup, Some(false));
    }

    #[test]
    fn upload_options_name_the_file_its_version_and_a_setup_program() {
        let mut setup = upload(3, "Windows installer", windows());
        setup.filename = "FrogQuest-Setup-1.2.exe".into();
        setup.build = Some(Build {
            id: 77,
            user_version: " 1.2 ".into(),
            ..Default::default()
        });
        let uploads = Uploads {
            game: None,
            uploads: Vec::new(),
            incompatible_uploads: vec![setup],
        };
        let option = upload_options(&uploads, LINUX).remove(0);
        assert_eq!(option.file_name.as_deref(), Some("FrogQuest-Setup-1.2.exe"));
        assert_eq!(option.version.as_deref(), Some("1.2"));
        assert_eq!(option.setup, Some(true));
        let value = serde_json::to_value(&option).unwrap();
        assert_eq!(value["file_name"], "FrogQuest-Setup-1.2.exe");
        assert_eq!(value["version"], "1.2");
        assert_eq!(value["setup"], true);
    }

    #[test]
    fn a_windows_only_game_on_linux_recommends_its_proton_build() {
        let mut nameless = upload(3, "", windows());
        nameless.filename = "frog-win.zip".into();
        let uploads = Uploads {
            game: None,
            uploads: Vec::new(),
            incompatible_uploads: vec![nameless],
        };
        let options = upload_options(&uploads, LINUX);
        assert_eq!(options.len(), 1);
        assert!(options[0].recommended);
        assert_eq!(options[0].note.as_deref(), Some(PROTON_NOTE));
        assert_eq!(options[0].label.as_deref(), Some("frog-win.zip"));
        // On Windows the same build is native, with no note.
        let options = upload_options(&uploads, WINDOWS);
        assert_eq!(options[0].note, None);
        // A Mac-only game has nothing GRID can install on Linux.
        let mac_only = Uploads {
            game: None,
            uploads: Vec::new(),
            incompatible_uploads: vec![upload(4, "Mac", mac())],
        };
        assert!(upload_options(&mac_only, LINUX).is_empty());
    }

    #[test]
    fn a_confirmed_install_takes_the_chosen_or_the_default_upload() {
        let uploads = frog_uploads();
        assert_eq!(choose_upload(&uploads, "", LINUX).unwrap().id, 2);
        assert_eq!(choose_upload(&uploads, "3", LINUX).unwrap().id, 3);
        assert!(choose_upload(&uploads, "4", LINUX).is_err(), "Mac build");
        assert!(choose_upload(&uploads, "6", LINUX).is_err(), "soundtrack");
        assert!(choose_upload(&uploads, "99", LINUX).is_err());
        assert!(choose_upload(&uploads, "x", LINUX).is_err());
        assert!(choose_upload(&Uploads::default(), "", LINUX).is_err());
    }

    #[tokio::test]
    async fn install_options_list_the_uploads_and_the_location() {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        h.service.load();
        *h.fake.uploads.lock().unwrap() = Some(frog_uploads());
        let options = h.service.clone().install_options("1".into()).await.unwrap();
        assert!(!options.versions.is_empty());
        assert!(
            options.install_dir.ends_with("itch.io"),
            "{}",
            options.install_dir
        );
        assert!(options.languages.is_empty());
        assert!(options.dlc.is_empty());
        assert!(h.service.clone().install_options("x".into()).await.is_err());
        *h.fake.uploads.lock().unwrap() = Some(Uploads::default());
        assert!(h.service.clone().install_options("1".into()).await.is_err());
    }

    #[tokio::test]
    async fn installs_are_refused_signed_out_or_without_butler() {
        let h = harness();
        assert_eq!(
            h.service.ensure_can_install().unwrap_err(),
            StoreError::NotSignedIn.to_string()
        );
        h.connect_config();
        h.service.load();
        assert_eq!(
            h.service.ensure_can_install().unwrap_err(),
            StoreError::ToolMissing("butler").to_string()
        );
        *h.fake.tool.lock().unwrap() = true;
        h.service.load();
        assert!(h.service.ensure_can_install().is_ok());
        // Without a butler connection the job can't be built (GRID's words).
        *h.fake.uploads.lock().unwrap() = Some(frog_uploads());
        let request = StoreInstallRequest {
            key: "itch:1".into(),
            platform: "linux".into(),
            language: String::new(),
            dlc_ids: Vec::new(),
            install_dir: String::new(),
            compat_tool: String::new(),
            upload_id: String::new(),
        };
        let refused = h
            .service
            .clone()
            .install_job("1".into(), request, job_ctx(&h))
            .await
            .err()
            .unwrap();
        assert_eq!(refused, StoreError::ToolMissing("butler").to_string());
    }

    #[test]
    fn a_verify_and_dlc_are_refused() {
        let h = harness();
        let row = installed_row("1", "linux");
        let job = StoreBackend::repair_job(h.service.as_ref(), &row, job_ctx(&h));
        assert_eq!(job.op, StoreOp::Repair);
        let refused = job
            .runner
            .download(&AtomicBool::new(false), &mut |_, _, _| {})
            .unwrap_err();
        assert!(refused.to_string().contains("verify"), "{refused}");
        let dlc = block_on(StoreBackend::dlc_job(
            h.service.clone(),
            row.clone(),
            "x".into(),
            job_ctx(&h),
        ));
        assert!(dlc.is_err());
        assert!(StoreBackend::remove_dlc(h.service.as_ref(), &h.registry(), &row, "x").is_err());
        assert!(StoreBackend::setup_steps_job(h.service.as_ref(), &row, job_ctx(&h)).is_err());
    }

    #[test]
    fn an_update_job_fails_cleanly_without_butler() {
        let h = harness();
        let row = installed_row("1", "linux");
        let job = StoreBackend::update_job(h.service.as_ref(), &row, job_ctx(&h));
        assert_eq!(job.op, StoreOp::Update);
        assert_eq!(job.source, StoreKind::Itch);
        assert_eq!(job.store_id, "1");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let runner = job.runner.clone();
        let error = runtime
            .block_on(async move {
                tokio::task::spawn_blocking(move || {
                    runner.download(&AtomicBool::new(false), &mut |_, _, _| {})
                })
                .await
                .unwrap()
            })
            .unwrap_err();
        assert!(error.to_string().contains("butler"), "{error}");
    }

    // --- updates ----------------------------------------------------------------------

    fn an_update(store_id: &str, label: &str, build: Option<i64>) -> ItchUpdate {
        ItchUpdate {
            store_id: store_id.into(),
            cave_id: format!("cave-{store_id}"),
            version_label: label.into(),
            upload: Upload {
                id: 100,
                ..Default::default()
            },
            build: build.map(|id| Build {
                id,
                ..Default::default()
            }),
        }
    }

    #[tokio::test]
    async fn the_update_check_keeps_its_updates_for_the_jobs() {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        h.service.load();
        assert!(h.service.ready());
        *h.fake.updates.lock().unwrap() = Some(Ok(vec![an_update("1", "1.1", Some(9))]));
        let found = h.service.find_updates(Vec::new()).await.unwrap();
        assert_eq!(found.len(), 1);
        assert!(h.service.state.lock().unwrap().updates.contains_key("1"));
        assert_eq!(update_version(&found[0]), "1.1");
        assert_eq!(update_build_id(&found[0]), "build-9");
        assert_eq!(update_version(&an_update("1", " ", None)), "latest");
        assert_eq!(update_build_id(&an_update("1", "", None)), "upload-100");
        // An expired login flips the card.
        *h.fake.updates.lock().unwrap() = Some(Err("expired"));
        let error = h.service.find_updates(Vec::new()).await.unwrap_err();
        h.service.store_error(error);
        assert_eq!(h.service.status().connection, StoreConnection::Expired);
    }

    // --- library -------------------------------------------------------------------------

    #[test]
    fn the_library_joins_rows_with_the_owned_list() {
        let mut state = ItchState {
            games: three().games,
            ..Default::default()
        };
        state.sizes.insert("2".into(), 5000);
        let rows = vec![installed_row("1", "windows")];
        let mut updates = HashMap::new();
        updates.insert("1".to_string(), "1.1".to_string());
        let (installed, available) = assemble_games(&state, &rows, &updates, LINUX);
        assert_eq!(installed.len(), 1);
        let frog = &installed[0];
        assert_eq!(frog.key, "itch:1");
        assert_eq!(frog.source, "itch");
        assert!(frog.installed);
        assert_eq!(frog.cover, "https://img.itch.zone/1/cover.png");
        assert_eq!(frog.developer, "Frog Studio");
        assert_eq!(frog.platforms, ["linux", "windows"]);
        assert_eq!(frog.installed_platform.as_deref(), Some("windows"));
        assert_eq!(frog.version, "1.0");
        assert_eq!(frog.update_version, "1.1");
        assert_eq!(frog.origin.as_deref(), Some("butler"));
        assert_eq!(frog.disk_bytes, 1000);
        assert_eq!(frog.cloud, "none");
        assert_eq!(
            frog.itch,
            Some(ItchGameFacts {
                build_file: "frog-1-windows.zip".into(),
                via_installer: false,
            })
        );
        // Flattened into the game; left out for a game that isn't installed.
        let value = serde_json::to_value(frog).unwrap();
        assert_eq!(value["build_file"], "frog-1-windows.zip");
        assert_eq!(value["via_installer"], false);
        assert!(value.get("itch").is_none());
        let value = serde_json::to_value(&available[0]).unwrap();
        assert!(value.get("build_file").is_none() && value.get("via_installer").is_none());

        let ids: Vec<&str> = available.iter().map(|g| g.store_id.as_str()).collect();
        assert_eq!(ids, ["2", "3"]);
        assert_eq!(available[0].download_bytes, 5000);
        assert_eq!(available[0].not_supported, "");
        assert_eq!(available[1].not_supported, "No Linux or Windows version");
        assert!(available[1].platforms.is_empty());

        // A finished update hides its UPDATE tag until the next check.
        state.updated.insert("1".into());
        let (installed, _) = assemble_games(&state, &rows, &updates, LINUX);
        assert_eq!(installed[0].update_version, "");
    }

    #[test]
    fn a_status_counts_rows_and_shows_waiting() {
        let state = ItchState {
            login: LoginPhase::WaitingForBrowser,
            ..Default::default()
        };
        let rows = vec![installed_row("1", "linux"), installed_row("2", "linux")];
        let status = assemble_status(&state, &ItchConfig::default(), &rows, "/g");
        assert_eq!(status.connection, StoreConnection::WaitingForBrowser);
        assert_eq!(status.installed_count, 2);
        assert_eq!(status.installed_bytes, 2000);
        assert!(status.in_rail);
        assert_eq!(status.username, "");
    }

    // --- Downloads -----------------------------------------------------------------------

    fn job_row(id: u64, kind: &'static str, completed: bool) -> JobRow {
        JobRow {
            id,
            store: true,
            kind,
            key: "itch:1".into(),
            title: "Frog Quest".into(),
            completed,
            failed: !completed,
            error: "no Internet connection".into(),
            silent_failed: false,
        }
    }

    #[test]
    fn finished_jobs_get_one_card_each() {
        let h = harness();
        h.service.observe_rows(vec![
            job_row(1, "store_install", true),
            job_row(2, "store_update", false),
        ]);
        h.service
            .observe_rows(vec![job_row(1, "store_install", true)]);
        assert_eq!(
            h.notices(),
            ["Frog Quest installed", "Couldn\u{2019}t update Frog Quest"]
        );
        h.service
            .observe_rows(vec![job_row(3, "store_update", true)]);
        assert!(h.service.state.lock().unwrap().updated.contains("1"));
        // Another store's rows are not itch.io's.
        let mut other = job_row(4, "store_install", true);
        other.key = "gog:1".into();
        h.service.observe_rows(vec![other]);
        assert_eq!(h.notices().len(), 3);
        // A setup program that couldn't run silently: TV mode raises its
        // own card.
        let mut silent = job_row(5, "store_install", false);
        silent.silent_failed = true;
        h.service.observe_rows(vec![silent]);
        assert_eq!(h.notices().len(), 3);
    }

    // --- game settings ----------------------------------------------------------------

    #[test]
    fn game_settings_pin_a_new_program_and_keep_compat_for_windows_builds() {
        let row = installed_row("1", "linux");
        let settings = StoreGameSettings {
            install_dir: String::new(),
            executable: "/games/itch.io/1/other.x86_64".into(),
            exe_user_pinned: false,
            launch_parameters: " -fullscreen ".into(),
            compat_tool: "GE-Proton9-20".into(),
            wineprefix: String::new(),
            cloud_saves: true,
        };
        let saved = apply_game_settings(row, &settings, LINUX_HOST);
        assert_eq!(
            saved.native_executable_path,
            "/games/itch.io/1/other.x86_64"
        );
        assert_eq!(saved.native_launch_source, LAUNCH_SOURCE_USER);
        assert_eq!(saved.native_launch_parameters, "-fullscreen");
        assert_eq!(
            saved.native_compat_tool, "",
            "a Linux build takes no compat tool"
        );
        let exe = StoreGameSettings {
            executable: "/games/itch.io/1/Other.exe".into(),
            ..settings
        };
        let saved = apply_game_settings(installed_row("1", "windows"), &exe, LINUX_HOST);
        assert_eq!(saved.native_compat_tool, "GE-Proton9-20");
        assert!(is_windows_build(&saved));
    }

    const LINUX_HOST: Host = Host {
        os: HostOs::Linux,
        arch: HostArch::Amd64,
    };

    #[test]
    fn picking_an_exe_makes_a_linux_row_its_windows_build_and_back() {
        // GRID took a Windows build's stray `.sh` for a Linux build.
        let mut row = installed_row("1", "linux");
        row.native_executable_path = "/games/itch.io/1/run.sh".into();
        row.platform_slug = "linux".into();
        assert_eq!(executable_builds(&row, LINUX_HOST), [false, true]);
        let settings = |exe: &str| StoreGameSettings {
            install_dir: String::new(),
            executable: exe.into(),
            exe_user_pinned: false,
            launch_parameters: String::new(),
            compat_tool: "GE-Proton9-20".into(),
            wineprefix: String::new(),
            cloud_saves: false,
        };
        let win = apply_game_settings(row, &settings("/games/itch.io/1/Frog.EXE"), LINUX_HOST);
        assert!(is_windows_build(&win));
        assert_eq!(win.platform_slug, "win");
        assert_eq!(win.native_wineprefix, "/games/itch.io/1/prefix");
        assert_eq!(
            ItchMeta::from_json(&win.store_meta).prefix.as_deref(),
            Some("/games/itch.io/1/prefix")
        );
        assert_eq!(win.native_compat_tool, "GE-Proton9-20");
        assert_eq!(win.native_launch_source, LAUNCH_SOURCE_USER);
        assert_eq!(executable_builds(&win, LINUX_HOST), [true, false]);
        let back = apply_game_settings(win, &settings("/games/itch.io/1/frog.x86_64"), LINUX_HOST);
        assert!(!is_windows_build(&back));
        assert_eq!(back.platform_slug, "linux");
        assert_eq!(back.native_wineprefix, "");
        assert_eq!(back.native_compat_tool, "");
        // On Windows the build never switches, and only `.exe`s are listed.
        let windows_host = Host {
            os: HostOs::Windows,
            arch: HostArch::Amd64,
        };
        assert_eq!(executable_builds(&back, windows_host), [false]);
    }

    // --- addresses and IPC -----------------------------------------------------------

    #[test]
    fn itch_art_is_its_image_hosts_and_the_mock() {
        let mock = [tauri::Url::parse("http://127.0.0.1:4500").unwrap()];
        assert!(is_itch_art_url(
            "https://img.itch.zone/aW1n/315x250%23c/x.png",
            &[]
        ));
        assert!(is_itch_art_url("https://static.itch.io/x.png", &[]));
        assert!(!is_itch_art_url("http://img.itch.zone/x.png", &[]));
        assert!(!is_itch_art_url(
            "https://itch.zone.evil.example/x.png",
            &[]
        ));
        assert!(!is_itch_art_url("https://evilitch.io/x.png", &[]));
        assert!(is_itch_art_url("http://127.0.0.1:4500/covers/a.png", &mock));
        assert!(!is_itch_art_url(
            "http://127.0.0.1:4501/covers/a.png",
            &mock
        ));
    }

    #[test]
    fn the_e2e_base_names_every_address() {
        let ep = ItchEndpoints::at("http://127.0.0.1:4500/");
        assert_eq!(ep.authorize, "http://127.0.0.1:4500/user/oauth");
        assert_eq!(ep.address, "http://127.0.0.1:4500");
        assert_eq!(ep.art_origins.len(), 1);
        let real = ItchEndpoints::real();
        assert_eq!(real.authorize, "https://itch.io/user/oauth");
        assert_eq!(real.address, "https://itch.io");
    }

    #[test]
    fn the_ipc_shapes_match_api_ts() {
        assert_eq!(
            serde_json::to_value(StoreConnection::WaitingForBrowser).unwrap(),
            serde_json::json!("waiting_for_browser")
        );
        let plain = StoreVersionOption {
            platform: "windows".into(),
            recommended: true,
            download_bytes: 1,
            disk_bytes: 1,
            upload_id: None,
            label: None,
            note: None,
            file_name: None,
            version: None,
            setup: None,
        };
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            serde_json::json!({"platform": "windows", "recommended": true,
                "download_bytes": 1, "disk_bytes": 1})
        );
        let itch = upload_options(&frog_uploads(), LINUX).remove(2);
        let value = serde_json::to_value(&itch).unwrap();
        assert_eq!(value["upload_id"], "3");
        assert_eq!(value["note"], PROTON_NOTE);
        let request: StoreInstallRequest = serde_json::from_value(serde_json::json!({
            "key": "gog:1", "platform": "linux", "language": "", "dlc_ids": [],
            "install_dir": "", "compat_tool": ""
        }))
        .unwrap();
        assert_eq!(request.upload_id, "");
    }

    #[test]
    fn cards_read_as_the_gamestores_card() {
        assert_eq!(
            notice::update_available("Frog Quest", "1.2").message,
            "Frog Quest: update 1.2 is available"
        );
        assert_eq!(
            notice::update_available("Frog Quest", "").message,
            "Frog Quest: an update is available"
        );
        assert_eq!(
            notice::games_found(1, 0).message,
            "itch.io: 1 game found \u{b7} 0 to install"
        );
        assert!(notice::finished("store_repair", "x", "itch:1").is_none());
    }

    // --- collections and scopes -----------------------------------------------------

    fn page(id: i64, title: &str, price: i64) -> Game {
        Game {
            id,
            url: format!("https://frog.itch.io/g{id}"),
            title: title.into(),
            kind: "default".into(),
            classification: "game".into(),
            platforms: Platforms {
                linux: Some("all".into()),
                windows: Some("all".into()),
                ..Default::default()
            },
            min_price: price,
            ..Default::default()
        }
    }

    fn in_collection(position: i64, game: Game) -> CollectionGame {
        CollectionGame {
            collection_id: 77,
            game_id: game.id,
            game: Some(game),
            position,
            blurb: String::new(),
        }
    }

    /// Signed in with an API key, butler ready, the owned list loaded
    /// (games 1, 2 and 3, keyed).
    async fn key_harness() -> Harness {
        let h = harness();
        h.connect_config();
        *h.fake.tool.lock().unwrap() = true;
        h.service.load();
        *h.fake.owned.lock().unwrap() = Some(Ok(three()));
        h.service.refresh_owned(false).await;
        h
    }

    #[tokio::test]
    async fn collections_list_in_itchs_order_after_an_api_key_sign_in() {
        let h = key_harness().await;
        *h.fake.collections.lock().unwrap() = Some(Ok(vec![
            Collection {
                id: 77,
                title: " Cozy picks ".into(),
                games_count: 5,
                ..Default::default()
            },
            Collection {
                id: 0,
                title: "broken".into(),
                ..Default::default()
            },
            Collection {
                id: 78,
                title: "Later".into(),
                games_count: 2,
                ..Default::default()
            },
        ]));
        let found = h.service.collections().await.unwrap();
        assert_eq!(found.state, ItchCollectionsState::Ok);
        assert_eq!(
            found.collections,
            [
                ItchCollection {
                    id: 77,
                    title: "Cozy picks".into(),
                    games_count: 5
                },
                ItchCollection {
                    id: 78,
                    title: "Later".into(),
                    games_count: 2
                },
            ]
        );
        assert_eq!(*h.fake.collections_calls.lock().unwrap(), [4242]);
        let json = serde_json::to_value(&found).unwrap();
        assert_eq!(json["state"], "ok");
        assert_eq!(json["collections"][0]["games_count"], 5);
    }

    #[tokio::test]
    async fn a_browser_sign_in_needs_an_api_key_and_never_asks_butler() {
        let h = harness();
        h.connect_config();
        crate::config_write::modify_config(&h.dir.path().join("config.toml"), |c| {
            c.stores.itch.signed_in_with = "browser".into();
            c.stores.itch.browser_scopes = ITCH_SCOPES.into();
            Ok(())
        })
        .unwrap();
        *h.fake.tool.lock().unwrap() = true;
        h.service.load();
        assert_eq!(h.service.status().connection, StoreConnection::Connected);
        let found = h.service.collections().await.unwrap();
        assert_eq!(found.state, ItchCollectionsState::NeedsApiKey);
        assert!(found.collections.is_empty());
        assert_eq!(
            serde_json::to_value(&found).unwrap()["state"],
            "needs_api_key"
        );
        let refused = h.service.collection_games(77, false).await.unwrap_err();
        assert_eq!(refused.code, collections_code::NEEDS_API_KEY);
        assert!(h.fake.collections_calls.lock().unwrap().is_empty());
        assert!(h.fake.collection_calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn collections_are_not_connected_while_signed_out() {
        let h = harness();
        *h.fake.tool.lock().unwrap() = true;
        h.service.load();
        let found = h.service.collections().await.unwrap();
        assert_eq!(found.state, ItchCollectionsState::NotConnected);
        let refused = h.service.collection_games(77, false).await.unwrap_err();
        assert_eq!(refused.code, collections_code::NOT_CONNECTED);
        assert!(h.fake.collections_calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn collection_games_are_flagged_and_installable_ones_kept_for_install() {
        let h = key_harness().await;
        h.registry()
            .upsert_store(&installed_row("9", "linux"))
            .unwrap();
        let mut html = page(5, "Browser Toy", 0);
        html.kind = "html".into();
        *h.fake.collection_items.lock().unwrap() = Some(Ok(vec![
            in_collection(1, page(1, "Frog Quest", 999)),
            in_collection(2, page(20, "Free Pond", 0)),
            in_collection(3, page(30, "Paid Lake", 499)),
            in_collection(4, html),
            in_collection(5, page(9, "Installed Paid", 300)),
        ]));
        let found = h.service.collection_games(77, true).await.unwrap();
        assert_eq!(*h.fake.collection_calls.lock().unwrap(), [(4242, 77, true)]);
        assert_eq!(found.collection_id, 77);
        assert_eq!(found.hidden, 1);
        let rows: Vec<(&str, bool, bool, bool, bool)> = found
            .games
            .iter()
            .map(|g| {
                (
                    g.game.key.as_str(),
                    g.owned,
                    g.free,
                    g.installable,
                    g.game.installed,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("itch:1", true, false, true, false),
                ("itch:20", false, true, true, false),
                ("itch:30", false, false, false, false),
                ("itch:9", true, false, true, true),
            ]
        );
        assert_eq!(found.games[2].store_url, "https://frog.itch.io/g30");
        // The installed one is the library's installed row.
        assert_eq!(found.games[3].game.origin.as_deref(), Some("butler"));
        assert_eq!(found.games[3].game.version, "1.0");

        // A free game the owned list doesn't have installs through
        // store_install's path; a paid one the user doesn't own is refused.
        assert_eq!(h.service.game("20").unwrap().title, "Free Pond");
        *h.fake.uploads.lock().unwrap() = Some(frog_uploads());
        assert!(h.service.clone().install_options("20".into()).await.is_ok());
        let refused = h
            .service
            .clone()
            .install_options("30".into())
            .await
            .unwrap_err();
        assert!(refused.contains("Buy Paid Lake on itch.io"), "{refused}");
        let state = h.service.state.lock().unwrap();
        assert_eq!(state.collection_games["20"].page.id, 20);
        assert_eq!(state.collection_games["30"].page.min_price, 499);
    }

    #[tokio::test]
    async fn a_game_installed_from_a_collection_keeps_its_facts_in_installed() {
        let h = key_harness().await;
        *h.fake.collection_items.lock().unwrap() =
            Some(Ok(vec![in_collection(1, page(20, "Free Pond", 0))]));
        h.service.collection_games(77, false).await.unwrap();
        h.registry()
            .upsert_store(&installed_row("20", "linux"))
            .unwrap();
        let library = h.service.library(&HashMap::new());
        let pond = library
            .installed
            .iter()
            .find(|g| g.key == "itch:20")
            .unwrap();
        assert_eq!(pond.description, "");
        assert_eq!(pond.platforms, ["linux", "windows"]);
        assert!(library.available.iter().all(|g| g.key != "itch:20"));
    }

    #[tokio::test]
    async fn collection_failures_are_coded_in_grids_words() {
        let h = key_harness().await;
        *h.fake.collections.lock().unwrap() = Some(Err("network"));
        let refused = h.service.collections().await.unwrap_err();
        assert_eq!(refused.code, collections_code::NETWORK);
        *h.fake.collection_items.lock().unwrap() = Some(Err("itch.io said: secret words"));
        let refused = h.service.collection_games(77, false).await.unwrap_err();
        assert_eq!(refused.code, collections_code::OTHER);
        assert!(!refused.message.contains("secret words"), "{refused:?}");
        let json = serde_json::to_value(&refused).unwrap();
        assert_eq!(json["code"], "other");
        *h.fake.collections.lock().unwrap() = Some(Err(SCOPE_REFUSED));
        let refused = h.service.collections().await.unwrap_err();
        assert_eq!(refused.code, collections_code::KEY_LIMITED);
        assert_eq!(h.service.status().connection, StoreConnection::Connected);
        *h.fake.collections.lock().unwrap() = Some(Err("expired"));
        let refused = h.service.collections().await.unwrap_err();
        assert_eq!(refused.code, collections_code::NOT_CONNECTED);
        assert_eq!(h.service.status().connection, StoreConnection::Expired);
    }

    #[tokio::test]
    async fn an_older_browser_sign_in_asks_to_sign_in_again_once() {
        let h = harness();
        h.connect_config();
        crate::config_write::modify_config(&h.dir.path().join("config.toml"), |c| {
            c.stores.itch.signed_in_with = "browser".into();
            c.stores.itch.browser_scopes = String::new();
            Ok(())
        })
        .unwrap();
        *h.fake.tool.lock().unwrap() = true;
        h.service.load();
        assert_eq!(h.service.status().connection, StoreConnection::Expired);
        h.service.check_login().await;
        assert_eq!(h.service.status().connection, StoreConnection::Expired);
        assert!(
            h.fake.saved_calls.lock().unwrap().is_empty(),
            "butler isn't asked"
        );

        // Signing in through the browser again saves today's scopes: no
        // more Sign in again.
        let (answer, callback) = oneshot::channel();
        *h.fake.callback.lock().unwrap() = Some(callback);
        *h.fake.oauth.lock().unwrap() = Some(Ok(account()));
        h.service
            .open_login_browser(h.opener(), no_after())
            .await
            .unwrap();
        answer.send(Ok(SecretString::from("code"))).unwrap();
        until(|| h.service.status().connection == StoreConnection::Connected).await;
        assert_eq!(h.config().browser_scopes, ITCH_SCOPES);
        h.service.load();
        assert_eq!(h.service.status().connection, StoreConnection::Connected);

        // An API key has no scopes, and is never asked again.
        *h.fake.key.lock().unwrap() = Some(Ok(account()));
        h.service.login_api_key(FAKE).await.unwrap();
        assert_eq!(h.config().browser_scopes, "");
        assert_eq!(h.config().signed_in_with, "api_key");
        h.service.load();
        assert_eq!(h.service.status().connection, StoreConnection::Connected);
    }
}

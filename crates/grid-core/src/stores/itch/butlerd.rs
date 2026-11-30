//! The butlerd client: spawn `butler daemon`, read its listen line,
//! authenticate, and speak line-delimited JSON-RPC 2.0 over TCP. See
//! `docs/stores-itch-plan.md` "Spike results" and butler's
//! `docs/launcher-integration.md`.
//!
//! Secrets (AGENTS.md "Secrets", the butler extension in the itch plan):
//! butler's stdout and stderr are never logged or forwarded (stderr goes to
//! the null device, stdout is read only for the listen line and then
//! discarded), the RPC secret is a [`SecretString`] from the moment it is
//! parsed, and the API key, OAuth code and PKCE verifier are exposed only
//! while the wire line is serialized ([`wire_text`]). No request or response
//! body is ever logged, and an error never carries request params.
//!
//! Notifications: butlerd's notifications carry no request id, so every
//! notification goes to every call that is listening at that moment
//! ([`Client::call_with_notifications`]). GRID runs one `Install.Perform` at a
//! time, so the stream a caller sees is its own.
//!
//! Requests from butler (a method with an id) get JSON-RPC error -32601,
//! except the ones a running call opted to answer
//! ([`Client::call_answering`]): `Install.Locations.Scan` answers its
//! `Install.Locations.Scan.ConfirmImport` with `{confirm: true}` and nothing
//! else.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use secrecy::{ExposeSecret as _, SecretString};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpStream;
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::types::{
    Build, Cave, Collection, CollectionGame, DownloadKey, Game, GameUpdate, InstallLocation,
    InstallQueueResult, LaunchTarget, Profile, Progress, TaskStarted, Upload,
};
use crate::stores::paths;
use crate::stores::StoreError;

/// The itch.io server butler talks to unless e2e points it at a mock.
pub const ITCH_ADDRESS: &str = "https://itch.io";

/// butler's database file in the db folder. It holds the itch credential.
pub const DB_FILE: &str = "butler.db";

/// How long butler has to print its listen line.
pub const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);

/// How long the TCP connect and `Meta.Authenticate` may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// `Profile.UseSavedLogin` (the spike's 5 s).
const SAVED_LOGIN_TIMEOUT: Duration = Duration::from_secs(5);
/// Local calls: profiles, locations, cancel, shutdown.
const LOCAL_TIMEOUT: Duration = Duration::from_secs(30);
/// Calls that reach itch.io: logins, fetches, uploads, queue, targets.
const NETWORK_TIMEOUT: Duration = Duration::from_secs(120);
/// `CheckUpdate` asks itch.io about every cave.
const CHECK_UPDATE_TIMEOUT: Duration = Duration::from_secs(300);
/// `Meta.Shutdown`'s answer.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
/// How long butler has to exit after `Meta.Shutdown` before it is killed.
const EXIT_GRACE: Duration = Duration::from_secs(3);
/// After a call's response, notifications are still taken until none has
/// come for this long ("Notifications can arrive after the call resolves").
const DRAIN_QUIET: Duration = Duration::from_millis(250);
/// ... and never for longer than this.
const DRAIN_MAX: Duration = Duration::from_secs(1);
/// One page of `Fetch.ProfileOwnedKeys` / `Fetch.Caves`.
const PAGE_LIMIT: i64 = 50;
/// A guard against a server that hands back cursors forever.
const MAX_PAGES: usize = 10_000;
/// The JSON-RPC "method not found" code GRID answers butler's requests with.
const METHOD_NOT_FOUND: i64 = -32601;
/// `Install.Locations.Scan` reads every receipt and asks itch.io about each
/// game it finds.
const SCAN_TIMEOUT: Duration = Duration::from_secs(600);
/// The request `Install.Locations.Scan` sends butler's client before it
/// imports what it found (`{numItems}` → `{confirm}`).
pub const SCAN_CONFIRM_IMPORT: &str = "Install.Locations.Scan.ConfirmImport";
/// The notification `Install.Locations.Scan` sends for each game it finds
/// (`{game}`).
pub const SCAN_YIELD: &str = "Install.Locations.Scan.Yield";

/// What can go wrong talking to butlerd. No variant carries a secret or a
/// request's params; butler's own messages are user-facing text.
#[derive(Debug, thiserror::Error)]
pub enum ButlerdError {
    #[error("couldn't prepare butler's folder ({0})")]
    Folder(io::ErrorKind),
    #[error("couldn't start butler ({0})")]
    Spawn(io::ErrorKind),
    #[error("butler stopped before it was ready")]
    ExitedEarly,
    #[error("butler didn't start in time")]
    StartTimeout,
    #[error("butler's start-up line was incomplete")]
    BadListenLine,
    #[error("couldn't connect to butler ({0})")]
    Connect(io::ErrorKind),
    #[error("butler refused GRID's connection")]
    AuthRejected,
    #[error("{method} failed: {}", rpc_text(message, api_messages))]
    Rpc {
        method: String,
        code: i64,
        message: String,
        /// `data.apiError.messages`: itch.io's own user-facing messages.
        api_messages: Vec<String>,
    },
    #[error("lost the connection to butler")]
    Disconnected,
    #[error("butler didn't answer {0} in time")]
    Timeout(String),
    #[error("couldn't encode {0} for butler")]
    Encode(String),
    #[error("butler's answer to {0} was unreadable")]
    BadResponse(String),
}

fn rpc_text(message: &str, api_messages: &[String]) -> String {
    if api_messages.is_empty() {
        message.to_string()
    } else {
        api_messages.join(" ")
    }
}

/// itch.io refused the saved credential's scope (HTTP 403, "api key does not
/// permit `<scope>`"): an API key the itch app or command-line butler made
/// is limited to what those tools need. Only itch.io's own message words are
/// read; nothing is logged.
pub fn is_scope_refusal(error: &ButlerdError) -> bool {
    match error {
        ButlerdError::Rpc { api_messages, .. } => api_messages
            .iter()
            .any(|m| m.to_ascii_lowercase().contains("does not permit")),
        _ => false,
    }
}

impl From<ButlerdError> for StoreError {
    fn from(error: ButlerdError) -> StoreError {
        match error {
            ButlerdError::Rpc {
                message,
                api_messages,
                ..
            } => StoreError::Refused(rpc_text(&message, &api_messages)),
            other => StoreError::ToolFailed {
                tool: "butler",
                reason: other.to_string(),
            },
        }
    }
}

/// The one place a secret is exposed: while a wire line is serialized.
fn wire_text(secret: &SecretString) -> &str {
    secret.expose_secret()
}

// ---------------------------------------------------------------------------
// Spawning
// ---------------------------------------------------------------------------

/// How to start `butler daemon`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonConfig {
    /// The butler executable.
    pub butler: PathBuf,
    /// The folder `butler.db` lives in (`<data_dir>/stores/butler/`).
    pub db_dir: PathBuf,
    /// The itch.io server ([`ITCH_ADDRESS`]; e2e points it at a mock).
    pub address: String,
    /// GRID's version, for the user agent `GRID/<version>`.
    pub grid_version: String,
    /// butler exits when this process does (`--destiny-pid`).
    pub destiny_pid: u32,
}

impl DaemonConfig {
    /// The config for the real itch.io, tied to this process.
    pub fn new(butler: PathBuf, db_dir: PathBuf, grid_version: &str) -> DaemonConfig {
        DaemonConfig {
            butler,
            db_dir,
            address: ITCH_ADDRESS.to_string(),
            grid_version: grid_version.to_string(),
            destiny_pid: std::process::id(),
        }
    }
}

/// `butler daemon`'s arguments (the executable not included).
pub fn daemon_args(config: &DaemonConfig) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "daemon",
        "--json",
        "--transport",
        "tcp",
        "--keep-alive",
        "--dbpath",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.push(config.db_dir.join(DB_FILE).into_os_string());
    args.push("--address".into());
    args.push(config.address.clone().into());
    args.push("--user-agent".into());
    args.push(format!("GRID/{}", config.grid_version).into());
    args.push("--destiny-pid".into());
    args.push(config.destiny_pid.to_string().into());
    args
}

/// Where butlerd listens and the secret it wants. `Debug` redacts the
/// secret.
#[derive(Debug)]
pub struct ListenInfo {
    pub secret: SecretString,
    /// `127.0.0.1:PORT`.
    pub address: String,
}

/// One line of butler's stdout, as the start-up reader sees it.
#[derive(Debug)]
pub enum ListenLine {
    /// The listen notification.
    Ready(ListenInfo),
    /// A listen notification without a secret or an address.
    Malformed,
    /// Anything else: a log line, a non-JSON line. Skipped, never echoed.
    Other,
}

/// Reads one stdout line for the listen notification
/// (`{"type":"butlerd/listen-notification","secret":"…","tcp":{"address":"…"}}`).
pub fn parse_listen_line(line: &str) -> ListenLine {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(rename = "type")]
        kind: Option<String>,
        secret: Option<String>,
        tcp: Option<RawTcp>,
    }
    #[derive(Deserialize)]
    struct RawTcp {
        address: Option<String>,
    }

    let line = line.trim();
    if !line.starts_with('{') {
        return ListenLine::Other;
    }
    let Ok(raw) = serde_json::from_str::<Raw>(line) else {
        return ListenLine::Other;
    };
    if raw.kind.as_deref() != Some("butlerd/listen-notification") {
        return ListenLine::Other;
    }
    let secret = raw.secret.filter(|s| !s.is_empty()).map(SecretString::from);
    let address = raw
        .tcp
        .and_then(|tcp| tcp.address)
        .filter(|a| !a.is_empty());
    match (secret, address) {
        (Some(secret), Some(address)) => ListenLine::Ready(ListenInfo { secret, address }),
        _ => ListenLine::Malformed,
    }
}

/// Makes the db folder 0700 and every `butler.db*` file in it (the
/// database, its WAL and shared-memory files) 0600. No-op off unix.
pub fn secure_db_files(db_dir: &Path) -> io::Result<()> {
    paths::ensure_private_dir(db_dir)?;
    for entry in fs::read_dir(db_dir)?.flatten() {
        let is_db = entry.file_name().to_string_lossy().starts_with(DB_FILE);
        if is_db && entry.file_type().is_ok_and(|t| t.is_file()) {
            paths::make_private_file(&entry.path())?;
        }
    }
    Ok(())
}

/// A running `butler daemon` and the authenticated connection to it. The
/// process is killed when this is dropped; [`Daemon::shutdown`] stops it
/// gracefully.
pub struct Daemon {
    child: Child,
    client: Client,
    stdout_drain: JoinHandle<()>,
    db_dir: PathBuf,
}

impl fmt::Debug for Daemon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Daemon").finish_non_exhaustive()
    }
}

impl Daemon {
    /// Starts butler, waits for its listen line ([`STARTUP_TIMEOUT`]),
    /// connects and authenticates. The db folder is made 0700 first and the
    /// `butler.db*` files 0600 once butler is up.
    pub async fn start(config: &DaemonConfig) -> Result<Daemon, ButlerdError> {
        paths::ensure_private_dir(&config.db_dir).map_err(|e| ButlerdError::Folder(e.kind()))?;

        let mut command = Command::new(&config.butler);
        command
            .args(daemon_args(config))
            .env_clear()
            .envs(crate::launch::spawn::clean_env())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|e| ButlerdError::Spawn(e.kind()))?;
        let stdout = child.stdout.take().ok_or(ButlerdError::ExitedEarly)?;
        let mut stdout = BufReader::new(stdout);

        let listen = match tokio::time::timeout(STARTUP_TIMEOUT, read_listen(&mut stdout)).await {
            Ok(result) => result?,
            Err(_) => return Err(ButlerdError::StartTimeout),
        };
        // butler keeps logging to stdout; it is read and thrown away so the
        // pipe never fills.
        let stdout_drain = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut stdout, &mut tokio::io::sink()).await;
        });

        let client = match Client::connect(&listen.address, &listen.secret).await {
            Ok(client) => client,
            Err(error) => {
                stdout_drain.abort();
                return Err(error);
            }
        };
        drop(listen);
        let _ = secure_db_files(&config.db_dir);
        Ok(Daemon {
            child,
            client,
            stdout_drain,
            db_dir: config.db_dir.clone(),
        })
    }

    /// The authenticated connection.
    pub fn client(&self) -> &Client {
        &self.client
    }

    /// `Meta.Shutdown`, then waits [`EXIT_GRACE`] for butler to exit, then
    /// kills it. The `butler.db*` files are made 0600 again at the end.
    pub async fn shutdown(mut self) {
        let _ = self.client.meta_shutdown().await;
        if tokio::time::timeout(EXIT_GRACE, self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await;
        }
        self.stdout_drain.abort();
        let _ = secure_db_files(&self.db_dir);
    }
}

async fn read_listen(stdout: &mut BufReader<ChildStdout>) -> Result<ListenInfo, ButlerdError> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match stdout.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => return Err(ButlerdError::ExitedEarly),
            Ok(_) => {}
        }
        let parsed = parse_listen_line(&String::from_utf8_lossy(&buf));
        match parsed {
            ListenLine::Ready(info) => {
                buf.fill(0);
                return Ok(info);
            }
            ListenLine::Malformed => return Err(ButlerdError::BadListenLine),
            ListenLine::Other => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Connection
// ---------------------------------------------------------------------------

/// A butlerd notification (a message with a method and no id). `Debug`
/// shows the method only.
#[derive(Clone)]
pub struct Notification {
    pub method: String,
    pub params: Value,
}

impl fmt::Debug for Notification {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notification")
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

/// What `Install.Perform` reports while it runs.
#[derive(Debug, Clone, PartialEq)]
pub enum InstallEvent {
    TaskStarted(TaskStarted),
    Progress(Progress),
    TaskSucceeded,
}

impl InstallEvent {
    /// The install event a notification is, if it is one.
    pub fn from_notification(note: &Notification) -> Option<InstallEvent> {
        match note.method.as_str() {
            "TaskStarted" => serde_json::from_value(note.params.clone())
                .ok()
                .map(InstallEvent::TaskStarted),
            "Progress" => serde_json::from_value(note.params.clone())
                .ok()
                .map(InstallEvent::Progress),
            "TaskSucceeded" => Some(InstallEvent::TaskSucceeded),
            _ => None,
        }
    }
}

type Reply = Result<Value, ButlerdError>;

#[derive(Default)]
struct State {
    pending: HashMap<i64, oneshot::Sender<Reply>>,
    sinks: HashMap<u64, mpsc::UnboundedSender<Notification>>,
    /// The butler requests a running call answers: method → result
    /// ([`Client::call_answering`]).
    answers: HashMap<u64, (String, Value)>,
    closed: bool,
}

struct Shared {
    next_id: AtomicI64,
    next_sink: AtomicU64,
    state: Mutex<State>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The connection is gone: every waiting call fails and every
    /// notification stream ends.
    fn close(&self) {
        let mut state = self.state();
        state.closed = true;
        for (_, waiter) in state.pending.drain() {
            let _ = waiter.send(Err(ButlerdError::Disconnected));
        }
        state.sinks.clear();
    }

    /// Routes one line from butler. Never logs it.
    fn dispatch(&self, line: &[u8], out: &mpsc::WeakUnboundedSender<String>) {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let id = message.get("id").filter(|id| !id.is_null());
        let method = message.get("method").and_then(Value::as_str);
        match (id, method) {
            (Some(id), Some(method)) => {
                // A request from butler (PickUpload, a launch dialog): GRID
                // answers none, so butler never waits on it, unless a running
                // call opted to answer this one method.
                let answer = self
                    .state()
                    .answers
                    .values()
                    .find(|(wanted, _)| wanted == method)
                    .map(|(_, result)| result.clone());
                let mut reply = match answer {
                    Some(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                    None => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": METHOD_NOT_FOUND, "message": "GRID doesn't answer this request"},
                    }),
                }
                .to_string();
                reply.push('\n');
                if let Some(out) = out.upgrade() {
                    let _ = out.send(reply);
                }
            }
            (Some(id), None) => {
                let Some(id) = id.as_i64() else { return };
                let Some(waiter) = self.state().pending.remove(&id) else {
                    return;
                };
                let _ = waiter.send(Ok(message));
            }
            (None, Some(method)) => {
                let note = Notification {
                    method: method.to_string(),
                    params: message.get("params").cloned().unwrap_or(Value::Null),
                };
                self.state()
                    .sinks
                    .retain(|_, sink| sink.send(note.clone()).is_ok());
            }
            (None, None) => {}
        }
    }
}

/// Removes a call's waiter when the call ends (or its future is dropped).
struct PendingGuard<'a> {
    shared: &'a Shared,
    id: i64,
}

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        self.shared.state().pending.remove(&self.id);
    }
}

/// Removes a call's answers to butler's requests when the call ends.
struct AnswerGuard<'a> {
    shared: &'a Shared,
    ids: Vec<u64>,
}

impl Drop for AnswerGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.shared.state();
        for id in &self.ids {
            state.answers.remove(id);
        }
    }
}

/// Removes a notification sink when its call ends.
struct SinkGuard<'a> {
    shared: &'a Shared,
    id: u64,
}

impl Drop for SinkGuard<'_> {
    fn drop(&mut self) {
        self.shared.state().sinks.remove(&self.id);
    }
}

#[derive(Serialize)]
struct WireRequest<'a, P> {
    jsonrpc: &'static str,
    id: i64,
    method: &'a str,
    params: &'a P,
}

/// An authenticated JSON-RPC connection to butlerd. Cheap to clone; the
/// connection closes when the last clone is dropped.
#[derive(Clone)]
pub struct Client {
    shared: Arc<Shared>,
    out: mpsc::UnboundedSender<String>,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

impl Client {
    /// Connects to `address` (`127.0.0.1:PORT`) and sends
    /// `Meta.Authenticate {secret}`. A refused secret is
    /// [`ButlerdError::AuthRejected`].
    pub async fn connect(address: &str, secret: &SecretString) -> Result<Client, ButlerdError> {
        let stream = match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(address)).await
        {
            Ok(Ok(stream)) => stream,
            Ok(Err(error)) => return Err(ButlerdError::Connect(error.kind())),
            Err(_) => return Err(ButlerdError::Connect(io::ErrorKind::TimedOut)),
        };
        let _ = stream.set_nodelay(true);
        let (read_half, mut write_half) = stream.into_split();
        let shared = Arc::new(Shared {
            next_id: AtomicI64::new(1),
            next_sink: AtomicU64::new(1),
            state: Mutex::new(State::default()),
        });
        let (out, mut lines) = mpsc::unbounded_channel::<String>();

        let writer_shared = Arc::clone(&shared);
        tokio::spawn(async move {
            while let Some(line) = lines.recv().await {
                if write_half.write_all(line.as_bytes()).await.is_err() {
                    writer_shared.close();
                    break;
                }
            }
            // Every Client is gone (or the socket failed): closing the write
            // half tells butler GRID is done.
            let _ = write_half.shutdown().await;
        });

        let reader_shared = Arc::clone(&shared);
        let weak_out = out.downgrade();
        tokio::spawn(async move {
            let mut reader = BufReader::new(read_half);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => reader_shared.dispatch(&buf, &weak_out),
                }
            }
            reader_shared.close();
        });

        let client = Client { shared, out };
        #[derive(Serialize)]
        struct AuthParams<'a> {
            secret: &'a str,
        }
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct AuthResult {
            ok: bool,
        }
        let params = AuthParams {
            secret: wire_text(secret),
        };
        match client
            .call::<_, AuthResult>("Meta.Authenticate", &params, Some(CONNECT_TIMEOUT))
            .await
        {
            Ok(AuthResult { ok: true }) => Ok(client),
            Ok(_) | Err(ButlerdError::Rpc { .. }) => Err(ButlerdError::AuthRejected),
            Err(other) => Err(other),
        }
    }

    /// Whether the connection is gone (butler exited, or the socket
    /// failed): every call on it fails with [`ButlerdError::Disconnected`],
    /// so the app starts a new daemon.
    pub fn is_closed(&self) -> bool {
        self.shared.state().closed
    }

    /// Sends a request; returns its id and the waiter for its response.
    fn send_request<P: Serialize>(
        &self,
        method: &str,
        params: &P,
    ) -> Result<(i64, oneshot::Receiver<Reply>), ButlerdError> {
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        let request = WireRequest {
            jsonrpc: "2.0",
            id,
            method,
            params,
        };
        let mut line = serde_json::to_string(&request)
            .map_err(|_| ButlerdError::Encode(method.to_string()))?;
        line.push('\n');
        let (waiter, response) = oneshot::channel();
        {
            let mut state = self.shared.state();
            if state.closed {
                return Err(ButlerdError::Disconnected);
            }
            state.pending.insert(id, waiter);
        }
        if self.out.send(line).is_err() {
            self.shared.state().pending.remove(&id);
            return Err(ButlerdError::Disconnected);
        }
        Ok((id, response))
    }

    /// Calls `method` and waits up to `timeout` (none: no limit) for the
    /// result. A JSON-RPC error is [`ButlerdError::Rpc`].
    pub async fn call<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
        timeout: Option<Duration>,
    ) -> Result<R, ButlerdError> {
        let (id, response) = self.send_request(method, params)?;
        let _pending = PendingGuard {
            shared: &self.shared,
            id,
        };
        let reply = match timeout {
            Some(limit) => match tokio::time::timeout(limit, response).await {
                Ok(reply) => reply,
                Err(_) => return Err(ButlerdError::Timeout(method.to_string())),
            },
            None => response.await,
        };
        decode(method, reply.unwrap_or(Err(ButlerdError::Disconnected)))
    }

    /// [`Client::call`], handing every notification butler sends while the
    /// call runs to `on_notification`, and those that follow the response
    /// until [`DRAIN_QUIET`] passes without one (at most [`DRAIN_MAX`]).
    /// Notifications are delivered in the order butler sent them, and every
    /// one sent before the response is delivered before this returns.
    pub async fn call_with_notifications<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
        timeout: Option<Duration>,
        mut on_notification: impl FnMut(Notification),
    ) -> Result<R, ButlerdError> {
        let (sink, mut notes) = mpsc::unbounded_channel();
        let sink_id = self.shared.next_sink.fetch_add(1, Ordering::Relaxed);
        {
            let mut state = self.shared.state();
            if state.closed {
                return Err(ButlerdError::Disconnected);
            }
            state.sinks.insert(sink_id, sink);
        }
        let _sink = SinkGuard {
            shared: &self.shared,
            id: sink_id,
        };
        let (id, mut response) = self.send_request(method, params)?;
        let _pending = PendingGuard {
            shared: &self.shared,
            id,
        };
        let deadline = timeout.map(|limit| Instant::now() + limit);
        let reply = loop {
            tokio::select! {
                biased;
                Some(note) = notes.recv() => on_notification(note),
                reply = &mut response => break reply.unwrap_or(Err(ButlerdError::Disconnected)),
                () = sleep_until(deadline) => break Err(ButlerdError::Timeout(method.to_string())),
            }
        };
        let drain_end = Instant::now() + DRAIN_MAX;
        loop {
            let quiet_end = (Instant::now() + DRAIN_QUIET).min(drain_end);
            match tokio::time::timeout_at(quiet_end, notes.recv()).await {
                Ok(Some(note)) => on_notification(note),
                _ => break,
            }
        }
        decode(method, reply)
    }

    /// [`Client::call_with_notifications`] that also answers butler's
    /// requests named in `answers` (method, result) while the call runs;
    /// every other request still gets -32601. Opt-in, for one call: the
    /// answers go when the call ends.
    pub async fn call_answering<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
        timeout: Option<Duration>,
        answers: &[(&str, Value)],
        on_notification: impl FnMut(Notification),
    ) -> Result<R, ButlerdError> {
        let mut guard = AnswerGuard {
            shared: &self.shared,
            ids: Vec::new(),
        };
        {
            let mut state = self.shared.state();
            for (wanted, result) in answers {
                let id = self.shared.next_sink.fetch_add(1, Ordering::Relaxed);
                state
                    .answers
                    .insert(id, ((*wanted).to_string(), result.clone()));
                guard.ids.push(id);
            }
        }
        let result = self
            .call_with_notifications(method, params, timeout, on_notification)
            .await;
        drop(guard);
        result
    }

    // -- Meta ---------------------------------------------------------------

    /// `Meta.Shutdown`: butler stops gracefully.
    pub async fn meta_shutdown(&self) -> Result<(), ButlerdError> {
        self.call::<_, Value>("Meta.Shutdown", &json!({}), Some(SHUTDOWN_TIMEOUT))
            .await
            .map(drop)
    }

    // -- Profile ------------------------------------------------------------

    /// `Profile.List`: the saved logins.
    pub async fn profile_list(&self) -> Result<Vec<Profile>, ButlerdError> {
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct R {
            profiles: Vec<Profile>,
        }
        let r: R = self
            .call("Profile.List", &json!({}), Some(LOCAL_TIMEOUT))
            .await?;
        Ok(r.profiles)
    }

    /// `Profile.UseSavedLogin {profileId}` (5 s).
    pub async fn profile_use_saved_login(&self, profile_id: i64) -> Result<Profile, ButlerdError> {
        let r: ProfileResult = self
            .call(
                "Profile.UseSavedLogin",
                &json!({ "profileId": profile_id }),
                Some(SAVED_LOGIN_TIMEOUT),
            )
            .await?;
        r.profile("Profile.UseSavedLogin")
    }

    /// `Profile.LoginWithAPIKey {apiKey}`.
    pub async fn profile_login_with_api_key(
        &self,
        api_key: &SecretString,
    ) -> Result<Profile, ButlerdError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct P<'a> {
            api_key: &'a str,
        }
        let params = P {
            api_key: wire_text(api_key),
        };
        let r: ProfileResult = self
            .call("Profile.LoginWithAPIKey", &params, Some(NETWORK_TIMEOUT))
            .await?;
        r.profile("Profile.LoginWithAPIKey")
    }

    /// `Profile.LoginWithOAuthCode {code, codeVerifier, redirectUri,
    /// clientId}`: butler exchanges the PKCE code and saves the login.
    pub async fn profile_login_with_oauth_code(
        &self,
        code: &SecretString,
        code_verifier: &SecretString,
        redirect_uri: &str,
        client_id: &str,
    ) -> Result<Profile, ButlerdError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct P<'a> {
            code: &'a str,
            code_verifier: &'a str,
            redirect_uri: &'a str,
            client_id: &'a str,
        }
        let params = P {
            code: wire_text(code),
            code_verifier: wire_text(code_verifier),
            redirect_uri,
            client_id,
        };
        let r: ProfileResult = self
            .call("Profile.LoginWithOAuthCode", &params, Some(NETWORK_TIMEOUT))
            .await?;
        r.profile("Profile.LoginWithOAuthCode")
    }

    /// `Profile.Forget {profileId}`: true when the profile existed.
    pub async fn profile_forget(&self, profile_id: i64) -> Result<bool, ButlerdError> {
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct R {
            success: bool,
        }
        let r: R = self
            .call(
                "Profile.Forget",
                &json!({ "profileId": profile_id }),
                Some(LOCAL_TIMEOUT),
            )
            .await?;
        Ok(r.success)
    }

    // -- Install locations --------------------------------------------------

    /// `Install.Locations.List`.
    pub async fn install_locations_list(&self) -> Result<Vec<InstallLocation>, ButlerdError> {
        #[derive(Deserialize, Default)]
        #[serde(rename_all = "camelCase", default)]
        struct R {
            install_locations: Vec<InstallLocation>,
        }
        let r: R = self
            .call("Install.Locations.List", &json!({}), Some(LOCAL_TIMEOUT))
            .await?;
        Ok(r.install_locations)
    }

    /// `Install.Locations.Add {path}`: the new location, `None` when one
    /// already exists at that path.
    pub async fn install_locations_add(
        &self,
        path: &str,
    ) -> Result<Option<InstallLocation>, ButlerdError> {
        #[derive(Deserialize, Default)]
        #[serde(rename_all = "camelCase", default)]
        struct R {
            install_location: Option<InstallLocation>,
        }
        let r: R = self
            .call(
                "Install.Locations.Add",
                &json!({ "path": path }),
                Some(LOCAL_TIMEOUT),
            )
            .await?;
        Ok(r.install_location)
    }

    /// `Install.Locations.Scan {}`: butler reads the receipts
    /// (`.itch/receipt.json.gz`) in the top-level folders of every registered
    /// install location, makes a cave (a new id) for each folder it has no
    /// cave for, and imports them. No `legacyMarketPath` (the old itch app's
    /// database), so nothing outside the install locations is read. Its
    /// `Install.Locations.Scan.ConfirmImport` is answered `{confirm: true}`;
    /// each `Install.Locations.Scan.Yield` goes to `on_found` with its game.
    pub async fn install_locations_scan(
        &self,
        mut on_found: impl FnMut(Option<Game>),
    ) -> Result<ScanResult, ButlerdError> {
        self.call_answering(
            "Install.Locations.Scan",
            &json!({}),
            Some(SCAN_TIMEOUT),
            &[(SCAN_CONFIRM_IMPORT, json!({ "confirm": true }))],
            |note| {
                if note.method == SCAN_YIELD {
                    #[derive(Deserialize, Default)]
                    #[serde(default)]
                    struct Y {
                        game: Option<Game>,
                    }
                    let y: Y = serde_json::from_value(note.params).unwrap_or_default();
                    on_found(y.game);
                }
            },
        )
        .await
    }

    // -- Fetch --------------------------------------------------------------

    /// One page of `Fetch.ProfileOwnedKeys`.
    pub async fn fetch_profile_owned_keys(
        &self,
        profile_id: i64,
        limit: i64,
        cursor: Option<&str>,
        fresh: bool,
    ) -> Result<OwnedKeysPage, ButlerdError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct P<'a> {
            profile_id: i64,
            limit: i64,
            #[serde(skip_serializing_if = "Option::is_none")]
            cursor: Option<&'a str>,
            fresh: bool,
        }
        self.call(
            "Fetch.ProfileOwnedKeys",
            &P {
                profile_id,
                limit,
                cursor,
                fresh,
            },
            Some(NETWORK_TIMEOUT),
        )
        .await
    }

    /// Every owned key, following `nextCursor` to the end. `stale` is true
    /// when any page was stale (re-run with `fresh` for current data).
    pub async fn fetch_all_owned_keys(
        &self,
        profile_id: i64,
        fresh: bool,
    ) -> Result<OwnedKeys, ButlerdError> {
        let mut keys = Vec::new();
        let mut stale = false;
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let page = self
                .fetch_profile_owned_keys(profile_id, PAGE_LIMIT, cursor.as_deref(), fresh)
                .await?;
            keys.extend(page.items);
            stale |= page.stale;
            match next_cursor(page.next_cursor, cursor.as_deref()) {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        Ok(OwnedKeys { keys, stale })
    }

    /// One page of `Fetch.Caves`, optionally for one game.
    pub async fn fetch_caves(
        &self,
        limit: i64,
        cursor: Option<&str>,
        game_id: Option<i64>,
    ) -> Result<CavesPage, ButlerdError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Filters {
            game_id: i64,
        }
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct P<'a> {
            limit: i64,
            #[serde(skip_serializing_if = "Option::is_none")]
            cursor: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            filters: Option<Filters>,
        }
        self.call(
            "Fetch.Caves",
            &P {
                limit,
                cursor,
                filters: game_id.map(|game_id| Filters { game_id }),
            },
            Some(NETWORK_TIMEOUT),
        )
        .await
    }

    /// Every cave (installed game), following `nextCursor` to the end.
    pub async fn fetch_all_caves(&self, game_id: Option<i64>) -> Result<Vec<Cave>, ButlerdError> {
        let mut caves = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let page = self
                .fetch_caves(PAGE_LIMIT, cursor.as_deref(), game_id)
                .await?;
            caves.extend(page.items);
            match next_cursor(page.next_cursor, cursor.as_deref()) {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        Ok(caves)
    }

    /// One page of `Fetch.ProfileCollections`: the profile's collections
    /// from butler's cache (`fresh`: from itch.io first). Needs an API-key
    /// login: itch.io gives third-party OAuth apps no `collection:view`.
    pub async fn fetch_profile_collections(
        &self,
        profile_id: i64,
        limit: i64,
        cursor: Option<&str>,
        fresh: bool,
    ) -> Result<CollectionsPage, ButlerdError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct P<'a> {
            profile_id: i64,
            limit: i64,
            #[serde(skip_serializing_if = "Option::is_none")]
            cursor: Option<&'a str>,
            fresh: bool,
        }
        self.call(
            "Fetch.ProfileCollections",
            &P {
                profile_id,
                limit,
                cursor,
                fresh,
            },
            Some(NETWORK_TIMEOUT),
        )
        .await
    }

    /// Every collection, following `nextCursor` to the end. `stale` is true
    /// when any page was stale.
    pub async fn fetch_all_collections(
        &self,
        profile_id: i64,
        fresh: bool,
    ) -> Result<Collections, ButlerdError> {
        let mut collections = Vec::new();
        let mut stale = false;
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let page = self
                .fetch_profile_collections(profile_id, PAGE_LIMIT, cursor.as_deref(), fresh)
                .await?;
            collections.extend(page.items);
            stale |= page.stale;
            match next_cursor(page.next_cursor, cursor.as_deref()) {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        Ok(Collections { collections, stale })
    }

    /// One page of `Fetch.Collection.Games`, in the collection's own order.
    pub async fn fetch_collection_games(
        &self,
        profile_id: i64,
        collection_id: i64,
        limit: i64,
        cursor: Option<&str>,
        fresh: bool,
    ) -> Result<CollectionGamesPage, ButlerdError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct P<'a> {
            profile_id: i64,
            collection_id: i64,
            limit: i64,
            #[serde(skip_serializing_if = "Option::is_none")]
            cursor: Option<&'a str>,
            fresh: bool,
        }
        self.call(
            "Fetch.Collection.Games",
            &P {
                profile_id,
                collection_id,
                limit,
                cursor,
                fresh,
            },
            Some(NETWORK_TIMEOUT),
        )
        .await
    }

    /// Every game of a collection, following `nextCursor` to the end.
    /// `stale` is true when any page was stale.
    pub async fn fetch_all_collection_games(
        &self,
        profile_id: i64,
        collection_id: i64,
        fresh: bool,
    ) -> Result<CollectionGames, ButlerdError> {
        let mut games = Vec::new();
        let mut stale = false;
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let page = self
                .fetch_collection_games(
                    profile_id,
                    collection_id,
                    PAGE_LIMIT,
                    cursor.as_deref(),
                    fresh,
                )
                .await?;
            games.extend(page.items);
            stale |= page.stale;
            match next_cursor(page.next_cursor, cursor.as_deref()) {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }
        Ok(CollectionGames { games, stale })
    }

    /// The collections: butler's cache first, and from itch.io when the
    /// cache is stale or empty (`stale: true`), as itch's own app does.
    pub async fn collections(&self, profile_id: i64) -> Result<Vec<Collection>, ButlerdError> {
        let cached = self.fetch_all_collections(profile_id, false).await?;
        if !cached.stale {
            return Ok(cached.collections);
        }
        Ok(self
            .fetch_all_collections(profile_id, true)
            .await?
            .collections)
    }

    /// A collection's games: butler's cache first, then from itch.io when
    /// it is stale; `fresh` goes to itch.io straight away (a Refresh).
    pub async fn collection_games(
        &self,
        profile_id: i64,
        collection_id: i64,
        fresh: bool,
    ) -> Result<Vec<CollectionGame>, ButlerdError> {
        if !fresh {
            let cached = self
                .fetch_all_collection_games(profile_id, collection_id, false)
                .await?;
            if !cached.stale {
                return Ok(cached.games);
            }
        }
        Ok(self
            .fetch_all_collection_games(profile_id, collection_id, true)
            .await?
            .games)
    }

    // -- Install ------------------------------------------------------------

    /// `Install.GetUploads {gameId, profileId}`.
    pub async fn install_get_uploads(
        &self,
        game_id: i64,
        profile_id: i64,
    ) -> Result<Uploads, ButlerdError> {
        self.call(
            "Install.GetUploads",
            &json!({ "gameId": game_id, "profileId": profile_id }),
            Some(NETWORK_TIMEOUT),
        )
        .await
    }

    /// `Install.Queue` for a new install: `{game, upload, build,
    /// installLocationId, reason: "install", profileId}`. Pass the objects
    /// butler handed out; `upload` is always given, so butler never asks
    /// `PickUpload`.
    pub async fn install_queue(
        &self,
        game: &Game,
        upload: &Upload,
        build: Option<&Build>,
        install_location_id: &str,
        profile_id: i64,
    ) -> Result<InstallQueueResult, ButlerdError> {
        let params = QueueParams {
            cave_id: None,
            reason: "install",
            install_location_id: Some(install_location_id),
            game: Some(game),
            upload,
            build,
            profile_id: Some(profile_id),
        };
        self.call("Install.Queue", &params, Some(NETWORK_TIMEOUT))
            .await
    }

    /// `Install.Queue` for an update of an installed cave: `{caveId, reason:
    /// "update", upload, build}` (a choice from [`Client::check_update`]).
    pub async fn install_queue_update(
        &self,
        cave_id: &str,
        upload: &Upload,
        build: Option<&Build>,
    ) -> Result<InstallQueueResult, ButlerdError> {
        let params = QueueParams {
            cave_id: Some(cave_id),
            reason: "update",
            install_location_id: None,
            game: None,
            upload,
            build,
            profile_id: None,
        };
        self.call("Install.Queue", &params, Some(NETWORK_TIMEOUT))
            .await
    }

    /// `Install.Perform {id, stagingFolder}` (from [`Client::install_queue`]),
    /// streaming `TaskStarted`, `Progress` and `TaskSucceeded` to
    /// `on_event`. Returns the cave id. No time limit; cancel with
    /// [`Client::install_cancel`].
    pub async fn install_perform(
        &self,
        id: &str,
        staging_folder: &str,
        mut on_event: impl FnMut(InstallEvent),
    ) -> Result<String, ButlerdError> {
        #[derive(Deserialize, Default)]
        #[serde(rename_all = "camelCase", default)]
        struct R {
            cave_id: String,
        }
        let r: R = self
            .call_with_notifications(
                "Install.Perform",
                &json!({ "id": id, "stagingFolder": staging_folder }),
                None,
                |note| {
                    if let Some(event) = InstallEvent::from_notification(&note) {
                        on_event(event);
                    }
                },
            )
            .await?;
        Ok(r.cave_id)
    }

    /// `Install.Cancel {id}`: true when butler cancelled the operation.
    pub async fn install_cancel(&self, id: &str) -> Result<bool, ButlerdError> {
        #[derive(Deserialize, Default)]
        #[serde(rename_all = "camelCase", default)]
        struct R {
            did_cancel: bool,
        }
        let r: R = self
            .call("Install.Cancel", &json!({ "id": id }), Some(LOCAL_TIMEOUT))
            .await?;
        Ok(r.did_cancel)
    }

    /// `Uninstall.Perform {caveId}`. No time limit (a big folder).
    pub async fn uninstall_perform(&self, cave_id: &str) -> Result<(), ButlerdError> {
        self.call::<_, Value>("Uninstall.Perform", &json!({ "caveId": cave_id }), None)
            .await
            .map(drop)
    }

    /// `CheckUpdate {caveIds}`: the caves with an update.
    pub async fn check_update(&self, cave_ids: &[String]) -> Result<Vec<GameUpdate>, ButlerdError> {
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct R {
            updates: Vec<GameUpdate>,
        }
        let r: R = self
            .call(
                "CheckUpdate",
                &json!({ "caveIds": cave_ids }),
                Some(CHECK_UPDATE_TIMEOUT),
            )
            .await?;
        Ok(r.updates)
    }

    /// `Launch.GetTargets {caveId}`: what butler would launch, best first.
    pub async fn launch_get_targets(
        &self,
        cave_id: &str,
    ) -> Result<Vec<LaunchTarget>, ButlerdError> {
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct R {
            targets: Vec<LaunchTarget>,
        }
        let r: R = self
            .call(
                "Launch.GetTargets",
                &json!({ "caveId": cave_id }),
                Some(NETWORK_TIMEOUT),
            )
            .await?;
        Ok(r.targets)
    }
}

async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// A response line's result, or its error as [`ButlerdError::Rpc`].
fn decode<R: DeserializeOwned>(method: &str, reply: Reply) -> Result<R, ButlerdError> {
    let mut message = reply?;
    if let Some(error) = message.get("error").filter(|e| !e.is_null()) {
        let api_messages = error
            .pointer("/data/apiError/messages")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        return Err(ButlerdError::Rpc {
            method: method.to_string(),
            code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unknown error")
                .to_string(),
            api_messages,
        });
    }
    let result = match message.get_mut("result").map(Value::take) {
        Some(Value::Null) | None => json!({}),
        Some(result) => result,
    };
    serde_json::from_value(result).map_err(|_| ButlerdError::BadResponse(method.to_string()))
}

/// The cursor for the next page: `None` at the end (no cursor, a blank one,
/// or the same one again).
fn next_cursor(next: Option<String>, current: Option<&str>) -> Option<String> {
    next.filter(|n| !n.is_empty() && Some(n.as_str()) != current)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ProfileResult {
    profile: Option<Profile>,
}

impl ProfileResult {
    fn profile(self, method: &str) -> Result<Profile, ButlerdError> {
        self.profile
            .ok_or_else(|| ButlerdError::BadResponse(method.to_string()))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct QueueParams<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    cave_id: Option<&'a str>,
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    install_location_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    game: Option<&'a Game>,
    upload: &'a Upload,
    #[serde(skip_serializing_if = "Option::is_none")]
    build: Option<&'a Build>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile_id: Option<i64>,
}

/// `Install.Locations.Scan`'s result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScanResult {
    /// Folders with a receipt and no cave.
    pub num_found_items: i64,
    /// Caves butler saved.
    pub num_imported_items: i64,
}

/// One page of `Fetch.ProfileOwnedKeys`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnedKeysPage {
    pub items: Vec<DownloadKey>,
    pub next_cursor: Option<String>,
    pub stale: bool,
}

/// Every owned key ([`Client::fetch_all_owned_keys`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnedKeys {
    pub keys: Vec<DownloadKey>,
    pub stale: bool,
}

/// One page of `Fetch.ProfileCollections`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectionsPage {
    pub items: Vec<Collection>,
    pub next_cursor: Option<String>,
    pub stale: bool,
}

/// Every collection ([`Client::fetch_all_collections`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Collections {
    pub collections: Vec<Collection>,
    pub stale: bool,
}

/// One page of `Fetch.Collection.Games`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectionGamesPage {
    pub items: Vec<CollectionGame>,
    pub next_cursor: Option<String>,
    pub stale: bool,
}

/// Every game of a collection ([`Client::fetch_all_collection_games`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectionGames {
    pub games: Vec<CollectionGame>,
    pub stale: bool,
}

/// One page of `Fetch.Caves`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CavesPage {
    pub items: Vec<Cave>,
    pub next_cursor: Option<String>,
}

/// `Install.GetUploads`' result: the uploads for this OS, and those butler
/// filtered out (a Windows upload on Linux is offered from there).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Uploads {
    pub game: Option<Game>,
    pub uploads: Vec<Upload>,
    pub incompatible_uploads: Vec<Upload>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
    use tokio::net::TcpListener;

    const SECRET: &str = "FAKE-STORE-TOKEN-not-real";

    // -- pure parts ---------------------------------------------------------

    #[test]
    fn the_daemon_command_line_is_the_spike_one() {
        let config = DaemonConfig {
            butler: PathBuf::from("/tools/butler/butler"),
            db_dir: PathBuf::from("/data/stores/butler"),
            address: "http://127.0.0.1:9999".into(),
            grid_version: "0.9.18".into(),
            destiny_pid: 4242,
        };
        let args: Vec<String> = daemon_args(&config)
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        let db = Path::new("/data/stores/butler")
            .join("butler.db")
            .display()
            .to_string();
        assert_eq!(
            args,
            [
                "daemon",
                "--json",
                "--transport",
                "tcp",
                "--keep-alive",
                "--dbpath",
                db.as_str(),
                "--address",
                "http://127.0.0.1:9999",
                "--user-agent",
                "GRID/0.9.18",
                "--destiny-pid",
                "4242",
            ]
        );
        let default = DaemonConfig::new("b".into(), "d".into(), "1.0.0");
        assert_eq!(default.address, ITCH_ADDRESS);
        assert_eq!(default.destiny_pid, std::process::id());
    }

    #[test]
    fn the_listen_line_is_found_after_logs_and_garbage() {
        for other in [
            r#"{"type":"log","message":"hello","level":"info"}"#,
            "not json at all",
            "",
            "{broken",
            r#"{"type":42}"#,
            r#"["butlerd/listen-notification"]"#,
        ] {
            assert!(
                matches!(parse_listen_line(other), ListenLine::Other),
                "{other}"
            );
        }
        let line = format!(
            r#"{{"type":"butlerd/listen-notification","secret":"{SECRET}","tcp":{{"address":"127.0.0.1:54321"}},"time":1}}"#
        );
        let ListenLine::Ready(info) = parse_listen_line(&format!("{line}\n")) else {
            panic!("not ready");
        };
        assert_eq!(info.address, "127.0.0.1:54321");
        assert_eq!(wire_text(&info.secret), SECRET);
        assert!(!format!("{info:?}").contains(SECRET));
    }

    #[test]
    fn a_listen_line_without_secret_or_address_is_malformed() {
        for line in [
            r#"{"type":"butlerd/listen-notification","tcp":{"address":"127.0.0.1:1"}}"#,
            r#"{"type":"butlerd/listen-notification","secret":"","tcp":{"address":"127.0.0.1:1"}}"#,
            r#"{"type":"butlerd/listen-notification","secret":"FAKE-STORE-TOKEN-not-real"}"#,
            r#"{"type":"butlerd/listen-notification","secret":"FAKE-STORE-TOKEN-not-real","tcp":{}}"#,
        ] {
            assert!(
                matches!(parse_listen_line(line), ListenLine::Malformed),
                "{line}"
            );
        }
    }

    #[test]
    fn errors_name_the_method_and_butlers_words_only() {
        let error = decode::<Value>(
            "Profile.LoginWithAPIKey",
            Ok(
                json!({"jsonrpc":"2.0","id":3,"error":{"code":-32000,"message":"api error",
                "data":{"apiError":{"statusCode":403,"messages":["invalid key"]}}}}),
            ),
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Profile.LoginWithAPIKey failed: invalid key"
        );
        let store: StoreError = error.into();
        assert_eq!(store.to_string(), "invalid key");
        let plain = decode::<Value>("X", Ok(json!({"id":1,"error":{"code":5,"message":"nope"}})))
            .unwrap_err();
        assert!(matches!(plain, ButlerdError::Rpc { code: 5, .. }));
        assert_eq!(plain.to_string(), "X failed: nope");
    }

    #[test]
    fn the_next_cursor_ends_on_blank_or_repeat() {
        assert_eq!(next_cursor(Some("b".into()), Some("a")), Some("b".into()));
        assert_eq!(next_cursor(Some("a".into()), None), Some("a".into()));
        assert_eq!(next_cursor(Some(String::new()), None), None);
        assert_eq!(next_cursor(Some("a".into()), Some("a")), None);
        assert_eq!(next_cursor(None, Some("a")), None);
    }

    #[test]
    fn db_files_are_made_private() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path().join("butler");
        fs::create_dir_all(&dir).unwrap();
        for name in ["butler.db", "butler.db-wal", "butler.db-shm", "other.txt"] {
            fs::write(dir.join(name), "x").unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let set = |p: &Path, m: u32| fs::set_permissions(p, fs::Permissions::from_mode(m));
            set(&dir, 0o755).unwrap();
            for name in ["butler.db", "butler.db-wal", "butler.db-shm", "other.txt"] {
                set(&dir.join(name), 0o644).unwrap();
            }
        }
        secure_db_files(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&dir), 0o700);
            for name in ["butler.db", "butler.db-wal", "butler.db-shm"] {
                assert_eq!(mode(&dir.join(name)), 0o600, "{name}");
            }
            assert_eq!(mode(&dir.join("other.txt")), 0o644);
        }
    }

    // -- the fake butlerd ---------------------------------------------------

    struct FakeConn {
        reader: BufReader<OwnedReadHalf>,
        writer: OwnedWriteHalf,
    }

    impl FakeConn {
        async fn recv(&mut self) -> Option<Value> {
            let mut line = String::new();
            match self.reader.read_line(&mut line).await {
                Ok(0) | Err(_) => None,
                Ok(_) => Some(serde_json::from_str(&line).expect("one JSON object per line")),
            }
        }

        async fn expect(&mut self, method: &str) -> Value {
            let message = self.recv().await.expect("a request");
            assert_eq!(message["method"], method, "{message}");
            assert_eq!(message["jsonrpc"], "2.0");
            message
        }

        async fn send(&mut self, message: Value) {
            let mut line = message.to_string();
            line.push('\n');
            self.writer.write_all(line.as_bytes()).await.unwrap();
        }

        async fn reply(&mut self, request: &Value, result: Value) {
            self.send(json!({"jsonrpc":"2.0","id":request["id"],"result":result}))
                .await;
        }

        async fn notify(&mut self, method: &str, params: Value) {
            self.send(json!({"jsonrpc":"2.0","method":method,"params":params}))
                .await;
        }

        /// Answers `Meta.Authenticate` like butler's gated handler.
        async fn authenticate(&mut self) -> bool {
            let request = self.expect("Meta.Authenticate").await;
            if request["params"]["secret"] == SECRET {
                self.reply(&request, json!({"ok": true})).await;
                true
            } else {
                self.send(json!({"jsonrpc":"2.0","id":request["id"],
                    "error":{"code":-32603,"message":"Invalid secret"}}))
                    .await;
                false
            }
        }
    }

    async fn fake_butlerd<F, Fut>(script: F) -> (String, JoinHandle<()>)
    where
        F: FnOnce(FakeConn) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read, writer) = stream.into_split();
            let mut conn = FakeConn {
                reader: BufReader::new(read),
                writer,
            };
            if conn.authenticate().await {
                script(conn).await;
            }
        });
        (address, server)
    }

    async fn connected<F, Fut>(script: F) -> (Client, JoinHandle<()>)
    where
        F: FnOnce(FakeConn) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send,
    {
        let (address, server) = fake_butlerd(script).await;
        let client = Client::connect(&address, &SecretString::from(SECRET))
            .await
            .unwrap();
        (client, server)
    }

    // -- the client against it ----------------------------------------------

    #[tokio::test]
    async fn the_right_secret_authenticates_and_a_wrong_one_is_refused() {
        let (_client, server) = connected(|_conn| async {}).await;
        server.await.unwrap();

        let (address, server) = fake_butlerd(|_conn| async {}).await;
        let error = Client::connect(&address, &SecretString::from("not-the-secret"))
            .await
            .unwrap_err();
        assert!(matches!(error, ButlerdError::AuthRejected), "{error:?}");
        assert!(!error.to_string().contains("not-the-secret"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_call_gets_its_result() {
        let (client, server) = connected(|mut conn| async move {
            let request = conn.expect("Profile.List").await;
            conn.reply(
                &request,
                json!({"profiles":[{"id":3,"lastConnected":"x","user":{"id":3,"username":"frog"}}]}),
            )
            .await;
            let request = conn.expect("Install.Locations.Add").await;
            assert_eq!(request["params"], json!({"path":"/games/itch"}));
            conn.reply(&request, json!({})).await;
        })
        .await;
        let profiles = client.profile_list().await.unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].id, 3);
        assert_eq!(profiles[0].user.as_ref().unwrap().username, "frog");
        assert_eq!(
            client.install_locations_add("/games/itch").await.unwrap(),
            None
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn responses_out_of_order_reach_their_callers() {
        let (client, server) = connected(|mut conn| async move {
            let first = conn.recv().await.unwrap();
            let second = conn.recv().await.unwrap();
            let (list, forget) = if first["method"] == "Profile.List" {
                (first, second)
            } else {
                (second, first)
            };
            assert_eq!(forget["method"], "Profile.Forget");
            assert_eq!(forget["params"]["profileId"], 9);
            conn.reply(&forget, json!({"success": true})).await;
            conn.reply(&list, json!({"profiles":[{"id":9}]})).await;
        })
        .await;
        let (profiles, forgot) = tokio::join!(client.profile_list(), client.profile_forget(9));
        assert_eq!(profiles.unwrap()[0].id, 9);
        assert!(forgot.unwrap());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn install_perform_streams_its_notifications_including_a_late_one() {
        let (client, server) = connected(|mut conn| async move {
            // Before the call: nobody is listening, so this one is dropped.
            conn.notify("Progress", json!({"progress": 0.01})).await;
            let request = conn.expect("Install.Perform").await;
            assert_eq!(
                request["params"],
                json!({"id":"op-1","stagingFolder":"/games/itch/.staging/op-1"})
            );
            conn.notify(
                "TaskStarted",
                json!({"reason":"install","type":"download","totalSize":100}),
            )
            .await;
            conn.notify("Log", json!({"level":"info","message":"downloading"}))
                .await;
            conn.notify("Progress", json!({"progress":0.5,"eta":3.0,"bps":1000.0}))
                .await;
            conn.reply(&request, json!({"caveId":"cave-1","events":[]}))
                .await;
            tokio::time::sleep(Duration::from_millis(50)).await;
            conn.notify("TaskSucceeded", json!({"type":"install"}))
                .await;
            // Keep the connection open past the drain.
            let _ = conn.recv().await;
        })
        .await;
        let mut events = Vec::new();
        let cave = client
            .install_perform("op-1", "/games/itch/.staging/op-1", |e| events.push(e))
            .await
            .unwrap();
        assert_eq!(cave, "cave-1");
        assert_eq!(
            events,
            [
                InstallEvent::TaskStarted(TaskStarted {
                    reason: "install".into(),
                    kind: "download".into(),
                    total_size: 100,
                }),
                InstallEvent::Progress(Progress {
                    progress: 0.5,
                    eta: 3.0,
                    bps: 1000.0,
                }),
                InstallEvent::TaskSucceeded,
            ]
        );
        drop(client);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_request_from_butler_is_refused_so_it_never_hangs() {
        let (client, server) = connected(|mut conn| async move {
            let request = conn.expect("Install.Queue").await;
            assert_eq!(
                request["params"],
                json!({
                    "reason": "install",
                    "installLocationId": "loc-1",
                    "game": {"id":48,"url":"","title":"Frog","shortText":"","type":"default",
                        "classification":"game","coverUrl":"","stillCoverUrl":"",
                        "platforms":{"linux":"all"},"user":null},
                    "upload": {"id":7,"storage":"","host":"","filename":"frog.zip","displayName":"","size":0,
                        "channelName":"","build":null,"buildId":0,"type":"default","demo":false,
                        "preorder":false,"platforms":{}},
                    "profileId": 3,
                })
            );
            conn.send(
                json!({"jsonrpc":"2.0","id":0,"method":"PickUpload","params":{"uploads":[]}}),
            )
            .await;
            let answer = conn.recv().await.unwrap();
            assert_eq!(answer["id"], 0);
            assert_eq!(answer["error"]["code"], -32601);
            assert!(answer.get("method").is_none());
            conn.reply(
                &request,
                json!({"id":"op-1","caveId":"cave-1","installFolder":"/games/itch/frog",
                    "stagingFolder":"/games/itch/.staging/op-1","reason":"install"}),
            )
            .await;
            let request = conn.expect("Install.Queue").await;
            assert_eq!(request["params"]["caveId"], "cave-1");
            assert_eq!(request["params"]["reason"], "update");
            assert_eq!(request["params"]["build"]["id"], 12);
            assert!(request["params"].get("game").is_none());
            conn.reply(&request, json!({"id":"op-2","caveId":"cave-1"}))
                .await;
        })
        .await;
        let game = Game {
            id: 48,
            title: "Frog".into(),
            kind: "default".into(),
            classification: "game".into(),
            platforms: super::super::types::Platforms {
                linux: Some("all".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let upload = Upload {
            id: 7,
            filename: "frog.zip".into(),
            kind: "default".into(),
            ..Default::default()
        };
        let queued = client
            .install_queue(&game, &upload, None, "loc-1", 3)
            .await
            .unwrap();
        assert_eq!(queued.id, "op-1");
        assert_eq!(queued.staging_folder, "/games/itch/.staging/op-1");
        let build = Build {
            id: 12,
            ..Default::default()
        };
        let update = client
            .install_queue_update("cave-1", &upload, Some(&build))
            .await
            .unwrap();
        assert_eq!(update.id, "op-2");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_json_rpc_error_is_typed_and_never_carries_the_params() {
        let (client, server) = connected(|mut conn| async move {
            let request = conn.expect("Profile.LoginWithAPIKey").await;
            assert_eq!(request["params"], json!({"apiKey": SECRET}));
            conn.send(
                json!({"jsonrpc":"2.0","id":request["id"],"error":{"code":-32000,
                "message":"itch.io API error","data":{"apiError":{"statusCode":403,
                "messages":["invalid key"]}}}}),
            )
            .await;
        })
        .await;
        let error = client
            .profile_login_with_api_key(&SecretString::from(SECRET))
            .await
            .unwrap_err();
        match &error {
            ButlerdError::Rpc {
                method,
                code,
                message,
                api_messages,
            } => {
                assert_eq!(method, "Profile.LoginWithAPIKey");
                assert_eq!(*code, -32000);
                assert_eq!(message, "itch.io API error");
                assert_eq!(api_messages, &["invalid key".to_string()]);
            }
            other => panic!("{other:?}"),
        }
        assert!(!error.to_string().contains(SECRET));
        assert!(!format!("{error:?}").contains(SECRET));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn the_oauth_login_sends_the_pkce_values() {
        let (client, server) = connected(|mut conn| async move {
            let request = conn.expect("Profile.LoginWithOAuthCode").await;
            assert_eq!(
                request["params"],
                json!({"code":"FAKE-STORE-TOKEN-not-real-code",
                    "codeVerifier":"FAKE-STORE-TOKEN-not-real-verifier",
                    "redirectUri":"http://127.0.0.1:41275/itch/callback",
                    "clientId":"client"})
            );
            conn.reply(&request, json!({"profile":{"id":3},"cookie":{}}))
                .await;
        })
        .await;
        let profile = client
            .profile_login_with_oauth_code(
                &SecretString::from("FAKE-STORE-TOKEN-not-real-code"),
                &SecretString::from("FAKE-STORE-TOKEN-not-real-verifier"),
                "http://127.0.0.1:41275/itch/callback",
                "client",
            )
            .await
            .unwrap();
        assert_eq!(profile.id, 3);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_dropped_connection_fails_pending_and_later_calls() {
        let (client, server) = connected(|mut conn| async move {
            let _ = conn.expect("Profile.List").await;
            let _ = conn.expect("Install.Perform").await;
            drop(conn);
        })
        .await;
        assert!(!client.is_closed());
        let (list, perform) = tokio::join!(
            client.profile_list(),
            client.install_perform("op", "/s", |_| {})
        );
        assert!(matches!(list, Err(ButlerdError::Disconnected)), "{list:?}");
        assert!(
            matches!(perform, Err(ButlerdError::Disconnected)),
            "{perform:?}"
        );
        server.await.unwrap();
        assert!(client.is_closed());
        let later = client.profile_list().await;
        assert!(
            matches!(later, Err(ButlerdError::Disconnected)),
            "{later:?}"
        );
    }

    #[tokio::test]
    async fn a_call_past_its_timeout_fails_and_the_connection_lives_on() {
        let (client, server) = connected(|mut conn| async move {
            let slow = conn.expect("Slow.Method").await;
            let list = conn.expect("Profile.List").await;
            conn.reply(&slow, json!({})).await; // late: nobody waits
            conn.reply(&list, json!({"profiles":[]})).await;
        })
        .await;
        let error = client
            .call::<_, Value>("Slow.Method", &json!({}), Some(Duration::from_millis(50)))
            .await
            .unwrap_err();
        assert!(matches!(error, ButlerdError::Timeout(ref m) if m == "Slow.Method"));
        assert!(client.profile_list().await.unwrap().is_empty());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn owned_keys_are_paged_to_the_end() {
        let (client, server) = connected(|mut conn| async move {
            let pages = [
                (
                    None,
                    json!([{"id":1,"gameId":10},{"id":2,"gameId":20}]),
                    Some("c2"),
                    false,
                ),
                (Some("c2"), json!([{"id":3,"gameId":30}]), Some("c3"), true),
                (Some("c3"), json!([{"id":4,"gameId":40}]), None, false),
            ];
            for (cursor, items, next, stale) in pages {
                let request = conn.expect("Fetch.ProfileOwnedKeys").await;
                let params = &request["params"];
                assert_eq!(params["profileId"], 3);
                assert_eq!(params["fresh"], true);
                assert_eq!(params["limit"], PAGE_LIMIT);
                assert_eq!(params.get("cursor").and_then(Value::as_str), cursor);
                let mut result = json!({"items": items});
                if let Some(next) = next {
                    result["nextCursor"] = json!(next);
                }
                if stale {
                    result["stale"] = json!(true);
                }
                conn.reply(&request, result).await;
            }
            let request = conn.expect("Fetch.Caves").await;
            assert_eq!(request["params"]["filters"]["gameId"], 10);
            conn.reply(&request, json!({"items":[{"id":"cave-1"}],"nextCursor":""}))
                .await;
        })
        .await;
        let owned = client.fetch_all_owned_keys(3, true).await.unwrap();
        let ids: Vec<i64> = owned.keys.iter().map(|k| k.id).collect();
        assert_eq!(ids, [1, 2, 3, 4]);
        assert!(owned.stale);
        let caves = client.fetch_all_caves(Some(10)).await.unwrap();
        assert_eq!(caves.len(), 1);
        assert_eq!(caves[0].id, "cave-1");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn stale_collections_are_fetched_again_fresh_and_paged() {
        let (client, server) = connected(|mut conn| async move {
            // The cache: stale and empty.
            let request = conn.expect("Fetch.ProfileCollections").await;
            assert_eq!(request["params"]["profileId"], 3);
            assert_eq!(request["params"]["fresh"], false);
            conn.reply(&request, json!({"items": [], "stale": true}))
                .await;
            // Fresh, two pages.
            let request = conn.expect("Fetch.ProfileCollections").await;
            assert_eq!(request["params"]["fresh"], true);
            assert!(request["params"].get("cursor").is_none());
            conn.reply(
                &request,
                json!({"items":[{"id":1,"title":"A","gamesCount":2}],"nextCursor":"p2"}),
            )
            .await;
            let request = conn.expect("Fetch.ProfileCollections").await;
            assert_eq!(request["params"]["cursor"], "p2");
            assert_eq!(request["params"]["fresh"], true);
            conn.reply(&request, json!({"items":[{"id":2,"title":"B"}]}))
                .await;
        })
        .await;
        let collections = client.collections(3).await.unwrap();
        let ids: Vec<i64> = collections.iter().map(|c| c.id).collect();
        assert_eq!(ids, [1, 2]);
        assert_eq!(collections[0].games_count, 2);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn collection_games_use_the_cache_unless_stale_or_asked_fresh() {
        let (client, server) = connected(|mut conn| async move {
            // A current cache: one call, not fresh.
            let request = conn.expect("Fetch.Collection.Games").await;
            let params = &request["params"];
            assert_eq!(
                (
                    &params["profileId"],
                    &params["collectionId"],
                    &params["fresh"]
                ),
                (&json!(3), &json!(77), &json!(false))
            );
            assert_eq!(params["limit"], PAGE_LIMIT);
            conn.reply(
                &request,
                json!({"items":[{"collectionId":77,"gameId":5,"position":1,
                    "game":{"id":5,"title":"Frog"}}],"nextCursor":"c2"}),
            )
            .await;
            let request = conn.expect("Fetch.Collection.Games").await;
            assert_eq!(request["params"]["cursor"], "c2");
            conn.reply(&request, json!({"items":[{"gameId":6}],"nextCursor":""}))
                .await;
            // A stale cache: then fresh.
            let request = conn.expect("Fetch.Collection.Games").await;
            assert_eq!(request["params"]["fresh"], false);
            conn.reply(&request, json!({"items":[], "stale": true}))
                .await;
            let request = conn.expect("Fetch.Collection.Games").await;
            assert_eq!(request["params"]["fresh"], true);
            conn.reply(&request, json!({"items":[{"gameId":7}]})).await;
            // Asked fresh: straight to itch.io.
            let request = conn.expect("Fetch.Collection.Games").await;
            assert_eq!(request["params"]["fresh"], true);
            conn.reply(&request, json!({"items":[{"gameId":8}]})).await;
        })
        .await;
        let ids = |games: Vec<CollectionGame>| games.iter().map(|g| g.game_id).collect::<Vec<_>>();
        assert_eq!(
            ids(client.collection_games(3, 77, false).await.unwrap()),
            [5, 6]
        );
        assert_eq!(
            ids(client.collection_games(3, 77, false).await.unwrap()),
            [7]
        );
        assert_eq!(
            ids(client.collection_games(3, 77, true).await.unwrap()),
            [8]
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_scan_answers_confirm_import_and_nothing_else() {
        let (client, server) = connected(|mut conn| async move {
            let request = conn.expect("Install.Locations.Scan").await;
            assert_eq!(request["params"], json!({}));
            conn.notify(SCAN_YIELD, json!({"game":{"id":48,"title":"Frog"}}))
                .await;
            // Another server request during the scan is still refused.
            conn.send(json!({"jsonrpc":"2.0","id":0,"method":"PickUpload","params":{}}))
                .await;
            let answer = conn.recv().await.unwrap();
            assert_eq!(answer["id"], 0);
            assert_eq!(answer["error"]["code"], -32601);
            conn.send(json!({"jsonrpc":"2.0","id":1,"method":SCAN_CONFIRM_IMPORT,
                "params":{"numItems":1}}))
                .await;
            let answer = conn.recv().await.unwrap();
            assert_eq!(answer["id"], 1);
            assert_eq!(answer["result"], json!({"confirm": true}));
            assert!(answer.get("error").is_none());
            conn.reply(&request, json!({"numFoundItems":1,"numImportedItems":1}))
                .await;
            // After the scan, ConfirmImport is refused again.
            let request = conn.expect("Profile.List").await;
            conn.send(json!({"jsonrpc":"2.0","id":2,"method":SCAN_CONFIRM_IMPORT,
                "params":{"numItems":1}}))
                .await;
            let answer = conn.recv().await.unwrap();
            assert_eq!(answer["id"], 2);
            assert_eq!(answer["error"]["code"], -32601);
            conn.reply(&request, json!({"profiles":[]})).await;
        })
        .await;
        let mut found = Vec::new();
        let result = client
            .install_locations_scan(|game| found.push(game.map(|g| g.id)))
            .await
            .unwrap();
        assert_eq!(
            result,
            ScanResult {
                num_found_items: 1,
                num_imported_items: 1,
            }
        );
        assert_eq!(found, [Some(48)]);
        assert!(client.shared.state().answers.is_empty());
        assert!(client.profile_list().await.unwrap().is_empty());
        server.await.unwrap();
    }

    // -- spawning, against a stand-in script ---------------------------------

    #[cfg(unix)]
    fn stand_in(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("butler");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[cfg(unix)]
    async fn start_retrying(config: &DaemonConfig) -> Result<Daemon, ButlerdError> {
        // A freshly written script can be briefly "text file busy" while
        // another test thread forks.
        for _ in 0..20 {
            match Daemon::start(config).await {
                Err(ButlerdError::Spawn(_)) => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                other => return other,
            }
        }
        Daemon::start(config).await
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_daemon_starts_reads_its_listen_line_and_shuts_down() {
        use std::os::unix::fs::PermissionsExt;
        let (address, server) = fake_butlerd(|mut conn| async move {
            let request = conn.expect("Profile.List").await;
            conn.reply(&request, json!({"profiles":[]})).await;
            let request = conn.expect("Meta.Shutdown").await;
            conn.reply(&request, json!({})).await;
        })
        .await;
        let temp = tempfile::tempdir().unwrap();
        let db_dir = temp.path().join("stores").join("butler");
        fs::create_dir_all(&db_dir).unwrap();
        fs::write(db_dir.join("butler.db"), "").unwrap();
        fs::set_permissions(db_dir.join("butler.db"), fs::Permissions::from_mode(0o644)).unwrap();
        let script = stand_in(
            temp.path(),
            &format!(
                "echo 'not json'\n\
                 echo '{{\"type\":\"log\",\"message\":\"starting\"}}'\n\
                 echo '{{\"type\":\"butlerd/listen-notification\",\"secret\":\"{SECRET}\",\"tcp\":{{\"address\":\"{address}\"}}}}'\n\
                 echo '{{\"type\":\"log\",\"message\":\"more\"}}'\n\
                 exec sleep 1"
            ),
        );
        let config = DaemonConfig {
            address: "http://127.0.0.1:1".into(),
            ..DaemonConfig::new(script, db_dir.clone(), "0.0.0-test")
        };
        let daemon = start_retrying(&config).await.unwrap();
        assert!(daemon.client().profile_list().await.unwrap().is_empty());
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&db_dir), 0o700);
        assert_eq!(mode(&db_dir.join("butler.db")), 0o600);
        daemon.shutdown().await;
        server.await.unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_daemon_that_exits_or_garbles_its_listen_line_fails_clearly() {
        let temp = tempfile::tempdir().unwrap();
        let db_dir = temp.path().join("db");
        let script = stand_in(temp.path(), "echo '{\"type\":\"log\"}'\nexit 3");
        let config = DaemonConfig::new(script, db_dir.clone(), "0.0.0-test");
        let error = start_retrying(&config).await.unwrap_err();
        assert!(matches!(error, ButlerdError::ExitedEarly), "{error:?}");

        let temp = tempfile::tempdir().unwrap();
        let script = stand_in(
            temp.path(),
            "echo '{\"type\":\"butlerd/listen-notification\",\"tcp\":{\"address\":\"127.0.0.1:1\"}}'\nexec sleep 5",
        );
        let config = DaemonConfig::new(script, db_dir, "0.0.0-test");
        let error = start_retrying(&config).await.unwrap_err();
        assert!(matches!(error, ButlerdError::BadListenLine), "{error:?}");
    }

    #[test]
    fn a_scope_refusal_is_told_apart_from_other_refusals() {
        let rpc = |msgs: &[&str]| ButlerdError::Rpc {
            method: "Fetch.ProfileCollections".into(),
            code: 12000,
            message: "itch.io API error (403)".into(),
            api_messages: msgs.iter().map(|m| m.to_string()).collect(),
        };
        assert!(is_scope_refusal(&rpc(&[
            "api key does not permit `profile:collections`"
        ])));
        assert!(!is_scope_refusal(&rpc(&["invalid game"])));
        assert!(!is_scope_refusal(&rpc(&[])));
        assert!(!is_scope_refusal(&ButlerdError::Disconnected));
    }
}

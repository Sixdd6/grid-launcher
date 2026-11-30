//! itch.io sign-in: OAuth 2 authorization code with PKCE in the system
//! browser, the loopback callback on 127.0.0.1:41275, and the pasted API
//! key fallback. butler does the code exchange (`Profile.LoginWithOAuthCode
//! {code, codeVerifier, redirectUri, clientId}`), so GRID never sees the
//! itch token. See `docs/stores-itch-plan.md` ("User decisions").
//!
//! The authorize request follows itch's own sources (both at 2026-11-24):
//! `itchio/butler` `docs/launcher-integration.md` §4 "The OAuth + PKCE flow"
//! (a1ede3a) and the itch app's `src/main/reactors/login.ts` (8064e0c). The
//! endpoint is `https://itch.io/user/oauth` with the query parameters
//! `client_id`, `scope`, `redirect_uri`, `state`, `response_type=code`,
//! `code_challenge` and `code_challenge_method=S256`. itch redirects to
//! `redirect_uri?code=…&state=…`. The itch app asks for its first-party
//! scope `itch`; GRID asks for [`ITCH_SCOPES`].
//!
//! Secrets: the code verifier, the authorization code and a pasted API key
//! are held only as [`SecretString`]. Nothing here logs the callback's
//! path, query or any value from it, and no error carries one.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use secrecy::SecretString;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use super::{ITCH_CLIENT_ID, ITCH_REDIRECT_URI, ITCH_SCOPES};
use crate::stores::StoreError;

/// itch.io's OAuth authorize endpoint.
pub const ITCH_AUTHORIZE_URL: &str = "https://itch.io/user/oauth";

/// The loopback port of [`ITCH_REDIRECT_URI`].
pub const CALLBACK_PORT: u16 = 41275;

/// The path of [`ITCH_REDIRECT_URI`].
pub const CALLBACK_PATH: &str = "/itch/callback";

/// How long GRID waits for the browser by default: 5 minutes (the ItchStore
/// design, decision 4: the Steam wait's number; itch.io sets none).
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// How long one browser connection may take to send its request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// The most GRID reads of one request's head.
const MAX_REQUEST_BYTES: usize = 16 * 1024;

/// Why an itch.io sign-in step failed. The messages are the UI's words.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ItchAuthError {
    /// Another app holds 127.0.0.1:41275. The UI offers the API key.
    #[error("itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.")]
    PortBusy,
    /// The listener could not start for another reason.
    #[error(
        "GRID couldn\u{2019}t start the itch.io sign-in. Try again, or sign in with an API key."
    )]
    Listen,
    /// No random bytes for the verifier or the state.
    #[error("GRID couldn\u{2019}t start the itch.io sign-in. Try again.")]
    NoRandom,
    /// The user cancelled on itch.io (`error=access_denied`).
    #[error("You cancelled the itch.io sign-in.")]
    Denied,
    /// itch.io answered with another OAuth error.
    #[error("itch.io didn\u{2019}t allow the sign-in. Try again, or sign in with an API key.")]
    Refused,
    /// The callback's `state` is not this sign-in's.
    #[error("That itch.io sign-in didn\u{2019}t come from GRID. Try again.")]
    StateMismatch,
    /// The callback had no code, or could not be read.
    #[error("itch.io sent an answer GRID couldn\u{2019}t read. Try again.")]
    BadCallback,
    /// The browser did not come back in time.
    #[error("The itch.io sign-in took too long. Try again.")]
    TimedOut,
    /// GRID stopped waiting (the user closed the sign-in).
    #[error("itch.io sign-in cancelled.")]
    Cancelled,
    /// A blank pasted API key.
    #[error("Paste your itch.io API key.")]
    EmptyApiKey,
    /// A pasted API key with spaces or odd characters inside.
    #[error("That doesn\u{2019}t look like an itch.io API key. Copy it again from your itch.io settings.")]
    BadApiKey,
}

impl From<ItchAuthError> for StoreError {
    fn from(error: ItchAuthError) -> StoreError {
        StoreError::Refused(error.to_string())
    }
}

/// One sign-in attempt: the browser URL and what the callback and
/// `Profile.LoginWithOAuthCode` need. Debug redacts the verifier.
#[derive(Debug)]
pub struct ItchLogin {
    /// The authorize URL to open in the system browser.
    pub url: String,
    /// The `state` the callback must echo.
    pub state: String,
    /// The PKCE code verifier for `Profile.LoginWithOAuthCode`.
    pub verifier: SecretString,
}

fn random_bytes<const N: usize>() -> Result<[u8; N], ItchAuthError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|_| ItchAuthError::NoRandom)?;
    Ok(bytes)
}

/// A new PKCE code verifier (RFC 7636 §4.1): 32 random bytes as base64url
/// without padding, 43 characters of the unreserved set. Plain text only
/// until [`login_from`] wraps it.
fn new_verifier_text() -> Result<String, ItchAuthError> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes::<32>()?))
}

/// The S256 code challenge of a verifier (RFC 7636 §4.2):
/// `BASE64URL(SHA256(ASCII(verifier)))` without padding.
pub fn code_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// A new `state`: 16 random bytes as base64url (22 characters).
pub fn new_state() -> Result<String, ItchAuthError> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes::<16>()?))
}

/// The authorize URL on itch.io for GRID's client.
pub fn authorize_url(state: &str, challenge: &str) -> String {
    authorize_url_at(ITCH_AUTHORIZE_URL, state, challenge)
}

/// [`authorize_url`] against another endpoint (the e2e mock itch).
pub fn authorize_url_at(endpoint: &str, state: &str, challenge: &str) -> String {
    let mut url = url::Url::parse(endpoint)
        .unwrap_or_else(|_| url::Url::parse(ITCH_AUTHORIZE_URL).expect("a valid constant"));
    url.query_pairs_mut()
        .clear()
        .append_pair("client_id", ITCH_CLIENT_ID)
        .append_pair("scope", ITCH_SCOPES)
        .append_pair("redirect_uri", ITCH_REDIRECT_URI)
        .append_pair("response_type", "code")
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256");
    url.into()
}

/// A fresh verifier, state and authorize URL.
pub fn begin_login() -> Result<ItchLogin, ItchAuthError> {
    begin_login_at(ITCH_AUTHORIZE_URL)
}

/// [`begin_login`] against another endpoint (the e2e mock itch).
pub fn begin_login_at(endpoint: &str) -> Result<ItchLogin, ItchAuthError> {
    Ok(login_from(endpoint, new_verifier_text()?, new_state()?))
}

/// The login for a given verifier and state; the verifier is wrapped here,
/// after its challenge is taken.
fn login_from(endpoint: &str, verifier: String, state: String) -> ItchLogin {
    let url = authorize_url_at(endpoint, &state, &code_challenge(&verifier));
    ItchLogin {
        url,
        state,
        verifier: SecretString::from(verifier),
    }
}

/// A pasted itch.io API key, trimmed. Refuses a blank key and one with
/// whitespace, control or non-ASCII characters inside.
pub fn normalize_api_key(pasted: &str) -> Result<SecretString, ItchAuthError> {
    check_api_key(pasted).map(|key| SecretString::from(key.to_string()))
}

/// [`normalize_api_key`]'s check: the trimmed key, or why it is refused.
fn check_api_key(pasted: &str) -> Result<&str, ItchAuthError> {
    let key = pasted.trim();
    if key.is_empty() {
        return Err(ItchAuthError::EmptyApiKey);
    }
    if !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(ItchAuthError::BadApiKey);
    }
    Ok(key)
}

/// Equal strings, compared in time that depends only on their lengths.
fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// What one browser request to the listener means.
#[derive(Debug)]
enum Callback {
    /// The sign-in's authorization code.
    Code(SecretString),
    /// The sign-in failed; the flow ends.
    Failed(ItchAuthError),
    /// Not the callback (another path or method): answer 404, keep waiting.
    NotOurs,
}

/// What one request head means, the code wrapped as a secret.
fn parse_callback(head: &str, expected_state: &str) -> Callback {
    match read_callback(head, expected_state) {
        None => Callback::NotOurs,
        Some(Ok(code)) => Callback::Code(SecretString::from(code)),
        Some(Err(error)) => Callback::Failed(error),
    }
}

/// Reads a request's head (`GET <target> HTTP/1.1`) against
/// [`CALLBACK_PATH`] and `expected_state`: `None` when it is not the
/// callback, else the code or why the sign-in failed. The state is checked
/// first, then `error`, then `code`.
fn read_callback(head: &str, expected_state: &str) -> Option<Result<String, ItchAuthError>> {
    let line = head.lines().next().unwrap_or_default();
    let mut parts = line.split(' ');
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return None;
    };
    if method != "GET" || !target.starts_with('/') {
        return None;
    }
    let Ok(url) = url::Url::parse(&format!("http://127.0.0.1{target}")) else {
        return None;
    };
    if url.path() != CALLBACK_PATH {
        return None;
    }
    let (mut state, mut code, mut error) = (None, None, None);
    for (key, value) in url.query_pairs() {
        let slot = match key.as_ref() {
            "state" => &mut state,
            "code" => &mut code,
            "error" => &mut error,
            _ => continue,
        };
        if slot.is_none() {
            *slot = Some(value.into_owned());
        }
    }
    match state {
        Some(state) if constant_time_eq(&state, expected_state) => {}
        _ => return Some(Err(ItchAuthError::StateMismatch)),
    }
    Some(match (error.as_deref(), code) {
        (Some("access_denied"), _) => Err(ItchAuthError::Denied),
        (Some(_), _) => Err(ItchAuthError::Refused),
        (None, Some(code)) if !code.trim().is_empty() => Ok(code),
        (None, _) => Err(ItchAuthError::BadCallback),
    })
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The small page the browser shows after the callback.
fn page(title: &str, message: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>{title}</title><style>\
:root{{color-scheme:light dark;font-family:system-ui,sans-serif}}\
body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#f4f4f5;color:#18181b}}\
main{{max-width:28rem;padding:2rem;text-align:center}}h1{{font-size:1.4rem;margin:0 0 .75rem}}\
p{{margin:0;line-height:1.5}}\
@media (prefers-color-scheme:dark){{body{{background:#18181b;color:#f4f4f5}}}}\
</style></head><body><main><h1>{title}</h1><p>{message}</p></main></body></html>",
        title = html_escape(title),
        message = html_escape(message),
    )
}

fn response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
Content-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
Connection: close\r\n\r\n{body}",
        body.len()
    )
}

fn success_response() -> String {
    response(
        "200 OK",
        &page(
            "You\u{2019}re signed in",
            "You\u{2019}re signed in to itch.io. You can close this tab and return to GRID.",
        ),
    )
}

fn error_response(error: &ItchAuthError) -> String {
    let message = format!("{error} You can close this tab and return to GRID.");
    response("400 Bad Request", &page("itch.io sign-in failed", &message))
}

fn not_found_response() -> String {
    response(
        "404 Not Found",
        &page("Not found", "This page isn\u{2019}t part of GRID."),
    )
}

/// Reads one request head, up to its blank line or [`MAX_REQUEST_BYTES`].
/// `None` for a connection that closes or stalls first.
async fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let read = async {
        loop {
            if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= MAX_REQUEST_BYTES {
                return true;
            }
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return false,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
    };
    match tokio::time::timeout(REQUEST_TIMEOUT, read).await {
        Ok(true) => Some(String::from_utf8_lossy(&buf).into_owned()),
        _ => None,
    }
}

/// Answers one browser connection, and sends what it meant unless it was
/// not the callback.
async fn serve(mut stream: TcpStream, expected_state: Arc<str>, results: mpsc::Sender<Callback>) {
    let Some(head) = read_head(&mut stream).await else {
        return;
    };
    let outcome = parse_callback(&head, &expected_state);
    let reply = match &outcome {
        Callback::Code(_) => success_response(),
        Callback::Failed(error) => error_response(error),
        Callback::NotOurs => not_found_response(),
    };
    let _ = stream.write_all(reply.as_bytes()).await;
    let _ = stream.shutdown().await;
    if !matches!(outcome, Callback::NotOurs) {
        let _ = results.send(outcome).await;
    }
}

/// The loopback listener for the browser's callback. Bind it before opening
/// the browser, so a busy port is reported before itch.io is shown.
#[derive(Debug)]
pub struct CallbackListener {
    listener: TcpListener,
}

impl CallbackListener {
    /// Listens on exactly 127.0.0.1:[`CALLBACK_PORT`].
    pub async fn bind() -> Result<CallbackListener, ItchAuthError> {
        CallbackListener::bind_port(CALLBACK_PORT).await
    }

    /// Listens on 127.0.0.1:`port` (0 for any free port, in tests).
    pub(crate) async fn bind_port(port: u16) -> Result<CallbackListener, ItchAuthError> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        match TcpListener::bind(addr).await {
            Ok(listener) => Ok(CallbackListener { listener }),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
                ) =>
            {
                Err(ItchAuthError::PortBusy)
            }
            Err(_) => Err(ItchAuthError::Listen),
        }
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.listener.local_addr().map_or(0, |addr| addr.port())
    }

    /// Waits for `GET /itch/callback?code=…&state=…` and returns the code.
    /// Other paths get a 404 and the wait goes on. Ends with
    /// [`ItchAuthError::TimedOut`] after `timeout`, and with
    /// [`ItchAuthError::Cancelled`] when `cancel` completes. The listener
    /// closes when this returns.
    pub async fn wait(
        self,
        expected_state: &str,
        timeout: Duration,
        cancel: impl Future<Output = ()>,
    ) -> Result<SecretString, ItchAuthError> {
        let expected: Arc<str> = Arc::from(expected_state);
        let (send, mut results) = mpsc::channel::<Callback>(4);
        let listener = self.listener;
        let wait = async {
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        if let Ok((stream, _)) = accepted {
                            tokio::spawn(serve(stream, expected.clone(), send.clone()));
                        }
                    }
                    Some(outcome) = results.recv() => match outcome {
                        Callback::Code(code) => return Ok(code),
                        Callback::Failed(error) => return Err(error),
                        Callback::NotOurs => {}
                    },
                }
            }
        };
        tokio::select! {
            result = tokio::time::timeout(timeout, wait) => {
                result.unwrap_or(Err(ItchAuthError::TimedOut))
            }
            () = cancel => Err(ItchAuthError::Cancelled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAKE: &str = "FAKE-STORE-TOKEN-not-real";

    #[test]
    fn the_challenge_matches_rfc_7636_appendix_b() {
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn verifiers_and_states_are_random_and_well_formed() {
        let a = new_verifier_text().unwrap();
        assert_eq!(a.len(), 43);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)));
        assert_ne!(a, new_verifier_text().unwrap());
        let state = new_state().unwrap();
        assert_eq!(state.len(), 22);
        assert_ne!(state, new_state().unwrap());
        assert!(begin_login().is_ok());
    }

    #[test]
    fn the_authorize_url_has_itchs_parameters() {
        let url = url::Url::parse(&authorize_url("st-1", "ch-2")).unwrap();
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("itch.io"));
        assert_eq!(url.path(), "/user/oauth");
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let get = |k: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("client_id"), Some(ITCH_CLIENT_ID));
        assert_eq!(
            get("scope"),
            Some("profile:me profile:owned game:view:uploads")
        );
        assert_eq!(
            get("redirect_uri"),
            Some("http://127.0.0.1:41275/itch/callback")
        );
        assert_eq!(get("response_type"), Some("code"));
        assert_eq!(get("state"), Some("st-1"));
        assert_eq!(get("code_challenge"), Some("ch-2"));
        assert_eq!(get("code_challenge_method"), Some("S256"));
        assert_eq!(pairs.len(), 7);

        let mock = authorize_url_at("http://127.0.0.1:9/user/oauth", "s", "c");
        assert!(mock.starts_with("http://127.0.0.1:9/user/oauth?client_id="));
    }

    #[test]
    fn a_login_carries_the_verifiers_challenge_and_hides_it() {
        let login = login_from(ITCH_AUTHORIZE_URL, FAKE.to_string(), "st".to_string());
        let url = url::Url::parse(&login.url).unwrap();
        let get = |k: &str| {
            url.query_pairs()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.into_owned())
        };
        assert_eq!(get("code_challenge"), Some(code_challenge(FAKE)));
        assert_eq!(get("state").as_deref(), Some("st"));
        assert_eq!(login.state, "st");
        assert!(!login.url.contains(FAKE));
        assert!(!format!("{login:?}").contains(FAKE));
    }

    fn get(target: &str) -> String {
        format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:41275\r\n\r\n")
    }

    #[test]
    fn a_good_callback_gives_the_code() {
        let head = get(&format!("/itch/callback?code={FAKE}&state=abc"));
        assert_eq!(read_callback(&head, "abc"), Some(Ok(FAKE.to_string())));
        let head = get("/itch/callback?state=abc&code=a%2Bb&code=second");
        assert_eq!(read_callback(&head, "abc"), Some(Ok("a+b".to_string())));
        let head = get(&format!("/itch/callback?code={FAKE}&state=abc"));
        assert!(matches!(parse_callback(&head, "abc"), Callback::Code(_)));
    }

    #[test]
    fn a_bad_callback_ends_the_flow() {
        let failed = |target: &str| read_callback(&get(target), "abc").unwrap().unwrap_err();
        assert_eq!(
            failed(&format!("/itch/callback?code={FAKE}&state=abd")),
            ItchAuthError::StateMismatch
        );
        assert_eq!(
            failed(&format!("/itch/callback?code={FAKE}&state=ab")),
            ItchAuthError::StateMismatch
        );
        assert_eq!(
            failed(&format!("/itch/callback?code={FAKE}")),
            ItchAuthError::StateMismatch
        );
        assert_eq!(
            failed("/itch/callback?error=access_denied&state=abc"),
            ItchAuthError::Denied
        );
        assert_eq!(
            failed("/itch/callback?error=access_denied&state=nope"),
            ItchAuthError::StateMismatch
        );
        assert_eq!(
            failed("/itch/callback?error=server_error&state=abc"),
            ItchAuthError::Refused
        );
        assert_eq!(
            failed("/itch/callback?state=abc"),
            ItchAuthError::BadCallback
        );
        assert_eq!(
            failed("/itch/callback?state=abc&code="),
            ItchAuthError::BadCallback
        );
        let head = get("/itch/callback?error=access_denied&state=abc");
        assert!(matches!(
            parse_callback(&head, "abc"),
            Callback::Failed(ItchAuthError::Denied)
        ));
    }

    #[test]
    fn other_requests_are_not_the_callback() {
        for head in [
            get("/favicon.ico"),
            get("/"),
            get("/itch/callback/x?code=a&state=abc"),
            format!("POST /itch/callback?code={FAKE}&state=abc HTTP/1.1\r\n\r\n"),
            "garbage".to_string(),
            String::new(),
        ] {
            assert_eq!(read_callback(&head, "abc"), None, "{head}");
            assert!(matches!(parse_callback(&head, "abc"), Callback::NotOurs));
        }
    }

    #[test]
    fn errors_and_pages_carry_no_secret() {
        let head = get(&format!("/itch/callback?code={FAKE}&state=abc"));
        assert!(!format!("{:?}", parse_callback(&head, "abc")).contains(FAKE));
        for error in [ItchAuthError::StateMismatch, ItchAuthError::Denied] {
            assert!(!error_response(&error).contains(FAKE));
        }
        assert!(success_response().contains("close this tab and return to GRID"));
        let store: StoreError = ItchAuthError::PortBusy.into();
        assert!(store.to_string().contains("port 41275"));
        assert_eq!(html_escape("<a&\"b\">"), "&lt;a&amp;&quot;b&quot;&gt;");
    }

    #[test]
    fn a_pasted_key_is_trimmed_and_checked() {
        assert_eq!(check_api_key(&format!("  {FAKE}\n")), Ok(FAKE));
        assert_eq!(check_api_key("  \t\n"), Err(ItchAuthError::EmptyApiKey));
        assert_eq!(check_api_key(""), Err(ItchAuthError::EmptyApiKey));
        assert_eq!(check_api_key("abc def"), Err(ItchAuthError::BadApiKey));
        assert_eq!(check_api_key("abc\u{e9}"), Err(ItchAuthError::BadApiKey));
        let key = normalize_api_key(&format!(" {FAKE} ")).unwrap();
        assert!(!format!("{key:?}").contains(FAKE));
        assert_eq!(
            normalize_api_key(" ").unwrap_err(),
            ItchAuthError::EmptyApiKey
        );
    }

    async fn send(port: u16, target: &str) -> String {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        stream.write_all(get(target).as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        answer
    }

    #[tokio::test]
    async fn the_listener_returns_the_code_and_404s_other_paths() {
        let listener = CallbackListener::bind_port(0).await.unwrap();
        let port = listener.port();
        assert_ne!(port, 0);
        let wait = tokio::spawn(async move {
            listener
                .wait("st", Duration::from_secs(10), std::future::pending())
                .await
        });
        // A browser preconnect that never sends must not block the rest.
        let _idle = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let other = send(port, "/favicon.ico").await;
        assert!(other.starts_with("HTTP/1.1 404"));
        let ok = send(port, &format!("/itch/callback?code={FAKE}&state=st")).await;
        assert!(ok.starts_with("HTTP/1.1 200 OK"), "{ok}");
        assert!(ok.contains("return to GRID"));
        assert!(!ok.contains(FAKE));
        assert!(wait.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn the_listener_reports_a_denied_sign_in() {
        let listener = CallbackListener::bind_port(0).await.unwrap();
        let port = listener.port();
        let wait = tokio::spawn(async move {
            listener
                .wait("st", Duration::from_secs(10), std::future::pending())
                .await
        });
        let page = send(port, "/itch/callback?error=access_denied&state=st").await;
        assert!(page.starts_with("HTTP/1.1 400"));
        assert!(page.contains("You cancelled the itch.io sign-in."));
        assert_eq!(wait.await.unwrap().unwrap_err(), ItchAuthError::Denied);
    }

    #[tokio::test]
    async fn the_listener_times_out_and_cancels() {
        let listener = CallbackListener::bind_port(0).await.unwrap();
        let result = listener
            .wait("st", Duration::from_millis(50), std::future::pending())
            .await;
        assert_eq!(result.unwrap_err(), ItchAuthError::TimedOut);

        let listener = CallbackListener::bind_port(0).await.unwrap();
        let port = listener.port();
        let result = listener
            .wait("st", Duration::from_secs(10), std::future::ready(()))
            .await;
        assert_eq!(result.unwrap_err(), ItchAuthError::Cancelled);
        // The port is free again once the wait ends.
        CallbackListener::bind_port(port).await.unwrap();
    }

    #[tokio::test]
    async fn a_busy_port_is_its_own_error() {
        let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = held.local_addr().unwrap().port();
        assert_eq!(
            CallbackListener::bind_port(port).await.unwrap_err(),
            ItchAuthError::PortBusy
        );
    }
}

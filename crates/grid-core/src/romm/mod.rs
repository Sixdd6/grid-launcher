pub mod achievements;
mod cloud;
pub mod collections;
pub mod discover;
mod error;
mod play_sessions;
pub use achievements::{AchievementsView, RaUsernameSync};
pub use cloud::is_sync_channel_lock;
pub use collections::{CollectionKind, RommCollection, RommCollections};
pub use error::RommError;
pub use play_sessions::{play_sessions_body, IngestResult, IngestStatus, PlaySessionEntry};

use crate::secrets::Credential;
use base64::Engine;
use futures_util::{StreamExt, TryStreamExt};
use secrecy::ExposeSecret;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
}

/// Upper bound on establishing a connection to the server.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// Longest gap between two received bytes before a request is abandoned.
/// This replaces a total-request timeout, which would cut every download
/// off at a fixed wall-clock time regardless of progress.
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

pub struct RommClient {
    http: reqwest::Client,
    /// Base URL with any trailing slash trimmed. Kept as a string (not a
    /// parsed `Url`) so that `endpoint()` can concatenate it with a path
    /// verbatim — `Url::join` would silently drop a base subpath (e.g. a
    /// server hosted at `https://host/romm`) because a leading-slash path
    /// resets a join to the URL's origin root.
    base: String,
    /// Prebuilt Authorization header value. Held as a reqwest HeaderValue
    /// marked sensitive so reqwest's own debug output redacts it.
    auth: reqwest::header::HeaderValue,
    /// Called on every 401 this client sees. `SessionManager` installs it on
    /// the live client only (never on a connect probe) and makes it act once
    /// per session; see `session::SessionManager::set_unauthorized_hook`.
    on_unauthorized: Option<UnauthorizedHook>,
}

/// What a client calls when the server answers 401. Takes no arguments, so
/// nothing about the request (and never the credential) can reach it.
pub(crate) type UnauthorizedHook = std::sync::Arc<dyn Fn() + Send + Sync>;

/// Removes any `user:pass@` from a server URL, leaving everything else
/// (scheme, host, port, subpath, trailing-slash shape) as typed. Unparsable
/// input and URLs without userinfo are returned verbatim.
///
/// A server URL typed with embedded credentials must never leak `user:pass@`
/// into stored config, `SessionState`, or the image/screenshot/fanart URLs
/// this crate resolves — and the userinfo netloc would also make
/// `images::urls::filter_to_server_host` reject every absolute image URL.
/// The Authorization header is the only credential channel this client uses.
pub fn strip_userinfo(url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(url) else {
        return url.to_string();
    };
    if parsed.username().is_empty() && parsed.password().is_none() {
        return url.to_string();
    }
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    // `Url` always serializes a path, so a bare `https://host` grows a
    // trailing slash; keep the caller's shape so a stripped base concatenates
    // with a `/path` exactly like an untouched one.
    if url.ends_with('/') {
        parsed.as_str().to_string()
    } else {
        parsed.as_str().trim_end_matches('/').to_string()
    }
}

impl RommClient {
    /// The ONLY place (besides KeyringStore serialization) where a secret is
    /// exposed. Builds the Authorization header value once.
    pub fn new(base_url: &str, cred: Credential) -> Result<Self, RommError> {
        Self::with_read_timeout(base_url, cred, READ_TIMEOUT)
    }

    /// Like [`new`](Self::new) with an explicit inactivity limit. The
    /// client never applies a total-request timeout: a multi-gigabyte ROM
    /// download must be allowed to run as long as bytes keep arriving, so
    /// only connecting and each individual read are bounded.
    pub(crate) fn with_read_timeout(
        base_url: &str,
        cred: Credential,
        read_timeout: std::time::Duration,
    ) -> Result<Self, RommError> {
        let stripped = strip_userinfo(base_url);
        let parsed = url::Url::parse(&stripped).map_err(|_| RommError::InvalidUrl)?;
        let base = parsed.as_str().trim_end_matches('/').to_string();
        let raw = match &cred {
            Credential::Token(t) => format!("Bearer {}", t.expose_secret()),
            Credential::Basic { username, password } => {
                let joined = format!("{username}:{}", password.expose_secret());
                format!(
                    "Basic {}",
                    base64::engine::general_purpose::STANDARD.encode(joined)
                )
            }
        };
        let mut auth =
            reqwest::header::HeaderValue::from_str(&raw).map_err(|_| RommError::InvalidUrl)?;
        auth.set_sensitive(true);
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(read_timeout)
            .build()
            .map_err(|e| RommError::Connection(e.to_string()))?;
        Ok(Self {
            http,
            base,
            auth,
            on_unauthorized: None,
        })
    }

    pub(crate) fn set_unauthorized_hook(&mut self, hook: UnauthorizedHook) {
        self.on_unauthorized = Some(hook);
    }

    /// The error for an auth-failure status, or `None` for any other status.
    /// 401 means the credential is dead and also fires the unauthorized
    /// hook; 403 means it lacks permission and does not.
    fn auth_error(&self, status: reqwest::StatusCode) -> Option<RommError> {
        match status {
            reqwest::StatusCode::UNAUTHORIZED => {
                if let Some(hook) = &self.on_unauthorized {
                    hook();
                }
                Some(RommError::Unauthorized)
            }
            reqwest::StatusCode::FORBIDDEN => Some(RommError::Forbidden),
            _ => None,
        }
    }

    /// Appends `path` to the base URL verbatim, preserving any base subpath
    /// (see the `base` field doc for why this can't use `Url::join`).
    fn endpoint(&self, path: &str) -> Result<url::Url, RommError> {
        if !path.starts_with('/') {
            return Err(RommError::InvalidUrl);
        }
        let combined = format!("{}{path}", self.base);
        url::Url::parse(&combined).map_err(|_| RommError::InvalidUrl)
    }

    pub(crate) async fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T, RommError> {
        let resp = self.get_response(path, query).await?;
        resp.json::<T>()
            .await
            .map_err(|e| RommError::Decode(e.without_url().to_string()))
    }

    /// Status-checked GET returning the raw response for streaming (or for
    /// `get_json` to decode). 401 maps to `Unauthorized`, 403 to `Forbidden`
    /// (see `auth_error`); any other non-2xx maps to `Http` with a body
    /// excerpt — the body is consumed here so callers never see the excerpt
    /// logic duplicated.
    pub(crate) async fn get_response(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<reqwest::Response, RommError> {
        let resp = self
            .http
            .get(self.endpoint(path)?)
            .query(query)
            .header(reqwest::header::AUTHORIZATION, self.auth.clone())
            .send()
            .await
            .map_err(|e| RommError::Connection(e.without_url().to_string()))?;
        let status = resp.status();
        if let Some(e) = self.auth_error(status) {
            return Err(e);
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(RommError::Http {
                status: status.as_u16(),
                excerpt: error::excerpt(&body),
            });
        }
        Ok(resp)
    }

    /// The server's base URL, as this client requests it: never with
    /// userinfo ([`strip_userinfo`] ran in [`Self::new`]), no trailing slash.
    pub fn server_url(&self) -> &str {
        &self.base
    }

    pub async fn connect(&self) -> Result<UserInfo, RommError> {
        self.get_json("/api/users/me", &[]).await
    }

    /// `path_or_url` is either a server-relative `/path` or an absolute
    /// `http(s)://` URL (host filtering happens before this is called — see
    /// `images::urls`).
    fn target(&self, path_or_url: &str) -> Result<url::Url, RommError> {
        if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
            url::Url::parse(path_or_url).map_err(|_| RommError::InvalidUrl)
        } else {
            self.endpoint(path_or_url)
        }
    }

    /// Bytes plus the response Content-Type (empty when absent). Accepts a
    /// server-relative `/path` or an absolute same-host URL (host filtering
    /// happens before this is called — see images::urls). Same 401/403
    /// mapping (`auth_error`) as every other method.
    ///
    /// Task 11 fix: this used to skip the 401/403 auth mapping
    /// that `get_response` applies, so a save/cover download against an
    /// expired token surfaced as a generic `Http{401,..}` instead of the
    /// dedicated auth error every other client method returns. Bytes
    /// endpoints (save content, relative download candidates, covers)
    /// now match that mapping exactly.
    pub async fn get_bytes_with_type(
        &self,
        path_or_url: &str,
    ) -> Result<(Vec<u8>, String), RommError> {
        let resp = self
            .http
            .get(self.target(path_or_url)?)
            .header(reqwest::header::AUTHORIZATION, self.auth.clone())
            .send()
            .await
            .map_err(|e| RommError::Connection(e.without_url().to_string()))?;
        let status = resp.status();
        if let Some(e) = self.auth_error(status) {
            return Err(e);
        }
        if !status.is_success() {
            return Err(RommError::Http {
                status: status.as_u16(),
                excerpt: String::new(),
            });
        }
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| RommError::Connection(e.without_url().to_string()))?
            .to_vec();
        Ok((bytes, content_type))
    }

    pub async fn get_bytes(&self, path: &str) -> Result<Vec<u8>, RommError> {
        self.get_bytes_with_type(path).await.map(|(b, _)| b)
    }
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct Platform {
    pub id: i64,
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub rom_count: i64,
    /// User-set name from RomM's platform settings; `None`/empty when unset.
    #[serde(default)]
    pub custom_name: Option<String>,
    /// What RomM's web UI shows: the custom name when set, else `name`.
    /// Read-only on the wire; older servers omit it (then it is empty).
    #[serde(default)]
    pub display_name: String,
}

impl Platform {
    /// The label the UI shows — `display_name`, else `name`, else `slug`
    /// (`grid_launcher/server/catalog.py`, docs/porting/01-romm-api.md:147).
    pub fn label(&self) -> &str {
        if !self.display_name.is_empty() {
            &self.display_name
        } else if !self.name.is_empty() {
            &self.name
        } else {
            &self.slug
        }
    }
}

/// Sorts platforms the way every platform list shows them: by [`Platform::label`],
/// ignoring case, then by the label as written so the order is total.
pub fn sort_by_label(platforms: &mut [Platform]) {
    platforms.sort_by(|a, b| {
        a.label()
            .to_lowercase()
            .cmp(&b.label().to_lowercase())
            .then_with(|| a.label().cmp(b.label()))
    });
}

/// One firmware file the server offers for a platform. The wire schema
/// carries more fields (`crc_hash`, `sha1_hash`, ...) this crate does not
/// read; `#[serde(default)]` on the rest means an item missing one still
/// decodes rather than being dropped by [`RommClient::firmware`]'s lenient
/// per-item filter — only a missing/non-integer `id` drops an item.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FirmwareRecord {
    pub id: i64,
    #[serde(default)]
    pub file_name: String,
    /// The file's size as the server states it; `0` when unstated. A
    /// download of any other size is rejected
    /// (`firmware::verify_download`, as Argosy does).
    #[serde(default)]
    pub file_size_bytes: u64,
    /// The file's MD5 as the server states it (lower-case hex); `""` when
    /// unstated. A download that hashes differently is rejected.
    #[serde(default)]
    pub md5_hash: String,
    /// The server's own word that the file is gone from its disk. Such a
    /// record cannot be downloaded (the content route answers 404), so
    /// [`RommClient::firmware`] drops it.
    #[serde(default)]
    pub missing_from_fs: bool,
}

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
pub struct GameSummary {
    pub id: i64,
    pub name: String,
    pub platform_id: i64,
    /// Server-relative cover path (small variant), when present.
    #[serde(rename = "path_cover_small")]
    pub cover_path: Option<String>,
    /// Server-relative cover path (large variant), when present.
    #[serde(rename = "path_cover_large")]
    pub cover_large_path: Option<String>,
    /// Already resolved + host-filtered absolute screenshot URLs, in source
    /// order — the same `screenshot_urls_from_payload` output `RomDetail`
    /// carries, read from the LIST payload so the Server grid's background
    /// art has screenshots without a per-card detail fetch.
    #[serde(default)]
    pub screenshot_urls: Vec<String>,
    /// Already resolved + host-filtered absolute fanart URLs
    /// (`fanart_urls_from_payload`). Usually empty: most servers have no
    /// fanart, which is why the background falls back to screenshots.
    #[serde(default)]
    pub fanart_urls: Vec<String>,
    /// The server's platform label (`platform_display_name`), empty when the
    /// payload has none. The Server search box matches it.
    #[serde(default)]
    pub platform_display_name: String,
    /// Genres for the Server search box: `metadatum.genres`, or — when that is
    /// empty — the provider blocks' genres (see `genres_from_payload`).
    #[serde(default)]
    pub genres: Vec<String>,
    /// When the game reached the server (`created_at`), verbatim ISO 8601
    /// (e.g. `2026-11-06T07:42:09+00:00`); `""` when the payload has none.
    /// Server › Discover's Recently added sorts and dates by it.
    #[serde(default)]
    pub created_at: String,
    /// The game's first release date in **seconds** since the epoch
    /// (`metadatum.first_release_date`, which RomM sends in milliseconds; see
    /// [`release_date_seconds`]). `None` when the server has no date.
    #[serde(default)]
    pub first_release_date: Option<i64>,
    /// The game's clear logo (ScreenScraper's `ss_metadata.logo_path`, else
    /// `logo_url`), resolved and host-filtered like the screenshot URLs;
    /// `""` when the server has none on its own host.
    #[serde(default)]
    pub logo_url: String,
    /// The ROM's size on the server's disk (`fs_size_bytes`), all its files
    /// together; `0` when the payload has none. The Server select bar sums
    /// it ("3 selected · 4.2 GB").
    #[serde(default)]
    pub fs_size_bytes: i64,
    /// The largest single file of the game (see
    /// [`largest_file_from_payload`]); `None` when the payload carries no
    /// `files` list, which `/api/roms` sends only with `with_files=true`
    /// ([`RommClient::games_with_files`]). The backup dialog warns with it
    /// about files too big for FAT32; an unknown size is never read as the
    /// whole game's.
    #[serde(default)]
    pub largest_file_bytes: Option<i64>,
}

/// An integer field of a payload, lenient: absent, null or a non-number is
/// `None`; a float is truncated.
fn lenient_i64(value: Option<&serde_json::Value>) -> Option<i64> {
    let value = value?;
    value.as_i64().or_else(|| value.as_f64().map(|f| f as i64))
}

/// The largest `file_size_bytes` among a `SimpleRomSchema` entry's
/// top-level game files (`is_top_level` true, `category` null or `"game"`):
/// the files an install downloads. When no file qualifies (the server
/// lists only nested or categorized files) the largest of every file is
/// taken instead, so the FAT32 check errs on the safe side. A missing or
/// malformed `files` list is `None` (unknown, not zero); an entry without a
/// size counts as `0`.
fn largest_file_from_payload(payload: &serde_json::Value) -> Option<i64> {
    let files = payload.get("files")?.as_array()?;
    let size = |file: &serde_json::Value| lenient_i64(file.get("file_size_bytes")).unwrap_or(0);
    let is_game = |file: &serde_json::Value| {
        let top_level = file
            .get("is_top_level")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let category = file.get("category").and_then(|v| v.as_str()).unwrap_or("");
        top_level && (category.is_empty() || category.eq_ignore_ascii_case("game"))
    };
    files
        .iter()
        .filter(|file| is_game(file))
        .map(size)
        .max()
        .or_else(|| files.iter().map(size).max())
        .map(|largest| largest.max(0))
        .or(Some(0))
}

/// `metadatum.first_release_date` of a list payload, in seconds. Lenient: a
/// missing block, a null or a non-number is `None`; a float is truncated.
fn release_date_from_payload(payload: &serde_json::Value) -> Option<i64> {
    let raw = payload.get("metadatum")?.get("first_release_date")?;
    let value = raw.as_i64().or_else(|| raw.as_f64().map(|f| f as i64))?;
    Some(release_date_seconds(value))
}

/// The game's clear logo: `ss_metadata.logo_path` (served from the server's
/// own resources), else `ss_metadata.logo_url`, each through `resolver`. A
/// URL on another host resolves to `""` and the next one is tried.
fn logo_url_from_payload(payload: &serde_json::Value, resolver: &dyn Fn(&str) -> String) -> String {
    let Some(block) = payload.get("ss_metadata") else {
        return String::new();
    };
    ["logo_path", "logo_url"]
        .iter()
        .filter_map(|key| block.get(*key).and_then(|v| v.as_str()))
        .map(resolver)
        .find(|url| !url.is_empty())
        .unwrap_or_default()
}

/// Genres of a `SimpleRomSchema` entry. RomM's merged `metadatum.genres` wins.
/// When it is empty the provider blocks supply them in the order the previous
/// app used (`server/metadata.py`): launchbox, screenscraper, igdb, mobygames,
/// merged case-insensitively without duplicates. Lenient: a block that is
/// null, or a `genres` value that is not a list of strings, contributes
/// nothing instead of failing the page.
fn genres_from_payload(payload: &serde_json::Value) -> Vec<String> {
    let list = |block: &str| -> Vec<String> {
        payload
            .get(block)
            .and_then(|b| b.get("genres"))
            .and_then(|g| g.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let merged = list("metadatum");
    if !merged.is_empty() {
        return merged;
    }
    let mut out: Vec<String> = Vec::new();
    for block in [
        "launchbox_metadata",
        "ss_metadata",
        "igdb_metadata",
        "moby_metadata",
    ] {
        for genre in list(block) {
            if !out.iter().any(|g| g.to_lowercase() == genre.to_lowercase()) {
                out.push(genre);
            }
        }
    }
    out
}

/// Wire shape of a `SimpleRomSchema` entry. `name` is nullable server-side
/// (unidentified/filesystem-only ROMs commonly have no matched name) — kept
/// as `Option<String>` here rather than on the public `GameSummary` so the
/// pinned public interface (`name: String`) never fails to decode a real
/// library page. `fs_name_no_ext` is the fallback, mirroring the existing
/// Python client (`grid_launcher/server/catalog.py:284`:
/// `item.get("name") or item.get("fs_name_no_ext")`).
#[derive(Deserialize)]
struct RawGameSummary {
    id: i64,
    name: Option<String>,
    #[serde(default)]
    fs_name_no_ext: Option<String>,
    platform_id: i64,
    #[serde(rename = "path_cover_small")]
    cover_path: Option<String>,
    #[serde(rename = "path_cover_large", default)]
    cover_large_path: Option<String>,
    #[serde(default)]
    platform_display_name: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    /// Every field not named above — the screenshot and fanart sources
    /// (`merged_screenshots`, `ss_metadata`, `gamelist_metadata`, …) and the
    /// genre sources (`metadatum`, provider blocks) are read from here,
    /// exactly as `RawRomDetail` does it.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

impl RawGameSummary {
    /// `base_url` is needed because a screenshot/fanart path is server
    /// relative and must be resolved and host-filtered before it leaves this
    /// crate — which is why this is a method rather than the `From` impl it
    /// replaces.
    fn into_summary(self, base_url: &str) -> GameSummary {
        let name = self
            .name
            .filter(|n| !n.is_empty())
            .or(self.fs_name_no_ext)
            .unwrap_or_default();
        let resolver = crate::images::urls::server_resolver(base_url);
        let extra = serde_json::Value::Object(self.extra);
        GameSummary {
            id: self.id,
            name,
            platform_id: self.platform_id,
            cover_path: self.cover_path,
            cover_large_path: self.cover_large_path,
            screenshot_urls: crate::images::urls::screenshot_urls_from_payload(&extra, &resolver),
            fanart_urls: crate::images::urls::fanart_urls_from_payload(&extra, &resolver),
            platform_display_name: self.platform_display_name.unwrap_or_default(),
            genres: genres_from_payload(&extra),
            created_at: self.created_at.unwrap_or_default(),
            first_release_date: release_date_from_payload(&extra),
            logo_url: logo_url_from_payload(&extra, &resolver),
            fs_size_bytes: lenient_i64(extra.get("fs_size_bytes")).unwrap_or(0).max(0),
            largest_file_bytes: largest_file_from_payload(&extra),
        }
    }
}

#[derive(Deserialize)]
struct Paged<T> {
    items: Vec<T>,
    /// The size of the whole result set. Only the first request asks for it
    /// (`with_total`); the later ones send `with_total=false` and get null.
    #[serde(default)]
    total: Option<usize>,
}

const PAGE_SIZE: usize = 200;

/// How many `/api/roms` pages are in flight at once after the first. Enough
/// to hide the round trip on a large platform without a burst of requests
/// against a small home server.
const PAGE_CONCURRENCY: usize = 4;

/// How many covers a Platforms overview tile shows (a strip of four).
const PLATFORM_COVERS: usize = 4;

/// One platform's first covers ([`RommClient::platform_covers`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PlatformCovers {
    pub platform_id: i64,
    /// 0–4 absolute URLs on the server's host; load each through `ensure_image`.
    pub covers: Vec<String>,
}

/// The one query pair that narrows an `/api/roms` listing: `platform_ids`,
/// `collection_id` or `smart_collection_id`.
pub(crate) type RomsFilter = (&'static str, String);

fn platform_filter(platform_id: i64) -> RomsFilter {
    ("platform_ids", platform_id.to_string())
}

/// The query of one `/api/roms` listing page. Turns off every side payload
/// GRID does not read: the char index and filter values (as the Python
/// client did) and the rom id index — all three default to `true`
/// server-side, and the id index is the full ordered id list of the result,
/// rebuilt on every page. `with_total` only where the caller needs the
/// count; `with_files` (sent only when true) only for backup planning.
fn games_page_query(
    filter: &RomsFilter,
    offset: usize,
    with_total: bool,
    with_files: bool,
) -> Vec<(&'static str, String)> {
    let mut query = vec![
        (filter.0, filter.1.clone()),
        ("limit", PAGE_SIZE.to_string()),
        ("offset", offset.to_string()),
        ("with_char_index", "false".to_string()),
        ("with_filter_values", "false".to_string()),
        ("with_rom_id_index", "false".to_string()),
        ("with_total", with_total.to_string()),
    ];
    if with_files {
        query.push(("with_files", "true".to_string()));
    }
    query
}

impl RommClient {
    pub async fn platforms(&self) -> Result<Vec<Platform>, RommError> {
        let all: Vec<Platform> = self.get_json("/api/platforms", &[]).await?;
        Ok(all.into_iter().filter(|p| p.rom_count > 0).collect())
    }

    /// Pages through /api/roms with limit 200, per
    /// docs/porting/01-romm-api.md row 3. Filters by the plural, repeatable
    /// `platform_ids` query param (not a singular `platform_id`) — confirmed
    /// against openapi.json's `/api/roms` parameter list and
    /// `grid_launcher/server/catalog.py:163`'s
    /// `{"platform_ids": [platform_id]}`.
    ///
    /// The first page asks for the `total`; the pages after it are then
    /// fetched [`PAGE_CONCURRENCY`] at a time, in order. Without a total (an
    /// older server), or when the last of those pages is still full (the
    /// platform grew meanwhile), it carries on one page at a time until a
    /// short page.
    pub async fn games(&self, platform_id: i64) -> Result<Vec<GameSummary>, RommError> {
        self.games_listing(&platform_filter(platform_id), false)
            .await
    }

    /// [`Self::games`] with each game's file entries (`with_files=true`), so
    /// [`GameSummary::largest_file_bytes`] is known. Only backup planning
    /// asks for it: the file lists make every page heavier, and the Server
    /// grid does not read them.
    pub async fn games_with_files(&self, platform_id: i64) -> Result<Vec<GameSummary>, RommError> {
        self.games_listing(&platform_filter(platform_id), true)
            .await
    }

    /// A collection's games: `/api/roms` narrowed by `collection_id`
    /// (handmade) or `smart_collection_id` (smart), paged and mapped exactly
    /// like [`Self::games`], so the UI treats them like a platform's games.
    pub async fn collection_games(
        &self,
        kind: CollectionKind,
        id: i64,
    ) -> Result<Vec<GameSummary>, RommError> {
        self.games_listing(&collections::games_filter(kind, id), false)
            .await
    }

    /// Pages through `/api/roms` narrowed by `filter` (see [`Self::games`]).
    async fn games_listing(
        &self,
        filter: &RomsFilter,
        with_files: bool,
    ) -> Result<Vec<GameSummary>, RommError> {
        let first = self.games_page(filter, 0, true, with_files).await?;
        let mut last_len = first.items.len();
        let mut out = self.summaries(first.items);
        let mut offset = PAGE_SIZE;
        if last_len < PAGE_SIZE {
            return Ok(out);
        }
        if let Some(total) = first.total.filter(|&t| t > PAGE_SIZE) {
            let pages: Vec<Paged<RawGameSummary>> =
                futures_util::stream::iter((PAGE_SIZE..total).step_by(PAGE_SIZE))
                    .map(|off| self.games_page(filter, off, false, with_files))
                    .buffered(PAGE_CONCURRENCY)
                    .try_collect()
                    .await?;
            for page in pages {
                last_len = page.items.len();
                out.extend(self.summaries(page.items));
                offset += PAGE_SIZE;
            }
        }
        while last_len == PAGE_SIZE {
            let page = self.games_page(filter, offset, false, with_files).await?;
            last_len = page.items.len();
            out.extend(self.summaries(page.items));
            offset += PAGE_SIZE;
        }
        Ok(out)
    }

    /// One `/api/roms` page of a platform or a collection
    /// ([`games_page_query`]).
    async fn games_page(
        &self,
        filter: &RomsFilter,
        offset: usize,
        with_total: bool,
        with_files: bool,
    ) -> Result<Paged<RawGameSummary>, RommError> {
        let query = games_page_query(filter, offset, with_total, with_files);
        self.get_json("/api/roms", &query).await
    }

    /// One `/api/roms` page ordered by `order_by` (`created_at`,
    /// `first_release_date`), newest first, at most `limit` games, limited to
    /// `platform_ids` when any are given. Server › Discover's feed.
    ///
    /// The order is a hint only: RomM silently ignores an `order_by` it does
    /// not know (200, default order), so callers sort and filter the result
    /// themselves (`romm::discover`).
    pub async fn recent_games(
        &self,
        order_by: &str,
        platform_ids: &[i64],
        limit: usize,
    ) -> Result<Vec<GameSummary>, RommError> {
        let mut query: Vec<(&str, String)> = vec![
            ("order_by", order_by.to_string()),
            ("order_dir", "desc".to_string()),
            ("limit", limit.max(1).to_string()),
            ("offset", "0".to_string()),
            ("with_char_index", "false".to_string()),
            ("with_filter_values", "false".to_string()),
            ("with_rom_id_index", "false".to_string()),
            ("with_total", "false".to_string()),
        ];
        query.extend(
            platform_ids
                .iter()
                .map(|id| ("platform_ids", id.to_string())),
        );
        let page: Paged<RawGameSummary> = self.get_json("/api/roms", &query).await?;
        Ok(self.summaries(page.items))
    }

    /// The first [`PLATFORM_COVERS`] games' covers of each platform in
    /// `platform_ids`, for the Library's Platforms overview tiles: one small
    /// `/api/roms` page per platform (`limit` = 4, RomM's default order, no
    /// total and no side payloads), [`PAGE_CONCURRENCY`] at a time. A
    /// platform whose page fails gets no covers (the tile shows the RomM
    /// mark); the call itself never fails. Covers are the small cover, else
    /// the large one, resolved and host-filtered like every summary's.
    pub async fn platform_covers(&self, platform_ids: &[i64]) -> Vec<PlatformCovers> {
        futures_util::stream::iter(platform_ids.iter().copied())
            .map(|id| async move {
                let mut query = games_page_query(&platform_filter(id), 0, false, false);
                for pair in query.iter_mut() {
                    if pair.0 == "limit" {
                        pair.1 = PLATFORM_COVERS.to_string();
                    }
                }
                let covers = match self
                    .get_json::<Paged<RawGameSummary>>("/api/roms", &query)
                    .await
                {
                    Ok(page) => self
                        .summaries(page.items)
                        .into_iter()
                        .filter_map(|g| g.cover_path.or(g.cover_large_path))
                        .filter(|u| !u.is_empty())
                        .take(PLATFORM_COVERS)
                        .collect(),
                    Err(_) => Vec::new(),
                };
                PlatformCovers {
                    platform_id: id,
                    covers,
                }
            })
            .buffered(PAGE_CONCURRENCY)
            .collect()
            .await
    }

    fn summaries(&self, items: Vec<RawGameSummary>) -> Vec<GameSummary> {
        items
            .into_iter()
            .map(|raw| raw.into_summary(&self.base))
            .collect()
    }

    /// `GET /api/firmware?platform_id=<id>` (`fetch_platform_firmware`,
    /// firmware_install.py:27-30). The server's `FirmwareSchema` carries
    /// more fields than this crate reads; each array item is decoded
    /// leniently so one malformed/unexpected entry doesn't fail the whole
    /// list — only items with an integer `id` are kept. A non-array body
    /// (Python's `isinstance(firmware, list)` guard) yields an empty vec
    /// rather than an error. A record the server marks `missing_from_fs`
    /// is left out: its bytes cannot be fetched, so it is neither counted
    /// nor offered for install.
    pub async fn firmware(&self, platform_id: i64) -> Result<Vec<FirmwareRecord>, RommError> {
        let value: serde_json::Value = self
            .get_json("/api/firmware", &[("platform_id", platform_id.to_string())])
            .await?;
        let Some(items) = value.as_array() else {
            return Ok(Vec::new());
        };
        Ok(items
            .iter()
            .filter_map(|item| serde_json::from_value::<FirmwareRecord>(item.clone()).ok())
            .filter(|record| !record.missing_from_fs)
            .collect())
    }

    /// `GET /api/firmware/{id}/content/{file_name}` (`download_firmware_bytes`,
    /// firmware_install.py:33-34). `file_name` is percent-encoded the same
    /// way a ROM content file name is (see `library::encode_file_segment`)
    /// so a name containing a space or reserved character can't change the
    /// shape of the request.
    pub async fn firmware_bytes(&self, id: i64, file_name: &str) -> Result<Vec<u8>, RommError> {
        self.get_bytes(&format!(
            "/api/firmware/{id}/content/{}",
            crate::library::encode_file_segment(file_name)
        ))
        .await
    }

    /// `GET /api/roms/{id}/content/{file_name}?file_ids={file.id}`: ONE file
    /// of a ROM, as bytes (the `game.json` sidecar). The `file_ids` pair is
    /// what keeps the server from bundling every listed file into a zip.
    /// Same auth-error mapping as every other call.
    pub async fn rom_file_bytes(&self, rom_id: i64, file: &RomFile) -> Result<Vec<u8>, RommError> {
        let path = format!(
            "/api/roms/{rom_id}/content/{}",
            crate::library::encode_file_segment(&file.file_name)
        );
        let resp = self
            .get_response(&path, &[("file_ids", file.id.to_string())])
            .await?;
        Ok(resp
            .bytes()
            .await
            .map_err(|e| RommError::Connection(e.without_url().to_string()))?
            .to_vec())
    }

    pub async fn rom_detail(&self, rom_id: i64) -> Result<RomDetail, RommError> {
        let raw: RawRomDetail = self.get_json(&format!("/api/roms/{rom_id}"), &[]).await?;
        Ok(raw.into_detail(&self.base))
    }
}

/// Wire shape of `RomFileSchema`'s fields we use. Matches the public
/// `RomFile` exactly, so it's decoded directly with no `Raw`/`From` pair.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct RomFile {
    pub id: i64,
    pub file_name: String,
    #[serde(default)]
    pub file_size_bytes: i64,
    #[serde(default)]
    pub is_top_level: bool,
    /// The file's own last-modified timestamp as the server states it
    /// (ISO 8601, e.g. `2026-02-03T11:22:33`). `""` when the server does
    /// not send one. D-UI-10 falls back to this when a file name carries
    /// no version tag, so it is kept verbatim and formatted in the UI.
    #[serde(default, deserialize_with = "null_to_empty")]
    pub last_modified: String,
    /// RomM's file category (e.g. "update", "dlc"); blank for an ordinary
    /// game file. The server sends `null` for no category.
    #[serde(default, deserialize_with = "null_to_empty")]
    pub category: String,
    /// The file's MD5 as the server states it, lowercase hex; `""` when the
    /// server sends none (absent or `null`). For an archive (zip, 7z, ...)
    /// RomM hashes the decompressed contents, not the archive's bytes, so
    /// this must never be used to verify a downloaded file.
    #[serde(default, deserialize_with = "null_to_empty")]
    pub md5_hash: String,
    /// The file's SHA-1 as the server states it; `""` when absent or `null`.
    /// A content hash, like [`Self::md5_hash`].
    #[serde(default, deserialize_with = "null_to_empty")]
    pub sha1_hash: String,
}

/// Deserializes a nullable string field as an empty string when absent or
/// `null`, rather than failing or requiring `Option<String>` at every call
/// site.
fn null_to_empty<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// RomM stores IGDB's `first_release_date` in **milliseconds** (the value
/// the user's server sends renders as year 56322 when read as seconds),
/// while older payloads and the IGDB source use seconds. Anything above
/// 100_000_000_000 in magnitude (year 5138 in seconds, and the same
/// distance before 1970 for the pre-1970 titles IGDB lists) can only be
/// milliseconds, so it is divided down; the frontend then always receives
/// seconds.
fn release_date_seconds(raw: i64) -> i64 {
    if raw.abs() > 100_000_000_000 {
        raw / 1000
    } else {
        raw
    }
}

/// One entry of the details Overview "Related" row. IGDB's own cover URLs
/// live on `images.igdb.com`, which `filter_to_server_host` (doc 07) drops,
/// so only the title and which list it came from are carried.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RelatedGame {
    pub name: String,
    /// `"similar"`, `"remake"`, `"remaster"`, `"dlc"` or `"expansion"`.
    pub kind: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RomDetail {
    pub id: i64,
    pub name: String,
    pub platform_id: i64,
    pub platform_name: String,
    /// The server platform's slug (`platform_slug`), `""` when the payload
    /// has none. The platform's identity: nativeness reads it
    /// (`library::platforms::is_native_platform`), a custom display name does
    /// not change it.
    pub platform_slug: String,
    pub fs_name: String,
    pub description: String,
    pub regions: String,
    pub languages: String,
    pub tags: String,
    pub revision: String,
    pub rating: String,
    pub genres: String,
    pub companies: String,
    pub first_release_date: String,
    /// `metadatum.franchises`, comma-joined — same convention as `genres`.
    pub franchises: String,
    /// `metadatum.game_modes`, comma-joined.
    pub game_modes: String,
    /// `metadatum.player_count`, verbatim (the server sends a free-form
    /// string such as `"1"` or `"1-4"`).
    pub player_count: String,
    pub filesize_bytes: i64,
    pub server_updated_at: String,
    pub files: Vec<RomFile>,
    /// Server-relative cover path (small variant), verbatim from the
    /// server — resolved lazily against the server URL.
    pub cover_small_path: String,
    /// Server-relative cover path (large variant), verbatim from the
    /// server — resolved lazily against the server URL.
    pub cover_large_path: String,
    /// Already resolved + host-filtered absolute screenshot URLs, in
    /// source order (see `images::urls::screenshot_urls_from_payload`).
    pub screenshot_urls: Vec<String>,
    /// Already resolved + host-filtered absolute fanart URLs
    /// (`images::urls::fanart_urls_from_payload`). The shell's background art
    /// prefers these over screenshots (user ruling 2026-09-05).
    pub fanart_urls: Vec<String>,
    /// `youtube_video_id`, `""` when the server has none. The frontend
    /// embeds it; it is never resolved to a URL here.
    pub youtube_video_id: String,
    /// `path_video`, verbatim from the server (server-relative) — resolved
    /// lazily against the server URL by `ensure_video`, exactly as the
    /// cover paths are by `ensure_image`. Never a token-bearing URL.
    pub video_path: String,
    /// RomM's `is_identified`: the game was matched against a metadata
    /// provider. `false` when the server omits the flag.
    pub is_identified: bool,
    /// The Overview "Related" row, in source-list order.
    pub related: Vec<RelatedGame>,
    /// How many achievements `merged_ra_metadata.achievements` lists. The
    /// Details Achievements tab shows only when this is above zero: many
    /// RA-linked ROMs (`ra_id` set) have an empty list.
    pub achievement_count: usize,
    /// The game's clear logo, already resolved and host-filtered
    /// (`ss_metadata.logo_path`, else `ss_metadata.logo_url`); `""` when none.
    pub logo_url: String,
}

impl RomDetail {
    /// The largest top-level game file, by the same rule as
    /// [`largest_file_from_payload`]: `is_top_level` with no category (or
    /// `"game"`), else the largest file of any kind; `0` with no files.
    pub fn largest_game_file_bytes(&self) -> i64 {
        let is_game = |file: &&RomFile| {
            file.is_top_level
                && (file.category.is_empty() || file.category.eq_ignore_ascii_case("game"))
        };
        self.files
            .iter()
            .filter(is_game)
            .map(|file| file.file_size_bytes)
            .max()
            .or_else(|| self.files.iter().map(|file| file.file_size_bytes).max())
            .unwrap_or(0)
            .max(0)
    }
}

/// Wire shape of `RomMetadataSchema` fields we use. Every field defaulted so
/// a missing/null `metadatum` (or sparse fields within it) never fails the
/// outer decode.
#[derive(Deserialize, Default)]
struct RawRomMetadata {
    #[serde(default)]
    average_rating: Option<f64>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    companies: Vec<String>,
    #[serde(default)]
    first_release_date: Option<i64>,
    #[serde(default)]
    franchises: Vec<String>,
    #[serde(default)]
    game_modes: Vec<String>,
    #[serde(default)]
    player_count: String,
}

/// One `IGDBRelatedGame`. Only `name` is used; the rest of the wire shape
/// (`id`, `slug`, `type`, `cover_url`) is ignored by omission.
#[derive(Deserialize, Default)]
struct RawRelatedGame {
    #[serde(default)]
    name: String,
}

/// Wire shape of the `RomIGDBMetadata` lists §7's Related row reads. Every
/// field defaulted: a null `igdb_metadata`, or one with only some lists,
/// must never fail the outer decode.
#[derive(Deserialize, Default)]
struct RawIgdbMetadata {
    #[serde(default)]
    similar_games: Vec<RawRelatedGame>,
    #[serde(default)]
    remakes: Vec<RawRelatedGame>,
    #[serde(default)]
    remasters: Vec<RawRelatedGame>,
    #[serde(default)]
    dlcs: Vec<RawRelatedGame>,
    #[serde(default)]
    expansions: Vec<RawRelatedGame>,
}

impl RawIgdbMetadata {
    /// Flattens the five lists into one row, in a FIXED order, dropping
    /// blank names and any title already present (IGDB repeats a title
    /// across lists often enough that the row would otherwise stutter).
    fn into_related(self) -> Vec<RelatedGame> {
        let lists = [
            ("similar", self.similar_games),
            ("remake", self.remakes),
            ("remaster", self.remasters),
            ("dlc", self.dlcs),
            ("expansion", self.expansions),
        ];
        let mut out: Vec<RelatedGame> = Vec::new();
        for (kind, list) in lists {
            for entry in list {
                let name = entry.name.trim().to_string();
                if name.is_empty() || out.iter().any(|r| r.name == name) {
                    continue;
                }
                out.push(RelatedGame {
                    name,
                    kind: kind.to_string(),
                });
            }
        }
        out
    }
}

/// Wire shape of `DetailedRomSchema`'s fields we use. All optionals are
/// defaulted so a sparse payload never fails the decode — `From<RawRomDetail>
/// for RomDetail` below applies the string-fallback conventions.
#[derive(Deserialize)]
struct RawRomDetail {
    id: i64,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    fs_name_no_ext: String,
    platform_id: i64,
    #[serde(default)]
    platform_display_name: String,
    #[serde(default)]
    platform_slug: Option<String>,
    #[serde(default)]
    fs_name: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    regions: Vec<String>,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    fs_size_bytes: i64,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    files: Vec<RomFile>,
    #[serde(default)]
    metadatum: Option<RawRomMetadata>,
    #[serde(default)]
    path_cover_small: Option<String>,
    #[serde(default)]
    path_cover_large: Option<String>,
    #[serde(default)]
    igdb_metadata: Option<RawIgdbMetadata>,
    #[serde(default)]
    youtube_video_id: Option<String>,
    #[serde(default)]
    path_video: Option<String>,
    #[serde(default)]
    is_identified: bool,
    #[serde(default)]
    merged_ra_metadata: Option<achievements::RaRomMetadata>,
    /// Every field not named above — the screenshot and fanart sources
    /// (`merged_screenshots`, `user_screenshots`, metadata blocks…) are read
    /// from here by `screenshot_urls_from_payload` and
    /// `fanart_urls_from_payload`.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

impl RawRomDetail {
    fn into_detail(self, base_url: &str) -> RomDetail {
        let name = self
            .name
            .filter(|n| !n.is_empty())
            .unwrap_or(self.fs_name_no_ext);
        let metadatum = self.metadatum.unwrap_or_default();
        let igdb = self.igdb_metadata.unwrap_or_default();
        let resolver = crate::images::urls::server_resolver(base_url);
        let extra = serde_json::Value::Object(self.extra);
        let screenshot_urls = crate::images::urls::screenshot_urls_from_payload(&extra, &resolver);
        let fanart_urls = crate::images::urls::fanart_urls_from_payload(&extra, &resolver);
        let logo_url = logo_url_from_payload(&extra, &resolver);
        RomDetail {
            id: self.id,
            name,
            platform_id: self.platform_id,
            platform_name: self.platform_display_name,
            platform_slug: self.platform_slug.unwrap_or_default(),
            fs_name: self.fs_name,
            description: self.summary.unwrap_or_default(),
            regions: self.regions.join(", "),
            languages: self.languages.join(", "),
            tags: self.tags.join(", "),
            revision: self.revision.unwrap_or_default(),
            rating: metadatum
                .average_rating
                .map(|r| format!("{r:.1}"))
                .unwrap_or_default(),
            genres: metadatum.genres.join(", "),
            companies: metadatum.companies.join(", "),
            first_release_date: metadatum
                .first_release_date
                .map(|d| release_date_seconds(d).to_string())
                .unwrap_or_default(),
            franchises: metadatum.franchises.join(", "),
            game_modes: metadatum.game_modes.join(", "),
            player_count: metadatum.player_count,
            filesize_bytes: self.fs_size_bytes,
            server_updated_at: self.updated_at,
            files: self.files,
            cover_small_path: self.path_cover_small.unwrap_or_default(),
            cover_large_path: self.path_cover_large.unwrap_or_default(),
            screenshot_urls,
            fanart_urls,
            youtube_video_id: self.youtube_video_id.unwrap_or_default(),
            video_path: self.path_video.unwrap_or_default(),
            is_identified: self.is_identified,
            related: igdb.into_related(),
            achievement_count: self
                .merged_ra_metadata
                .map(|m| m.achievements.len())
                .unwrap_or(0),
            logo_url,
        }
    }
}

#[cfg(test)]
mod release_date_tests {
    use super::release_date_seconds;

    #[test]
    fn milliseconds_are_divided_down_to_seconds() {
        assert_eq!(release_date_seconds(653_529_600_000), 653_529_600);
    }

    #[test]
    fn seconds_pass_through_unchanged() {
        assert_eq!(release_date_seconds(631_152_000), 631_152_000);
    }

    #[test]
    fn zero_passes_through_unchanged() {
        assert_eq!(release_date_seconds(0), 0);
    }

    #[test]
    fn pre_1970_milliseconds_are_divided_down_too() {
        // 1958-06-01T00:00:00Z
        assert_eq!(release_date_seconds(-365_558_400_000), -365_558_400);
    }
}

#[cfg(test)]
mod summary_tests {
    use super::{GameSummary, RawGameSummary};

    fn parse(value: serde_json::Value) -> GameSummary {
        let raw: RawGameSummary = serde_json::from_value(value).expect("summary decodes");
        raw.into_summary("https://romm.example")
    }

    #[test]
    fn a_summary_carries_its_screenshots_and_fanart_resolved_and_filtered() {
        let summary = parse(serde_json::json!({
            "id": 101,
            "name": "Super Mario World",
            "platform_id": 1,
            "path_cover_small": "/assets/small.png",
            "path_cover_large": "/assets/large.png",
            "merged_screenshots": [
                "/assets/shots/1.png",
                "https://img.elsewhere/box-front.jpg"
            ],
            "ss_metadata": { "fanart_path": "/assets/art/fanart.jpg" }
        }));
        assert_eq!(summary.id, 101);
        assert_eq!(
            summary.screenshot_urls,
            vec!["https://romm.example/assets/shots/1.png".to_string()]
        );
        assert_eq!(
            summary.fanart_urls,
            vec!["https://romm.example/assets/art/fanart.jpg".to_string()]
        );
    }

    /// The pinned public contract from before this change: a null `name`
    /// still falls back to `fs_name_no_ext`, and a payload with none of the
    /// new fields still decodes.
    #[test]
    fn an_older_payload_still_decodes_with_empty_lists() {
        let summary = parse(serde_json::json!({
            "id": 102,
            "name": null,
            "fs_name_no_ext": "Chrono Trigger (USA)",
            "platform_id": 1,
            "path_cover_small": "/assets/small.png"
        }));
        assert_eq!(summary.name, "Chrono Trigger (USA)");
        assert!(summary.screenshot_urls.is_empty());
        assert!(summary.fanart_urls.is_empty());
        assert_eq!(summary.cover_large_path, None);
    }

    #[test]
    fn a_summary_carries_created_at_release_seconds_and_logo() {
        let summary = parse(serde_json::json!({
            "id": 104,
            "name": "Doom",
            "platform_id": 5,
            "created_at": "2026-11-06T07:42:09+00:00",
            "metadatum": { "first_release_date": 755_222_400_000_i64 },
            "ss_metadata": {
                "logo_path": "roms/104/logo.png",
                "logo_url": "https://www.screenscraper.fr/logo.png"
            }
        }));
        assert_eq!(summary.created_at, "2026-11-06T07:42:09+00:00");
        assert_eq!(summary.first_release_date, Some(755_222_400));
        assert_eq!(
            summary.logo_url,
            "https://romm.example/assets/romm/resources/roms/104/logo.png"
        );
    }

    /// Only an off-host `logo_url` is offered: the host filter drops it, so
    /// the game has no logo rather than one `ensure_image` would refuse.
    #[test]
    fn an_off_host_logo_is_dropped_and_missing_fields_are_empty() {
        let summary = parse(serde_json::json!({
            "id": 105,
            "name": "Quake",
            "platform_id": 5,
            "metadatum": { "first_release_date": null },
            "ss_metadata": { "logo_url": "https://www.screenscraper.fr/logo.png" }
        }));
        assert_eq!(summary.logo_url, "");
        assert_eq!(summary.first_release_date, None);
        assert_eq!(summary.created_at, "");
    }

    /// `fs_size_bytes` and the largest top-level game file come from the
    /// list payload (`SimpleRomSchema.files`): updates, DLC, nested files and
    /// manuals do not count when a game file is listed.
    #[test]
    fn a_summary_carries_its_size_and_largest_game_file() {
        let summary = parse(serde_json::json!({
            "id": 106,
            "name": "Wario World",
            "platform_id": 9,
            "fs_size_bytes": 6_500_000_000_i64,
            "files": [
                { "id": 1, "file_name": "disc.iso", "file_size_bytes": 1_459_978_240_i64,
                  "is_top_level": true, "category": null, "md5_hash": null },
                { "id": 2, "file_name": "big.iso", "file_size_bytes": 4_700_000_000_i64,
                  "is_top_level": true, "category": "game" },
                { "id": 3, "file_name": "update.wua", "file_size_bytes": 9_000_000_000_i64,
                  "is_top_level": true, "category": "update" },
                { "id": 4, "file_name": "sub/nested.bin", "file_size_bytes": 8_000_000_000_i64,
                  "is_top_level": false, "category": null },
                { "id": 5, "file_name": "manual.pdf", "file_size_bytes": 7_000_000_000_i64,
                  "is_top_level": true, "category": "manual" }
            ]
        }));
        assert_eq!(summary.fs_size_bytes, 6_500_000_000);
        assert_eq!(summary.largest_file_bytes, Some(4_700_000_000));
    }

    /// No top-level game file listed: the largest file of any kind is used,
    /// so a FAT32 check never under-counts.
    #[test]
    fn with_no_top_level_game_file_the_largest_file_counts() {
        let summary = parse(serde_json::json!({
            "id": 107,
            "name": "Folder Game",
            "platform_id": 9,
            "files": [
                { "id": 1, "file_name": "a/game.bin", "file_size_bytes": 300, "is_top_level": false },
                { "id": 2, "file_name": "a/game.cue", "file_size_bytes": 2 }
            ]
        }));
        assert_eq!(summary.largest_file_bytes, Some(300));
    }

    /// Lenient: no `fs_size_bytes` is `0`; a missing or malformed `files` is
    /// an unknown largest file (`None`, never the whole game's size); an
    /// entry with no size counts as `0`. None of it fails the page.
    #[test]
    fn missing_or_malformed_sizes_are_zero_or_unknown() {
        let bare = parse(serde_json::json!({
            "id": 108, "name": "Old", "platform_id": 1
        }));
        assert_eq!((bare.fs_size_bytes, bare.largest_file_bytes), (0, None));
        let odd = parse(serde_json::json!({
            "id": 109, "name": "Odd", "platform_id": 1,
            "fs_size_bytes": null,
            "files": "not a list"
        }));
        assert_eq!((odd.fs_size_bytes, odd.largest_file_bytes), (0, None));
        let sizeless = parse(serde_json::json!({
            "id": 110, "name": "Sizeless", "platform_id": 1,
            "fs_size_bytes": 12.0,
            "files": [ { "id": 1, "file_name": "x.bin", "is_top_level": true }, 5 ]
        }));
        assert_eq!(
            (sizeless.fs_size_bytes, sizeless.largest_file_bytes),
            (12, Some(0))
        );
    }

    #[test]
    fn a_summary_carries_its_genres_and_platform_label() {
        let summary = parse(serde_json::json!({
            "id": 103,
            "name": "Metroid Fusion",
            "platform_id": 4,
            "platform_display_name": "Game Boy Advance",
            "metadatum": { "rom_id": 103, "genres": ["Action", "Platform"] },
            "igdb_metadata": { "genres": ["Adventure"] }
        }));
        assert_eq!(summary.platform_display_name, "Game Boy Advance");
        assert_eq!(summary.genres, vec!["Action", "Platform"]);
    }

    /// `metadatum.genres` empty: the provider blocks supply the genres in the
    /// old app's order (launchbox, screenscraper, igdb, mobygames), merged
    /// case-insensitively without duplicates.
    #[test]
    fn empty_metadatum_genres_fall_back_to_provider_blocks_in_order() {
        let summary = parse(serde_json::json!({
            "id": 104,
            "name": "Chrono Trigger",
            "platform_id": 5,
            "metadatum": { "rom_id": 104, "genres": [] },
            "moby_metadata": { "genres": ["Role-playing (RPG)", "rpg"] },
            "igdb_metadata": { "genres": ["RPG", "Adventure"] },
            "ss_metadata": null,
            "launchbox_metadata": { "genres": ["Role-Playing", "rpg"] }
        }));
        assert_eq!(
            summary.genres,
            vec!["Role-Playing", "rpg", "Adventure", "Role-playing (RPG)"]
        );
    }

    #[test]
    fn a_null_or_absent_metadatum_gives_no_genres_and_an_empty_label() {
        for payload in [
            serde_json::json!({ "id": 105, "name": "A", "platform_id": 1, "metadatum": null }),
            serde_json::json!({ "id": 106, "name": "B", "platform_id": 1 }),
        ] {
            let summary = parse(payload);
            assert!(summary.genres.is_empty());
            assert_eq!(summary.platform_display_name, "");
        }
    }

    #[test]
    fn a_genre_list_with_a_null_entry_or_wrong_type_does_not_fail_the_page() {
        let summary = parse(serde_json::json!({
            "id": 107,
            "name": "C",
            "platform_id": 1,
            "metadatum": { "genres": null },
            "igdb_metadata": { "genres": "Action" }
        }));
        assert!(summary.genres.is_empty());
    }
}

/// RomM 5.5 payload shapes decode (5.5 still answers RomM 5.0-5.4 clients'
/// fields; these pin the new and changed ones GRID must tolerate).
#[cfg(test)]
mod romm_5_5_shape_tests {
    use super::{RawGameSummary, RawRomDetail, UserInfo};
    use serde_json::json;

    fn files_5_5() -> serde_json::Value {
        json!([
            { "id": 1, "file_name": "Game (USA).iso", "file_size_bytes": 1_000,
              "is_top_level": true, "category": null, "missing_from_fs": false },
            { "id": 2, "file_name": "Game (USA) [T-En].ips", "file_size_bytes": 9_000,
              "is_top_level": true, "category": "patch", "missing_from_fs": true }
        ])
    }

    #[test]
    fn a_5_5_detail_decodes_with_null_revision_and_new_fields() {
        let raw: RawRomDetail = serde_json::from_value(json!({
            "id": 301,
            "name": "Game",
            "platform_id": 4,
            "revision": null,
            "version": null,
            "has_jsdos_bundle": false,
            "missing_from_fs": false,
            "channel_file_id": 1,
            "user_channels": [{ "id": "6f1c1f0e-0000-4000-8000-000000000001", "name": "Main" }],
            "snapshot_save_ids": [11, 12],
            "files": files_5_5()
        }))
        .expect("5.5 detail decodes");
        let detail = raw.into_detail("https://romm.example");
        assert_eq!(detail.revision, "");
        assert_eq!(detail.files.len(), 2);
        assert_eq!(detail.files[1].category, "patch");
        // The patch file is bigger, but it is not the game file.
        assert_eq!(detail.largest_game_file_bytes(), 1_000);
        assert!(!crate::library::content::is_game_category(
            &detail.files[1].category
        ));
    }

    #[test]
    fn a_5_5_summary_decodes_and_skips_the_patch_file() {
        let raw: RawGameSummary = serde_json::from_value(json!({
            "id": 302,
            "name": "Game",
            "platform_id": 4,
            "revision": null,
            "version": null,
            "has_jsdos_bundle": true,
            "missing_from_fs": false,
            "files": files_5_5()
        }))
        .expect("5.5 summary decodes");
        let summary = raw.into_summary("https://romm.example");
        assert_eq!(summary.largest_file_bytes, Some(1_000));
    }

    #[test]
    fn a_5_5_users_me_decodes() {
        let me = json!({
            "id": 3,
            "username": "tester",
            "email": "tester@example.invalid",
            "has_password": false,
            "email_managed_by_oidc": true,
            "ra_username": "",
            "ra_progression": {}
        });
        let user: UserInfo = serde_json::from_value(me.clone()).expect("user decodes");
        assert_eq!((user.id, user.username.as_str()), (3, "tester"));
        let ra: super::achievements::RaUser = serde_json::from_value(me).expect("ra user decodes");
        assert_eq!(ra.ra_username(), None);
    }
}

#[cfg(test)]
mod detail_fanart_tests {
    use super::RawRomDetail;

    #[test]
    fn a_detail_carries_its_fanart() {
        let raw: RawRomDetail = serde_json::from_value(serde_json::json!({
            "id": 101,
            "fs_name_no_ext": "Super Mario World",
            "platform_id": 1,
            "gamelist_metadata": { "fanart_path": "/assets/art/fanart.jpg" }
        }))
        .expect("detail decodes");
        let detail = raw.into_detail("https://romm.example");
        assert_eq!(
            detail.fanart_urls,
            vec!["https://romm.example/assets/art/fanart.jpg".to_string()]
        );
        assert_eq!(detail.achievement_count, 0);
    }

    #[test]
    fn a_detail_counts_its_achievements() {
        let raw: RawRomDetail = serde_json::from_value(serde_json::json!({
            "id": 194,
            "platform_id": 9,
            "ra_id": 5001,
            "merged_ra_metadata": {
                "achievements": [{ "ra_id": 1, "title": "A" }, { "ra_id": 2, "title": "B" }]
            }
        }))
        .expect("detail decodes");
        assert_eq!(raw.into_detail("https://romm.example").achievement_count, 2);
    }

    #[test]
    fn a_detail_carries_its_logo_and_file_hashes() {
        let raw: RawRomDetail = serde_json::from_value(serde_json::json!({
            "id": 7,
            "platform_id": 1,
            "ss_metadata": { "logo_path": "/assets/romm/resources/logo.png" },
            "files": [{
                "id": 70,
                "file_name": "game.sfc",
                "md5_hash": "0123456789abcdef0123456789abcdef",
                "sha1_hash": "0123456789abcdef0123456789abcdef01234567"
            }]
        }))
        .expect("detail decodes");
        let detail = raw.into_detail("https://romm.example");
        assert_eq!(
            detail.logo_url,
            "https://romm.example/assets/romm/resources/logo.png"
        );
        assert_eq!(detail.files[0].md5_hash, "0123456789abcdef0123456789abcdef");
        assert_eq!(
            detail.files[0].sha1_hash,
            "0123456789abcdef0123456789abcdef01234567"
        );
    }

    #[test]
    fn missing_or_null_logo_and_hashes_decode_to_empty() {
        let raw: RawRomDetail = serde_json::from_value(serde_json::json!({
            "id": 8,
            "platform_id": 1,
            "ss_metadata": null,
            "files": [
                { "id": 80, "file_name": "a.sfc" },
                { "id": 81, "file_name": "b.sfc", "md5_hash": null, "sha1_hash": null }
            ]
        }))
        .expect("detail decodes");
        let detail = raw.into_detail("https://romm.example");
        assert_eq!(detail.logo_url, "");
        for file in &detail.files {
            assert_eq!(file.md5_hash, "");
            assert_eq!(file.sha1_hash, "");
        }
    }

    #[test]
    fn a_logo_on_another_host_is_dropped() {
        let raw: RawRomDetail = serde_json::from_value(serde_json::json!({
            "id": 9,
            "platform_id": 1,
            "ss_metadata": { "logo_url": "https://elsewhere.example/logo.png" }
        }))
        .expect("detail decodes");
        assert_eq!(raw.into_detail("https://romm.example").logo_url, "");
    }
}

#[cfg(test)]
mod credential_stripping_tests {
    use super::RommClient;
    use crate::secrets::Credential;
    use secrecy::SecretString;

    /// A server URL typed with embedded userinfo must never survive into a
    /// resolved image/cover URL — it would otherwise leak the password into
    /// every URL this crate stores in the registry and sends over IPC.
    #[test]
    fn embedded_userinfo_is_stripped_from_a_resolved_cover_url() {
        let client = RommClient::new(
            "https://user:pass@example.test/",
            Credential::Token(SecretString::from("FAKE-TEST-TOKEN-not-real")),
        )
        .unwrap();
        let cover = client.target("/api/roms/1/cover/thumb.png").unwrap();
        assert_eq!(
            cover.as_str(),
            "https://example.test/api/roms/1/cover/thumb.png"
        );
        assert!(!cover.as_str().contains("user:pass@"));
        assert!(!cover.as_str().contains("pass"));
    }

    /// `strip_userinfo` is the single normalisation the session boundary
    /// applies before a server URL is stored or persisted.
    #[test]
    fn strip_userinfo_clears_credentials_and_passes_through_unparsable_input() {
        assert_eq!(
            super::strip_userinfo("https://user:FAKE-TEST-PASSWORD@example.test/romm"),
            "https://example.test/romm"
        );
        assert_eq!(
            super::strip_userinfo("https://example.test/romm"),
            "https://example.test/romm"
        );
        assert_eq!(super::strip_userinfo("not-a-url"), "not-a-url");
        assert_eq!(super::strip_userinfo(""), "");
    }
}

#[cfg(test)]
mod platform_tests {
    use super::{sort_by_label, Platform};

    #[test]
    fn platforms_sort_by_label_ignoring_case() {
        let mut platforms: Vec<Platform> = [
            "Super Nintendo",
            "arcade",
            "Sony PlayStation 2",
            "Atari 2600",
        ]
        .iter()
        .enumerate()
        .map(|(i, name)| parse(serde_json::json!({"id": i, "name": name, "slug": "s"})))
        .collect();
        // A custom name sorts by what is shown, not by the raw name.
        platforms[1].display_name = "Zinc".to_string();
        sort_by_label(&mut platforms);
        let labels: Vec<&str> = platforms.iter().map(Platform::label).collect();
        assert_eq!(
            labels,
            ["Atari 2600", "Sony PlayStation 2", "Super Nintendo", "Zinc"]
        );
    }

    fn parse(value: serde_json::Value) -> Platform {
        serde_json::from_value(value).expect("platform decodes")
    }

    #[test]
    fn label_prefers_display_name_over_name() {
        let platform = parse(serde_json::json!({
            "id": 3,
            "name": "Windows",
            "slug": "win",
            "custom_name": "Windows 9x",
            "display_name": "Windows 9x"
        }));
        assert_eq!(platform.label(), "Windows 9x");
    }

    /// An older server that predates `custom_name`/`display_name` still
    /// decodes — those fields default — and the label falls back to `name`.
    #[test]
    fn an_older_payload_still_decodes_and_labels_by_name() {
        let platform = parse(serde_json::json!({
            "id": 1,
            "name": "Nintendo Switch",
            "slug": "switch"
        }));
        assert_eq!(platform.custom_name, None);
        assert_eq!(platform.display_name, "");
        assert_eq!(platform.label(), "Nintendo Switch");
    }

    #[test]
    fn an_empty_name_labels_by_slug() {
        let platform = parse(serde_json::json!({
            "id": 5,
            "name": "",
            "slug": "unknown-slug",
            "display_name": ""
        }));
        assert_eq!(platform.label(), "unknown-slug");
    }
}

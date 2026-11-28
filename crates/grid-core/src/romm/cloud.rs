//! RomM save/state endpoints: list, download, upload, delete.
//!
//! Ported from `grid_launcher/ui/mixins/cloud_mixin.py`:
//! `_server_save_records_for_rom` (:1592-1594), `_server_state_records_for_rom`
//! (:1650-1651), `_download_server_save_content` (:1774-1775),
//! `_download_server_state_content`'s record fetch (:1778-1779) and relative
//! candidate branch (:1787-1791), the upload query/multipart shape
//! (:2478-2479, :2606-2624), and `_prune_server_save_records`'s two delete
//! calls (:1745-1750). See `docs/porting/06-cloud-saves.md`, "Server
//! endpoints", for the full table this module implements verbatim.
//!
//! `saves_for_rom`/`states_for_rom` return the RAW JSON payload — record
//! parsing (`server_records_from_payload` and friends) is
//! [`super::super::cloud::restore`]'s job, not this module's; this keeps the
//! HTTP layer and the record-shape logic independently testable, matching
//! how the rest of `RommClient` is split.

use std::path::PathBuf;
use std::sync::LazyLock;

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use reqwest::header::AUTHORIZATION;
use reqwest::multipart::{Form, Part};
use serde_json::Value;

use super::error::excerpt;
use super::{RommClient, RommError};
use crate::cloud::transfer::normalize_candidate_url;

/// Percent-encodes an id the way Python's `quote(id, safe="")` does: the
/// RFC 3986 unreserved characters (letters, digits, `-._~`) are the ONLY
/// bytes left untouched — even `/` is escaped, unlike a path segment's
/// usual `safe="/%"`. Same character set as `cloud::transfer`'s private
/// `QUERY_ENCODE_SET` (kept as its own local static here rather than
/// exported, matching that module's own precedent of small local
/// duplication over cross-module plumbing for a one-off `AsciiSet`).
static ID_ENCODE_SET: LazyLock<AsciiSet> = LazyLock::new(|| {
    NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'.')
        .remove(b'_')
        .remove(b'~')
});

fn encode_id(id: &str) -> String {
    utf8_percent_encode(id, &ID_ENCODE_SET).to_string()
}

/// Reads every payload file into memory and builds a `multipart::Form`
/// preserving payload order (main file first, optional screenshot
/// sidecar second) — mirrors `multipart_payload`'s dict-iteration order
/// (`grid_launcher/core/api.py:88-108`; Python dicts are insertion-ordered).
/// Field names come straight from `payload`; each part's file name is the
/// path's own file name, matching `Content-Disposition: ...;
/// filename="{file_path.name}"` there. Payloads are small (a save/state
/// file plus an optional screenshot), so reading them fully into memory
/// up front — rather than streaming — mirrors the Python client's own
/// `file_path.read_bytes()` and keeps this synchronous with no extra
/// tokio `fs` feature.
///
/// Fix round 1: two corrections against `api.py:88-108`'s exact shape.
///
/// - Each part now carries a `Content-Type` guessed from the file name
///   (`mime_guess::from_path(..).first_or_octet_stream()`), matching
///   `mimetypes.guess_type(file_path.name)[0] or "application/octet-stream"`
///   (`api.py:96`) — `Part::bytes(..).file_name(..)` alone leaves the MIME
///   type unset, which drops the `Content-Type:` line from the part
///   entirely instead of falling back to `application/octet-stream`.
/// - A payload path that doesn't exist or isn't a regular file is now
///   silently SKIPPED (`path.is_file()`, which is false for both) rather
///   than turned into an `Err` that aborts the whole upload — matching
///   `api.py:93`'s `if not file_path.exists() or not file_path.is_file():
///   continue`. This can leave `payload` fully skipped (e.g. a
///   screenshot-only call whose sidecar vanished after being selected),
///   in which case the resulting form has zero parts — Python's own
///   `multipart_payload` allows the identical degenerate body (just the
///   boundary markers, no part). An existing regular file that fails to
///   READ (e.g. a permission error) is still an `Err`: Python's own guard
///   only checks existence/regularity, not readability — a permission
///   failure there propagates out of `file_path.read_bytes()` exactly
///   like this function's `std::fs::read` error does here.
fn build_multipart_form(payload: &[(String, PathBuf)]) -> Result<Form, RommError> {
    let mut form = Form::new();
    for (field, path) in payload {
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(path)
            .map_err(|e| RommError::Connection(format!("failed to read upload payload: {e}")))?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let part = Part::bytes(bytes)
            .file_name(file_name)
            .mime_str(mime.as_ref())
            .map_err(|e| RommError::Connection(format!("invalid upload content type: {e}")))?;
        form = form.part(field.clone(), part);
    }
    Ok(form)
}

/// The `POST /api/saves` query (`cloud_mixin.py:2606-2624`): `rom_id`,
/// `emulator`, `overwrite=true`, and `slot` only when it is non-empty.
///
/// Q9: `autocleanup=true&autocleanup_limit=<limit>` go out only with a
/// slot AND a limit above 0. RomM's autocleanup groups by rom + slot,
/// ignores the emulator, and never touches null-slot saves, so a slotted
/// group belongs to the server and a null-slot group to
/// `cloud::retention::prune_server_save_records`. A limit of 0 is unlimited.
pub(crate) fn save_upload_query(
    rom_id: &str,
    emulator: &str,
    slot: Option<&str>,
    retention_limit: u32,
) -> Vec<(&'static str, String)> {
    let mut query: Vec<(&'static str, String)> = vec![
        ("rom_id", rom_id.to_string()),
        ("emulator", emulator.to_string()),
        ("overwrite", "true".to_string()),
    ];
    if let Some(slot) = slot.filter(|s| !s.is_empty()) {
        query.push(("slot", slot.to_string()));
        if retention_limit > 0 {
            query.push(("autocleanup", "true".to_string()));
            query.push(("autocleanup_limit", retention_limit.to_string()));
        }
    }
    query
}

/// A delete status that leaves the record gone: any 2xx, or 404/410 (the
/// record was already gone — `cloud_mixin.py:1752-1758`).
pub(crate) fn delete_status_is_success(status: u16) -> bool {
    (200..300).contains(&status) || status == 404 || status == 410
}

/// HTTP status RomM 5.5+ sends when a sync channel holds the save or state.
pub(crate) const SYNC_CHANNEL_LOCK_STATUS: u16 = 409;

/// Whether `err`, from a save/state upload or delete
/// (`POST /api/saves`, `POST /api/states`, `POST /api/{saves,states}/delete`),
/// means RomM keeps the record in a sync channel (RomM 5.5+). RomM then
/// answers 409 with a detail like `"<file> belongs to a sync channel and
/// can't be changed directly"` (`handler/asset_store.py frozen_conflict`).
///
/// Any 409 on these routes counts, without a look at the detail. The detail
/// is free English text that names the file, so it is a weak key. The only
/// other 409s on these routes are the save upload's "changed since your last
/// sync" checks, and RomM makes those only for a request with a `device_id`
/// and `overwrite=false`. GRID sends no `device_id` and always sends
/// `overwrite=true`, so it never gets them. The delete and state routes have
/// no other 409. RomM < 5.5 has no 409 on these routes.
pub fn is_sync_channel_lock(err: &RommError) -> bool {
    matches!(
        err,
        RommError::Http {
            status: SYNC_CHANNEL_LOCK_STATUS,
            ..
        }
    )
}

fn delete_outcome(status: u16) -> Result<(), RommError> {
    if delete_status_is_success(status) {
        Ok(())
    } else {
        Err(RommError::Http {
            status,
            excerpt: String::new(),
        })
    }
}

impl RommClient {
    /// `GET /api/saves?rom_id=` (`cloud_mixin.py:1593`). Returns the raw
    /// JSON payload — see this module's doc comment for why record parsing
    /// lives elsewhere.
    pub async fn saves_for_rom(&self, rom_id: &str) -> Result<Value, RommError> {
        self.get_json("/api/saves", &[("rom_id", rom_id.to_string())])
            .await
    }

    /// `GET /api/states?rom_id=` (`cloud_mixin.py:1651`).
    pub async fn states_for_rom(&self, rom_id: &str) -> Result<Value, RommError> {
        self.get_json("/api/states", &[("rom_id", rom_id.to_string())])
            .await
    }

    /// `GET /api/saves/{id}/content` (`cloud_mixin.py:1774-1775`), `id`
    /// percent-encoded with `safe=""`.
    pub async fn save_content(&self, id: &str) -> Result<Vec<u8>, RommError> {
        self.get_bytes(&format!("/api/saves/{}/content", encode_id(id)))
            .await
    }

    /// `GET /api/states/{id}` (`cloud_mixin.py:1779`), `id` percent-encoded
    /// with `safe=""`. Used only to read the record's own download
    /// candidate paths — the actual content fetch is a follow-up call.
    pub async fn state_record(&self, id: &str) -> Result<Value, RommError> {
        self.get_json(&format!("/api/states/{}", encode_id(id)), &[])
            .await
    }

    /// Fetches ONE server-relative download candidate: mirrors
    /// `cloud_mixin.py:1789-1791`'s relative branch — a leading `/` is
    /// added when missing, then the result is run through
    /// [`normalize_candidate_url`] before the GET.
    ///
    /// D4: an absolute `http(s)://` candidate is rejected with `Err`
    /// rather than fetched — that shape takes an entirely different code
    /// path in Python (`cloud_mixin.py:1786-1788`: a directly `urlopen`'d
    /// authorized GET against the absolute URL itself, no server-relative
    /// prefixing), which is out of this task's scope. The caller (a future
    /// ops-layer task, mirroring Python's per-candidate
    /// `try/except ...: continue` loop at :1785-1794) is expected to try
    /// each candidate path in turn and move to the next one on any `Err`
    /// from this function — an absolute candidate simply needs its own,
    /// different fetch path rather than being silently mishandled here.
    /// Reuses [`RommError::InvalidUrl`] for this rejection: no dedicated
    /// variant exists for "not a relative candidate", and the distinction
    /// is invisible past the caller's `continue` regardless.
    pub async fn get_relative_bytes(&self, candidate: &str) -> Result<Vec<u8>, RommError> {
        if candidate.starts_with("http://") || candidate.starts_with("https://") {
            return Err(RommError::InvalidUrl);
        }
        let relative = if candidate.starts_with('/') {
            candidate.to_string()
        } else {
            format!("/{candidate}")
        };
        self.get_bytes(&normalize_candidate_url(&relative)).await
    }

    /// `POST /api/saves` multipart (`cloud_mixin.py:2478-2479,2606-2624`),
    /// with the query from [`save_upload_query`].
    pub async fn upload_save(
        &self,
        rom_id: &str,
        emulator: &str,
        slot: Option<&str>,
        retention_limit: u32,
        payload: &[(String, PathBuf)],
    ) -> Result<(), RommError> {
        let query = save_upload_query(rom_id, emulator, slot, retention_limit);
        self.post_multipart("/api/saves", &query, payload).await
    }

    /// `POST /api/states` multipart (`cloud_mixin.py:2478-2479,2606-2624`):
    /// query `rom_id`, `emulator` only — NO `slot`, NO `overwrite`, NO
    /// `autocleanup` (RomM's state endpoint has none of them; it replaces a
    /// state uploaded under the same file name and emulator in place).
    pub async fn upload_state(
        &self,
        rom_id: &str,
        emulator: &str,
        payload: &[(String, PathBuf)],
    ) -> Result<(), RommError> {
        let query: Vec<(&str, String)> = vec![
            ("rom_id", rom_id.to_string()),
            ("emulator", emulator.to_string()),
        ];
        self.post_multipart("/api/states", &query, payload).await
    }

    async fn post_multipart(
        &self,
        path: &str,
        query: &[(&str, String)],
        payload: &[(String, PathBuf)],
    ) -> Result<(), RommError> {
        let form = build_multipart_form(payload)?;
        let resp = self
            .http
            .post(self.endpoint(path)?)
            .query(query)
            .header(AUTHORIZATION, self.auth.clone())
            .multipart(form)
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
                excerpt: excerpt(&body),
            });
        }
        Ok(())
    }

    /// `POST /api/saves/delete {"saves": [id]}` (`cloud_mixin.py:1745-
    /// 1750`). Returns the raw status — UNLIKE every other client method,
    /// a non-2xx status here is NOT converted to `Err(Http)`, because
    /// retention pruning (`cloud::retention::prune_server_save_records`)
    /// needs to tell 404/410 (treated as a successful delete —
    /// `cloud_mixin.py:1752-1758`) apart from every other status (a
    /// failure — :1759-1765) — a distinction `Err` alone can't carry once
    /// collapsed to one variant. 401/403 are the one exception: they still
    /// map to [`RommError::Unauthorized`] / [`RommError::Forbidden`],
    /// matching every other method
    /// (Python's `HTTPError` there isn't in `{404, 410}` either, so it
    /// falls into the same "failed" bucket the caller already handles —
    /// this just gives that specific case a sharper error instead of a
    /// bare status code).
    pub async fn delete_save(&self, id: i64) -> Result<u16, RommError> {
        self.post_delete("/api/saves/delete", serde_json::json!({"saves": [id]}))
            .await
    }

    /// `POST /api/states/delete {"states": [id]}`
    /// (`grid_launcher/ui/mixins/details_view_mixin.py:1303`). Same status
    /// contract as [`Self::delete_save`].
    pub async fn delete_state(&self, id: i64) -> Result<u16, RommError> {
        self.post_delete("/api/states/delete", serde_json::json!({"states": [id]}))
            .await
    }

    /// Deletes ONE save record. RomM's bulk delete stops at the first
    /// missing id with a 404 and keeps every later id, so retention never
    /// batches. HTTP 404/410 mean the record is already gone: `Ok`. RomM
    /// 5.5+ also refuses a whole batch with 409 when a sync channel holds
    /// any of its records ([`is_sync_channel_lock`]), one more reason to
    /// delete one record at a time.
    pub async fn delete_save_record(&self, id: i64) -> Result<(), RommError> {
        delete_outcome(self.delete_save(id).await?)
    }

    /// Deletes ONE state record; same contract as
    /// [`Self::delete_save_record`].
    pub async fn delete_state_record(&self, id: i64) -> Result<(), RommError> {
        delete_outcome(self.delete_state(id).await?)
    }

    async fn post_delete(&self, path: &str, body: Value) -> Result<u16, RommError> {
        let resp = self
            .http
            .post(self.endpoint(path)?)
            .header(AUTHORIZATION, self.auth.clone())
            .json(&body)
            .send()
            .await
            .map_err(|e| RommError::Connection(e.without_url().to_string()))?;
        let status = resp.status();
        if let Some(e) = self.auth_error(status) {
            return Err(e);
        }
        Ok(status.as_u16())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(query: &[(&str, String)], key: &str, value: &str) -> bool {
        query.iter().any(|(k, v)| *k == key && v == value)
    }

    fn has_key(query: &[(&str, String)], key: &str) -> bool {
        query.iter().any(|(k, _)| *k == key)
    }

    #[test]
    fn save_upload_query_sends_autocleanup_only_with_a_slot_and_a_limit() {
        // Slot and limit: the server owns this rom+slot group.
        let q = save_upload_query("42", "xemu", Some("shared-media"), 10);
        assert!(has(&q, "rom_id", "42"));
        assert!(has(&q, "emulator", "xemu"));
        assert!(has(&q, "overwrite", "true"));
        assert!(has(&q, "slot", "shared-media"));
        assert!(has(&q, "autocleanup", "true"));
        assert!(has(&q, "autocleanup_limit", "10"));

        // No slot: the server never cleans null-slot saves, so no params.
        let q = save_upload_query("42", "Snes9x", None, 10);
        assert!(!has_key(&q, "slot"));
        assert!(!has_key(&q, "autocleanup"));
        assert!(!has_key(&q, "autocleanup_limit"));

        // A blank slot is no slot.
        let q = save_upload_query("42", "Snes9x", Some(""), 10);
        assert!(!has_key(&q, "slot"));
        assert!(!has_key(&q, "autocleanup"));
        assert!(!has_key(&q, "autocleanup_limit"));

        // Limit 0 means unlimited: the slot goes out, autocleanup does not.
        let q = save_upload_query("42", "Redream", Some("vmu0"), 0);
        assert!(has(&q, "slot", "vmu0"));
        assert!(!has_key(&q, "autocleanup"));
        assert!(!has_key(&q, "autocleanup_limit"));
    }

    #[test]
    fn a_409_is_a_sync_channel_lock_and_nothing_else_is() {
        let http = |status| RommError::Http {
            status,
            excerpt: String::new(),
        };
        assert!(is_sync_channel_lock(&http(409)));
        assert!(is_sync_channel_lock(&RommError::Http {
            status: 409,
            excerpt:
                "{\"detail\":\"a.srm belongs to a sync channel and can't be changed directly\"}"
                    .into(),
        }));
        for status in [400u16, 403, 404, 410, 422, 500, 503] {
            assert!(!is_sync_channel_lock(&http(status)), "{status}");
        }
        assert!(!is_sync_channel_lock(&RommError::Forbidden));
        assert!(!is_sync_channel_lock(&RommError::Connection("x".into())));
        // The delete helpers build the 409 with no excerpt; it still counts.
        assert!(is_sync_channel_lock(&delete_outcome(409).unwrap_err()));
    }

    #[test]
    fn delete_status_counts_404_and_410_as_already_gone() {
        for status in [200u16, 204, 404, 410] {
            assert!(delete_status_is_success(status), "{status}");
        }
        for status in [400u16, 409, 422, 500, 502] {
            assert!(!delete_status_is_success(status), "{status}");
        }
    }
}

//! itch.io: the store's contracts. See `docs/stores-itch-plan.md`
//! ("User decisions", "Contracts" and "Spike results").
//!
//! Phase 0 holds only what every later phase agrees on: the public OAuth
//! client values ([`ITCH_CLIENT_ID`], the redirect URIs, [`ITCH_SCOPES`])
//! and [`ItchMeta`], an itch row's `store_meta` JSON. The web API, OAuth,
//! the butlerd client, installs and launches come in later phases, under
//! this folder. butler is the managed tool
//! ([`super::tools::StoreTool::Butler`]).
//!
//! Secrets: butler keeps the itch credential in its own `butler.db` under
//! `<data_dir>/stores/butler/`; GRID never holds the OAuth token, and
//! nothing here is a secret. The client id is public.

pub mod auth;
pub mod butlerd;
pub mod list;
pub mod types;

use serde::{Deserialize, Serialize};

/// GRID's OAuth application on itch.io (public; PKCE, no client secret).
pub const ITCH_CLIENT_ID: &str = "5c627be71bdcab532d6ff92fe96b98b9";

/// The loopback redirect registered for [`ITCH_CLIENT_ID`].
pub const ITCH_REDIRECT_URI: &str = "http://127.0.0.1:41275/itch/callback";

/// The out-of-band redirect: itch shows the code and the user pastes it
/// (when the loopback port is busy or the browser step fails).
pub const ITCH_OOB_REDIRECT_URI: &str = "urn:ietf:wg:oauth:2.0:oob";

/// The OAuth scopes GRID asks for, space-separated.
pub const ITCH_SCOPES: &str = "profile:me profile:owned";

/// What GRID keeps about one installed itch.io game (a row's
/// `store_meta`). Never a token: the column is never serialized to IPC.
///
/// Every field defaults, so a row written by an older or newer build reads
/// back; unknown keys are dropped on the next write.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ItchMeta {
    /// itch's game id (the row's `store_id` too).
    pub game_id: i64,
    /// The installed upload.
    pub upload_id: i64,
    /// The upload's wharf build, `None` for an upload without builds.
    pub build_id: Option<i64>,
    /// butler's cave id for this install (a UUID string).
    pub cave_id: String,
    /// The owned key the install was made with, `None` for a free game.
    pub download_key_id: Option<i64>,
    /// The upload's platform as GRID runs it: `"linux"`, `"windows"` or
    /// `"osx"`.
    pub platform: String,
    /// The upload was a Windows installer GRID ran itself (butler only
    /// copies an installer into the folder).
    pub via_installer: bool,
    /// The Proton prefix, `None` for a native game.
    pub prefix: Option<String>,
    /// What GRID launches.
    pub launch_target: ItchLaunchTarget,
    /// The game's folder (butler's install folder).
    pub install_dir: String,
    /// The version the UI shows: the build's user version, else the
    /// upload's name.
    pub version_label: String,
}

/// The executable GRID starts for an itch.io game, and its arguments.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ItchLaunchTarget {
    /// The executable, absolute.
    pub path: String,
    /// Its arguments, `None` for none given.
    pub args: Option<Vec<String>>,
}

impl ItchMeta {
    /// The meta stored in a row's `store_meta`; a blank or unreadable value
    /// reads as the default.
    pub fn from_json(text: &str) -> ItchMeta {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// The JSON for a row's `store_meta`.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_round_trips_and_tolerates_old_or_blank_values() {
        let meta = ItchMeta {
            game_id: 48,
            upload_id: 1207,
            build_id: Some(9001),
            cave_id: "0b0f3a3e-1c2d-4e5f-8a9b-0c1d2e3f4a5b".into(),
            download_key_id: Some(77),
            platform: "windows".into(),
            via_installer: true,
            prefix: Some("/games/itch/prefixes/48".into()),
            launch_target: ItchLaunchTarget {
                path: "/games/itch/starlight/Starlight.exe".into(),
                args: Some(vec!["-windowed".into()]),
            },
            install_dir: "/games/itch/starlight".into(),
            version_label: "1.0.3".into(),
        };
        let json = meta.to_json();
        assert_eq!(ItchMeta::from_json(&json), meta);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        for key in [
            "game_id",
            "upload_id",
            "build_id",
            "cave_id",
            "download_key_id",
            "platform",
            "via_installer",
            "prefix",
            "launch_target",
            "install_dir",
            "version_label",
        ] {
            assert!(value.get(key).is_some(), "{key}");
        }
        assert_eq!(value["launch_target"]["path"], meta.launch_target.path);

        let native = ItchMeta {
            game_id: 5,
            platform: "linux".into(),
            ..Default::default()
        };
        assert_eq!(ItchMeta::from_json(&native.to_json()), native);
        assert_eq!(ItchMeta::from_json(""), ItchMeta::default());
        assert_eq!(ItchMeta::from_json("not json"), ItchMeta::default());
        let old = ItchMeta::from_json(r#"{"game_id":5,"unknown":true}"#);
        assert_eq!(old.game_id, 5);
        assert_eq!(old.launch_target, ItchLaunchTarget::default());
    }

    #[test]
    fn the_oauth_values_are_the_registered_ones() {
        assert_eq!(ITCH_CLIENT_ID.len(), 32);
        assert!(ITCH_REDIRECT_URI.starts_with("http://127.0.0.1:41275/"));
        assert_eq!(ITCH_OOB_REDIRECT_URI, "urn:ietf:wg:oauth:2.0:oob");
        assert_eq!(ITCH_SCOPES, "profile:me profile:owned");
    }
}

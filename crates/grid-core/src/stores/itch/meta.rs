//! An itch.io row's `store_meta` JSON. Never a token: nothing in here is a
//! secret, and the column is never serialized to IPC.
//!
//! Every field defaults, so a row written by an older or newer build reads
//! back; unknown keys are dropped on the next write.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::stores::gog::row::relative_path;

/// What GRID keeps about one installed itch.io game (a row's
/// `store_meta`).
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
    /// The build GRID runs, as GRID runs it: `"linux"`, `"windows"` or
    /// `"macos"` ([`super::launch::TargetPlatform::as_str`]).
    pub platform: String,
    /// The upload was a Windows installer GRID ran itself (butler only
    /// copies an installer into the folder). The game is then in
    /// [`super::installer::GAME_SUBDIR`] under `install_dir`.
    pub via_installer: bool,
    /// The Proton prefix, `None` for a native game.
    pub prefix: Option<String>,
    /// What GRID launches.
    pub launch_target: ItchLaunchTarget,
    /// butler's install folder (the cave's).
    pub install_dir: String,
    /// The version the UI shows: the build's user version, else the
    /// upload's name, else the build number.
    pub version_label: String,
    /// The installed upload's file name (`frog-linux.zip`,
    /// `Frog-Setup.exe`), for Details' Build fact; `""` for a row written
    /// before GRID kept it.
    pub build_file: String,
}

/// The executable GRID starts for an itch.io game, and its arguments.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ItchLaunchTarget {
    /// The executable, relative to [`ItchMeta::install_dir`], `/`
    /// separated (`"bin/Frog.x86_64"`, `"game/Frog.exe"`); `""` when GRID
    /// found none (Game Settings asks the user).
    pub path: String,
    /// Its arguments (an `.itch.toml` action's), `None` for none given.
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

    /// The launch target as an absolute path, `None` when there is none or
    /// it is not a plain relative path (absolute, `..`, a drive letter).
    pub fn executable(&self) -> Option<PathBuf> {
        let dir = self.install_dir.trim();
        if dir.is_empty() {
            return None;
        }
        relative_path(&self.launch_target.path).map(|rel| PathBuf::from(dir).join(rel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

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
            prefix: Some("/games/itch/starlight/game/prefix".into()),
            launch_target: ItchLaunchTarget {
                path: "game/Starlight.exe".into(),
                args: Some(vec!["-windowed".into()]),
            },
            install_dir: "/games/itch/starlight".into(),
            version_label: "1.0.3".into(),
            build_file: "Starlight-Setup.exe".into(),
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
            "build_file",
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
    fn the_executable_is_the_target_under_the_install_folder() {
        let mut meta = ItchMeta {
            install_dir: "/games/itch/frog".into(),
            launch_target: ItchLaunchTarget {
                path: "bin/frog.x86_64".into(),
                args: None,
            },
            ..Default::default()
        };
        assert_eq!(
            meta.executable(),
            Some(
                Path::new("/games/itch/frog")
                    .join("bin")
                    .join("frog.x86_64")
            )
        );
        for bad in ["", "../escape", "/bin/sh", "C:\\x.exe"] {
            meta.launch_target.path = bad.into();
            assert_eq!(meta.executable(), None, "{bad:?}");
        }
        meta.launch_target.path = "frog".into();
        meta.install_dir = " ".into();
        assert_eq!(meta.executable(), None);
    }
}

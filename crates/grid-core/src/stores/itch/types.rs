//! butlerd's JSON payloads: the shared contract between the butlerd client
//! (`butlerd.rs`), the library mapping (`list.rs`) and the e2e fake butler
//! (`e2e/fake-tools/butler.mjs`).
//!
//! Field names follow butler's `butlerd/types.go` and go-itchio's
//! `types.go` (camelCase on the wire). Every struct is lenient: unknown
//! fields are ignored and missing ones take their default, so a newer butler
//! that adds fields still parses. See `docs/stores-itch-plan.md`
//! "Spike results".

use serde::{Deserialize, Serialize};

/// An itch.io user (`itchio.User`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub url: String,
    pub cover_url: String,
}

/// A saved butlerd login (`butlerd.Profile`). `id` is the itch user id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub id: i64,
    pub user: Option<User>,
}

/// The architectures one OS supports: `"all"`, `"386"`, `"amd64"`, or
/// absent (`itchio.Architectures`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Platforms {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub windows: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linux: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub osx: Option<String>,
}

/// An itch.io page (`itchio.Game`). `kind` is the wire `type`: `default`,
/// `flash`, `unity`, `java` or `html`. `classification` is `game`, `tool`,
/// `assets`, `game_mod`, `physical_game`, `soundtrack`, `other`, `comic` or
/// `book`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Game {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub short_text: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub classification: String,
    pub cover_url: String,
    pub still_cover_url: String,
    pub platforms: Platforms,
    pub user: Option<User>,
    /// The lowest price in cents; absent (0) for a free page.
    #[serde(skip_serializing_if = "is_zero")]
    pub min_price: i64,
    /// The page sells something.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_be_bought: bool,
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

/// One of the user's itch.io collections (`itchio.Collection`, the fields
/// GRID uses). itch.io gives a collection no cover.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Collection {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub games_count: i64,
    pub updated_at: String,
    pub private: bool,
}

/// One game in a collection (`itchio.CollectionGame`). `position` is the
/// game's place in the collection, as itch.io orders it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectionGame {
    pub collection_id: i64,
    pub game_id: i64,
    pub game: Option<Game>,
    pub position: i64,
    pub blurb: String,
}

/// One owned game (`itchio.DownloadKey`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DownloadKey {
    pub id: i64,
    pub game_id: i64,
    pub game: Option<Game>,
    pub owner_id: i64,
}

/// A wharf build of an upload (`itchio.Build`). `user_version` is the
/// developer's version label, often blank.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Build {
    pub id: i64,
    pub upload_id: i64,
    pub game_id: i64,
    pub version: i64,
    pub user_version: String,
}

/// One downloadable file of a game (`itchio.Upload`). `kind` is the wire
/// `type`: `default`, `flash`, `unity`, `java`, `html`, `soundtrack`, `book`,
/// `video`, `documentation`, `mod`, `audio_assets`, `graphical_assets`,
/// `sourcecode` or `other`. `build_id` is 0 for an upload without wharf
/// builds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Upload {
    pub id: i64,
    /// `hosted`, `build` or `external`; butler refuses known-bad external
    /// hosts early from `storage` and `host`, so `Install.Queue` must pass
    /// them back.
    pub storage: String,
    pub host: String,
    pub filename: String,
    pub display_name: String,
    pub size: i64,
    pub channel_name: String,
    pub build: Option<Build>,
    pub build_id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub demo: bool,
    pub preorder: bool,
    pub platforms: Platforms,
}

/// Where a cave is installed (`butlerd.CaveInstallInfo`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaveInstallInfo {
    pub installed_size: i64,
    pub install_location: String,
    pub install_folder: String,
}

/// An installed game (`butlerd.Cave`). The id is a UUID string.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cave {
    pub id: String,
    pub game: Option<Game>,
    pub upload: Option<Upload>,
    pub build: Option<Build>,
    pub install_info: Option<CaveInstallInfo>,
}

/// A registered install location (`butlerd.InstallLocationSummary`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstallLocation {
    pub id: String,
    pub path: String,
}

/// `Install.Queue`'s result (`butlerd.InstallQueueResult`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstallQueueResult {
    pub id: String,
    pub reason: String,
    pub cave_id: String,
    pub game: Option<Game>,
    pub upload: Option<Upload>,
    pub build: Option<Build>,
    pub install_folder: String,
    pub staging_folder: String,
    pub install_location_id: String,
}

/// The `Progress` notification during `Install.Perform`: `progress` is
/// 0..1, `eta` seconds, `bps` bytes per second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub progress: f64,
    pub eta: f64,
    pub bps: f64,
}

/// The `TaskStarted` notification. `kind` is the wire `type`: `download`,
/// `install`, `uninstall`, `update` or `heal`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TaskStarted {
    pub reason: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub total_size: i64,
}

/// One update choice in `CheckUpdate`'s result (`butlerd.GameUpdateChoice`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameUpdateChoice {
    pub upload: Option<Upload>,
    pub build: Option<Build>,
    pub confidence: f64,
}

/// One cave with an update (`butlerd.GameUpdate`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameUpdate {
    pub cave_id: String,
    pub game: Option<Game>,
    pub direct: bool,
    pub choices: Vec<GameUpdateChoice>,
}

/// The launch candidate butler found (`dash.Candidate`, the fields GRID
/// uses). `flavor` is `linux`, `windows`, `macos`, `app-macos`, `script`,
/// `jar`, `html`, `love`, `msi`, `rom`, …; `arch` is `386`, `amd64`, `arm64`,
/// `universal`, ….
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Candidate {
    pub path: String,
    pub flavor: String,
    pub arch: String,
    pub size: i64,
}

/// How butler would start a target (`butlerd.StrategyResult`). `strategy` is
/// `native`, `html`, `url`, `shell` or `runtime`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StrategyResult {
    pub strategy: String,
    pub full_target_path: String,
    pub candidate: Option<Candidate>,
}

/// The manifest action of a target (`.itch.toml`, or one butler made up).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchAction {
    pub name: String,
    pub path: String,
    pub args: Vec<String>,
}

/// One entry of `Launch.GetTargets` (`butlerd.LaunchTarget`), best first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchTarget {
    pub action: Option<LaunchAction>,
    pub strategy: Option<StrategyResult>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owned_key_parses_from_butler_json() {
        let json = r#"{"id":7,"gameId":48,"ownerId":3,"createdAt":"2026-01-01T00:00:00Z",
            "game":{"id":48,"url":"https://dev.itch.io/frog","title":"Frog","type":"default",
            "classification":"game","coverUrl":"https://img/c.png","minPrice":0,
            "platforms":{"windows":"all","linux":"amd64"}}}"#;
        let key: DownloadKey = serde_json::from_str(json).unwrap();
        let game = key.game.unwrap();
        assert_eq!((key.id, key.game_id, game.id), (7, 48, 48));
        assert_eq!(game.kind, "default");
        assert_eq!(game.platforms.linux.as_deref(), Some("amd64"));
        assert_eq!(game.platforms.osx, None);
    }

    #[test]
    fn a_collection_game_parses_with_its_price() {
        let json = r#"{"collectionId":5,"gameId":48,"position":2,"blurb":"",
            "game":{"id":48,"title":"Frog","minPrice":499,"canBeBought":true,"type":"default"}}"#;
        let item: CollectionGame = serde_json::from_str(json).unwrap();
        let game = item.game.unwrap();
        assert_eq!((item.collection_id, item.position), (5, 2));
        assert_eq!((game.min_price, game.can_be_bought), (499, true));
        let free: Game = serde_json::from_str(r#"{"id":1}"#).unwrap();
        assert_eq!(free.min_price, 0);
        // A free page goes back to butler without price fields.
        let wire = serde_json::to_value(&free).unwrap();
        assert!(wire.get("minPrice").is_none() && wire.get("canBeBought").is_none());
        let c: Collection =
            serde_json::from_str(r#"{"id":9,"title":"Cozy","gamesCount":3,"private":true}"#)
                .unwrap();
        assert_eq!((c.id, c.games_count, c.private), (9, 3, true));
    }

    #[test]
    fn a_launch_target_parses_with_unknown_fields() {
        let json = r#"{"action":{"name":"Frog","path":"frog.x86_64"},
            "host":{"runtime":{"platform":"linux"}},
            "strategy":{"strategy":"native","fullTargetPath":"/g/frog/frog.x86_64",
            "candidate":{"path":"frog.x86_64","mode":493,"depth":1,"flavor":"linux","arch":"amd64","size":10}}}"#;
        let target: LaunchTarget = serde_json::from_str(json).unwrap();
        let strategy = target.strategy.unwrap();
        assert_eq!(strategy.strategy, "native");
        assert_eq!(strategy.candidate.unwrap().flavor, "linux");
        assert!(target.action.unwrap().args.is_empty());
    }
}

//! The Steam client's collections: Favorites, Hidden, the user's own
//! (handmade) collections and the dynamic ones GRID can evaluate. Read-only:
//! GRID never writes Steam's files.
//!
//! Where they live: `<root>/userdata/<accountid>/config/cloudstorage/
//! cloud-storage-namespace-1.json` (accountid = SteamID64 −
//! 76561197960265728). The top level is a JSON array of `[key, entry]`
//! pairs; GRID keeps the keys that start `user-collections.`. An entry is
//! `{key, timestamp, version, value?, is_deleted?}`; `is_deleted` entries
//! (tombstones) are skipped; `value` is a string holding the collection's
//! JSON: `{id, name, added: [appid], removed: [appid], filterSpec?}`.
//! Members are `added` minus `removed`. Ids are opaque: `favorite`
//! (Favorites), `hidden` (Hidden), `uc-…` (made in Steam), `srm-…` (made by
//! steam-rom-manager) and anything else.
//!
//! `cloud-storage-namespace-1.modified.json` (same format, the changes
//! Steam hasn't synced yet) is laid over the main file key by key when it
//! is there and not empty. Steam's older LevelDB store is not read.
//!
//! **Dynamic collections** (a `filterSpec` with a non-empty filter group or
//! a search text) are evaluated only when GRID can do it from what it
//! already has. `filterGroups[i]` is a category, its `rgOptions` the chosen
//! values; `bAcceptUnion` makes a group OR its options (else AND); groups
//! are ANDed. GRID supports:
//!
//! - group 1, play state: 1 Installed, 2 Ready to play (read as installed:
//!   GRID has no streaming), 3 Played previously, 4 Unplayed. 3 and 4 need
//!   the owned list's last-played times ([`GameFacts::played_known`]);
//! - `strSearchText`: the game's name contains it, ignoring case.
//!
//! Every other group (0 app type, 2 features, 3 genres and store tags, 4
//! store categories, 5 partner, 6 friends, …) or any other play-state
//! option needs data GRID doesn't have: a collection that uses one is left
//! out whole, never shown with the wrong games.
//!
//! Privacy: a parse error's text can quote the file, so it is never
//! formatted, logged or returned; a file that doesn't parse is
//! [`SteamCollectionsError::Unreadable`].

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{LocalAccount, SteamId};

/// The main file's name, under `config/cloudstorage/`.
pub const NAMESPACE_FILE: &str = "cloud-storage-namespace-1.json";
/// The not-yet-synced changes, laid over the main file.
pub const MODIFIED_FILE: &str = "cloud-storage-namespace-1.modified.json";
/// The key prefix of a collection entry.
pub const KEY_PREFIX: &str = "user-collections.";
/// Steam's id for Favorites.
pub const FAVORITES_ID: &str = "favorite";
/// Steam's id for Hidden.
pub const HIDDEN_ID: &str = "hidden";
/// Favorites' name in GRID (Steam stores none).
pub const FAVORITES_NAME: &str = "Favorites";
/// The hidden games' collection name in GRID, for every store.
pub const HIDDEN_NAME: &str = "Hidden games";

/// What kind of collection it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamCollectionKind {
    Favorites,
    Handmade,
    Dynamic,
    Hidden,
}

/// One collection as Steam stores it (not yet matched to GRID's games).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCollection {
    pub id: String,
    pub name: String,
    /// `added` minus `removed`, Steam's order, each once.
    pub members: Vec<u32>,
    /// A filter spec with something chosen (`None`: a handmade list).
    pub filter: Option<FilterSpec>,
}

/// A dynamic collection's filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterSpec {
    /// `filterGroups`, by index: the chosen options and `bAcceptUnion`.
    pub groups: Vec<FilterGroup>,
    pub search: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterGroup {
    pub options: Vec<i64>,
    pub union: bool,
}

/// The play-state group's index in `filterGroups`.
const PLAY_STATE_GROUP: usize = 1;
const PLAY_INSTALLED: i64 = 1;
const PLAY_READY: i64 = 2;
const PLAY_PLAYED: i64 = 3;
const PLAY_UNPLAYED: i64 = 4;

/// Why the collections can't be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamCollectionsError {
    /// The file is there but isn't the JSON GRID expects (or can't be
    /// read). Never "no collections".
    Unreadable,
}

/// What GRID knows about one of its Steam games, for matching and for
/// dynamic collections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFacts {
    pub appid: u32,
    pub name: String,
    pub installed: bool,
    /// Steam's last-played time or GRID's own says it was played.
    pub played: bool,
}

/// One collection matched to GRID's games.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamCollection {
    pub id: String,
    pub name: String,
    pub kind: SteamCollectionKind,
    /// GRID's games in it (Hidden's members left out of every other
    /// collection), Steam's order for a handmade one, name order for a
    /// dynamic one.
    pub appids: Vec<u32>,
    /// Members GRID doesn't list here: non-Steam shortcuts, apps that
    /// aren't games GRID has, and hidden games (a dynamic one counts the
    /// hidden games its filters match). Always 0 for Hidden.
    pub not_shown: u32,
}

/// Every collection GRID shows, in its order, and the hidden games.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamCollections {
    /// Favorites first, handmade and dynamic A–Z, Hidden last. An empty
    /// Favorites or Hidden is left out; an empty handmade one stays.
    pub collections: Vec<SteamCollection>,
    /// The members of Steam's Hidden that GRID has (they leave every other
    /// view).
    pub hidden: Vec<u32>,
}

/// A SteamID64's account id (the `userdata/` folder's name).
pub fn userdata_dir(root: &Path, id: SteamId) -> PathBuf {
    root.join("userdata").join(id.account_id().to_string())
}

/// The account whose collections GRID reads: the connected SteamID64 when
/// its `userdata/` folder exists, else the most recent account on this
/// computer when its folder exists. Never a merge of accounts.
pub fn choose_account(
    root: &Path,
    connected: Option<SteamId>,
    accounts: &[LocalAccount],
) -> Option<PathBuf> {
    if let Some(id) = connected {
        let dir = userdata_dir(root, id);
        if dir.is_dir() {
            return Some(dir);
        }
    }
    accounts
        .iter()
        .find(|account| account.most_recent)
        .map(|account| userdata_dir(root, account.steam_id))
        .filter(|dir| dir.is_dir())
}

/// The cloud-storage folder of a `userdata/<accountid>` folder.
pub fn cloudstorage_dir(userdata: &Path) -> PathBuf {
    userdata.join("config").join("cloudstorage")
}

/// Reads an account's collections. A missing main file is no collections;
/// one that doesn't parse is [`SteamCollectionsError::Unreadable`]. The
/// overlay is ignored when missing, empty or unreadable.
pub fn read_collections(userdata: &Path) -> Result<Vec<RawCollection>, SteamCollectionsError> {
    let dir = cloudstorage_dir(userdata);
    let main = match std::fs::read_to_string(dir.join(NAMESPACE_FILE)) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(SteamCollectionsError::Unreadable),
    };
    let overlay = std::fs::read_to_string(dir.join(MODIFIED_FILE)).ok();
    parse_files(main.as_deref(), overlay.as_deref())
}

/// The collections in the main file's text with the overlay's entries laid
/// over it key by key.
pub fn parse_files(
    main: Option<&str>,
    overlay: Option<&str>,
) -> Result<Vec<RawCollection>, SteamCollectionsError> {
    let mut entries = match main {
        Some(text) if !text.trim().is_empty() => {
            parse_entries(text).ok_or(SteamCollectionsError::Unreadable)?
        }
        _ => BTreeMap::new(),
    };
    if let Some(text) = overlay.filter(|text| !text.trim().is_empty()) {
        match parse_entries(text) {
            Some(changes) => entries.extend(changes),
            None => tracing::debug!("Steam: couldn't read the collections' unsynced changes"),
        }
    }
    let mut collections: Vec<RawCollection> = entries.into_values().flatten().collect();
    collections.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(collections)
}

/// Every `user-collections.` entry by key: `Some` collection, or `None`
/// for a tombstone (or a value that isn't a collection), so an overlay's
/// tombstone removes the main file's entry. `None` when the text isn't a
/// JSON array.
fn parse_entries(text: &str) -> Option<BTreeMap<String, Option<RawCollection>>> {
    let value: Value = serde_json::from_str(text).ok()?;
    let items = value.as_array()?;
    let mut out = BTreeMap::new();
    for item in items {
        let Some(pair) = item.as_array() else {
            continue;
        };
        let (Some(key), Some(entry)) = (pair.first().and_then(Value::as_str), pair.get(1)) else {
            continue;
        };
        if !key.starts_with(KEY_PREFIX) {
            continue;
        }
        out.insert(key.to_string(), parse_entry(entry));
    }
    Some(out)
}

fn parse_entry(entry: &Value) -> Option<RawCollection> {
    if entry.get("is_deleted").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let value: Value = serde_json::from_str(entry.get("value")?.as_str()?).ok()?;
    let id = value.get("id")?.as_str()?.trim().to_string();
    if id.is_empty() {
        return None;
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let removed: HashSet<u32> = appids(value.get("removed")).into_iter().collect();
    let mut seen = HashSet::new();
    let members = appids(value.get("added"))
        .into_iter()
        .filter(|id| !removed.contains(id) && seen.insert(*id))
        .collect();
    Some(RawCollection {
        id,
        name,
        members,
        filter: value.get("filterSpec").and_then(parse_filter),
    })
}

fn appids(value: Option<&Value>) -> Vec<u32> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_u64().and_then(|id| u32::try_from(id).ok()))
                .filter(|id| *id != 0)
                .collect()
        })
        .unwrap_or_default()
}

/// A filter spec that chooses something; `None` when every group is empty
/// and there is no search text (then the collection is handmade).
fn parse_filter(spec: &Value) -> Option<FilterSpec> {
    let search = spec
        .get("strSearchText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let groups: Vec<FilterGroup> = spec
        .get("filterGroups")
        .and_then(Value::as_array)
        .map(|groups| {
            groups
                .iter()
                .map(|group| FilterGroup {
                    options: group
                        .get("rgOptions")
                        .and_then(Value::as_array)
                        .map(|opts| opts.iter().map(option_value).collect())
                        .unwrap_or_default(),
                    union: group
                        .get("bAcceptUnion")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default();
    let chosen = !search.is_empty() || groups.iter().any(|g| !g.options.is_empty());
    chosen.then_some(FilterSpec { groups, search })
}

/// An option as a number; anything else (a string, an object) is a value
/// GRID can't evaluate (−1).
fn option_value(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
        .unwrap_or(-1)
}

/// Whether GRID can evaluate `spec` (see the module docs). `played_known`:
/// GRID has the owned list's last-played times.
pub fn supported(spec: &FilterSpec, played_known: bool) -> bool {
    spec.groups.iter().enumerate().all(|(index, group)| {
        group.options.is_empty()
            || (index == PLAY_STATE_GROUP
                && group.options.iter().all(|opt| match *opt {
                    PLAY_INSTALLED | PLAY_READY => true,
                    PLAY_PLAYED | PLAY_UNPLAYED => played_known,
                    _ => false,
                }))
    })
}

fn play_state(option: i64, game: &GameFacts) -> bool {
    match option {
        PLAY_INSTALLED | PLAY_READY => game.installed,
        PLAY_PLAYED => game.played,
        PLAY_UNPLAYED => !game.played,
        _ => false,
    }
}

/// Whether `game` passes a supported `spec`.
pub fn matches(spec: &FilterSpec, game: &GameFacts) -> bool {
    if !spec.search.is_empty()
        && !game
            .name
            .to_lowercase()
            .contains(&spec.search.to_lowercase())
    {
        return false;
    }
    spec.groups.iter().enumerate().all(|(index, group)| {
        if group.options.is_empty() || index != PLAY_STATE_GROUP {
            return true;
        }
        let mut each = group.options.iter().map(|opt| play_state(*opt, game));
        if group.union {
            each.any(|ok| ok)
        } else {
            each.all(|ok| ok)
        }
    })
}

fn kind_of(raw: &RawCollection) -> SteamCollectionKind {
    match raw.id.as_str() {
        FAVORITES_ID => SteamCollectionKind::Favorites,
        HIDDEN_ID => SteamCollectionKind::Hidden,
        _ if raw.filter.is_some() => SteamCollectionKind::Dynamic,
        _ => SteamCollectionKind::Handmade,
    }
}

/// Matches Steam's collections to GRID's games: members GRID doesn't have
/// are dropped, Hidden's members leave every other collection, a dynamic
/// collection GRID can't evaluate is left out, and the order is Favorites,
/// handmade and dynamic A–Z (ignoring case), Hidden. `played_known`: GRID
/// has the owned list's last-played times.
pub fn assemble(
    raw: &[RawCollection],
    games: &[GameFacts],
    played_known: bool,
) -> SteamCollections {
    let by_id: HashMap<u32, &GameFacts> = games.iter().map(|g| (g.appid, g)).collect();
    let hidden: Vec<u32> = raw
        .iter()
        .find(|c| c.id == HIDDEN_ID)
        .map(|c| {
            c.members
                .iter()
                .copied()
                .filter(|id| by_id.contains_key(id))
                .collect()
        })
        .unwrap_or_default();
    let hidden_set: HashSet<u32> = hidden.iter().copied().collect();
    let mut favorites = None;
    let mut middle = Vec::new();
    for c in raw {
        let kind = kind_of(c);
        let (appids, not_shown): (Vec<u32>, u32) = match (kind, &c.filter) {
            (SteamCollectionKind::Hidden, _) => continue,
            (SteamCollectionKind::Dynamic, Some(spec)) => {
                if !supported(spec, played_known) {
                    continue;
                }
                let (mut hits, hid): (Vec<&GameFacts>, Vec<&GameFacts>) = games
                    .iter()
                    .filter(|g| matches(spec, g))
                    .partition(|g| !hidden_set.contains(&g.appid));
                hits.sort_by_cached_key(|g| (g.name.to_lowercase(), g.appid));
                (
                    hits.into_iter().map(|g| g.appid).collect(),
                    hid.len() as u32,
                )
            }
            _ => {
                let mut seen = HashSet::new();
                let members: Vec<u32> = c
                    .members
                    .iter()
                    .copied()
                    .filter(|id| seen.insert(*id))
                    .collect();
                let listed: Vec<u32> = members
                    .iter()
                    .copied()
                    .filter(|id| by_id.contains_key(id) && !hidden_set.contains(id))
                    .collect();
                let not_shown = (members.len() - listed.len()) as u32;
                (listed, not_shown)
            }
        };
        let collection = SteamCollection {
            id: c.id.clone(),
            name: if kind == SteamCollectionKind::Favorites {
                FAVORITES_NAME.to_string()
            } else {
                c.name.clone()
            },
            kind,
            appids,
            not_shown,
        };
        if kind == SteamCollectionKind::Favorites {
            favorites = Some(collection);
        } else {
            middle.push(collection);
        }
    }
    middle.sort_by_cached_key(|c| (c.name.to_lowercase(), c.id.clone()));
    let mut collections: Vec<SteamCollection> = favorites
        .into_iter()
        .filter(|c| !c.appids.is_empty())
        .collect();
    collections.extend(middle);
    if !hidden.is_empty() {
        collections.push(SteamCollection {
            id: HIDDEN_ID.to_string(),
            name: HIDDEN_NAME.to_string(),
            kind: SteamCollectionKind::Hidden,
            appids: hidden.clone(),
            not_shown: 0,
        });
    }
    SteamCollections {
        collections,
        hidden,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(id: &str, value: Value) -> Value {
        json!([
            format!("{KEY_PREFIX}{id}"),
            {"key": format!("{KEY_PREFIX}{id}"), "timestamp": 1, "version": "1", "value": value.to_string()}
        ])
    }

    fn tombstone(id: &str) -> Value {
        json!([
            format!("{KEY_PREFIX}{id}"),
            {"key": format!("{KEY_PREFIX}{id}"), "timestamp": 2, "version": "2", "is_deleted": true}
        ])
    }

    fn list(id: &str, name: &str, added: &[u32], removed: &[u32]) -> Value {
        entry(
            id,
            json!({"id": id, "name": name, "added": added, "removed": removed}),
        )
    }

    fn dynamic(id: &str, name: &str, groups: Value, search: &str) -> Value {
        entry(
            id,
            json!({"id": id, "name": name, "added": [], "removed": [],
                   "filterSpec": {"nFormatVersion": 2, "strSearchText": search, "filterGroups": groups}}),
        )
    }

    fn groups(play: &[i64], union: bool) -> Value {
        let mut out: Vec<Value> = (0..9)
            .map(|_| json!({"rgOptions": [], "bAcceptUnion": false}))
            .collect();
        out[PLAY_STATE_GROUP] = json!({"rgOptions": play, "bAcceptUnion": union});
        Value::Array(out)
    }

    fn game(appid: u32, name: &str, installed: bool, played: bool) -> GameFacts {
        GameFacts {
            appid,
            name: name.into(),
            installed,
            played,
        }
    }

    fn games() -> Vec<GameFacts> {
        vec![
            game(10, "Alpha", true, true),
            game(20, "Bravo", true, false),
            game(30, "Charlie", false, true),
            game(40, "Delta", false, false),
        ]
    }

    fn text(items: Vec<Value>) -> String {
        Value::Array(items).to_string()
    }

    fn names(out: &SteamCollections) -> Vec<(&str, SteamCollectionKind, Vec<u32>)> {
        out.collections
            .iter()
            .map(|c| (c.name.as_str(), c.kind, c.appids.clone()))
            .collect()
    }

    #[test]
    fn handmade_favorites_hidden_and_srm_are_read_with_tombstones_skipped() {
        let main = text(vec![
            list("favorite", "", &[30, 10, 999], &[]),
            list("hidden", "", &[40], &[]),
            list("uc-abc", "zeta picks", &[20, 10, 20], &[10]),
            list("srm-1", "Emulated", &[30], &[]),
            tombstone("uc-gone"),
            json!(["some-other-key", {"value": "{}"}]),
            json!("not a pair"),
        ]);
        let raw = parse_files(Some(&main), None).unwrap();
        assert_eq!(raw.len(), 4);
        let out = assemble(&raw, &games(), true);
        assert_eq!(
            names(&out),
            vec![
                ("Favorites", SteamCollectionKind::Favorites, vec![30, 10]),
                ("Emulated", SteamCollectionKind::Handmade, vec![30]),
                ("zeta picks", SteamCollectionKind::Handmade, vec![20]),
                ("Hidden games", SteamCollectionKind::Hidden, vec![40]),
            ]
        );
        assert_eq!(out.hidden, vec![40]);
    }

    #[test]
    fn hidden_games_leave_every_other_collection_and_unknown_appids_drop() {
        let main = text(vec![
            list("hidden", "", &[10, 12345], &[]),
            list("favorite", "", &[10], &[]),
            list("uc-a", "Mine", &[10, 20, 777], &[]),
            dynamic("uc-d", "Installed", groups(&[1], false), ""),
        ]);
        let out = assemble(&parse_files(Some(&main), None).unwrap(), &games(), true);
        // Favorites became empty: left out. Hidden keeps only GRID's games.
        assert_eq!(
            names(&out),
            vec![
                ("Installed", SteamCollectionKind::Dynamic, vec![20]),
                ("Mine", SteamCollectionKind::Handmade, vec![20]),
                ("Hidden games", SteamCollectionKind::Hidden, vec![10]),
            ]
        );
        // The members GRID leaves out are counted: Installed's hidden Alpha;
        // Mine's hidden Alpha and app 777, which GRID doesn't have.
        let not_shown: Vec<(&str, u32)> = out
            .collections
            .iter()
            .map(|c| (c.name.as_str(), c.not_shown))
            .collect();
        assert_eq!(
            not_shown,
            vec![("Installed", 1), ("Mine", 2), ("Hidden games", 0)]
        );
    }

    #[test]
    fn the_overlay_replaces_entries_key_by_key_and_its_tombstones_delete() {
        let main = text(vec![
            list("uc-a", "Old name", &[10], &[]),
            list("uc-b", "Kept", &[20], &[]),
            list("uc-c", "Deleted later", &[30], &[]),
        ]);
        let overlay = text(vec![
            list("uc-a", "New name", &[10, 40], &[]),
            tombstone("uc-c"),
        ]);
        let out = assemble(
            &parse_files(Some(&main), Some(&overlay)).unwrap(),
            &games(),
            true,
        );
        assert_eq!(
            names(&out),
            vec![
                ("Kept", SteamCollectionKind::Handmade, vec![20]),
                ("New name", SteamCollectionKind::Handmade, vec![10, 40]),
            ]
        );
        // An empty or broken overlay changes nothing.
        let plain = parse_files(Some(&main), None).unwrap();
        assert_eq!(parse_files(Some(&main), Some("  ")).unwrap(), plain);
        assert_eq!(parse_files(Some(&main), Some("{not json")).unwrap(), plain);
    }

    #[test]
    fn a_file_that_does_not_parse_is_unreadable_never_empty() {
        assert_eq!(
            parse_files(Some("{\"user-collections.x\": 1"), None),
            Err(SteamCollectionsError::Unreadable)
        );
        assert_eq!(
            parse_files(Some("{\"an\": \"object\"}"), None),
            Err(SteamCollectionsError::Unreadable)
        );
        assert_eq!(parse_files(None, None), Ok(Vec::new()));
        assert_eq!(parse_files(Some(""), None), Ok(Vec::new()));
    }

    #[test]
    fn play_state_filters_with_union_and_intersection() {
        let main = text(vec![
            dynamic("uc-1", "Installed", groups(&[1], false), ""),
            dynamic("uc-2", "Ready", groups(&[2], false), ""),
            dynamic("uc-3", "Played", groups(&[3], false), ""),
            dynamic("uc-4", "Unplayed", groups(&[4], false), ""),
            dynamic("uc-5", "Installed and unplayed", groups(&[1, 4], false), ""),
            dynamic("uc-6", "Installed or played", groups(&[1, 3], true), ""),
            dynamic("uc-7", "Search", Value::Array(vec![]), "LT"),
            dynamic("uc-8", "Search and installed", groups(&[1], false), "a"),
        ]);
        let out = assemble(&parse_files(Some(&main), None).unwrap(), &games(), true);
        let by_name: HashMap<&str, Vec<u32>> = out
            .collections
            .iter()
            .map(|c| (c.name.as_str(), c.appids.clone()))
            .collect();
        assert_eq!(by_name["Installed"], vec![10, 20]);
        assert_eq!(by_name["Ready"], vec![10, 20]);
        assert_eq!(by_name["Played"], vec![10, 30]);
        assert_eq!(by_name["Unplayed"], vec![20, 40]);
        assert_eq!(by_name["Installed and unplayed"], vec![20]);
        assert_eq!(by_name["Installed or played"], vec![10, 20, 30]);
        assert_eq!(by_name["Search"], vec![40]);
        assert_eq!(by_name["Search and installed"], vec![10, 20]);
        assert!(out
            .collections
            .iter()
            .all(|c| c.kind == SteamCollectionKind::Dynamic));
    }

    #[test]
    fn unsupported_dynamic_collections_are_left_out_whole() {
        let mut genre = groups(&[], false);
        genre[3] = json!({"rgOptions": [492], "bAcceptUnion": true});
        let mut mixed = groups(&[1], false);
        mixed[2] = json!({"rgOptions": [22], "bAcceptUnion": false});
        let main = text(vec![
            dynamic("uc-g", "Indie", genre, ""),
            dynamic("uc-m", "Installed with controller", mixed, ""),
            dynamic("uc-o", "Odd play state", groups(&[9], false), ""),
            dynamic("uc-p", "Played", groups(&[3], false), ""),
            dynamic("uc-i", "Installed", groups(&[1], false), ""),
            // An empty filter spec is a handmade collection.
            dynamic("uc-e", "Plain", groups(&[], false), ""),
        ]);
        let raw = parse_files(Some(&main), None).unwrap();
        let out = assemble(&raw, &games(), true);
        assert_eq!(
            names(&out)
                .into_iter()
                .map(|(n, k, _)| (n, k))
                .collect::<Vec<_>>(),
            vec![
                ("Installed", SteamCollectionKind::Dynamic),
                ("Plain", SteamCollectionKind::Handmade),
                ("Played", SteamCollectionKind::Dynamic),
            ]
        );
        // Without the owned list's last-played times, play history can't
        // be told: "Played" is left out too.
        let out = assemble(&raw, &games(), false);
        assert!(!out.collections.iter().any(|c| c.name == "Played"));
        assert!(out.collections.iter().any(|c| c.name == "Installed"));
    }

    #[test]
    fn order_is_favorites_then_a_to_z_then_hidden() {
        let main = text(vec![
            list("hidden", "", &[40], &[]),
            list("uc-b", "beta", &[10], &[]),
            list("favorite", "", &[20], &[]),
            list("uc-a", "Alpha", &[], &[]),
            dynamic("uc-c", "Charlie", groups(&[1], false), ""),
        ]);
        let out = assemble(&parse_files(Some(&main), None).unwrap(), &games(), true);
        let order: Vec<&str> = out.collections.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(order, vec!["favorite", "uc-a", "uc-b", "uc-c", "hidden"]);
    }

    #[test]
    fn account_choice_prefers_the_connected_id_then_the_most_recent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let connected: SteamId = "76561198000000001".parse().unwrap();
        let recent: SteamId = "76561198000000002".parse().unwrap();
        assert_eq!(connected.account_id(), 39_734_273);
        let accounts = vec![
            LocalAccount {
                steam_id: recent,
                persona: "b".into(),
                most_recent: true,
            },
            LocalAccount {
                steam_id: connected,
                persona: "a".into(),
                most_recent: false,
            },
        ];
        assert_eq!(choose_account(root, Some(connected), &accounts), None);
        std::fs::create_dir_all(userdata_dir(root, recent)).unwrap();
        assert_eq!(
            choose_account(root, Some(connected), &accounts),
            Some(userdata_dir(root, recent))
        );
        std::fs::create_dir_all(userdata_dir(root, connected)).unwrap();
        assert_eq!(
            choose_account(root, Some(connected), &accounts),
            Some(userdata_dir(root, connected))
        );
        assert_eq!(
            choose_account(root, None, &accounts),
            Some(userdata_dir(root, recent))
        );
    }

    #[test]
    fn read_collections_tells_missing_from_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path();
        assert_eq!(read_collections(user), Ok(Vec::new()));
        let cloud = cloudstorage_dir(user);
        std::fs::create_dir_all(&cloud).unwrap();
        std::fs::write(cloud.join(NAMESPACE_FILE), "[[\"user-collections.x\"").unwrap();
        assert_eq!(
            read_collections(user),
            Err(SteamCollectionsError::Unreadable)
        );
        std::fs::write(
            cloud.join(NAMESPACE_FILE),
            text(vec![list("uc-x", "X", &[10], &[])]),
        )
        .unwrap();
        assert_eq!(read_collections(user).unwrap()[0].members, vec![10]);
    }
}

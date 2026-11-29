//! The itch library: owned keys and caves from butlerd mapped to GRID's
//! store entries, hiding browser-only and non-game pages.
//!
//! Input: `Fetch.ProfileOwnedKeys` ([`DownloadKey`]) and `Fetch.Caves`
//! ([`Cave`]). Rules (`docs/stores-itch-plan.md`, "User decisions"):
//!
//! - one entry per game id; of several keys for a game, the lowest key id;
//! - hidden: page `type` `html` or `flash`, a classification other than
//!   `game` or `tool` (a blank one counts as `game`), and a page with no
//!   downloadable platform (Windows, Linux and macOS all absent);
//! - an installed cave always shows, marked installed, even when its game is
//!   hidden or no key lists it any more (a revoked key), so it can still be
//!   played or uninstalled;
//! - sorted by title, ignoring case, then by game id.

use std::collections::BTreeMap;

use super::types::{Cave, DownloadKey, Game, Platforms};

/// One itch.io game in GRID's library.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItchGame {
    /// itch's game id as text: GRID's `store_id`.
    pub game_id: String,
    pub title: String,
    /// The page's short description.
    pub short_text: String,
    /// The cover: the still frame when the cover is a GIF, else the cover.
    pub cover: String,
    /// The developer's display name, else their username.
    pub developer: String,
    /// The game's itch.io page.
    pub page_url: String,
    pub windows: bool,
    pub linux: bool,
    pub macos: bool,
    /// The owned key (the lowest id), `None` for an installed game no key
    /// lists.
    pub download_key_id: Option<i64>,
    /// The install, `None` when not installed.
    pub installed: Option<ItchInstalled>,
}

/// An installed itch.io game (one butler cave).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItchInstalled {
    /// butler's cave id (a UUID string).
    pub cave_id: String,
    /// The installed upload, 0 when butler named none.
    pub upload_id: i64,
    /// The installed build, `None` for an upload without builds.
    pub build_id: Option<i64>,
    /// The install folder, `""` when butler named none.
    pub install_folder: String,
    /// Bytes on disk, 0 when unknown.
    pub installed_size: i64,
}

fn has(arch: &Option<String>) -> bool {
    arch.as_deref().is_some_and(|a| !a.trim().is_empty())
}

fn any_platform(platforms: &Platforms) -> bool {
    has(&platforms.windows) || has(&platforms.linux) || has(&platforms.osx)
}

/// Whether a page belongs in the library when nothing of it is installed.
pub fn is_listed(game: &Game) -> bool {
    let kind = game.kind.trim().to_ascii_lowercase();
    if kind == "html" || kind == "flash" {
        return false;
    }
    let class = game.classification.trim().to_ascii_lowercase();
    if !matches!(class.as_str(), "" | "game" | "tool") {
        return false;
    }
    any_platform(&game.platforms)
}

/// The cover GRID shows: `stillCoverUrl` (set for an animated cover), else
/// `coverUrl`.
pub fn cover_of(game: &Game) -> String {
    let still = game.still_cover_url.trim();
    if still.is_empty() {
        game.cover_url.trim().to_string()
    } else {
        still.to_string()
    }
}

fn developer_of(game: &Game) -> String {
    game.user
        .as_ref()
        .map(|user| {
            let name = user.display_name.trim();
            if name.is_empty() {
                user.username.trim().to_string()
            } else {
                name.to_string()
            }
        })
        .unwrap_or_default()
}

fn entry(game: &Game, game_id: i64, download_key_id: Option<i64>) -> ItchGame {
    let title = game.title.trim();
    ItchGame {
        game_id: game_id.to_string(),
        title: if title.is_empty() {
            format!("itch.io game {game_id}")
        } else {
            title.to_string()
        },
        short_text: game.short_text.trim().to_string(),
        cover: cover_of(game),
        developer: developer_of(game),
        page_url: game.url.trim().to_string(),
        windows: has(&game.platforms.windows),
        linux: has(&game.platforms.linux),
        macos: has(&game.platforms.osx),
        download_key_id,
        installed: None,
    }
}

fn installed_of(cave: &Cave) -> ItchInstalled {
    let upload = cave.upload.as_ref();
    let build_id = cave
        .build
        .as_ref()
        .map(|b| b.id)
        .or_else(|| upload.map(|u| u.build_id))
        .filter(|id| *id > 0);
    let info = cave.install_info.clone().unwrap_or_default();
    ItchInstalled {
        cave_id: cave.id.clone(),
        upload_id: upload.map_or(0, |u| u.id),
        build_id,
        install_folder: info.install_folder,
        installed_size: info.installed_size,
    }
}

/// GRID's itch library from the owned keys and the caves.
pub fn library(keys: &[DownloadKey], caves: &[Cave]) -> Vec<ItchGame> {
    let mut sorted_keys: Vec<&DownloadKey> = keys.iter().collect();
    sorted_keys.sort_by_key(|key| key.id);
    // Every keyed game first, hidden or not: a cave may need it.
    let mut games: BTreeMap<i64, (ItchGame, bool)> = BTreeMap::new();
    for key in sorted_keys {
        let Some(game) = key.game.as_ref() else {
            continue;
        };
        let game_id = if game.id > 0 { game.id } else { key.game_id };
        if game_id <= 0 {
            continue;
        }
        games
            .entry(game_id)
            .or_insert_with(|| (entry(game, game_id, Some(key.id)), is_listed(game)));
    }

    let mut sorted_caves: Vec<&Cave> = caves.iter().filter(|c| !c.id.is_empty()).collect();
    sorted_caves.sort_by(|a, b| a.id.cmp(&b.id));
    for cave in sorted_caves {
        let Some(game) = cave.game.as_ref().filter(|g| g.id > 0) else {
            continue;
        };
        let (item, _) = games
            .entry(game.id)
            .or_insert_with(|| (entry(game, game.id, None), false));
        if item.installed.is_none() {
            item.installed = Some(installed_of(cave));
        }
    }

    let mut list: Vec<ItchGame> = games
        .into_values()
        .filter(|(item, listed)| *listed || item.installed.is_some())
        .map(|(item, _)| item)
        .collect();
    list.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| {
                let id = |g: &ItchGame| g.game_id.parse::<i64>().unwrap_or_default();
                id(a).cmp(&id(b))
            })
    });
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::itch::types::{Build, CaveInstallInfo, Upload, User};

    fn game(id: i64, title: &str) -> Game {
        Game {
            id,
            url: format!("https://dev.itch.io/g{id}"),
            title: title.into(),
            kind: "default".into(),
            classification: "game".into(),
            platforms: Platforms {
                windows: Some("all".into()),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn key(id: i64, game: Game) -> DownloadKey {
        DownloadKey {
            id,
            game_id: game.id,
            game: Some(game),
            owner_id: 1,
        }
    }

    fn cave(id: &str, game: Game) -> Cave {
        Cave {
            id: id.into(),
            game: Some(game),
            upload: Some(Upload {
                id: 900,
                build_id: 55,
                ..Default::default()
            }),
            build: None,
            install_info: Some(CaveInstallInfo {
                installed_size: 1234,
                install_location: "loc".into(),
                install_folder: "/games/itch/frog".into(),
            }),
        }
    }

    fn titles(list: &[ItchGame]) -> Vec<&str> {
        list.iter().map(|g| g.title.as_str()).collect()
    }

    #[test]
    fn a_game_maps_its_fields() {
        let mut g = game(48, "  Frog  ");
        g.cover_url = "https://img/c.gif".into();
        g.still_cover_url = "https://img/c.png".into();
        g.short_text = "A frog.".into();
        g.platforms = Platforms {
            windows: Some("all".into()),
            linux: Some("amd64".into()),
            osx: None,
        };
        g.user = Some(User {
            username: "dev".into(),
            display_name: "Dev Studio".into(),
            ..Default::default()
        });
        let list = library(&[key(7, g)], &[]);
        assert_eq!(
            list,
            vec![ItchGame {
                game_id: "48".into(),
                title: "Frog".into(),
                short_text: "A frog.".into(),
                cover: "https://img/c.png".into(),
                developer: "Dev Studio".into(),
                page_url: "https://dev.itch.io/g48".into(),
                windows: true,
                linux: true,
                macos: false,
                download_key_id: Some(7),
                installed: None,
            }]
        );

        let mut plain = game(1, "");
        plain.cover_url = "https://img/p.png".into();
        plain.user = Some(User {
            username: "solo".into(),
            ..Default::default()
        });
        let item = &library(&[key(1, plain)], &[])[0];
        assert_eq!(item.cover, "https://img/p.png");
        assert_eq!(item.developer, "solo");
        assert_eq!(item.title, "itch.io game 1");
    }

    #[test]
    fn browser_only_non_game_and_platformless_pages_are_hidden() {
        let mut html = game(1, "Html");
        html.kind = "html".into();
        let mut flash = game(2, "Flash");
        flash.kind = "Flash".into();
        let mut assets = game(3, "Assets");
        assets.classification = "assets".into();
        let mut soundtrack = game(4, "Soundtrack");
        soundtrack.classification = "soundtrack".into();
        let mut nowhere = game(5, "Nowhere");
        nowhere.platforms = Platforms::default();
        let mut blank = game(6, "Blank arch");
        blank.platforms.windows = Some(String::new());
        let mut tool = game(7, "Tool");
        tool.classification = "tool".into();
        let mut unity = game(8, "Unity");
        unity.kind = "unity".into();
        unity.platforms = Platforms {
            osx: Some("all".into()),
            ..Default::default()
        };
        let mut unclassified = game(9, "Unclassified");
        unclassified.classification = String::new();
        let keys: Vec<DownloadKey> = [
            html,
            flash,
            assets,
            soundtrack,
            nowhere,
            blank,
            tool,
            unity,
            unclassified,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, g)| key(i as i64 + 1, g))
        .collect();
        let list = library(&keys, &[]);
        assert_eq!(titles(&list), vec!["Tool", "Unclassified", "Unity"]);
        assert!(list[2].macos && !list[2].windows);
    }

    #[test]
    fn several_keys_make_one_entry_with_the_lowest_key() {
        let keys = vec![
            key(30, game(48, "Frog")),
            key(12, game(48, "Frog")),
            key(20, game(48, "Frog")),
            DownloadKey {
                id: 1,
                game_id: 99,
                game: None,
                owner_id: 1,
            },
        ];
        let list = library(&keys, &[]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].download_key_id, Some(12));
    }

    #[test]
    fn the_list_is_sorted_by_title_ignoring_case() {
        let keys = vec![
            key(1, game(1, "banana")),
            key(2, game(2, "Apple")),
            key(3, game(3, "cherry")),
            key(4, game(5, "apple")),
            key(5, game(4, "apple")),
        ];
        let list = library(&keys, &[]);
        assert_eq!(
            titles(&list),
            vec!["Apple", "apple", "apple", "banana", "cherry"]
        );
        let ids: Vec<&str> = list.iter().map(|g| g.game_id.as_str()).collect();
        assert_eq!(ids, vec!["2", "4", "5", "1", "3"]);
    }

    #[test]
    fn caves_join_by_game_and_always_show() {
        let mut hidden = game(3, "Assets pack");
        hidden.classification = "assets".into();
        let keys = vec![
            key(1, game(1, "Frog")),
            key(2, game(2, "Toad")),
            key(3, hidden.clone()),
        ];
        let mut with_build = cave("c-1", game(1, "Frog"));
        with_build.build = Some(Build {
            id: 77,
            ..Default::default()
        });
        let caves = vec![
            with_build,
            // Revoked key: no key lists game 9 any more.
            cave("c-9", game(9, "Revoked")),
            cave("c-3", hidden),
            Cave {
                id: "c-x".into(),
                ..Default::default()
            },
        ];
        let list = library(&keys, &caves);
        assert_eq!(
            titles(&list),
            vec!["Assets pack", "Frog", "Revoked", "Toad"]
        );

        let frog = &list[1];
        assert_eq!(frog.download_key_id, Some(1));
        assert_eq!(
            frog.installed,
            Some(ItchInstalled {
                cave_id: "c-1".into(),
                upload_id: 900,
                build_id: Some(77),
                install_folder: "/games/itch/frog".into(),
                installed_size: 1234,
            })
        );
        let revoked = &list[2];
        assert_eq!(revoked.download_key_id, None);
        let installed = revoked.installed.as_ref().unwrap();
        assert_eq!(installed.cave_id, "c-9");
        assert_eq!(installed.build_id, Some(55));
        assert!(list[0].installed.is_some());
        assert_eq!(list[3].installed, None);
    }

    #[test]
    fn a_cave_without_upload_or_build_has_no_build() {
        let bare = Cave {
            id: "c-1".into(),
            game: Some(game(1, "Frog")),
            ..Default::default()
        };
        let list = library(&[], &[bare]);
        let installed = list[0].installed.as_ref().unwrap();
        assert_eq!((installed.upload_id, installed.build_id), (0, None));
        assert_eq!(installed.install_folder, "");
    }
}

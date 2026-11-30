//! The user's itch.io collections: a collection's games from butlerd
//! (`Fetch.Collection.Games`) mapped to GRID's entries.
//!
//! Collections need an API-key sign-in: itch.io refuses the
//! `collection:view` OAuth scope for third-party apps (verified 2026-11-29),
//! so the app never asks butler for them after a browser sign-in. See
//! `docs/stores-itch-plan.md` "Collections".
//!
//! Rules:
//!
//! - itch's order (`position`), each game id once (its first place);
//! - the library's hide rules ([`list::hidden_reason`]: browser-only pages,
//!   pages that aren't games or tools, macOS-only pages off macOS); a
//!   hidden page is counted in `hidden` unless it is installed, which shows;
//! - **owned**: the owned library has a download key for the game, or it
//!   is installed; **free**: no price (`minPrice` absent or 0);
//!   **installable**: owned or free. A paid game the user doesn't own is
//!   kept, not installable, with its store page for "Buy on itch.io".

use std::collections::{HashMap, HashSet};

use super::launch::Host;
use super::list::{self, ItchGame};
use super::types::{CollectionGame, Game};

/// One game of a collection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItchCollectionEntry {
    /// The game as the library maps it (`download_key_id` set when owned;
    /// `installed` is left to the caller, which knows the rows).
    pub game: ItchGame,
    /// butler's page, for `Install.Queue`.
    pub page: Game,
    pub owned: bool,
    pub free: bool,
    pub installable: bool,
    /// The game's itch.io page.
    pub store_url: String,
}

/// A collection's games and how many the hide rules left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItchCollectionView {
    pub games: Vec<ItchCollectionEntry>,
    pub hidden: u32,
}

/// Free: no price, or none above zero.
pub fn is_free(game: &Game) -> bool {
    game.min_price <= 0
}

/// A collection's games on `host`. `owned_keys`: the owned library's
/// download key by game id; `installed`: the installed game ids.
pub fn collection_view(
    items: &[CollectionGame],
    owned_keys: &HashMap<i64, i64>,
    installed: &HashSet<i64>,
    host: Host,
) -> ItchCollectionView {
    let mut ordered: Vec<&CollectionGame> = items.iter().collect();
    ordered.sort_by_key(|item| item.position);
    let mut seen = HashSet::new();
    let mut view = ItchCollectionView::default();
    for item in ordered {
        let Some(page) = item.game.as_ref() else {
            continue;
        };
        let game_id = if page.id > 0 { page.id } else { item.game_id };
        if game_id <= 0 || !seen.insert(game_id) {
            continue;
        }
        let is_installed = installed.contains(&game_id);
        if list::hidden_reason(page, host).is_some() && !is_installed {
            view.hidden += 1;
            continue;
        }
        let key = owned_keys.get(&game_id).copied();
        let owned = key.is_some() || is_installed;
        let free = is_free(page);
        let mut page = page.clone();
        page.id = game_id;
        view.games.push(ItchCollectionEntry {
            game: list::entry(&page, game_id, key),
            store_url: page.url.trim().to_string(),
            page,
            owned,
            free,
            installable: owned || free,
        });
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::itch::launch::{HostArch, HostOs};
    use crate::stores::itch::types::Platforms;

    const LINUX: Host = Host {
        os: HostOs::Linux,
        arch: HostArch::Amd64,
    };

    fn game(id: i64, title: &str, price: i64) -> Game {
        Game {
            id,
            url: format!("https://dev.itch.io/g{id}"),
            title: title.into(),
            kind: "default".into(),
            classification: "game".into(),
            platforms: Platforms {
                linux: Some("all".into()),
                ..Default::default()
            },
            min_price: price,
            can_be_bought: price > 0,
            ..Default::default()
        }
    }

    fn item(position: i64, game: Game) -> CollectionGame {
        CollectionGame {
            collection_id: 9,
            game_id: game.id,
            game: Some(game),
            position,
            blurb: String::new(),
        }
    }

    fn flags(view: &ItchCollectionView) -> Vec<(&str, bool, bool, bool)> {
        view.games
            .iter()
            .map(|e| (e.game.title.as_str(), e.owned, e.free, e.installable))
            .collect()
    }

    #[test]
    fn owned_free_and_paid_games_are_flagged_in_itchs_order() {
        let mut html = game(4, "Browser Toy", 0);
        html.kind = "html".into();
        let mut ost = game(5, "Soundtrack", 0);
        ost.classification = "soundtrack".into();
        let mut tool = game(6, "Level Kit", 0);
        tool.classification = "tool".into();
        let items = [
            item(3, game(3, "Paid", 499)),
            item(1, game(1, "Owned", 999)),
            item(2, game(2, "Free", 0)),
            item(4, html),
            item(5, ost),
            item(6, tool),
            item(7, game(1, "Owned again", 999)),
        ];
        let owned = HashMap::from([(1, 61)]);
        let view = collection_view(&items, &owned, &HashSet::new(), LINUX);
        assert_eq!(
            flags(&view),
            [
                ("Owned", true, false, true),
                ("Free", false, true, true),
                ("Paid", false, false, false),
                ("Level Kit", false, true, true),
            ]
        );
        assert_eq!(view.hidden, 2, "the HTML5 page and the soundtrack");
        assert_eq!(view.games[0].game.download_key_id, Some(61));
        assert_eq!(view.games[1].game.download_key_id, None);
        assert_eq!(view.games[2].store_url, "https://dev.itch.io/g3");
        assert_eq!(view.games[2].page.min_price, 499);
    }

    #[test]
    fn an_installed_game_is_owned_and_shows_even_when_hidden() {
        let mut mac = game(8, "Mac Only", 500);
        mac.platforms = Platforms {
            osx: Some("all".into()),
            ..Default::default()
        };
        let items = [item(1, game(7, "Paid Installed", 500)), item(2, mac)];
        let installed = HashSet::from([7, 8]);
        let view = collection_view(&items, &HashMap::new(), &installed, LINUX);
        assert_eq!(
            flags(&view),
            [
                ("Paid Installed", true, false, true),
                ("Mac Only", true, false, true)
            ]
        );
        assert_eq!(view.hidden, 0);
    }

    #[test]
    fn an_item_without_a_page_is_skipped_and_the_item_id_fills_in() {
        let mut nameless = game(0, "", 0);
        nameless.id = 0;
        let mut entry = item(1, nameless);
        entry.game_id = 12;
        let items = [
            entry,
            CollectionGame {
                game_id: 13,
                ..Default::default()
            },
        ];
        let view = collection_view(&items, &HashMap::new(), &HashSet::new(), LINUX);
        assert_eq!(view.games.len(), 1);
        assert_eq!(view.games[0].game.game_id, "12");
        assert_eq!(view.games[0].page.id, 12);
        assert_eq!(view.games[0].game.title, "itch.io game 12");
    }
}

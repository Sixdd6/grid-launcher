//! The e2e suite's Steam collections fixture
//! (`e2e/fixtures-steam-collections/`) reads as the e2e helpers expect
//! (`e2e/helpers/steam.ts` `STEAM_COLLECTIONS`), matched to the fake Steam
//! root's games.

use std::path::Path;

use grid_core::stores::steam::collections::{self, GameFacts, SteamCollectionKind};

#[test]
fn the_e2e_fixture_gives_the_collections_the_specs_expect() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../e2e/fixtures-steam-collections/cloud-storage-namespace-1.json");
    let text = std::fs::read_to_string(fixture).unwrap();
    let raw = collections::parse_files(Some(&text), None).unwrap();
    let game = |appid: u32, name: &str, installed: bool| GameFacts {
        appid,
        name: name.into(),
        installed,
        played: false,
    };
    // e2e/fixtures-steam: three installed, four owned.
    let games = vec![
        game(3_000_010, "Moonlit Ferry", true),
        game(3_000_020, "Deep Field Radio", true),
        game(3_000_030, "Old Brick Road", true),
        game(3_000_040, "Quiet Comet", false),
        game(3_000_050, "Harbor of Bells", false),
        game(3_000_060, "Rime Assembly", false),
        game(3_000_070, "Signal Lost", false),
    ];
    let out = collections::assemble(&raw, &games, true);
    let view: Vec<(&str, SteamCollectionKind, Vec<u32>)> = out
        .collections
        .iter()
        .map(|c| (c.name.as_str(), c.kind, c.appids.clone()))
        .collect();
    assert_eq!(
        view,
        vec![
            (
                "Favorites",
                SteamCollectionKind::Favorites,
                vec![3_000_040, 3_000_010]
            ),
            (
                "Couch co-op",
                SteamCollectionKind::Handmade,
                vec![3_000_020]
            ),
            ("Emulators", SteamCollectionKind::Handmade, vec![3_000_030]),
            (
                "Installed now",
                SteamCollectionKind::Dynamic,
                vec![3_000_020, 3_000_010, 3_000_030]
            ),
            ("Hidden games", SteamCollectionKind::Hidden, vec![3_000_070]),
        ]
    );
    assert_eq!(out.hidden, vec![3_000_070]);
}

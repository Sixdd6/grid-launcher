//! The arcade platforms, by RomM slug. RomM 5.5 splits what 5.0-5.4 filed
//! under `arcade` into the set platforms (`mame`, `fbneo`, …) and one slug
//! per board (`naomi`, `atomiswave`, …), and folds the old board slugs
//! (`cps1`, `model1`, …) into `arcade`. GRID shows each as its own system
//! and keeps the retired slugs working, since older servers still send them.
//!
//! The groups mirror RomM 5.5.0-beta.1's `backend/utils/arcade_platforms.py`
//! (AGPL-3.0) and `backend/models/firmware.py` `ARCADE_BIOS_PLATFORMS`;
//! the retired slugs are its `alembic/versions/0155_retired_arcade_slugs.py`.

/// The platforms whose games are MAME or FinalBurn ROM sets
/// (`ARCADE_SET_PLATFORMS`).
pub const ARCADE_SET_SLUGS: &[&str] = &["arcade", "mame", "mame-advmame", "fbneo", "fba"];

/// The arcade boards beside the set platforms (the rest of RomM's
/// `ARCADE_PLATFORMS`).
pub const ARCADE_BOARD_SLUGS: &[&str] = &[
    "atomiswave",
    "chihiro",
    "daphne",
    "dice",
    "gaelco",
    "hikaru",
    "lindbergh",
    "model2",
    "model3",
    "namco2x6",
    "namco3xx",
    "naomi",
    "naomi2",
    "naomigd",
    "singe",
    "stv",
    "teknoparrot",
    "triforce",
    "type-x",
];

/// The board slugs RomM 5.5 folds into `arcade`. A 5.0-5.4 server still
/// sends them; GRID treats them as arcade platforms.
pub const RETIRED_ARCADE_SLUGS: &[&str] = &[
    "cps1",
    "cps2",
    "cps3",
    "model1",
    "system16",
    "system32",
    "system-32",
];

/// The platforms whose games are MAME-style ROM sets named by their MAME
/// short name (RomM's `MAME_SHORTNAME_PLATFORMS`): the archive is the game.
/// Neo Geo AES/MVS are among them.
const MAME_SHORTNAME_SLUGS: &[&str] = &[
    "atomiswave",
    "gaelco",
    "hikaru",
    "model2",
    "model3",
    "namco2x6",
    "naomi",
    "naomi2",
    "naomigd",
    "neogeoaes",
    "neogeomvs",
    "stv",
];

fn has(list: &[&str], slug: &str) -> bool {
    let slug = slug.trim();
    list.iter().any(|s| s.eq_ignore_ascii_case(slug))
}

/// Whether `slug` is an arcade platform: a set platform, a board, or a
/// retired board slug.
pub fn is_arcade_slug(slug: &str) -> bool {
    has(ARCADE_SET_SLUGS, slug) || has(ARCADE_BOARD_SLUGS, slug) || has(RETIRED_ARCADE_SLUGS, slug)
}

/// Whether a game on `slug` is a ROM set whose archive is the game itself
/// (never extracted): the set platforms, the boards RomM names by MAME short
/// name, and the retired board slugs (all arcade in RomM 5.0-5.4). Boards
/// whose games are disc images or PC installs (Triforce, Chihiro,
/// Lindbergh, TeknoParrot, Type X, Daphne, Singe, …) are not.
pub fn is_romset_slug(slug: &str) -> bool {
    has(ARCADE_SET_SLUGS, slug)
        || has(MAME_SHORTNAME_SLUGS, slug)
        || has(RETIRED_ARCADE_SLUGS, slug)
}

/// Whether RomM files `slug`'s BIOS under `arcade` in its known BIOS list:
/// every arcade platform, Neo Geo AES and MVS too
/// (`ARCADE_BIOS_PLATFORMS`), and the retired board slugs.
pub fn files_bios_under_arcade(slug: &str) -> bool {
    is_arcade_slug(slug) || has(&["neogeoaes", "neogeomvs"], slug)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systems::catalog::by_slug;

    #[test]
    fn every_arcade_slug_is_a_catalog_platform() {
        for slug in ARCADE_SET_SLUGS
            .iter()
            .chain(ARCADE_BOARD_SLUGS)
            .chain(RETIRED_ARCADE_SLUGS)
            .chain(MAME_SHORTNAME_SLUGS)
        {
            assert!(by_slug(slug).is_some(), "platforms.json has no {slug}");
        }
    }

    #[test]
    fn the_romm_5_5_split_and_the_retired_slugs_are_arcade() {
        for slug in [
            "arcade",
            "mame",
            "fbneo",
            "fba",
            "naomi",
            "naomigd",
            "triforce",
            "cps2",
            "model1",
            "system-32",
            "NAOMI",
        ] {
            assert!(is_arcade_slug(slug), "{slug}");
        }
        for slug in ["neogeoaes", "dc", "gbc", "psx", ""] {
            assert!(!is_arcade_slug(slug), "{slug}");
        }
    }

    #[test]
    fn rom_sets_are_the_set_platforms_the_mame_boards_and_the_retired_slugs() {
        for slug in [
            "arcade",
            "mame-advmame",
            "fba",
            "naomi2",
            "atomiswave",
            "cps3",
            "system16",
        ] {
            assert!(is_romset_slug(slug), "{slug}");
        }
        for slug in [
            "triforce",
            "chihiro",
            "lindbergh",
            "teknoparrot",
            "type-x",
            "daphne",
            "dc",
        ] {
            assert!(!is_romset_slug(slug), "{slug}");
        }
    }

    #[test]
    fn neo_geo_bios_is_filed_under_arcade_like_romm_does() {
        for slug in ["naomi", "fbneo", "neogeomvs", "neogeoaes", "cps1", "arcade"] {
            assert!(files_bios_under_arcade(slug), "{slug}");
        }
        for slug in ["neo-geo-cd", "dc", "psx"] {
            assert!(!files_bios_under_arcade(slug), "{slug}");
        }
    }
}

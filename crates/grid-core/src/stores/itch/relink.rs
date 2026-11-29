//! Re-linking GRID's itch.io rows to butler's caves after butler lost them.
//!
//! butler keeps installed games ("caves") in its own `butler.db`.
//! Disconnect deletes that database with the butler folder, and it can be
//! lost in other ways. A row whose [`ItchMeta::cave_id`] butler doesn't know
//! still launches and uninstalls, but `CheckUpdate` and updates fail for it.
//!
//! butler can rebuild caves from the receipts (`.itch/receipt.json.gz`) in
//! each install folder with `Install.Locations.Scan`. The new caves get new
//! ids, so GRID matches each row to a cave by game id and install folder and
//! writes the cave's ids into the row's meta ([`plan`], [`apply`]).
//! [`restore`] does the butler half: the install locations, the scan when a
//! row needs one ([`needs_rescan`]), and the plan.
//!
//! Best effort: a row that matches nothing keeps working as it does today.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use super::butlerd::{ButlerdError, Client};
use super::meta::ItchMeta;
use super::types::Cave;
use crate::library::registry::InstalledGame;
use crate::stores::{GameSource, StoreKind};

/// A row to point at another cave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relink {
    /// The row's store id (the itch game id).
    pub store_id: String,
    /// The cave id the row has now (the one butler doesn't know).
    pub from_cave: String,
    /// butler's cave for the row's folder.
    pub cave_id: String,
    /// The cave's upload, `None` when the cave names none.
    pub upload_id: Option<i64>,
    /// The cave's build, `None` when the cave names none.
    pub build_id: Option<i64>,
}

/// The itch rows among `rows`, with their meta.
fn itch_rows(rows: &[InstalledGame]) -> impl Iterator<Item = (&InstalledGame, ItchMeta)> {
    rows.iter()
        .filter(|row| row.source == GameSource::Store(StoreKind::Itch))
        .map(|row| (row, ItchMeta::from_json(&row.store_meta)))
}

fn known_caves(caves: &[Cave]) -> HashSet<&str> {
    caves
        .iter()
        .map(|cave| cave.id.trim())
        .filter(|id| !id.is_empty())
        .collect()
}

/// A row with an install folder whose cave id butler doesn't know (a blank
/// one counts).
fn unlinked(meta: &ItchMeta, known: &HashSet<&str>) -> bool {
    !meta.install_dir.trim().is_empty() && !known.contains(meta.cave_id.trim())
}

/// Whether an itch row with an install folder has a cave id butler doesn't
/// know (a blank one counts): then a scan may find its cave.
pub fn needs_rescan(rows: &[InstalledGame], caves: &[Cave]) -> bool {
    let known = known_caves(caves);
    itch_rows(rows).any(|(_, meta)| unlinked(&meta, &known))
}

/// A path's lexical form for comparing folders: trimmed, `.` parts and
/// trailing separators dropped, `..` folded, and (on Windows) separators and
/// case ignored.
fn normalized(path: &str) -> PathBuf {
    let text = path.trim();
    #[cfg(windows)]
    let text = text.replace('/', "\\").to_lowercase();
    let mut out = PathBuf::new();
    for part in Path::new(&text).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(part);
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Whether two folders are the same: equal once [`normalized`], or the same
/// folder on disk (a symlink).
pub fn same_folder(a: &str, b: &str) -> bool {
    if a.trim().is_empty() || b.trim().is_empty() {
        return false;
    }
    if normalized(a) == normalized(b) {
        return true;
    }
    match (
        std::fs::canonicalize(a.trim()),
        std::fs::canonicalize(b.trim()),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The game id a row is for: its meta's, else its store id.
fn game_id_of(row: &InstalledGame, meta: &ItchMeta) -> i64 {
    if meta.game_id > 0 {
        meta.game_id
    } else {
        row.store_id.trim().parse().unwrap_or(0)
    }
}

/// The relinks for the itch rows whose cave butler doesn't know. A row
/// matches the cave of the same game whose install folder
/// (`installInfo.installFolder`) is the row's [`ItchMeta::install_dir`]; a
/// cave another row already has (or a planned relink took) is not taken
/// again. A row that matches nothing is left out.
pub fn plan(rows: &[InstalledGame], caves: &[Cave]) -> Vec<Relink> {
    let known = known_caves(caves);
    let mut taken: HashSet<&str> = itch_rows(rows)
        .filter_map(|(_, meta)| known.get(meta.cave_id.trim()).copied())
        .collect();
    let mut out = Vec::new();
    for (row, meta) in itch_rows(rows) {
        if !unlinked(&meta, &known) {
            continue;
        }
        let from = meta.cave_id.trim();
        let dir = meta.install_dir.trim();
        let game_id = game_id_of(row, &meta);
        if game_id <= 0 {
            continue;
        }
        let Some(cave) = caves.iter().find(|cave| {
            let id = cave.id.trim();
            !id.is_empty()
                && !taken.contains(id)
                && cave.game.as_ref().is_some_and(|g| g.id == game_id)
                && cave
                    .install_info
                    .as_ref()
                    .is_some_and(|info| same_folder(&info.install_folder, dir))
        }) else {
            continue;
        };
        taken.insert(cave.id.trim());
        out.push(Relink {
            store_id: row.store_id.trim().to_string(),
            from_cave: from.to_string(),
            cave_id: cave.id.trim().to_string(),
            upload_id: cave.upload.as_ref().map(|u| u.id).filter(|id| *id > 0),
            build_id: cave.build.as_ref().map(|b| b.id).filter(|id| *id > 0),
        });
    }
    out
}

/// Points `meta` at the relink's cave, when it still has the cave the relink
/// was planned from (a job may have changed it meanwhile). The upload and
/// build ids change only when the cave names them and they differ. Returns
/// whether anything changed.
pub fn apply(meta: &mut ItchMeta, relink: &Relink) -> bool {
    if meta.cave_id.trim() != relink.from_cave {
        return false;
    }
    let before = meta.clone();
    meta.cave_id = relink.cave_id.clone();
    if let Some(upload) = relink.upload_id {
        meta.upload_id = upload;
    }
    if let Some(build) = relink.build_id {
        meta.build_id = Some(build);
    }
    *meta != before
}

/// The install locations a scan should cover: GRID's itch folder, then the
/// parent of each row folder that needs a cave (where butler put it: an
/// older itch folder if the setting changed since). Only folders that exist,
/// each once.
pub fn scan_roots(root: &Path, rows: &[InstalledGame], caves: &[Cave]) -> Vec<PathBuf> {
    let known = known_caves(caves);
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |path: PathBuf| {
        if path.as_os_str().is_empty() || !path.is_dir() {
            return;
        }
        let text = path.to_string_lossy().into_owned();
        if !out.iter().any(|p| same_folder(&p.to_string_lossy(), &text)) {
            out.push(path);
        }
    };
    add(root.to_path_buf());
    for (_, meta) in itch_rows(rows) {
        if !unlinked(&meta, &known) {
            continue;
        }
        let dir = meta.install_dir.trim();
        if let Some(parent) = Path::new(dir).parent().filter(|p| p.parent().is_some()) {
            add(parent.to_path_buf());
        }
    }
    out
}

/// butler's half: when an itch row's cave is unknown, registers the scan
/// roots ([`scan_roots`]) as install locations, runs
/// `Install.Locations.Scan` (its import confirmed), and plans the relinks
/// against butler's caves after it. No itch row needing a cave: one
/// `Fetch.Caves` and no relink.
pub async fn restore(
    client: &Client,
    root: &Path,
    rows: &[InstalledGame],
) -> Result<Vec<Relink>, ButlerdError> {
    let caves = client.fetch_all_caves(None).await?;
    if !needs_rescan(rows, &caves) {
        return Ok(Vec::new());
    }
    // butler may already have every missing cave (under other ids).
    let early = plan(rows, &caves);
    let known = known_caves(&caves);
    let missing = itch_rows(rows)
        .filter(|(_, meta)| unlinked(meta, &known))
        .count();
    if early.len() == missing {
        return Ok(early);
    }
    let locations = client.install_locations_list().await?;
    for path in scan_roots(root, rows, &caves) {
        let registered = locations
            .iter()
            .any(|l| same_folder(&l.path, &path.to_string_lossy()));
        if !registered {
            client
                .install_locations_add(&path.to_string_lossy())
                .await?;
        }
    }
    client.install_locations_scan(|_| {}).await?;
    let caves = client.fetch_all_caves(None).await?;
    Ok(plan(rows, &caves))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::itch::types::{Build, CaveInstallInfo, Game, Upload};

    fn row(store_id: &str, cave: &str, dir: &str) -> InstalledGame {
        InstalledGame {
            store_id: store_id.into(),
            source: GameSource::Store(StoreKind::Itch),
            store_meta: ItchMeta {
                game_id: store_id.parse().unwrap_or(0),
                upload_id: 7,
                build_id: Some(70),
                cave_id: cave.into(),
                install_dir: dir.into(),
                version_label: "1.0".into(),
                ..Default::default()
            }
            .to_json(),
            ..Default::default()
        }
    }

    fn cave(id: &str, game: i64, folder: &str) -> Cave {
        Cave {
            id: id.into(),
            game: Some(Game {
                id: game,
                ..Default::default()
            }),
            upload: Some(Upload {
                id: 8,
                ..Default::default()
            }),
            build: Some(Build {
                id: 80,
                ..Default::default()
            }),
            install_info: Some(CaveInstallInfo {
                install_folder: folder.into(),
                ..Default::default()
            }),
        }
    }

    #[test]
    fn a_rescan_is_needed_only_for_a_row_with_an_unknown_cave() {
        let caves = [cave("c-1", 48, "/games/itch/frog")];
        assert!(!needs_rescan(
            &[row("48", "c-1", "/games/itch/frog")],
            &caves
        ));
        assert!(needs_rescan(
            &[row("49", "c-old", "/games/itch/moss")],
            &caves
        ));
        assert!(needs_rescan(&[row("49", "", "/games/itch/moss")], &caves));
        // No folder: nothing a scan could find.
        assert!(!needs_rescan(&[row("49", "c-old", " ")], &caves));
        let gog = InstalledGame {
            source: GameSource::Store(StoreKind::Gog),
            store_meta: r#"{"cave_id":"x","install_dir":"/g"}"#.into(),
            ..Default::default()
        };
        assert!(!needs_rescan(&[gog], &[]));
        assert!(!needs_rescan(&[], &[]));
    }

    #[test]
    fn rows_match_caves_by_game_and_folder() {
        let rows = [
            row("48", "c-old-1", "/games/itch/frog"),
            row("49", "c-old-2", "/games/itch/moss/"),
            row("50", "c-keep", "/games/itch/brine"),
            row("51", "c-old-4", "/games/itch/lantern"),
            row("52", "c-old-5", "/games/itch/elsewhere"),
        ];
        let caves = [
            cave("c-new-1", 48, "/games/itch/frog"),
            // A trailing separator and a `.` part don't matter.
            cave("c-new-2", 49, "/games/itch/./moss"),
            cave("c-keep", 50, "/games/itch/brine"),
            // Same folder, other game: no match.
            cave("c-new-4", 99, "/games/itch/lantern"),
            // Same game, other folder: no match.
            cave("c-new-5", 52, "/games/other/elsewhere"),
        ];
        let got = plan(&rows, &caves);
        assert_eq!(
            got,
            [
                Relink {
                    store_id: "48".into(),
                    from_cave: "c-old-1".into(),
                    cave_id: "c-new-1".into(),
                    upload_id: Some(8),
                    build_id: Some(80),
                },
                Relink {
                    store_id: "49".into(),
                    from_cave: "c-old-2".into(),
                    cave_id: "c-new-2".into(),
                    upload_id: Some(8),
                    build_id: Some(80),
                },
            ]
        );
    }

    #[test]
    fn a_cave_is_taken_once_and_never_from_a_linked_row() {
        let rows = [
            row("48", "c-a", "/games/itch/frog"),
            row("48", "c-gone", "/games/itch/frog"),
            row("48", "c-gone-2", "/games/itch/frog"),
        ];
        // c-a is linked already: the other rows can't take it.
        let caves = [cave("c-a", 48, "/games/itch/frog")];
        assert!(plan(&rows, &caves).is_empty());
        let caves = [
            cave("c-b", 48, "/games/itch/frog"),
            cave("c-a", 48, "/games/itch/frog"),
        ];
        let got = plan(&rows, &caves);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].from_cave, "c-gone");
        assert_eq!(got[0].cave_id, "c-b");
    }

    #[test]
    fn the_store_id_stands_in_for_a_missing_game_id() {
        let mut r = row("48", "c-old", "/games/itch/frog");
        let mut meta = ItchMeta::from_json(&r.store_meta);
        meta.game_id = 0;
        r.store_meta = meta.to_json();
        let got = plan(&[r], &[cave("c-new", 48, "/games/itch/frog")]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].cave_id, "c-new");
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_folder_is_the_same_folder() {
        let temp = tempfile::tempdir().unwrap();
        let real = temp.path().join("real");
        std::fs::create_dir_all(real.join("frog")).unwrap();
        let link = temp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(same_folder(
            &real.join("frog").to_string_lossy(),
            &link.join("frog").to_string_lossy()
        ));
        assert!(!same_folder(
            &real.join("frog").to_string_lossy(),
            &real.to_string_lossy()
        ));
        assert!(!same_folder("", ""));
    }

    #[test]
    fn apply_moves_the_meta_to_the_new_cave() {
        let mut meta = ItchMeta::from_json(&row("48", "c-old", "/games/itch/frog").store_meta);
        let relink = Relink {
            store_id: "48".into(),
            from_cave: "c-old".into(),
            cave_id: "c-new".into(),
            upload_id: Some(8),
            build_id: None,
        };
        assert!(apply(&mut meta, &relink));
        assert_eq!(meta.cave_id, "c-new");
        assert_eq!(meta.upload_id, 8);
        // The cave named no build: the row's stays.
        assert_eq!(meta.build_id, Some(70));
        assert_eq!(meta.install_dir, "/games/itch/frog");
        assert_eq!(meta.version_label, "1.0");
        // Planned from a cave the row no longer has: untouched.
        assert!(!apply(&mut meta, &relink));
        assert_eq!(meta.cave_id, "c-new");
    }

    #[test]
    fn scan_roots_are_the_itch_folder_and_the_unlinked_rows_parents() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("itch.io");
        let old = temp.path().join("old-itch");
        std::fs::create_dir_all(root.join("frog")).unwrap();
        std::fs::create_dir_all(old.join("moss")).unwrap();
        let s = |p: PathBuf| p.to_string_lossy().into_owned();
        let rows = [
            row("48", "c-old", &s(root.join("frog"))),
            row("49", "c-old-2", &s(old.join("moss"))),
            row("50", "c-keep", &s(temp.path().join("linked").join("x"))),
            row("51", "c-gone", &s(temp.path().join("missing").join("y"))),
        ];
        let caves = [cave("c-keep", 50, "")];
        assert_eq!(scan_roots(&root, &rows, &caves), [root.clone(), old]);
        // A missing itch folder is left out.
        let rows = [row("48", "c-old", &s(root.join("frog")))];
        assert_eq!(scan_roots(&temp.path().join("nope"), &rows, &caves), [root]);
    }
}

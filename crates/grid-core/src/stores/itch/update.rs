//! The itch.io update check: butler's `CheckUpdate` over the installed
//! rows' caves, mapped to one update per game ([`updates`], pure). The
//! update job itself is [`super::install::update_job`].

use super::butlerd::Client;
use super::meta::ItchMeta;
use super::types::{Build, GameUpdate, GameUpdateChoice, Upload};
use crate::library::registry::InstalledGame;
use crate::stores::{GameSource, StoreError, StoreKind};

/// An update butler offers for one installed itch.io game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItchUpdate {
    /// The row's store id (the itch game id).
    pub store_id: String,
    pub cave_id: String,
    /// The version the UI shows ([`version_label`]).
    pub version_label: String,
    /// What [`super::install::update_job`] installs.
    pub upload: Upload,
    pub build: Option<Build>,
}

/// The version text for an upload and build: the build's user version,
/// else the upload's display name, else its file name, else the build's
/// number (`"Build 42"`); `""` when there is nothing.
pub fn version_label(upload: Option<&Upload>, build: Option<&Build>) -> String {
    if let Some(user_version) = build
        .map(|b| b.user_version.trim())
        .filter(|v| !v.is_empty())
    {
        return user_version.to_string();
    }
    if let Some(name) = upload
        .map(|u| u.display_name.trim())
        .filter(|n| !n.is_empty())
        .or_else(|| upload.map(|u| u.filename.trim()).filter(|n| !n.is_empty()))
    {
        return name.to_string();
    }
    build
        .filter(|b| b.version > 0)
        .map(|b| format!("Build {}", b.version))
        .unwrap_or_default()
}

/// The itch rows' caves to check: every itch row whose meta names a cave.
pub fn cave_ids(rows: &[InstalledGame]) -> Vec<String> {
    rows.iter()
        .filter(|row| row.source == GameSource::Store(StoreKind::Itch))
        .map(|row| {
            ItchMeta::from_json(&row.store_meta)
                .cave_id
                .trim()
                .to_string()
        })
        .filter(|cave| !cave.is_empty())
        .collect()
}

/// One update per installed game from `CheckUpdate`'s answer: the choice
/// butler is most confident in (ties: its first) that names an upload. A
/// cave no itch row has, or with no usable choice, is left out.
pub fn updates(rows: &[InstalledGame], found: &[GameUpdate]) -> Vec<ItchUpdate> {
    found
        .iter()
        .filter_map(|update| {
            let row = rows.iter().find(|row| {
                row.source == GameSource::Store(StoreKind::Itch)
                    && ItchMeta::from_json(&row.store_meta).cave_id == update.cave_id
                    && !update.cave_id.is_empty()
            })?;
            let choice = update
                .choices
                .iter()
                .filter(|choice| choice.upload.is_some())
                .fold(None, |best: Option<&GameUpdateChoice>, choice| match best {
                    Some(have) if have.confidence >= choice.confidence => Some(have),
                    _ => Some(choice),
                })?;
            let upload = choice.upload.clone()?;
            let build = choice.build.clone().filter(|b| b.id > 0);
            Some(ItchUpdate {
                store_id: row.store_id.trim().to_string(),
                cave_id: update.cave_id.clone(),
                version_label: version_label(Some(&upload), build.as_ref()),
                upload,
                build,
            })
        })
        .collect()
}

/// The updates butler has for the itch rows among `rows`. No itch row: no
/// call.
pub async fn check_updates(
    client: &Client,
    rows: &[InstalledGame],
) -> Result<Vec<ItchUpdate>, StoreError> {
    let caves = cave_ids(rows);
    if caves.is_empty() {
        return Ok(Vec::new());
    }
    let found = client.check_update(&caves).await?;
    Ok(updates(rows, &found))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(store_id: &str, cave: &str) -> InstalledGame {
        InstalledGame {
            store_id: store_id.into(),
            source: GameSource::Store(StoreKind::Itch),
            store_meta: ItchMeta {
                cave_id: cave.into(),
                ..Default::default()
            }
            .to_json(),
            ..Default::default()
        }
    }

    fn upload(id: i64, name: &str) -> Upload {
        Upload {
            id,
            display_name: name.into(),
            filename: "frog.zip".into(),
            ..Default::default()
        }
    }

    fn build(id: i64, version: i64, user_version: &str) -> Build {
        Build {
            id,
            version,
            user_version: user_version.into(),
            ..Default::default()
        }
    }

    #[test]
    fn version_labels_fall_back_in_order() {
        let u = upload(1, "Frog (Linux)");
        let b = build(9, 42, "1.2.0");
        assert_eq!(version_label(Some(&u), Some(&b)), "1.2.0");
        assert_eq!(
            version_label(Some(&u), Some(&build(9, 42, " "))),
            "Frog (Linux)"
        );
        let bare = Upload {
            filename: "frog-1.3.zip".into(),
            ..Default::default()
        };
        assert_eq!(version_label(Some(&bare), None), "frog-1.3.zip");
        assert_eq!(
            version_label(Some(&Upload::default()), Some(&build(9, 42, ""))),
            "Build 42"
        );
        assert_eq!(version_label(None, None), "");
    }

    #[test]
    fn each_cave_gets_its_most_confident_choice() {
        let rows = [
            row("48", "cave-a"),
            row("49", "cave-b"),
            row("50", ""),
            InstalledGame {
                store_id: "gog".into(),
                source: GameSource::Store(StoreKind::Gog),
                store_meta: r#"{"cave_id":"cave-c"}"#.into(),
                ..Default::default()
            },
        ];
        assert_eq!(cave_ids(&rows), ["cave-a", "cave-b"]);
        let found = [
            GameUpdate {
                cave_id: "cave-a".into(),
                choices: vec![
                    GameUpdateChoice {
                        upload: Some(upload(1, "Old channel")),
                        build: None,
                        confidence: 0.5,
                    },
                    GameUpdateChoice {
                        upload: Some(upload(2, "Frog")),
                        build: Some(build(10, 43, "1.3.0")),
                        confidence: 0.9,
                    },
                    GameUpdateChoice {
                        upload: Some(upload(3, "Tie loses")),
                        build: None,
                        confidence: 0.9,
                    },
                ],
                ..Default::default()
            },
            GameUpdate {
                cave_id: "cave-b".into(),
                choices: vec![GameUpdateChoice {
                    upload: None,
                    build: Some(build(1, 1, "x")),
                    confidence: 1.0,
                }],
                ..Default::default()
            },
            GameUpdate {
                cave_id: "cave-c".into(),
                choices: vec![GameUpdateChoice {
                    upload: Some(upload(4, "Not an itch row")),
                    build: None,
                    confidence: 1.0,
                }],
                ..Default::default()
            },
        ];
        let got = updates(&rows, &found);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].store_id, "48");
        assert_eq!(got[0].cave_id, "cave-a");
        assert_eq!(got[0].upload.id, 2);
        assert_eq!(got[0].build.as_ref().map(|b| b.id), Some(10));
        assert_eq!(got[0].version_label, "1.3.0");
    }
}

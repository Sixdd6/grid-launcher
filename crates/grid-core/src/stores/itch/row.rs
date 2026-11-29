//! The registry row of an installed itch.io game, built from its itch page
//! ([`Game`]) and its [`ItchMeta`]. Every itch install path (install,
//! update) writes its row through [`itch_row`], so they all launch alike.
//!
//! The row takes the native launch branch (`launch::native`): it sets
//! `extracted_dir` and `native_game_dir` (the game's folder: butler's
//! install folder, or [`super::installer::GAME_SUBDIR`] under it for a game
//! a setup program installed), the launch target as an absolute path, the
//! `.itch.toml` action's arguments, the target's folder as the working
//! folder, and the platform slug of the build GRID runs (`linux`, `win`,
//! `mac`). A Windows build off Windows gets the compat tool and the Wine
//! prefix.

use std::path::{Path, PathBuf};

use super::installer::game_dir;
use super::launch::{Host, TargetPlatform};
use super::list::cover_of;
use super::meta::ItchMeta;
use super::types::Game;
use crate::library::registry::InstalledGame;
use crate::library::specials::native::LAUNCH_SOURCE_SIDECAR;
use crate::stores::amazon::row::join_args;
use crate::stores::{GameSource, StoreKind};

/// The game's folder: [`ItchMeta::install_dir`], or its game folder for a
/// setup program's install.
pub fn game_folder(meta: &ItchMeta) -> PathBuf {
    let install = PathBuf::from(meta.install_dir.trim());
    if meta.via_installer {
        game_dir(&install)
    } else {
        install
    }
}

/// The title a row shows: the page's, else "itch.io game <id>".
pub fn title_of(game: &Game, game_id: i64) -> String {
    let title = game.title.trim();
    if title.is_empty() {
        format!("itch.io game {game_id}")
    } else {
        title.to_string()
    }
}

/// The row for the itch.io game `game`, installed as `meta` says.
///
/// The executable is [`ItchMeta::executable`] (blank when GRID found none:
/// Game Settings asks); the working folder is its folder, relative to the
/// game's folder with `/`. `compat_tool` and the prefix are set only for a
/// build that needs Proton on `host`. `installed_at` is now;
/// `filesize_bytes` is left `0` for the caller to fill; the cover is the
/// caller's (the store art cache), [`cover_url`] names it.
pub fn itch_row(game: &Game, meta: &ItchMeta, compat_tool: &str, host: Host) -> InstalledGame {
    let folder = game_folder(meta);
    let dir = folder.to_string_lossy().into_owned();
    let executable = meta.executable();
    let working_dir = executable
        .as_deref()
        .and_then(Path::parent)
        .and_then(|parent| parent.strip_prefix(&folder).ok())
        .map(|rel| {
            rel.components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default();
    let platform = TargetPlatform::parse(&meta.platform).unwrap_or(host.native_platform());
    let proton = platform.needs_proton(host);
    let game_id = if meta.game_id > 0 {
        meta.game_id
    } else {
        game.id
    };
    let developer = game
        .user
        .as_ref()
        .map(|user| {
            let name = user.display_name.trim();
            if name.is_empty() {
                user.username.trim().to_string()
            } else {
                name.to_string()
            }
        })
        .unwrap_or_default();
    InstalledGame {
        title: title_of(game, game_id),
        platform: StoreKind::Itch.platform_name().to_string(),
        rom_id: None,
        extracted_dir: dir.clone(),
        native_game_dir: dir,
        native_executable_path: executable
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default(),
        native_launch_parameters: meta
            .launch_target
            .args
            .as_deref()
            .map(join_args)
            .unwrap_or_default(),
        native_working_dir: working_dir,
        native_launch_source: LAUNCH_SOURCE_SIDECAR.to_string(),
        native_compat_tool: if proton {
            compat_tool.trim().to_string()
        } else {
            String::new()
        },
        native_wineprefix: if proton {
            meta.prefix.clone().unwrap_or_default()
        } else {
            String::new()
        },
        platform_slug: platform.slug().to_string(),
        revision: meta.version_label.clone(),
        description: game.short_text.trim().to_string(),
        companies: developer,
        installed_at: chrono::Utc::now().timestamp(),
        source: GameSource::Store(StoreKind::Itch),
        store_id: game_id.to_string(),
        store_meta: meta.to_json(),
        ..Default::default()
    }
}

/// The cover URL of the page (its still frame for an animated cover), for
/// the caller's art cache.
pub fn cover_url(game: &Game) -> String {
    cover_of(game)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch::native::build_native_command;
    use crate::stores::itch::launch::{HostArch, HostOs};
    use crate::stores::itch::meta::ItchLaunchTarget;
    use crate::stores::itch::types::User;
    use std::fs;

    const LINUX: Host = Host {
        os: HostOs::Linux,
        arch: HostArch::Amd64,
    };
    const WINDOWS: Host = Host {
        os: HostOs::Windows,
        arch: HostArch::Amd64,
    };

    fn game() -> Game {
        Game {
            id: 48,
            title: "Frog Pond".into(),
            short_text: "Ribbit.".into(),
            cover_url: "https://img.itch.zone/frog.gif".into(),
            still_cover_url: "https://img.itch.zone/frog.png".into(),
            user: Some(User {
                username: "pondworks".into(),
                display_name: "Pond Works".into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn windows_meta(install: &Path) -> ItchMeta {
        ItchMeta {
            game_id: 48,
            upload_id: 1207,
            cave_id: "cave-1".into(),
            platform: "windows".into(),
            via_installer: true,
            prefix: Some(
                install
                    .join("game")
                    .join("prefix")
                    .to_string_lossy()
                    .into_owned(),
            ),
            launch_target: ItchLaunchTarget {
                path: "game/bin/Frog.exe".into(),
                args: Some(vec!["-windowed".into(), "two words".into()]),
            },
            install_dir: install.to_string_lossy().into_owned(),
            version_label: "1.0.3".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_windows_installer_row_runs_through_proton_off_windows() {
        let install = Path::new("/games/itch.io/frog-pond");
        let meta = windows_meta(install);
        let row = itch_row(&game(), &meta, "GE-Proton9-20", LINUX);
        assert_eq!(row.title, "Frog Pond");
        assert_eq!(row.platform, "itch.io");
        assert_eq!(row.platform_slug, "win");
        assert_eq!(row.source, GameSource::Store(StoreKind::Itch));
        assert_eq!(row.store_id, "48");
        assert_eq!(row.rom_id, None);
        let folder = install.join("game");
        assert_eq!(row.extracted_dir, folder.to_string_lossy());
        assert_eq!(row.native_game_dir, folder.to_string_lossy());
        assert_eq!(
            PathBuf::from(&row.native_executable_path),
            folder.join("bin").join("Frog.exe")
        );
        assert_eq!(row.native_launch_parameters, "-windowed 'two words'");
        assert_eq!(row.native_working_dir, "bin");
        assert_eq!(row.native_compat_tool, "GE-Proton9-20");
        assert_eq!(row.native_wineprefix, meta.prefix.clone().unwrap());
        assert_eq!(row.revision, "1.0.3");
        assert_eq!(row.description, "Ribbit.");
        assert_eq!(row.companies, "Pond Works");
        assert_eq!(ItchMeta::from_json(&row.store_meta), meta);
        assert!(row.is_native());
        assert!(row.is_windows());
        assert!(row.installed_at > 0);
        assert_eq!(cover_url(&game()), "https://img.itch.zone/frog.png");
        // On Windows: no compat tool, no prefix.
        let row = itch_row(&game(), &meta, "GE-Proton9-20", WINDOWS);
        assert_eq!(row.native_compat_tool, "");
        assert_eq!(row.native_wineprefix, "");
        assert_eq!(row.platform_slug, "win");
    }

    #[test]
    fn a_linux_row_launches_its_target_directly() {
        let meta = ItchMeta {
            game_id: 48,
            platform: "linux".into(),
            launch_target: ItchLaunchTarget {
                path: "frog.x86_64".into(),
                args: None,
            },
            install_dir: "/games/itch.io/frog-pond".into(),
            prefix: Some("/ignored".into()),
            ..Default::default()
        };
        let row = itch_row(&Game::default(), &meta, "GE-Proton9-20", LINUX);
        assert_eq!(row.title, "itch.io game 48");
        assert_eq!(row.store_id, "48");
        assert_eq!(row.platform_slug, "linux");
        assert_eq!(row.native_working_dir, "");
        assert_eq!(row.native_launch_parameters, "");
        assert_eq!(row.native_compat_tool, "");
        assert_eq!(row.native_wineprefix, "");
        assert!(!row.is_windows());
        // No target found: a blank executable (Game Settings asks).
        let blank = ItchMeta {
            launch_target: ItchLaunchTarget::default(),
            ..meta
        };
        assert_eq!(
            itch_row(&game(), &blank, "", LINUX).native_executable_path,
            ""
        );
    }

    #[test]
    fn launch_native_builds_the_command_from_an_itch_row() {
        let dir = tempfile::tempdir().unwrap();
        let install = dir.path().join("frog-pond");
        let exe = install.join("game").join("bin").join("Frog.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"MZ").unwrap();
        let meta = windows_meta(&install);
        let row = itch_row(&game(), &meta, "GE-Proton9-20", LINUX);
        let umu = PathBuf::from("/usr/bin/umu-run");
        let which = |name: &str| (name == "umu-run").then(|| umu.clone());
        let launch = build_native_command(&row, dir.path(), "", "linux", &which, None).unwrap();
        assert_eq!(
            launch.argv,
            [
                umu.to_string_lossy().into_owned(),
                exe.to_string_lossy().into_owned(),
                "-windowed".to_string(),
                "two words".to_string(),
            ]
        );
        assert!(launch
            .env
            .contains(&("PROTONPATH".to_string(), "GE-Proton9-20".to_string())));
        assert!(launch
            .env
            .contains(&("WINEPREFIX".to_string(), meta.prefix.clone().unwrap())));
        assert_eq!(launch.cwd, exe.parent().unwrap());

        // A Linux build runs its own program.
        let linux_exe = install.join("frog.x86_64");
        fs::write(&linux_exe, b"\x7fELF").unwrap();
        let linux = ItchMeta {
            platform: "linux".into(),
            via_installer: false,
            prefix: None,
            launch_target: ItchLaunchTarget {
                path: "frog.x86_64".into(),
                args: Some(vec!["--fullscreen".into()]),
            },
            ..meta
        };
        let row = itch_row(&game(), &linux, "GE-Proton9-20", LINUX);
        let launch =
            build_native_command(&row, dir.path(), "GE-Proton9-20", "linux", &which, None).unwrap();
        assert_eq!(
            launch.argv,
            [
                linux_exe.to_string_lossy().into_owned(),
                "--fullscreen".to_string()
            ]
        );
        assert!(launch.env.is_empty());
    }
}

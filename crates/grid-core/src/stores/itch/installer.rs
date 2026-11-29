//! Windows setup programs among itch.io uploads. butler installs none of
//! them: a setup `.exe` (NSIS, Inno) or `.msi` lands unchanged in the
//! install folder (`docs/stores-itch-plan.md`, "Spike results"). GRID runs
//! it with the offline installer's machinery (`stores::offline::exec`):
//! silently into [`GAME_SUBDIR`] under the install folder, in the game's
//! Proton prefix on Linux and natively on Windows; a setup program GRID
//! can't name opens its own window, where one may open. The setup file is
//! deleted once it has installed.
//!
//! [`detect_setup`] decides whether a finished `Install.Perform` left a
//! setup program instead of a game.

use std::fs;
use std::path::{Path, PathBuf};

use super::types::Upload;
use crate::library::queue::StoreProgressSink;
use crate::library::LibraryError;
use crate::stores::offline::exe::setup_flavor;
use crate::stores::offline::exec::{self, ExeRun, InstallerFlavor, InstallerSpawner, Watch};
use crate::stores::offline::{default_prefix, is_extra};

/// The folder under butler's install folder that a setup program installs
/// the game into.
pub const GAME_SUBDIR: &str = "game";

/// butler's own folder in an install folder (its receipt).
pub const BUTLER_DIR: &str = ".itch";

/// A setup program butler left in an install folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupFile {
    pub path: PathBuf,
    pub flavor: InstallerFlavor,
    /// The Inno language GRID asks for, `""` for the default.
    pub lang: String,
    pub bytes: u64,
}

/// Words in a file name that mark a setup program GRID can't identify by
/// its bytes.
const SETUP_WORDS: [&str; 2] = ["setup", "install"];

/// The setup program in `install_dir`, `None` when the folder holds a game.
///
/// Through a single wrapper folder (an archive holding `Frog/setup.exe`),
/// the folder must hold exactly one `.exe` or `.msi` and nothing else but
/// notes and pictures (no folders). butler's own [`BUTLER_DIR`], hidden
/// files, and at the top [`GAME_SUBDIR`] (a game a setup program already
/// installed, on an update) don't count. The file is a setup program when
/// it is a `.msi`, an NSIS or Inno Setup installer by its bytes, or another
/// program whose name (or the upload's file name or display name) says
/// "setup" or "install"; a lone `Frog.exe` is a game.
pub fn detect_setup(install_dir: &Path, upload: &Upload) -> Option<SetupFile> {
    let mut dir = install_dir.to_path_buf();
    let mut top = true;
    loop {
        let entries: Vec<_> = fs::read_dir(&dir)
            .ok()?
            .flatten()
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
                !name.starts_with('.') && !(top && is_dir && name == GAME_SUBDIR)
            })
            .collect();
        top = false;
        if entries.len() == 1 && entries[0].file_type().ok()?.is_dir() {
            dir = entries[0].path();
            continue;
        }
        if entries
            .iter()
            .any(|entry| entry.file_type().map_or(true, |t| !t.is_file()))
        {
            return None;
        }
        let mut programs = Vec::new();
        for entry in &entries {
            let lower = entry.file_name().to_string_lossy().to_lowercase();
            if lower.ends_with(".exe") || lower.ends_with(".msi") {
                programs.push(entry.path());
            } else if !is_extra(&lower) {
                return None;
            }
        }
        let [path] = programs.as_slice() else {
            return None;
        };
        let (flavor, lang) = setup_flavor(path);
        let named_setup = || {
            let file = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            [file.as_str(), &upload.filename, &upload.display_name]
                .iter()
                .map(|name| name.to_lowercase())
                .any(|name| SETUP_WORDS.iter().any(|word| name.contains(word)))
        };
        let setup = match flavor {
            InstallerFlavor::Msi | InstallerFlavor::Nsis | InstallerFlavor::Inno => true,
            InstallerFlavor::Unknown => named_setup(),
        };
        return setup.then(|| SetupFile {
            path: path.clone(),
            flavor,
            lang,
            bytes: fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        });
    }
}

/// Whether an upload looks like a setup program before it is downloaded,
/// for the install dialog's "setup program" line. A best guess from
/// itch.io's metadata only: a `.msi`, or a `.exe` whose file name or
/// display name says "setup" or "install" (the words [`detect_setup`]
/// reads). It misses a setup program with a plain name (an NSIS or Inno
/// `Frog.exe`, which only its bytes give away) and one inside an archive;
/// [`detect_setup`] decides after the download.
pub fn looks_like_setup(upload: &Upload) -> bool {
    let file = upload.filename.trim().to_lowercase();
    if file.ends_with(".msi") {
        return true;
    }
    if !file.ends_with(".exe") {
        return false;
    }
    [file, upload.display_name.to_lowercase()]
        .iter()
        .any(|name| SETUP_WORDS.iter().any(|word| name.contains(word)))
}

/// The folder a setup program installs the game into.
pub fn game_dir(install_dir: &Path) -> PathBuf {
    install_dir.join(GAME_SUBDIR)
}

/// The Proton prefix of a game a setup program installs into `game_dir`
/// (`<game dir>/prefix`, as a GOG offline install's), so removing the game
/// folder removes it.
pub fn prefix_for(game_dir: &Path) -> PathBuf {
    default_prefix(game_dir)
}

/// One setup program run.
pub struct SetupRun<'a> {
    pub setup: &'a SetupFile,
    /// butler's install folder (the setup file's wrapper folders are
    /// removed up to it).
    pub install_dir: &'a Path,
    /// Where the game goes ([`game_dir`]).
    pub game_dir: &'a Path,
    /// The Proton prefix, `None` on Windows.
    pub prefix: Option<&'a Path>,
    pub compat: &'a str,
    pub wizard_allowed: bool,
    pub spawner: &'a dyn InstallerSpawner,
    pub watch: Watch,
}

/// Runs a setup program into its game folder with
/// [`exec::run_exe`] (its flavor's silent runs, then its window where
/// allowed), then deletes the setup file (and wrapper folders it leaves
/// empty). A failed or cancelled run keeps it; the errors are
/// [`exec::run_exe`]'s.
pub fn run_setup(run: &SetupRun<'_>, sink: &mut dyn StoreProgressSink) -> Result<(), LibraryError> {
    fs::create_dir_all(run.game_dir)?;
    exec::run_exe(
        &ExeRun {
            setup: &run.setup.path,
            dest: run.game_dir,
            prefix: run.prefix,
            compat: run.compat,
            lang: &run.setup.lang,
            flavor: run.setup.flavor,
            wizard_allowed: run.wizard_allowed,
            expected_bytes: run.setup.bytes,
            spawner: run.spawner,
            watch: run.watch,
        },
        sink,
    )?;
    remove_setup(&run.setup.path, run.install_dir);
    Ok(())
}

/// Deletes the setup file, then each wrapper folder up to (not including)
/// `install_dir` that is left empty.
fn remove_setup(path: &Path, install_dir: &Path) {
    let _ = fs::remove_file(path);
    let mut dir = path.parent();
    while let Some(folder) = dir {
        if folder == install_dir || !folder.starts_with(install_dir) {
            break;
        }
        if fs::remove_dir(folder).is_err() {
            break;
        }
        dir = folder.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::offline::exe::NSIS_SIGNATURE;

    fn nsis() -> Vec<u8> {
        let mut bytes = b"MZ".to_vec();
        bytes.resize(512, 0);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes.extend_from_slice(&NSIS_SIGNATURE);
        bytes.resize(2048, 0);
        bytes
    }

    fn inno() -> Vec<u8> {
        let mut bytes = b"MZ".to_vec();
        bytes.resize(64, 0);
        bytes.extend_from_slice(&[
            b'r', b'D', b'l', b'P', b't', b'S', 0xCD, 0xE6, 0xD7, b'{', 0x0B, b'*',
        ]);
        bytes.resize(2048, 0);
        bytes
    }

    fn folder(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        dir
    }

    fn upload(filename: &str) -> Upload {
        Upload {
            filename: filename.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_lone_nsis_or_inno_exe_or_msi_is_a_setup_program() {
        let dir = folder(&[("FrogGame.exe", &nsis()), (".itch/receipt.json.gz", b"x")]);
        let found = detect_setup(dir.path(), &upload("FrogGame.exe")).unwrap();
        assert_eq!(found.flavor, InstallerFlavor::Nsis);
        assert_eq!(found.path, dir.path().join("FrogGame.exe"));
        assert_eq!(found.bytes, 2048);
        let dir = folder(&[("frog-1.2.exe", &inno()), ("README.txt", b"hi")]);
        let found = detect_setup(dir.path(), &upload("frog-1.2.exe")).unwrap();
        assert_eq!(found.flavor, InstallerFlavor::Inno);
        let dir = folder(&[("Frog.msi", b"\xD0\xCF\x11\xE0")]);
        assert_eq!(
            detect_setup(dir.path(), &upload("Frog.msi"))
                .unwrap()
                .flavor,
            InstallerFlavor::Msi
        );
    }

    #[test]
    fn an_unknown_exe_is_a_setup_only_by_its_name() {
        let dir = folder(&[("Frog.exe", b"MZ a portable game")]);
        assert_eq!(detect_setup(dir.path(), &upload("Frog.exe")), None);
        let found = detect_setup(dir.path(), &upload("Frog-Setup.exe")).unwrap();
        assert_eq!(found.flavor, InstallerFlavor::Unknown);
        let dir = folder(&[("FrogInstaller.exe", b"MZ")]);
        assert!(detect_setup(dir.path(), &upload("x.zip")).is_some());
        let mut named = upload("frog.exe");
        named.display_name = "Windows installer".into();
        let dir = folder(&[("frog.exe", b"MZ")]);
        assert!(detect_setup(dir.path(), &named).is_some());
    }

    #[test]
    fn an_upload_looks_like_a_setup_by_its_names() {
        assert!(looks_like_setup(&upload("Frog.msi")));
        assert!(looks_like_setup(&upload("TinMoonDiner-Setup-0.9.exe")));
        assert!(looks_like_setup(&upload("FrogInstaller.EXE")));
        let mut named = upload("frog.exe");
        named.display_name = "Windows installer".into();
        assert!(looks_like_setup(&named));
        // A plain exe, an archive (even a "setup" one) and a Linux build aren't.
        assert!(!looks_like_setup(&upload("Frog.exe")));
        assert!(!looks_like_setup(&upload("frog-setup.zip")));
        let mut zip = upload("frog-win.zip");
        zip.display_name = "Installer".into();
        assert!(!looks_like_setup(&zip));
        assert!(!looks_like_setup(&upload("frog-linux.tar.gz")));
        assert!(!looks_like_setup(&upload("")));
    }

    #[test]
    fn a_game_folder_is_not_a_setup() {
        // Folders beside the exe: a game.
        let dir = folder(&[("Frog.exe", &nsis()), ("Frog_Data/level0", b"x")]);
        assert_eq!(detect_setup(dir.path(), &upload("frog.zip")), None);
        // Two programs.
        let dir = folder(&[("setup.exe", &nsis()), ("Frog.exe", b"MZ")]);
        assert_eq!(detect_setup(dir.path(), &upload("frog.zip")), None);
        // A file that is neither a program nor a note.
        let dir = folder(&[("setup.exe", &nsis()), ("data.pak", b"x")]);
        assert_eq!(detect_setup(dir.path(), &upload("frog.zip")), None);
        // A Linux build.
        let dir = folder(&[("frog.x86_64", b"\x7fELF")]);
        assert_eq!(detect_setup(dir.path(), &upload("frog.zip")), None);
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(detect_setup(empty.path(), &upload("x")), None);
        assert_eq!(
            detect_setup(&empty.path().join("missing"), &upload("x")),
            None
        );
    }

    #[test]
    fn a_wrapper_folder_and_an_installed_game_folder_are_looked_through() {
        let dir = folder(&[("Frog/setup.exe", &nsis()), ("Frog/manual.pdf", b"x")]);
        let found = detect_setup(dir.path(), &upload("frog.zip")).unwrap();
        assert_eq!(found.path, dir.path().join("Frog").join("setup.exe"));
        // An update: the new setup beside the game it installed before.
        let dir = folder(&[("setup.exe", &nsis()), ("game/Frog.exe", b"MZ")]);
        assert!(detect_setup(dir.path(), &upload("setup.exe")).is_some());
        // ... but a "game" folder deeper down is part of a game.
        let dir = folder(&[("Frog/setup.exe", &nsis()), ("Frog/game/x", b"MZ")]);
        assert_eq!(detect_setup(dir.path(), &upload("frog.zip")), None);
    }

    #[test]
    fn the_game_folder_and_prefix_live_under_the_install_folder() {
        let install = Path::new("/games/itch.io/frog");
        assert_eq!(game_dir(install), install.join("game"));
        assert_eq!(
            prefix_for(&game_dir(install)),
            install.join("game").join("prefix")
        );
    }

    // A Windows host runs the installer natively: these script Wine's
    // `Z:` paths.
    #[cfg(not(windows))]
    mod runs {
        use super::*;
        use crate::library::queue::JobPhase;
        use crate::stores::offline::exec::{InstallerCommand, InstallerProcess};
        use std::io;
        use std::sync::Mutex;
        use std::time::Duration;

        struct Done(Option<i32>);

        impl InstallerProcess for Done {
            fn try_wait(&mut self) -> io::Result<Option<Option<i32>>> {
                Ok(Some(self.0))
            }
            fn kill(&mut self) {}
        }

        /// Exits every run with `exit`, after writing a game file into the
        /// `/D=` folder when it succeeds; records every argv.
        struct Spawner {
            exit: Option<i32>,
            argvs: Mutex<Vec<Vec<String>>>,
        }

        impl InstallerSpawner for Spawner {
            fn spawn(&self, cmd: &InstallerCommand) -> io::Result<Box<dyn InstallerProcess>> {
                self.argvs.lock().unwrap().push(cmd.argv.clone());
                if self.exit == Some(0) {
                    if let Some(dir) = cmd.argv.iter().find_map(|a| a.strip_prefix("/D=")) {
                        let dir = dir.strip_prefix("Z:").unwrap_or(dir).replace('\\', "/");
                        fs::write(Path::new(&dir).join("Frog.exe"), b"MZ")?;
                    }
                }
                Ok(Box::new(Done(self.exit)))
            }
        }

        struct Sink;

        impl StoreProgressSink for Sink {
            fn progress(&mut self, _done: u64, _total: u64) {}
            fn phase(&mut self, _phase: JobPhase) {}
        }

        fn run(
            exit: Option<i32>,
        ) -> (
            tempfile::TempDir,
            Result<(), LibraryError>,
            Vec<Vec<String>>,
        ) {
            let dir = folder(&[("Frog/FrogSetup.exe", &nsis())]);
            let setup = detect_setup(dir.path(), &upload("frog.zip")).unwrap();
            let game = game_dir(dir.path());
            let prefix = prefix_for(&game);
            let spawner = Spawner {
                exit,
                argvs: Mutex::new(Vec::new()),
            };
            let result = run_setup(
                &SetupRun {
                    setup: &setup,
                    install_dir: dir.path(),
                    game_dir: &game,
                    prefix: Some(&prefix),
                    compat: "wine",
                    wizard_allowed: false,
                    spawner: &spawner,
                    watch: Watch {
                        stall: Duration::from_secs(5),
                        poll: Duration::from_millis(1),
                    },
                },
                &mut Sink,
            );
            let argvs = spawner.argvs.into_inner().unwrap();
            (dir, result, argvs)
        }

        #[test]
        fn nsis_installs_silently_into_the_game_folder_and_the_setup_goes() {
            let (dir, result, argvs) = run(Some(0));
            assert!(result.is_ok(), "{result:?}");
            let argv = &argvs[0];
            assert!(argv[argv.len() - 3].ends_with("FrogSetup.exe"));
            assert_eq!(argv[argv.len() - 2], "/S");
            let dest = argv.last().unwrap();
            assert!(dest.starts_with("/D=Z:\\"), "{dest}");
            assert!(dest.ends_with("\\game"), "{dest}");
            assert!(!dest.contains('"'), "NSIS's /D= is never quoted");
            assert!(dir.path().join("game").join("Frog.exe").is_file());
            assert!(!dir.path().join("Frog").exists(), "setup and wrapper gone");
        }

        #[test]
        fn a_failed_setup_is_kept() {
            let (dir, result, argvs) = run(Some(2));
            assert_eq!(argvs.len(), 1, "TV mode: no window");
            assert!(matches!(
                result,
                Err(LibraryError::InstallerSilentFailed { .. })
            ));
            assert!(dir.path().join("Frog").join("FrogSetup.exe").is_file());
        }
    }
}

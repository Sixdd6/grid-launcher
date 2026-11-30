//! What GRID launches for an installed itch.io game. Pure: the inputs are
//! `Launch.GetTargets`' answer, the install folder and the host.
//!
//! GRID launches itch games itself (`docs/stores-itch-plan.md`,
//! "Launching"): natively, or through Proton for a Windows build on Linux.
//!
//! Rules ([`pick_target`]):
//!
//! - only `strategy == "native"` targets count (not `html`, `url`, `shell`
//!   or `runtime`);
//! - the candidate's flavor must run here: `linux` (and `script`) on Linux,
//!   `windows` (and `script-windows`) on Windows, `macos`/`app-macos` (and
//!   `script`) on macOS; a `windows` target on Linux runs through Proton and
//!   ranks below every Linux one;
//! - the candidate's arch must run here ([`arch_rank`]): the host's own or
//!   `universal` first, an unknown arch next, 32-bit x86 on a 64-bit x86
//!   host last; anything else (arm64 on x86) is left out;
//! - when the upload lists its platforms, a candidate for a build it doesn't
//!   list is left out: a Windows upload's stray `.sh` (a developer's
//!   leftover) never wins over its `.exe`;
//! - a target in the game's Wine prefix, or outside its folder, is left out;
//! - ties keep butler's order (its host preference);
//! - the `.itch.toml` action's arguments come along.
//!
//! butler on Linux returns no Windows target unless `wine` is on `PATH`, so
//! when no target qualifies GRID looks itself ([`find_executable`]) with
//! the finder Game Settings uses for every store game
//! ([`store_executables`]: no uninstallers, redistributables, crash
//! handlers or setup programs).

use std::path::{Path, PathBuf};

use super::meta::ItchLaunchTarget;
use super::types::{LaunchTarget, Platforms};
use crate::library::specials::native::store_executables;
use crate::stores::gog::row::relative_path;

/// The host's operating system, as itch names builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    Linux,
    Windows,
    Macos,
}

/// The host's processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostArch {
    Amd64,
    X86,
    Arm64,
    Other,
}

/// The computer GRID runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Host {
    pub os: HostOs,
    pub arch: HostArch,
}

impl Host {
    /// This computer.
    pub fn current() -> Host {
        let os = if cfg!(target_os = "windows") {
            HostOs::Windows
        } else if cfg!(target_os = "macos") {
            HostOs::Macos
        } else {
            HostOs::Linux
        };
        let arch = match std::env::consts::ARCH {
            "x86_64" => HostArch::Amd64,
            "x86" => HostArch::X86,
            "aarch64" => HostArch::Arm64,
            _ => HostArch::Other,
        };
        Host { os, arch }
    }

    /// The build that runs natively here.
    pub fn native_platform(self) -> TargetPlatform {
        match self.os {
            HostOs::Linux => TargetPlatform::Linux,
            HostOs::Windows => TargetPlatform::Windows,
            HostOs::Macos => TargetPlatform::Macos,
        }
    }

    /// Whether a Windows build runs here through Proton (Linux only: umu is
    /// a Linux tool).
    pub fn runs_windows_via_proton(self) -> bool {
        self.os == HostOs::Linux
    }
}

/// Which build GRID runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetPlatform {
    Linux,
    Windows,
    Macos,
}

impl TargetPlatform {
    /// [`super::ItchMeta::platform`]'s value.
    pub fn as_str(self) -> &'static str {
        match self {
            TargetPlatform::Linux => "linux",
            TargetPlatform::Windows => "windows",
            TargetPlatform::Macos => "macos",
        }
    }

    /// The platform a meta value names, `None` for anything else.
    pub fn parse(value: &str) -> Option<TargetPlatform> {
        match value.trim() {
            "linux" => Some(TargetPlatform::Linux),
            "windows" => Some(TargetPlatform::Windows),
            "macos" => Some(TargetPlatform::Macos),
            _ => None,
        }
    }

    /// The registry `platform_slug` (the native launch rules key on it, as
    /// for GOG's `linux`/`win`).
    pub fn slug(self) -> &'static str {
        match self {
            TargetPlatform::Linux => "linux",
            TargetPlatform::Windows => "win",
            TargetPlatform::Macos => "mac",
        }
    }

    /// Whether this build needs Proton (a Wine prefix) on `host`.
    pub fn needs_proton(self, host: Host) -> bool {
        self == TargetPlatform::Windows && host.os != HostOs::Windows
    }

    /// Whether an upload lists this platform.
    pub fn listed_in(self, platforms: &Platforms) -> bool {
        let arch = match self {
            TargetPlatform::Linux => &platforms.linux,
            TargetPlatform::Windows => &platforms.windows,
            TargetPlatform::Macos => &platforms.osx,
        };
        arch.as_deref().is_some_and(|a| !a.trim().is_empty())
    }
}

/// What GRID will launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedTarget {
    /// Relative to the install folder.
    pub target: ItchLaunchTarget,
    pub platform: TargetPlatform,
    /// butler named it (else GRID's own finder did).
    pub from_butler: bool,
}

/// The platform a candidate of `flavor` runs as on `host`, and its tier
/// (0: native, 1: Windows through Proton). `None`: it doesn't run here.
pub fn flavor_platform(flavor: &str, host: Host) -> Option<(TargetPlatform, u8)> {
    let native = host.native_platform();
    match (flavor.trim(), host.os) {
        ("linux", HostOs::Linux) => Some((native, 0)),
        ("windows" | "script-windows", HostOs::Windows) => Some((native, 0)),
        ("macos" | "app-macos", HostOs::Macos) => Some((native, 0)),
        ("script", HostOs::Linux | HostOs::Macos) => Some((native, 0)),
        ("windows", HostOs::Linux) => Some((TargetPlatform::Windows, 1)),
        _ => None,
    }
}

/// How well a candidate's arch suits `host`: 0 its own or `universal`, 1
/// unknown (blank), 2 32-bit x86 on a 64-bit x86 host (or x86 builds on a
/// Windows arm64 host, which emulates them). `None`: it doesn't run here.
pub fn arch_rank(arch: &str, host: Host) -> Option<u8> {
    let arch = arch.trim().to_ascii_lowercase();
    let own = match host.arch {
        HostArch::Amd64 => "amd64",
        HostArch::X86 => "386",
        HostArch::Arm64 => "arm64",
        HostArch::Other => "",
    };
    match arch.as_str() {
        "" => Some(1),
        "universal" => Some(0),
        a if !own.is_empty() && a == own => Some(0),
        "386" if host.arch == HostArch::Amd64 => Some(2),
        "386" | "amd64" if host.arch == HostArch::Arm64 && host.os == HostOs::Windows => Some(2),
        _ => None,
    }
}

/// `rel`'s parts joined with `/`.
fn slash(rel: &Path) -> String {
    rel.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// A target's path relative to `install_dir`: its full path inside the
/// folder, else the candidate's own (relative) path; `None` when neither is
/// a plain path inside the folder.
fn target_rel(target: &LaunchTarget, install_dir: &Path) -> Option<PathBuf> {
    let strategy = target.strategy.as_ref()?;
    let full = Path::new(strategy.full_target_path.trim());
    if !strategy.full_target_path.trim().is_empty() {
        if let Ok(rel) = full.strip_prefix(install_dir) {
            return relative_path(&rel.to_string_lossy());
        }
        if full.is_absolute() || full.has_root() {
            return None;
        }
    }
    strategy
        .candidate
        .as_ref()
        .and_then(|c| relative_path(&c.path))
}

/// The target butler found that GRID runs (see the module rules), `None`
/// when none qualifies. `platforms` are the upload's (a build it doesn't
/// list is left out, unless it lists none); `skip` holds folders a target
/// must not be in (the game's Wine prefix).
pub fn pick_target(
    targets: &[LaunchTarget],
    install_dir: &Path,
    host: Host,
    platforms: &Platforms,
    skip: &[PathBuf],
) -> Option<PickedTarget> {
    let listed = lists_any_platform(platforms);
    let mut best: Option<((u8, u8), PickedTarget)> = None;
    for target in targets {
        let Some(strategy) = target.strategy.as_ref() else {
            continue;
        };
        if strategy.strategy.trim() != "native" {
            continue;
        }
        let Some(candidate) = strategy.candidate.as_ref() else {
            continue;
        };
        let Some((platform, tier)) = flavor_platform(&candidate.flavor, host) else {
            continue;
        };
        if listed && !platform.listed_in(platforms) {
            continue;
        }
        let Some(arch) = arch_rank(&candidate.arch, host) else {
            continue;
        };
        let Some(rel) = target_rel(target, install_dir) else {
            continue;
        };
        let abs = install_dir.join(&rel);
        if skip.iter().any(|dir| abs.starts_with(dir)) {
            continue;
        }
        let rank = (tier, arch);
        if best.as_ref().is_some_and(|(have, _)| *have <= rank) {
            continue;
        }
        let args = target
            .action
            .as_ref()
            .map(|action| action.args.clone())
            .filter(|args| !args.is_empty());
        best = Some((
            rank,
            PickedTarget {
                target: ItchLaunchTarget {
                    path: slash(&rel),
                    args,
                },
                platform,
                from_butler: true,
            },
        ));
    }
    best.map(|(_, picked)| picked)
}

/// GRID's own look for the game's program in `install_dir` (Game
/// Settings' finder, [`store_executables`]), for a folder butler named no
/// usable target in. The upload's `platforms` decide which builds to look
/// for: on Linux its Linux build (scripts and ELF binaries), then its
/// Windows build (`.exe`, through Proton); on Windows the `.exe`; on macOS
/// scripts and binaries. An upload that lists no platform is looked at for
/// every build that runs here. `skip` holds the game's Wine prefix.
pub fn find_executable(
    install_dir: &Path,
    title: &str,
    host: Host,
    platforms: &Platforms,
    skip: &[PathBuf],
) -> Option<PickedTarget> {
    let unlisted = !lists_any_platform(platforms);
    let wanted = |platform: TargetPlatform| unlisted || platform.listed_in(platforms);
    let mut order: Vec<TargetPlatform> = Vec::new();
    let native = host.native_platform();
    if wanted(native) {
        order.push(native);
    }
    if host.runs_windows_via_proton() && wanted(TargetPlatform::Windows) {
        order.push(TargetPlatform::Windows);
    }
    for platform in order {
        let windows = platform == TargetPlatform::Windows;
        let found = store_executables(install_dir, title, windows, skip);
        let Some(first) = found.first() else {
            continue;
        };
        let rel = first.strip_prefix(install_dir).ok()?;
        return Some(PickedTarget {
            target: ItchLaunchTarget {
                path: slash(rel),
                args: None,
            },
            platform,
            from_butler: false,
        });
    }
    None
}

/// Whether the upload names any build (Linux, Windows or macOS).
fn lists_any_platform(platforms: &Platforms) -> bool {
    [
        TargetPlatform::Linux,
        TargetPlatform::Windows,
        TargetPlatform::Macos,
    ]
    .iter()
    .any(|p| p.listed_in(platforms))
}

/// What GRID launches: butler's best target ([`pick_target`]), else GRID's
/// own find ([`find_executable`]). `None`: neither found anything (the row
/// is written with a blank executable and Game Settings asks).
pub fn choose_target(
    targets: &[LaunchTarget],
    install_dir: &Path,
    title: &str,
    host: Host,
    platforms: &Platforms,
    skip: &[PathBuf],
) -> Option<PickedTarget> {
    pick_target(targets, install_dir, host, platforms, skip)
        .or_else(|| find_executable(install_dir, title, host, platforms, skip))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::itch::types::{Candidate, LaunchAction, StrategyResult};
    use std::fs;

    const LINUX: Host = Host {
        os: HostOs::Linux,
        arch: HostArch::Amd64,
    };
    const WINDOWS: Host = Host {
        os: HostOs::Windows,
        arch: HostArch::Amd64,
    };
    const MAC: Host = Host {
        os: HostOs::Macos,
        arch: HostArch::Arm64,
    };

    fn dir() -> PathBuf {
        PathBuf::from("/games/itch.io/frog")
    }

    fn target(strategy: &str, rel: &str, flavor: &str, arch: &str) -> LaunchTarget {
        LaunchTarget {
            action: None,
            strategy: Some(StrategyResult {
                strategy: strategy.into(),
                full_target_path: dir().join(rel).to_string_lossy().into_owned(),
                candidate: Some(Candidate {
                    path: rel.into(),
                    flavor: flavor.into(),
                    arch: arch.into(),
                    size: 1,
                }),
            }),
        }
    }

    fn pick(targets: &[LaunchTarget], host: Host) -> Option<(String, TargetPlatform)> {
        pick_target(targets, &dir(), host, &Platforms::default(), &[])
            .map(|p| (p.target.path, p.platform))
    }

    #[test]
    fn a_host_native_target_beats_a_windows_one_on_linux() {
        let targets = [
            target("native", "Frog.exe", "windows", "amd64"),
            target("native", "frog.x86_64", "linux", "amd64"),
        ];
        assert_eq!(
            pick(&targets, LINUX),
            Some(("frog.x86_64".into(), TargetPlatform::Linux))
        );
        assert_eq!(
            pick(&targets, WINDOWS),
            Some(("Frog.exe".into(), TargetPlatform::Windows))
        );
        assert_eq!(pick(&targets, MAC), None, "no Proton on macOS");
        // Only the Windows build: it runs through Proton on Linux.
        let picked = pick_target(&targets[..1], &dir(), LINUX, &Platforms::default(), &[]).unwrap();
        assert_eq!(picked.platform, TargetPlatform::Windows);
        assert!(picked.platform.needs_proton(LINUX));
        assert!(!picked.platform.needs_proton(WINDOWS));
        assert!(picked.from_butler);
    }

    #[test]
    fn only_native_strategies_count() {
        let targets = [
            target("html", "index.html", "html", ""),
            target("url", "x", "linux", ""),
            target("shell", "x", "linux", ""),
            target("runtime", "game.love", "love", ""),
            target("native", "game.jar", "jar", ""),
        ];
        assert_eq!(pick(&targets, LINUX), None);
        let mut no_strategy = target("native", "x", "linux", "");
        no_strategy.strategy = None;
        assert_eq!(pick(&[no_strategy], LINUX), None);
    }

    #[test]
    fn arch_ranks_own_then_unknown_then_32_bit_and_ties_keep_butlers_order() {
        let targets = [
            target("native", "frog32", "linux", "386"),
            target("native", "frog", "linux", ""),
            target("native", "frog64", "linux", "amd64"),
            target("native", "frog-arm", "linux", "arm64"),
            target("native", "frog-uni", "linux", "universal"),
        ];
        assert_eq!(pick(&targets, LINUX).unwrap().0, "frog64");
        assert_eq!(pick(&targets[..2], LINUX).unwrap().0, "frog");
        assert_eq!(pick(&targets[..1], LINUX).unwrap().0, "frog32");
        let arm = Host {
            os: HostOs::Linux,
            arch: HostArch::Arm64,
        };
        assert_eq!(
            pick(&targets[..1], arm),
            None,
            "x86 doesn't run on arm64 Linux"
        );
        assert_eq!(pick(&targets, arm).unwrap().0, "frog-arm");
        // Two equally good: butler's first.
        let tie = [
            target("native", "first.sh", "script", ""),
            target("native", "second", "linux", ""),
        ];
        assert_eq!(pick(&tie, LINUX).unwrap().0, "first.sh");
        assert_eq!(arch_rank("AMD64", LINUX), Some(0));
        assert_eq!(arch_rank("386", WINDOWS), Some(2));
        let win_arm = Host {
            os: HostOs::Windows,
            arch: HostArch::Arm64,
        };
        assert_eq!(arch_rank("amd64", win_arm), Some(2));
    }

    #[test]
    fn mac_flavors_run_on_macos_only() {
        let targets = [target("native", "Frog.app", "app-macos", "universal")];
        assert_eq!(
            pick(&targets, MAC),
            Some(("Frog.app".into(), TargetPlatform::Macos))
        );
        assert_eq!(pick(&targets, LINUX), None);
        assert_eq!(flavor_platform("script-windows", LINUX), None);
        assert_eq!(
            flavor_platform("script-windows", WINDOWS),
            Some((TargetPlatform::Windows, 0))
        );
    }

    #[test]
    fn the_actions_args_come_along_and_paths_are_relative() {
        let mut t = target("native", "bin/frog", "linux", "amd64");
        t.action = Some(LaunchAction {
            name: "Play".into(),
            path: "bin/frog".into(),
            args: vec!["--fullscreen".into(), "-v".into()],
        });
        let picked = pick_target(&[t], &dir(), LINUX, &Platforms::default(), &[]).unwrap();
        assert_eq!(picked.target.path, "bin/frog");
        assert_eq!(
            picked.target.args,
            Some(vec!["--fullscreen".to_string(), "-v".to_string()])
        );
        // No full path: the candidate's own.
        let mut bare = target("native", "bin\\frog", "linux", "");
        bare.strategy.as_mut().unwrap().full_target_path.clear();
        assert_eq!(pick(&[bare], LINUX).unwrap().0, "bin/frog");
    }

    #[test]
    fn targets_outside_the_folder_or_in_the_prefix_are_left_out() {
        let mut outside = target("native", "x", "linux", "");
        outside.strategy.as_mut().unwrap().full_target_path = "/usr/bin/x".into();
        assert_eq!(pick(&[outside], LINUX), None);
        let mut climbing = target("native", "../x", "linux", "");
        climbing.strategy.as_mut().unwrap().full_target_path.clear();
        assert_eq!(pick(&[climbing], LINUX), None);
        let in_prefix = target(
            "native",
            "prefix/drive_c/windows/notepad.exe",
            "windows",
            "",
        );
        let game = target("native", "Frog.exe", "windows", "");
        let skip = [dir().join("prefix")];
        let picked = pick_target(
            &[in_prefix, game],
            &dir(),
            LINUX,
            &Platforms::default(),
            &skip,
        )
        .unwrap();
        assert_eq!(picked.target.path, "Frog.exe");
    }

    fn platforms(windows: bool, linux: bool) -> Platforms {
        Platforms {
            windows: windows.then(|| "all".to_string()),
            linux: linux.then(|| "all".to_string()),
            osx: None,
        }
    }

    #[test]
    fn the_finder_takes_a_windows_build_on_linux_without_its_junk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in [
            "unins000.exe",
            "Frog.exe",
            "UnityCrashHandler64.exe",
            "setup.exe",
            "_CommonRedist/vcredist_x64.exe",
            "prefix/drive_c/windows/notepad.exe",
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"MZ").unwrap();
        }
        let skip = [root.join("prefix")];
        let picked = find_executable(root, "Frog", LINUX, &platforms(true, false), &skip).unwrap();
        assert_eq!(picked.target.path, "Frog.exe");
        assert_eq!(picked.platform, TargetPlatform::Windows);
        assert!(!picked.from_butler);
        let picked =
            find_executable(root, "Frog", WINDOWS, &platforms(true, false), &skip).unwrap();
        assert_eq!(picked.platform, TargetPlatform::Windows);
        // A Linux-only upload never runs an .exe.
        assert_eq!(
            find_executable(root, "Frog", LINUX, &platforms(false, true), &skip),
            None
        );
    }

    #[test]
    fn the_finder_prefers_the_linux_build_and_reads_unlisted_uploads_as_any() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("Frog.exe"), b"MZ").unwrap();
        fs::create_dir_all(root.join("linux")).unwrap();
        fs::write(root.join("linux/frog.x86_64"), b"\x7fELF....").unwrap();
        let picked = find_executable(root, "Frog", LINUX, &platforms(true, true), &[]).unwrap();
        assert_eq!(picked.target.path, "linux/frog.x86_64");
        assert_eq!(picked.platform, TargetPlatform::Linux);
        let picked = find_executable(root, "Frog", LINUX, &Platforms::default(), &[]).unwrap();
        assert_eq!(picked.platform, TargetPlatform::Linux);
        // choose_target: butler's target first, else the finder.
        let butler = [LaunchTarget {
            action: None,
            strategy: Some(StrategyResult {
                strategy: "native".into(),
                full_target_path: root.join("Frog.exe").to_string_lossy().into_owned(),
                candidate: Some(Candidate {
                    path: "Frog.exe".into(),
                    flavor: "windows".into(),
                    ..Default::default()
                }),
            }),
        }];
        let chosen =
            choose_target(&butler, root, "Frog", WINDOWS, &platforms(true, true), &[]).unwrap();
        assert!(chosen.from_butler);
        assert_eq!(chosen.target.path, "Frog.exe");
        let chosen = choose_target(&[], root, "Frog", LINUX, &platforms(true, true), &[]).unwrap();
        assert!(!chosen.from_butler);
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            choose_target(
                &[],
                empty.path(),
                "Frog",
                LINUX,
                &platforms(true, true),
                &[]
            ),
            None
        );
    }

    #[test]
    fn platform_values_and_slugs() {
        for p in [
            TargetPlatform::Linux,
            TargetPlatform::Windows,
            TargetPlatform::Macos,
        ] {
            assert_eq!(TargetPlatform::parse(p.as_str()), Some(p));
        }
        assert_eq!(TargetPlatform::Windows.slug(), "win");
        assert_eq!(TargetPlatform::Linux.slug(), "linux");
        assert_eq!(TargetPlatform::Macos.slug(), "mac");
        assert_eq!(TargetPlatform::parse("osx"), None);
    }

    #[test]
    fn a_windows_uploads_stray_script_never_wins_over_its_exe() {
        // A Windows build that shipped a developer's leftover `.sh`.
        let targets = [
            target("native", "run.sh", "script", "amd64"),
            target("native", "Frog.exe", "windows", "amd64"),
        ];
        let picked = pick_target(&targets, &dir(), LINUX, &platforms(true, false), &[]).unwrap();
        assert_eq!(picked.target.path, "Frog.exe");
        assert_eq!(picked.platform, TargetPlatform::Windows);
        // An upload that lists both builds, or none, still prefers Linux.
        let both = pick_target(&targets, &dir(), LINUX, &platforms(true, true), &[]).unwrap();
        assert_eq!(both.target.path, "run.sh");
        let none = pick_target(&targets, &dir(), LINUX, &Platforms::default(), &[]).unwrap();
        assert_eq!(none.target.path, "run.sh");
        // Only the leftover script: nothing qualifies, GRID's own find runs.
        assert!(pick_target(&targets[..1], &dir(), LINUX, &platforms(true, false), &[]).is_none());
    }
}

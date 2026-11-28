//! Region-free PlayStation BIOS dumps for the RetroArch Beetle PSX cores.
//!
//! Beetle PSX (`mednafen_psx`) and Beetle PSX HW (`mednafen_psx_hw`) name only
//! the region BIOS files `scph5500/5501/5502.bin`, but a core option
//! (`beetle_psx[_hw]_override_bios`) makes them boot a region-free dump
//! instead: `ps1_rom` loads `ps1_rom.bin`, `psxonpsp` loads
//! `psxonpsp660.bin`, from the system folder. With the option left at
//! `disabled`, or the file missing, the core falls back to the region BIOS.
//!
//! For a user whose only PS1 BIOS is such a dump, the install pass
//! ([`install_region_free`]) puts the dump in the system folder under its own
//! name and sets the option, once routing and the stand-ins have left every
//! region name empty. The installed check and the expected set count the
//! PS1 group as satisfied while the option names a dump that is in place
//! ([`active_dump`]).
//!
//! RetroArch keeps per-core options in
//! `<menu config dir>/<core name>/<core name>.opt`, or in one
//! `retroarch-core-options.cfg` when `global_core_options = "true"`
//! ([`options_file`]); both are flat `key = "value"` files.

use std::path::{Path, PathBuf};

use super::known::{known_files, MatchKind};
use super::{verify_download, write, FirmwareSource, FirmwareTarget};
use crate::autoconfig::paths::expand_user;
use crate::autoconfig::{retroarch, writers};
use crate::romm::FirmwareRecord;

/// A core that boots a region-free BIOS dump when a core option names it.
#[derive(Debug)]
pub struct CoreBiosOption {
    /// The RetroArch core id (`mednafen_psx_hw`).
    pub core_id: &'static str,
    /// RetroArch's name for the core (its `library_name`): the name of its
    /// options folder and file.
    pub core_name: &'static str,
    /// The core option.
    pub key: &'static str,
    /// Dump file name and the option value that loads it, preferred first.
    pub dumps: &'static [(&'static str, &'static str)],
}

/// Beetle PSX's region-free dumps (libretro.c, `override_bios`).
const BEETLE_DUMPS: &[(&str, &str)] =
    &[("ps1_rom.bin", "ps1_rom"), ("psxonpsp660.bin", "psxonpsp")];

/// Every core GRID knows a region-free BIOS option for.
pub const CORE_BIOS_OPTIONS: &[CoreBiosOption] = &[
    CoreBiosOption {
        core_id: "mednafen_psx_hw",
        core_name: "Beetle PSX HW",
        key: "beetle_psx_hw_override_bios",
        dumps: BEETLE_DUMPS,
    },
    CoreBiosOption {
        core_id: "mednafen_psx",
        core_name: "Beetle PSX",
        key: "beetle_psx_override_bios",
        dumps: BEETLE_DUMPS,
    },
];

/// The option value that names no dump: the core uses the region BIOS.
const DISABLED: &str = "disabled";

/// The region-free option of `core_id`, when GRID knows one.
pub fn core_bios_option(core_id: &str) -> Option<&'static CoreBiosOption> {
    let id = core_id.trim();
    CORE_BIOS_OPTIONS
        .iter()
        .find(|c| c.core_id.eq_ignore_ascii_case(id))
}

/// A firmware target's region-free option: which option to set, in which
/// file, and the dumps it can name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BiosOverride {
    pub key: String,
    /// The flat file RetroArch reads the core's options from.
    pub options_file: PathBuf,
    /// Dump file name and option value, preferred first.
    pub dumps: Vec<(String, String)>,
}

impl BiosOverride {
    pub fn for_core(option: &CoreBiosOption, options_file: PathBuf) -> Self {
        Self {
            key: option.key.to_string(),
            options_file,
            dumps: option
                .dumps
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        }
    }
}

/// A RetroArch path setting as a path: `:/rest` or `:\rest` under the
/// emulator folder, `~` expanded, a relative path under `base`. `None` for
/// a blank or `default` value.
fn setting_path(value: Option<&String>, emulator_dir: &Path, base: &Path) -> Option<PathBuf> {
    let value = value?.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("default") {
        return None;
    }
    if let Some(rest) = value
        .strip_prefix(":/")
        .or_else(|| value.strip_prefix(":\\"))
    {
        return Some(emulator_dir.join(rest));
    }
    let path = expand_user(value);
    Some(if path.is_absolute() {
        path
    } else {
        base.join(path)
    })
}

/// The file RetroArch reads `core_name`'s options from.
///
/// - With `retroarch.cfg` at `retroarch_cfg`: `global_core_options` true
///   means `core_options_path` (when set) or `retroarch-core-options.cfg`
///   beside `retroarch.cfg`; otherwise
///   `<menu config dir>/<core name>/<core name>.opt`, the menu config dir
///   being `rgui_config_directory` (when set) or `config/` beside
///   `retroarch.cfg`.
/// - Without one: `<emulator dir>/config/<core name>/<core name>.opt`, the
///   folder GRID's core config pass uses.
pub fn options_file(retroarch_cfg: Option<&Path>, emulator_dir: &Path, core_name: &str) -> PathBuf {
    let per_core = |config_dir: &Path| config_dir.join(core_name).join(format!("{core_name}.opt"));
    let Some(cfg) = retroarch_cfg else {
        return per_core(&emulator_dir.join("config"));
    };
    let cfg_dir = cfg.parent().map(Path::to_path_buf).unwrap_or_default();
    let parsed = std::fs::read_to_string(cfg)
        .map(|text| retroarch::parse_flat_cfg(&text))
        .unwrap_or_default();
    if parsed
        .get("global_core_options")
        .is_some_and(|v| retroarch::is_truthy(v))
    {
        return setting_path(parsed.get("core_options_path"), emulator_dir, &cfg_dir)
            .unwrap_or_else(|| cfg_dir.join("retroarch-core-options.cfg"));
    }
    let config_dir = setting_path(parsed.get("rgui_config_directory"), emulator_dir, &cfg_dir)
        .unwrap_or_else(|| cfg_dir.join("config"));
    per_core(&config_dir)
}

/// The option's current value in its file; `None` when the file or the
/// key is absent.
fn option_value(ov: &BiosOverride) -> Option<String> {
    let text = std::fs::read_to_string(&ov.options_file).ok()?;
    retroarch::parse_flat_cfg(&text)
        .get(&ov.key)
        .map(|v| v.trim().to_string())
}

/// The known MD5 of a dump name (lower-case hex).
fn known_md5(name: &str) -> Option<&'static str> {
    known_files()
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(name) && f.has_hash())
        .map(|f| f.md5.as_str())
}

/// Whether a file (`name`, `md5`: `""` when unknown) is the dump `dump`:
/// by its name, or by the dump's known MD5.
fn is_dump(dump: &str, name: &str, md5: &str) -> bool {
    let md5 = md5.trim().to_ascii_lowercase();
    dump.eq_ignore_ascii_case(name.trim())
        || (!md5.is_empty() && known_md5(dump) == Some(md5.as_str()))
}

/// The dump of `ov` a file is, by name or known MD5.
fn dump_of<'a>(ov: &'a BiosOverride, name: &str, md5: &str) -> Option<&'a (String, String)> {
    ov.dumps.iter().find(|(dump, _)| is_dump(dump, name, md5))
}

/// Whether a region name the core lists is in the target's folder.
pub fn region_slot_filled(target: &FirmwareTarget) -> bool {
    target
        .keywords
        .iter()
        .flatten()
        .any(|name| write::is_plain_file_name(name) && target.path.join(name).is_file())
}

/// The dumps an install may put in place for the target, preferred first:
/// every dump while the option is absent or `disabled`; only the one it
/// names when it names one (the user's choice); none for any other value,
/// or when a region file is in place.
fn wanted_dumps(target: &FirmwareTarget) -> Vec<&(String, String)> {
    let Some(ov) = &target.bios_override else {
        return Vec::new();
    };
    if region_slot_filled(target) {
        return Vec::new();
    }
    match option_value(ov) {
        None => ov.dumps.iter().collect(),
        Some(v) if v.eq_ignore_ascii_case(DISABLED) => ov.dumps.iter().collect(),
        Some(v) => ov
            .dumps
            .iter()
            .filter(|(_, value)| value.eq_ignore_ascii_case(&v))
            .collect(),
    }
}

/// The dump name an install would put in the target for a file
/// ([`wanted_dumps`]), if any.
pub fn accepts(target: &FirmwareTarget, name: &str, md5: &str) -> Option<String> {
    wanted_dumps(target)
        .into_iter()
        .find(|(dump, _)| is_dump(dump, name, md5))
        .map(|(dump, _)| dump.clone())
}

/// The dump the core boots from the target's folder: the option names it
/// and the file is there. `None` for a target without an override.
pub fn active_dump(target: &FirmwareTarget) -> Option<String> {
    let ov = target.bios_override.as_ref()?;
    let value = option_value(ov)?;
    ov.dumps
        .iter()
        .find(|(_, v)| v.eq_ignore_ascii_case(&value))
        .filter(|(dump, _)| target.path.join(dump).is_file())
        .map(|(dump, _)| dump.clone())
}

/// The dump of the target's override a file is (by name or known MD5),
/// whatever the option says.
pub fn dump_name(target: &FirmwareTarget, name: &str, md5: &str) -> Option<String> {
    dump_of(target.bios_override.as_ref()?, name, md5).map(|(dump, _)| dump.clone())
}

/// Whether a file is a member of the BIOS group the target's dumps belong
/// to (`psx-bios`), by name or known MD5, or one of the dumps.
fn in_group(ov: &BiosOverride, name: &str, md5: &str) -> bool {
    if dump_of(ov, name, md5).is_some() {
        return true;
    }
    let files = known_files();
    let content_group = |n: &str| {
        files
            .iter()
            .find(|f| {
                f.name.eq_ignore_ascii_case(n)
                    && f.matching == MatchKind::Content
                    && !f.group.is_empty()
            })
            .map(|f| f.group.as_str())
    };
    let groups: Vec<&str> = ov
        .dumps
        .iter()
        .filter_map(|(dump, _)| content_group(dump))
        .collect();
    let md5 = md5.trim().to_ascii_lowercase();
    files.iter().any(|f| {
        f.matching == MatchKind::Content
            && groups.contains(&f.group.as_str())
            && (f.name.eq_ignore_ascii_case(name.trim())
                || (!md5.is_empty() && f.has_hash() && f.md5 == md5))
    })
}

/// Whether the target's active dump ([`active_dump`]) satisfies a file of
/// its BIOS group: the core boots without that file.
pub fn satisfies(target: &FirmwareTarget, name: &str, md5: &str) -> bool {
    match &target.bios_override {
        Some(ov) => active_dump(target).is_some() && in_group(ov, name, md5),
        None => false,
    }
}

/// Sets the option to `value` when it is absent or `disabled`, keeping
/// every other line of the file. `Ok(false)`: left as it was.
fn set_option(ov: &BiosOverride, value: &str) -> Result<bool, String> {
    let file = &ov.options_file;
    let failed = |e: std::io::Error| format!("Could not set {} in {}: {e}", ov.key, file.display());
    let raw = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(failed(e)),
    };
    if let Some(current) = retroarch::parse_flat_cfg(&raw).get(&ov.key) {
        if !current.trim().eq_ignore_ascii_case(DISABLED) {
            return Ok(false);
        }
    }
    let desired: writers::Desired = vec![(ov.key.clone(), value.to_string())];
    let (text, changed) = writers::flat_cfg(&raw, &desired, &[]);
    if !changed {
        return Ok(false);
    }
    if let Some(parent) = file.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
    }
    std::fs::write(file, text).map_err(failed)?;
    Ok(true)
}

/// The region-free pass of [`super::install_platform_firmware_from`], after
/// routing and the stand-ins. For each target with an override whose
/// region names are all still empty ([`region_slot_filled`]):
///
/// - the dumps it wants ([`wanted_dumps`]) are tried in order, `ps1_rom.bin`
///   first: one already in the folder is used as it is; else each source
///   record that is the dump (by name or known MD5) is downloaded, checked
///   ([`verify_download`]) and written raw under the dump's name, never
///   over an existing file, until one is in place;
/// - the option is then set to that dump's value, only when it is absent
///   or `disabled`;
/// - a written dump is recorded in the manifest under its source file.
pub(crate) async fn install_region_free<S: FirmwareSource>(
    source: &S,
    records: &[FirmwareRecord],
    targets: &[FirmwareTarget],
    installs: &mut Vec<(PathBuf, String, Vec<PathBuf>)>,
    warnings: &mut Vec<String>,
) {
    for target in targets {
        let Some(ov) = &target.bios_override else {
            continue;
        };
        let mut chosen: Option<String> = None;
        'dumps: for (dump, value) in wanted_dumps(target) {
            if target.path.join(dump).is_file() {
                chosen = Some(value.clone());
                break;
            }
            for record in records
                .iter()
                .filter(|r| is_dump(dump, &r.file_name, &r.md5_hash))
            {
                let data = match source.bytes(record).await {
                    Ok(data) => data,
                    Err(e) => {
                        warnings.push(format!(
                            "Failed to download firmware {}: {e}",
                            record.file_name
                        ));
                        continue;
                    }
                };
                if let Err(warning) = verify_download(record, &data) {
                    warnings.push(warning);
                    continue;
                }
                if let Err(e) = std::fs::create_dir_all(&target.path) {
                    warnings.push(format!(
                        "Could not create firmware directory {}: {e}",
                        target.path.display()
                    ));
                    break 'dumps;
                }
                match write::write_new_file(dump, &data, &target.path) {
                    Ok(placed) => {
                        if let Some(written) = placed {
                            installs.push((
                                target.path.clone(),
                                record.file_name.clone(),
                                vec![written],
                            ));
                        }
                        chosen = Some(value.clone());
                        break 'dumps;
                    }
                    Err(msg) => warnings.push(msg),
                }
            }
        }
        if let Some(value) = chosen {
            if let Err(warning) = set_option(ov, &value) {
                warnings.push(warning);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firmware::local::expected_set;
    use crate::firmware::manifest::{
        firmware_available, firmware_installed, FirmwareManifest, MANIFEST_FILE,
    };
    use crate::firmware::{install_platform_firmware_from, known, FirmwareOptions};
    use md5::{Digest, Md5};

    struct MemorySource {
        files: Vec<(FirmwareRecord, Vec<u8>)>,
    }

    impl FirmwareSource for MemorySource {
        async fn records(&self) -> Result<Vec<FirmwareRecord>, String> {
            Ok(self.files.iter().map(|(r, _)| r.clone()).collect())
        }

        async fn bytes(&self, record: &FirmwareRecord) -> Result<Vec<u8>, String> {
            self.files
                .iter()
                .find(|(r, _)| r.id == record.id)
                .map(|(_, d)| d.clone())
                .ok_or_else(|| "no such file".to_string())
        }
    }

    fn fake_bytes(name: &str) -> Vec<u8> {
        format!("FAKE-BIOS-{name}-not-real").into_bytes()
    }

    /// A server record with fake bytes: a dump by its name only.
    fn fake(id: i64, name: &str) -> (FirmwareRecord, Vec<u8>) {
        let data = fake_bytes(name);
        let md5 = Md5::digest(&data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let record = FirmwareRecord {
            id,
            file_name: name.into(),
            file_size_bytes: data.len() as u64,
            md5_hash: md5,
            missing_from_fs: false,
        };
        (record, data)
    }

    fn server(names: &[&str]) -> MemorySource {
        MemorySource {
            files: names
                .iter()
                .enumerate()
                .map(|(i, n)| fake(i as i64 + 1, n))
                .collect(),
        }
    }

    struct Setup {
        _dir: tempfile::TempDir,
        system: PathBuf,
        opt: PathBuf,
        manifest: PathBuf,
        target: FirmwareTarget,
    }

    /// RetroArch's system folder for Beetle PSX HW, with its options file
    /// at `config/Beetle PSX HW/Beetle PSX HW.opt`.
    fn beetle_hw() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("system");
        let opt = options_file(None, dir.path(), "Beetle PSX HW");
        let option = core_bios_option("mednafen_psx_hw").unwrap();
        let target = FirmwareTarget {
            path: system.clone(),
            keywords: Some(vec![
                "scph5500.bin".into(),
                "scph5501.bin".into(),
                "scph5502.bin".into(),
            ]),
            bios_override: Some(BiosOverride::for_core(option, opt.clone())),
        };
        Setup {
            manifest: dir.path().join(MANIFEST_FILE),
            _dir: dir,
            system,
            opt,
            target,
        }
    }

    async fn install(s: &Setup, source: &MemorySource) -> Vec<String> {
        install_platform_firmware_from(
            source,
            std::slice::from_ref(&s.target),
            FirmwareOptions::default(),
            Some(&s.manifest),
        )
        .await
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn the_option_data_names_both_beetle_cores() {
        assert_eq!(
            core_bios_option("mednafen_psx_hw").unwrap().key,
            "beetle_psx_hw_override_bios"
        );
        assert_eq!(
            core_bios_option("mednafen_psx").unwrap().key,
            "beetle_psx_override_bios"
        );
        assert!(core_bios_option("swanstation").is_none());
        assert!(core_bios_option("pcsx_rearmed").is_none());
        // GRID's known list carries both dumps in the PS1 content group.
        for (dump, _) in BEETLE_DUMPS {
            let f = known_files()
                .iter()
                .find(|f| f.slug == "psx" && f.name == *dump)
                .unwrap();
            assert_eq!(f.group, "psx-bios");
            assert_eq!(f.matching, MatchKind::Content);
            assert!(f.has_hash());
        }
    }

    #[test]
    fn a_dump_is_known_by_its_name_or_its_md5() {
        let s = beetle_hw();
        let md5 = known_md5("ps1_rom.bin").unwrap();
        assert_eq!(
            dump_name(&s.target, "PS1_ROM.BIN", ""),
            Some("ps1_rom.bin".into())
        );
        assert_eq!(
            dump_name(&s.target, "my-bios.bin", md5),
            Some("ps1_rom.bin".into())
        );
        assert_eq!(dump_name(&s.target, "my-bios.bin", ""), None);
        assert_eq!(dump_name(&s.target, "scph5501.bin", ""), None);
    }

    #[tokio::test]
    async fn only_ps1_rom_on_the_server_installs_it_and_sets_the_option() {
        let s = beetle_hw();
        let source = server(&["ps1_rom.bin"]);
        let records = source.records().await.unwrap();
        let targets = std::slice::from_ref(&s.target);
        let empty = FirmwareManifest::load(&s.manifest);
        assert!(firmware_available(&records, targets, &empty));
        assert!(!firmware_installed(&records, targets, &empty));

        let warnings = install(&s, &source).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(files_in(&s.system), vec!["ps1_rom.bin"]);
        assert_eq!(
            std::fs::read(s.system.join("ps1_rom.bin")).unwrap(),
            fake_bytes("ps1_rom.bin")
        );
        assert_eq!(
            std::fs::read_to_string(&s.opt).unwrap(),
            "beetle_psx_hw_override_bios = \"ps1_rom\"\n"
        );

        let manifest = FirmwareManifest::load(&s.manifest);
        assert!(manifest.installed(&s.system, "ps1_rom.bin"));
        assert!(firmware_installed(&records, targets, &manifest));
        assert!(firmware_available(&records, targets, &manifest));
    }

    #[tokio::test]
    async fn the_expected_set_is_satisfied_by_the_override() {
        let s = beetle_hw();
        let targets = std::slice::from_ref(&s.target);
        let known = known::files_for(known_files(), "psx", None);
        let source = server(&["ps1_rom.bin"]);
        let records = source.records().await.unwrap();

        let before = expected_set(&known, &records, targets, &FirmwareManifest::default());
        assert!(before.files.iter().any(|f| f.required), "{before:?}");
        assert!(before.files.iter().all(|f| !f.installed), "{before:?}");
        // The dump is a way to satisfy the core while no region file is in.
        assert!(before.files.iter().any(|f| f.name == "ps1_rom.bin"));

        install(&s, &source).await;
        let manifest = FirmwareManifest::load(&s.manifest);
        let after = expected_set(&known, &records, targets, &manifest);
        assert!(!after.files.iter().any(|f| f.required), "{after:?}");
        let installed: Vec<&str> = after
            .files
            .iter()
            .filter(|f| f.installed)
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(installed, vec!["ps1_rom.bin"]);
        // The region names are still listed, not installed.
        assert!(after
            .files
            .iter()
            .any(|f| f.name == "scph5501.bin" && !f.installed));

        // The option without the file: not satisfied.
        std::fs::remove_file(s.system.join("ps1_rom.bin")).unwrap();
        let gone = expected_set(&known, &records, targets, &manifest);
        assert!(gone.files.iter().any(|f| f.required), "{gone:?}");
        assert!(!firmware_installed(&records, targets, &manifest));
    }

    #[tokio::test]
    async fn ps1_rom_wins_over_psxonpsp() {
        let s = beetle_hw();
        let source = server(&["psxonpsp660.bin", "ps1_rom.bin"]);
        let warnings = install(&s, &source).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(files_in(&s.system), vec!["ps1_rom.bin"]);
        assert_eq!(
            std::fs::read_to_string(&s.opt).unwrap(),
            "beetle_psx_hw_override_bios = \"ps1_rom\"\n"
        );
        let records = source.records().await.unwrap();
        let manifest = FirmwareManifest::load(&s.manifest);
        assert!(firmware_installed(
            &records,
            std::slice::from_ref(&s.target),
            &manifest
        ));
    }

    #[tokio::test]
    async fn psxonpsp_alone_sets_its_own_value() {
        let s = beetle_hw();
        install(&s, &server(&["psxonpsp660.bin"])).await;
        assert_eq!(files_in(&s.system), vec!["psxonpsp660.bin"]);
        assert_eq!(
            std::fs::read_to_string(&s.opt).unwrap(),
            "beetle_psx_hw_override_bios = \"psxonpsp\"\n"
        );
    }

    #[tokio::test]
    async fn an_existing_opt_keeps_its_other_lines() {
        let s = beetle_hw();
        std::fs::create_dir_all(s.opt.parent().unwrap()).unwrap();
        std::fs::write(
            &s.opt,
            "beetle_psx_hw_renderer = \"hardware\"\nbeetle_psx_hw_override_bios = \"disabled\"\nbeetle_psx_hw_cd_fastload = \"4x\"\n",
        )
        .unwrap();
        install(&s, &server(&["ps1_rom.bin"])).await;
        assert_eq!(
            std::fs::read_to_string(&s.opt).unwrap(),
            "beetle_psx_hw_renderer = \"hardware\"\nbeetle_psx_hw_override_bios = \"ps1_rom\"\nbeetle_psx_hw_cd_fastload = \"4x\"\n"
        );
    }

    #[tokio::test]
    async fn an_option_the_user_chose_is_never_changed() {
        let s = beetle_hw();
        std::fs::create_dir_all(s.opt.parent().unwrap()).unwrap();
        let text =
            "beetle_psx_hw_renderer = \"software\"\nbeetle_psx_hw_override_bios = \"psxonpsp\"\n";
        std::fs::write(&s.opt, text).unwrap();
        install(&s, &server(&["ps1_rom.bin"])).await;
        assert_eq!(std::fs::read_to_string(&s.opt).unwrap(), text);
        // The option names psxonpsp660.bin, which the server lacks: the
        // other dump would not be booted, so it is not put in place.
        assert_eq!(files_in(&s.system), Vec::<String>::new());

        // The dump it names is installed when the server has it.
        install(&s, &server(&["ps1_rom.bin", "psxonpsp660.bin"])).await;
        assert_eq!(std::fs::read_to_string(&s.opt).unwrap(), text);
        assert_eq!(files_in(&s.system), vec!["psxonpsp660.bin"]);
    }

    #[tokio::test]
    async fn a_region_file_leaves_the_option_alone() {
        let s = beetle_hw();
        std::fs::create_dir_all(&s.system).unwrap();
        std::fs::write(s.system.join("scph5501.bin"), b"USER-OWN-FAKE-BIOS").unwrap();
        let source = server(&["ps1_rom.bin"]);
        let warnings = install(&s, &source).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!s.opt.exists());
        assert_eq!(files_in(&s.system), vec!["scph5501.bin"]);

        // A region file routed by name in the same pass also wins.
        let s = beetle_hw();
        install(&s, &server(&["scph5502.bin", "ps1_rom.bin"])).await;
        assert!(!s.opt.exists());
        assert_eq!(files_in(&s.system), vec!["scph5502.bin"]);
    }

    #[tokio::test]
    async fn a_plain_target_never_gets_the_override() {
        // DuckStation: a plain BIOS folder takes every file by name.
        let dir = tempfile::tempdir().unwrap();
        let bios = dir.path().join("bios");
        let target = FirmwareTarget {
            path: bios.clone(),
            keywords: None,
            bios_override: None,
        };
        install_platform_firmware_from(
            &server(&["ps1_rom.bin"]),
            std::slice::from_ref(&target),
            FirmwareOptions::default(),
            None,
        )
        .await;
        assert_eq!(files_in(&bios), vec!["ps1_rom.bin"]);
        assert_eq!(files_in(dir.path()), vec!["bios"]);
    }

    #[tokio::test]
    async fn global_core_options_write_the_global_file() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("retroarch.cfg");
        std::fs::write(
            &cfg,
            "global_core_options = \"true\"\nvideo_driver = \"gl\"\n",
        )
        .unwrap();
        let file = options_file(Some(&cfg), Path::new("/usr/bin"), "Beetle PSX HW");
        assert_eq!(file, dir.path().join("retroarch-core-options.cfg"));
        std::fs::write(&file, "mupen64plus-cpucore = \"pure_interpreter\"\n").unwrap();

        let mut s = beetle_hw();
        s.target.bios_override = Some(BiosOverride::for_core(
            core_bios_option("mednafen_psx_hw").unwrap(),
            file.clone(),
        ));
        install(&s, &server(&["ps1_rom.bin"])).await;
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "mupen64plus-cpucore = \"pure_interpreter\"\nbeetle_psx_hw_override_bios = \"ps1_rom\"\n"
        );
        assert!(!s.opt.exists());
    }

    #[test]
    fn the_options_file_follows_retroarch_cfg() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("retroarch.cfg");
        // Per-core, RetroArch's default menu config folder.
        std::fs::write(&cfg, "global_core_options = \"false\"\n").unwrap();
        assert_eq!(
            options_file(Some(&cfg), Path::new("/emu"), "Beetle PSX"),
            dir.path().join("config/Beetle PSX/Beetle PSX.opt")
        );
        // A menu config folder of the user's.
        // Absolute on every system (`/cfgs` is not absolute on Windows).
        let cfgs = dir.path().join("cfgs");
        std::fs::write(
            &cfg,
            format!("rgui_config_directory = \"{}\"\n", cfgs.display()),
        )
        .unwrap();
        assert_eq!(
            options_file(Some(&cfg), Path::new("/emu"), "Beetle PSX"),
            cfgs.join("Beetle PSX").join("Beetle PSX.opt")
        );
        std::fs::write(&cfg, "rgui_config_directory = \":\\config\"\n").unwrap();
        assert_eq!(
            options_file(Some(&cfg), Path::new("/emu"), "Beetle PSX"),
            PathBuf::from("/emu/config/Beetle PSX/Beetle PSX.opt")
        );
        // Global, at a path of the user's.
        let all = dir.path().join("opts").join("all.cfg");
        std::fs::write(
            &cfg,
            format!(
                "global_core_options = \"true\"\ncore_options_path = \"{}\"\n",
                all.display()
            ),
        )
        .unwrap();
        assert_eq!(
            options_file(Some(&cfg), Path::new("/emu"), "Beetle PSX"),
            all
        );
        // No retroarch.cfg: beside the emulator, as the core config pass.
        assert_eq!(
            options_file(None, Path::new("/emu"), "Beetle PSX HW"),
            PathBuf::from("/emu/config/Beetle PSX HW/Beetle PSX HW.opt")
        );
    }
}

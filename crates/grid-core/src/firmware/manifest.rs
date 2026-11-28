//! Which server firmware files are installed where, so the Emulators list
//! can say "Installed" instead of offering Install again (user ruling
//! 2026-10-30: going straight back to "Install firmware" read as a failed
//! install).
//!
//! A server file name alone cannot answer that: a `.zip`, `.7z` or `.rar` is
//! extracted, so the name never exists on disk. Each install therefore
//! records, per target directory and server file name, the files it put in
//! place (written, or already there and left alone). A file counts as
//! installed while every recorded file still exists, or, with no record,
//! when the file itself sits in the target directory (a raw or kept-archive
//! write, including one from a release before this manifest existed).
//!
//! The manifest lives beside the config file and holds local paths only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::known::known_files;
use super::{region_free, resolve_targets, stand_in_targets, write, FirmwareTarget};
use crate::romm::FirmwareRecord;

/// The manifest's file name, in the directory that holds the config file.
pub const MANIFEST_FILE: &str = "firmware-installed.json";

/// Serializes load-modify-save across concurrent passes (one per emulator
/// directory can run at once).
static MANIFEST_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct FirmwareManifest {
    /// Target directory -> server file name -> the files that install placed.
    #[serde(default)]
    targets: BTreeMap<String, BTreeMap<String, Vec<PathBuf>>>,
}

fn key(target: &Path) -> String {
    target.to_string_lossy().into_owned()
}

impl FirmwareManifest {
    /// The manifest at `path`; empty when it is missing or unreadable (the
    /// on-disk fallback in [`Self::installed`] still applies).
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    fn record(&mut self, target: &Path, file_name: &str, placed: Vec<PathBuf>) {
        self.targets
            .entry(key(target))
            .or_default()
            .insert(file_name.to_string(), placed);
    }

    fn recorded(&self, target: &Path, file_name: &str) -> Option<&Vec<PathBuf>> {
        self.targets
            .get(&key(target))
            .and_then(|files| files.get(file_name))
    }

    /// Whether `file_name` from the server is installed in `target`. An
    /// empty record means an install looked and had nothing to put there,
    /// so nothing is missing.
    pub fn installed(&self, target: &Path, file_name: &str) -> bool {
        if let Some(paths) = self.recorded(target, file_name) {
            if paths.iter().all(|p| p.exists()) {
                return true;
            }
        }
        write::is_plain_file_name(file_name) && target.join(file_name).is_file()
    }
}

/// Adds one pass's placed files to the manifest at `path`. A save failure
/// is logged, not returned: the firmware itself is installed, and the list
/// only decides what Settings › Systems says about it.
pub(crate) fn record_installs(path: &Path, installs: Vec<(PathBuf, String, Vec<PathBuf>)>) {
    if installs.is_empty() {
        return;
    }
    let _lock = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut manifest = FirmwareManifest::load(path);
    for (target, file_name, placed) in installs {
        manifest.record(&target, &file_name, placed);
    }
    if let Err(e) = manifest.save(path) {
        tracing::warn!("firmware: could not save {}: {e}", path.display());
    }
}

/// Whether every server firmware file that routes to one of `targets` is
/// installed there. A zip whose name routes nowhere is routed by its members
/// at install time (`install_platform_firmware_recorded`), so until an
/// install has looked inside it, it counts as not installed. `false` when
/// nothing routes anywhere: then Install has nothing to put in place, and
/// "Installed" would claim otherwise. A BIOS a keyword target does not name
/// but stands in for a name it does ([`stand_in_targets`]) is installed
/// there once a file of that name is.
///
/// A target whose core boots a region-free dump ([`region_free`]) counts
/// every file of the dump's BIOS group as installed while the core option
/// names a dump that is in place ([`region_free::satisfies`]).
pub fn firmware_installed(
    records: &[FirmwareRecord],
    targets: &[FirmwareTarget],
    manifest: &FirmwareManifest,
) -> bool {
    installed_check(records, targets, manifest, true)
}

/// [`firmware_installed`] without the region-free override: each file on
/// its own (the expected set's per-file answer).
pub(crate) fn firmware_installed_as_named(
    records: &[FirmwareRecord],
    targets: &[FirmwareTarget],
    manifest: &FirmwareManifest,
) -> bool {
    installed_check(records, targets, manifest, false)
}

fn installed_check(
    records: &[FirmwareRecord],
    targets: &[FirmwareTarget],
    manifest: &FirmwareManifest,
    overrides: bool,
) -> bool {
    let mut any = false;
    for record in records {
        let name = &record.file_name;
        if name.is_empty() {
            continue;
        }
        let satisfied = |index: usize| {
            overrides && region_free::satisfies(&targets[index], name, &record.md5_hash)
        };
        let applicable = resolve_targets(name, targets);
        let stand_ins = stand_in_targets(name, &record.md5_hash, targets, known_files());
        if !applicable.is_empty() || !stand_ins.is_empty() {
            for target in applicable {
                any = true;
                let index = targets
                    .iter()
                    .position(|t| std::ptr::eq(t, target))
                    .unwrap_or_default();
                if !satisfied(index) && !manifest.installed(&target.path, name) {
                    return false;
                }
            }
            // A BIOS the core does not name stands in for one it does: in
            // place once a file of that name is there, whichever server file
            // (or the user) put it there.
            for (index, stand_in) in stand_ins {
                any = true;
                if !satisfied(index) && !targets[index].path.join(&stand_in.name).is_file() {
                    return false;
                }
            }
            continue;
        }
        // A region-free dump (or any file of its group) that routes nowhere
        // by name: in place while the core boots the dump.
        if (0..targets.len()).any(satisfied) {
            any = true;
            continue;
        }
        let keyword_targets: Vec<&FirmwareTarget> =
            targets.iter().filter(|t| t.keywords.is_some()).collect();
        if !name.to_lowercase().ends_with(".zip") || keyword_targets.is_empty() {
            continue;
        }
        let records: Vec<Option<&Vec<PathBuf>>> = keyword_targets
            .iter()
            .map(|t| manifest.recorded(&t.path, name))
            .collect();
        if records.iter().all(Option::is_none) {
            // Not looked inside yet.
            return false;
        }
        for paths in records.into_iter().flatten() {
            if !paths.is_empty() {
                any = true;
                if !paths.iter().all(|p| p.exists()) {
                    return false;
                }
            }
        }
    }
    any
}

/// Whether any server firmware file can land in one of `targets`: a file
/// whose name routes there, or a zip whose name routes nowhere but that no
/// install has looked inside yet (it may hold what a target asks for) or
/// that an install found something in, or a region-free dump the core can
/// be pointed at ([`region_free::accepts`]). `false` means Install would
/// place nothing for this emulator, so Settings › Systems says
/// "Unavailable".
pub fn firmware_available(
    records: &[FirmwareRecord],
    targets: &[FirmwareTarget],
    manifest: &FirmwareManifest,
) -> bool {
    let keyword_targets: Vec<&FirmwareTarget> =
        targets.iter().filter(|t| t.keywords.is_some()).collect();
    records.iter().any(|record| {
        let name = &record.file_name;
        if name.is_empty() {
            return false;
        }
        if !resolve_targets(name, targets).is_empty()
            || !stand_in_targets(name, &record.md5_hash, targets, known_files()).is_empty()
            || targets.iter().any(|t| {
                region_free::accepts(t, name, &record.md5_hash).is_some()
                    || region_free::satisfies(t, name, &record.md5_hash)
            })
        {
            return true;
        }
        if !name.to_lowercase().ends_with(".zip") || keyword_targets.is_empty() {
            return false;
        }
        let recorded: Vec<&Vec<PathBuf>> = keyword_targets
            .iter()
            .filter_map(|t| manifest.recorded(&t.path, name))
            .collect();
        recorded.is_empty() || recorded.iter().any(|paths| !paths.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: i64, name: &str) -> FirmwareRecord {
        FirmwareRecord {
            id,
            file_name: name.to_string(),
            ..Default::default()
        }
    }

    fn plain(path: &Path) -> FirmwareTarget {
        FirmwareTarget {
            path: path.to_path_buf(),
            keywords: None,
            bios_override: None,
        }
    }

    #[test]
    fn a_raw_file_in_the_target_counts_without_a_record() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("scph5501.bin"), b"x").unwrap();
        let manifest = FirmwareManifest::default();
        assert!(firmware_installed(
            &[record(1, "scph5501.bin")],
            &[plain(dir.path())],
            &manifest
        ));
    }

    #[test]
    fn an_extracted_archive_counts_while_its_recorded_files_exist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MANIFEST_FILE);
        let target = dir.path().join("bios");
        std::fs::create_dir_all(&target).unwrap();
        let member = target.join("IPL.bin");
        std::fs::write(&member, b"x").unwrap();
        record_installs(
            &path,
            vec![(target.clone(), "gc.zip".into(), vec![member.clone()])],
        );

        let records = [record(1, "gc.zip")];
        let targets = [plain(&target)];
        assert!(firmware_installed(
            &records,
            &targets,
            &FirmwareManifest::load(&path)
        ));

        std::fs::remove_file(&member).unwrap();
        assert!(!firmware_installed(
            &records,
            &targets,
            &FirmwareManifest::load(&path)
        ));
    }

    #[test]
    fn one_missing_file_means_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.bin"), b"x").unwrap();
        let records = [record(1, "a.bin"), record(2, "b.bin")];
        assert!(!firmware_installed(
            &records,
            &[plain(dir.path())],
            &FirmwareManifest::default()
        ));
    }

    #[test]
    fn nothing_routable_is_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let keyword = FirmwareTarget {
            path: dir.path().to_path_buf(),
            keywords: Some(vec!["dc_".into()]),
            bios_override: None,
        };
        assert!(!firmware_installed(
            &[record(1, "scph5501.bin")],
            &[keyword],
            &FirmwareManifest::default()
        ));
        assert!(!firmware_installed(
            &[],
            &[plain(dir.path())],
            &FirmwareManifest::default()
        ));
    }

    #[test]
    fn a_zip_routed_by_its_members_counts_once_installed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MANIFEST_FILE);
        let cemu = dir.path().join("cemu");
        std::fs::create_dir_all(&cemu).unwrap();
        let targets = [FirmwareTarget {
            path: cemu.clone(),
            keywords: Some(vec!["keys.txt".into()]),
            bios_override: None,
        }];
        let records = [record(40, "wiiu.zip")];
        // Before any install has looked inside: not installed.
        assert!(!firmware_installed(
            &records,
            &targets,
            &FirmwareManifest::load(&path)
        ));

        let keys = cemu.join("keys.txt");
        std::fs::write(&keys, b"k").unwrap();
        record_installs(
            &path,
            vec![(cemu.clone(), "wiiu.zip".into(), vec![keys.clone()])],
        );
        assert!(firmware_installed(
            &records,
            &targets,
            &FirmwareManifest::load(&path)
        ));

        std::fs::remove_file(&keys).unwrap();
        assert!(!firmware_installed(
            &records,
            &targets,
            &FirmwareManifest::load(&path)
        ));
    }

    #[test]
    fn firmware_is_available_when_a_file_routes_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let bios = FirmwareTarget {
            path: dir.path().to_path_buf(),
            keywords: Some(vec!["scph".into()]),
            bios_override: None,
        };
        let manifest = FirmwareManifest::default();
        assert!(firmware_available(
            &[record(1, "scph5501.bin")],
            std::slice::from_ref(&bios),
            &manifest
        ));
        assert!(!firmware_available(
            &[record(1, "gba_bios.bin")],
            &[bios],
            &manifest
        ));
    }

    #[test]
    fn an_unopened_zip_is_available_until_an_install_finds_nothing_in_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MANIFEST_FILE);
        let target = dir.path().join("system");
        let targets = [FirmwareTarget {
            path: target.clone(),
            keywords: Some(vec!["gba_bios.bin".into()]),
            bios_override: None,
        }];
        let records = [record(1, "gba.zip")];
        assert!(firmware_available(
            &records,
            &targets,
            &FirmwareManifest::load(&path)
        ));

        // An install looked inside and placed nothing.
        record_installs(&path, vec![(target, "gba.zip".into(), Vec::new())]);
        assert!(!firmware_available(
            &records,
            &targets,
            &FirmwareManifest::load(&path)
        ));
    }

    #[test]
    fn an_unreadable_manifest_loads_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MANIFEST_FILE);
        std::fs::write(&path, b"not json").unwrap();
        assert!(FirmwareManifest::load(&path).targets.is_empty());
    }
}

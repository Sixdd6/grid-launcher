//! Server firmware download and install: keyword-based target routing, the
//! zip keep-vs-extract decision, and [`install_platform_firmware`]. Ports
//! `grid_launcher/library/firmware_install.py` lines 1-221
//! (`fetch_platform_firmware`, `download_firmware_bytes`,
//! `resolve_firmware_targets`, `should_keep_zip_archive`,
//! `install_platform_firmware`) — see `docs/porting/03-library-install.md`
//! §18 steps 1-9. The PS3-direct-from-Sony path
//! (firmware_install.py:224-334) is ruled out (design decision D2) and is
//! not ported here.
//!
//! Per-file write dispatch (`.7z`/`.rar`, `.zip`, raw) lives in [`write`].

pub mod known;
pub mod local;
pub mod manifest;
pub mod region_free;
pub mod routing;
pub mod rpcs3;
mod write;

/// Firmware files picked on this computer (Locate files), as a
/// [`FirmwareSource`]: see [`local`].
pub use local::LocalFirmwareSource;

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};

use md5::{Digest, Md5};

use crate::backup::pack::{self, PackFirmware};
use crate::romm::{FirmwareRecord, RommClient};

/// One destination directory a firmware file may be routed to.
///
/// `keywords: None` mirrors a plain `Path` target dir in the Python source
/// (`firmware_install.py:38-56`) — every firmware file for the platform is
/// routed here. `keywords: Some(_)` mirrors a `(path, keywords)` tuple
/// entry — the file is routed here only when one of the keywords appears
/// as a substring of the lower-cased file name. Keywords are expected
/// already lower-cased and trimmed by the caller (Task 14's routing
/// helpers build them that way); this module never re-lowercases or trims
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareTarget {
    pub path: PathBuf,
    pub keywords: Option<Vec<String>>,
    /// A RetroArch core option that points the core at a region-free BIOS
    /// dump in this folder ([`region_free`]); `None` for every other target.
    pub bios_override: Option<region_free::BiosOverride>,
}

/// Options for [`install_platform_firmware`]. `Default` matches
/// `install_platform_firmware`'s Python keyword defaults
/// (firmware_install.py:87-91).
#[derive(Debug, Clone, Copy)]
pub struct FirmwareOptions {
    /// When true (the default), a write is skipped whenever the
    /// destination already exists. This never skips the *download* — only
    /// the write.
    pub skip_existing: bool,
    /// When true, every `.zip` is extracted with member paths preserved
    /// rather than kept as an archive or flattened to a single directory.
    pub extract_zip_with_paths: bool,
}

impl Default for FirmwareOptions {
    fn default() -> Self {
        Self {
            skip_existing: true,
            extract_zip_with_paths: false,
        }
    }
}

/// The TV standard a GameCube IPL dump states in its plain-text header
/// (`"… NTSC Revision 1.2"`, `"… PAL  Revision 1.0"`, `"… MPAL Revision
/// 1.1"`), or `None` when the header names none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IplStandard {
    Ntsc,
    Pal,
}

fn ipl_standard(data: &[u8]) -> Option<IplStandard> {
    let header = String::from_utf8_lossy(&data[..data.len().min(0x100)]);
    // MPAL (Brazil) boots NTSC-U discs, and contains "PAL": test it first.
    if header.contains("NTSC") || header.contains("MPAL") {
        Some(IplStandard::Ntsc)
    } else if header.contains("PAL") {
        Some(IplStandard::Pal)
    } else {
        None
    }
}

/// Whether `IPL.bin` (`data`) belongs in `target`. Dolphin boots a game with
/// the IPL in `User/GC/<region>/`, the region being the game's own (`USA`,
/// `JPN`, or `JAP` on older setups, for NTSC; `EUR` for PAL), so an NTSC
/// IPL goes to the NTSC folders and a PAL one to `EUR`. Any other file, any
/// other folder, or a header naming no standard is always accepted.
fn ipl_fits_target(file_name: &str, data: &[u8], target: &Path) -> bool {
    if !file_name.eq_ignore_ascii_case("ipl.bin") {
        return true;
    }
    let folder = target
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_default();
    !matches!(
        (folder.as_str(), ipl_standard(data)),
        ("USA" | "JPN" | "JAP", Some(IplStandard::Pal)) | ("EUR", Some(IplStandard::Ntsc))
    )
}

/// Returns the subset of `targets` that should receive `file_name`
/// (`resolve_firmware_targets`, firmware_install.py:38-56): a plain target
/// (`keywords: None`) accepts every file; a keyword target accepts the
/// file only when one of its keywords is a substring of the lower-cased
/// file name. Order is preserved and nothing is deduplicated — matching
/// the Python source, which fans a file out to every matching entry,
/// including duplicates.
pub fn resolve_targets<'a>(
    file_name: &str,
    targets: &'a [FirmwareTarget],
) -> Vec<&'a FirmwareTarget> {
    let lower = file_name.to_lowercase();
    targets
        .iter()
        .filter(|target| match &target.keywords {
            None => true,
            Some(keywords) => keywords.iter().any(|kw| lower.contains(kw.as_str())),
        })
        .collect()
}

/// The keyword targets a BIOS the targets do not name can still be
/// installed in, each with the name to install it as
/// ([`known::stand_in_for`]): `(index into targets, stand-in)`. A target
/// whose keywords match `file_name` takes the file by name instead
/// ([`resolve_targets`]), and a plain target takes every file, so neither
/// is listed. `md5` is the file's stated MD5 (`""` when unstated).
///
/// This is how a RetroArch core that lists `scph5500/5501/5502.bin` still
/// gets a PlayStation BIOS when the server holds `scph7003.bin`: any one
/// file of a `match: content` group serves the system.
pub fn stand_in_targets(
    file_name: &str,
    md5: &str,
    targets: &[FirmwareTarget],
    files: &[known::KnownFile],
) -> Vec<(usize, known::StandIn)> {
    let lower = file_name.to_lowercase();
    targets
        .iter()
        .enumerate()
        .filter_map(|(index, target)| {
            let keywords = target.keywords.as_ref()?;
            if keywords.iter().any(|kw| lower.contains(kw.as_str())) {
                return None;
            }
            known::stand_in_for(Some(file_name), md5, keywords, files)
                .filter(|s| write::is_plain_file_name(&s.name))
                .map(|s| (index, s))
        })
        .collect()
}

/// Whether a `.zip` named `file_name` should be written as-is rather than
/// extracted (`should_keep_zip_archive`, firmware_install.py:60-77): true
/// only when it was routed (per `applicable`) through at least one keyword
/// target whose keyword list contains the file name's lower-cased form
/// exactly.
pub fn should_keep_zip(
    file_name: &str,
    targets: &[FirmwareTarget],
    applicable: &[&FirmwareTarget],
) -> bool {
    let lower = file_name.to_lowercase();
    targets.iter().any(|target| {
        let Some(keywords) = &target.keywords else {
            return false;
        };
        if !applicable.contains(&target) {
            return false;
        }
        let substring_match = keywords.iter().any(|kw| lower.contains(kw.as_str()));
        let exact_match = keywords.iter().any(|kw| kw.as_str() == lower);
        substring_match && exact_match
    })
}

/// Checks downloaded firmware bytes against what the server states for the
/// file: its size, then its MD5 (as Argosy, RomM's own client, does). A
/// field the server leaves unstated is not checked. `Err` is the warning to
/// report; nothing is written for a file that fails.
pub fn verify_download(record: &FirmwareRecord, data: &[u8]) -> Result<(), String> {
    let name = &record.file_name;
    if record.file_size_bytes > 0 && data.len() as u64 != record.file_size_bytes {
        return Err(format!(
            "Firmware {name} was not installed: the download is {} bytes, the server lists {}",
            data.len(),
            record.file_size_bytes
        ));
    }
    let expected = record.md5_hash.trim().to_ascii_lowercase();
    if !expected.is_empty() {
        let actual: String = Md5::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if actual != expected {
            return Err(format!(
                "Firmware {name} was not installed: its MD5 does not match the server's"
            ));
        }
    }
    Ok(())
}

/// Where a platform's firmware files come from: the RomM server
/// ([`ServerFirmware`]) or a drive's gridpack ([`PackFirmwareSource`]). The
/// install pass ([`install_platform_firmware_from`]) routes, verifies
/// ([`verify_download`]) and writes the files the same way for both.
pub trait FirmwareSource: Sync {
    /// Every firmware file the source has for its platform. `Err` is the
    /// whole warning the install pass reports.
    fn records(&self) -> impl Future<Output = Result<Vec<FirmwareRecord>, String>> + Send;

    /// The bytes of one record that [`records`](Self::records) returned.
    /// `Err` is the reason, without the file name.
    fn bytes(
        &self,
        record: &FirmwareRecord,
    ) -> impl Future<Output = Result<Vec<u8>, String>> + Send;
}

/// A platform's firmware on the RomM server: `GET /api/firmware` and each
/// file's content route.
pub struct ServerFirmware<'a> {
    pub client: &'a RommClient,
    pub platform_id: i64,
}

impl FirmwareSource for ServerFirmware<'_> {
    async fn records(&self) -> Result<Vec<FirmwareRecord>, String> {
        let platform_id = self.platform_id;
        self.client
            .firmware(platform_id)
            .await
            .map_err(|e| format!("Firmware fetch failed for platform {platform_id}: {e}"))
    }

    async fn bytes(&self, record: &FirmwareRecord) -> Result<Vec<u8>, String> {
        self.client
            .firmware_bytes(record.id, &record.file_name)
            .await
            .map_err(|e| e.to_string())
    }
}

/// The largest firmware file read from a drive or picked by Locate files.
/// Real firmware is far smaller (a PS3 update is about 200 MB); the cap
/// keeps a hostile index, or a wrong pick, from making GRID read a huge
/// file into memory.
pub const PACK_FIRMWARE_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// A platform's firmware in a drive's gridpack: the index's
/// [`PackFirmware`] entry for it, read from `<mount>/gridpack/`.
///
/// The entry comes from the drive's `gridpack.json`, which is untrusted:
/// each file's `path` is validated, and resolved, under `<mount>/gridpack/`
/// before a byte is read ([`pack_file_path`]). The record ids are the
/// files' positions in the entry.
pub struct PackFirmwareSource {
    pub mount: PathBuf,
    pub entry: PackFirmware,
}

impl FirmwareSource for PackFirmwareSource {
    async fn records(&self) -> Result<Vec<FirmwareRecord>, String> {
        Ok(self
            .entry
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| FirmwareRecord {
                id: index as i64,
                file_name: file.name.clone(),
                file_size_bytes: file.size,
                md5_hash: file.md5.clone(),
                missing_from_fs: false,
            })
            .collect())
    }

    async fn bytes(&self, record: &FirmwareRecord) -> Result<Vec<u8>, String> {
        let file = usize::try_from(record.id)
            .ok()
            .and_then(|index| self.entry.files.get(index))
            .filter(|file| file.name == record.file_name)
            .ok_or_else(|| "it is not in the drive's index".to_string())?;
        let mount = self.mount.clone();
        let rel = file.path.clone();
        let stated = file.size;
        tokio::task::spawn_blocking(move || read_pack_file(&mount, &rel, stated))
            .await
            .map_err(|e| e.to_string())?
    }
}

/// Reads one firmware file of a gridpack, after [`pack_file_path`] has
/// placed it under `<mount>/gridpack/`. A file whose size differs from the
/// stated one is refused before it is read.
fn read_pack_file(mount: &Path, rel: &str, stated: u64) -> Result<Vec<u8>, String> {
    let path = pack_file_path(mount, rel)?;
    let len = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if len > PACK_FIRMWARE_MAX_BYTES {
        return Err(format!("the file on the drive is too big ({len} bytes)"));
    }
    if stated > 0 && len != stated {
        return Err(format!(
            "the file on the drive is {len} bytes, the drive's index lists {stated}"
        ));
    }
    std::fs::read(&path).map_err(|e| e.to_string())
}

/// `rel` (a path from a drive's `gridpack.json`) as a regular file under
/// `<mount>/gridpack/`, or why it is refused. The path check is
/// [`pack::resolve`]: plain relative components only, a `gridpack` folder
/// that is not a link, and nothing that resolves through a link to outside
/// the pack folder. On top of that the path must name a regular file.
fn pack_file_path(mount: &Path, rel: &str) -> Result<PathBuf, String> {
    let refused = || "its path in the drive's index is not allowed".to_string();
    let path = pack::resolve(mount, rel).map_err(|_| refused())?;
    if !path.is_file() {
        return Err(refused());
    }
    Ok(path)
}

/// Downloads and installs `platform_id`'s server firmware into `targets`
/// (`install_platform_firmware`, firmware_install.py:83-221; steps 1-9 of
/// `docs/porting/03-library-install.md` §18). Firmware files are small, so
/// this performs its file writes synchronously inline rather than via
/// `spawn_blocking` — the only `.await` points are the two `RommClient`
/// calls. Returns the accumulated warning list; an empty vec means every
/// applicable write succeeded (or there was nothing to do).
pub async fn install_platform_firmware(
    client: &RommClient,
    platform_id: i64,
    targets: &[FirmwareTarget],
    opts: FirmwareOptions,
) -> Vec<String> {
    install_platform_firmware_recorded(client, platform_id, targets, opts, None).await
}

/// [`install_platform_firmware`], also recording in the manifest at
/// `manifest` ([`manifest::MANIFEST_FILE`]) which files each server file put
/// in place, so Settings › Systems can tell installed firmware apart.
pub async fn install_platform_firmware_recorded(
    client: &RommClient,
    platform_id: i64,
    targets: &[FirmwareTarget],
    opts: FirmwareOptions,
    manifest: Option<&Path>,
) -> Vec<String> {
    let source = ServerFirmware {
        client,
        platform_id,
    };
    install_platform_firmware_from(&source, targets, opts, manifest).await
}

/// [`install_platform_firmware_recorded`] with the files taken from any
/// [`FirmwareSource`]: the server, or a drive's gridpack. Routing,
/// verification and writes do not depend on the source.
pub async fn install_platform_firmware_from<S: FirmwareSource>(
    source: &S,
    targets: &[FirmwareTarget],
    opts: FirmwareOptions,
    manifest: Option<&Path>,
) -> Vec<String> {
    if targets.is_empty() {
        return Vec::new();
    }

    let records = match source.records().await {
        Ok(records) => records,
        Err(warning) => return vec![warning],
    };
    if records.is_empty() {
        return Vec::new();
    }

    let mut warnings = Vec::new();
    let mut installs: Vec<(PathBuf, String, Vec<PathBuf>)> = Vec::new();
    let mut stand_ins: Vec<StandInCandidate> = Vec::new();

    for (index, record) in records.iter().enumerate() {
        let file_name = record.file_name.clone();
        if file_name.is_empty() {
            continue;
        }

        let applicable = resolve_targets(&file_name, targets);
        let lower = file_name.to_lowercase();
        // A BIOS a keyword target does not name, but that stands in for a
        // name it does: placed after every file routed by name, below.
        let before = stand_ins.len();
        if write::is_plain_file_name(&file_name) {
            for (target, stand_in) in
                stand_in_targets(&file_name, &record.md5_hash, targets, known::known_files())
            {
                stand_ins.push(StandInCandidate {
                    record: index,
                    target,
                    stand_in,
                });
            }
        }
        let stands_in = stand_ins.len() > before;
        // A zip whose own name matches no keyword target may still hold the
        // file one asks for (a `wiiu.zip` holding Cemu's `keys.txt`), so it
        // is downloaded and routed by its members instead.
        let route_inside = applicable.is_empty()
            && !stands_in
            && lower.ends_with(".zip")
            && targets.iter().any(|t| t.keywords.is_some());
        if applicable.is_empty() && stands_in {
            continue;
        }
        if applicable.is_empty() && !route_inside {
            // No target's keywords match, so this file has nowhere to go.
            // Logged, not a warning to the caller: the pass still
            // succeeded. The file name only — never a URL or a header.
            tracing::warn!("firmware: {file_name} matched no target directory");
            continue;
        }

        // SECURITY: the record's file name is server-supplied and is joined
        // onto each routed target directory. Reject anything that is not a
        // single plain path component BEFORE the download, so a hostile
        // record costs no bytes and never reaches a write path.
        if !write::is_plain_file_name(&file_name) {
            let named: Vec<&FirmwareTarget> = if route_inside {
                targets.iter().collect()
            } else {
                applicable.clone()
            };
            for target in named {
                warnings.push(write::invalid_name_warning(&file_name, &target.path));
            }
            continue;
        }

        if route_inside {
            let data = match source.bytes(record).await {
                Ok(data) => data,
                Err(e) => {
                    warnings.push(format!("Failed to download firmware {file_name}: {e}"));
                    continue;
                }
            };
            if let Err(warning) = verify_download(record, &data) {
                warnings.push(warning);
                continue;
            }
            let members = write::zip_member_names(&data);
            let mut any = false;
            for target in targets {
                let Some(keywords) = &target.keywords else {
                    continue;
                };
                let wanted = members.iter().any(|m| {
                    let m = m.to_lowercase();
                    keywords.iter().any(|kw| m.contains(kw.as_str()))
                });
                if !wanted {
                    // Looked inside and found nothing for this target: the
                    // empty record tells the installed check there is
                    // nothing left to put here.
                    installs.push((target.path.clone(), file_name.clone(), Vec::new()));
                    continue;
                }
                any = true;
                if let Err(e) = std::fs::create_dir_all(&target.path) {
                    warnings.push(format!(
                        "Could not create firmware directory {}: {e}",
                        target.path.display()
                    ));
                    continue;
                }
                match write::write_zip_members_matching(
                    &file_name,
                    &data,
                    &target.path,
                    keywords,
                    opts,
                ) {
                    Ok(placed) => installs.push((target.path.clone(), file_name.clone(), placed)),
                    Err(msg) => warnings.push(msg),
                }
            }
            if !any {
                tracing::warn!("firmware: nothing in {file_name} matched a target directory");
            }
            continue;
        }

        let keep_archive = !opts.extract_zip_with_paths
            && lower.ends_with(".zip")
            && should_keep_zip(&file_name, targets, &applicable);

        let data = match source.bytes(record).await {
            Ok(data) => data,
            Err(e) => {
                warnings.push(format!("Failed to download firmware {file_name}: {e}"));
                continue;
            }
        };
        if let Err(warning) = verify_download(record, &data) {
            warnings.push(warning);
            continue;
        }

        for target in &applicable {
            if !ipl_fits_target(&file_name, &data, &target.path) {
                // A GameCube IPL is routed to every region folder by name;
                // its own header says which ones it belongs in. The empty
                // record tells the installed check this folder is done.
                installs.push((target.path.clone(), file_name.clone(), Vec::new()));
                continue;
            }
            if let Err(e) = std::fs::create_dir_all(&target.path) {
                warnings.push(format!(
                    "Could not create firmware directory {}: {e}",
                    target.path.display()
                ));
                continue;
            }
            match write::write_firmware_file(&file_name, &data, &target.path, keep_archive, opts) {
                Ok(placed) => installs.push((target.path.clone(), file_name.clone(), placed)),
                Err(msg) => warnings.push(msg),
            }
        }
    }

    install_stand_ins(
        source,
        &records,
        targets,
        stand_ins,
        &mut installs,
        &mut warnings,
    )
    .await;

    // A core that also boots a region-free dump: only once routing and the
    // stand-ins have left every region name empty.
    region_free::install_region_free(source, &records, targets, &mut installs, &mut warnings).await;

    if let Some(path) = manifest {
        manifest::record_installs(path, installs);
    }

    warnings
}

/// One file that can be installed under a name a keyword target accepts
/// ([`stand_in_targets`]).
struct StandInCandidate {
    /// Index into the source's records.
    record: usize,
    /// Index into the targets.
    target: usize,
    stand_in: known::StandIn,
}

/// The stand-in pass of [`install_platform_firmware_from`], after every file
/// routed by name is in place. Per target and accepted name, at most one
/// file is written, and only when no file (or link) of that name is there
/// yet: an existing file is never overwritten, whatever
/// `FirmwareOptions::skip_existing` says. The candidates for one name are
/// tried in this order: the same dump first (`same_md5`), then the source's
/// order; a candidate that fails to download or verify passes to the next.
/// A written file is recorded in the manifest under the source file it
/// came from.
async fn install_stand_ins<S: FirmwareSource>(
    source: &S,
    records: &[FirmwareRecord],
    targets: &[FirmwareTarget],
    mut candidates: Vec<StandInCandidate>,
    installs: &mut Vec<(PathBuf, String, Vec<PathBuf>)>,
    warnings: &mut Vec<String>,
) {
    // Stable: the source's order stays within one rank.
    candidates.sort_by_key(|c| {
        (
            c.target,
            c.stand_in.name.to_lowercase(),
            !c.stand_in.same_md5,
        )
    });
    let mut done: HashSet<(usize, String)> = HashSet::new();
    // Each record downloads at most once; `None`: it failed (warned once).
    let mut fetched: HashMap<usize, Option<Vec<u8>>> = HashMap::new();
    for c in candidates {
        let slot = (c.target, c.stand_in.name.to_lowercase());
        if done.contains(&slot) {
            continue;
        }
        let target = &targets[c.target];
        if target
            .path
            .join(&c.stand_in.name)
            .symlink_metadata()
            .is_ok()
        {
            done.insert(slot);
            continue;
        }
        let record = &records[c.record];
        if let Entry::Vacant(slot) = fetched.entry(c.record) {
            let data = match source.bytes(record).await {
                Ok(data) => match verify_download(record, &data) {
                    Ok(()) => Some(data),
                    Err(warning) => {
                        warnings.push(warning);
                        None
                    }
                },
                Err(e) => {
                    warnings.push(format!(
                        "Failed to download firmware {}: {e}",
                        record.file_name
                    ));
                    None
                }
            };
            slot.insert(data);
        }
        let Some(Some(data)) = fetched.get(&c.record) else {
            continue;
        };
        if let Err(e) = std::fs::create_dir_all(&target.path) {
            warnings.push(format!(
                "Could not create firmware directory {}: {e}",
                target.path.display()
            ));
            done.insert(slot);
            continue;
        }
        match write::write_new_file(&c.stand_in.name, data, &target.path) {
            Ok(Some(written)) => {
                installs.push((target.path.clone(), record.file_name.clone(), vec![written]));
            }
            Ok(None) => {}
            Err(msg) => warnings.push(msg),
        }
        done.insert(slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::pack::PACK_DIR;

    #[test]
    fn an_ipl_fits_the_region_folders_of_its_tv_standard() {
        let ntsc = b"(C) 1999-2003 Nintendo.  All rights reserved.NTSC Revision 1.2  ";
        let pal = b"(C) 1999-2001 Nintendo.  All rights reserved.PAL  Revision 1.0  ";
        let mpal = b"(C) 1999-2001 Nintendo.  All rights reserved.MPAL Revision 1.1  ";
        let gc = Path::new("/user/GC");
        assert!(ipl_fits_target("IPL.bin", ntsc, &gc.join("USA")));
        assert!(ipl_fits_target("ipl.bin", ntsc, &gc.join("JPN")));
        assert!(ipl_fits_target("IPL.bin", ntsc, &gc.join("JAP")));
        assert!(!ipl_fits_target("IPL.bin", ntsc, &gc.join("EUR")));
        assert!(ipl_fits_target("IPL.bin", pal, &gc.join("EUR")));
        assert!(!ipl_fits_target("IPL.bin", pal, &gc.join("USA")));
        assert!(!ipl_fits_target("IPL.bin", mpal, &gc.join("EUR")));
        // No standard in the header, another file, another folder: placed.
        assert!(ipl_fits_target("IPL.bin", b"garbage", &gc.join("EUR")));
        assert!(ipl_fits_target("scph5501.bin", pal, &gc.join("USA")));
        assert!(ipl_fits_target("IPL.bin", pal, Path::new("/bios")));
    }

    fn stated(size: u64, md5: &str) -> FirmwareRecord {
        FirmwareRecord {
            id: 1,
            file_name: "scph5501.bin".into(),
            file_size_bytes: size,
            md5_hash: md5.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_download_matching_the_server_size_and_md5_passes() {
        let actual: String = Md5::digest(b"BIOS")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(verify_download(&stated(4, &actual), b"BIOS"), Ok(()));
        assert_eq!(
            verify_download(&stated(4, &actual.to_uppercase()), b"BIOS"),
            Ok(())
        );
    }

    #[test]
    fn a_download_of_the_wrong_size_is_rejected() {
        let err = verify_download(&stated(5, ""), b"BIOS").unwrap_err();
        assert!(err.contains("4 bytes") && err.contains("5"), "{err}");
    }

    #[test]
    fn a_download_with_a_different_md5_is_rejected() {
        let err =
            verify_download(&stated(4, "00000000000000000000000000000000"), b"BIOS").unwrap_err();
        assert!(err.contains("MD5"), "{err}");
    }

    // --- pack_file_path: the drive's index is untrusted ---------------------

    #[test]
    fn a_pack_path_must_be_plain_relative_and_inside_gridpack() {
        let drive = tempfile::tempdir().unwrap();
        let fw = drive.path().join(PACK_DIR).join("firmware");
        std::fs::create_dir_all(&fw).unwrap();
        std::fs::write(fw.join("bios.bin"), b"BIOS").unwrap();
        std::fs::write(drive.path().join("outside.bin"), b"NO").unwrap();

        let found = pack_file_path(drive.path(), "firmware/bios.bin").unwrap();
        assert_eq!(std::fs::read(found).unwrap(), b"BIOS");
        let long = "a".repeat(256);
        for rel in [
            "",
            "../outside.bin",
            "firmware/../../outside.bin",
            "/etc/passwd",
            "C:/outside.bin",
            "firmware\\bios.bin",
            "./firmware/bios.bin",
            "firmware",
            long.as_str(),
        ] {
            assert!(pack_file_path(drive.path(), rel).is_err(), "{rel:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_out_of_gridpack_is_refused() {
        let drive = tempfile::tempdir().unwrap();
        let root = drive.path().join(PACK_DIR);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(drive.path().join("outside.bin"), b"NO").unwrap();
        std::os::unix::fs::symlink(drive.path().join("outside.bin"), root.join("link.bin"))
            .unwrap();
        assert!(pack_file_path(drive.path(), "link.bin").is_err());
    }

    #[test]
    fn a_pack_file_of_another_size_than_listed_is_not_read() {
        let drive = tempfile::tempdir().unwrap();
        let root = drive.path().join(PACK_DIR);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("bios.bin"), b"BIOS").unwrap();
        assert_eq!(
            read_pack_file(drive.path(), "bios.bin", 4).unwrap(),
            b"BIOS"
        );
        assert!(read_pack_file(drive.path(), "bios.bin", 5).is_err());
    }

    #[test]
    fn unstated_size_and_md5_are_not_checked() {
        assert_eq!(verify_download(&stated(0, ""), b"BIOS"), Ok(()));
    }

    fn plain(path: &str) -> FirmwareTarget {
        FirmwareTarget {
            path: PathBuf::from(path),
            keywords: None,
            bios_override: None,
        }
    }

    fn routed(path: &str, keywords: &[&str]) -> FirmwareTarget {
        FirmwareTarget {
            path: PathBuf::from(path),
            keywords: Some(keywords.iter().map(|s| s.to_string()).collect()),
            bios_override: None,
        }
    }

    // --- resolve_targets (FirmwareRoutingTests) ----------------------------

    #[test]
    fn resolve_plain_path_accepts_all() {
        let targets = [plain("/bios")];
        let result = resolve_targets("anything.bin", &targets);
        assert_eq!(result, vec![&targets[0]]);
    }

    #[test]
    fn resolve_tuple_match_hit() {
        let targets = [routed("/gc/usa", &["ntsc"])];
        let result = resolve_targets("gc_ntsc.zip", &targets);
        assert_eq!(result, vec![&targets[0]]);
    }

    #[test]
    fn resolve_tuple_match_miss() {
        let targets = [routed("/gc/usa", &["pal"])];
        let result = resolve_targets("gc_ntsc.zip", &targets);
        assert!(result.is_empty());
    }

    #[test]
    fn resolve_all_matches_win() {
        let targets = [
            routed("/gc/jap", &["ntsc_j", "jap"]),
            routed("/gc/usa", &["ntsc"]),
        ];
        let result = resolve_targets("gc_ntsc_j.zip", &targets);
        assert_eq!(result, vec![&targets[0], &targets[1]]);
    }

    #[test]
    fn resolve_ntsc_goes_to_jap_and_usa() {
        let targets = [
            routed("Sys/GC/JAP", &["ntsc"]),
            routed("Sys/GC/USA", &["ntsc"]),
        ];
        let result = resolve_targets("gc-ntsc.zip", &targets);
        assert_eq!(result, vec![&targets[0], &targets[1]]);
    }

    #[test]
    fn resolve_case_insensitive() {
        let targets = [routed("/gc/usa", &["ntsc"])];
        let result = resolve_targets("GC_NTSC.ZIP", &targets);
        assert_eq!(result, vec![&targets[0]]);
    }

    #[test]
    fn resolve_no_routed_match_returns_empty() {
        let targets = [
            routed("/gc/jap", &["ntsc_j", "jap"]),
            routed("/gc/usa", &["ntsc", "usa"]),
        ];
        let result = resolve_targets("gc_unknown.zip", &targets);
        assert!(result.is_empty());
    }

    #[test]
    fn resolve_mixed_plain_and_routed() {
        let targets = [plain("/shared"), routed("/gc/usa", &["ntsc"])];
        let hit = resolve_targets("gc_ntsc.zip", &targets);
        let miss = resolve_targets("gc_pal.zip", &targets);
        assert_eq!(hit, vec![&targets[0], &targets[1]]);
        assert_eq!(miss, vec![&targets[0]]);
    }

    // --- should_keep_zip -----------------------------------------------------

    #[test]
    fn keep_zip_when_routed_through_exact_keyword() {
        let targets = [routed("/naomi", &["naomi.zip"])];
        let applicable = resolve_targets("naomi.zip", &targets);
        assert!(should_keep_zip("naomi.zip", &targets, &applicable));
    }

    #[test]
    fn extract_zip_when_target_is_plain() {
        let targets = [plain("/naomi")];
        let applicable = resolve_targets("naomi.zip", &targets);
        assert!(!should_keep_zip("naomi.zip", &targets, &applicable));
    }

    #[test]
    fn extract_zip_when_keyword_is_substring_only() {
        let targets = [routed("/naomi", &["naomi"])];
        let applicable = resolve_targets("naomi.zip", &targets);
        assert!(!should_keep_zip("naomi.zip", &targets, &applicable));
    }

    // --- stand-ins: a valid BIOS the core does not name ---------------------

    /// Firmware files held in memory, for the install pass.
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

    fn md5_hex(data: &[u8]) -> String {
        Md5::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// A server record for `name` with fake bytes: the size and MD5 are the
    /// fake bytes', so the file is a group member by its name only.
    fn fake_bios(id: i64, name: &str) -> (FirmwareRecord, Vec<u8>) {
        let data = format!("FAKE-BIOS-{name}-not-real").into_bytes();
        let record = FirmwareRecord {
            id,
            file_name: name.into(),
            file_size_bytes: data.len() as u64,
            md5_hash: md5_hex(&data),
            missing_from_fs: false,
        };
        (record, data)
    }

    /// The user's RomM: four PS1 BIOS files no Beetle PSX core names.
    fn psx_server() -> MemorySource {
        MemorySource {
            files: vec![
                fake_bios(1, "scph7001.bin"),
                fake_bios(2, "scph7002.bin"),
                fake_bios(3, "scph7003.bin"),
                fake_bios(4, "scph7502.bin"),
            ],
        }
    }

    /// RetroArch's system folder for `mednafen_psx_hw`.
    fn beetle_target(dir: &Path) -> FirmwareTarget {
        FirmwareTarget {
            path: dir.to_path_buf(),
            keywords: Some(vec![
                "scph5500.bin".into(),
                "scph5501.bin".into(),
                "scph5502.bin".into(),
            ]),
            bios_override: None,
        }
    }

    fn fake_bytes(name: &str) -> Vec<u8> {
        format!("FAKE-BIOS-{name}-not-real").into_bytes()
    }

    #[test]
    fn stand_in_targets_skip_plain_and_name_matched_targets() {
        let files = known::known_files();
        let targets = [
            plain("/duckstation"),
            beetle_target(Path::new("/system")),
            routed("/other", &["scph7001.bin"]),
        ];
        let found = stand_in_targets("scph7001.bin", "", &targets, files);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, 1);
        assert_eq!(found[0].1.name, "scph5501.bin");
        // The Beetle target names scph5501 itself; a core that names only
        // scph7001 takes it as that North America name instead.
        let found = stand_in_targets("scph5501.bin", "", &targets, files);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, 2);
        assert_eq!(found[0].1.name, "scph7001.bin");
    }

    #[tokio::test]
    async fn a_core_gets_its_named_bios_from_files_it_does_not_name() {
        use crate::firmware::local::expected_set;
        use crate::firmware::manifest::{firmware_available, firmware_installed, FirmwareManifest};

        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("system");
        let manifest_path = dir.path().join(manifest::MANIFEST_FILE);
        let targets = [beetle_target(&system)];
        let source = psx_server();
        let records = source.records().await.unwrap();
        let known = known::files_for(known::known_files(), "psx", None);

        // Before: Install has something to put in place, nothing is in, and
        // the group's BIOS shows as required.
        let empty = FirmwareManifest::load(&manifest_path);
        assert!(firmware_available(&records, &targets, &empty));
        assert!(!firmware_installed(&records, &targets, &empty));
        let before = expected_set(&known, &records, &targets, &empty);
        assert!(before.files.iter().any(|f| f.required), "{before:?}");

        let warnings = install_platform_firmware_from(
            &source,
            &targets,
            FirmwareOptions::default(),
            Some(&manifest_path),
        )
        .await;
        assert!(warnings.is_empty(), "{warnings:?}");

        // scph7003 is the same dump as scph5501, so it wins over scph7001
        // (listed first); scph7002 and scph7502 are both European, and the
        // first listed wins. No Japan file: scph5500.bin stays absent.
        assert_eq!(
            std::fs::read(system.join("scph5501.bin")).unwrap(),
            fake_bytes("scph7003.bin")
        );
        assert_eq!(
            std::fs::read(system.join("scph5502.bin")).unwrap(),
            fake_bytes("scph7002.bin")
        );
        assert!(!system.join("scph5500.bin").exists());
        let mut names: Vec<String> = std::fs::read_dir(&system)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["scph5501.bin", "scph5502.bin"]);

        let manifest = FirmwareManifest::load(&manifest_path);
        assert!(manifest.installed(&system, "scph7003.bin"));
        assert!(manifest.installed(&system, "scph7002.bin"));
        assert!(firmware_installed(&records, &targets, &manifest));

        // The expected set: the core's names, the group satisfied, and no
        // line for the server files the core does not name.
        let after = expected_set(&known, &records, &targets, &manifest);
        assert!(!after.files.iter().any(|f| f.required), "{after:?}");
        let installed: Vec<&str> = after
            .files
            .iter()
            .filter(|f| f.installed)
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(installed, vec!["scph5501.bin", "scph5502.bin"]);
        assert!(after.files.iter().all(|f| !f.name.starts_with("scph7")));

        // One file of the core's name is enough for the system.
        std::fs::remove_file(system.join("scph5502.bin")).unwrap();
        let one = expected_set(&known, &records, &targets, &manifest);
        assert!(!one.files.iter().any(|f| f.required), "{one:?}");
    }

    #[tokio::test]
    async fn a_stand_in_never_overwrites_a_file_of_the_core_name() {
        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("system");
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(system.join("scph5501.bin"), b"USER-OWN-FAKE-BIOS").unwrap();
        let targets = [beetle_target(&system)];
        let mut source = psx_server();
        // The server also holds the core's own name: placed by name, before
        // any stand-in, and never replaced by one.
        source.files.push(fake_bios(5, "scph5502.bin"));
        let opts = FirmwareOptions {
            skip_existing: false,
            ..Default::default()
        };
        let warnings = install_platform_firmware_from(&source, &targets, opts, None).await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            std::fs::read(system.join("scph5501.bin")).unwrap(),
            b"USER-OWN-FAKE-BIOS"
        );
        assert_eq!(
            std::fs::read(system.join("scph5502.bin")).unwrap(),
            fake_bytes("scph5502.bin")
        );
    }

    #[tokio::test]
    async fn a_stand_in_that_fails_to_verify_passes_to_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("system");
        let targets = [beetle_target(&system)];
        let mut source = psx_server();
        // scph7003 (the preferred dump) arrives corrupted.
        source.files[2].1 = b"CORRUPTED".to_vec();
        let warnings =
            install_platform_firmware_from(&source, &targets, FirmwareOptions::default(), None)
                .await;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("scph7003.bin"), "{warnings:?}");
        assert_eq!(
            std::fs::read(system.join("scph5501.bin")).unwrap(),
            fake_bytes("scph7001.bin")
        );
    }

    #[tokio::test]
    async fn a_plain_target_takes_every_bios_under_its_own_name() {
        let dir = tempfile::tempdir().unwrap();
        let bios = dir.path().join("bios");
        let manifest_path = dir.path().join(manifest::MANIFEST_FILE);
        let targets = [FirmwareTarget {
            path: bios.clone(),
            keywords: None,
            bios_override: None,
        }];
        let warnings = install_platform_firmware_from(
            &psx_server(),
            &targets,
            FirmwareOptions::default(),
            Some(&manifest_path),
        )
        .await;
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut names: Vec<String> = std::fs::read_dir(&bios)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "scph7001.bin",
                "scph7002.bin",
                "scph7003.bin",
                "scph7502.bin"
            ]
        );
        let manifest = manifest::FirmwareManifest::load(&manifest_path);
        assert!(manifest.installed(&bios, "scph7001.bin"));
    }

    #[tokio::test]
    async fn a_keyword_target_of_name_matched_firmware_is_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let system = dir.path().join("system");
        let targets = [FirmwareTarget {
            path: system.clone(),
            keywords: Some(vec!["gba_bios.bin".into()]),
            bios_override: None,
        }];
        let warnings = install_platform_firmware_from(
            &psx_server(),
            &targets,
            FirmwareOptions::default(),
            None,
        )
        .await;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!system.exists());
    }
}

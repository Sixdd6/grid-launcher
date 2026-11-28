//! Emulator autoprofiles: the embedded `emulator-autoprofiles.json` catalog,
//! matching an `EmulatorEntry` to a profile, and the platform/keyword
//! matcher used to decide which platforms an emulator supports. Ports
//! `grid_launcher/emulator/profiles.py` (see module doc there) — profile
//! matching is `emulator_profile_for_entry` (profiles.py:192) restricted to
//! non-compat-tool profiles, and `platform_matches_keywords` is
//! `matching_platforms_for_emulator_keywords` (profiles.py:67) restricted to
//! a single platform. See `docs/porting/04-emulator-launch.md` §3 and §4.

use std::collections::HashSet;
use std::sync::OnceLock;

/// One routed firmware directory from a profile's `firmware_directories`
/// catalog entry (`_resolved_firmware_directories`, cloud_mixin.py:1055).
/// `keywords` is `None` for a plain string entry (accepts any firmware
/// file); `Some` for an object entry, filtering to files whose name
/// contains one of the (already trimmed, lower-cased) keywords.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FirmwareDirSpec {
    pub path: String,
    pub keywords: Option<Vec<String>>,
}

/// One entry from `emulator-autoprofiles.json`, normalized at load time.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct EmulatorProfile {
    pub name: String,
    pub match_tokens: Vec<String>,
    pub args: String,
    pub all_platforms: bool,
    pub platform_keywords: Vec<String>,
    pub is_compat_tool: bool,
    /// The catalog entry's raw `source` block, copied through untouched by
    /// [`normalize_one`] — read by `launch::catalog` to build the "install
    /// from catalog" listing. Never sent over IPC: existing auto-fill
    /// payloads must not change shape.
    #[serde(skip_serializing)]
    pub source: Option<serde_json::Value>,
    /// The catalog's raw save-strategy alias, normalized on use by
    /// `autoconfig::entry::normalize_save_strategy` rather than at load time
    /// (autoconfig.py:497 normalizes at the call site).
    #[serde(skip_serializing)]
    pub save_strategy: String,
    /// The four cloud-save list fields `autoconfig::entry` flattens into an
    /// `EmulatorEntry`'s `save_paths`, `state_paths`, `ignore_files` and
    /// `ignore_extensions` strings. Like `source`, all six (including
    /// `screenshot_directories` below) carry `skip_serializing` so the IPC
    /// profile payload keeps its shape.
    #[serde(skip_serializing)]
    pub save_directories: Vec<String>,
    #[serde(skip_serializing)]
    pub state_directories: Vec<String>,
    #[serde(skip_serializing)]
    pub ignore_files: Vec<String>,
    #[serde(skip_serializing)]
    pub ignore_extensions: Vec<String>,
    /// `screenshot_directories` (cloud_mixin.py:987): the autoprofile's
    /// screenshot directory list. Unlike `save_directories`/
    /// `state_directories`, there is no per-entry override for this one —
    /// `cloud::dirs::resolved_screenshot_directories` reads it directly,
    /// with no `EmulatorEntry` field to win over it first.
    #[serde(skip_serializing)]
    pub screenshot_directories: Vec<String>,
    /// Routed firmware directories the profile declares
    /// (`firmware_directories`, cloud_mixin.py:1055) — read by
    /// `FirmwareDirSpec` consumers to decide where a downloaded firmware
    /// file belongs. Never sent over IPC, matching `source` above.
    #[serde(skip_serializing)]
    pub firmware_directories: Vec<FirmwareDirSpec>,
    /// The compat tool family this profile represents (currently only
    /// `"proton"`, on GE-Proton and Proton-CachyOS), or `""` for an
    /// ordinary emulator profile.
    #[serde(skip_serializing)]
    pub compat_tool_type: String,
    /// Profile NAMES (exact, as written in the catalog `name` field) that a
    /// catalog install of this profile should also queue. `skip_serializing`
    /// like every field below `is_compat_tool`: the IPC `ProfileSummary`
    /// shape must not change.
    #[serde(skip_serializing)]
    pub companions: Vec<String>,
    /// Earlier default `args` values this profile shipped. An entry still
    /// carrying one (compared trimmed, verbatim) is migrated to the current
    /// `args` by `autoconfig::entry`. `skip_serializing` for the same reason
    /// as `companions`: the IPC `ProfileSummary` shape must not change.
    #[serde(skip_serializing)]
    pub legacy_args: Vec<String>,
    /// Directory names, one path component each, that this emulator writes
    /// beside its own binary (saves, states, config, screenshots, and so
    /// on) — the library-layout-v1 catalog key later tasks use to move
    /// those directories under `saves/` and replace them with links.
    /// `skip_serializing` for the same reason as `companions`: the IPC
    /// `ProfileSummary` shape must not change.
    #[serde(skip_serializing)]
    pub user_data: Vec<String>,
    /// The emulator's own launcher app, which Settings › Systems opens in
    /// place of the emulator binary (game launches never read it).
    /// `skip_serializing` for the same reason as `companions`: the IPC
    /// `ProfileSummary` shape must not change.
    #[serde(skip_serializing)]
    pub standalone_launcher: Option<StandaloneLauncher>,
}

/// Where an emulator's own launcher app lives (the `standalone_launcher`
/// catalog key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StandaloneLauncher {
    /// File names looked up directly beside the emulator executable; the
    /// first existing regular file wins.
    Files(Vec<String>),
    /// The name of another configured emulator entry whose executable is
    /// the launcher.
    Companion(String),
}

/// Emulator autoprofile slugs that ship a Windows-only build and therefore
/// must not appear in the UI on non-Windows platforms
/// (`_WINDOWS_ONLY_EMULATOR_SLUGS`, profiles.py:13).
///
/// DEVIATION: the reference also gated `shadps4 qt launcher` and
/// `xenia canary (xbox 360)`. Both now publish non-Windows assets — the
/// launcher ships Linux and macOS builds, Xenia Canary ships
/// `xenia_canary_linux.AppImage` — so their catalog entries carry per-OS
/// `asset_patterns` instead and are installable everywhere. Only Xenia
/// master, which has no source block and no Linux build at all, is still
/// gated here.
pub const WINDOWS_ONLY_SLUGS: [&str; 1] = ["xenia (xbox 360)"];

const AUTOPROFILES_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../emulator-autoprofiles.json"
));

static PROFILES: OnceLock<Vec<EmulatorProfile>> = OnceLock::new();

/// The subset of an autoprofile JSON entry's fields this crate reads.
/// Fields the catalog carries but this crate does not use are ignored by
/// serde rather than rejected.
#[derive(Debug, Clone, Default, serde::Deserialize)]
struct RawProfile {
    #[serde(default)]
    name: String,
    #[serde(default)]
    match_tokens: Vec<String>,
    #[serde(default)]
    args: String,
    #[serde(default)]
    all_platforms: bool,
    #[serde(default)]
    platform_keywords: Vec<String>,
    #[serde(default)]
    is_compat_tool: bool,
    #[serde(default)]
    source: Option<serde_json::Value>,
    #[serde(default)]
    save_strategy: String,
    #[serde(default)]
    save_directories: Vec<String>,
    #[serde(default)]
    state_directories: Vec<String>,
    #[serde(default)]
    ignore_files: Vec<String>,
    #[serde(default)]
    ignore_extensions: Vec<String>,
    #[serde(default)]
    screenshot_directories: Vec<String>,
    #[serde(default)]
    firmware_directories: Vec<serde_json::Value>,
    #[serde(default)]
    compat_tool_type: String,
    #[serde(default)]
    companions: Vec<String>,
    #[serde(default)]
    legacy_args: Vec<String>,
    #[serde(default)]
    user_data: Vec<String>,
    #[serde(default)]
    standalone_launcher: Option<RawStandaloneLauncher>,
}

/// The raw `standalone_launcher` object: exactly one of `file` or
/// `companion`.
#[derive(Debug, Clone, Default, serde::Deserialize)]
struct RawStandaloneLauncher {
    #[serde(default)]
    file: Vec<String>,
    #[serde(default)]
    companion: Option<String>,
}

/// The parsed, normalized autoprofile catalog, embedded at build time and
/// parsed once. Panics on malformed JSON — the file is a build-time asset
/// covered by [`embedded_json_parses_and_is_non_empty`](tests), so this
/// path is unreachable in a passing CI run.
pub fn load_profiles() -> &'static [EmulatorProfile] {
    PROFILES.get_or_init(|| {
        let raw: Vec<RawProfile> = serde_json::from_str(AUTOPROFILES_JSON)
            .expect("emulator-autoprofiles.json is embedded at build time and must be valid JSON");
        raw.into_iter().filter_map(normalize_one).collect()
    })
}

/// Normalizes one raw catalog entry (profiles.py:427
/// `normalize_emulator_autoprofiles`, restricted to the fields this crate
/// reads): a blank name or an entry with neither tokens nor
/// `is_compat_tool` is dropped; tokens are trimmed, casefolded and blank
/// ones dropped; blank args become `"%rom%"`; keywords are trimmed and
/// blank ones dropped, case kept as-is (matching is applied later).
fn normalize_one(raw: RawProfile) -> Option<EmulatorProfile> {
    let name = raw.name.trim().to_string();
    if name.is_empty() {
        return None;
    }

    let match_tokens: Vec<String> = raw
        .match_tokens
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect();
    if match_tokens.is_empty() && !raw.is_compat_tool {
        return None;
    }

    let args_trimmed = raw.args.trim();
    let args = if args_trimmed.is_empty() {
        "%rom%".to_string()
    } else {
        args_trimmed.to_string()
    };

    let platform_keywords: Vec<String> = raw
        .platform_keywords
        .iter()
        .map(|k| k.trim())
        .filter(|k| !k.is_empty())
        .map(|k| k.to_string())
        .collect();

    Some(EmulatorProfile {
        name,
        match_tokens,
        args,
        all_platforms: raw.all_platforms,
        platform_keywords,
        is_compat_tool: raw.is_compat_tool,
        source: raw.source,
        save_strategy: raw.save_strategy,
        save_directories: trimmed_non_blank(&raw.save_directories),
        state_directories: trimmed_non_blank(&raw.state_directories),
        ignore_files: trimmed_non_blank(&raw.ignore_files),
        ignore_extensions: trimmed_non_blank(&raw.ignore_extensions),
        screenshot_directories: trimmed_non_blank(&raw.screenshot_directories),
        firmware_directories: raw
            .firmware_directories
            .iter()
            .filter_map(firmware_dir_spec)
            .collect(),
        compat_tool_type: raw.compat_tool_type,
        companions: trimmed_non_blank(&raw.companions),
        legacy_args: trimmed_non_blank(&raw.legacy_args),
        user_data: trimmed_non_blank(&raw.user_data),
        standalone_launcher: raw
            .standalone_launcher
            .and_then(normalize_standalone_launcher),
    })
}

/// Trims a raw `standalone_launcher`. Blank values, or naming both `file`
/// and `companion`, drop the key.
fn normalize_standalone_launcher(raw: RawStandaloneLauncher) -> Option<StandaloneLauncher> {
    let files = trimmed_non_blank(&raw.file);
    let companion = raw
        .companion
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    match (files.is_empty(), companion) {
        (false, None) => Some(StandaloneLauncher::Files(files)),
        (true, Some(name)) => Some(StandaloneLauncher::Companion(name.to_string())),
        _ => None,
    }
}

/// Normalizes one `firmware_directories` catalog entry
/// (`_resolved_firmware_directories`, cloud_mixin.py:1055-1075): a non-blank
/// string becomes a spec with no keyword filter; an object with a non-blank
/// string `path` and a list `match` whose trimmed, lower-cased, non-empty
/// strings are non-empty becomes a spec filtered to those keywords;
/// anything else (a blank string, an object with a blank path, a non-list
/// `match`, or a `match` that normalizes to nothing) is dropped.
fn firmware_dir_spec(raw: &serde_json::Value) -> Option<FirmwareDirSpec> {
    match raw {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(FirmwareDirSpec {
                    path: trimmed.to_string(),
                    keywords: None,
                })
            }
        }
        serde_json::Value::Object(obj) => {
            let path = obj.get("path")?.as_str()?.trim();
            if path.is_empty() {
                return None;
            }
            let match_list = obj.get("match")?.as_array()?;
            let keywords: Vec<String> = match_list
                .iter()
                .filter_map(|item| item.as_str())
                .map(|item| item.trim().to_lowercase())
                .filter(|item| !item.is_empty())
                .collect();
            if keywords.is_empty() {
                return None;
            }
            Some(FirmwareDirSpec {
                path: path.to_string(),
                keywords: Some(keywords),
            })
        }
        _ => None,
    }
}

/// Whether `profile` can run on `host` (`sys.platform`-shaped, e.g. `linux`,
/// `win32`, `darwin`) — `is_available_on_current_platform`
/// (profiles.py:22-56). Windows always allows everything; elsewhere a
/// Windows-only slug is gated out, and an explicit non-empty
/// `source.platforms` allowlist that omits the host gates out the rest.
pub fn profile_available_on_host(profile: &EmulatorProfile, host: &str) -> bool {
    let host_casefold = host.to_lowercase();
    if host_casefold.starts_with("win") {
        return true;
    }

    if WINDOWS_ONLY_SLUGS.contains(&profile.name.trim().to_lowercase().as_str()) {
        return false;
    }

    let Some(source) = &profile.source else {
        return true;
    };
    let Some(platforms) = source.get("platforms").and_then(|p| p.as_array()) else {
        return true;
    };
    let allowed: HashSet<String> = platforms
        .iter()
        .filter_map(|p| p.as_str())
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| p.to_lowercase())
        .collect();
    allowed.is_empty() || allowed.contains(&host_casefold)
}

/// Each item trimmed, blank items dropped — the shape every cloud-save list
/// field is stored in (the `.strip()`/truthiness filter Python applies when
/// it flattens one, autoconfig.py:106).
fn trimmed_non_blank(items: &[String]) -> Vec<String> {
    items
        .iter()
        .map(|item| item.trim())
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

/// Splits `raw` on the last `/` or `\`, whichever comes later, regardless
/// of host OS — an emulator path saved on Windows must still resolve to
/// the right profile when the config is read on Linux.
fn windows_tolerant_basename(raw: &str) -> &str {
    raw.rsplit(['/', '\\']).next().unwrap_or("")
}

/// Everything before the last `.`, or the whole string when there is none.
fn stem_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(idx) => &name[..idx],
        None => name,
    }
}

/// `pattern` against `text`, `*` matching any run of characters (including
/// none) and `?` matching exactly one — the two `fnmatch.fnmatchcase`
/// wildcards `match_tokens` entries use (profiles.py:178). Both arguments
/// are expected to already be casefolded, so the comparison itself is
/// plain character equality.
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_match = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            star_match = ti;
            pi += 1;
        } else if let Some(star_pi) = star {
            pi = star_pi + 1;
            star_match += 1;
            ti = star_match;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// A `match_tokens` entry against an executable's already-casefolded
/// basename (`_match_token_matches_executable`, profiles.py:178): a token
/// containing `*` or `?` is matched as a glob, everything else by exact
/// equality.
pub(crate) fn token_matches_executable(token: &str, executable_name: &str) -> bool {
    if token.is_empty() || executable_name.is_empty() {
        return false;
    }
    if token.contains('*') || token.contains('?') {
        glob_match(token, executable_name)
    } else {
        token == executable_name
    }
}

/// The profile an `EmulatorEntry` resolves to (`emulator_profile_for_entry`,
/// profiles.py:192; doc 04 §3). Profiles are walked in file order; for each
/// one (compat-tool profiles skipped outright) the entry name is compared
/// against the profile name, then the executable's basename against every
/// token (glob-aware), then the executable's stem against every token's
/// stem — the first stage that matches, on the first profile it matches on,
/// wins.
pub fn profile_for_entry<'a>(
    entry_name: &str,
    exe_path: &str,
    profiles: &'a [EmulatorProfile],
) -> Option<&'a EmulatorProfile> {
    let name = entry_name.trim().to_lowercase();
    let executable_name = windows_tolerant_basename(exe_path).trim().to_lowercase();
    let executable_stem = if executable_name.is_empty() {
        String::new()
    } else {
        stem_of(&executable_name).to_string()
    };

    for profile in profiles {
        if profile.is_compat_tool {
            continue;
        }

        let profile_name = profile.name.to_lowercase();
        if !name.is_empty() && profile_name == name {
            return Some(profile);
        }

        if profile.match_tokens.is_empty() {
            continue;
        }
        if !executable_name.is_empty()
            && profile
                .match_tokens
                .iter()
                .any(|token| token_matches_executable(token, &executable_name))
        {
            return Some(profile);
        }
        if !executable_stem.is_empty()
            && profile
                .match_tokens
                .iter()
                .any(|token| stem_of(token) == executable_stem)
        {
            return Some(profile);
        }
    }
    None
}

/// The profile a server "Emulators"-platform package resolves to
/// (`emulator_profile_for_game`, profiles.py:279-310). Unlike
/// [`profile_for_entry`] there is no entry name to compare: only the
/// executable's basename is matched against every profile's tokens (exact,
/// or glob for a token with `*`/`?`), and compat-tool profiles never match.
///
/// When more than one profile matches, the one whose name equals the ROM
/// `title` wins (trimmed; casefolded here, where the reference compared
/// case-sensitively); otherwise the first match in catalog order. `None`
/// when nothing matches — the caller then registers the package under the
/// ROM title with `%rom%` args and no platforms (the reference's fallback
/// profile).
pub fn profile_for_package<'a>(
    title: &str,
    exe_path: &str,
    profiles: &'a [EmulatorProfile],
) -> Option<&'a EmulatorProfile> {
    let executable_name = windows_tolerant_basename(exe_path).trim().to_lowercase();
    if executable_name.is_empty() {
        return None;
    }
    let matches: Vec<&EmulatorProfile> = profiles
        .iter()
        .filter(|profile| !profile.is_compat_tool)
        .filter(|profile| {
            profile
                .match_tokens
                .iter()
                .any(|token| token_matches_executable(token, &executable_name))
        })
        .collect();
    let title = title.trim().to_lowercase();
    matches
        .iter()
        .find(|profile| profile.name.trim().to_lowercase() == title)
        .or_else(|| matches.first())
        .copied()
}

/// Whether `t` is a run of one or more ASCII digits (`str.isdigit`, applied
/// to a token built only from `[A-Za-z0-9]` runs).
fn is_digit_token(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())
}

/// Whether `t` is a run of one or more ASCII letters (`str.isalpha`, same
/// caveat as [`is_digit_token`]).
fn is_alpha_token(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| c.is_ascii_alphabetic())
}

/// The maximal runs of ASCII letters/digits in `value`, in order — the
/// `[A-Za-z0-9]+` regex matches of `token_set` (profiles.py:73).
fn ascii_alnum_chunks(value: &str) -> Vec<Vec<char>> {
    let mut chunks = Vec::new();
    let mut current = Vec::new();
    for c in value.chars() {
        if c.is_ascii_alphanumeric() {
            current.push(c);
        } else if !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// Splits one alnum chunk at a letter→digit, digit→letter or lower→upper
/// boundary (the regex substitution in `token_set`, profiles.py:78-82) —
/// e.g. `PlayStation4` -> `["Play", "Station", "4"]`.
fn split_at_boundaries(chunk: &[char]) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for (i, &c) in chunk.iter().enumerate() {
        if i > 0 {
            let prev = chunk[i - 1];
            let boundary = (prev.is_ascii_alphabetic() && c.is_ascii_digit())
                || (prev.is_ascii_digit() && c.is_ascii_alphabetic())
                || (prev.is_ascii_lowercase() && c.is_ascii_uppercase());
            if boundary {
                parts.push(std::mem::take(&mut current));
            }
        }
        current.push(c);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// The token set of `value` (`token_set`, profiles.py:71): for every
/// `[A-Za-z0-9]+` run, the casefolded run itself, each casefolded
/// boundary-split part, and the concatenation of the run's alphabetic parts
/// (also casefolded) — the last of these is what makes `"GameCube"` yield
/// `"gamecube"` even though the whole-run token already covers that case;
/// its purpose is chunks that mix letters and digits, e.g. `"PlayStation4"`
/// also yielding `"playstation"`.
fn token_set(value: &str) -> HashSet<String> {
    let mut tokens = HashSet::new();
    for chunk in ascii_alnum_chunks(value) {
        let whole: String = chunk.iter().collect::<String>().to_lowercase();
        if !whole.is_empty() {
            tokens.insert(whole);
        }

        let parts = split_at_boundaries(&chunk);
        let folded_parts: Vec<String> = parts.iter().map(|p| p.to_lowercase()).collect();
        for part in &folded_parts {
            tokens.insert(part.clone());
        }

        let compact_alpha: String = folded_parts
            .iter()
            .filter(|p| is_alpha_token(p))
            .cloned()
            .collect();
        if !compact_alpha.is_empty() {
            tokens.insert(compact_alpha);
        }
    }
    tokens
}

/// Byte offsets where non-overlapping occurrences of `needle` start in
/// `haystack`, scanning left to right (matches `re.finditer` on a literal,
/// escaped pattern).
fn match_start_indices(haystack: &str, needle: &str) -> Vec<usize> {
    if needle.is_empty() {
        return Vec::new();
    }
    haystack
        .match_indices(needle)
        .map(|(start, _)| start)
        .collect()
}

/// Whether `platform` matches any of `keywords`
/// (`matching_platforms_for_emulator_keywords`, profiles.py:67; doc 04 §3),
/// restricted to a single platform: a keyword matches when its token set is
/// non-empty and a subset of the platform's, no *extra* platform token is
/// purely numeric unless the keyword itself has a numeric token (the
/// "Xbox360" vs "xbox" guard), and no extra *alphabetic* platform token
/// occurs at or after the end of every occurrence of the keyword's
/// alphabetic tokens (the "Playstation Portable" vs "playstation" guard —
/// an extra token appearing strictly *before* the keyword, e.g. "Sony"
/// before "PlayStation", is allowed).
pub fn platform_matches_keywords(platform: &str, keywords: &[String]) -> bool {
    if keywords.is_empty() {
        return false;
    }
    let platform_tokens = token_set(platform);
    if platform_tokens.is_empty() {
        return false;
    }
    let normalized_platform = platform.to_lowercase();

    for keyword in keywords {
        let keyword_tokens = token_set(keyword.trim());
        if keyword_tokens.is_empty() {
            continue;
        }
        if !keyword_tokens.is_subset(&platform_tokens) {
            continue;
        }

        let extra_tokens: Vec<&String> = platform_tokens.difference(&keyword_tokens).collect();
        let keyword_has_numeric = keyword_tokens.iter().any(|t| is_digit_token(t));
        let extra_has_numeric = extra_tokens.iter().any(|t| is_digit_token(t));
        if extra_has_numeric && !keyword_has_numeric {
            continue;
        }

        let extra_alpha_tokens: Vec<&&String> =
            extra_tokens.iter().filter(|t| is_alpha_token(t)).collect();
        if !extra_alpha_tokens.is_empty() {
            let keyword_end = keyword_tokens
                .iter()
                .filter(|t| is_alpha_token(t))
                .flat_map(|kw_tok| {
                    normalized_platform
                        .match_indices(kw_tok.as_str())
                        .map(|(start, _)| start + kw_tok.len())
                })
                .max()
                .unwrap_or(0);
            let blocked = extra_alpha_tokens.iter().any(|extra| {
                match_start_indices(&normalized_platform, extra)
                    .into_iter()
                    .any(|start| start >= keyword_end)
            });
            if blocked {
                continue;
            }
        }

        return true;
    }
    false
}

/// `profiles` filtered for display: compat-tool profiles are always
/// dropped; [`WINDOWS_ONLY_SLUGS`] profiles are additionally dropped when
/// `windows` is false (doc 04 §4, restricted to the name-based gate — the
/// full `source.platforms` allowlist is a later task's concern).
fn visible_profiles_for(profiles: &[EmulatorProfile], windows: bool) -> Vec<&EmulatorProfile> {
    profiles
        .iter()
        .filter(|p| {
            if p.is_compat_tool {
                return false;
            }
            if !windows {
                let name = p.name.to_lowercase();
                if WINDOWS_ONLY_SLUGS.contains(&name.as_str()) {
                    return false;
                }
            }
            true
        })
        .collect()
}

/// [`visible_profiles_for`] using this build's actual target OS.
pub fn visible_profiles(profiles: &[EmulatorProfile]) -> Vec<&EmulatorProfile> {
    visible_profiles_for(profiles, cfg!(windows))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, tokens: &[&str], compat: bool) -> EmulatorProfile {
        EmulatorProfile {
            name: name.to_string(),
            match_tokens: tokens.iter().map(|t| t.to_lowercase()).collect(),
            args: "%rom%".to_string(),
            all_platforms: false,
            platform_keywords: vec![],
            is_compat_tool: compat,
            ..Default::default()
        }
    }

    // --- load_profiles: embedded JSON --------------------------------------

    #[test]
    fn embedded_json_parses_and_is_non_empty() {
        let profiles = load_profiles();
        assert!(!profiles.is_empty());
    }

    #[test]
    fn every_companion_name_resolves_to_an_installable_profile() {
        // Guards the catalog: a `companions` entry names another profile
        // exactly, and that profile must be installable from the catalog
        // (not a compat tool, with an object `source`).
        let profiles = load_profiles();
        for profile in profiles {
            for companion in &profile.companions {
                let found = profiles
                    .iter()
                    .find(|candidate| candidate.name == *companion)
                    .unwrap_or_else(|| {
                        panic!("{} names an unknown companion {companion:?}", profile.name)
                    });
                assert!(
                    !found.is_compat_tool,
                    "{companion:?} is a compat tool, not an installable emulator"
                );
                assert!(
                    found.source.as_ref().is_some_and(|s| s.is_object()),
                    "{companion:?} has no object source block"
                );
            }
        }
    }

    #[test]
    fn shadps4_qt_launcher_available_on_linux_and_darwin() {
        let profile = load_profiles()
            .iter()
            .find(|p| p.name == "ShadPS4 Qt Launcher")
            .expect("the catalog ships a ShadPS4 Qt Launcher profile");
        assert!(profile_available_on_host(profile, "linux"));
        assert!(profile_available_on_host(profile, "darwin"));
        assert!(profile_available_on_host(profile, "win32"));
    }

    #[test]
    fn embedded_shadps4_profile_names_the_qt_launcher_as_a_companion() {
        let profile = load_profiles()
            .iter()
            .find(|p| p.name == "ShadPS4 (Playstation 4)")
            .expect("the catalog ships a ShadPS4 profile");
        assert_eq!(profile.companions, vec!["ShadPS4 Qt Launcher".to_string()]);
    }

    #[test]
    fn embedded_cemu_launches_fullscreen_and_lists_its_legacy_args() {
        let profile = load_profiles()
            .iter()
            .find(|p| p.name == "Cemu (Wii U)")
            .expect("the catalog ships a Cemu profile");
        assert_eq!(profile.args, "-f -g \"%rom%\"");
        assert_eq!(profile.legacy_args, vec!["-g \"%rom%\"".to_string()]);
    }

    #[test]
    fn embedded_kyty_profile_launches_fullscreen_and_names_the_ps5_platform() {
        let profile = load_profiles()
            .iter()
            .find(|p| p.name == "KytyPS5 (Playstation 5)")
            .expect("the catalog ships a KytyPS5 profile");
        assert_eq!(
            profile.args,
            "--fullscreen --screen-width 1920 --screen-height 1080 --game \"%rom%\""
        );
        assert_eq!(
            profile.legacy_args,
            vec!["--fullscreen --game \"%rom%\"".to_string()]
        );
        assert!(platform_matches_keywords(
            "Sony PlayStation 5",
            &profile.platform_keywords
        ));
        assert!(!platform_matches_keywords(
            "PlayStation 4",
            &profile.platform_keywords
        ));
    }

    fn embedded_dolphin() -> &'static EmulatorProfile {
        load_profiles()
            .iter()
            .find(|p| p.name == "Dolphin (GameCube, Wii)")
            .expect("the catalog ships a Dolphin profile")
    }

    #[test]
    fn embedded_dolphin_profile_launches_portable_fullscreen_vulkan_at_1080p() {
        let profile = embedded_dolphin();
        assert_eq!(
            profile.args,
            "-u \"%emu_dir%/User\" -b -v Vulkan -C Dolphin.Display.Fullscreen=True -C GFX.Settings.InternalResolution=3 -e \"%rom%\""
        );
        assert_eq!(profile.user_data, vec!["User".to_string()]);
        assert_eq!(
            profile.screenshot_directories,
            vec!["User/ScreenShots".to_string()]
        );
        assert!(
            profile.save_directories.is_empty() && profile.state_directories.is_empty(),
            "the Dolphin readers own save resolution; a profile list would bypass them"
        );
        // The GameCube IPL, into each region folder Dolphin boots from (JAP
        // is the older name for JPN, and Dolphin still makes it);
        // the firmware writer keeps it out of the folders whose TV standard
        // its header does not name.
        let ipl = Some(vec!["ipl".to_string()]);
        assert_eq!(
            profile.firmware_directories,
            ["User/GC/USA", "User/GC/JPN", "User/GC/JAP", "User/GC/EUR"]
                .iter()
                .map(|path| FirmwareDirSpec {
                    path: path.to_string(),
                    keywords: ipl.clone(),
                })
                .collect::<Vec<_>>()
        );
        assert!(profile.legacy_args.is_empty());
    }

    #[test]
    fn embedded_dolphin_matches_gamecube_and_wii_but_never_wii_u() {
        let keywords = &embedded_dolphin().platform_keywords;
        for platform in [
            "Nintendo GameCube",
            "GameCube",
            "ngc",
            "Nintendo Wii",
            "Wii",
        ] {
            assert!(platform_matches_keywords(platform, keywords), "{platform}");
        }
        for platform in ["Nintendo Wii U", "Wii U", "wiiu", "Nintendo Switch"] {
            assert!(!platform_matches_keywords(platform, keywords), "{platform}");
        }
    }

    #[test]
    fn embedded_dolphin_is_offered_on_windows_and_linux_only() {
        let profile = embedded_dolphin();
        assert!(profile_available_on_host(profile, "win32"));
        assert!(profile_available_on_host(profile, "linux"));
        assert!(!profile_available_on_host(profile, "darwin"));
    }

    #[test]
    fn dolphin_binaries_resolve_to_the_dolphin_profile() {
        for exe in [
            r"C:\Emulators\Dolphin-x64\Dolphin.exe",
            "/lib/emulators/Dolphin (GameCube, Wii)/Dolphin_Emulator-2609-anylinux-x86_64.AppImage",
            "/usr/bin/dolphin-emu",
        ] {
            assert_eq!(
                profile_for_entry("", exe, load_profiles()).map(|p| p.name.as_str()),
                Some("Dolphin (GameCube, Wii)"),
                "{exe}"
            );
        }
    }

    #[test]
    fn embedded_dolphin_source_is_direct_on_windows_and_github_on_linux() {
        use crate::launch::source::{allow_prerelease, resolve_source_for_host, str_field};
        let raw = embedded_dolphin().source.as_ref().unwrap();

        let windows = resolve_source_for_host(raw, "win32").unwrap();
        assert_eq!(str_field(&windows, "provider"), "direct");
        assert_eq!(
            str_field(&windows, "page_url"),
            "https://dolphin-emu.org/update/latest/beta/"
        );

        let linux = resolve_source_for_host(raw, "linux").unwrap();
        assert_eq!(str_field(&linux, "provider"), "github");
        assert_eq!(str_field(&linux, "owner"), "pkgforge-dev");
        assert_eq!(str_field(&linux, "repo"), "Dolphin-emu-AppImage");
        assert_eq!(str_field(&linux, "release_tag"), "latest");
        assert!(
            !allow_prerelease(&linux),
            "the nightly prerelease is never picked"
        );
    }

    #[test]
    fn embedded_json_has_at_least_one_compat_tool() {
        let profiles = load_profiles();
        assert!(profiles.iter().any(|p| p.is_compat_tool));
    }

    #[test]
    fn embedded_tokens_are_casefolded() {
        let profiles = load_profiles();
        for profile in profiles {
            for token in &profile.match_tokens {
                assert_eq!(token, &token.to_lowercase());
            }
        }
    }

    #[test]
    fn embedded_profiles_carry_source_when_present_and_none_when_absent() {
        let profiles = load_profiles();
        let pico8 = profiles.iter().find(|p| p.name == "Pico-8").unwrap();
        assert_eq!(pico8.source, None);
        let pcsx2 = profiles
            .iter()
            .find(|p| p.name == "PCSX2 (Playstation 2)")
            .unwrap();
        assert!(pcsx2.source.as_ref().unwrap().is_object());
    }

    #[test]
    fn embedded_blank_args_default_to_rom_placeholder() {
        let profiles = load_profiles();
        for profile in profiles {
            assert!(!profile.args.trim().is_empty());
        }
    }

    // --- profile_for_entry: matching order ----------------------------------

    #[test]
    fn name_match_wins_when_reached_first_in_file_order() {
        let profiles = load_profiles();
        let found = profile_for_entry("Pico-8", "", profiles);
        assert_eq!(found.map(|p| p.name.as_str()), Some("Pico-8"));
    }

    #[test]
    fn glob_token_matches_versioned_appimage_basename() {
        let profiles = load_profiles();
        let found = profile_for_entry("", "/x/RetroArch-1.19.1-x86_64.AppImage", profiles);
        assert_eq!(
            found.map(|p| p.name.as_str()),
            Some("RetroArch (Multi-System)")
        );
    }

    #[test]
    fn kyty_emulator_basename_resolves_to_the_kyty_profile() {
        let profiles = load_profiles();
        let found = profile_for_entry("", "/x/kyty_emulator", profiles);
        assert_eq!(
            found.map(|p| p.name.as_str()),
            Some("KytyPS5 (Playstation 5)")
        );
    }

    /// The Linux release asset must land on Canary, not on the Windows-only
    /// Xenia master profile (`xenia.exe`) and not on Edge.
    #[test]
    fn xenia_canary_appimage_resolves_to_the_canary_profile() {
        let profiles = load_profiles();
        let found = profile_for_entry("", "/x/xenia_canary_linux.AppImage", profiles);
        assert_eq!(
            found.map(|p| p.name.as_str()),
            Some("Xenia Canary (Xbox 360)")
        );
    }

    #[test]
    fn stem_match_when_basename_has_no_extension() {
        let profiles = load_profiles();
        let found = profile_for_entry("", "/x/PCSX2-QT", profiles);
        assert_eq!(
            found.map(|p| p.name.as_str()),
            Some("PCSX2 (Playstation 2)")
        );
    }

    #[test]
    fn basename_split_is_windows_tolerant_even_on_this_host() {
        // Deliberate deviation from profiles.py:199, which parses the
        // executable path with plain `Path(...)`: on a non-Windows host
        // that only splits on `/`, so this exact backslash-only input would
        // NOT resolve there. The Rust port always tolerates both
        // separators (task-2-brief.md), which is what this asserts.
        let profiles = load_profiles();
        let found = profile_for_entry("", r"C:\Emulators\pcsx2\pcsx2-qt.exe", profiles);
        assert_eq!(
            found.map(|p| p.name.as_str()),
            Some("PCSX2 (Playstation 2)")
        );
    }

    #[test]
    fn compat_tool_is_skipped_even_on_exact_name_match() {
        // Deliberate deviation from profiles.py:192 (task-2-brief.md): the
        // Python reference has no is_compat_tool check at all here and would
        // return the GE-Proton profile for this input. Compat-tool selection
        // is handled by a separate flow, so this port excludes them outright.
        let profiles = load_profiles();
        let found = profile_for_entry("GE-Proton", "", profiles);
        assert_eq!(found, None);
    }

    #[test]
    fn no_match_returns_none() {
        let profiles = load_profiles();
        let found = profile_for_entry("", "/x/unknown-tool", profiles);
        assert_eq!(found, None);
    }

    #[test]
    fn earlier_profile_token_stage_wins_over_a_later_profile_name_match() {
        // Verified against the Python reference: emulator_profile_for_entry
        // walks profiles in file order, checking every stage of one profile
        // before moving to the next — an earlier profile's token match wins
        // even when a later profile's name would also have matched.
        let profiles = vec![
            profile("RetroArch (Multi-System)", &["retroarch.exe"], false),
            profile("PCSX2 (Playstation 2)", &[], false),
        ];
        let found = profile_for_entry("PCSX2 (Playstation 2)", "/x/retroarch.exe", &profiles);
        assert_eq!(
            found.map(|p| p.name.as_str()),
            Some("RetroArch (Multi-System)")
        );
    }

    // --- visible_profiles ----------------------------------------------------

    #[test]
    fn visible_profiles_always_excludes_compat_tools() {
        let profiles = load_profiles();
        let visible = visible_profiles(profiles);
        assert!(visible.iter().all(|p| !p.is_compat_tool));
    }

    #[test]
    fn visible_profiles_for_drops_windows_only_slugs_off_windows() {
        let profiles = vec![
            profile("Xenia (Xbox 360)", &[], false),
            profile("Redream (Sega Dreamcast)", &["redream.exe"], false),
        ];
        let visible = visible_profiles_for(&profiles, false);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].name, "Redream (Sega Dreamcast)");
    }

    #[test]
    fn visible_profiles_for_keeps_windows_only_slugs_on_windows() {
        let profiles = vec![profile("Xenia (Xbox 360)", &[], false)];
        let visible = visible_profiles_for(&profiles, true);
        assert_eq!(visible.len(), 1);
    }

    #[test]
    fn visible_profiles_for_drops_compat_tools_on_either_platform() {
        let profiles = vec![profile("GE-Proton", &[], true)];
        assert!(visible_profiles_for(&profiles, true).is_empty());
        assert!(visible_profiles_for(&profiles, false).is_empty());
    }

    // --- normalization ---------------------------------------------------------

    fn raw(name: &str, tokens: &[&str], args: &str, compat: bool, keywords: &[&str]) -> RawProfile {
        RawProfile {
            name: name.to_string(),
            match_tokens: tokens.iter().map(|t| t.to_string()).collect(),
            args: args.to_string(),
            all_platforms: false,
            platform_keywords: keywords.iter().map(|k| k.to_string()).collect(),
            is_compat_tool: compat,
            ..Default::default()
        }
    }

    #[test]
    fn normalize_drops_blank_name() {
        assert!(normalize_one(raw("  ", &["x.exe"], "", false, &[])).is_none());
    }

    #[test]
    fn normalize_drops_entries_with_no_tokens_and_not_compat() {
        assert!(normalize_one(raw("Name", &[], "", false, &[])).is_none());
    }

    #[test]
    fn normalize_keeps_compat_tool_with_no_tokens() {
        assert!(normalize_one(raw("GE-Proton", &[], "", true, &[])).is_some());
    }

    #[test]
    fn normalize_defaults_blank_args_to_rom_placeholder() {
        let profile = normalize_one(raw("Name", &["x.exe"], "  ", false, &[])).unwrap();
        assert_eq!(profile.args, "%rom%");
    }

    #[test]
    fn normalize_keeps_a_non_blank_args_value() {
        let profile =
            normalize_one(raw("Name", &["x.exe"], " -L \"%core%\" ", false, &[])).unwrap();
        assert_eq!(profile.args, "-L \"%core%\"");
    }

    #[test]
    fn normalize_copies_source_through_untouched() {
        let mut entry = raw("Name", &["x.exe"], "", false, &[]);
        entry.source = Some(serde_json::json!({"provider": "github", "owner": "o", "repo": "r"}));
        let expected = entry.source.clone();
        let profile = normalize_one(entry).unwrap();
        assert_eq!(profile.source, expected);
    }

    #[test]
    fn normalize_source_defaults_to_none_when_absent() {
        let profile = normalize_one(raw("Name", &["x.exe"], "", false, &[])).unwrap();
        assert_eq!(profile.source, None);
    }

    #[test]
    fn profile_normalization_keeps_the_six_new_autoprofile_fields() {
        let mut entry = raw("Name", &["x.exe"], "", false, &[]);
        entry.save_strategy = "  Single-File  ".to_string();
        entry.save_directories = vec!["  ~/saves ".into(), "".into(), "   ".into()];
        entry.state_directories = vec![" ~/states ".into()];
        entry.ignore_files = vec![" thumbs.db ".into(), "  ".into()];
        entry.ignore_extensions = vec![" .jpg ".into()];
        entry.screenshot_directories = vec![" ~/screenshots ".into(), "".into()];

        let profile = normalize_one(entry).unwrap();
        // save_strategy is copied RAW: autoconfig.py:497 normalizes it at
        // the call site, not at load time.
        assert_eq!(profile.save_strategy, "  Single-File  ");
        assert_eq!(profile.save_directories, vec!["~/saves".to_string()]);
        assert_eq!(profile.state_directories, vec!["~/states".to_string()]);
        assert_eq!(profile.ignore_files, vec!["thumbs.db".to_string()]);
        assert_eq!(profile.ignore_extensions, vec![".jpg".to_string()]);
        assert_eq!(
            profile.screenshot_directories,
            vec!["~/screenshots".to_string()]
        );
    }

    #[test]
    fn profile_normalization_trims_companions_and_legacy_args() {
        let mut entry = raw("Name", &["x.exe"], "", false, &[]);
        entry.companions = vec!["  Companion Emu  ".into(), "".into(), "   ".into()];
        entry.legacy_args = vec!["  -g \"%rom%\"  ".into(), "  ".into()];

        let profile = normalize_one(entry).unwrap();
        assert_eq!(profile.companions, vec!["Companion Emu".to_string()]);
        assert_eq!(profile.legacy_args, vec!["-g \"%rom%\"".to_string()]);
    }

    #[test]
    fn embedded_catalog_declares_standalone_launchers() {
        let profiles = load_profiles();
        let find = |name: &str| profiles.iter().find(|p| p.name == name).unwrap();
        assert_eq!(
            find("KytyPS5 (Playstation 5)").standalone_launcher,
            Some(StandaloneLauncher::Files(vec![
                "launcher".to_string(),
                "launcher.exe".to_string()
            ]))
        );
        assert_eq!(
            find("ShadPS4 (Playstation 4)").standalone_launcher,
            Some(StandaloneLauncher::Companion(
                "ShadPS4 Qt Launcher".to_string()
            ))
        );
        assert_eq!(find("PCSX2 (Playstation 2)").standalone_launcher, None);
    }

    #[test]
    fn every_standalone_launcher_companion_names_a_profile() {
        let profiles = load_profiles();
        for profile in profiles {
            if let Some(StandaloneLauncher::Companion(name)) = &profile.standalone_launcher {
                assert!(
                    profiles.iter().any(|candidate| candidate.name == *name),
                    "{} names an unknown standalone launcher companion {name:?}",
                    profile.name
                );
            }
        }
    }

    #[test]
    fn standalone_launcher_is_trimmed_and_blank_values_drop_it() {
        let with = |launcher: RawStandaloneLauncher| {
            let mut entry = raw("Name", &["x.exe"], "", false, &[]);
            entry.standalone_launcher = Some(launcher);
            normalize_one(entry).unwrap().standalone_launcher
        };
        assert_eq!(
            with(RawStandaloneLauncher {
                file: vec!["  launcher ".into(), "".into(), "  ".into()],
                companion: None,
            }),
            Some(StandaloneLauncher::Files(vec!["launcher".to_string()]))
        );
        assert_eq!(
            with(RawStandaloneLauncher {
                file: vec![],
                companion: Some("  Qt  ".into()),
            }),
            Some(StandaloneLauncher::Companion("Qt".to_string()))
        );
        assert_eq!(
            with(RawStandaloneLauncher {
                file: vec!["".into(), "   ".into()],
                companion: None,
            }),
            None
        );
        assert_eq!(
            with(RawStandaloneLauncher {
                file: vec![],
                companion: Some("   ".into()),
            }),
            None
        );
        // Naming both is not "exactly one of": the key is dropped.
        assert_eq!(
            with(RawStandaloneLauncher {
                file: vec!["launcher".into()],
                companion: Some("Qt".into()),
            }),
            None
        );
        assert_eq!(
            normalize_one(raw("Name", &["x.exe"], "", false, &[]))
                .unwrap()
                .standalone_launcher,
            None
        );
    }

    #[test]
    fn user_data_is_trimmed_and_blank_free() {
        let mut entry = raw("Name", &["x.exe"], "", false, &[]);
        entry.user_data = vec!["  saves  ".into(), "".into(), "   ".into(), "states".into()];
        let profile = normalize_one(entry).unwrap();
        assert_eq!(
            profile.user_data,
            vec!["saves".to_string(), "states".to_string()]
        );
    }

    #[test]
    fn user_data_entries_are_single_path_components() {
        for profile in load_profiles() {
            for entry in &profile.user_data {
                assert!(!entry.is_empty(), "{}: blank user_data entry", profile.name);
                assert_ne!(entry, ".", "{}: user_data entry is '.'", profile.name);
                assert_ne!(entry, "..", "{}: user_data entry is '..'", profile.name);
                assert!(
                    !entry.contains('/') && !entry.contains('\\'),
                    "{}: user_data entry {entry:?} is not a single path component",
                    profile.name
                );
                assert_eq!(
                    std::path::Path::new(entry).components().count(),
                    1,
                    "{}: user_data entry {entry:?} is not a single path component",
                    profile.name
                );
            }
        }
    }

    #[test]
    fn pcsx2_profile_lists_its_seven_user_data_dirs() {
        let profile = load_profiles()
            .iter()
            .find(|p| p.name == "PCSX2 (Playstation 2)")
            .unwrap();
        assert_eq!(
            profile.user_data,
            vec!["inis", "bios", "memcards", "sstates", "snaps", "cheats", "textures",]
        );
    }

    #[test]
    fn redream_and_vita3k_have_no_user_data() {
        let profiles = load_profiles();
        let redream = profiles
            .iter()
            .find(|p| p.name == "Redream (Sega Dreamcast)")
            .unwrap();
        assert!(redream.user_data.is_empty());
        let vita3k = profiles
            .iter()
            .find(|p| p.name == "Vita3K (Playstation Vita)")
            .unwrap();
        assert!(vita3k.user_data.is_empty());
    }

    #[test]
    fn profile_names_sanitize_uniquely() {
        // Two profiles whose names sanitize to the same string would share
        // one emulators/<N> and saves/<N> folder — a silent data merge.
        let profiles = load_profiles();
        let mut seen: HashSet<String> = HashSet::new();
        for profile in profiles.iter().filter(|p| !p.is_compat_tool) {
            let sanitized = crate::library::paths::sanitize_component(&profile.name, "emulator");
            assert!(
                seen.insert(sanitized.clone()),
                "{} sanitizes to {sanitized:?}, colliding with another profile",
                profile.name
            );
        }
    }

    #[test]
    fn profile_summary_serialization_is_unchanged() {
        let mut entry = raw("Name", &["x.exe"], "-L %core%", false, &["PlayStation 2"]);
        entry.save_strategy = "folder".to_string();
        entry.save_directories = vec!["~/saves".into()];
        entry.state_directories = vec!["~/states".into()];
        entry.ignore_files = vec!["thumbs.db".into()];
        entry.ignore_extensions = vec![".jpg".into()];
        entry.screenshot_directories = vec!["~/screenshots".into()];
        entry.source = Some(serde_json::json!({"provider": "github"}));

        let profile = normalize_one(entry).unwrap();
        let json = serde_json::to_value(&profile).unwrap();
        let keys: Vec<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            vec![
                "name",
                "match_tokens",
                "args",
                "all_platforms",
                "platform_keywords",
                "is_compat_tool",
            ]
        );
    }

    #[test]
    fn normalize_casefolds_and_trims_tokens_dropping_blanks() {
        let profile = normalize_one(raw("Name", &["  X.EXE", "", "  "], "", false, &[])).unwrap();
        assert_eq!(profile.match_tokens, vec!["x.exe".to_string()]);
    }

    #[test]
    fn normalize_trims_keywords_dropping_blanks_but_keeps_case() {
        let profile = normalize_one(raw(
            "Name",
            &["x.exe"],
            "",
            false,
            &["  PlayStation 2  ", ""],
        ))
        .unwrap();
        assert_eq!(profile.platform_keywords, vec!["PlayStation 2".to_string()]);
    }

    // --- platform_matches_keywords: verified against the Python oracle -----

    #[test]
    fn keyword_matcher_table() {
        let cases: &[(&str, &str, bool)] = &[
            ("PlayStation 2", "playstation 2", true),
            ("PlayStation", "playstation 2", false),
            ("PlayStation 3", "playstation 2", false),
            ("Nintendo GameCube", "gamecube", true),
            ("Nintendo 64DD", "nintendo 64", false),
            ("Nintendo 64", "nintendo 64", true),
            ("GameCube", "cube", true),
            ("GameCube", "game", false),
            ("Sony PlayStation4", "playstation 4", true),
            ("PlayStation4", "playstation 4", true),
            ("Xbox360", "playstation 4", false),
            ("Xbox360", "xbox", false),
            ("WiiU", "wii u", true),
            ("Xbox360", "xbox 360", true),
            ("Playstation Portable", "playstation", false),
            ("Sony PlayStation", "playstation", true),
            ("Super Nintendo Entertainment System", "snes", false),
            ("SNES", "snes", true),
        ];
        for (platform, keyword, expected) in cases {
            let keywords = vec![keyword.to_string()];
            assert_eq!(
                platform_matches_keywords(platform, &keywords),
                *expected,
                "platform={platform:?} keyword={keyword:?}"
            );
        }
    }

    #[test]
    fn empty_keywords_never_match() {
        assert!(!platform_matches_keywords("PlayStation 2", &[]));
    }

    #[test]
    fn any_keyword_in_the_list_matching_is_enough() {
        let keywords = vec!["nope".to_string(), "playstation 2".to_string()];
        assert!(platform_matches_keywords("PlayStation 2", &keywords));
    }

    // --- glob_match: the */? mini-matcher --------------------------------------

    #[test]
    fn glob_match_star_matches_zero_or_more_chars() {
        assert!(glob_match("retroarch*.appimage", "retroarch.appimage"));
        assert!(glob_match(
            "retroarch*.appimage",
            "retroarch-1.19.1-x86_64.appimage"
        ));
        assert!(!glob_match("retroarch*.appimage", "retroarch.zip"));
    }

    #[test]
    fn glob_match_question_mark_matches_exactly_one_char() {
        assert!(glob_match("a?c", "abc"));
        assert!(!glob_match("a?c", "ac"));
        assert!(!glob_match("a?c", "abbc"));
    }

    #[test]
    fn glob_match_is_case_sensitive_over_already_lowered_strings() {
        assert!(!glob_match("retroarch*.appimage", "RetroArch.AppImage"));
    }

    // --- basename / stem helpers -------------------------------------------

    #[test]
    fn windows_tolerant_basename_splits_on_forward_and_back_slash() {
        assert_eq!(windows_tolerant_basename("a/b/c.exe"), "c.exe");
        assert_eq!(windows_tolerant_basename(r"a\b\c.exe"), "c.exe");
        assert_eq!(windows_tolerant_basename(r"a/b\c.exe"), "c.exe");
        assert_eq!(windows_tolerant_basename("c.exe"), "c.exe");
    }

    #[test]
    fn stem_of_takes_everything_before_the_last_dot() {
        assert_eq!(stem_of("pcsx2-qt.exe"), "pcsx2-qt");
        assert_eq!(stem_of("archive.tar.gz"), "archive.tar");
        assert_eq!(stem_of("no-extension"), "no-extension");
    }

    // --- firmware_directories / compat_tool_type ----------------------------

    #[test]
    fn retroarch_firmware_directories_is_one_plain_spec() {
        let profiles = load_profiles();
        let retroarch = profiles
            .iter()
            .find(|p| p.name == "RetroArch (Multi-System)")
            .unwrap();
        assert_eq!(
            retroarch.firmware_directories,
            vec![FirmwareDirSpec {
                path: "system".to_string(),
                keywords: None,
            }]
        );
    }

    #[test]
    fn eden_firmware_directories_are_routed_by_keyword() {
        let profiles = load_profiles();
        let eden = profiles
            .iter()
            .find(|p| p.name == "Eden (Nintendo Switch)")
            .unwrap();
        assert_eq!(
            eden.firmware_directories,
            vec![
                FirmwareDirSpec {
                    path: "user/keys".to_string(),
                    keywords: Some(vec!["keys".to_string()]),
                },
                FirmwareDirSpec {
                    path: "user/nand/system/Contents/registered".to_string(),
                    keywords: Some(vec!["firmware".to_string()]),
                },
            ]
        );
    }

    #[test]
    fn ge_proton_is_a_proton_compat_tool_type() {
        let profiles = load_profiles();
        let ge_proton = profiles.iter().find(|p| p.name == "GE-Proton").unwrap();
        assert_eq!(ge_proton.compat_tool_type, "proton");
    }

    #[test]
    fn non_compat_tool_profiles_have_no_compat_tool_type() {
        let profiles = load_profiles();
        let retroarch = profiles
            .iter()
            .find(|p| p.name == "RetroArch (Multi-System)")
            .unwrap();
        assert_eq!(retroarch.compat_tool_type, "");
    }

    #[test]
    fn firmware_dir_spec_drops_blank_string() {
        assert_eq!(firmware_dir_spec(&serde_json::json!("   ")), None);
    }

    #[test]
    fn firmware_dir_spec_drops_object_with_blank_path() {
        assert_eq!(
            firmware_dir_spec(&serde_json::json!({"path": "  ", "match": ["keys"]})),
            None
        );
    }

    #[test]
    fn firmware_dir_spec_drops_object_with_non_list_match() {
        assert_eq!(
            firmware_dir_spec(&serde_json::json!({"path": "user/keys", "match": "keys"})),
            None
        );
    }

    #[test]
    fn firmware_dir_spec_drops_object_whose_keywords_normalize_to_nothing() {
        assert_eq!(
            firmware_dir_spec(&serde_json::json!({"path": "user/keys", "match": ["  ", 5]})),
            None
        );
    }

    #[test]
    fn firmware_dir_spec_trims_and_lowercases_keywords() {
        assert_eq!(
            firmware_dir_spec(
                &serde_json::json!({"path": " user/keys ", "match": [" KEYS ", "Prod"]})
            ),
            Some(FirmwareDirSpec {
                path: "user/keys".to_string(),
                keywords: Some(vec!["keys".to_string(), "prod".to_string()]),
            })
        );
    }

    // --- profile_available_on_host ------------------------------------------

    /// Canary ships `xenia_canary_linux.AppImage`, so it is no longer a
    /// Windows-only slug. Its source keeps a `platforms` allowlist of
    /// `win32` and `linux`: there is no macOS build, and without the list a
    /// darwin host would be offered the Windows archive.
    #[test]
    fn xenia_canary_available_on_windows_and_linux_only() {
        let profiles = load_profiles();
        let xenia_canary = profiles
            .iter()
            .find(|p| p.name == "Xenia Canary (Xbox 360)")
            .unwrap();
        assert!(profile_available_on_host(xenia_canary, "linux"));
        assert!(profile_available_on_host(xenia_canary, "win32"));
        assert!(!profile_available_on_host(xenia_canary, "darwin"));
    }

    /// Xenia master is the one remaining Windows-only slug.
    #[test]
    fn xenia_master_unavailable_on_linux() {
        let profiles = load_profiles();
        let xenia = profiles
            .iter()
            .find(|p| p.name == "Xenia (Xbox 360)")
            .unwrap();
        assert!(!profile_available_on_host(xenia, "linux"));
        assert!(profile_available_on_host(xenia, "win32"));
    }

    #[test]
    fn xenia_edge_available_on_linux() {
        let profiles = load_profiles();
        let xenia_edge = profiles
            .iter()
            .find(|p| p.name == "Xenia Edge (Xbox 360)")
            .unwrap();
        assert!(profile_available_on_host(xenia_edge, "linux"));
    }

    #[test]
    fn windows_host_always_available_regardless_of_slug() {
        let p = profile("Xenia (Xbox 360)", &["xenia"], false);
        assert!(profile_available_on_host(&p, "win32"));
        assert!(!profile_available_on_host(&p, "linux"));
    }

    #[test]
    fn non_windows_only_profile_with_no_source_is_available_everywhere() {
        let p = profile("Pico-8", &["pico-8"], false);
        assert!(profile_available_on_host(&p, "linux"));
        assert!(profile_available_on_host(&p, "darwin"));
    }

    #[test]
    fn source_platforms_allowlist_gates_out_hosts_not_listed() {
        let mut p = profile("Some Emu", &["someemu"], false);
        p.source = Some(serde_json::json!({"platforms": ["darwin"]}));
        assert!(!profile_available_on_host(&p, "linux"));
        assert!(profile_available_on_host(&p, "darwin"));
    }

    // --- catalog integrity: asset selection keys ----------------------------

    /// Keys the catalog used to carry that no Rust, TypeScript or e2e code
    /// reads. They must not come back: an entry that relies on one of them
    /// silently falls back to the `*` wildcard on Windows.
    const DEAD_SOURCE_KEYS: [&str; 3] = ["windows_assets", "asset_name_regex", "launch_executable"];

    fn assert_no_dead_keys(profile_name: &str, value: &serde_json::Value) {
        match value {
            serde_json::Value::Object(obj) => {
                for (key, child) in obj {
                    assert!(
                        !DEAD_SOURCE_KEYS.contains(&key.as_str()),
                        "{profile_name} source still carries the dead key {key:?}"
                    );
                    assert_no_dead_keys(profile_name, child);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    assert_no_dead_keys(profile_name, item);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn no_embedded_source_carries_a_dead_asset_key() {
        for profile in load_profiles() {
            if let Some(source) = &profile.source {
                assert_no_dead_keys(&profile.name, source);
            }
        }
    }

    #[test]
    fn every_windows_release_source_has_a_top_level_asset_patterns() {
        for profile in load_profiles() {
            let Some(source) = profile.source.as_ref().and_then(|s| s.as_object()) else {
                continue;
            };
            let provider = source
                .get("provider")
                .and_then(|p| p.as_str())
                .unwrap_or("");
            if !matches!(provider, "github-release" | "github" | "gitea") {
                continue;
            }
            // Compat tools (Proton builds) are Linux-only by nature and ship
            // no Windows asset; everything else must pin one.
            if profile.is_compat_tool || !profile_available_on_host(profile, "win32") {
                continue;
            }
            let patterns = source
                .get("asset_patterns")
                .and_then(|p| p.as_array())
                .unwrap_or_else(|| {
                    panic!(
                        "{} has no top-level asset_patterns, so Windows falls back to '*'",
                        profile.name
                    )
                });
            assert!(
                !patterns.is_empty(),
                "{} has an empty top-level asset_patterns",
                profile.name
            );
        }
    }

    // --- catalog integrity: the win32 asset each entry resolves to -----------

    /// The embedded profile's source, resolved as a win32 host would see it.
    fn win32_source(profile_name: &str) -> crate::launch::source::SourceMap {
        let profile = load_profiles()
            .iter()
            .find(|p| p.name == profile_name)
            .unwrap_or_else(|| panic!("the catalog ships a {profile_name:?} profile"));
        let raw = profile
            .source
            .as_ref()
            .unwrap_or_else(|| panic!("{profile_name:?} has a source block"));
        crate::launch::source::resolve_source_for_host(raw, "win32").unwrap()
    }

    #[test]
    fn xenia_edge_linux_picks_the_appimage_with_or_without_a_version() {
        let profile = load_profiles()
            .iter()
            .find(|p| p.name == "Xenia Edge (Xbox 360)")
            .unwrap();
        let source = crate::launch::source::resolve_source_for_host(
            profile.source.as_ref().unwrap(),
            "linux",
        )
        .unwrap();
        for (names, expected) in [
            (
                &["xenia_edge_linux.AppImage", "xenia_edge_windows.zip"][..],
                "xenia_edge_linux.AppImage",
            ),
            (
                &[
                    "xenia_edge_20261128.1_linux.AppImage",
                    "xenia_edge_20261128.1_macos.dmg",
                    "xenia_edge_20261128.1_windows.zip",
                ][..],
                "xenia_edge_20261128.1_linux.AppImage",
            ),
        ] {
            let release = release_with(names);
            let asset = crate::launch::source::select_asset(&source, &release)
                .unwrap_or_else(|err| panic!("no Linux asset: {}", err.0));
            assert_eq!(asset.get("name").and_then(|n| n.as_str()), Some(expected));
        }
    }

    fn release_with(names: &[&str]) -> serde_json::Map<String, serde_json::Value> {
        let assets: Vec<serde_json::Value> = names
            .iter()
            .map(|name| {
                serde_json::json!({
                    "name": name,
                    "browser_download_url": format!("https://example.invalid/{name}"),
                })
            })
            .collect();
        match serde_json::json!({"tag_name": "v1", "assets": assets}) {
            serde_json::Value::Object(obj) => obj,
            _ => unreachable!(),
        }
    }

    #[test]
    fn embedded_sources_pick_the_windows_asset_from_real_release_listings() {
        let cases: [(&str, &[&str], &str); 10] = [
            (
                "DuckStation (Playstation 1)",
                &[
                    "DuckStation-arm64.AppImage",
                    "duckstation-mac-release.zip",
                    "duckstation-windows-arm64-installer.exe",
                    "duckstation-windows-arm64-release.zip",
                    "duckstation-windows-x64-installer.exe",
                    "duckstation-windows-x64-release-symbols.7z",
                    "duckstation-windows-x64-release.zip",
                    "duckstation-windows-x64-sse2-release.zip",
                    "DuckStation-x64.AppImage",
                ],
                "duckstation-windows-x64-release.zip",
            ),
            (
                "PCSX2 (Playstation 2)",
                &[
                    "pcsx2-v2.9.53-linux-appimage-x64-Qt.AppImage",
                    "pcsx2-v2.9.53-macos-Qt.tar.xz",
                    "pcsx2-v2.9.53-windows-x64-Qt-symbols.7z",
                    "pcsx2-v2.9.53-windows-x64-Qt.7z",
                ],
                "pcsx2-v2.9.53-windows-x64-Qt.7z",
            ),
            (
                "PPSSPP (Playstation Portable)",
                &[
                    "PPSSPP-v1.20.4-anylinux-x86_64.AppImage",
                    "PPSSPP-v1.20.4-Windows-ARM64.zip",
                    "PPSSPP-v1.20.4-Windows-x64.zip",
                    "PPSSPPSDL-macOS-v1.20.4.zip",
                ],
                "PPSSPP-v1.20.4-Windows-x64.zip",
            ),
            (
                "RPCS3 (Playstation 3)",
                &[
                    "rpcs3-v0.0.37-18146-ffeb16fe_win64_msvc.7z",
                    "rpcs3-v0.0.37-18146-ffeb16fe_win64_msvc.7z.sha256",
                ],
                "rpcs3-v0.0.37-18146-ffeb16fe_win64_msvc.7z",
            ),
            (
                "Azahar (Nintendo 3DS)",
                &[
                    "azahar-libretro-windows-x86_64-2126.1.1.zip",
                    "azahar-windows-msvc-2126.1.1-installer.exe",
                    "azahar-windows-msvc-2126.1.1.zip",
                    "azahar-windows-msys2-2126.1.1.zip",
                    "azahar-windows-mxe-2126.1.1.zip",
                    "azahar.AppImage",
                ],
                "azahar-windows-msvc-2126.1.1.zip",
            ),
            (
                "Xemu (Xbox)",
                &[
                    "xemu-0.8.136-dbg-windows-x86_64.zip",
                    "xemu-0.8.136-windows-arm64.zip",
                    "xemu-0.8.136-windows-x86_64-pdb.zip",
                    "xemu-0.8.136-windows-x86_64.zip",
                    "xemu-0.8.136-x86_64.AppImage",
                    "xemu-win-aarch64-release.zip",
                    "xemu-win-x86_64-release.zip",
                ],
                "xemu-win-x86_64-release.zip",
            ),
            (
                // A prerelease ships only the versioned names, so the second
                // pattern has to carry it without picking -dbg- or -pdb.
                "Xemu (Xbox)",
                &[
                    "xemu-0.8.136-49-gf9b14039e5-dbg-windows-x86_64.zip",
                    "xemu-0.8.136-49-gf9b14039e5-windows-arm64.zip",
                    "xemu-0.8.136-49-gf9b14039e5-windows-x86_64-pdb.zip",
                    "xemu-0.8.136-49-gf9b14039e5-windows-x86_64.zip",
                    "xemu-0.8.136-49-gf9b14039e5-x86_64.AppImage",
                ],
                "xemu-0.8.136-49-gf9b14039e5-windows-x86_64.zip",
            ),
            (
                "Xenia Canary (Xbox 360)",
                &["xenia_canary_linux.AppImage", "xenia_canary_windows.7z"],
                "xenia_canary_windows.7z",
            ),
            (
                "Xenia Edge (Xbox 360)",
                &[
                    "xenia_edge_linux.AppImage",
                    "xenia_edge_macos.dmg",
                    "xenia_edge_windows.zip",
                ],
                "xenia_edge_windows.zip",
            ),
            (
                // Since 2026-11 Edge puts the version in every asset name.
                "Xenia Edge (Xbox 360)",
                &[
                    "xenia_edge_20261128.1_linux.AppImage",
                    "xenia_edge_20261128.1_macos.dmg",
                    "xenia_edge_20261128.1_windows.zip",
                ],
                "xenia_edge_20261128.1_windows.zip",
            ),
        ];

        for (profile_name, asset_names, expected) in cases {
            let source = win32_source(profile_name);
            let release = release_with(asset_names);
            let asset = crate::launch::source::select_asset(&source, &release)
                .unwrap_or_else(|err| panic!("{profile_name} selected no asset: {}", err.0));
            assert_eq!(
                asset.get("name").and_then(|n| n.as_str()),
                Some(expected),
                "{profile_name} picked the wrong Windows asset"
            );
        }
    }
}

#[cfg(test)]
mod package_match_tests {
    use super::*;

    fn profile(name: &str, tokens: &[&str]) -> EmulatorProfile {
        EmulatorProfile {
            name: name.to_string(),
            match_tokens: tokens.iter().map(|t| t.to_lowercase()).collect(),
            args: format!("--{}", name.to_lowercase().replace(' ', "-")),
            ..Default::default()
        }
    }

    fn names(found: Option<&EmulatorProfile>) -> Option<&str> {
        found.map(|p| p.name.as_str())
    }

    #[test]
    fn a_single_token_match_wins_whatever_the_title() {
        let profiles = vec![
            profile("Alpha", &["alpha.exe"]),
            profile("Beta", &["beta.exe", "beta*.appimage"]),
        ];
        let cases = [
            (
                "Some Package",
                "/lib/games/Emulators/pkg/Beta.exe",
                Some("Beta"),
            ),
            (
                "Some Package",
                r"C:\lib\games\Emulators\pkg\BETA.EXE",
                Some("Beta"),
            ),
            ("x", "/pkg/Beta-1.2-x86_64.AppImage", Some("Beta")),
            ("x", "/pkg/alpha.exe", Some("Alpha")),
        ];
        for (title, exe, expected) in cases {
            assert_eq!(
                names(profile_for_package(title, exe, &profiles)),
                expected,
                "{exe}"
            );
        }
    }

    #[test]
    fn several_token_matches_prefer_the_profile_named_like_the_title() {
        let profiles = vec![
            profile("Xenia (Xbox 360)", &["xenia.exe"]),
            profile("Xenia Fork", &["xenia.exe"]),
        ];
        assert_eq!(
            names(profile_for_package("Xenia Fork", "/p/xenia.exe", &profiles)),
            Some("Xenia Fork")
        );
        assert_eq!(
            names(profile_for_package(
                "  xenia fork ",
                "/p/xenia.exe",
                &profiles
            )),
            Some("Xenia Fork"),
            "the title compare trims and ignores case"
        );
        assert_eq!(
            names(profile_for_package(
                "Something Else",
                "/p/xenia.exe",
                &profiles
            )),
            Some("Xenia (Xbox 360)"),
            "no title match: the first match in catalog order"
        );
    }

    #[test]
    fn no_token_match_is_none_even_when_the_title_names_a_profile() {
        let profiles = vec![profile("Alpha", &["alpha.exe"])];
        // The title alone never selects a profile (the reference matched on
        // the executable only); the caller falls back to the ROM title.
        assert_eq!(
            names(profile_for_package("Alpha", "/p/other.exe", &profiles)),
            None
        );
        assert_eq!(names(profile_for_package("Alpha", "", &profiles)), None);
    }

    #[test]
    fn a_stem_only_match_does_not_count() {
        // `profile_for_entry` also matches stems; the package matcher, like
        // `emulator_profile_for_game`, compares whole basenames only.
        let profiles = vec![profile("Alpha", &["alpha.exe"])];
        assert_eq!(
            names(profile_for_package("x", "/p/alpha.AppImage", &profiles)),
            None
        );
    }

    #[test]
    fn compat_tool_profiles_never_match() {
        let mut tool = profile("Proton", &["proton"]);
        tool.is_compat_tool = true;
        let profiles = vec![tool];
        assert_eq!(
            names(profile_for_package("Proton", "/p/proton", &profiles)),
            None
        );
    }

    #[test]
    fn the_embedded_catalog_matches_windows_and_linux_builds() {
        let profiles = load_profiles();
        let cases = [
            (
                "PCSX2",
                r"C:\lib\games\Emulators\pcsx2\pcsx2-qt.exe",
                "PCSX2 (Playstation 2)",
            ),
            (
                "PCSX2",
                "/lib/games/Emulators/pcsx2/pcsx2-v2.4.0-linux-appimage-x64-Qt.AppImage",
                "PCSX2 (Playstation 2)",
            ),
            (
                "Dolphin",
                r"C:\pkg\Dolphin-x64\Dolphin.exe",
                "Dolphin (GameCube, Wii)",
            ),
            ("Azahar", "/pkg/azahar.AppImage", "Azahar (Nintendo 3DS)"),
        ];
        for (title, exe, expected) in cases {
            assert_eq!(
                names(profile_for_package(title, exe, profiles)),
                Some(expected),
                "{exe}"
            );
        }
    }
}

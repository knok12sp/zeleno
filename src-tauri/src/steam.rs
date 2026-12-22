use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Read;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::model::*;
use crate::paths;
use crate::validate::validate_mod_ids;

pub const DAYZ_APP_ID: &str = "221100";
pub const STEAM_FLATPAK_ID: &str = "com.valvesoftware.Steam";
const MAX_MOD_FILE_BYTES: u64 = 64 * 1024;

// ---------------------------------------------------------------------------
// VDF (Valve KeyValues) parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum VdfValue {
    Str(String),
    Obj(BTreeMap<String, VdfValue>),
}

impl VdfValue {
    /// Case-insensitive key lookup (Valve's files are inconsistent about casing).
    pub fn get(&self, key: &str) -> Option<&VdfValue> {
        match self {
            VdfValue::Obj(map) => map.get(&key.to_ascii_lowercase()),
            VdfValue::Str(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            VdfValue::Str(s) => Some(s),
            VdfValue::Obj(_) => None,
        }
    }
}

enum Token {
    Open,
    Close,
    Text(String),
}

fn tokenize_vdf(text: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '/' && text_slice_starts_with_comment(&chars) {
            // Skip to end of line. Peekable clone is cheap enough for these small files.
            let mut look = chars.clone();
            look.next();
            look.next();
            chars = look;
            while let Some(&n) = chars.peek() {
                chars.next();
                if n == '\n' {
                    break;
                }
            }
        } else if c == '{' {
            chars.next();
            tokens.push(Token::Open);
        } else if c == '}' {
            chars.next();
            tokens.push(Token::Close);
        } else if c == '"' {
            chars.next();
            let mut value = String::new();
            let mut closed = false;
            while let Some(n) = chars.next() {
                if n == '\\' {
                    if let Some(escaped) = chars.next() {
                        value.push(escaped);
                    } else {
                        return Err("Unterminated escape in VDF string".into());
                    }
                } else if n == '"' {
                    closed = true;
                    break;
                } else {
                    value.push(n);
                }
            }
            if !closed {
                return Err("Unterminated string in VDF".into());
            }
            tokens.push(Token::Text(value));
        } else {
            let mut value = String::new();
            while let Some(&n) = chars.peek() {
                if n.is_whitespace() || n == '{' || n == '}' || n == '"' {
                    break;
                }
                value.push(n);
                chars.next();
            }
            tokens.push(Token::Text(value));
        }
    }
    Ok(tokens)
}

fn text_slice_starts_with_comment(chars: &std::iter::Peekable<std::str::Chars>) -> bool {
    let mut look = chars.clone();
    matches!((look.next(), look.next()), (Some('/'), Some('/')))
}

fn parse_vdf_object(tokens: &[Token], pos: &mut usize, expect_close: bool) -> Result<VdfValue, String> {
    let mut map = BTreeMap::new();
    loop {
        let Some(token) = tokens.get(*pos) else {
            if expect_close {
                return Err("Unexpected end of VDF: missing '}'".into());
            }
            break;
        };
        match token {
            Token::Close => {
                if expect_close {
                    *pos += 1;
                    break;
                }
                return Err("Unexpected '}' in VDF".into());
            }
            Token::Open => return Err("Unexpected '{' in VDF".into()),
            Token::Text(key) => {
                let key = key.to_ascii_lowercase();
                *pos += 1;
                match tokens.get(*pos) {
                    Some(Token::Text(value)) => {
                        map.insert(key, VdfValue::Str(value.clone()));
                        *pos += 1;
                    }
                    Some(Token::Open) => {
                        *pos += 1;
                        let obj = parse_vdf_object(tokens, pos, true)?;
                        map.insert(key, obj);
                    }
                    _ => return Err("Missing value for key in VDF".into()),
                }
            }
        }
    }
    Ok(VdfValue::Obj(map))
}

pub fn parse_vdf(text: &str) -> Result<VdfValue, String> {
    let tokens = tokenize_vdf(text)?;
    let mut pos = 0;
    let value = parse_vdf_object(&tokens, &mut pos, false)?;
    if pos != tokens.len() {
        return Err("Trailing data in VDF".into());
    }
    Ok(value)
}

/// Extracts library folder paths from a `libraryfolders.vdf` document.
pub fn library_paths(vdf: &VdfValue) -> Vec<String> {
    let container = vdf.get("libraryfolders").unwrap_or(vdf);
    let VdfValue::Obj(map) = container else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for value in map.values() {
        let path = match value {
            VdfValue::Str(s) => Some(s.clone()),
            VdfValue::Obj(_) => value.get("path").and_then(|v| v.as_str()).map(str::to_string),
        };
        if let Some(path) = path {
            let path = path.trim();
            if path.starts_with('/') && !path.contains('\0') {
                out.push(path.to_string());
            }
        }
    }
    out
}

/// Reads `installdir` from `appmanifest_221100.acf`. Only a single safe path component
/// is accepted so a malformed manifest can never point outside `steamapps/common`.
pub fn manifest_install_dir(vdf: &VdfValue) -> Option<String> {
    let app = vdf.get("AppState").unwrap_or(vdf);
    let dir = app.get("installdir")?.as_str()?.trim();
    if dir.is_empty()
        || dir == "."
        || dir == ".."
        || dir.contains('/')
        || dir.contains('\\')
        || dir.contains('\0')
    {
        return None;
    }
    Some(dir.to_string())
}

// ---------------------------------------------------------------------------
// Compact mod link names
// ---------------------------------------------------------------------------

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `1564026768` -> `"@kCc5XQ"`: the Workshop ID as a little-endian u32, base64'd without
/// padding, with `/`→`-` and `+`→`_` swapped (the encoding DayZ launchers on Windows use).
/// Keeping the link short matters: long `-mod=` strings break Steam's launch handoff.
pub fn compact_mod_name(id: u32) -> String {
    let bytes = id.to_le_bytes();
    let mut out = String::from("@");
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i] as u32;
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64[((n >> 18) & 63) as usize] as char);
        out.push(BASE64[((n >> 12) & 63) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(BASE64[((n >> 6) & 63) as usize] as char);
        }
        if i + 2 < bytes.len() {
            out.push(BASE64[(n & 63) as usize] as char);
        }
        i += 3;
    }
    out.replace('/', "-").replace('+', "_")
}

// ---------------------------------------------------------------------------
// Mod links
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedMods {
    pub link_names: Vec<String>,
    pub created: usize,
}

/// Creates `@<encoded>` symlinks in the DayZ folder for each installed Workshop mod.
/// Idempotent; repoints existing symlinks; refuses to overwrite real files or folders.
pub fn prepare_mod_links(
    dayz_dir: &Path,
    workshop_dir: &Path,
    mod_ids: &[u32],
) -> Result<PreparedMods, String> {
    let ids = validate_mod_ids(mod_ids)?;
    let dayz_canon = fs::canonicalize(dayz_dir)
        .map_err(|e| format!("DayZ folder is not accessible ({}): {e}", dayz_dir.display()))?;
    let workshop_canon = fs::canonicalize(workshop_dir)
        .map_err(|e| format!("Workshop folder is not accessible ({}): {e}", workshop_dir.display()))?;
    if !dayz_canon.is_dir() || !workshop_canon.is_dir() {
        return Err("DayZ and Workshop paths must be folders".into());
    }
    if ids.is_empty() {
        return Ok(PreparedMods { link_names: Vec::new(), created: 0 });
    }

    let workshop_abs = workshop_canon.clone();
    let missing: Vec<u32> = ids
        .iter()
        .copied()
        .filter(|id| !workshop_abs.join(id.to_string()).is_dir())
        .collect();
    if !missing.is_empty() {
        let list = missing
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "Missing {} Workshop mod(s): {list}. Subscribe to them in Steam, then re-scan.",
            missing.len()
        ));
    }

    let mut link_names = Vec::with_capacity(ids.len());
    let mut created = 0usize;
    for id in ids {
        let target = workshop_abs.join(id.to_string());
        let target_canon = fs::canonicalize(&target)
            .map_err(|e| format!("Mod folder {id} is not accessible: {e}"))?;
        if !target_canon.starts_with(&workshop_canon) {
            return Err(format!("Mod folder {id} points outside the Workshop directory"));
        }
        let link_name = compact_mod_name(id);
        let link_path = dayz_canon.join(&link_name);
        match fs::symlink_metadata(&link_path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let existing = fs::read_link(&link_path).unwrap_or_default();
                if existing != target {
                    fs::remove_file(&link_path)
                        .map_err(|e| format!("Could not replace mod link {link_name}: {e}"))?;
                    symlink(&target, &link_path)
                        .map_err(|e| format!("Could not create mod link {link_name}: {e}"))?;
                    created += 1;
                }
            }
            Ok(_) => {
                return Err(format!(
                    "Cannot link mod {id}: {} already exists and is not a symlink. Move it away and try again.",
                    link_path.display()
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                symlink(&target, &link_path)
                    .map_err(|e| format!("Could not create mod link {link_name}: {e}"))?;
                created += 1;
            }
            Err(e) => return Err(format!("Could not inspect mod link {link_name}: {e}")),
        }
        link_names.push(link_name);
    }
    Ok(PreparedMods { link_names, created })
}

// ---------------------------------------------------------------------------
// Installed mods
// ---------------------------------------------------------------------------

pub fn parse_meta_name(content: &str) -> Option<String> {
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "name" {
            continue;
        }
        let value = value.trim().trim_end_matches(';').trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value)
            .trim();
        if !value.is_empty() {
            let mut name = value.chars().take(120).collect::<String>();
            if value.chars().count() > 120 {
                name.push('…');
            }
            return Some(name);
        }
    }
    None
}

pub fn read_installed_mods(workshop_dir: &Path) -> Vec<InstalledMod> {
    let mut mods = Vec::new();
    let Ok(entries) = fs::read_dir(workshop_dir) else {
        return mods;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let Ok(id) = name.parse::<u32>() else {
            continue;
        };
        if id == 0 {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let meta_name = fs::File::open(path.join("meta.cpp"))
            .ok()
            .and_then(|file| {
                let mut buf = String::new();
                file.take(MAX_MOD_FILE_BYTES).read_to_string(&mut buf).ok().map(|_| buf)
            })
            .and_then(|content| parse_meta_name(&content));
        mods.push(InstalledMod {
            id,
            name: meta_name,
            path: paths::path_string(&path),
        });
        if mods.len() >= 5000 {
            break;
        }
    }
    mods.sort_by(|a, b| {
        let an = a.name.as_deref().unwrap_or("").to_lowercase();
        let bn = b.name.as_deref().unwrap_or("").to_lowercase();
        a.name
            .is_none()
            .cmp(&b.name.is_none())
            .then(an.cmp(&bn))
            .then(a.id.cmp(&b.id))
    });
    mods
}

// ---------------------------------------------------------------------------
// Steam / DayZ discovery
// ---------------------------------------------------------------------------

pub fn which(binary: &str, path_var: &str) -> Option<String> {
    for dir in path_var.split(':') {
        if dir.is_empty() {
            continue;
        }
        let candidate = Path::new(dir).join(binary);
        let Ok(meta) = fs::metadata(&candidate) else {
            continue;
        };
        if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
            return Some(paths::path_string(&candidate));
        }
    }
    None
}

fn flatpak_app_installed() -> bool {
    Command::new("flatpak")
        .args(["info", STEAM_FLATPAK_ID])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn detect_dayz_dir(library: &Path) -> Option<PathBuf> {
    let manifest_path = library.join("steamapps").join("appmanifest_221100.acf");
    if let Ok(text) = fs::read_to_string(&manifest_path) {
        if let Ok(vdf) = parse_vdf(&text) {
            if let Some(install_dir) = manifest_install_dir(&vdf) {
                let dir = library.join("steamapps").join("common").join(install_dir);
                if dir.is_dir() {
                    return Some(dir);
                }
            }
        }
    }
    let fallback = library.join("steamapps").join("common").join("DayZ");
    if fallback.is_dir() {
        Some(fallback)
    } else {
        None
    }
}

fn workshop_dir_in(library: &Path) -> Option<PathBuf> {
    let dir = library
        .join("steamapps")
        .join("workshop")
        .join("content")
        .join(DAYZ_APP_ID);
    if dir.is_dir() {
        Some(dir)
    } else {
        None
    }
}

fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn dedupe_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in paths {
        let canon = canonical_or_self(&path);
        if seen.insert(canon.clone()) {
            out.push(canon);
        }
    }
    out
}

fn candidate_roots(
    settings: &Settings,
    home: &Path,
    xdg_data: Option<&Path>,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(root) = &settings.steam_root {
        let path = PathBuf::from(root);
        if path.is_absolute() && path.is_dir() {
            candidates.push(path);
        }
    }
    let data_home = xdg_data
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    for path in [
        data_home.join("Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        home.join("snap/steam/common/.local/share/Steam"),
    ] {
        if path.is_dir() {
            candidates.push(path);
        }
    }
    dedupe_paths(candidates)
}

fn expand_libraries(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for root in roots {
        candidates.push(root.clone());
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(&vdf_path) {
            if let Ok(vdf) = parse_vdf(&text) {
                for path in library_paths(&vdf) {
                    let path = PathBuf::from(path);
                    if path.is_dir() {
                        candidates.push(path);
                    }
                }
            }
        }
    }
    dedupe_paths(candidates)
}

fn proton_versions_in(roots: &[PathBuf], libraries: &[PathBuf]) -> Vec<String> {
    let mut found = HashSet::new();
    for lib in libraries {
        let common = lib.join("steamapps").join("common");
        if let Ok(entries) = fs::read_dir(&common) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("Proton") && entry.path().is_dir() {
                    found.insert(name);
                }
            }
        }
    }
    for root in roots {
        let dir = root.join("compatibilitytools.d");
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if entry.path().is_dir() {
                    found.insert(name);
                }
            }
        }
    }
    let mut list: Vec<String> = found.into_iter().collect();
    list.sort();
    list
}

pub fn discover_in(
    settings: &Settings,
    home: &Path,
    xdg_data: Option<&Path>,
    path_var: &str,
    flatpak_app_installed: bool,
) -> EnvironmentInfo {
    let roots = candidate_roots(settings, home, xdg_data);
    let libraries_paths = expand_libraries(&roots);

    let mut libraries = Vec::new();
    for lib in &libraries_paths {
        let dayz = detect_dayz_dir(lib);
        let workshop = workshop_dir_in(lib);
        libraries.push(SteamLibrary {
            path: paths::path_string(lib),
            dayz_dir: dayz.as_deref().map(paths::path_string),
            workshop_dir: workshop.as_deref().map(paths::path_string),
        });
    }

    let dayz_dir = libraries.iter().find_map(|l| l.dayz_dir.clone());
    let workshop_dir = libraries
        .iter()
        .find(|l| l.dayz_dir.is_some() && l.dayz_dir == dayz_dir && l.workshop_dir.is_some())
        .or_else(|| libraries.iter().find(|l| l.workshop_dir.is_some()))
        .and_then(|l| l.workshop_dir.clone());

    let installed_mods = workshop_dir
        .as_deref()
        .map(|dir| read_installed_mods(Path::new(dir)))
        .unwrap_or_default();
    let proton_versions = proton_versions_in(&roots, &libraries_paths);

    let native = which("steam", path_var);
    let flatpak_bin = which("flatpak", path_var);
    let flatpak_ok = flatpak_bin.is_some() && flatpak_app_installed;
    let (launcher, steam_binary) = match settings.launcher {
        LauncherKind::Native => match native {
            Some(bin) => ("native", Some(bin)),
            None => ("none", None),
        },
        LauncherKind::Flatpak => {
            if flatpak_ok {
                ("flatpak", flatpak_bin)
            } else {
                ("none", None)
            }
        }
        LauncherKind::Auto => {
            if let Some(bin) = native {
                ("native", Some(bin))
            } else if flatpak_ok {
                ("flatpak", flatpak_bin)
            } else {
                ("none", None)
            }
        }
    };

    let config_path = paths::config_dir()
        .map(|p| paths::path_string(&p.join("settings.json")))
        .unwrap_or_else(|_| "~/.config/zeleno/settings.json".into());
    let cache_path = paths::cache_dir()
        .map(|p| paths::path_string(&p.join("servers.json")))
        .unwrap_or_else(|_| "~/.cache/zeleno/servers.json".into());

    let mut diagnostics = Vec::new();

    if let Some(custom) = &settings.steam_root {
        if !(Path::new(custom).is_absolute() && Path::new(custom).is_dir()) {
            diagnostics.push(Diagnostic {
                label: "Custom Steam root".into(),
                status: "error".into(),
                detail: format!("{custom} is not an existing folder; the override is ignored."),
            });
        }
    }

    if roots.is_empty() {
        diagnostics.push(Diagnostic {
            label: "Steam data".into(),
            status: "error".into(),
            detail: "No Steam folder found in the usual locations. Set a custom Steam root below."
                .into(),
        });
    } else {
        diagnostics.push(Diagnostic {
            label: "Steam data".into(),
            status: "ok".into(),
            detail: format!(
                "Found {} Steam folder(s) and {} librar{}.",
                roots.len(),
                libraries.len(),
                if libraries.len() == 1 { "y" } else { "ies" }
            ),
        });
    }

    match &dayz_dir {
        Some(dir) => diagnostics.push(Diagnostic {
            label: "DayZ installation".into(),
            status: "ok".into(),
            detail: format!("Installed at {dir}"),
        }),
        None => diagnostics.push(Diagnostic {
            label: "DayZ installation".into(),
            status: "error".into(),
            detail: format!(
                "Not found in {} Steam librar{}. Install DayZ (app 221100) or set the Steam root.",
                libraries.len(),
                if libraries.len() == 1 { "y" } else { "ies" }
            ),
        }),
    }

    match &workshop_dir {
        Some(dir) => diagnostics.push(Diagnostic {
            label: "Workshop content".into(),
            status: "ok".into(),
            detail: format!("{} installed mod(s) in {dir}", installed_mods.len()),
        }),
        None => diagnostics.push(Diagnostic {
            label: "Workshop content".into(),
            status: "warn".into(),
            detail: "No Workshop folder found (steamapps/workshop/content/221100). Subscribe to a mod in Steam once, then re-scan.".into(),
        }),
    }

    match (launcher, &steam_binary) {
        ("native", Some(bin)) => diagnostics.push(Diagnostic {
            label: "Steam launcher".into(),
            status: "ok".into(),
            detail: format!("Native Steam ({bin})"),
        }),
        ("flatpak", Some(bin)) => diagnostics.push(Diagnostic {
            label: "Steam launcher".into(),
            status: "ok".into(),
            detail: format!("Flatpak Steam via {bin}"),
        }),
        _ => diagnostics.push(Diagnostic {
            label: "Steam launcher".into(),
            status: "error".into(),
            detail: "No usable Steam launcher found. Install Steam or pick another launcher option."
                .into(),
        }),
    }

    diagnostics.push(Diagnostic {
        label: "Proton".into(),
        status: if proton_versions.is_empty() { "warn" } else { "ok" }.into(),
        detail: if proton_versions.is_empty() {
            "No Proton builds found. DayZ on Linux needs Proton (Proton Experimental or GE-Proton)."
                .into()
        } else {
            format!("{}: {}", proton_versions.len(), proton_versions.join(", "))
        },
    });

    EnvironmentInfo {
        steam_roots: roots.iter().map(|p| paths::path_string(p)).collect(),
        libraries,
        dayz_dir,
        workshop_dir,
        launcher: launcher.to_string(),
        steam_binary,
        proton_versions,
        installed_mods,
        diagnostics,
        config_path,
        cache_path,
    }
}

pub fn discover(settings: &Settings) -> EnvironmentInfo {
    let home = paths::home_dir().unwrap_or_else(|_| PathBuf::from("/nonexistent"));
    let xdg_data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let path_var = std::env::var("PATH").unwrap_or_default();
    let flatpak_ok = which("flatpak", &path_var).is_some() && flatpak_app_installed();
    discover_in(settings, &home, xdg_data.as_deref(), &path_var, flatpak_ok)
}

// ---------------------------------------------------------------------------
// Launching
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
}

/// Builds the exact process invocation for the resolved launcher. `game_args` already
/// starts with `-applaunch 221100 ...`.
pub fn launch_spec(
    launcher: &str,
    binary: Option<&str>,
    game_args: &[String],
) -> Result<LaunchSpec, String> {
    let binary = binary.map(str::trim).filter(|b| !b.is_empty());
    match launcher {
        "native" => {
            let program = binary.ok_or_else(|| "No Steam executable was found".to_string())?;
            if !Path::new(program).is_absolute() {
                return Err("Steam executable path is not absolute".into());
            }
            Ok(LaunchSpec { program: program.to_string(), args: game_args.to_vec() })
        }
        "flatpak" => {
            let program = binary.ok_or_else(|| "Flatpak was not found".to_string())?;
            if !Path::new(program).is_absolute() {
                return Err("Flatpak path is not absolute".into());
            }
            let mut args = vec!["run".to_string(), STEAM_FLATPAK_ID.to_string()];
            args.extend_from_slice(game_args);
            Ok(LaunchSpec { program: program.to_string(), args })
        }
        _ => Err("No Steam launcher is available. Install Steam or pick a launcher in Settings."
            .into()),
    }
}

pub fn spawn_launch(spec: &LaunchSpec) -> Result<(), String> {
    Command::new(&spec.program)
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not start {}: {e}", spec.program))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY_FOLDERS: &str = r#"
"libraryfolders"
{
    "0"
    {
        "path"        "/home/player/.local/share/Steam"
        "label"       ""
        "contentid"   "123"
        "totalsize"   "0"
        "apps"
        {
            "221100"    "51234567890"
        }
    }
    "1"
    {
        "path"        "/mnt/games/SteamLibrary"
        "apps"
        {
            "221100"    "51234567890"
        }
    }
}
"#;

    const APPMANIFEST: &str = r#"
"AppState"
{
    "appid"        "221100"
    "name"         "DayZ"
    "installdir"   "DayZ"
    "StateFlags"   "4"
}
"#;

    #[test]
    fn parses_library_folders() {
        let vdf = parse_vdf(LIBRARY_FOLDERS).unwrap();
        let paths = library_paths(&vdf);
        assert_eq!(
            paths,
            vec![
                "/home/player/.local/share/Steam".to_string(),
                "/mnt/games/SteamLibrary".to_string()
            ]
        );
    }

    #[test]
    fn parses_old_style_library_folders_and_comments() {
        let text = r#"
// comment line
"LibraryFolders"
{
    "TimeNextStatsReport" "12345"
    "ContentStatsID" "-42"
    "1" "/games/SteamLibrary"
}
"#;
        let vdf = parse_vdf(text).unwrap();
        assert_eq!(library_paths(&vdf), vec!["/games/SteamLibrary".to_string()]);
    }

    #[test]
    fn parses_appmanifest_and_rejects_unsafe_installdir() {
        let vdf = parse_vdf(APPMANIFEST).unwrap();
        assert_eq!(manifest_install_dir(&vdf).as_deref(), Some("DayZ"));
        let evil = parse_vdf("\"AppState\" { \"installdir\" \"../../etc\" }").unwrap();
        assert_eq!(manifest_install_dir(&evil), None);
        let slash = parse_vdf("\"AppState\" { \"installdir\" \"a/b\" }").unwrap();
        assert_eq!(manifest_install_dir(&slash), None);
    }

    #[test]
    fn rejects_malformed_vdf() {
        assert!(parse_vdf("\"a\" { \"b\" \"c\"").is_err());
        assert!(parse_vdf("\"a\" { \"b\" }").is_err());
        assert!(parse_vdf("\"a\" \"unterminated").is_err());
        assert!(parse_vdf("\"a\" \"b\" }").is_err());
    }

    #[test]
    fn compact_names_match_known_vectors() {
        assert_eq!(compact_mod_name(1_564_026_768), "@kCc5XQ");
        assert_eq!(compact_mod_name(1_559_212_036), "@BLDvXA");
        assert!(compact_mod_name(u32::MAX).len() <= 7);
        assert_eq!(compact_mod_name(1).len(), 7); // "@" + 6 chars for 4 bytes
    }

    #[test]
    fn meta_name_parser() {
        assert_eq!(
            parse_meta_name("class CfgPatches {};\nname = \"Community Framework\";\n"),
            Some("Community Framework".into())
        );
        assert_eq!(parse_meta_name("author = \"x\";\nname = \"\";"), None);
        assert_eq!(parse_meta_name("name = BareName;"), Some("BareName".into()));
        assert_eq!(parse_meta_name("name_extra = \"no\";"), None);
    }

    #[test]
    fn prepare_links_is_idempotent_and_safe() {
        let tmp = tempfile::tempdir().unwrap();
        let dayz = tmp.path().join("DayZ");
        let workshop = tmp.path().join("workshop");
        fs::create_dir_all(&dayz).unwrap();
        fs::create_dir_all(workshop.join("123")).unwrap();
        fs::write(workshop.join("123").join("meta.cpp"), "name = \"Test Mod\";").unwrap();

        let first = prepare_mod_links(&dayz, &workshop, &[123, 123]).unwrap();
        assert_eq!(first.link_names, vec![compact_mod_name(123)]);
        assert_eq!(first.created, 1);
        let link = dayz.join(compact_mod_name(123));
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_link(&link).unwrap(), workshop.join("123"));
        assert!(fs::read_to_string(link.join("meta.cpp")).is_ok());

        let second = prepare_mod_links(&dayz, &workshop, &[123]).unwrap();
        assert_eq!(second.created, 0);

        // Repoints a stale symlink instead of failing.
        fs::create_dir_all(workshop.join("456")).unwrap();
        let link2 = dayz.join(compact_mod_name(123));
        fs::remove_file(&link2).unwrap();
        symlink(workshop.join("456"), &link2).unwrap();
        let repaired = prepare_mod_links(&dayz, &workshop, &[123]).unwrap();
        assert_eq!(repaired.created, 1);
        assert_eq!(fs::read_link(&link2).unwrap(), workshop.join("123"));
    }

    #[test]
    fn prepare_links_rejects_conflicts_and_missing_mods() {
        let tmp = tempfile::tempdir().unwrap();
        let dayz = tmp.path().join("DayZ");
        let workshop = tmp.path().join("workshop");
        fs::create_dir_all(&dayz).unwrap();
        fs::create_dir_all(workshop.join("123")).unwrap();

        // Missing mods are collected into one error.
        let err = prepare_mod_links(&dayz, &workshop, &[123, 999, 1000]).unwrap_err();
        assert!(err.contains("999") && err.contains("1000") && err.contains("2"));

        // A real directory in the DayZ folder is never overwritten.
        fs::create_dir(dayz.join(compact_mod_name(123))).unwrap();
        let err = prepare_mod_links(&dayz, &workshop, &[123]).unwrap_err();
        assert!(err.contains("not a symlink"));

        // A Workshop entry that escapes the Workshop directory is rejected.
        let tmp2 = tempfile::tempdir().unwrap();
        let dayz2 = tmp2.path().join("DayZ");
        let workshop2 = tmp2.path().join("workshop");
        let outside = tmp2.path().join("outside");
        fs::create_dir_all(&dayz2).unwrap();
        fs::create_dir_all(&workshop2).unwrap();
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, workshop2.join("777")).unwrap();
        let err = prepare_mod_links(&dayz2, &workshop2, &[777]).unwrap_err();
        assert!(err.contains("outside the Workshop directory"), "{err}");
    }

    #[test]
    fn installed_mods_scan_reads_meta_names() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("123")).unwrap();
        fs::write(tmp.path().join("123/meta.cpp"), "name = \"My Mod\";").unwrap();
        fs::create_dir_all(tmp.path().join("456")).unwrap();
        fs::write(tmp.path().join("not-an-id"), "").unwrap();
        fs::create_dir_all(tmp.path().join("0")).unwrap();
        let mods = read_installed_mods(tmp.path());
        assert_eq!(mods.len(), 2);
        assert_eq!(mods[0].id, 123);
        assert_eq!(mods[0].name.as_deref(), Some("My Mod"));
        assert_eq!(mods[1].id, 456);
        assert_eq!(mods[1].name, None);
    }

    fn make_fake_home(tmp: &Path) -> (PathBuf, PathBuf) {
        let steam = tmp.join(".local/share/Steam");
        fs::create_dir_all(steam.join("steamapps/common/DayZ")).unwrap();
        fs::create_dir_all(steam.join("steamapps/workshop/content/221100/123")).unwrap();
        fs::write(
            steam.join("steamapps/appmanifest_221100.acf"),
            APPMANIFEST,
        )
        .unwrap();
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            "libraryfolders\n{\n \"0\" { \"path\" \"/nonexistent/nowhere\" }\n}\n",
        )
        .unwrap();
        let bin = tmp.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let steam_bin = bin.join("steam");
        fs::write(&steam_bin, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&steam_bin, fs::Permissions::from_mode(0o755)).unwrap();
        (steam, bin)
    }

    #[test]
    fn discovers_native_steam_and_dayz_in_fake_home() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let (steam, bin) = make_fake_home(home);
        let path_var = bin.to_string_lossy().into_owned();
        let env = discover_in(&Settings::default(), home, None, &path_var, false);
        assert_eq!(env.launcher, "native");
        assert_eq!(env.steam_binary.as_deref(), Some(bin.join("steam").to_str().unwrap()));
        assert_eq!(env.dayz_dir.as_deref(), Some(steam.join("steamapps/common/DayZ").to_str().unwrap()));
        assert_eq!(
            env.workshop_dir.as_deref(),
            Some(steam.join("steamapps/workshop/content/221100").to_str().unwrap())
        );
        assert_eq!(env.installed_mods.len(), 1);
        assert_eq!(env.installed_mods[0].id, 123);
        assert!(env.diagnostics.iter().any(|d| d.label == "DayZ installation" && d.status == "ok"));
    }

    #[test]
    fn custom_steam_root_override_and_missing_environment() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let custom = tmp.path().join("custom/Steam");
        fs::create_dir_all(custom.join("steamapps/common/DayZ")).unwrap();
        fs::create_dir_all(custom.join("steamapps/workshop/content/221100/321")).unwrap();
        fs::write(custom.join("steamapps/appmanifest_221100.acf"), APPMANIFEST).unwrap();
        let settings = Settings {
            steam_root: Some(custom.to_string_lossy().into_owned()),
            ..Settings::default()
        };
        let env = discover_in(&settings, &home, None, "", false);
        assert_eq!(env.dayz_dir.as_deref(), Some(custom.join("steamapps/common/DayZ").to_str().unwrap()));
        assert_eq!(env.installed_mods[0].id, 321);
        assert_eq!(env.launcher, "none");

        let empty_home = tmp.path().join("empty-home");
        fs::create_dir_all(&empty_home).unwrap();
        let env = discover_in(&Settings::default(), &empty_home, None, "", false);
        assert!(env.dayz_dir.is_none());
        assert!(env.workshop_dir.is_none());
        assert!(env.installed_mods.is_empty());
        assert_eq!(env.launcher, "none");
        assert!(env.diagnostics.iter().any(|d| d.label == "DayZ installation" && d.status == "error"));

        let bad_override = Settings {
            steam_root: Some("/definitely/not/here".into()),
            ..Settings::default()
        };
        let env = discover_in(&bad_override, &empty_home, None, "", false);
        assert!(env.diagnostics.iter().any(|d| d.label == "Custom Steam root" && d.status == "error"));
    }

    #[test]
    fn second_library_with_renamed_dayz_folder_is_found() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let primary = home.join(".local/share/Steam");
        fs::create_dir_all(primary.join("steamapps")).unwrap();
        let second = tmp.path().join("SecondLibrary");
        fs::create_dir_all(second.join("steamapps/common/DayZRenamed")).unwrap();
        fs::write(
            second.join("steamapps/appmanifest_221100.acf"),
            "\"AppState\" { \"appid\" \"221100\" \"installdir\" \"DayZRenamed\" }",
        )
        .unwrap();
        let escaped = second.to_string_lossy().replace('\\', "\\\\");
        fs::write(
            primary.join("steamapps/libraryfolders.vdf"),
            format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}", primary.display(), escaped),
        )
        .unwrap();
        let env = discover_in(&Settings::default(), &home, None, "", false);
        assert_eq!(
            env.dayz_dir.as_deref(),
            Some(second.join("steamapps/common/DayZRenamed").to_str().unwrap())
        );
        assert!(!env.libraries.is_empty());
    }

    #[test]
    fn launch_spec_native_and_flatpak() {
        let args = vec!["-applaunch".to_string(), "221100".to_string()];
        let native = launch_spec("native", Some("/usr/bin/steam"), &args).unwrap();
        assert_eq!(native.program, "/usr/bin/steam");
        assert_eq!(native.args, args);
        let flatpak = launch_spec("flatpak", Some("/usr/bin/flatpak"), &args).unwrap();
        assert_eq!(flatpak.program, "/usr/bin/flatpak");
        assert_eq!(flatpak.args[0..2], ["run".to_string(), STEAM_FLATPAK_ID.to_string()]);
        assert_eq!(&flatpak.args[2..], &args[..]);
        assert!(launch_spec("none", None, &args).is_err());
        assert!(launch_spec("native", None, &args).is_err());
        assert!(launch_spec("native", Some("steam"), &args).is_err());
    }
}

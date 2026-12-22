use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use reqwest::Client;
use serde::Deserialize;
use tauri::State;

use crate::a2s::query_a2s;
use crate::dzsa::{self, SERVERS_URL};
use crate::model::*;
use crate::paths;
use crate::steam;
use crate::validate::{self, JoinInputs};
use crate::workshop::{self, ModStatus, SubscribeResult};

pub struct AppState {
    pub client: Client,
}

fn settings_path() -> Result<PathBuf, String> {
    Ok(paths::config_dir()?.join("settings.json"))
}

fn cache_path() -> Result<PathBuf, String> {
    Ok(paths::cache_dir()?.join("servers.json"))
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create folder {}: {e}", parent.display()))?;
    }
    let mut tmp_os = path.as_os_str().to_owned();
    tmp_os.push(".tmp");
    let tmp = PathBuf::from(tmp_os);
    fs::write(&tmp, data).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("Could not finalize {}: {e}", path.display()))
}

pub fn load_settings_from(path: &Path) -> Settings {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_settings_to(path: &Path, settings: Settings) -> Result<Settings, String> {
    let clean = validate::validate_settings(&settings)?;
    if let Some(root) = &clean.steam_root {
        let path = Path::new(root);
        if !path.is_dir() {
            return Err(format!("Steam root {root} does not exist or is not a folder"));
        }
    }
    let data = serde_json::to_vec_pretty(&clean).map_err(|e| format!("Could not encode settings: {e}"))?;
    write_atomic(path, &data)?;
    Ok(clean)
}

fn load_settings() -> Result<Settings, String> {
    Ok(load_settings_from(&settings_path()?))
}

#[tauri::command]
pub fn get_settings() -> Settings {
    load_settings().unwrap_or_default()
}

#[tauri::command]
pub fn save_settings(settings: Settings) -> Result<Settings, String> {
    save_settings_to(&settings_path()?, settings)
}

#[tauri::command]
pub fn detect_environment() -> EnvironmentInfo {
    steam::discover(&get_settings())
}

#[tauri::command]
pub async fn fetch_servers(state: State<'_, AppState>, force: bool) -> Result<ServerList, String> {
    let cache = cache_path().ok();
    dzsa::fetch_servers(&state.client, SERVERS_URL, force, cache.as_deref(), dzsa::now_unix()).await
}

#[tauri::command]
pub async fn query_server(ip: String, query_port: u16) -> Result<LiveServer, String> {
    let host = validate::validate_host(&ip)?;
    let port = validate::validate_port(query_port)?;
    tauri::async_runtime::spawn_blocking(move || {
        query_a2s(&host, port, Duration::from_millis(1500))
    })
    .await
    .map_err(|e| format!("Server query task failed: {e}"))?
}

fn open_with_xdg(target: &str) -> Result<(), String> {
    let xdg = steam::which("xdg-open", &std::env::var("PATH").unwrap_or_default())
        .ok_or_else(|| "xdg-open was not found; install xdg-utils".to_string())?;
    Command::new(xdg)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open {target}: {e}"))
}

#[tauri::command]
pub fn open_mod_page(workshop_id: u32) -> Result<(), String> {
    if workshop_id == 0 {
        return Err("Workshop ID must be non-zero".into());
    }
    open_with_xdg(&format!("steam://url/CommunityFilePage/{workshop_id}"))
}

const MOD_PAGE_SPACING: Duration = Duration::from_millis(400);

fn open_pages_with<F: FnMut(u32) -> Result<(), String>>(
    workshop_ids: &[u32],
    delay: Duration,
    mut open: F,
) -> Result<usize, String> {
    let ids = validate::validate_mod_ids(workshop_ids)?;
    for (index, id) in ids.iter().enumerate() {
        if index > 0 && !delay.is_zero() {
            std::thread::sleep(delay);
        }
        open(*id)?;
    }
    Ok(ids.len())
}

/// Opens one Steam Workshop page per missing mod, spaced out so the Steam client
/// opens a tab for each instead of dropping them. The user still presses Subscribe
/// in Steam; subscribing from outside Steam would need the proprietary SDK.
#[tauri::command]
pub async fn open_mod_pages(workshop_ids: Vec<u32>) -> Result<usize, String> {
    let ids = validate::validate_mod_ids(&workshop_ids)?;
    if ids.is_empty() {
        return Ok(0);
    }
    let xdg = steam::which("xdg-open", &std::env::var("PATH").unwrap_or_default())
        .ok_or_else(|| "xdg-open was not found; install xdg-utils".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        open_pages_with(&ids, MOD_PAGE_SPACING, |id| {
            Command::new(&xdg)
                .arg(format!("steam://url/CommunityFilePage/{id}"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Could not open the Steam Workshop page for {id}: {e}"))
        })
    })
    .await
    .map_err(|e| format!("Workshop page task failed: {e}"))?
}

/// Subscribes to Workshop items through the Steam client (UGC API), which makes
/// Steam download them just like pressing Subscribe on each page.
#[tauri::command]
pub async fn subscribe_mods(workshop_ids: Vec<u32>) -> Result<SubscribeResult, String> {
    let ids = validate::validate_mod_ids(&workshop_ids)?;
    tauri::async_runtime::spawn_blocking(move || workshop::subscribe(&ids))
        .await
        .map_err(|e| format!("Steam subscription task failed: {e}"))?
}

/// Reports Steam's subscription and download state for Workshop items.
#[tauri::command]
pub async fn mod_statuses(workshop_ids: Vec<u32>) -> Result<Vec<ModStatus>, String> {
    let ids = validate::validate_mod_ids(&workshop_ids)?;
    tauri::async_runtime::spawn_blocking(move || workshop::statuses(&ids))
        .await
        .map_err(|e| format!("Steam status task failed: {e}"))?
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FolderKind {
    Dayz,
    Workshop,
    Config,
    Cache,
}

#[tauri::command]
pub fn open_folder(kind: FolderKind) -> Result<(), String> {
    let path = match kind {
        FolderKind::Dayz => {
            let env = steam::discover(&load_settings()?);
            env.dayz_dir
                .map(PathBuf::from)
                .ok_or_else(|| "DayZ folder was not found".to_string())?
        }
        FolderKind::Workshop => {
            let env = steam::discover(&load_settings()?);
            env.workshop_dir
                .map(PathBuf::from)
                .ok_or_else(|| "Workshop folder was not found".to_string())?
        }
        FolderKind::Config => {
            let dir = paths::config_dir()?;
            fs::create_dir_all(&dir).map_err(|e| format!("Could not create config folder: {e}"))?;
            dir
        }
        FolderKind::Cache => {
            let dir = paths::cache_dir()?;
            fs::create_dir_all(&dir).map_err(|e| format!("Could not create cache folder: {e}"))?;
            dir
        }
    };
    if !path.is_dir() {
        return Err(format!("Folder does not exist: {}", path.display()));
    }
    open_with_xdg(&paths::path_string(&path))
}

/// The core of joining a server: validates input, prepares Proton mod symlinks,
/// builds the Steam invocation and hands it to `spawn`. Kept free of Tauri/global
/// state so tests can inject a fake environment and a recording spawner.
pub fn join_with_env<F>(
    req: &JoinRequest,
    settings: &Settings,
    env: &EnvironmentInfo,
    spawn: F,
) -> Result<JoinResult, String>
where
    F: FnOnce(&steam::LaunchSpec) -> Result<(), String>,
{
    let host = validate::validate_host(&req.ip)?;
    let port = validate::validate_port(req.game_port)?;
    let mod_ids = validate::validate_mod_ids(&req.mods)?;
    let profile = validate::validate_profile_name(&settings.profile_name)?;
    let extra_args = validate::tokenize_args(&settings.extra_args)?;

    let dayz_dir = env
        .dayz_dir
        .as_deref()
        .ok_or_else(|| "DayZ was not found. Install DayZ in Steam or set the Steam root in Settings.".to_string())?;

    let prepared = if mod_ids.is_empty() {
        steam::PreparedMods { link_names: Vec::new(), created: 0 }
    } else {
        let workshop_dir = env
            .workshop_dir
            .as_deref()
            .ok_or_else(|| "Workshop content folder was not found. Subscribe to the server's mods in Steam, then re-scan.".to_string())?;
        steam::prepare_mod_links(Path::new(dayz_dir), Path::new(workshop_dir), &mod_ids)?
    };

    let mod_link_arg = if prepared.link_names.is_empty() {
        None
    } else {
        Some(format!("-mod={}", prepared.link_names.join(";")))
    };

    let inputs = JoinInputs {
        host,
        game_port: port,
        profile_name: profile,
        mod_link_arg,
        flags: settings.launch_flags.clone(),
        extra_args,
    };
    let game_args = validate::build_game_args(&inputs)?;
    let spec = steam::launch_spec(&env.launcher, env.steam_binary.as_deref(), &game_args)?;
    spawn(&spec)?;

    let mut command = vec![spec.program.clone()];
    command.extend(spec.args.clone());
    let message = if mod_ids.is_empty() {
        "Launching DayZ via Steam.".to_string()
    } else if prepared.created > 0 {
        format!(
            "Launching DayZ via Steam — {} mod(s) ready, {} new link(s) created.",
            mod_ids.len(),
            prepared.created
        )
    } else {
        format!("Launching DayZ via Steam — {} mod(s) ready.", mod_ids.len())
    };
    Ok(JoinResult {
        command,
        links: prepared.created,
        mod_count: mod_ids.len(),
        message,
    })
}

#[tauri::command]
pub fn join_server(req: JoinRequest) -> Result<JoinResult, String> {
    let settings = load_settings()?;
    let env = steam::discover(&settings);
    join_with_env(&req, &settings, &env, steam::spawn_launch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn test_env(dayz: Option<&Path>, workshop: Option<&Path>, launcher: &str) -> EnvironmentInfo {
        EnvironmentInfo {
            steam_roots: vec![],
            libraries: vec![],
            dayz_dir: dayz.map(paths::path_string),
            workshop_dir: workshop.map(paths::path_string),
            launcher: launcher.to_string(),
            steam_binary: Some("/usr/bin/steam".into()),
            proton_versions: vec![],
            installed_mods: vec![],
            diagnostics: vec![],
            config_path: "/tmp/settings.json".into(),
            cache_path: "/tmp/servers.json".into(),
        }
    }

    fn vanilla_req() -> JoinRequest {
        JoinRequest { ip: "203.0.113.10".into(), game_port: 2302, mods: vec![] }
    }

    #[test]
    fn settings_roundtrip_and_validation() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("zeleno/settings.json");
        assert_eq!(load_settings_from(&path), Settings::default());

        let input = Settings {
            profile_name: " Survivor 1 ".into(),
            steam_root: None,
            extra_args: "-window -limitFPS=60".into(),
            favorites: vec!["a".into(), "b".into(), "a".into()],
            ..Settings::default()
        };
        let saved = save_settings_to(&path, input).unwrap();
        assert_eq!(saved.profile_name, "Survivor 1");
        assert_eq!(saved.favorites, vec!["a".to_string(), "b".to_string()]);
        let loaded = load_settings_from(&path);
        assert_eq!(loaded, saved);

        let bad = Settings { profile_name: "bad;name".into(), ..Settings::default() };
        assert!(save_settings_to(&path, bad).is_err());
        assert_eq!(load_settings_from(&path).profile_name, "Survivor 1");

        let bad_root = Settings { steam_root: Some("/definitely/not/here".into()), ..Settings::default() };
        assert!(save_settings_to(&path, bad_root).is_err());

        fs::write(&path, b"not json").unwrap();
        assert_eq!(load_settings_from(&path), Settings::default());
    }

    #[test]
    fn join_vanilla_launches_native_steam_with_expected_args() {
        let tmp = tempfile::tempdir().unwrap();
        let dayz = tmp.path().join("DayZ");
        fs::create_dir_all(&dayz).unwrap();
        let env = test_env(Some(&dayz), None, "native");
        let settings = Settings { profile_name: "Survivor".into(), extra_args: "-window".into(), ..Settings::default() };
        let recorded = RefCell::new(None);
        let result = join_with_env(&vanilla_req(), &settings, &env, |spec| {
            *recorded.borrow_mut() = Some(spec.clone());
            Ok(())
        })
        .unwrap();
        let spec = recorded.into_inner().unwrap();
        assert_eq!(spec.program, "/usr/bin/steam");
        assert_eq!(spec.args[0], "-applaunch");
        assert_eq!(spec.args[1], "221100");
        assert!(spec.args.contains(&"-connect=203.0.113.10:2302".to_string()));
        assert!(spec.args.contains(&"-nolauncher".to_string()));
        assert!(spec.args.contains(&"-world=empty".to_string()));
        assert!(spec.args.contains(&"-name=Survivor".to_string()));
        assert!(spec.args.contains(&"-nosplash".to_string()));
        assert_eq!(spec.args.last().unwrap(), "-window");
        assert!(!spec.args.iter().any(|a| a.starts_with("-mod=")));
        assert_eq!(result.mod_count, 0);
        assert_eq!(result.links, 0);
        assert_eq!(result.command[0], "/usr/bin/steam");
    }

    #[test]
    fn join_modded_creates_links_and_blocks_missing_mods() {
        let tmp = tempfile::tempdir().unwrap();
        let dayz = tmp.path().join("DayZ");
        let workshop = tmp.path().join("workshop");
        fs::create_dir_all(&dayz).unwrap();
        fs::create_dir_all(workshop.join("123")).unwrap();
        fs::create_dir_all(workshop.join("456")).unwrap();
        let env = test_env(Some(&dayz), Some(&workshop), "native");
        let req = JoinRequest { ip: "203.0.113.20".into(), game_port: 2402, mods: vec![123, 456] };
        let recorded = RefCell::new(None);
        let result = join_with_env(&req, &Settings::default(), &env, |spec| {
            *recorded.borrow_mut() = Some(spec.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(result.links, 2);
        assert_eq!(result.mod_count, 2);
        assert!(dayz.join(steam::compact_mod_name(123)).is_symlink());
        assert!(dayz.join(steam::compact_mod_name(456)).is_symlink());
        let spec = recorded.into_inner().unwrap();
        let mod_arg = spec.args.iter().find(|a| a.starts_with("-mod=")).unwrap();
        assert_eq!(
            mod_arg,
            &format!("-mod={};{}", steam::compact_mod_name(123), steam::compact_mod_name(456))
        );
        assert!(spec.args.contains(&"-connect=203.0.113.20:2402".to_string()));

        // Second join reuses the existing links.
        let again = join_with_env(&req, &Settings::default(), &env, |_| Ok(())).unwrap();
        assert_eq!(again.links, 0);

        // Missing mod: spawn is never called.
        let mut called = false;
        let mut req2 = req.clone();
        req2.mods = vec![123, 999];
        let err = join_with_env(&req2, &Settings::default(), &env, |_| {
            called = true;
            Ok(())
        })
        .unwrap_err();
        assert!(err.contains("999"), "{err}");
        assert!(!called);
    }

    #[test]
    fn join_flatpak_and_error_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let dayz = tmp.path().join("DayZ");
        fs::create_dir_all(&dayz).unwrap();

        let mut env = test_env(Some(&dayz), None, "flatpak");
        env.steam_binary = Some("/usr/bin/flatpak".into());
        let recorded = RefCell::new(None);
        join_with_env(&vanilla_req(), &Settings::default(), &env, |spec| {
            *recorded.borrow_mut() = Some(spec.clone());
            Ok(())
        })
        .unwrap();
        let spec = recorded.into_inner().unwrap();
        assert_eq!(spec.program, "/usr/bin/flatpak");
        assert_eq!(&spec.args[..4], &["run", "com.valvesoftware.Steam", "-applaunch", "221100"]);
        assert!(spec.args.contains(&"-connect=203.0.113.10:2302".to_string()));

        // Missing DayZ.
        let no_dayz = test_env(None, None, "native");
        let err = join_with_env(&vanilla_req(), &Settings::default(), &no_dayz, |_| Ok(())).unwrap_err();
        assert!(err.contains("DayZ was not found"), "{err}");

        // Modded server with no Workshop folder.
        let no_workshop = test_env(Some(&dayz), None, "native");
        let req = JoinRequest { ip: "203.0.113.10".into(), game_port: 2302, mods: vec![123] };
        let err = join_with_env(&req, &Settings::default(), &no_workshop, |_| Ok(())).unwrap_err();
        assert!(err.contains("Workshop"), "{err}");

        // Invalid host and zero port.
        let env = test_env(Some(&dayz), None, "native");
        let bad_host = JoinRequest { ip: "a;b".into(), ..vanilla_req() };
        assert!(join_with_env(&bad_host, &Settings::default(), &env, |_| Ok(())).is_err());
        let zero_port = JoinRequest { game_port: 0, ..vanilla_req() };
        assert!(join_with_env(&zero_port, &Settings::default(), &env, |_| Ok(())).is_err());

        // Launch failure propagates.
        let err = join_with_env(&vanilla_req(), &Settings::default(), &env, |_| Err("boom".into())).unwrap_err();
        assert_eq!(err, "boom");
    }

    #[test]
    fn join_rejects_invalid_settings_and_mod_page_zero() {
        let tmp = tempfile::tempdir().unwrap();
        let dayz = tmp.path().join("DayZ");
        fs::create_dir_all(&dayz).unwrap();
        let env = test_env(Some(&dayz), None, "native");
        let bad_settings = Settings { extra_args: "\"unterminated".into(), ..Settings::default() };
        assert!(join_with_env(&vanilla_req(), &bad_settings, &env, |_| Ok(())).is_err());
        // Profile names are validated by save_settings, but join re-validates anyway.
        let bad_profile = Settings { profile_name: "x;y".into(), ..Settings::default() };
        assert!(join_with_env(&vanilla_req(), &bad_profile, &env, |_| Ok(())).is_err());
        assert!(open_mod_page(0).is_err());
    }

    #[test]
    #[ignore = "uses the real Steam install and creates temporary mod symlinks in the DayZ folder"]
    fn live_machine_join_prepares_real_mod_links() {
        let settings = Settings::default();
        let env = steam::discover(&settings);
        let (Some(dayz_dir), Some(workshop_dir)) = (env.dayz_dir.as_deref(), env.workshop_dir.as_deref()) else {
            eprintln!("skipping live join test: DayZ or Workshop folder not found");
            return;
        };
        let ids: Vec<u32> = env.installed_mods.iter().take(2).map(|m| m.id).collect();
        assert_eq!(ids.len(), 2, "need two installed Workshop mods for the live join test");

        let req = JoinRequest { ip: "203.0.113.10".into(), game_port: 2302, mods: ids.clone() };
        let recorded = RefCell::new(None);
        let result = join_with_env(&req, &settings, &env, |spec| {
            *recorded.borrow_mut() = Some(spec.clone());
            Ok(())
        })
        .expect("join preparation should succeed");

        let dayz = Path::new(dayz_dir);
        let workshop = fs::canonicalize(workshop_dir).expect("workshop dir resolves");
        let links: Vec<(PathBuf, Option<PathBuf>)> = ids
            .iter()
            .map(|id| {
                let link = dayz.join(steam::compact_mod_name(*id));
                let target = fs::read_link(&link).ok().map(|t| fs::canonicalize(&t).unwrap_or(t));
                (link, target)
            })
            .collect();
        let links_ok = links.iter().all(|(link, target)| {
            fs::symlink_metadata(link).map(|m| m.file_type().is_symlink()).unwrap_or(false)
                && target.as_deref().is_some_and(|t| t.starts_with(&workshop))
        });
        // Remove only the symlinks this test created, even if the assertions below fail.
        for (link, _) in &links {
            if fs::symlink_metadata(link).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
                fs::remove_file(link).expect("remove temporary mod symlink");
            }
        }
        assert!(links_ok, "expected two mod symlinks pointing into {}", workshop.display());

        let spec = recorded.into_inner().expect("spawn closure should be called");
        let mod_arg = format!(
            "-mod={}",
            ids.iter().map(|id| steam::compact_mod_name(*id)).collect::<Vec<_>>().join(";")
        );
        assert_eq!(spec.args.iter().filter(|a| a.as_str() == "-applaunch").count(), 1);
        assert!(spec.args.contains(&"-connect=203.0.113.10:2302".to_string()));
        assert!(spec.args.contains(&mod_arg), "args: {:?}", spec.args);
        assert_eq!(result.mod_count, 2);
        assert!(result.links <= 2, "unexpected created link count: {}", result.links);
    }

    #[test]
    fn mod_pages_open_each_valid_id_once_in_order() {
        let mut opened = Vec::new();
        let count = open_pages_with(&[1559212036, 1832448183, 1559212036], Duration::ZERO, |id| {
            opened.push(id);
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(opened, vec![1559212036, 1832448183]);

        // Zero is rejected before anything is opened; an empty list opens nothing.
        assert!(open_pages_with(&[1564026768, 0], Duration::ZERO, |_| Ok(())).is_err());
        assert_eq!(
            open_pages_with(&[], Duration::ZERO, |_| panic!("empty list must not open pages")).unwrap(),
            0
        );

        // A failure stops the run and is returned to the caller.
        let err = open_pages_with(&[1, 2], Duration::ZERO, |id| {
            if id == 2 {
                Err("boom".into())
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert_eq!(err, "boom");
    }
}

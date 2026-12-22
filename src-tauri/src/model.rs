use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModRef {
    pub name: String,
    pub steam_workshop_id: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub game_port: u16,
    pub query_port: u16,
    pub map: String,
    pub players: u32,
    pub max_players: u32,
    pub password: bool,
    pub first_person_only: bool,
    pub time: String,
    pub verdict: Option<String>,
    pub mods: Vec<ModRef>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerList {
    pub servers: Vec<Server>,
    pub fetched_at: u64,
    pub stale: bool,
    /// "network" or "cache"
    pub source: String,
    pub warning: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchFlags {
    pub no_splash: bool,
    pub no_pause: bool,
}

impl Default for LaunchFlags {
    fn default() -> Self {
        Self {
            no_splash: true,
            no_pause: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum LauncherKind {
    #[default]
    Auto,
    Native,
    Flatpak,
}

/// A server the user added manually; it is not listed on DayZSA Launcher.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomServer {
    pub name: String,
    pub ip: String,
    pub game_port: u16,
    /// Live-query (A2S) port. When absent the UI falls back to `game_port + 1`.
    #[serde(default)]
    pub query_port: Option<u16>,
    #[serde(default)]
    pub mods: Vec<ModRef>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub profile_name: String,
    /// Optional override: folder that directly contains `steamapps`.
    pub steam_root: Option<String>,
    pub launcher: LauncherKind,
    pub launch_flags: LaunchFlags,
    pub extra_args: String,
    pub favorites: Vec<String>,
    pub custom_servers: Vec<CustomServer>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profile_name: String::new(),
            steam_root: None,
            launcher: LauncherKind::Auto,
            launch_flags: LaunchFlags::default(),
            extra_args: String::new(),
            favorites: Vec::new(),
            custom_servers: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamLibrary {
    pub path: String,
    pub dayz_dir: Option<String>,
    pub workshop_dir: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    pub id: u32,
    pub name: Option<String>,
    pub path: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub label: String,
    /// "ok", "warn" or "error"
    pub status: String,
    pub detail: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
    pub steam_roots: Vec<String>,
    pub libraries: Vec<SteamLibrary>,
    pub dayz_dir: Option<String>,
    pub workshop_dir: Option<String>,
    /// Resolved launcher: "native", "flatpak" or "none".
    pub launcher: String,
    pub steam_binary: Option<String>,
    pub proton_versions: Vec<String>,
    pub installed_mods: Vec<InstalledMod>,
    pub diagnostics: Vec<Diagnostic>,
    pub config_path: String,
    pub cache_path: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JoinRequest {
    pub ip: String,
    pub game_port: u16,
    pub mods: Vec<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JoinResult {
    pub command: Vec<String>,
    pub links: usize,
    pub mod_count: usize,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LiveServer {
    pub name: String,
    pub map: String,
    pub players: u8,
    pub max_players: u8,
    pub bots: u8,
    pub ping_ms: u64,
    pub game_port: Option<u16>,
    pub keywords: Option<String>,
}

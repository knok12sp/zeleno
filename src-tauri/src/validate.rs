use std::collections::{HashMap, HashSet};

use crate::model::{CustomServer, LaunchFlags, ModRef, Settings};

const MAX_HOST_LEN: usize = 253;
const MAX_PROFILE_LEN: usize = 32;
const MAX_EXTRA_ARGS: usize = 24;
const MAX_ARG_LEN: usize = 200;
const MAX_MODS: usize = 256;
const MAX_COMMAND_LEN: usize = 7000;
const MAX_CUSTOM_SERVERS: usize = 200;
const MAX_SERVER_NAME: usize = 80;
const MAX_MOD_NAME: usize = 120;

/// Accepts an IPv4/IPv6 address or hostname. Rejects schemes, paths, whitespace and
/// anything that could confuse `-connect=` formatting.
pub fn validate_host(host: &str) -> Result<String, String> {
    let host = host.trim();
    if host.is_empty() {
        return Err("Server address is empty".into());
    }
    if host.len() > MAX_HOST_LEN {
        return Err("Server address is too long".into());
    }
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b':' | b'-' | b'_'))
    {
        return Err("Server address contains invalid characters".into());
    }
    if host.starts_with('.') || host.starts_with('-') || host.ends_with('.') || host.ends_with('-') {
        return Err("Server address has an invalid format".into());
    }
    if host.contains("..") {
        return Err("Server address has an invalid format".into());
    }
    Ok(host.to_string())
}

pub fn validate_port(port: u16) -> Result<u16, String> {
    if port == 0 {
        return Err("Port must be between 1 and 65535".into());
    }
    Ok(port)
}

/// Deduplicates and bounds Workshop IDs, rejecting zero.
pub fn validate_mod_ids(ids: &[u32]) -> Result<Vec<u32>, String> {
    if ids.contains(&0) {
        return Err("Workshop mod IDs must be non-zero".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for id in ids {
        if seen.insert(*id) {
            out.push(*id);
            if out.len() > MAX_MODS {
                return Err(format!("Too many mods for one server (limit {MAX_MODS})"));
            }
        }
    }
    Ok(out)
}

/// Returns `None` for an empty profile, otherwise the trimmed, validated name.
pub fn validate_profile_name(name: &str) -> Result<Option<String>, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > MAX_PROFILE_LEN {
        return Err(format!("Profile name must be at most {MAX_PROFILE_LEN} characters"));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-' | b'.'))
    {
        return Err("Profile name may only use letters, numbers, spaces, '.', '_' and '-'".into());
    }
    Ok(Some(trimmed.to_string()))
}

/// Splits launch arguments on whitespace, honoring double quotes and backslash escapes.
/// No shell expansion happens anywhere; every token is passed as one literal argument.
pub fn tokenize_args(input: &str) -> Result<Vec<String>, String> {
    if input.len() > 4000 {
        return Err("Extra launch arguments are too long".into());
    }
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut in_quotes = false;
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\0' || (c.is_control() && !c.is_whitespace()) {
            return Err("Extra launch arguments contain control characters".into());
        }
        if c == '\\' {
            let next = chars
                .next()
                .ok_or_else(|| "Extra launch arguments end with a dangling backslash".to_string())?;
            if next.is_control() {
                return Err("Extra launch arguments contain control characters".into());
            }
            current.push(next);
            in_token = true;
        } else if c == '"' {
            in_quotes = !in_quotes;
            in_token = true;
        } else if c.is_whitespace() && !in_quotes {
            if in_token {
                push_token(&mut tokens, std::mem::take(&mut current))?;
                in_token = false;
            }
        } else {
            current.push(c);
            in_token = true;
        }
    }
    if in_quotes {
        return Err("Extra launch arguments have an unterminated quote".into());
    }
    if in_token {
        push_token(&mut tokens, current)?;
    }
    Ok(tokens)
}

fn push_token(tokens: &mut Vec<String>, token: String) -> Result<(), String> {
    if token.len() > MAX_ARG_LEN {
        return Err(format!("Each launch argument must be at most {MAX_ARG_LEN} characters"));
    }
    if tokens.len() >= MAX_EXTRA_ARGS {
        return Err(format!("At most {MAX_EXTRA_ARGS} extra launch arguments are allowed"));
    }
    tokens.push(token);
    Ok(())
}

pub struct JoinInputs {
    pub host: String,
    pub game_port: u16,
    pub profile_name: Option<String>,
    pub mod_link_arg: Option<String>,
    pub flags: LaunchFlags,
    pub extra_args: Vec<String>,
}

/// Builds the full argument list handed to the Steam launcher, starting with
/// `-applaunch 221100`. Every element is a literal argv entry.
pub fn build_game_args(inputs: &JoinInputs) -> Result<Vec<String>, String> {
    let host = validate_host(&inputs.host)?;
    let port = validate_port(inputs.game_port)?;
    let connect = if host.contains(':') {
        format!("-connect=[{host}]:{port}")
    } else {
        format!("-connect={host}:{port}")
    };
    let mut args = vec![
        "-applaunch".to_string(),
        "221100".to_string(),
        connect,
        "-nolauncher".to_string(),
        "-world=empty".to_string(),
    ];
    if let Some(name) = &inputs.profile_name {
        let name = validate_profile_name(name)?
            .ok_or_else(|| "Profile name is invalid".to_string())?;
        args.push(format!("-name={name}"));
    }
    if let Some(mod_arg) = &inputs.mod_link_arg {
        if !mod_arg.starts_with("-mod=@") {
            return Err("Mod link argument is malformed".into());
        }
        for link in mod_arg[5..].split(';') {
            if !is_valid_link_name(link) {
                return Err("Mod link argument is malformed".into());
            }
        }
        args.push(mod_arg.clone());
    }
    if inputs.flags.no_splash {
        args.push("-nosplash".to_string());
    }
    if inputs.flags.no_pause {
        args.push("-noPause".to_string());
    }
    for extra in &inputs.extra_args {
        if extra.is_empty() || extra.len() > MAX_ARG_LEN || extra.contains('\0') {
            return Err("Extra launch argument is invalid".into());
        }
        args.push(extra.clone());
    }
    let total: usize = args.iter().map(|a| a.len() + 1).sum();
    if total > MAX_COMMAND_LEN {
        return Err("The launch command is too long; reduce the number of mods or extra arguments".into());
    }
    Ok(args)
}

fn is_valid_link_name(name: &str) -> bool {
    name.len() >= 2
        && name.len() <= 12
        && name.starts_with('@')
        && name[1..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn truncate_chars(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn clean_label(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Validates and normalizes user-added private servers: safe host, non-zero ports,
/// ASCII-bounded names, deduplicated Workshop IDs, and at most one entry per address.
pub fn validate_custom_servers(servers: &[CustomServer]) -> Result<Vec<CustomServer>, String> {
    if servers.len() > MAX_CUSTOM_SERVERS {
        return Err(format!("Too many private servers (limit {MAX_CUSTOM_SERVERS})"));
    }
    let mut out = Vec::new();
    let mut seen: HashSet<(String, u16)> = HashSet::new();
    for server in servers {
        let ip = validate_host(&server.ip).map_err(|e| format!("Private server address: {e}"))?;
        let game_port =
            validate_port(server.game_port).map_err(|e| format!("Private server port: {e}"))?;
        let query_port = match server.query_port {
            Some(port) => {
                Some(validate_port(port).map_err(|e| format!("Private server query port: {e}"))?)
            }
            None => None,
        };
        let label = clean_label(&server.name);
        let name = if label.is_empty() {
            "Private server".to_string()
        } else {
            truncate_chars(&label, MAX_SERVER_NAME)
        };
        let ids: Vec<u32> = server.mods.iter().map(|m| m.steam_workshop_id).collect();
        let ids = validate_mod_ids(&ids).map_err(|e| format!("Private server mods: {e}"))?;
        let names: HashMap<u32, String> = {
            let mut map = HashMap::new();
            for m in &server.mods {
                let label = clean_label(&m.name);
                if !label.is_empty() {
                    map.entry(m.steam_workshop_id).or_insert(label);
                }
            }
            map
        };
        let mods = ids
            .into_iter()
            .map(|id| {
                let name = match names.get(&id) {
                    Some(raw) => truncate_chars(raw, MAX_MOD_NAME),
                    None => format!("Workshop #{id}"),
                };
                ModRef { name, steam_workshop_id: id }
            })
            .collect();
        if seen.insert((ip.to_ascii_lowercase(), game_port)) {
            out.push(CustomServer { name, ip, game_port, query_port, mods });
        }
    }
    Ok(out)
}

/// Validates and normalizes settings received from the UI. Filesystem existence of
/// `steam_root` is checked by the caller.
pub fn validate_settings(settings: &Settings) -> Result<Settings, String> {
    let profile_name = validate_profile_name(&settings.profile_name)?.unwrap_or_default();
    let steam_root = match &settings.steam_root {
        Some(root) => {
            let root = root.trim();
            if root.is_empty() {
                None
            } else {
                if root.contains('\0') {
                    return Err("Steam root path is invalid".into());
                }
                let path = std::path::Path::new(root);
                if !path.is_absolute() {
                    return Err("Steam root must be an absolute path".into());
                }
                Some(root.to_string())
            }
        }
        None => None,
    };
    tokenize_args(&settings.extra_args)?;
    let mut favorites = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for fav in &settings.favorites {
        let fav = fav.trim();
        if fav.is_empty() || fav.len() > 256 {
            continue;
        }
        if seen.insert(fav.to_string()) && favorites.len() < 2000 {
            favorites.push(fav.to_string());
        }
    }
    let custom_servers = validate_custom_servers(&settings.custom_servers)?;
    Ok(Settings {
        profile_name,
        steam_root,
        launcher: settings.launcher,
        launch_flags: settings.launch_flags.clone(),
        extra_args: settings.extra_args.trim().to_string(),
        favorites,
        custom_servers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> JoinInputs {
        JoinInputs {
            host: "203.0.113.10".into(),
            game_port: 2302,
            profile_name: Some("Survivor_1".into()),
            mod_link_arg: Some("-mod=@kCc5XQ;@BLDvXA".into()),
            flags: LaunchFlags::default(),
            extra_args: vec!["-window".into()],
        }
    }

    #[test]
    fn host_validation_accepts_addresses_and_hostnames() {
        assert_eq!(validate_host(" 203.0.113.10 ").unwrap(), "203.0.113.10");
        assert_eq!(validate_host("dayz.example.org").unwrap(), "dayz.example.org");
        assert_eq!(validate_host("2001:db8::1").unwrap(), "2001:db8::1");
        for bad in ["", "https://a.com", "a b", "a/b", "-bad", "bad.", "a..b", "a@b", "a;b"] {
            assert!(validate_host(bad).is_err(), "expected {bad:?} to be rejected");
        }
    }

    #[test]
    fn port_must_be_nonzero() {
        assert!(validate_port(0).is_err());
        assert_eq!(validate_port(2302).unwrap(), 2302);
    }

    #[test]
    fn mod_ids_dedupe_reject_zero_and_cap() {
        assert_eq!(validate_mod_ids(&[5, 7, 5]).unwrap(), vec![5, 7]);
        assert!(validate_mod_ids(&[0]).is_err());
        let many: Vec<u32> = (1..=257).collect();
        assert!(validate_mod_ids(&many).is_err());
    }

    #[test]
    fn profile_name_rules() {
        assert_eq!(validate_profile_name("  ").unwrap(), None);
        assert_eq!(validate_profile_name(" Survivor 1 ").unwrap(), Some("Survivor 1".into()));
        assert!(validate_profile_name("a;b").is_err());
        assert!(validate_profile_name("bad\"quote").is_err());
        assert!(validate_profile_name(&"x".repeat(33)).is_err());
    }

    #[test]
    fn tokenizer_handles_quotes_and_escapes() {
        assert_eq!(
            tokenize_args("-window  -limitFPS=60").unwrap(),
            vec!["-window", "-limitFPS=60"]
        );
        assert_eq!(
            tokenize_args(r#"-x "hello world" "a \"b\"""#).unwrap(),
            vec!["-x", "hello world", "a \"b\""]
        );
        assert_eq!(tokenize_args("").unwrap(), Vec::<String>::new());
        assert!(tokenize_args("\"unterminated").is_err());
        assert!(tokenize_args("trailing\\").is_err());
        assert!(tokenize_args("a\0b").is_err());
    }

    #[test]
    fn launch_args_are_complete_and_literal() {
        let args = build_game_args(&inputs()).unwrap();
        assert_eq!(args[0], "-applaunch");
        assert_eq!(args[1], "221100");
        assert_eq!(args[2], "-connect=203.0.113.10:2302");
        assert!(args.contains(&"-nolauncher".to_string()));
        assert!(args.contains(&"-world=empty".to_string()));
        assert!(args.contains(&"-name=Survivor_1".to_string()));
        assert!(args.contains(&"-mod=@kCc5XQ;@BLDvXA".to_string()));
        assert!(args.contains(&"-nosplash".to_string()));
        assert!(!args.iter().any(|a| a == "-noPause"));
        assert_eq!(args.last().unwrap(), "-window");
    }

    #[test]
    fn launch_args_format_ipv6_and_optional_parts() {
        let mut i = inputs();
        i.host = "2001:db8::1".into();
        i.profile_name = None;
        i.mod_link_arg = None;
        i.flags.no_splash = false;
        i.extra_args = vec![];
        let args = build_game_args(&i).unwrap();
        assert_eq!(args[2], "-connect=[2001:db8::1]:2302");
        assert!(!args.iter().any(|a| a.starts_with("-name=")));
        assert!(!args.iter().any(|a| a.starts_with("-mod=")));
        assert!(!args.contains(&"-nosplash".to_string()));
    }

    #[test]
    fn launch_args_reject_bad_mod_links_and_hosts() {
        let mut i = inputs();
        i.mod_link_arg = Some("-mod=@ok;../../etc".into());
        assert!(build_game_args(&i).is_err());
        let mut i = inputs();
        i.host = "evil;rm -rf".into();
        assert!(build_game_args(&i).is_err());
    }

    #[test]
    fn settings_are_normalized() {
        let s = Settings {
            profile_name: "  name  ".into(),
            steam_root: Some("  ".into()),
            extra_args: "  -window   ".into(),
            favorites: vec![" a ".into(), "a".into(), "".into()],
            ..Settings::default()
        };
        let out = validate_settings(&s).unwrap();
        assert_eq!(out.profile_name, "name");
        assert_eq!(out.steam_root, None);
        assert_eq!(out.extra_args, "-window");
        assert_eq!(out.favorites, vec!["a".to_string()]);

        let rel = Settings { steam_root: Some("relative/path".into()), ..Settings::default() };
        assert!(validate_settings(&rel).is_err());
        let bad = Settings { extra_args: "\"open".into(), ..Settings::default() };
        assert!(validate_settings(&bad).is_err());
        assert!(validate_settings(&Settings::default()).unwrap().launch_flags.no_splash);
    }

    #[test]
    fn custom_servers_are_validated_and_normalized() {
        let s = Settings {
            custom_servers: vec![
                CustomServer {
                    name: "  My\n  Server \t".into(),
                    ip: " 203.0.113.10 ".into(),
                    game_port: 2302,
                    query_port: None,
                    mods: vec![
                        ModRef { name: "  ".into(), steam_workshop_id: 1559212036 },
                        ModRef { name: " CF ".into(), steam_workshop_id: 1559212036 },
                        ModRef { name: " ".into(), steam_workshop_id: 1564026768 },
                    ],
                },
                CustomServer {
                    name: "  ".into(),
                    ip: "2001:db8::1".into(),
                    game_port: 2303,
                    query_port: Some(27016),
                    mods: vec![],
                },
                CustomServer {
                    name: "duplicate".into(),
                    ip: "203.0.113.10".into(),
                    game_port: 2302,
                    query_port: None,
                    mods: vec![],
                },
            ],
            ..Settings::default()
        };
        let out = validate_settings(&s).unwrap();
        assert_eq!(out.custom_servers.len(), 2);
        assert_eq!(out.custom_servers[0].name, "My Server");
        assert_eq!(out.custom_servers[0].ip, "203.0.113.10");
        assert_eq!(out.custom_servers[0].query_port, None);
        assert_eq!(
            out.custom_servers[0].mods,
            vec![
                ModRef { name: "CF".into(), steam_workshop_id: 1559212036 },
                ModRef { name: "Workshop #1564026768".into(), steam_workshop_id: 1564026768 },
            ]
        );
        assert_eq!(out.custom_servers[1].name, "Private server");
        assert_eq!(out.custom_servers[1].query_port, Some(27016));

        let invalid = [
            CustomServer { ip: "a;b".into(), game_port: 2302, query_port: None, name: "x".into(), mods: vec![] },
            CustomServer { ip: "203.0.113.10".into(), game_port: 0, query_port: None, name: "x".into(), mods: vec![] },
            CustomServer { ip: "203.0.113.10".into(), game_port: 2302, query_port: Some(0), name: "x".into(), mods: vec![] },
            CustomServer {
                ip: "203.0.113.10".into(),
                game_port: 2302,
                query_port: None,
                name: "x".into(),
                mods: vec![ModRef { name: "zero".into(), steam_workshop_id: 0 }],
            },
        ];
        for bad in invalid {
            let settings = Settings { custom_servers: vec![bad], ..Settings::default() };
            assert!(validate_settings(&settings).is_err());
        }

        let too_many = Settings {
            custom_servers: (0..=MAX_CUSTOM_SERVERS)
                .map(|i| CustomServer {
                    name: "x".into(),
                    ip: format!("203.0.113.{}", i % 250 + 1),
                    game_port: 2300 + i as u16,
                    query_port: None,
                    mods: vec![],
                })
                .collect(),
            ..Settings::default()
        };
        assert!(validate_settings(&too_many).is_err());
    }

    #[test]
    fn custom_server_labels_are_bounded() {
        let s = Settings {
            custom_servers: vec![CustomServer {
                name: "A".repeat(300),
                ip: "203.0.113.10".into(),
                game_port: 2302,
                query_port: None,
                mods: vec![ModRef { name: "M".repeat(300), steam_workshop_id: 7 }],
            }],
            ..Settings::default()
        };
        let out = validate_settings(&s).unwrap();
        assert_eq!(out.custom_servers[0].name.chars().count(), MAX_SERVER_NAME);
        assert!(out.custom_servers[0].name.ends_with('…'));
        assert_eq!(out.custom_servers[0].mods[0].name.chars().count(), MAX_MOD_NAME);
    }

    #[test]
    fn old_settings_without_custom_servers_still_load() {
        let parsed: Settings = serde_json::from_str(r#"{"profileName":"Survivor"}"#).unwrap();
        assert_eq!(parsed.profile_name, "Survivor");
        assert!(parsed.custom_servers.is_empty());
    }
}

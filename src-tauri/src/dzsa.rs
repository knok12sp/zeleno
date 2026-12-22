use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{ModRef, Server, ServerList};
use crate::validate::validate_host;

pub const SERVERS_URL: &str = "https://dayzsalauncher.com/api/v2/launcher/servers/dayz";
pub const CACHE_TTL_SECS: u64 = 15 * 60;
pub const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
const MAX_MODS_PER_SERVER: usize = 256;
const MAX_NAME_CHARS: usize = 160;
const MAX_MOD_NAME_CHARS: usize = 120;

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    status: i32,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    result: Option<Vec<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEndpoint {
    #[serde(default)]
    ip: String,
    #[serde(default)]
    port: u16,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMod {
    #[serde(default)]
    name: String,
    #[serde(default)]
    steam_workshop_id: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawServer {
    #[serde(default)]
    name: String,
    #[serde(default)]
    game_port: u16,
    #[serde(default)]
    endpoint: Option<RawEndpoint>,
    #[serde(default)]
    map: String,
    #[serde(default)]
    players: u32,
    #[serde(default)]
    max_players: u32,
    #[serde(default)]
    password: bool,
    #[serde(default)]
    first_person_only: bool,
    #[serde(default)]
    time: String,
    #[serde(default)]
    verdict: Option<String>,
    #[serde(default)]
    mods: Vec<RawMod>,
}

fn truncate_chars(value: &str, max: usize) -> String {
    let trimmed = value.trim();
    let mut out: String = trimmed.chars().take(max).collect();
    if trimmed.chars().count() > max {
        out.push('…');
    }
    out
}

fn normalize_server(raw: RawServer) -> Option<Server> {
    let endpoint = raw.endpoint?;
    let ip = validate_host(&endpoint.ip).ok()?;
    if endpoint.port == 0 || raw.game_port == 0 {
        return None;
    }
    let name = {
        let name = truncate_chars(&raw.name, MAX_NAME_CHARS);
        if name.is_empty() {
            "Unnamed server".to_string()
        } else {
            name
        }
    };
    let map = {
        let map = raw.map.trim();
        if map.is_empty() {
            "unknown".to_string()
        } else {
            truncate_chars(map, 48)
        }
    };
    let mut seen = HashSet::new();
    let mut mods = Vec::new();
    for m in raw.mods {
        if m.steam_workshop_id == 0 || !seen.insert(m.steam_workshop_id) {
            continue;
        }
        let mod_name = {
            let n = truncate_chars(&m.name, MAX_MOD_NAME_CHARS);
            if n.is_empty() {
                format!("Workshop #{}", m.steam_workshop_id)
            } else {
                n
            }
        };
        mods.push(ModRef { name: mod_name, steam_workshop_id: m.steam_workshop_id });
        if mods.len() >= MAX_MODS_PER_SERVER {
            break;
        }
    }
    let verdict = raw
        .verdict
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty() && v.len() <= 24);
    Some(Server {
        id: format!("{}:{}:{}", ip, raw.game_port, endpoint.port),
        name,
        ip,
        game_port: raw.game_port,
        query_port: endpoint.port,
        map,
        players: raw.players,
        max_players: raw.max_players,
        password: raw.password,
        first_person_only: raw.first_person_only,
        time: truncate_chars(&raw.time, 16),
        verdict,
        mods,
    })
}

/// Parses the DZSA envelope and returns the usable servers. Individual malformed
/// entries are skipped instead of failing the whole list.
pub fn parse_and_normalize(payload: &[u8]) -> Result<Vec<Server>, String> {
    let envelope: Envelope =
        serde_json::from_slice(payload).map_err(|e| format!("response was not valid JSON ({e})"))?;
    if envelope.status != 0 {
        return Err(envelope
            .error
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| format!("DZSA API returned status {}", envelope.status)));
    }
    let result = envelope.result.ok_or_else(|| "DZSA API response had no result".to_string())?;
    let mut seen_ids = HashSet::new();
    let mut servers = Vec::with_capacity(result.len());
    for value in result {
        let Ok(raw) = serde_json::from_value::<RawServer>(value) else {
            continue;
        };
        let Some(server) = normalize_server(raw) else {
            continue;
        };
        if seen_ids.insert(server.id.clone()) {
            servers.push(server);
        }
    }
    Ok(servers)
}

// ---------------------------------------------------------------------------
// Cache
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct CacheFile {
    fetched_at: u64,
    servers: Vec<Server>,
}

pub fn read_cache(path: &Path) -> Option<(u64, Vec<Server>)> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > (MAX_RESPONSE_BYTES as u64) * 2 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let file: CacheFile = serde_json::from_slice(&bytes).ok()?;
    if file.fetched_at == 0 || file.servers.is_empty() {
        return None;
    }
    Some((file.fetched_at, file.servers))
}

pub fn write_cache(path: &Path, fetched_at: u64, servers: &[Server]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("could not create cache folder: {e}"))?;
    }
    let data = serde_json::to_vec(&CacheFile { fetched_at, servers: servers.to_vec() })
        .map_err(|e| format!("could not encode cache: {e}"))?;
    let mut tmp_os = path.as_os_str().to_owned();
    tmp_os.push(".tmp");
    let tmp = PathBuf::from(tmp_os);
    fs::write(&tmp, &data).map_err(|e| format!("could not write cache: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("could not finalize cache: {e}"))
}

async fn fetch_remote(client: &reqwest::Client, url: &str) -> Result<Vec<Server>, String> {
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("request failed: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("server answered HTTP {status}"));
    }
    if let Some(len) = response.content_length() {
        if len as usize > MAX_RESPONSE_BYTES {
            return Err("server list is too large".into());
        }
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("download was interrupted: {e}"))?
    {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err("server list is too large".into());
        }
        body.extend_from_slice(&chunk);
    }
    parse_and_normalize(&body)
}

/// Returns the server list from the network, falling back to the disk cache when the
/// request fails. A cache younger than 15 minutes is served without a network call
/// unless `force` is set.
pub async fn fetch_servers(
    client: &reqwest::Client,
    url: &str,
    force: bool,
    cache_path: Option<&Path>,
    now: u64,
) -> Result<ServerList, String> {
    let cached = cache_path.and_then(read_cache);
    if !force {
        if let Some((fetched_at, servers)) = &cached {
            if now.saturating_sub(*fetched_at) < CACHE_TTL_SECS {
                return Ok(ServerList {
                    servers: servers.clone(),
                    fetched_at: *fetched_at,
                    stale: false,
                    source: "cache".into(),
                    warning: None,
                });
            }
        }
    }
    match fetch_remote(client, url).await {
        Ok(servers) => {
            if let Some(path) = cache_path {
                // A failed cache write must not lose a successful fetch.
                let _ = write_cache(path, now, &servers);
            }
            Ok(ServerList {
                servers,
                fetched_at: now,
                stale: false,
                source: "network".into(),
                warning: None,
            })
        }
        Err(err) => {
            if let Some((fetched_at, servers)) = cached {
                let age_min = now.saturating_sub(fetched_at) / 60;
                return Ok(ServerList {
                    servers,
                    fetched_at,
                    stale: true,
                    source: "cache".into(),
                    warning: Some(format!(
                        "Could not refresh the server list ({err}). Showing cached servers from {age_min} minute(s) ago."
                    )),
                });
            }
            Err(format!(
                "Could not load the server list: {err}. No cached list is available yet."
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    const SAMPLE: &str = r#"{
        "created": "2026-12-21T20:46:49.091Z",
        "status": 0,
        "result": [
            {
                "name": "  Modded EU #1  ",
                "gamePort": 2302,
                "endpoint": { "ip": "203.0.113.10", "port": 27016 },
                "map": "chernarusplus",
                "players": 42,
                "maxPlayers": 60,
                "password": false,
                "firstPersonOnly": true,
                "time": "12:44",
                "verdict": "Verified",
                "mods": [
                    { "name": "CF", "steamWorkshopId": 1559212036 },
                    { "name": "CF duplicate", "steamWorkshopId": 1559212036 },
                    { "name": "", "steamWorkshopId": 1564026768 },
                    { "name": "Broken", "steamWorkshopId": 0 }
                ]
            },
            { "name": "No endpoint", "gamePort": 2302, "endpoint": null },
            { "name": "Zero port", "gamePort": 2302, "endpoint": { "ip": "203.0.113.11", "port": 0 } },
            { "name": "Bad host", "gamePort": 2302, "endpoint": { "ip": "http://evil", "port": 27016 } },
            { "name": "Duplicate", "gamePort": 2302, "endpoint": { "ip": "203.0.113.10", "port": 27016 } },
            { "name": 12345, "gamePort": 2302, "endpoint": { "ip": "203.0.113.12", "port": 27016 } },
            {
                "name": "Vanilla",
                "gamePort": 2402,
                "endpoint": { "ip": "203.0.113.13", "port": 27017 },
                "map": "",
                "players": 0,
                "maxPlayers": 1
            }
        ]
    }"#;

    #[test]
    fn normalizes_and_skips_bad_entries() {
        let servers = parse_and_normalize(SAMPLE.as_bytes()).unwrap();
        assert_eq!(servers.len(), 2);
        let s = &servers[0];
        assert_eq!(s.id, "203.0.113.10:2302:27016");
        assert_eq!(s.name, "Modded EU #1");
        assert_eq!(s.verdict.as_deref(), Some("verified"));
        assert!(s.first_person_only);
        assert_eq!(s.mods.len(), 2);
        assert_eq!(s.mods[0].steam_workshop_id, 1559212036);
        assert_eq!(s.mods[1].name, "Workshop #1564026768");
        let v = &servers[1];
        assert_eq!(v.name, "Vanilla");
        assert_eq!(v.map, "unknown");
        assert!(v.mods.is_empty());
    }

    #[test]
    fn envelope_errors_are_reported() {
        assert!(parse_and_normalize(b"not json").is_err());
        let e = parse_and_normalize(br#"{"status":1,"error":"Timeout has occurred"}"#).unwrap_err();
        assert_eq!(e, "Timeout has occurred");
        let e = parse_and_normalize(br#"{"status":2}"#).unwrap_err();
        assert!(e.contains("status 2"));
        assert!(parse_and_normalize(br#"{"status":0}"#).is_err());
    }

    #[test]
    fn normalizer_caps_mod_count() {
        let mods: Vec<String> = (1..=300)
            .map(|i| format!("{{\"name\":\"M{i}\",\"steamWorkshopId\":{i}}}"))
            .collect();
        let payload = format!(
            "{{\"status\":0,\"result\":[{{\"name\":\"Big\",\"gamePort\":2302,\"endpoint\":{{\"ip\":\"203.0.113.10\",\"port\":27016}},\"mods\":[{}]}}]}}",
            mods.join(",")
        );
        let servers = parse_and_normalize(payload.as_bytes()).unwrap();
        assert_eq!(servers[0].mods.len(), 256);
    }

    fn spawn_http_server(body: String, status_line: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        format!("http://{addr}/servers")
    }

    fn dead_url() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        format!("http://{addr}/servers")
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).build().unwrap()
    }

    #[tokio::test]
    async fn network_fetch_writes_cache_and_fresh_cache_skips_network() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("nested/servers.json");
        let url = spawn_http_server(SAMPLE.to_string(), "200 OK");
        let list = fetch_servers(&client(), &url, false, Some(&cache), 1_000).await.unwrap();
        assert_eq!(list.source, "network");
        assert!(!list.stale);
        assert_eq!(list.servers.len(), 2);
        assert!(cache.exists());

        // Fresh cache: the URL is unreachable but we never touch it.
        let cached = fetch_servers(&client(), &dead_url(), false, Some(&cache), 1_000 + 899)
            .await
            .unwrap();
        assert_eq!(cached.source, "cache");
        assert!(!cached.stale);
        assert!(cached.warning.is_none());
        assert_eq!(cached.fetched_at, 1_000);
        assert_eq!(cached.servers.len(), 2);
    }

    #[tokio::test]
    async fn expired_cache_falls_back_with_warning_when_api_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("servers.json");
        write_cache(&cache, 1_000, &parse_and_normalize(SAMPLE.as_bytes()).unwrap()).unwrap();
        let list = fetch_servers(&client(), &dead_url(), false, Some(&cache), 1_000 + CACHE_TTL_SECS)
            .await
            .unwrap();
        assert_eq!(list.source, "cache");
        assert!(list.stale);
        let warning = list.warning.unwrap();
        assert!(warning.contains("15 minute"), "{warning}");
        assert_eq!(list.servers.len(), 2);
    }

    #[tokio::test]
    async fn api_error_without_cache_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("servers.json");
        let url = spawn_http_server(r#"{"status":1,"error":"Timeout has occurred"}"#.into(), "200 OK");
        let err = fetch_servers(&client(), &url, true, Some(&cache), 1_000).await.unwrap_err();
        assert!(err.contains("Timeout has occurred"), "{err}");
        assert!(!cache.exists());

        let http_err = spawn_http_server("nope".into(), "503 Service Unavailable");
        let err = fetch_servers(&client(), &http_err, true, Some(&cache), 1_000).await.unwrap_err();
        assert!(err.contains("503"), "{err}");
    }

    #[tokio::test]
    async fn corrupt_cache_is_ignored_and_force_refreshes() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("servers.json");
        fs::write(&cache, b"{ definitely not json").unwrap();
        let list = fetch_servers(&client(), &dead_url(), false, Some(&cache), 1_000).await;
        assert!(list.is_err());

        let url = spawn_http_server(SAMPLE.to_string(), "200 OK");
        let list = fetch_servers(&client(), &url, true, Some(&cache), 2_000).await.unwrap();
        assert_eq!(list.source, "network");
        assert_eq!(list.fetched_at, 2_000);
        assert_eq!(read_cache(&cache).unwrap().0, 2_000);
    }

    // Network-dependent check against the real API; run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "hits the live dayzsalauncher.com API"]
    async fn live_api_returns_a_normalized_server_list() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("servers.json");
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .user_agent("Zeleno/test")
            .build()
            .unwrap();
        let list = fetch_servers(&http, SERVERS_URL, true, Some(&cache), now_unix())
            .await
            .unwrap();
        assert_eq!(list.source, "network");
        assert!(!list.stale);
        assert!(list.warning.is_none());
        assert!(list.servers.len() > 500, "only {} servers", list.servers.len());
        assert!(list.servers.iter().any(|s| !s.mods.is_empty()));
        assert!(list.servers.iter().all(|s| !s.ip.is_empty() && s.game_port != 0));
        assert!(cache.exists(), "network result should be cached");
    }
}

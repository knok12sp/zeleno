//! Workshop mods through the Steam client's UGC API (what DZSA Launcher does
//! through Steamworks). A single background thread owns the Steamworks client for
//! the lifetime of the process; Tauri commands talk to it over a channel.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use steamworks::{AppId, Client, ItemState, PublishedFileId};

/// DayZ's Steam app ID; Workshop subscriptions are made against it.
const DAYZ_APP_ID: u32 = 221100;
const TICK: Duration = Duration::from_millis(60);
const WORKER_TICK: Duration = Duration::from_millis(100);
const SUBSCRIBE_TIMEOUT: Duration = Duration::from_secs(20);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModStatus {
    pub id: u32,
    pub subscribed: bool,
    pub installed: bool,
    pub downloading: bool,
    pub download_pending: bool,
    pub needs_update: bool,
    /// Progress reported by Steam while a download is running (zero otherwise).
    pub downloaded: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubscribeResult {
    pub requested: usize,
    pub already_subscribed: usize,
    pub newly_subscribed: usize,
    /// IDs whose subscription request failed or did not answer in time.
    pub failed: Vec<u32>,
}

enum Request {
    Statuses { ids: Vec<u32>, reply: Sender<Result<Vec<ModStatus>, String>> },
    Subscribe { ids: Vec<u32>, reply: Sender<Result<SubscribeResult, String>> },
}

static WORKER: OnceLock<Mutex<Option<Sender<Request>>>> = OnceLock::new();

fn worker_slot() -> std::sync::MutexGuard<'static, Option<Sender<Request>>> {
    WORKER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn status_of(client: &Client, id: u32) -> ModStatus {
    let ugc = client.ugc();
    let file = PublishedFileId(u64::from(id));
    let state = ugc.item_state(file);
    let (downloaded, total) = ugc.item_download_info(file).unwrap_or((0, 0));
    ModStatus {
        id,
        subscribed: state.contains(ItemState::SUBSCRIBED),
        installed: state.contains(ItemState::INSTALLED),
        downloading: state.contains(ItemState::DOWNLOADING),
        download_pending: state.contains(ItemState::DOWNLOAD_PENDING),
        needs_update: state.contains(ItemState::NEEDS_UPDATE),
        downloaded,
        total,
    }
}

fn subscribe_blocking(client: &Client, ids: &[u32]) -> SubscribeResult {
    let ugc = client.ugc();
    let mut outcome = SubscribeResult {
        requested: ids.len(),
        already_subscribed: 0,
        newly_subscribed: 0,
        failed: Vec::new(),
    };
    // None = waiting for the callback, Some(true/false) = answered.
    let pending: Arc<Mutex<HashMap<u32, Option<bool>>>> = Arc::new(Mutex::new(HashMap::new()));
    for &id in ids {
        let file = PublishedFileId(u64::from(id));
        if ugc.item_state(file).contains(ItemState::SUBSCRIBED) {
            // Already subscribed (maybe left half-downloaded): nudge Steam to download it.
            ugc.download_item(file, true);
            outcome.already_subscribed += 1;
            continue;
        }
        pending.lock().unwrap().insert(id, None);
        let slot = Arc::clone(&pending);
        ugc.subscribe_item(file, move |result| {
            if let Some(entry) = slot.lock().unwrap().get_mut(&id) {
                *entry = Some(result.is_ok());
            }
        });
    }

    let deadline = Instant::now() + SUBSCRIBE_TIMEOUT;
    let answers = loop {
        client.run_callbacks();
        let snapshot = pending.lock().unwrap().clone();
        if snapshot.values().all(|answer| answer.is_some()) || Instant::now() >= deadline {
            break snapshot;
        }
        std::thread::sleep(TICK);
    };
    for (id, answer) in answers {
        match answer {
            Some(true) => {
                outcome.newly_subscribed += 1;
                client.ugc().download_item(PublishedFileId(u64::from(id)), true);
            }
            // Explicit error, or the callback never arrived (reported as failed so the
            // UI can offer the manual "Open in Steam" fallback).
            _ => outcome.failed.push(id),
        }
    }
    outcome.failed.sort_unstable();
    outcome
}

fn worker_loop(client: &Client, requests: Receiver<Request>) {
    loop {
        match requests.recv_timeout(WORKER_TICK) {
            Ok(Request::Statuses { ids, reply }) => {
                let statuses = ids.iter().map(|&id| status_of(client, id)).collect();
                let _ = reply.send(Ok(statuses));
            }
            Ok(Request::Subscribe { ids, reply }) => {
                let _ = reply.send(Ok(subscribe_blocking(client, &ids)));
                client.run_callbacks();
            }
            Err(RecvTimeoutError::Timeout) => client.run_callbacks(),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn spawn_worker() -> Result<Sender<Request>, String> {
    let (sender, requests) = mpsc::channel::<Request>();
    let (init_tx, init_rx) = mpsc::channel::<Result<(), String>>();
    std::thread::Builder::new()
        .name("steam-workshop".into())
        .spawn(move || match Client::init_app(AppId(DAYZ_APP_ID)) {
            Ok(client) => {
                let _ = init_tx.send(Ok(()));
                worker_loop(&client, requests);
                // Leaving the loop drops the client, which shuts SteamAPI down.
            }
            Err(error) => {
                let _ = init_tx.send(Err(format!(
                    "Could not connect to Steam. Make sure Steam is running and you are logged in, then try again. ({error})"
                )));
            }
        })
        .map_err(|error| format!("Could not start the Steam Workshop worker: {error}"))?;
    match init_rx.recv_timeout(Duration::from_secs(20)) {
        Ok(Ok(())) => Ok(sender),
        Ok(Err(message)) => Err(message),
        Err(_) => Err("Steam did not answer while starting the Workshop client".into()),
    }
}

fn request<T>(build: impl Fn(Sender<Result<T, String>>) -> Request) -> Result<T, String> {
    let mut slot = worker_slot();
    for attempt in 0..2 {
        if slot.is_none() {
            *slot = Some(spawn_worker()?);
        }
        let sender = slot.as_ref().expect("worker sender").clone();
        let (reply_tx, reply_rx) = mpsc::channel();
        if sender.send(build(reply_tx)).is_ok() {
            drop(slot);
            return reply_rx
                .recv_timeout(REQUEST_TIMEOUT)
                .map_err(|_| "Steam did not answer in time".to_string())?;
        }
        // The worker thread ended (for example Steam restarted); retry once with a new one.
        *slot = None;
        if attempt == 1 {
            break;
        }
    }
    Err("The Steam Workshop worker stopped unexpectedly".into())
}

/// Returns Steam's state for each Workshop item. Never fails because a single
/// item is unknown; unknown items simply come back not subscribed and not installed.
pub fn statuses(ids: &[u32]) -> Result<Vec<ModStatus>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    request(|reply| Request::Statuses { ids: ids.to_vec(), reply })
}

/// Subscribes to each Workshop item through Steam and asks Steam to start downloading.
pub fn subscribe(ids: &[u32]) -> Result<SubscribeResult, String> {
    if ids.is_empty() {
        return Ok(SubscribeResult {
            requested: 0,
            already_subscribed: 0,
            newly_subscribed: 0,
            failed: Vec::new(),
        });
    }
    request(|reply| Request::Subscribe { ids: ids.to_vec(), reply })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "live: talks to the running Steam client"]
    fn live_statuses_report_an_installed_mod() {
        let list = statuses(&[1559212036]).unwrap();
        assert_eq!(list.len(), 1);
        assert!(
            list[0].subscribed && list[0].installed,
            "expected mod 1559212036 to be subscribed and installed: {:?}",
            list[0]
        );
    }

    #[test]
    #[ignore = "live: subscribes the running Steam account to the IDs in ZELENO_TEST_MOD_IDS"]
    fn live_subscribe_env_mod_ids() {
        let raw = std::env::var("ZELENO_TEST_MOD_IDS").expect("set ZELENO_TEST_MOD_IDS");
        let ids: Vec<u32> = raw
            .split(',')
            .filter_map(|part| part.trim().parse::<u32>().ok())
            .collect();
        assert!(!ids.is_empty(), "no valid IDs in ZELENO_TEST_MOD_IDS");
        let outcome = subscribe(&ids).unwrap();
        println!("subscribe outcome: {outcome:?}");
        assert!(outcome.failed.is_empty(), "subscription failures: {:?}", outcome.failed);
        let list = statuses(&ids).unwrap();
        for status in &list {
            println!("{status:?}");
        }
        assert!(list.iter().all(|status| status.subscribed));
    }
}

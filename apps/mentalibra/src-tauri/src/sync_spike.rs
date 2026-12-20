//! Tauri commands for the M0 sync spike (issue #1).
//!
//! Spike only: the entry and the device key are stored unencrypted in the app
//! data folder so that the device keeps its address across restarts. Real
//! storage is encrypted (issue #12) and real pairing checks who may connect
//! (issue #13). Never put real family data into this test entry.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use automerge::AutoCommit;
use iroh::{Endpoint, EndpointId, SecretKey, endpoint::presets};
use mentalibra_sync::{
    peer::{PathKind, SyncNode},
    spike::{entry_text, set_entry_text},
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::OnceCell;

/// Event sent to the UI when a peer changed the entry.
const CHANGED_EVENT: &str = "sync-spike-changed";
const KEY_FILE: &str = "sync-spike.key";
const DOC_FILE: &str = "sync-spike.automerge";

/// Lazily started sync node, shared by all commands.
#[derive(Debug, Default)]
pub struct SpikeState {
    node: OnceCell<Spike>,
}

#[derive(Debug)]
struct Spike {
    node: SyncNode,
    doc: Arc<Mutex<AutoCommit>>,
    dir: PathBuf,
}

#[derive(Debug, Serialize)]
pub struct SpikeStatus {
    endpoint_id: String,
    entry: String,
}

#[derive(Debug, Serialize)]
pub struct SpikeReport {
    connect_ms: u128,
    total_ms: u128,
    path: &'static str,
    changed: bool,
    sent_frames: usize,
    entry: String,
}

async fn spike<'a>(app: &AppHandle, state: &'a SpikeState) -> Result<&'a Spike, String> {
    state
        .node
        .get_or_try_init(|| start(app.clone()))
        .await
        .map_err(|error| format!("could not start sync: {error}"))
}

async fn start(app: AppHandle) -> Result<Spike, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let secret_key = load_or_create_key(&dir.join(KEY_FILE))?;
    let doc = match std::fs::read(dir.join(DOC_FILE)) {
        Ok(bytes) => AutoCommit::load(&bytes).map_err(|e| e.to_string())?,
        Err(_) => AutoCommit::new(),
    };
    let doc = Arc::new(Mutex::new(doc));

    // n0 defaults: public relays and DNS lookup so that phones on mobile data
    // can find the laptop. Relays only see encrypted QUIC packets.
    let endpoint = Endpoint::builder(presets::N0)
        .dns_resolver(
            // No public name servers, see `network.rs` in mentalibra-sync.
            iroh::dns::DnsResolver::builder()
                .with_system_defaults()
                .disable_fallback()
                .build(),
        )
        .secret_key(secret_key)
        .bind()
        .await
        .map_err(|e| e.to_string())?;

    let on_change = {
        let app = app.clone();
        let doc = doc.clone();
        let dir = dir.clone();
        Arc::new(move || {
            let text = {
                let mut doc = lock(&doc);
                save(&dir, &mut doc);
                entry_text(&doc)
            };
            let _ = app.emit(CHANGED_EVENT, text);
        })
    };
    let node = SyncNode::spawn(endpoint, doc.clone(), on_change);
    Ok(Spike { node, doc, dir })
}

fn load_or_create_key(path: &Path) -> Result<SecretKey, String> {
    if let Ok(bytes) = std::fs::read(path)
        && let Ok(bytes) = <[u8; 32]>::try_from(bytes.as_slice())
    {
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let key = SecretKey::generate();
    std::fs::write(path, key.to_bytes()).map_err(|e| e.to_string())?;
    Ok(key)
}

fn save(dir: &Path, doc: &mut AutoCommit) {
    if let Err(error) = std::fs::write(dir.join(DOC_FILE), doc.save()) {
        eprintln!("sync spike: could not save entry: {error}");
    }
}

fn lock(doc: &Mutex<AutoCommit>) -> std::sync::MutexGuard<'_, AutoCommit> {
    doc.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
pub async fn sync_spike_status(
    app: AppHandle,
    state: State<'_, SpikeState>,
) -> Result<SpikeStatus, String> {
    let spike = spike(&app, &state).await?;
    Ok(SpikeStatus {
        endpoint_id: spike.node.id().to_string(),
        entry: entry_text(&lock(&spike.doc)),
    })
}

#[tauri::command]
pub async fn sync_spike_set_entry(
    app: AppHandle,
    state: State<'_, SpikeState>,
    text: String,
) -> Result<(), String> {
    let spike = spike(&app, &state).await?;
    let mut doc = lock(&spike.doc);
    set_entry_text(&mut doc, &text).map_err(|e| e.to_string())?;
    save(&spike.dir, &mut doc);
    Ok(())
}

#[tauri::command]
pub async fn sync_spike_sync(
    app: AppHandle,
    state: State<'_, SpikeState>,
    peer: String,
) -> Result<SpikeReport, String> {
    let spike = spike(&app, &state).await?;
    let peer: EndpointId = peer
        .trim()
        .parse()
        .map_err(|e| format!("invalid device id: {e}"))?;
    let report = spike
        .node
        .sync_with(peer)
        .await
        .map_err(|e| e.to_string())?;
    let entry = {
        let mut doc = lock(&spike.doc);
        save(&spike.dir, &mut doc);
        entry_text(&doc)
    };
    Ok(SpikeReport {
        connect_ms: report.connect.as_millis(),
        total_ms: report.total.as_millis(),
        path: match report.path {
            PathKind::Direct => "direct",
            PathKind::Relay => "relay",
            PathKind::Unknown => "unknown",
        },
        changed: report.outcome.changed,
        sent_frames: report.outcome.sent_frames,
        entry,
    })
}

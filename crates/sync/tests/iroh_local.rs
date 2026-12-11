//! Two iroh endpoints on this machine sync the spike entry over loopback.
//! No relay and no address lookup: this test needs no internet.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use automerge::AutoCommit;
use iroh::{Endpoint, endpoint::presets};
use mentalibra_sync::{
    peer::{PathKind, SyncNode},
    spike::{entry_text, set_entry_text},
};

async fn local_node(text: Option<&str>) -> (SyncNode, Arc<Mutex<AutoCommit>>, Arc<AtomicUsize>) {
    let endpoint = Endpoint::builder(presets::Minimal)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .bind()
        .await
        .unwrap();
    let mut doc = AutoCommit::new();
    if let Some(text) = text {
        set_entry_text(&mut doc, text).unwrap();
    }
    let doc = Arc::new(Mutex::new(doc));
    let changes = Arc::new(AtomicUsize::new(0));
    let counter = changes.clone();
    let node = SyncNode::spawn(
        endpoint,
        doc.clone(),
        Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }),
    );
    (node, doc, changes)
}

/// Fails instead of hanging when a sync never finishes.
async fn within<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(std::time::Duration::from_secs(10), future)
        .await
        .expect("timed out")
}

#[tokio::test(flavor = "multi_thread")]
async fn entry_syncs_in_both_directions_over_iroh() {
    let (phone, phone_doc, phone_changes) = local_node(Some("Buy milk")).await;
    let (laptop, laptop_doc, laptop_changes) = local_node(None).await;

    // Phone → laptop.
    let report = within(phone.sync_with(laptop.endpoint().addr()))
        .await
        .unwrap();
    assert_eq!(entry_text(&laptop_doc.lock().unwrap()), "Buy milk");
    assert_eq!(report.path, PathKind::Direct);
    assert!(!report.outcome.changed);
    assert!(report.connect <= report.total);
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(laptop_changes.load(Ordering::SeqCst), 1);

    // Laptop edits, then starts the sync itself: laptop → phone.
    set_entry_text(&mut laptop_doc.lock().unwrap(), "Buy bread").unwrap();
    let report = within(laptop.sync_with(phone.endpoint().addr()))
        .await
        .unwrap();
    assert_eq!(entry_text(&phone_doc.lock().unwrap()), "Buy bread");
    assert!(!report.outcome.changed);
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(phone_changes.load(Ordering::SeqCst), 1);

    // Nothing new: no change callbacks.
    within(phone.sync_with(laptop.endpoint().addr()))
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(laptop_changes.load(Ordering::SeqCst), 1);

    let phone_endpoint = phone.endpoint().clone();
    within(phone.shutdown()).await.unwrap();
    assert!(phone_endpoint.is_closed());
    within(laptop.shutdown()).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn initiator_learns_changes_from_responder() {
    let (phone, phone_doc, _) = local_node(None).await;
    let (laptop, _, _) = local_node(Some("Dentist on Friday")).await;
    let report = within(phone.sync_with(laptop.endpoint().addr()))
        .await
        .unwrap();
    assert!(report.outcome.changed);
    assert_eq!(entry_text(&phone_doc.lock().unwrap()), "Dentist on Friday");
    assert_ne!(phone.id(), laptop.id());
    within(phone.shutdown()).await.unwrap();
    within(laptop.shutdown()).await.unwrap();
}

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use asrx_p2p::crypto::blake3_hex;
use asrx_p2p::network::{DevicePowerSnapshot, VoteKind};
use asrx_p2p::storage::{ChatDb, HistoryStore, StoragePaths};
use asrx_p2p::types::TorrentCategory;
use asrx_p2p::ui_bridge::{
    spawn_p2p_worker_thread, IdentityExportMode, IdentityImportSource, P2pBridgeHandle,
    P2pStatusView, P2pUiCommand, P2pUiEvent, P2pUiSink, P2pWorkerConfig,
};

static PART6_NET_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_test_dir(tag: &str) -> PathBuf {
    let n = PART6_NET_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("asrx_p2p_p6_net_{tag}_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[derive(Default)]
struct RecordingSink {
    events: Mutex<Vec<P2pUiEvent>>,
}

impl RecordingSink {
    fn snapshot(&self) -> Vec<P2pUiEvent> {
        self.events.lock().expect("lock").clone()
    }

    fn wait_for<F>(&self, timeout: Duration, pred: F) -> P2pUiEvent
    where
        F: Fn(&P2pUiEvent) -> bool,
    {
        let start = Instant::now();
        loop {
            {
                let guard = self.events.lock().expect("lock");
                if let Some(found) = guard.iter().rev().find(|ev| pred(ev)) {
                    return found.clone();
                }
            }
            assert!(
                start.elapsed() < timeout,
                "timed out waiting for expected P2pUiEvent; recorded={:?}",
                self.snapshot()
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl P2pUiSink for RecordingSink {
    fn emit(&self, event: P2pUiEvent) {
        self.events.lock().expect("lock").push(event);
    }
}

fn desktop_power() -> DevicePowerSnapshot {
    DevicePowerSnapshot {
        is_android: false,
        is_unmetered_wifi: true,
        is_foreground: true,
        is_charging: true,
    }
}

fn send_sync(handle: &P2pBridgeHandle, cmd: P2pUiCommand) {
    assert!(handle.try_send(cmd), "worker command channel unexpectedly full/closed");
}

#[test]
fn eco_mode_starts_idle_toggles_iroh_and_shuts_down_cleanly() {
    let dir = temp_test_dir("eco_toggle");
    let sink = Arc::new(RecordingSink::default());
    let mut cfg = P2pWorkerConfig::portable_default(StoragePaths::from_root(dir.clone()));
    cfg.runtime_policy.enabled = false;
    cfg.use_local_minimal_preset = true;
    cfg.pow_difficulty_bits = Some(4);

    let (handle, join) =
        spawn_p2p_worker_thread(cfg, sink.clone(), desktop_power()).expect("spawn worker");

    // Initial Eco-mode state must NOT spin up sockets / iroh.
    let init_ev = sink.wait_for(Duration::from_secs(5), |ev| {
        matches!(ev, P2pUiEvent::StatusChanged(_))
    });
    let P2pUiEvent::StatusChanged(st0) = init_ev else {
        unreachable!();
    };
    assert!(!st0.enabled);
    assert!(!st0.running);

    // Toggle P2P ON -> iroh Endpoint binds and yields non-empty EndpointId.
    send_sync(&handle, P2pUiCommand::SetEnabled(true));
    let running_ev = sink.wait_for(Duration::from_secs(10), |ev| {
        matches!(ev, P2pUiEvent::StatusChanged(s) if s.enabled && s.running && !s.endpoint_id_full.is_empty())
    });
    let P2pUiEvent::StatusChanged(st1): P2pUiEvent = running_ev else {
        unreachable!();
    };
    assert!(st1.running);

    // Toggle relay-only privacy flag cleanly.
    send_sync(&handle, P2pUiCommand::SetRelayOnly(true));
    let relay_ev = sink.wait_for(Duration::from_secs(10), |ev| {
        matches!(ev, P2pUiEvent::StatusChanged(s) if s.relay_only)
    });
    assert!(matches!(
        relay_ev,
        P2pUiEvent::StatusChanged(P2pStatusView { relay_only: true, .. })
    ));

    // Toggle Eco-mode back OFF -> cleanly stops network.
    send_sync(&handle, P2pUiCommand::SetEnabled(false));
    let stopped_ev = sink.wait_for(Duration::from_secs(10), |ev| {
        matches!(ev, P2pUiEvent::StatusChanged(s) if !s.enabled && !s.running)
    });
    assert!(matches!(stopped_ev, P2pUiEvent::StatusChanged(_)));

    send_sync(&handle, P2pUiCommand::Shutdown);
    join.join().expect("clean worker join");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn offline_dm_queue_catalog_pow_and_portable_identity_conflict_detection() {
    let dir_a = temp_test_dir("node_a");
    let dir_b = temp_test_dir("node_b");
    let sink_a = Arc::new(RecordingSink::default());

    let mut cfg_a = P2pWorkerConfig::portable_default(StoragePaths::from_root(dir_a.clone()));
    cfg_a.runtime_policy.enabled = true;
    cfg_a.use_local_minimal_preset = true;
    cfg_a.pow_difficulty_bits = Some(4);

    let (handle_a, join_a) =
        spawn_p2p_worker_thread(cfg_a, sink_a.clone(), desktop_power()).expect("spawn worker A");

    let P2pUiEvent::StatusChanged(st_a) = sink_a.wait_for(Duration::from_secs(10), |ev| {
        matches!(ev, P2pUiEvent::StatusChanged(s) if s.running && !s.endpoint_id_full.is_empty())
    }) else {
        unreachable!();
    };

    // 1. Offline DM should persist message + enqueue outgoing store-and-forward retry.
    let unreachable_peer = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    send_sync(
        &handle_a,
        P2pUiCommand::SendMessage {
            chat_id: format!("dm:{unreachable_peer}"),
            text: "Проверка офлайн-доставки".into(),
            recipient_peer_id: Some(unreachable_peer.into()),
        },
    );
    let _ = sink_a.wait_for(Duration::from_secs(5), |ev| {
        matches!(ev, P2pUiEvent::MessageReceived { chat_id, .. } if chat_id.starts_with("dm:"))
    });

    // 2. Software catalog publish without 64-hex BLAKE3 must emit error toast; valid publish + vote succeeds.
    send_sync(
        &handle_a,
        P2pUiCommand::PublishCatalogItem {
            room_id: "catalog:official".into(),
            category: TorrentCategory::Software,
            title: "Bad Software Release".into(),
            version_or_year: "1.0".into(),
            tags: vec!["test".into()],
            description: "No hash".into(),
            magnet_uri: Some("magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()),
            file_ticket: None,
            content_blake3: "short".into(),
        },
    );
    let _ = sink_a.wait_for(Duration::from_secs(5), |ev| {
        matches!(ev, P2pUiEvent::Toast { is_error: true, .. })
    });

    let valid_hash = blake3_hex(b"portable-asrx-release");
    send_sync(
        &handle_a,
        P2pUiCommand::PublishCatalogItem {
            room_id: "catalog:official".into(),
            category: TorrentCategory::Software,
            title: "AsrX Portable".into(),
            version_or_year: "2.0".into(),
            tags: vec!["rust".into(), "portable".into()],
            description: "Verified release".into(),
            magnet_uri: Some("magnet:?xt=urn:btih:1111111111111111111111111111111111111111".into()),
            file_ticket: None,
            content_blake3: valid_hash,
        },
    );
    let P2pUiEvent::CatalogItemUpdated(published) = sink_a.wait_for(Duration::from_secs(5), |ev| {
        matches!(ev, P2pUiEvent::CatalogItemUpdated(item) if item.title == "AsrX Portable")
    }) else {
        unreachable!();
    };

    send_sync(
        &handle_a,
        P2pUiCommand::VoteCatalogItem {
            room_id: "catalog:official".into(),
            item_id: published.id.clone(),
            kind: VoteKind::Approve,
        },
    );
    let _ = sink_a.wait_for(Duration::from_secs(5), |ev| {
        matches!(
            ev,
            P2pUiEvent::CatalogItemUpdated(item) if item.id == published.id && item.approve_score > 0.0
        )
    });

    // 3. Export BIP39 (24 words) AND encrypted .axid backup from worker A.
    let bip39_path = dir_a.join("exports/seed_24.txt");
    send_sync(
        &handle_a,
        P2pUiCommand::ExportIdentity {
            mode: IdentityExportMode::Bip39Words24,
            out_path: Some(bip39_path.clone()),
            passphrase: None,
        },
    );
    let _ = sink_a.wait_for(Duration::from_secs(5), |ev| {
        matches!(ev, P2pUiEvent::IdentityExported { path: Some(_), .. })
    });
    let phrase = fs::read_to_string(&bip39_path).expect("read bip39 phrase");
    assert_eq!(phrase.split_whitespace().count(), 24);

    let axid_path = dir_a.join("exports/backup.axid");
    send_sync(
        &handle_a,
        P2pUiCommand::ExportIdentity {
            mode: IdentityExportMode::EncryptedFile,
            out_path: Some(axid_path.clone()),
            passphrase: Some("portable-secret-123".into()),
        },
    );
    let _ = sink_a.wait_for(Duration::from_secs(5), |ev| {
        matches!(
            ev,
            P2pUiEvent::IdentityExported { path: Some(p), .. } if p.ends_with("backup.axid")
        )
    });

    send_sync(&handle_a, P2pUiCommand::Shutdown);
    join_a.join().expect("join A");

    // Verify SQLite persisted both the queued DM message and published catalog item cleanly.
    let db_a = ChatDb::open(&StoragePaths::from_root(dir_a.clone()).chat_db).expect("open A db");
    let msgs = db_a
        .list_messages(&format!("dm:{unreachable_peer}"), 10, None)
        .expect("list dm");
    assert_eq!(msgs.len(), 1);
    let cat_hits = db_a
        .search_catalog_fts(Some("catalog:official"), Some(TorrentCategory::Software), "AsrX", 10)
        .expect("catalog fts");
    assert_eq!(cat_hits.len(), 1);
    drop(db_a);

    // 4. Spin up Worker B in separate portable folder, import BIP39 & .axid, expect same EndpointId + multi-device warning.
    let sink_b = Arc::new(RecordingSink::default());
    let mut cfg_b = P2pWorkerConfig::portable_default(StoragePaths::from_root(dir_b.clone()));
    cfg_b.runtime_policy.enabled = true;
    cfg_b.use_local_minimal_preset = true;
    cfg_b.pow_difficulty_bits = Some(4);

    let (handle_b, join_b) =
        spawn_p2p_worker_thread(cfg_b, sink_b.clone(), desktop_power()).expect("spawn worker B");
    let _ = sink_b.wait_for(Duration::from_secs(10), |ev| {
        matches!(ev, P2pUiEvent::StatusChanged(s) if s.running)
    });

    send_sync(
        &handle_b,
        P2pUiCommand::ImportIdentity {
            source: IdentityImportSource::Bip39Phrase(phrase),
            passphrase: None,
        },
    );
    let P2pUiEvent::IdentityImported {
        endpoint_id_short: imported_short_1,
        conflict_warning: warn_1,
    } = sink_b.wait_for(Duration::from_secs(5), |ev| {
        matches!(ev, P2pUiEvent::IdentityImported { .. })
    }) else {
        unreachable!();
    };
    assert_eq!(imported_short_1, st_a.endpoint_id_short);
    assert!(warn_1.is_some(), "BIP39 restore should warn about multi-device copy");

    send_sync(
        &handle_b,
        P2pUiCommand::ImportIdentity {
            source: IdentityImportSource::EncryptedFile(axid_path),
            passphrase: Some("portable-secret-123".into()),
        },
    );
    let P2pUiEvent::IdentityImported {
        endpoint_id_short: imported_short_2,
        ..
    } = sink_b.wait_for(Duration::from_secs(5), |ev| {
        matches!(ev, P2pUiEvent::IdentityImported { .. })
    }) else {
        unreachable!();
    };
    assert_eq!(imported_short_2, st_a.endpoint_id_short);

    send_sync(&handle_b, P2pUiCommand::Shutdown);
    join_b.join().expect("join B");

    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
}

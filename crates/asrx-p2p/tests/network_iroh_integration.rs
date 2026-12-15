//! Real 2-node `iroh` integration tests (offline loopback via `EndpointConfig::local_minimal()`):
//! 1. Direct 1-to-1 messaging with automatic `AckKind::Delivered`.
//! 2. BLAKE3 chunked file transfer over `ALPN_FILES` with partial `ChunkBitmap` resume + live `ChunkChallenge`/`ChunkProof`.
//! 3. Group Anti-Entropy delta catch-up over `ALPN_SYNC`.
//! 4. `CatalogSnapshot` verification (guardian quorum AND >=3 independent peer consensus + delta follow-up).
//! 5. 2-node `iroh-gossip` room broadcast over `ALPN_GOSSIP`.

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ed25519_dalek::{Signer, SigningKey};
use iroh::protocol::Router;
use tokio::sync::mpsc;

use asrx_p2p::crypto::{GuardianKey, GuardianSignature, QuorumKeySet};
use asrx_p2p::hlc::HlcTimestamp;
use asrx_p2p::network::endpoint::{
    send_direct_packet, AsrxEndpoint, DirectMessageHandler, EndpointConfig, ALPN_DIRECT_MSG,
    ALPN_FILES, ALPN_SYNC,
};
use asrx_p2p::network::files::{
    build_chunk_challenge, download_file_with_resume, read_file_chunk, send_chunk_challenge_rpc,
    verify_chunk_proof, ChunkBitmap, FileSeedRegistry, FileTransferHandler, MandatorySeedAssetKind,
};
use asrx_p2p::network::gossip::{next_gossip_packet, GossipService, ALPN_GOSSIP};
use asrx_p2p::network::identity::{generate_session_nonce, IdentityVault};
use asrx_p2p::network::policy::{DevicePowerSnapshot, P2pRuntimePolicy};
use asrx_p2p::network::protocol::{
    compute_catalog_snapshot_hash, AckKind, CatalogCategory, CatalogSnapshotPacket,
    CatalogSummaryItem, MessagePacket, NetRoomType, PacketBody, VersionedPacket,
};
use asrx_p2p::network::sync::{
    run_group_anti_entropy_round, CatalogSnapshotVerifier, SnapshotAcceptanceReason,
    SyncProtocolHandler, SyncStore,
};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("asrx_iroh_it_{name}_{nanos}"));
    let _ = fs::create_dir_all(&p);
    p
}

fn make_message_packet(id: &str, room: &str, sender: &str, wall_ms: u64, text: &str, nonce: u64) -> VersionedPacket {
    VersionedPacket::new(
        nonce,
        PacketBody::Message(MessagePacket {
            id: id.into(),
            chat_id: room.into(),
            sender_id: sender.into(),
            hlc_timestamp: HlcTimestamp::new(wall_ms, 0, sender),
            key_epoch: 1,
            content: text.into(),
            pow_nonce: None,
            signature: vec![0u8; 64],
            attachments_meta: Vec::new(),
        }),
    )
}

#[tokio::test]
async fn two_node_direct_messaging_files_resume_sync_and_gossip() {
    let work_dir = temp_dir("full");
    let id_a = IdentityVault::generate_unique_device(1_700_000_000).expect("id_a");
    let id_b = IdentityVault::generate_unique_device(1_700_000_001).expect("id_b");
    let nonce_a = generate_session_nonce().expect("nonce_a");
    let nonce_b = generate_session_nonce().expect("nonce_b");

    let ep_a = AsrxEndpoint::bind(id_a.to_iroh_secret_key(), EndpointConfig::local_minimal())
        .await
        .expect("bind A");
    let ep_b = AsrxEndpoint::bind(id_b.to_iroh_secret_key(), EndpointConfig::local_minimal())
        .await
        .expect("bind B");

    // Seed each other's local addresses into MemoryLookup (zero external relay needed)
    let addr_a = ep_a.addr();
    let addr_b = ep_b.addr();
    ep_a.register_endpoint_addr(addr_b.clone());
    ep_b.register_endpoint_addr(addr_a.clone());

    // Prepare stores, registries, and gossip handlers on both nodes
    let (direct_tx_a, _direct_rx_a) = mpsc::channel(16);
    let (direct_tx_b, mut direct_rx_b) = mpsc::channel(16);

    let sync_store_a = SyncStore::new();
    let sync_store_b = SyncStore::new();

    let enabled_policy = P2pRuntimePolicy {
        enabled: true,
        ..P2pRuntimePolicy::default()
    };
    let registry_a = FileSeedRegistry::new(
        id_a.clone(),
        enabled_policy.clone(),
        DevicePowerSnapshot::default(),
    );
    let registry_b = FileSeedRegistry::new(
        id_b.clone(),
        enabled_policy,
        DevicePowerSnapshot::default(),
    );

    let gossip_a = GossipService::spawn(ep_a.endpoint());
    let gossip_b = GossipService::spawn(ep_b.endpoint());

    let router_a = Router::builder(ep_a.endpoint().clone())
        .accept(
            ALPN_DIRECT_MSG,
            DirectMessageHandler::new(id_a.endpoint_id_hex(), nonce_a, direct_tx_a),
        )
        .accept(ALPN_SYNC, SyncProtocolHandler::new(sync_store_a.clone(), nonce_a))
        .accept(ALPN_FILES, FileTransferHandler::new(registry_a.clone()))
        .accept(ALPN_GOSSIP, gossip_a.protocol_handler())
        .spawn();

    let router_b = Router::builder(ep_b.endpoint().clone())
        .accept(
            ALPN_DIRECT_MSG,
            DirectMessageHandler::new(id_b.endpoint_id_hex(), nonce_b, direct_tx_b),
        )
        .accept(ALPN_SYNC, SyncProtocolHandler::new(sync_store_b.clone(), nonce_b))
        .accept(ALPN_FILES, FileTransferHandler::new(registry_b.clone()))
        .accept(ALPN_GOSSIP, gossip_b.protocol_handler())
        .spawn();

    // --- 1. Direct message exchange with automatic AckKind::Delivered ---
    let direct_msg = make_message_packet(
        "dm-001",
        "direct:ab",
        &id_a.endpoint_id_hex(),
        1_700_000_010_000,
        "Привет по прямому QUIC!",
        nonce_a,
    );
    let ack_opt = send_direct_packet(&ep_a, addr_b.clone(), &direct_msg)
        .await
        .expect("send direct");
    match ack_opt.expect("ack expected").body {
        PacketBody::Ack(ack) => {
            assert_eq!(ack.message_id, "dm-001");
            assert_eq!(ack.kind, AckKind::Delivered);
        }
        other => panic!("expected Ack packet, got {other:?}"),
    }
    let received_b = tokio::time::timeout(Duration::from_secs(3), direct_rx_b.recv())
        .await
        .expect("recv timeout")
        .expect("received message on B");
    assert_eq!(received_b.remote_peer, ep_a.id());

    // --- 2. Chunked BLAKE3 file transfer with partial bitmap resume + ChunkChallenge/Proof ---
    let src_file = work_dir.join("seed_release.bin");
    let file_bytes: Vec<u8> = (0..(16 * 1024 * 3 + 512)).map(|i| (i % 199) as u8).collect();
    fs::write(&src_file, &file_bytes).expect("write src");

    let chunk_size = 16 * 1024u32;
    let ticket = registry_a
        .register_file(
            &src_file,
            chunk_size,
            Some(MandatorySeedAssetKind::LatestAppRelease),
            Some(vec![9u8; 512]),
        )
        .expect("register seed");
    assert_eq!(ticket.total_chunks(), 4);

    // Pre-populate chunk 0 on Node B to simulate an interrupted download resuming from bitmap
    let dst_file = work_dir.join("downloaded_release.bin");
    let mut partial = vec![0u8; file_bytes.len()];
    partial[..chunk_size as usize].copy_from_slice(&file_bytes[..chunk_size as usize]);
    fs::write(&dst_file, &partial).expect("write partial");

    let mut bitmap = ChunkBitmap::new(ticket.total_chunks());
    bitmap.mark_received(0);
    let fetched = download_file_with_resume(&ep_b, addr_a.clone(), &ticket, &dst_file, &mut bitmap)
        .await
        .expect("resume download");
    assert_eq!(fetched, 3, "should fetch only the 3 missing chunks");
    assert!(bitmap.is_complete());
    assert_eq!(fs::read(&dst_file).expect("read dst"), file_bytes);

    // Live ChunkChallenge / ChunkProof over ALPN_FILES
    let challenge = build_chunk_challenge(&ticket.file_blake3, 2).expect("challenge");
    let proof = send_chunk_challenge_rpc(&ep_b, addr_a.clone(), challenge.clone())
        .await
        .expect("proof rpc");
    let (_, expected_chunk_hash) = read_file_chunk(&src_file, chunk_size, 2).expect("chunk2");
    assert!(verify_chunk_proof(&challenge, &proof, &expected_chunk_hash).is_ok());

    // --- 3. Group Anti-Entropy delta catch-up over ALPN_SYNC ---
    let now_ms = asrx_p2p::hlc::current_wall_ms();
    let p1 = make_message_packet("g1", "geo:ru:general", &id_a.endpoint_id_hex(), now_ms - 3000, "one", nonce_a);
    let p2 = make_message_packet("g2", "geo:ru:general", &id_a.endpoint_id_hex(), now_ms - 2000, "two", nonce_a);
    let p3 = make_message_packet("g3", "geo:ru:general", &id_a.endpoint_id_hex(), now_ms - 1000, "three", nonce_a);
    sync_store_a
        .record_packet("geo:ru:general", "g1", HlcTimestamp::new(now_ms - 3000, 0, "a"), p1.clone())
        .expect("rec1");
    sync_store_a
        .record_packet("geo:ru:general", "g2", HlcTimestamp::new(now_ms - 2000, 0, "a"), p2)
        .expect("rec2");
    sync_store_a
        .record_packet("geo:ru:general", "g3", HlcTimestamp::new(now_ms - 1000, 0, "a"), p3)
        .expect("rec3");
    // Node B already knows p1
    sync_store_b
        .record_packet("geo:ru:general", "g1", HlcTimestamp::new(now_ms - 3000, 0, "a"), p1)
        .expect("rec1 b");

    let synced = run_group_anti_entropy_round(
        &ep_b,
        &sync_store_b,
        &[addr_a.clone()],
        nonce_b,
        "geo:ru:general",
        None,
        64,
    )
    .await
    .expect("anti-entropy");
    assert_eq!(synced.len(), 2);
    assert_eq!(sync_store_b.count("geo:ru:general"), 3);

    // --- 4. 2-node iroh-gossip room broadcast ---
    let room_topic = GossipService::derive_room_topic(NetRoomType::Group, "geo:ru:moscow")
        .expect("topic");
    let (sender_a, mut recv_a) = gossip_a
        .subscribe(room_topic, "geo:ru:moscow", NetRoomType::Group, Vec::new())
        .await
        .expect("sub A");
    let (_sender_b, mut recv_b) = gossip_b
        .subscribe(room_topic, "geo:ru:moscow", NetRoomType::Group, vec![ep_a.id()])
        .await
        .expect("sub B");

    let _ = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(recv_a.joined(), recv_b.joined())
    })
    .await
    .expect("gossip join timeout");
    let gossip_msg = make_message_packet(
        "gossip-1",
        "geo:ru:moscow",
        &id_a.endpoint_id_hex(),
        now_ms,
        "Gossip hello!",
        nonce_a,
    );
    gossip_a
        .broadcast_packet(&sender_a, &gossip_msg)
        .await
        .expect("broadcast");
    let incoming = tokio::time::timeout(Duration::from_secs(10), next_gossip_packet(&mut recv_b))
        .await
        .expect("gossip recv timeout")
        .expect("gossip ok")
        .expect("gossip packet");
    assert_eq!(incoming.delivered_from, ep_a.id());

    let _ = router_a.shutdown().await;
    let _ = router_b.shutdown().await;
    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn catalog_snapshot_quorum_and_independent_peer_consensus() {
    let sk1 = SigningKey::from_bytes(&[11u8; 32]);
    let sk2 = SigningKey::from_bytes(&[22u8; 32]);
    let sk3 = SigningKey::from_bytes(&[33u8; 32]);

    let quorum = QuorumKeySet {
        epoch: 1,
        threshold_m: 2,
        guardians: vec![
            GuardianKey {
                id: "g1".into(),
                public_key_ed25519: sk1.verifying_key().to_bytes(),
            },
            GuardianKey {
                id: "g2".into(),
                public_key_ed25519: sk2.verifying_key().to_bytes(),
            },
            GuardianKey {
                id: "g3".into(),
                public_key_ed25519: sk3.verifying_key().to_bytes(),
            },
        ],
    };

    let hlc = HlcTimestamp::new(1_700_000_500_000, 0, "anchor");
    let items = vec![CatalogSummaryItem {
        item_id: "cat-1".into(),
        category: CatalogCategory::Movie,
        title: "Interstellar 4K".into(),
        content_blake3_hash: "d".repeat(64),
        approve_score: 5.2,
    }];
    let snap_hash = compute_catalog_snapshot_hash("catalog:main", &hlc, &items).expect("hash");

    // 1. Unsigned snapshot with only 1 peer claim is REJECTED
    let unsigned_snap = CatalogSnapshotPacket {
        room_id: "catalog:main".into(),
        snapshot_hlc: hlc.clone(),
        items_summary: items.clone(),
        blake3_hash: snap_hash.clone(),
        signatures: Vec::new(),
    };
    let mut verifier = CatalogSnapshotVerifier::new(Some(quorum.clone()), 3);
    verifier.record_peer_snapshot_claim("catalog:main", "peer_1", &snap_hash);
    assert!(verifier.verify_snapshot(&unsigned_snap, Vec::new()).is_err());

    // 2. Once >= 3 independent peers report matching BLAKE3 hash -> ACCEPTED + delta request generated
    verifier.record_peer_snapshot_claim("catalog:main", "peer_2", &snap_hash);
    verifier.record_peer_snapshot_claim("catalog:main", "peer_3", &snap_hash);
    let accepted_peers = verifier
        .verify_snapshot(&unsigned_snap, Vec::new())
        .expect("3-peer consensus");
    assert_eq!(
        accepted_peers.reason,
        SnapshotAcceptanceReason::IndependentPeerConsensus {
            confirming_peers: 3
        }
    );
    assert_eq!(accepted_peers.followup_delta_request.since_hlc, Some(hlc.clone()));

    // 3. Snapshot signed by 2-of-3 guardian quorum is accepted immediately without peer claims
    let sig1 = sk1.sign(snap_hash.as_bytes()).to_bytes().to_vec();
    let sig2 = sk2.sign(snap_hash.as_bytes()).to_bytes().to_vec();
    let signed_snap = CatalogSnapshotPacket {
        room_id: "catalog:main".into(),
        snapshot_hlc: hlc,
        items_summary: items,
        blake3_hash: snap_hash,
        signatures: vec![
            GuardianSignature {
                guardian_id: "g1".into(),
                signature_ed25519: sig1,
            },
            GuardianSignature {
                guardian_id: "g2".into(),
                signature_ed25519: sig2,
            },
        ],
    };
    let fresh_verifier = CatalogSnapshotVerifier::new(Some(quorum), 3);
    let accepted_quorum = fresh_verifier
        .verify_snapshot(&signed_snap, Vec::new())
        .expect("quorum accept");
    assert_eq!(
        accepted_quorum.reason,
        SnapshotAcceptanceReason::QuorumAnchorSignatures {
            valid_signatures: 2
        }
    );
}

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use asrx_p2p::network::files::{
    build_chunk_challenge, evaluate_seeding_permission, read_file_chunk, verify_chunk_proof,
    ChunkBitmap, FileSeedRegistry, FileTicket, MandatorySeedAssetKind, TitForTatScheduler,
    UploadPriority, FREERIDER_UPLOAD_CAP_KIB_S,
};
use asrx_p2p::network::geo::{
    city_topic, country_general_topic, directory_stats, evaluate_geo_guidance,
    resolve_sharded_geo_room, GeoTier, ShardPolicy,
};
use asrx_p2p::network::identity::IdentityVault;
use asrx_p2p::network::policy::{DevicePowerSnapshot, P2pRuntimePolicy, PolicyDecision};
use asrx_p2p::network::protocol::MAX_ATTACHMENT_THUMB_BYTES;

fn temp_test_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("asrx_p2p_geo_files_{tag}_{nanos}"));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn files_chunk_challenge_tit_for_tat_and_android_policy() {
    let dir = temp_test_dir("files");
    let asset_path = dir.join("torrents_index.db.zst");
    let payload: Vec<u8> = (0..(4096 * 3 + 77)).map(|i| (i % 251) as u8).collect();
    fs::write(&asset_path, &payload).expect("write asset");

    let seeder_id = IdentityVault::generate_unique_device(1000).expect("id");
    let policy = P2pRuntimePolicy {
        enabled: true,
        relay_only: false,
        android_wifi_only: true,
        allow_background_on_battery: false,
        max_upload_kib_s: 512,
    };
    let registry = FileSeedRegistry::new(seeder_id, policy.clone(), DevicePowerSnapshot::default());

    let oversized_thumb = Some(vec![7u8; MAX_ATTACHMENT_THUMB_BYTES + 1]);
    assert!(registry
        .register_file(
            &asset_path,
            4096,
            Some(MandatorySeedAssetKind::TorrentsIndexDbZst),
            oversized_thumb
        )
        .is_err());

    let ticket = registry
        .register_file(
            &asset_path,
            4096,
            Some(MandatorySeedAssetKind::TorrentsIndexDbZst),
            Some(vec![1u8; 1024]),
        )
        .expect("register");
    let encoded_ticket = ticket.encode_string().expect("ticket enc");
    let decoded_ticket = FileTicket::decode_string(&encoded_ticket).expect("ticket dec");
    assert_eq!(decoded_ticket.total_chunks(), 4);

    let challenge = build_chunk_challenge(&ticket.file_blake3, 2).expect("challenge");
    let proof = registry.answer_chunk_challenge(&challenge).expect("proof");
    let (_, expected_hash) = read_file_chunk(&asset_path, 4096, 2).expect("chunk 2");
    assert!(verify_chunk_proof(&challenge, &proof, &expected_hash).is_ok());
    assert!(verify_chunk_proof(&challenge, &proof, &"0".repeat(64)).is_err());

    let mut bm = ChunkBitmap::new(4);
    bm.mark_received(0);
    bm.mark_received(2);
    assert_eq!(bm.missing_chunks(), vec![1, 3]);
    assert!(!bm.is_complete());

    let mut tft = TitForTatScheduler::new();
    tft.record_proof_failed("freerider");
    tft.record_proof_passed("seeder_pro");
    let free_job = tft.enqueue_upload("freerider", &ticket.file_blake3, 0, 512);
    let norm_job = tft.enqueue_upload("new_peer", &ticket.file_blake3, 1, 512);
    let pro_job = tft.enqueue_upload("seeder_pro", &ticket.file_blake3, 2, 512);
    assert_eq!(free_job.priority, UploadPriority::FreeriderLow);
    assert_eq!(free_job.rate_limit_kib_s, FREERIDER_UPLOAD_CAP_KIB_S);
    assert_eq!(norm_job.priority, UploadPriority::NeutralNormal);
    assert_eq!(pro_job.priority, UploadPriority::ContributorHigh);
    assert_eq!(tft.next_upload().expect("1").peer_id, "seeder_pro");
    assert_eq!(tft.next_upload().expect("2").peer_id, "new_peer");
    assert_eq!(tft.next_upload().expect("3").peer_id, "freerider");

    let android_cellular = DevicePowerSnapshot {
        is_android: true,
        is_unmetered_wifi: false,
        is_foreground: true,
        is_charging: false,
    };
    assert!(matches!(
        evaluate_seeding_permission(&policy, android_cellular),
        PolicyDecision::Pause(_)
    ));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn geo_deterministic_topics_hints_and_auto_sharding() {
    let (countries, cities) = directory_stats();
    assert!(countries >= 80 && cities >= 250);

    let moscow = city_topic("RU", "moscow", 0).expect("moscow");
    assert_eq!(moscow.canonical_key, "geo:ru:moscow");
    assert_eq!(moscow.topic_bytes, *blake3::hash(b"geo:ru:moscow").as_bytes());
    assert_eq!(moscow.tier, GeoTier::City);

    let ru_gen = country_general_topic("ru", 0).expect("ru general");
    assert_eq!(ru_gen.canonical_key, "geo:ru:general");
    assert_eq!(
        ru_gen.topic_bytes,
        *blake3::hash(b"geo:ru:general").as_bytes()
    );

    let guidance = evaluate_geo_guidance(&moscow, 3).expect("guidance");
    assert!(guidance.low_peer_country_hint.is_some());
    assert_eq!(
        guidance.recommended_country_room.map(|r| r.canonical_key),
        Some("geo:ru:general".to_string())
    );
    assert!(guidance.location_privacy_warning.is_some());

    let policy = ShardPolicy::default();
    let (room1, shard1) =
        resolve_sharded_geo_room("ru", Some("moscow"), 800, false, policy).expect("s1");
    assert_eq!(shard1.shard_index, 0);
    assert_eq!(shard1.display_tag, "#Москва-1");
    assert_eq!(room1.canonical_key, "geo:ru:moscow");

    let (room2, shard2) =
        resolve_sharded_geo_room("ru", Some("moscow"), 801, false, policy).expect("s2");
    assert_eq!(shard2.shard_index, 1);
    assert_eq!(shard2.display_tag, "#Москва-2");
    assert_eq!(room2.canonical_key, "geo:ru:moscow#1");

    let (_, slow1) =
        resolve_sharded_geo_room("ru", Some("moscow"), 2500, true, policy).expect("slow1");
    assert_eq!(slow1.shard_index, 0);
    let (_, slow2) =
        resolve_sharded_geo_room("ru", Some("moscow"), 2501, true, policy).expect("slow2");
    assert_eq!(slow2.shard_index, 1);
}

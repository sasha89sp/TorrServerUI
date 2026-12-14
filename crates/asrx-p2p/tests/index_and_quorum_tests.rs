use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use asrx_p2p::storage::{
    build_index_zst_from_csv, build_index_zst_from_jacred_filedb, build_index_zst_from_xml,
};
use asrx_p2p::{
    BootstrapConfig, BootstrapPeer, DevicePowerSnapshot, FreshTorrentMeta, GuardianKey, IndexDb,
    IndexDeltaBatch, IndexSearchQuery, IndexSnapshotManifest, LocalDeviceIdentity,
    MasterStorageKey, P2pRuntimePolicy, PolicyDecision, QuarantinePolicy, QuorumKeySet,
    QuorumSigned, QuorumVerifier, TorrentCategory, TorrentIndexStorage, TrustLevel,
};
use ed25519_dalek::SigningKey;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_test_dir(tag: &str) -> PathBuf {
    let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("asrx_p2p_idx_{tag}_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn torrents_index_quarantine_wot_and_fts5() {
    let idx = IndexDb::open_in_memory().expect("open index db");
    let policy = QuarantinePolicy::default();
    let now = 1_700_000_000i64;

    let movie = FreshTorrentMeta {
        infohash: "1111111111111111111111111111111111111111".into(),
        title: "Бегущий по лезвию 2049 4K HDR".into(),
        year: Some(2017),
        category: TorrentCategory::Movie,
        size: 18_000_000_000,
        tracker: "rutor".into(),
        magnet_uri: "magnet:?xt=urn:btih:1111111111111111111111111111111111111111".into(),
        added_at: now,
    };
    let music = FreshTorrentMeta {
        infohash: "2222222222222222222222222222222222222222".into(),
        title: "Daft Punk Random Access Memories FLAC".into(),
        year: Some(2013),
        category: TorrentCategory::Music,
        size: 950_000_000,
        tracker: "rutracker".into(),
        magnet_uri: "magnet:?xt=urn:btih:2222222222222222222222222222222222222222".into(),
        added_at: now,
    };

    assert!(!idx
        .submit_fresh_meta(&movie, "bad-peer", TrustLevel::Blocked, &policy, now)
        .expect("blocked ignored"));
    assert!(!idx
        .submit_fresh_meta(&movie, "peer-1", TrustLevel::Unknown, &policy, now)
        .expect("vote 1"));
    assert!(!idx
        .submit_fresh_meta(&movie, "peer-1", TrustLevel::Unknown, &policy, now + 1)
        .expect("dup vote"));

    let verified_only = idx
        .search_fts(&IndexSearchQuery {
            text: "Бегущий".into(),
            include_unverified: false,
            limit: 10,
            ..Default::default()
        })
        .expect("search verified");
    assert!(verified_only.is_empty());

    let with_pending = idx
        .search_fts(&IndexSearchQuery {
            text: "Бегущий".into(),
            include_unverified: true,
            limit: 10,
            ..Default::default()
        })
        .expect("search with pending");
    assert_eq!(with_pending.len(), 1);
    assert!(!with_pending[0].is_verified);

    assert!(!idx
        .submit_fresh_meta(&movie, "peer-2", TrustLevel::Unknown, &policy, now + 2)
        .expect("vote 2"));
    assert!(idx
        .submit_fresh_meta(&movie, "peer-3", TrustLevel::Unknown, &policy, now + 3)
        .expect("vote 3 promotes"));

    assert!(!idx
        .submit_fresh_meta(&music, "wot-1", TrustLevel::Trusted, &policy, now)
        .expect("wot 1"));
    assert!(idx
        .submit_fresh_meta(&music, "wot-2", TrustLevel::Trusted, &policy, now + 1)
        .expect("wot 2 fast-track promotes"));

    let music_hits = idx
        .search_fts(&IndexSearchQuery {
            text: "Daft Punk".into(),
            category: Some(TorrentCategory::Music),
            include_unverified: false,
            limit: 10,
            ..Default::default()
        })
        .expect("music fts");
    assert_eq!(music_hits.len(), 1);
    assert!(music_hits[0].is_verified);
}

#[test]
fn torrents_index_zst_snapshot_delta_optional_pack_and_builder() {
    let dir = temp_test_dir("builder");
    let jacred_json = dir.join("jacred_sample.json");
    fs::write(
        &jacred_json,
        r#"[
          {"title":"Матрица (1999) BDRip","relased":1999,"types":["movie"],"size":4500000000,"trackerName":"rutor","magnet":"magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
          {"title":"Кино — Группа крови FLAC","relased":1988,"types":["music"],"size":420000000,"trackerName":"rutor","magnet":"magnet:?xt=urn:btih:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}
        ]"#,
    )
    .expect("write jacred json");

    let base_zst = dir.join("torrents_index.db.zst");
    let report = build_index_zst_from_jacred_filedb(&jacred_json, &base_zst, "base", 3)
        .expect("build base zst");
    assert_eq!(report.record_count, 2);

    let csv_path = dir.join("extra.csv");
    fs::write(
        &csv_path,
        "title,year,category,size,tracker,magnet_uri,added_at\n\
         \"Metallica Master of Puppets FLAC\",1986,music,550000000,nnmclub,\"magnet:?xt=urn:btih:cccccccccccccccccccccccccccccccccccccccc\",1700000000\n",
    )
    .expect("write csv");
    let extra_zst = dir.join("torrents_index_extra.db.zst");
    let extra_rep = build_index_zst_from_csv(&csv_path, &extra_zst, "nnmclub", "extra_nnm", 3)
        .expect("build extra csv zst");
    assert_eq!(extra_rep.record_count, 1);

    let xml_path = dir.join("dump.xml");
    fs::write(
        &xml_path,
        "<dump><torrent><title>Солярис 1972</title><year>1972</year><category>movie</category><size>3000000000</size><tracker>rutracker</tracker><hash>dddddddddddddddddddddddddddddddddddddddd</hash></torrent></dump>",
    )
    .expect("write xml");
    let xml_zst = dir.join("xml_pack.db.zst");
    let xml_rep = build_index_zst_from_xml(&xml_path, &xml_zst, "rutracker", "extra_xml", 3)
        .expect("build xml zst");
    assert_eq!(xml_rep.record_count, 1);

    let live_db = IndexDb::open(&dir.join("torrents_index.db")).expect("open live index");
    assert!(live_db.import_zst_snapshot(&base_zst, Some("0000")).is_err());
    let imported = live_db
        .import_zst_snapshot(&base_zst, Some(&report.blake3_hex))
        .expect("import verified base");
    assert_eq!(imported, 2);

    let merged = live_db
        .merge_optional_pack_zst(&extra_zst, "extra_nnm", Some(&extra_rep.blake3_hex))
        .expect("merge optional pack");
    assert_eq!(merged, 1);

    let delta_path = dir.join("delta_2.zst");
    let delta = IndexDeltaBatch {
        delta_id: "delta-2".into(),
        base_epoch: 1,
        target_epoch: 2,
        upserts: vec![FreshTorrentMeta {
            infohash: "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee".into(),
            title: "Интерстеллар 2014 IMAX".into(),
            year: Some(2014),
            category: TorrentCategory::Movie,
            size: 15_000_000_000,
            tracker: "rutor".into(),
            magnet_uri: "magnet:?xt=urn:btih:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee".into(),
            added_at: 1_700_000_100,
        }],
        tombstones: vec!["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()],
    };
    let delta_hash = IndexDb::write_zst_delta(&delta, &delta_path).expect("write delta");
    let applied = live_db
        .apply_zst_delta(&delta_path, Some(&delta_hash))
        .expect("apply delta");
    assert_eq!(applied, 2);
    let stats = live_db.stats().expect("stats");
    assert_eq!(stats.epoch, 2);
    assert_eq!(stats.verified_count, 3);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn quorum_m_of_n_anti_rollback_policy_and_device_conflict() {
    let dir = temp_test_dir("quorum");
    let sk1 = SigningKey::from_bytes(&[1u8; 32]);
    let sk2 = SigningKey::from_bytes(&[2u8; 32]);
    let sk3 = SigningKey::from_bytes(&[3u8; 32]);

    let key_set = QuorumKeySet {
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

    let cfg = BootstrapConfig {
        schema_version: 1,
        epoch: 5,
        issued_at: 1_700_000_000,
        peers: vec![BootstrapPeer {
            endpoint_id: "peer-boot-1".into(),
            relay_url: Some("https://relay.example".into()),
            region: Some("eu".into()),
        }],
        relays: vec!["https://relay.example".into()],
        base_index: IndexSnapshotManifest {
            snapshot_id: "base-2026".into(),
            epoch: 5,
            pack_id: "base".into(),
            zst_blake3: "abc".into(),
            zst_size_bytes: 1024,
            record_count: 300_000,
            mirrors: vec!["https://mirror.example/torrents_index.db.zst".into()],
            p2p_blob_hash: None,
        },
        optional_indexes: Vec::new(),
        latest_deltas: Vec::new(),
        tracker_mirrors_override: Vec::new(),
    };

    let one_sig = QuorumSigned::sign_json(&cfg, &[("g1", &sk1)]).expect("sign 1");
    let verifier = QuorumVerifier::new(key_set.clone(), 4);
    assert!(verifier.verify_bootstrap(&one_sig).is_err());

    let dup_sig = QuorumSigned::sign_json(&cfg, &[("g1", &sk1), ("g1", &sk1)]).expect("dup");
    assert!(verifier.verify_bootstrap(&dup_sig).is_err());

    let two_sig = QuorumSigned::sign_json(&cfg, &[("g1", &sk1), ("g3", &sk3)]).expect("sign 2");
    let cache_path = dir.join("bootstrap_cache.json");
    let saved = verifier
        .save_verified_bootstrap_cache(&cache_path, &two_sig)
        .expect("save cache");
    assert_eq!(saved.epoch, 5);
    assert_eq!(
        verifier
            .load_verified_bootstrap_cache(&cache_path)
            .expect("load cache")
            .epoch,
        5
    );

    let stricter = QuorumVerifier::new(key_set, 6);
    assert!(stricter.verify_bootstrap(&two_sig).is_err());

    let mut policy = P2pRuntimePolicy::default();
    assert!(matches!(
        policy.evaluate(DevicePowerSnapshot::default()),
        PolicyDecision::Pause(_)
    ));
    policy.enabled = true;
    assert!(matches!(
        policy.evaluate(DevicePowerSnapshot {
            is_android: true,
            is_unmetered_wifi: false,
            is_foreground: true,
            is_charging: true,
        }),
        PolicyDecision::Pause(_)
    ));
    assert!(matches!(
        policy.evaluate(DevicePowerSnapshot {
            is_android: true,
            is_unmetered_wifi: true,
            is_foreground: false,
            is_charging: false,
        }),
        PolicyDecision::Pause(_)
    ));
    assert_eq!(
        policy.evaluate(DevicePowerSnapshot {
            is_android: true,
            is_unmetered_wifi: true,
            is_foreground: false,
            is_charging: true,
        }),
        PolicyDecision::Allow
    );

    let master = MasterStorageKey::from_bytes([21u8; 32]);
    let id_path = dir.join("device_identity.enc");
    let id1 = LocalDeviceIdentity::load_or_create(&id_path, &master, 1_700_000_000)
        .expect("create identity");
    let id2 = LocalDeviceIdentity::load_or_create(&id_path, &master, 1_700_000_001)
        .expect("reload identity");
    assert_eq!(id1.public_endpoint_id_hex, id2.public_endpoint_id_hex);
    assert!(id1.is_session_conflict(111, &id1.public_endpoint_id_hex, 222));
    assert!(!id1.is_session_conflict(111, &id1.public_endpoint_id_hex, 111));

    let _ = fs::remove_dir_all(&dir);
}

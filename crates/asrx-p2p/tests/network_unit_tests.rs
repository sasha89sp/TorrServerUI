use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use asrx_p2p::crypto::MasterStorageKey;
use asrx_p2p::hlc::HlcTimestamp;
use asrx_p2p::network::identity::{IdentityVault, IdentityWarning, MnemonicStrength};
use asrx_p2p::network::protocol::{
    CatalogCategory, CatalogItemPacket, FreshTorrentMetaPacket, MessagePacket, NetRoomType,
    VoteEventPacket, VoteKind, MAX_GOSSIP_PACKET_BYTES,
};
use asrx_p2p::network::security::{
    decrypt_room_payload, encrypt_room_payload, message_micro_pow_input, solve_blake3_pow,
    validate_hlc_not_future, AntiSpamPolicy, InviteTicket, RoomAntiSpamGuard, RoomSecurityState,
    MAX_FUTURE_HLC_DRIFT_MS, NEWCOMER_WINDOW_SECS,
};
use asrx_p2p::network::voting::{
    attach_catalog_item_pow, attach_fresh_torrent_pow, attach_vote_pow, evaluate_catalog_votes,
    verify_catalog_item_admission, verify_fresh_torrent_pow, verify_vote_packet_pow,
    CatalogModerationStatus, TrustGraph, VotingConfig, YOUNG_ACCOUNT_AGE_SECS,
};

fn temp_test_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("asrx_p2p_unit_{tag}_{nanos}"));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn voting_pow_wot_software_and_emergency_malware() {
    let mut cfg = VotingConfig::default();
    cfg.pow_difficulty_bits = 8;

    let now_secs = 2_000_000_000i64;
    let mature_ts = now_secs - YOUNG_ACCOUNT_AGE_SECS - 3600;
    let young_ts = now_secs - 600;

    let mut trust = TrustGraph::default();
    trust.add_direct_contact("alice", mature_ts);
    trust.add_direct_contact("bob", mature_ts);
    trust.add_second_circle("carol", mature_ts);
    trust.add_anchor_node("anchor1", mature_ts);
    trust.record_unknown_peer("young_stranger", young_ts);
    for i in 0..20 {
        trust.record_unknown_peer(&format!("sybil_{i}"), mature_ts);
    }

    let mut bad_vote = VoteEventPacket {
        item_id: "item-soft-1".into(),
        voter_id: "alice".into(),
        kind: VoteKind::Approve,
        hlc_timestamp: HlcTimestamp::new(1000, 0, "alice"),
        pow_nonce: 0,
        signature: vec![0; 64],
    };
    attach_vote_pow(&mut bad_vote, cfg.pow_difficulty_bits).expect("solve vote pow");
    assert!(verify_vote_packet_pow(&bad_vote, &cfg).is_ok());

    let mut soft_item = CatalogItemPacket {
        id: "item-soft-1".into(),
        category: CatalogCategory::Software,
        title: "AsrX Tool".into(),
        version_or_year: "1.5.0".into(),
        tags: vec!["tool".into()],
        description: "desc".into(),
        thumb_bytes: None,
        magnet_uri: None,
        file_ticket: None,
        content_blake3_hash: "short".into(),
        sender_id: "alice".into(),
        hlc_timestamp: HlcTimestamp::new(1000, 0, "alice"),
        pow_nonce: 0,
        signature: vec![0; 64],
    };
    assert!(verify_catalog_item_admission(&soft_item, &cfg).is_err());
    soft_item.content_blake3_hash = "a".repeat(64);
    attach_catalog_item_pow(&mut soft_item, cfg.pow_difficulty_bits).expect("solve item pow");
    assert!(verify_catalog_item_admission(&soft_item, &cfg).is_ok());

    let mut fresh = FreshTorrentMetaPacket {
        title: "Ubuntu ISO".into(),
        year: Some(2026),
        category: CatalogCategory::Software,
        size: 1024 * 1024,
        tracker: "rutor".into(),
        magnet_uri: "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567".into(),
        sender_id: "alice".into(),
        hlc_timestamp: HlcTimestamp::new(1000, 1, "alice"),
        pow_nonce: 0,
        signature: vec![0; 64],
    };
    attach_fresh_torrent_pow(&mut fresh, cfg.pow_difficulty_bits).expect("solve fresh pow");
    assert!(verify_fresh_torrent_pow(&fresh, &cfg).is_ok());

    let mut sybil_votes = Vec::new();
    for i in 0..20 {
        let mut v = VoteEventPacket {
            item_id: "item-movie-1".into(),
            voter_id: format!("sybil_{i}"),
            kind: VoteKind::Approve,
            hlc_timestamp: HlcTimestamp::new(1000 + i as u64, 0, "syb"),
            pow_nonce: 0,
            signature: vec![0; 64],
        };
        attach_vote_pow(&mut v, cfg.pow_difficulty_bits).expect("pow");
        sybil_votes.push(v);
    }
    let sybil_summary = evaluate_catalog_votes(
        "item-movie-1",
        CatalogCategory::Movie,
        &"b".repeat(64),
        &sybil_votes,
        &trust,
        now_secs,
        &cfg,
    )
    .expect("eval");
    assert!((sybil_summary.approve_score - 0.5).abs() < 0.01);
    assert_eq!(sybil_summary.status, CatalogModerationStatus::PendingReview);

    let mut v_alice = bad_vote.clone();
    v_alice.item_id = "item-check".into();
    attach_vote_pow(&mut v_alice, cfg.pow_difficulty_bits).expect("pow");

    let mut v_bob = VoteEventPacket {
        item_id: "item-check".into(),
        voter_id: "bob".into(),
        kind: VoteKind::Approve,
        hlc_timestamp: HlcTimestamp::new(1005, 0, "bob"),
        pow_nonce: 0,
        signature: vec![0; 64],
    };
    attach_vote_pow(&mut v_bob, cfg.pow_difficulty_bits).expect("pow");

    let movie_ok = evaluate_catalog_votes(
        "item-check",
        CatalogCategory::Movie,
        &"c".repeat(64),
        &[v_alice.clone(), v_bob.clone()],
        &trust,
        now_secs,
        &cfg,
    )
    .expect("movie eval");
    assert_eq!(movie_ok.status, CatalogModerationStatus::Approved);

    let soft_pending = evaluate_catalog_votes(
        "item-check",
        CatalogCategory::Software,
        &"c".repeat(64),
        &[v_alice.clone(), v_bob.clone()],
        &trust,
        now_secs,
        &cfg,
    )
    .expect("soft eval");
    assert_eq!(soft_pending.status, CatalogModerationStatus::PendingReview);

    let mut malware_vote = VoteEventPacket {
        item_id: "item-check".into(),
        voter_id: "alice".into(),
        kind: VoteKind::ReportMalware,
        hlc_timestamp: HlcTimestamp::new(2000, 0, "alice"),
        pow_nonce: 0,
        signature: vec![0; 64],
    };
    attach_vote_pow(&mut malware_vote, cfg.pow_difficulty_bits).expect("pow");
    let blocked = evaluate_catalog_votes(
        "item-check",
        CatalogCategory::Movie,
        &"c".repeat(64),
        &[v_alice, v_bob, malware_vote],
        &trust,
        now_secs,
        &cfg,
    )
    .expect("malware eval");
    assert_eq!(
        blocked.status,
        CatalogModerationStatus::EmergencyBlockedMalware
    );
}

#[test]
fn security_crypto_hlc_slow_mode_newcomer_pow_and_key_rotation() {
    let key = [42u8; 32];
    let enc = encrypt_room_payload(&key, "room-1", 3, b"secret-msg").expect("encrypt");
    let dec = decrypt_room_payload(&key, "room-1", &enc).expect("decrypt");
    assert_eq!(dec, b"secret-msg");
    assert!(decrypt_room_payload(&key, "room-other", &enc).is_err());

    let now_ms = 1_700_000_000_000u64;
    let future_hlc = HlcTimestamp::new(now_ms + MAX_FUTURE_HLC_DRIFT_MS + 1000, 0, "p1");
    assert!(validate_hlc_not_future(&future_hlc, now_ms).is_err());

    let mut policy = AntiSpamPolicy::public_group_default();
    policy.newcomer_micro_pow_bits = 8;
    let mut guard = RoomAntiSpamGuard::new(policy);

    let mut msg = MessagePacket {
        id: "m1".into(),
        chat_id: "geo:ru:moscow".into(),
        sender_id: "newcomer1".into(),
        hlc_timestamp: HlcTimestamp::new(now_ms, 0, "n1"),
        key_epoch: 1,
        content: "Привет всем!".into(),
        pow_nonce: None,
        signature: vec![0; 64],
        attachments_meta: Vec::new(),
    };
    assert!(guard
        .check_incoming_message(&msg, MAX_GOSSIP_PACKET_BYTES + 1, now_ms)
        .is_err());
    assert!(guard.check_incoming_message(&msg, 256, now_ms).is_err());
    let pow_input = message_micro_pow_input(&msg);
    msg.pow_nonce = Some(solve_blake3_pow(&pow_input, 8).expect("micro pow"));
    assert!(guard.check_incoming_message(&msg, 256, now_ms).is_ok());

    let mut msg2 = msg.clone();
    msg2.id = "m2".into();
    msg2.hlc_timestamp = HlcTimestamp::new(now_ms + 100_000, 0, "n1");
    msg2.pow_nonce = Some(solve_blake3_pow(&message_micro_pow_input(&msg2), 8).expect("pow"));
    assert!(guard
        .check_incoming_message(&msg2, 256, now_ms + 100_000)
        .is_err());

    let mut msg_long = msg.clone();
    msg_long.id = "m3".into();
    msg_long.content = "x".repeat(501);
    let after_25h_ms = now_ms + ((NEWCOMER_WINDOW_SECS + 3600) as u64) * 1000;
    msg_long.hlc_timestamp = HlcTimestamp::new(after_25h_ms, 0, "n1");
    msg_long.pow_nonce = None;
    assert!(guard
        .check_incoming_message(&msg_long, 1024, after_25h_ms)
        .is_err());

    let mut msg_vet = msg.clone();
    msg_vet.id = "m4".into();
    msg_vet.hlc_timestamp = HlcTimestamp::new(after_25h_ms, 0, "n1");
    msg_vet.pow_nonce = None;
    assert!(guard
        .check_incoming_message(&msg_vet, 256, after_25h_ms)
        .is_ok());

    let admin1 = IdentityVault::generate_unique_device(1000).expect("a1");
    let member = IdentityVault::generate_unique_device(1001).expect("m1");
    let bad_guy = IdentityVault::generate_unique_device(1002).expect("b1");

    let mut admin_state = RoomSecurityState::new(
        "room-priv",
        NetRoomType::Group,
        vec![admin1.endpoint_id_hex()],
    )
    .expect("state");
    let mut member_state = admin_state.clone();

    let ticket = InviteTicket::generate(
        "room-priv",
        NetRoomType::Group,
        vec![admin1.endpoint_id().to_string()],
        1,
        vec![admin1.endpoint_id_hex()],
    )
    .expect("ticket");
    let encoded = ticket.encode_string().expect("enc");
    let decoded = InviteTicket::decode_string(&encoded).expect("dec");
    assert_eq!(decoded, ticket);

    let (_ban, rot) = admin_state
        .ban_and_rotate_key(&admin1, &bad_guy.endpoint_id_hex(), "spam")
        .expect("ban rotate");
    assert_eq!(rot.new_epoch, 2);

    let bad_req = RoomSecurityState::build_key_request("room-priv", &bad_guy);
    assert!(admin_state.process_key_request(&admin1, &bad_req).is_err());

    let ok_req = RoomSecurityState::build_key_request("room-priv", &member);
    let grant = admin_state
        .process_key_request(&admin1, &ok_req)
        .expect("grant");
    let recovered = member_state
        .apply_key_grant(&member.endpoint_id_hex(), &grant)
        .expect("apply grant");
    assert_eq!(recovered, admin_state.current_room_key);
    assert_eq!(member_state.current_epoch, 2);
}

#[test]
fn identity_portable_vault_bip39_12_24_and_conflict_warning() {
    let dir = temp_test_dir("identity");

    let (v12, phrase12) =
        IdentityVault::generate_with_bip39(MnemonicStrength::Words12, 1000).expect("12w");
    assert_eq!(phrase12.split_whitespace().count(), 12);
    let restored12 = IdentityVault::restore_from_bip39(&phrase12, 1001).expect("restore 12w");
    assert_eq!(restored12.vault.device_secret_key, v12.device_secret_key);
    assert!(matches!(
        restored12.warnings.first(),
        Some(IdentityWarning::MultiDeviceEndpointConflict { .. })
    ));

    let (mut v24, phrase24) =
        IdentityVault::generate_with_bip39(MnemonicStrength::Words24, 1000).expect("24w");
    assert_eq!(phrase24.split_whitespace().count(), 24);
    assert_eq!(v24.export_bip39_24_words().expect("exp24"), phrase24);
    let restored24 = IdentityVault::restore_from_bip39(&phrase24, 1002).expect("restore 24w");
    assert_eq!(restored24.vault.endpoint_id(), v24.endpoint_id());

    v24.upsert_room_key("room-alpha", 4, [9u8; 32]);
    let vault_path = dir.join("device_vault.axid");
    v24.save_to_disk(&vault_path, Some("strong-pass-123"), None)
        .expect("save pass");
    assert!(IdentityVault::load_from_disk(&vault_path, Some("wrong-pass"), None).is_err());
    let loaded = IdentityVault::load_from_disk(&vault_path, Some("strong-pass-123"), None)
        .expect("load pass");
    assert_eq!(loaded.room_key("room-alpha").expect("rk").epoch, 4);

    let master = MasterStorageKey::generate_random().expect("master");
    let no_pass_path = dir.join("nopass.axid");
    v24.save_to_disk(&no_pass_path, None, Some(&master))
        .expect("save nopass");
    let loaded_np = IdentityVault::load_from_disk(&no_pass_path, None, Some(&master))
        .expect("load nopass");
    assert_eq!(loaded_np.endpoint_id(), v24.endpoint_id());

    let backup_path = dir.join("identity_backup.axbak");
    v24.export_encrypted_backup_file(&backup_path, "backup-secret")
        .expect("export bak");
    let imported = IdentityVault::import_encrypted_backup_file(&backup_path, "backup-secret")
        .expect("import bak");
    assert_eq!(imported.vault.endpoint_id(), v24.endpoint_id());
    assert!(!imported.warnings.is_empty());
    assert!(v24.detect_session_conflict(111, &v24.endpoint_id_hex(), 222));
    assert!(!v24.detect_session_conflict(111, &v24.endpoint_id_hex(), 111));

    let _ = fs::remove_dir_all(&dir);
}

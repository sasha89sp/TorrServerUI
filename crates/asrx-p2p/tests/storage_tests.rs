use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use asrx_p2p::storage::queue::{BACKOFF_DELAYS_SECS, QUEUE_TTL_SECS};
use asrx_p2p::{
    CatalogItem, ChatDb, ChatMessage, ExportService, HistoryStore, HlcClock, HlcTimestamp,
    MasterStorageKey, MessageStatus, OutgoingQueueStore, PeerRecord, RoomKeyCipher, RoomRecord,
    RoomType, TorrentCategory, TrustLevel,
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_test_dir(tag: &str) -> PathBuf {
    let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("asrx_p2p_chat_{tag}_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn sample_msg(id: &str, chat_id: &str, hlc: &str, content: &str, pinned: bool) -> ChatMessage {
    ChatMessage {
        id: id.to_string(),
        chat_id: chat_id.to_string(),
        sender_id: "peer-alpha".to_string(),
        hlc: hlc.to_string(),
        content: content.to_string(),
        status: MessageStatus::Pending,
        is_read: false,
        is_pinned: pinned,
        edited_at: None,
        is_deleted: false,
    }
}

#[test]
fn chat_db_crud_hlc_dedup_edit_tombstone_and_fts5() {
    let db = ChatDb::open_in_memory().expect("open in-memory chat.db");
    assert_eq!(db.schema_version().expect("schema version"), 1);

    let clock_a = HlcClock::new("nodeA");
    let clock_b = HlcClock::new("nodeB");
    let t1 = clock_a.now_with_wall(1_700_000_000_000);
    let t2 = clock_a.now_with_wall(1_700_000_000_000);
    let t3 = clock_b.receive_with_wall(&t2, 1_699_999_999_000);
    assert!(t1.to_canonical() < t2.to_canonical());
    assert!(t2.to_canonical() < t3.to_canonical());
    assert_eq!(
        HlcTimestamp::parse(&t3.to_canonical()).expect("parse hlc"),
        t3
    );

    let m1 = sample_msg(
        "m1",
        "room-1",
        &t1.to_canonical(),
        "Привет RuTor релиз Дюна",
        false,
    );
    let m2 = sample_msg(
        "m2",
        "room-1",
        &t2.to_canonical(),
        "Новый альбом Pink Floyd FLAC",
        false,
    );
    let m3 = sample_msg("m3", "room-1", &t3.to_canonical(), "Обсуждаем субтитры", false);

    assert!(db.upsert_message(&m1).expect("insert m1"));
    assert!(!db.upsert_message(&m1).expect("duplicate m1 ignored"));
    assert!(db.upsert_message(&m2).expect("insert m2"));
    assert!(db.upsert_message(&m3).expect("insert m3"));

    let listed = db.list_messages("room-1", 10, None).expect("list");
    assert_eq!(listed.len(), 3);
    assert_eq!(listed[0].id, "m1");
    assert_eq!(listed[2].id, "m3");

    let page = db
        .list_messages("room-1", 2, Some(&t3.to_canonical()))
        .expect("cursor page");
    assert_eq!(page.len(), 2);
    assert_eq!(page[1].id, "m2");

    let fts = db
        .search_messages_fts(Some("room-1"), "Pink Floyd", 10)
        .expect("fts search");
    assert_eq!(fts.len(), 1);
    assert_eq!(fts[0].id, "m2");

    db.edit_message("m2", "Редактированный релиз Radiohead FLAC", 1_700_000_010)
        .expect("edit m2");
    assert!(db
        .search_messages_fts(Some("room-1"), "Pink", 10)
        .expect("old text removed from fts")
        .is_empty());
    assert_eq!(
        db.search_messages_fts(Some("room-1"), "Radiohead", 10)
            .expect("new text indexed")
            .len(),
        1
    );

    db.delete_message_tombstone("m2", 1_700_000_020)
        .expect("tombstone m2");
    assert!(db
        .search_messages_fts(Some("room-1"), "Radiohead", 10)
        .expect("tombstoned hidden from fts")
        .is_empty());

    let cat = CatalogItem {
        id: "cat-1".into(),
        room_id: "room-catalog".into(),
        category: TorrentCategory::Movie,
        title: "Interstellar 4K HDR".into(),
        version_or_year: "2014".into(),
        tags: vec!["4K".into(), "HDR".into(), "SciFi".into()],
        description: "BDRemux с русским дубляжом".into(),
        thumb: None,
        magnet_uri: Some("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567".into()),
        file_ticket: None,
        content_blake3: "deadbeef".into(),
        approve_score: 12.0,
        spam_score: 0.0,
        malware_score: 0.0,
        is_hidden: false,
    };
    db.upsert_catalog_item(&cat).expect("upsert catalog");
    let found_cat = db
        .search_catalog_fts(
            Some("room-catalog"),
            Some(TorrentCategory::Movie),
            "Interstellar",
            10,
        )
        .expect("catalog fts");
    assert_eq!(found_cat.len(), 1);
    assert_eq!(found_cat[0].id, "cat-1");
}

#[test]
fn chat_db_auto_bookmarks_and_encrypted_room_keys() {
    let db = ChatDb::open_in_memory().expect("open db");
    let msg = sample_msg(
        "bm-msg-1",
        "room-links",
        "0000018b00000001-0000-nodea",
        "Смотрите magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa&dn=Dune+2024 и https://example.org/notes и iroh://blob12345",
        true,
    );
    assert!(db.upsert_message(&msg).expect("insert with links"));

    let bms = db.list_bookmarks(None, 20).expect("list bookmarks");
    assert_eq!(bms.len(), 3);
    assert!(bms.iter().any(|b| b.magnet_uri.is_some()));
    assert!(bms
        .iter()
        .any(|b| b.url.as_deref() == Some("https://example.org/notes")));
    assert!(bms
        .iter()
        .any(|b| b.file_ticket.as_deref() == Some("iroh://blob12345")));

    let salt = [7u8; 16];
    let master = RoomKeyCipher::derive_key_argon2id(b"correct-horse-battery", &salt)
        .expect("argon2id key");
    let wrong_master = MasterStorageKey::from_bytes([9u8; 32]);
    let room_key = [42u8; 32];

    let room = RoomRecord {
        room_id: "secret-room".into(),
        room_type: RoomType::PrivateGroup,
        ttl_days: 30,
        slow_mode_sec: 5,
        max_msg_chars: 4000,
        current_epoch: 3,
        encrypted_room_key: Vec::new(),
        admin_ids: vec!["admin-1".into()],
        ban_list: Vec::new(),
    };
    db.create_or_update_room_encrypted(&room, &room_key, &master)
        .expect("encrypt & store room");

    let decrypted = db
        .decrypt_room_key("secret-room", &master)
        .expect("decrypt room key");
    assert_eq!(decrypted, room_key);
    assert!(db.decrypt_room_key("secret-room", &wrong_master).is_err());

    let direct_blob = RoomKeyCipher::encrypt_room_key(&master, "secret-room", 3, &room_key)
        .expect("direct encrypt");
    assert!(RoomKeyCipher::decrypt_room_key(&master, "secret-room", 4, &direct_blob).is_err());
}

#[test]
fn outgoing_queue_lifecycle_backoff_and_30d_purge() {
    let db = ChatDb::open_in_memory().expect("open db");
    let base_ts = 1_700_000_000i64;
    let m = sample_msg(
        "q-1",
        "dm-bob",
        "0000018b00000001-0000-nodea",
        "offline dm",
        false,
    );
    db.upsert_message(&m).expect("insert msg");

    db.enqueue("q-1", "bob-endpoint", b"ciphertext", base_ts)
        .expect("enqueue");
    let due = db.fetch_due(base_ts, 10).expect("due now");
    assert_eq!(due.len(), 1);

    let mut cur_ts = base_ts;
    for expected_delay in BACKOFF_DELAYS_SECS {
        let next = db
            .schedule_retry("q-1", cur_ts)
            .expect("schedule retry")
            .expect("not expired yet");
        assert_eq!(next - cur_ts, expected_delay);
        cur_ts = next;
    }

    db.mark_sent("q-1").expect("mark sent");
    db.mark_delivered("q-1").expect("mark delivered");
    assert!(db
        .fetch_due(cur_ts + 100_000, 10)
        .expect("empty after ack")
        .is_empty());

    let m2 = sample_msg(
        "q-old",
        "dm-bob",
        "0000018b00000002-0000-nodea",
        "stale dm",
        false,
    );
    db.upsert_message(&m2).expect("insert old msg");
    db.enqueue("q-old", "bob-endpoint", b"old", base_ts)
        .expect("enqueue old");
    let purged = db
        .purge_expired(base_ts + QUEUE_TTL_SECS + 1)
        .expect("purge expired");
    assert_eq!(purged, 1);
}

#[test]
fn export_jsonl_prune_preserves_pinned_and_encrypted_important_backup() {
    let dir = temp_test_dir("export");
    let db = ChatDb::open(&dir.join("chat.db")).expect("open file chat.db");
    let master = MasterStorageKey::from_bytes([11u8; 32]);

    db.upsert_peer(&PeerRecord {
        endpoint_id: "peer-1".into(),
        display_name: "Alice".into(),
        first_seen: 100,
        last_seen: 200,
        trust_level: TrustLevel::Trusted,
        seeding_score: 9.5,
    })
    .expect("upsert peer");
    let room = RoomRecord {
        room_id: "room-main".into(),
        room_type: RoomType::PublicChannel,
        ttl_days: 30,
        slow_mode_sec: 0,
        max_msg_chars: 4000,
        current_epoch: 1,
        encrypted_room_key: Vec::new(),
        admin_ids: vec!["peer-1".into()],
        ban_list: Vec::new(),
    };
    db.create_or_update_room_encrypted(&room, &[5u8; 32], &master)
        .expect("room");

    let pinned = sample_msg(
        "p-1",
        "room-main",
        "0000018b00000001-0000-nodea",
        "Закреплённое https://asrx.example/guide",
        true,
    );
    let regular = sample_msg(
        "r-1",
        "room-main",
        "0000018b00000002-0000-nodea",
        "Обычное сообщение",
        false,
    );
    db.upsert_message(&pinned).expect("pinned");
    db.upsert_message(&regular).expect("regular");

    let jsonl = dir.join("history.jsonl");
    let exported = db
        .export_history_jsonl(Some("room-main"), &jsonl, true)
        .expect("export & prune");
    assert_eq!(exported, 2);
    let remaining = db.list_messages("room-main", 10, None).expect("remaining");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, "p-1");

    let backup_path = dir.join("important_backup.enc");
    db.export_important_encrypted(&backup_path, &master)
        .expect("export important backup");

    let restored_db = ChatDb::open_in_memory().expect("fresh db");
    let backup = restored_db
        .import_important_encrypted(&backup_path, &master)
        .expect("import backup");
    assert_eq!(backup.rooms.len(), 1);
    assert_eq!(backup.peers.len(), 1);
    assert_eq!(backup.pinned_messages.len(), 1);
    assert_eq!(backup.bookmarks.len(), 1);
    assert_eq!(
        restored_db
            .decrypt_room_key("room-main", &master)
            .expect("room key preserved"),
        [5u8; 32]
    );

    let _ = fs::remove_dir_all(&dir);
}

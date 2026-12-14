use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use asrx_p2p::hlc::HlcTimestamp;
use asrx_p2p::storage::{
    clear_evictable_blobs_safe, enforce_attachment_lru_cache, prune_blobs_to_limit,
    run_chat_retention, run_daily_vacuum_if_due, ChatDb, HistoryStore, IndexDb,
    OutgoingQueueStore, RetentionPolicy, StoragePaths, UntouchableSet, MIN_ATTACHMENT_CACHE_BYTES,
};
use asrx_p2p::types::{
    AttachmentRecord, CatalogItem, ChatMessage, MessageStatus, RoomRecord, RoomType,
    TorrentCategory,
};

static RET_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_test_dir(tag: &str) -> PathBuf {
    let n = RET_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("asrx_p2p_ret_{tag}_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn retention_ttl_untouchables_lru_floor_and_daily_vacuum() {
    let dir = temp_test_dir("retention");
    let paths = StoragePaths::from_root(dir.clone());
    paths.ensure_dirs().expect("dirs");

    let db = ChatDb::open(&paths.chat_db).expect("chat db");
    let idx = IndexDb::open(&paths.torrents_index_db).expect("index db");

    for (rid, rtype, ttl) in [
        ("dm:peer1", RoomType::Direct1to1, 0),
        ("grp:friends", RoomType::PrivateGroup, 90),
        ("geo:ru", RoomType::PublicChannel, 0),
        ("catalog:official", RoomType::CatalogRoom, 0),
    ] {
        db.upsert_room(&RoomRecord {
            room_id: rid.into(),
            room_type: rtype,
            ttl_days: ttl,
            slow_mode_sec: 0,
            max_msg_chars: 4000,
            current_epoch: 1,
            encrypted_room_key: Vec::new(),
            admin_ids: Vec::new(),
            ban_list: Vec::new(),
        })
        .expect("room");
    }

    let now_ts = 1_760_000_000i64;
    let old_ms = ((now_ts - 120 * 86_400) as u64) * 1000;
    let fresh_ms = ((now_ts - 10 * 86_400) as u64) * 1000;

    let messages = vec![
        ChatMessage {
            id: "grp-old-text".into(),
            chat_id: "grp:friends".into(),
            sender_id: "p1".into(),
            hlc: HlcTimestamp::new(old_ms, 0, "p1").to_canonical(),
            content: "Обычная болтовня 120 дней назад".into(),
            status: MessageStatus::Delivered,
            is_read: true,
            is_pinned: false,
            edited_at: None,
            is_deleted: false,
        },
        ChatMessage {
            id: "grp-old-pinned".into(),
            chat_id: "grp:friends".into(),
            sender_id: "p1".into(),
            hlc: HlcTimestamp::new(old_ms + 1, 0, "p1").to_canonical(),
            content: "Важные правила группы".into(),
            status: MessageStatus::Delivered,
            is_read: true,
            is_pinned: true,
            edited_at: None,
            is_deleted: false,
        },
        ChatMessage {
            id: "grp-old-magnet".into(),
            chat_id: "grp:friends".into(),
            sender_id: "p1".into(),
            hlc: HlcTimestamp::new(old_ms + 2, 0, "p1").to_canonical(),
            content: "Раздача magnet:?xt=urn:btih:1234567890abcdef1234567890abcdef12345678".into(),
            status: MessageStatus::Delivered,
            is_read: true,
            is_pinned: false,
            edited_at: None,
            is_deleted: false,
        },
        ChatMessage {
            id: "grp-fresh".into(),
            chat_id: "grp:friends".into(),
            sender_id: "p1".into(),
            hlc: HlcTimestamp::new(fresh_ms, 0, "p1").to_canonical(),
            content: "Свежее сообщение".into(),
            status: MessageStatus::Delivered,
            is_read: true,
            is_pinned: false,
            edited_at: None,
            is_deleted: false,
        },
        ChatMessage {
            id: "dm-old".into(),
            chat_id: "dm:peer1".into(),
            sender_id: "p1".into(),
            hlc: HlcTimestamp::new(old_ms, 0, "p1").to_canonical(),
            content: "Старая личка хранится вечно".into(),
            status: MessageStatus::Delivered,
            is_read: true,
            is_pinned: false,
            edited_at: None,
            is_deleted: false,
        },
        ChatMessage {
            id: "geo-old".into(),
            chat_id: "geo:ru".into(),
            sender_id: "p1".into(),
            hlc: HlcTimestamp::new(old_ms, 0, "p1").to_canonical(),
            content: "История гео-канала".into(),
            status: MessageStatus::Delivered,
            is_read: true,
            is_pinned: false,
            edited_at: None,
            is_deleted: false,
        },
    ];
    for m in &messages {
        db.upsert_message(m).expect("upsert msg");
    }

    // Queue entry stuck after >=12 retries and >7d overdue should be purged.
    db.enqueue("q-dead", "peerX", b"abc", now_ts - 20 * 86_400)
        .expect("enqueue");
    for step in 0..12 {
        let _ = db.schedule_retry("q-dead", now_ts - (19 - step) * 86_400);
    }

    let mut policy = RetentionPolicy::from_settings(90, 0, true, 0);
    assert_eq!(policy.effective_cache_limit_bytes(), MIN_ATTACHMENT_CACHE_BYTES);

    let untouchable = UntouchableSet::with_defaults(&paths);
    let rep = run_chat_retention(&db, &policy, &untouchable, now_ts).expect("retention");
    assert_eq!(rep.deleted_messages, 1);
    assert_eq!(rep.preserved_pinned, 1);
    assert_eq!(rep.preserved_links, 1);
    assert!(rep.expired_queue_purged >= 1);

    assert_eq!(db.list_messages("dm:peer1", 10, None).expect("dm").len(), 1);
    assert_eq!(db.list_messages("geo:ru", 10, None).expect("geo").len(), 1);
    assert_eq!(db.list_messages("grp:friends", 10, None).expect("grp").len(), 3);

    // Protect catalog attachment + pinned attachment; evict oldest unprotected attachment by LRU.
    let cat_hash = "c".repeat(64);
    db.upsert_catalog_item(&CatalogItem {
        id: "cat-keep".into(),
        room_id: "catalog:official".into(),
        category: TorrentCategory::Movie,
        title: "Catalog Movie".into(),
        version_or_year: "2025".into(),
        tags: vec![],
        description: "desc".into(),
        thumb: None,
        magnet_uri: None,
        file_ticket: None,
        content_blake3: cat_hash.clone(),
        approve_score: 5.0,
        spam_score: 0.0,
        malware_score: 0.0,
        is_hidden: false,
    })
    .expect("catalog");

    let blob_cat = paths.blobs_dir.join(format!("{cat_hash}.bin"));
    let blob_pin = paths.blobs_dir.join("pinned.bin");
    let blob_old = paths.blobs_dir.join("old.bin");
    let blob_new = paths.blobs_dir.join("new.bin");
    let app_rel = paths.blobs_dir.join("app_release.latest.bin");
    for p in [&blob_cat, &blob_pin, &blob_old, &blob_new, &app_rel] {
        fs::write(p, vec![7u8; 512]).expect("write blob");
    }

    for (h, p, pinned, acc) in [
        (cat_hash.as_str(), &blob_cat, false, 1),
        ("pinhash", &blob_pin, true, 2),
        ("oldhash", &blob_old, false, 3),
        ("newhash", &blob_new, false, 10),
    ] {
        db.upsert_attachment(&AttachmentRecord {
            hash: h.into(),
            size: 512,
            local_path: p.display().to_string(),
            chunk_bitmap: vec![1],
            is_pinned: pinned,
            downloaded_at: acc,
            last_accessed: acc,
        })
        .expect("att");
    }

    // Prune down to 2048 bytes: only old.bin (512B) should be evicted so remaining == 2048B.
    let prune_rep = prune_blobs_to_limit(&db, &paths.blobs_dir, 2048, &untouchable).expect("prune");
    assert_eq!(prune_rep.evicted_blobs, 1);
    assert!(!blob_old.exists());
    assert!(blob_new.exists() && blob_cat.exists() && blob_pin.exists() && app_rel.exists());

    // enforce_attachment_lru_cache honors >= 1 GiB floor, so keeps everything at small sizes.
    let floor_rep =
        enforce_attachment_lru_cache(&db, &paths.blobs_dir, &policy, &untouchable).expect("lru");
    assert_eq!(floor_rep.limit_bytes, MIN_ATTACHMENT_CACHE_BYTES);
    assert_eq!(floor_rep.evicted_blobs, 0);

    // User-triggered clear_evictable_blobs_safe removes new.bin but NEVER untouchables.
    let freed =
        clear_evictable_blobs_safe(Some(&db), &paths.blobs_dir, &untouchable).expect("clear safe");
    assert!(freed >= 512);
    assert!(!blob_new.exists());
    assert!(blob_cat.exists() && blob_pin.exists() && app_rel.exists());

    // Daily VACUUM runs once per 24h.
    assert!(run_daily_vacuum_if_due(&db, Some(&idx), &mut policy, now_ts).expect("vacuum 1"));
    assert!(!run_daily_vacuum_if_due(&db, Some(&idx), &mut policy, now_ts + 3600).expect("skip"));
    assert!(run_daily_vacuum_if_due(&db, Some(&idx), &mut policy, now_ts + 90_000).expect("vacuum 2"));

    let _ = fs::remove_dir_all(&dir);
}

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use asrx_p2p::{
    ChatDb, ChatMessage, FreshTorrentMeta, HistoryStore, HlcClock, IndexDb, IndexSearchQuery,
    MessageStatus, TorrentCategory, TorrentIndexStorage,
};

static BENCH_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_bench_dir(tag: &str) -> PathBuf {
    let n = BENCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("asrx_p2p_bench_{tag}_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create bench dir");
    dir
}

/// Target: fetching the latest 100 messages out of 10,000 in `chat.db` completes in < 10 ms.
#[test]
fn bench_chat_db_10k_messages_latest_100_under_10ms() {
    let dir = temp_bench_dir("chat_10k");
    let db = ChatDb::open(&dir.join("chat.db")).expect("open chat.db");
    let clock = HlcClock::new("bench01");

    let mut batch = Vec::with_capacity(10_000);
    for i in 0..10_000u64 {
        let hlc = clock.now_with_wall(1_700_000_000_000 + i).to_canonical();
        batch.push(ChatMessage {
            id: format!("msg-{i:06}"),
            chat_id: "room-main".to_string(),
            sender_id: format!("peer-{}", i % 32),
            hlc,
            content: format!("Тестовое сообщение #{i} обсуждение релизов RuTor и музыки FLAC"),
            status: MessageStatus::Delivered,
            is_read: true,
            is_pinned: i == 9_999,
            edited_at: None,
            is_deleted: false,
        });
    }

    let inserted = db.insert_messages_batch(&batch).expect("insert 10k messages");
    assert_eq!(inserted, 10_000);

    // Warm up SQLite page cache and prepared statement cache.
    let _ = db.list_messages("room-main", 100, None).expect("warmup");

    let started = Instant::now();
    let latest = db.list_messages("room-main", 100, None).expect("fetch latest 100");
    let elapsed = started.elapsed();

    assert_eq!(latest.len(), 100);
    assert_eq!(latest.first().map(|m| m.id.as_str()), Some("msg-009900"));
    assert_eq!(latest.last().map(|m| m.id.as_str()), Some("msg-009999"));
    assert!(
        elapsed.as_millis() < 10,
        "expected latest 100 of 10k messages in < 10 ms, got {:?}",
        elapsed
    );

    drop(db);
    let _ = fs::remove_dir_all(&dir);
}

/// Target: FTS5 search over 300,000 records in `torrents_index.db` completes in < 50 ms.
#[test]
fn bench_torrents_index_300k_fts5_under_50ms() {
    let dir = temp_bench_dir("index_300k");
    let db = IndexDb::open(&dir.join("torrents_index.db")).expect("open torrents_index.db");

    const TOTAL: usize = 300_000;
    const CHUNK: usize = 50_000;

    let titles = [
        "Дюна Часть вторая 4K HDR",
        "Интерстеллар IMAX BDRemux",
        "Властелин колец Братство кольца",
        "Pink Floyd Dark Side of the Moon FLAC",
        "Daft Punk Discovery Lossless FLAC",
        "Кино Звезда по имени Солнце FLAC",
    ];

    for chunk_start in (0..TOTAL).step_by(CHUNK) {
        let mut batch = Vec::with_capacity(CHUNK);
        for i in chunk_start..(chunk_start + CHUNK) {
            let (base_title, category) = if i == 250_422 {
                (
                    "Уникальный Космический Альбом Киберпанк 2099 FLAC".to_string(),
                    TorrentCategory::Music,
                )
            } else if i == 123_457 {
                (
                    "Солярис Тарковский Реставрация 4K HDR".to_string(),
                    TorrentCategory::Movie,
                )
            } else {
                let is_music = i % 3 == 0;
                (
                    format!("{} выпуск #{}", titles[i % titles.len()], i),
                    if is_music {
                        TorrentCategory::Music
                    } else {
                        TorrentCategory::Movie
                    },
                )
            };
            let ih = format!("{i:040x}");
            batch.push(FreshTorrentMeta {
                infohash: ih.clone(),
                title: base_title,
                year: Some(1980 + (i % 46) as u16),
                category,
                size: if category == TorrentCategory::Music {
                    512_000_000
                } else {
                    8_000_000_000
                },
                tracker: if i % 2 == 0 {
                    "rutor".to_string()
                } else {
                    "rutracker".to_string()
                },
                magnet_uri: format!("magnet:?xt=urn:btih:{ih}"),
                added_at: 1_700_000_000 + i as i64,
            });
        }
        db.insert_verified_batch(&batch, "base")
            .expect("insert 50k chunk");
    }

    db.optimize_fts().expect("optimize FTS5 index");
    let stats = db.stats().expect("stats");
    assert_eq!(stats.verified_count, TOTAL as u64);

    // Warm up SQLite FTS5 page cache.
    let _ = db
        .search_fts(&IndexSearchQuery {
            text: "Интерстеллар".into(),
            limit: 20,
            ..Default::default()
        })
        .expect("warmup fts");

    let start_video = Instant::now();
    let video_hits = db
        .search_fts(&IndexSearchQuery {
            text: "Солярис Тарковский".into(),
            category: Some(TorrentCategory::Movie),
            limit: 20,
            ..Default::default()
        })
        .expect("video fts");
    let video_elapsed = start_video.elapsed();
    assert_eq!(video_hits.len(), 1);
    assert!(
        video_elapsed.as_millis() < 50,
        "expected 300k FTS5 video search < 50 ms, got {:?}",
        video_elapsed
    );

    let start_music = Instant::now();
    let music_hits = db
        .search_fts(&IndexSearchQuery {
            text: "Космический Киберпанк".into(),
            category: Some(TorrentCategory::Music),
            limit: 20,
            ..Default::default()
        })
        .expect("music fts");
    let music_elapsed = start_music.elapsed();
    assert_eq!(music_hits.len(), 1);
    assert!(
        music_elapsed.as_millis() < 50,
        "expected 300k FTS5 music search < 50 ms, got {:?}",
        music_elapsed
    );

    drop(db);
    let _ = fs::remove_dir_all(&dir);
}

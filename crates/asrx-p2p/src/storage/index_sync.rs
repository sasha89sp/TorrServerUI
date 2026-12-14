use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{params, Connection, OpenFlags};

use crate::crypto::blake3_file_hex;
use crate::error::{P2pError, P2pResult};
use crate::storage::index::{normalize_infohash, IndexDb, INDEX_DB_SCHEMA_VERSION};
use crate::storage::IndexDeltaBatch;

pub(crate) fn open_and_init_connection(path: &Path) -> P2pResult<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_FULL_MUTEX;
    let conn = Connection::open_with_flags(path, flags)?;
    configure_index_conn(&conn)?;
    apply_index_schema(&conn)?;
    Ok(conn)
}

pub(crate) fn configure_index_conn(conn: &Connection) -> P2pResult<()> {
    conn.busy_timeout(Duration::from_millis(5000))?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -32768;
        ",
    )?;
    Ok(())
}

pub(crate) fn apply_index_schema(conn: &Connection) -> P2pResult<()> {
    let current: u32 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
    if current > INDEX_DB_SCHEMA_VERSION {
        return Err(P2pError::Storage(format!(
            "torrents_index.db schema version {current} is newer than supported {INDEX_DB_SCHEMA_VERSION}"
        )));
    }
    if current < 1 {
        conn.execute_batch(
            "
            BEGIN IMMEDIATE;

            CREATE TABLE IF NOT EXISTS torrents (
                infohash   TEXT PRIMARY KEY,
                title      TEXT NOT NULL,
                year       INTEGER,
                category   TEXT NOT NULL,
                size       INTEGER NOT NULL DEFAULT 0,
                tracker    TEXT NOT NULL,
                magnet_uri TEXT NOT NULL,
                added_at   INTEGER NOT NULL DEFAULT 0,
                pack_id    TEXT NOT NULL DEFAULT 'base'
            );
            CREATE INDEX IF NOT EXISTS idx_torrents_cat_added
                ON torrents(category, added_at DESC);
            CREATE INDEX IF NOT EXISTS idx_torrents_tracker
                ON torrents(tracker);

            CREATE VIRTUAL TABLE IF NOT EXISTS torrents_fts USING fts5(
                title,
                tracker,
                category,
                content='torrents',
                content_rowid='rowid',
                tokenize='unicode61 remove_diacritics 2'
            );
            CREATE TRIGGER IF NOT EXISTS trg_torrents_ai AFTER INSERT ON torrents BEGIN
                INSERT INTO torrents_fts(rowid, title, tracker, category)
                VALUES (new.rowid, new.title, new.tracker, new.category);
            END;
            CREATE TRIGGER IF NOT EXISTS trg_torrents_ad AFTER DELETE ON torrents BEGIN
                INSERT INTO torrents_fts(torrents_fts, rowid, title, tracker, category)
                VALUES('delete', old.rowid, old.title, old.tracker, old.category);
            END;
            CREATE TRIGGER IF NOT EXISTS trg_torrents_au AFTER UPDATE OF title, tracker, category ON torrents BEGIN
                INSERT INTO torrents_fts(torrents_fts, rowid, title, tracker, category)
                VALUES('delete', old.rowid, old.title, old.tracker, old.category);
                INSERT INTO torrents_fts(rowid, title, tracker, category)
                VALUES (new.rowid, new.title, new.tracker, new.category);
            END;

            CREATE TABLE IF NOT EXISTS pending_torrents (
                infohash       TEXT PRIMARY KEY,
                title          TEXT NOT NULL,
                year           INTEGER,
                category       TEXT NOT NULL,
                size           INTEGER NOT NULL DEFAULT 0,
                tracker        TEXT NOT NULL,
                magnet_uri     TEXT NOT NULL,
                added_at       INTEGER NOT NULL DEFAULT 0,
                first_seen_at  INTEGER NOT NULL,
                distinct_peers INTEGER NOT NULL DEFAULT 0,
                weighted_trust REAL NOT NULL DEFAULT 0.0
            );

            CREATE TABLE IF NOT EXISTS pending_votes (
                infohash     TEXT NOT NULL,
                peer_id      TEXT NOT NULL,
                trust_weight REAL NOT NULL,
                voted_at     INTEGER NOT NULL,
                PRIMARY KEY (infohash, peer_id),
                FOREIGN KEY (infohash) REFERENCES pending_torrents(infohash) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS index_meta (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            PRAGMA user_version = 1;
            COMMIT;
            ",
        )?;
    }
    Ok(())
}

pub(crate) fn export_zst_snapshot_inner(
    db: &IndexDb,
    out_zst_path: &Path,
    compression_level: i32,
) -> P2pResult<(u64, String, u64)> {
    if let Some(parent) = out_zst_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let tmp_sqlite = out_zst_path.with_extension("sqlite.tmp");
    if tmp_sqlite.exists() {
        let _ = fs::remove_file(&tmp_sqlite);
    }
    let count: u64 = {
        let conn = db.lock_conn()?;
        conn.execute_batch("INSERT INTO torrents_fts(torrents_fts) VALUES('optimize');")?;
        let escaped = tmp_sqlite.to_string_lossy().replace('\'', "''");
        conn.execute_batch(&format!("VACUUM INTO '{escaped}';"))?;
        conn.query_row("SELECT COUNT(*) FROM torrents", [], |r| r.get::<_, i64>(0))?
            .max(0) as u64
    };
    let tmp_zst = out_zst_path.with_extension("zst.tmp");
    {
        let src = BufReader::new(File::open(&tmp_sqlite)?);
        let dst = BufWriter::new(File::create(&tmp_zst)?);
        zstd::stream::copy_encode(src, dst, compression_level.clamp(1, 19))?;
    }
    let _ = fs::remove_file(&tmp_sqlite);
    fs::rename(&tmp_zst, out_zst_path)?;
    let digest = blake3_file_hex(out_zst_path)?;
    let size = fs::metadata(out_zst_path)?.len();
    Ok((count, digest, size))
}

pub(crate) fn import_zst_snapshot_inner(
    db: &IndexDb,
    zst_path: &Path,
    expected_blake3: Option<&str>,
) -> P2pResult<u64> {
    verify_optional_blake3(zst_path, expected_blake3)?;
    let tmp_sqlite = zst_path.with_extension("unpack.sqlite.tmp");
    decompress_zst_to_file(zst_path, &tmp_sqlite)?;

    let unpacked_count = {
        let check_conn = Connection::open_with_flags(&tmp_sqlite, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let cnt: i64 = check_conn.query_row("SELECT COUNT(*) FROM torrents", [], |r| r.get(0))?;
        cnt.max(0) as u64
    };

    if db.path() != Path::new(":memory:") {
        let mut guard = db.lock_conn()?;
        let placeholder = Connection::open_in_memory()?;
        let old = std::mem::replace(&mut *guard, placeholder);
        let _ = old.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        drop(old);
        for suffix in ["-wal", "-shm"] {
            let mut s = db.path().as_os_str().to_os_string();
            s.push(suffix);
            let _ = fs::remove_file(PathBuf::from(s));
        }
        if let Err(err) = fs::rename(&tmp_sqlite, db.path()) {
            let _ = fs::copy(&tmp_sqlite, db.path()).map_err(|_| err)?;
            let _ = fs::remove_file(&tmp_sqlite);
        }
        *guard = open_and_init_connection(db.path())?;
        return Ok(unpacked_count);
    }

    let res = (|| -> P2pResult<u64> {
        let mut conn = db.lock_conn()?;
        let escaped = tmp_sqlite.to_string_lossy().replace('\'', "''");
        conn.execute_batch(&format!("ATTACH DATABASE '{escaped}' AS snap;"))?;
        let tx_res = (|| -> P2pResult<u64> {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM main.torrents", [])?;
            let changed = tx.execute(
                "INSERT OR REPLACE INTO main.torrents
                    (infohash, title, year, category, size, tracker, magnet_uri, added_at, pack_id)
                 SELECT infohash, title, year, category, size, tracker, magnet_uri, added_at, pack_id
                 FROM snap.torrents",
                [],
            )?;
            tx.commit()?;
            Ok(changed as u64)
        })();
        let _ = conn.execute_batch("DETACH DATABASE snap;");
        tx_res
    })();
    let _ = fs::remove_file(&tmp_sqlite);
    res
}

pub(crate) fn merge_optional_pack_zst_inner(
    db: &IndexDb,
    zst_path: &Path,
    pack_id: &str,
    expected_blake3: Option<&str>,
) -> P2pResult<u64> {
    verify_optional_blake3(zst_path, expected_blake3)?;
    let tmp_db = zst_path.with_extension("merge.sqlite.tmp");
    decompress_zst_to_file(zst_path, &tmp_db)?;
    let res = (|| -> P2pResult<u64> {
        let mut conn = db.lock_conn()?;
        let escaped = tmp_db.to_string_lossy().replace('\'', "''");
        conn.execute_batch(&format!("ATTACH DATABASE '{escaped}' AS ext_pack;"))?;
        let tx_res = (|| -> P2pResult<u64> {
            let tx = conn.transaction()?;
            let changed = tx.execute(
                "INSERT OR IGNORE INTO main.torrents
                    (infohash, title, year, category, size, tracker, magnet_uri, added_at, pack_id)
                 SELECT infohash, title, year, category, size, tracker, magnet_uri, added_at, ?1
                 FROM ext_pack.torrents",
                params![pack_id],
            )?;
            tx.commit()?;
            Ok(changed as u64)
        })();
        let _ = conn.execute_batch("DETACH DATABASE ext_pack;");
        tx_res
    })();
    let _ = fs::remove_file(&tmp_db);
    res
}

pub(crate) fn apply_zst_delta_inner(
    db: &IndexDb,
    zst_delta_path: &Path,
    expected_blake3: Option<&str>,
) -> P2pResult<usize> {
    verify_optional_blake3(zst_delta_path, expected_blake3)?;
    let compressed = fs::read(zst_delta_path)?;
    let raw = zstd::stream::decode_all(compressed.as_slice())?;
    let batch: IndexDeltaBatch = postcard::from_bytes(&raw)
        .or_else(|_| serde_json::from_slice(&raw))
        .map_err(|e| P2pError::Codec(format!("failed to decode index delta: {e}")))?;

    let mut conn = db.lock_conn()?;
    let tx = conn.transaction()?;
    let mut applied = 0usize;
    {
        let mut upsert = tx.prepare_cached(
            "INSERT INTO torrents
                (infohash, title, year, category, size, tracker, magnet_uri, added_at, pack_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'base')
             ON CONFLICT(infohash) DO UPDATE SET
                title = excluded.title,
                year = COALESCE(excluded.year, torrents.year),
                category = excluded.category,
                size = CASE WHEN excluded.size > 0 THEN excluded.size ELSE torrents.size END,
                tracker = excluded.tracker,
                magnet_uri = excluded.magnet_uri,
                added_at = MAX(torrents.added_at, excluded.added_at)",
        )?;
        for item in &batch.upserts {
            let ih = normalize_infohash(&item.infohash, &item.magnet_uri);
            if ih.is_empty() || item.title.trim().is_empty() {
                continue;
            }
            applied += upsert.execute(params![
                ih,
                item.title.trim(),
                item.year.map(i64::from),
                item.category.as_str(),
                item.size as i64,
                item.tracker.trim(),
                item.magnet_uri.trim(),
                item.added_at,
            ])?;
            let _ = tx.execute("DELETE FROM pending_torrents WHERE infohash = ?1", params![ih]);
        }
        let mut del = tx.prepare_cached("DELETE FROM torrents WHERE infohash = ?1")?;
        for hash in &batch.tombstones {
            applied += del.execute(params![hash.trim().to_ascii_lowercase()])?;
        }
    }
    tx.execute(
        "INSERT INTO index_meta(key, value) VALUES ('epoch', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![batch.target_epoch.to_string()],
    )?;
    tx.execute(
        "INSERT INTO index_meta(key, value) VALUES ('last_delta_id', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![batch.delta_id],
    )?;
    tx.commit()?;
    Ok(applied)
}

fn verify_optional_blake3(path: &Path, expected: Option<&str>) -> P2pResult<()> {
    if let Some(exp) = expected.map(str::trim).filter(|s| !s.is_empty()) {
        let actual = blake3_file_hex(path)?;
        if !actual.eq_ignore_ascii_case(exp) {
            return Err(P2pError::Crypto(format!(
                "BLAKE3 mismatch for {}: expected {exp}, got {actual}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn decompress_zst_to_file(zst_path: &Path, out_path: &Path) -> P2pResult<()> {
    let src = BufReader::new(File::open(zst_path)?);
    let dst = BufWriter::new(File::create(out_path)?);
    zstd::stream::copy_decode(src, dst)?;
    Ok(())
}

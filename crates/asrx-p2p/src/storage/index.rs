use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::{params, Connection, OptionalExtension};

use crate::crypto::blake3_file_hex;
use crate::error::{P2pError, P2pResult};
use crate::storage::history_rows::collect_rows;
use crate::storage::index_quarantine::{search_pending, submit_fresh_meta_inner};
use crate::storage::index_sync::{
    apply_zst_delta_inner, apply_index_schema, configure_index_conn, export_zst_snapshot_inner,
    import_zst_snapshot_inner, merge_optional_pack_zst_inner, open_and_init_connection,
};
use crate::storage::{
    build_fts5_match_query, IndexDeltaBatch, IndexSearchQuery, QuarantinePolicy,
    TorrentIndexStorage,
};
use crate::types::{
    extract_infohash_lossy, FreshTorrentMeta, IndexDbStats, IndexedTorrent, TorrentCategory,
    TrustLevel,
};

pub const INDEX_DB_SCHEMA_VERSION: u32 = 1;

/// Strictly isolated SQLite 3 WAL + FTS5 database for offline torrent & music search (`torrents_index.db`).
/// Never stores posters/images — text metadata + magnet URIs only.
#[derive(Clone)]
pub struct IndexDb {
    conn: Arc<Mutex<Connection>>,
    path: PathBuf,
}

impl IndexDb {
    pub fn open(path: &Path) -> P2pResult<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let conn = open_and_init_connection(path)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: path.to_path_buf(),
        })
    }

    pub fn open_in_memory() -> P2pResult<Self> {
        let conn = Connection::open_in_memory()?;
        configure_index_conn(&conn)?;
        apply_index_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: PathBuf::from(":memory:"),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn lock_conn(&self) -> P2pResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| P2pError::Storage("torrents_index.db mutex poisoned".into()))
    }

    /// Bulk-inserts verified torrent records in a single transaction (fast snapshot build/import).
    pub fn insert_verified_batch(
        &self,
        items: &[FreshTorrentMeta],
        pack_id: &str,
    ) -> P2pResult<usize> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let mut inserted = 0usize;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO torrents
                    (infohash, title, year, category, size, tracker, magnet_uri, added_at, pack_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(infohash) DO UPDATE SET
                    title = excluded.title,
                    year = COALESCE(excluded.year, torrents.year),
                    category = excluded.category,
                    size = CASE WHEN excluded.size > 0 THEN excluded.size ELSE torrents.size END,
                    tracker = excluded.tracker,
                    magnet_uri = excluded.magnet_uri,
                    added_at = MAX(torrents.added_at, excluded.added_at)",
            )?;
            for item in items {
                let ih = normalize_infohash(&item.infohash, &item.magnet_uri);
                if ih.is_empty() || item.title.trim().is_empty() || item.magnet_uri.trim().is_empty()
                {
                    continue;
                }
                let changed = stmt.execute(params![
                    ih,
                    item.title.trim(),
                    item.year.map(i64::from),
                    item.category.as_str(),
                    item.size as i64,
                    item.tracker.trim(),
                    item.magnet_uri.trim(),
                    item.added_at,
                    pack_id,
                ])?;
                inserted += changed;
            }
        }
        tx.commit()?;
        Ok(inserted)
    }

    /// Runs FTS5 optimize & WAL checkpoint so query latency stays < 50 ms at 300k+ rows.
    pub fn optimize_fts(&self) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch(
            "INSERT INTO torrents_fts(torrents_fts) VALUES('optimize');
             PRAGMA wal_checkpoint(TRUNCATE);",
        )?;
        Ok(())
    }

    pub fn set_meta(&self, key: &str, value: &str) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO index_meta(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> P2pResult<Option<String>> {
        let conn = self.lock_conn()?;
        let val = conn
            .query_row(
                "SELECT value FROM index_meta WHERE key = ?1",
                params![key],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }

    /// Exports the current index database into a clean zstd-compressed snapshot file (`torrents_index.db.zst`).
    pub fn export_zst_snapshot(
        &self,
        out_zst_path: &Path,
        compression_level: i32,
    ) -> P2pResult<(u64, String, u64)> {
        export_zst_snapshot_inner(self, out_zst_path, compression_level)
    }

    /// Merges an optional secondary tracker dump (`torrents_index_extra.db.zst`) into this DB
    /// without touching the mandatory `base` (RuTor + Music) records.
    pub fn merge_optional_pack_zst(
        &self,
        zst_path: &Path,
        pack_id: &str,
        expected_blake3: Option<&str>,
    ) -> P2pResult<u64> {
        merge_optional_pack_zst_inner(self, zst_path, pack_id, expected_blake3)
    }

    /// Encodes a delta batch as zstd-compressed postcard bytes (for testing/publishing deltas).
    pub fn write_zst_delta(batch: &IndexDeltaBatch, out_path: &Path) -> P2pResult<String> {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let raw = postcard::to_allocvec(batch).map_err(|e| P2pError::Codec(e.to_string()))?;
        let compressed = zstd::stream::encode_all(raw.as_slice(), 6)?;
        let tmp = out_path.with_extension("delta.tmp");
        fs::write(&tmp, &compressed)?;
        fs::rename(&tmp, out_path)?;
        blake3_file_hex(out_path)
    }
}

impl TorrentIndexStorage for IndexDb {
    fn search_fts(&self, query: &IndexSearchQuery) -> P2pResult<Vec<IndexedTorrent>> {
        let Some(fts_q) = build_fts5_match_query(&query.text) else {
            return Ok(Vec::new());
        };
        let conn = self.lock_conn()?;
        let lim = query.limit.clamp(1, 200) as i64;
        let off = query.offset as i64;
        let cat_str = query.category.map(TorrentCategory::as_str);
        let tracker_str = query
            .tracker
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let mut results = {
            let mut stmt = conn.prepare_cached(
                "SELECT t.infohash, t.title, t.year, t.category, t.size, t.tracker, t.magnet_uri, t.added_at
                 FROM torrents_fts f
                 JOIN torrents t ON t.rowid = f.rowid
                 WHERE torrents_fts MATCH ?1
                   AND (?2 IS NULL OR t.category = ?2)
                   AND (?3 IS NULL OR LOWER(t.tracker) = LOWER(?3))
                 ORDER BY bm25(torrents_fts), t.added_at DESC
                 LIMIT ?4 OFFSET ?5",
            )?;
            let rows = stmt.query_map(params![fts_q, cat_str, tracker_str, lim, off], |r| {
                Ok(IndexedTorrent {
                    infohash: r.get(0)?,
                    title: r.get(1)?,
                    year: r.get::<_, Option<i64>>(2)?.and_then(|y| u16::try_from(y).ok()),
                    category: TorrentCategory::from_str_lossy(&r.get::<_, String>(3)?),
                    size: r.get::<_, i64>(4)?.max(0) as u64,
                    tracker: r.get(5)?,
                    magnet_uri: r.get(6)?,
                    added_at: r.get(7)?,
                    is_verified: true,
                })
            })?;
            collect_rows(rows)?
        };

        if query.include_unverified && results.len() < query.limit.clamp(1, 200) {
            let rem = query.limit.clamp(1, 200) - results.len();
            let pending = search_pending(&conn, &query.text, cat_str, tracker_str, rem)?;
            for item in pending {
                if !results.iter().any(|r| r.infohash == item.infohash) {
                    results.push(item);
                }
            }
        }
        Ok(results)
    }

    fn submit_fresh_meta(
        &self,
        meta: &FreshTorrentMeta,
        peer_id: &str,
        peer_trust: TrustLevel,
        policy: &QuarantinePolicy,
        now_ts: i64,
    ) -> P2pResult<bool> {
        let mut conn = self.lock_conn()?;
        submit_fresh_meta_inner(&mut conn, meta, peer_id, peer_trust, policy, now_ts)
    }

    fn import_zst_snapshot(
        &self,
        zst_path: &Path,
        expected_blake3: Option<&str>,
    ) -> P2pResult<u64> {
        import_zst_snapshot_inner(self, zst_path, expected_blake3)
    }

    fn apply_zst_delta(
        &self,
        zst_delta_path: &Path,
        expected_blake3: Option<&str>,
    ) -> P2pResult<usize> {
        apply_zst_delta_inner(self, zst_delta_path, expected_blake3)
    }

    fn stats(&self) -> P2pResult<IndexDbStats> {
        let conn = self.lock_conn()?;
        let verified_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM torrents", [], |r| r.get(0))?;
        let pending_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM pending_torrents", [], |r| r.get(0))?;
        let epoch: u64 = conn
            .query_row(
                "SELECT value FROM index_meta WHERE key = 'epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let db_size_bytes = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        Ok(IndexDbStats {
            verified_count: verified_count.max(0) as u64,
            pending_count: pending_count.max(0) as u64,
            epoch,
            db_size_bytes,
        })
    }
}

pub(crate) fn normalize_infohash(infohash: &str, magnet_uri: &str) -> String {
    let cleaned = infohash.trim().to_ascii_lowercase();
    if cleaned.len() == 40 || cleaned.len() == 32 {
        return cleaned;
    }
    extract_infohash_lossy(magnet_uri).unwrap_or(cleaned)
}

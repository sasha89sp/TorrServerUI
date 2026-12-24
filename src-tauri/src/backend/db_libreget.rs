//! SQLite WAL persistence for LibreGet download queue and deduplication archive.

use chrono::Utc;
use rusqlite::{params, Connection};

use crate::backend::db::AppDb;
use crate::backend::libreget_types::{canonical_url_key, LibreGetTask};

pub fn ensure_libreget_tables(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS asrx_libreget_tasks (
             id TEXT PRIMARY KEY,
             url TEXT NOT NULL,
             tool TEXT NOT NULL DEFAULT 'ytdlp',
             title TEXT NOT NULL DEFAULT '',
             extractor TEXT NOT NULL DEFAULT '',
             quality TEXT NOT NULL DEFAULT 'best',
             ext TEXT NOT NULL DEFAULT '',
             status TEXT NOT NULL DEFAULT 'queued',
             progress_pct REAL NOT NULL DEFAULT 0.0,
             speed_text TEXT NOT NULL DEFAULT '',
             eta_text TEXT NOT NULL DEFAULT '',
             size_bytes INTEGER NOT NULL DEFAULT 0,
             downloaded_bytes INTEGER NOT NULL DEFAULT 0,
             file_path TEXT NOT NULL DEFAULT '',
             output_dir TEXT NOT NULL DEFAULT '',
             thumb_url TEXT NOT NULL DEFAULT '',
             cookie_domain TEXT NOT NULL DEFAULT '',
             error_msg TEXT NOT NULL DEFAULT '',
             created_at INTEGER NOT NULL DEFAULT 0,
             finished_at INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS asrx_libreget_archive (
             canonical_url TEXT PRIMARY KEY,
             title TEXT NOT NULL DEFAULT '',
             file_path TEXT NOT NULL DEFAULT '',
             downloaded_at INTEGER NOT NULL DEFAULT 0
         );",
    )
    .map_err(|e| format!("LibreGet schema init error: {e}"))
}

fn map_task_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<LibreGetTask> {
    Ok(LibreGetTask {
        id: r.get(0)?,
        url: r.get(1)?,
        tool: r.get(2)?,
        title: r.get(3)?,
        extractor: r.get(4)?,
        quality: r.get(5)?,
        ext: r.get(6)?,
        status: r.get(7)?,
        progress_pct: r.get(8)?,
        speed_text: r.get(9)?,
        eta_text: r.get(10)?,
        size_bytes: r.get::<_, i64>(11)?.max(0) as u64,
        downloaded_bytes: r.get::<_, i64>(12)?.max(0) as u64,
        file_path: r.get(13)?,
        output_dir: r.get(14)?,
        thumb_url: r.get(15)?,
        cookie_domain: r.get(16)?,
        error_msg: r.get(17)?,
        created_at: r.get(18)?,
        finished_at: r.get(19)?,
    })
}

impl AppDb {
    pub fn libreget_upsert_task(&self, t: &LibreGetTask) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute(
            "INSERT INTO asrx_libreget_tasks(
                id, url, tool, title, extractor, quality, ext, status,
                progress_pct, speed_text, eta_text, size_bytes, downloaded_bytes,
                file_path, output_dir, thumb_url, cookie_domain, error_msg,
                created_at, finished_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)
             ON CONFLICT(id) DO UPDATE SET
                url = excluded.url,
                tool = excluded.tool,
                title = excluded.title,
                extractor = excluded.extractor,
                quality = excluded.quality,
                ext = excluded.ext,
                status = excluded.status,
                progress_pct = excluded.progress_pct,
                speed_text = excluded.speed_text,
                eta_text = excluded.eta_text,
                size_bytes = excluded.size_bytes,
                downloaded_bytes = excluded.downloaded_bytes,
                file_path = excluded.file_path,
                output_dir = excluded.output_dir,
                thumb_url = excluded.thumb_url,
                cookie_domain = excluded.cookie_domain,
                error_msg = excluded.error_msg,
                finished_at = excluded.finished_at",
            params![
                t.id,
                t.url,
                t.tool,
                t.title,
                t.extractor,
                t.quality,
                t.ext,
                t.status,
                t.progress_pct,
                t.speed_text,
                t.eta_text,
                t.size_bytes as i64,
                t.downloaded_bytes as i64,
                t.file_path,
                t.output_dir,
                t.thumb_url,
                t.cookie_domain,
                t.error_msg,
                t.created_at,
                t.finished_at
            ],
        )
        .map_err(|e| format!("libreget_upsert_task error: {e}"))?;
        Ok(())
    }

    pub fn libreget_list_tasks(&self) -> Result<Vec<LibreGetTask>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, url, tool, title, extractor, quality, ext, status,
                        progress_pct, speed_text, eta_text, size_bytes, downloaded_bytes,
                        file_path, output_dir, thumb_url, cookie_domain, error_msg,
                        created_at, finished_at
                 FROM asrx_libreget_tasks
                 ORDER BY created_at DESC LIMIT 300",
            )
            .map_err(|e| format!("libreget_list_tasks prepare: {e}"))?;
        let rows = stmt
            .query_map([], map_task_row)
            .map_err(|e| format!("libreget_list_tasks query: {e}"))?;
        let mut out = Vec::new();
        for r in rows.flatten() {
            out.push(r);
        }
        Ok(out)
    }

    pub fn libreget_get_task(&self, id: &str) -> Result<Option<LibreGetTask>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, url, tool, title, extractor, quality, ext, status,
                        progress_pct, speed_text, eta_text, size_bytes, downloaded_bytes,
                        file_path, output_dir, thumb_url, cookie_domain, error_msg,
                        created_at, finished_at
                 FROM asrx_libreget_tasks WHERE id = ?1",
            )
            .map_err(|e| format!("libreget_get_task prepare: {e}"))?;
        let mut rows = stmt
            .query_map(params![id], map_task_row)
            .map_err(|e| format!("libreget_get_task query: {e}"))?;
        Ok(rows.next().and_then(|r| r.ok()))
    }

    pub fn libreget_delete_task(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute("DELETE FROM asrx_libreget_tasks WHERE id = ?1", params![id])
            .map_err(|e| format!("libreget_delete_task error: {e}"))?;
        Ok(())
    }

    pub fn libreget_clear_finished(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let n = conn
            .execute(
                "DELETE FROM asrx_libreget_tasks WHERE status IN ('done', 'error', 'paused')",
                [],
            )
            .map_err(|e| format!("libreget_clear_finished error: {e}"))?;
        Ok(n)
    }

    pub fn libreget_has_archive(&self, raw_url: &str) -> Option<String> {
        let key = canonical_url_key(raw_url);
        let Ok(conn) = self.conn.lock() else {
            return None;
        };
        conn.query_row(
            "SELECT file_path FROM asrx_libreget_archive WHERE canonical_url = ?1",
            params![key],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .filter(|p| !p.trim().is_empty())
    }

    pub fn libreget_record_archive(&self, raw_url: &str, title: &str, file_path: &str) {
        let key = canonical_url_key(raw_url);
        if key.is_empty() {
            return;
        }
        if let Ok(conn) = self.conn.lock() {
            let now = Utc::now().timestamp();
            let _ = conn.execute(
                "INSERT INTO asrx_libreget_archive(canonical_url, title, file_path, downloaded_at)
                 VALUES(?1, ?2, ?3, ?4)
                 ON CONFLICT(canonical_url) DO UPDATE SET
                    title = excluded.title,
                    file_path = excluded.file_path,
                    downloaded_at = excluded.downloaded_at",
                params![key, title, file_path, now],
            );
        }
    }
}

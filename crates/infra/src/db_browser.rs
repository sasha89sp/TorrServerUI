use chrono::Utc;
use rusqlite::{params, Connection};
use torrserver_core::RUTRACKER_ONION_MIRROR;

use crate::db::{AppDatabase, DbError};

/// Saved bookmark entry for the Built-in Browser (AWG / Tor `.onion` / Direct).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserBookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    /// `"auto"` | `"awg"` | `"tor"` | `"direct"`
    pub proxy_mode: String,
    pub sort_order: i32,
    pub created_at: i64,
}

pub fn ensure_browser_tables(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS browser_bookmarks (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            url TEXT NOT NULL,
            proxy_mode TEXT NOT NULL DEFAULT 'auto',
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL DEFAULT 0
        );",
    )?;
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM browser_bookmarks", [], |r| r.get(0))
        .unwrap_or(0);
    if count == 0 {
        let now = Utc::now().timestamp();
        let defaults = [
            (
                "preset-rutracker",
                "RuTracker",
                "https://rutracker.org/forum/index.php",
                "auto",
                0,
            ),
            (
                "preset-rutracker-onion",
                "RuTracker (.onion)",
                RUTRACKER_ONION_MIRROR,
                "tor",
                1,
            ),
            ("preset-rutor", "RuTor", "https://rutor.info", "auto", 2),
            (
                "preset-kinopoisk",
                "Кинопоиск",
                "https://www.kinopoisk.ru",
                "direct",
                3,
            ),
        ];
        for (id, title, url, mode, order) in defaults {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO browser_bookmarks (id, title, url, proxy_mode, sort_order, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, title, url, mode, order, now],
            );
        }
    }
    Ok(())
}

impl AppDatabase {
    pub fn list_browser_bookmarks(&self) -> Result<Vec<BrowserBookmark>, DbError> {
        let Some(arc) = self.conn_arc() else {
            return Ok(Vec::new());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        let mut stmt = conn.prepare(
            "SELECT id, title, url, proxy_mode, sort_order, created_at
             FROM browser_bookmarks
             ORDER BY sort_order ASC, created_at ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(BrowserBookmark {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    url: r.get(2)?,
                    proxy_mode: r.get(3)?,
                    sort_order: r.get(4)?,
                    created_at: r.get(5)?,
                })
            })?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    pub fn upsert_browser_bookmark(&self, bm: &BrowserBookmark) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute(
            "INSERT INTO browser_bookmarks (id, title, url, proxy_mode, sort_order, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                 title = excluded.title,
                 url = excluded.url,
                 proxy_mode = excluded.proxy_mode,
                 sort_order = excluded.sort_order",
            params![
                bm.id,
                bm.title,
                bm.url,
                bm.proxy_mode,
                bm.sort_order,
                bm.created_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_browser_bookmark(&self, id: &str) -> Result<(), DbError> {
        if self.is_read_only() {
            return Ok(());
        }
        let Some(arc) = self.conn_arc() else {
            return Ok(());
        };
        let conn = arc.lock().map_err(|_| DbError::LockPoisoned)?;
        conn.execute("DELETE FROM browser_bookmarks WHERE id = ?1", params![id])?;
        Ok(())
    }
}

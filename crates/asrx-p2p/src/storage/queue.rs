use rusqlite::{params, OptionalExtension};

use crate::error::P2pResult;
use crate::storage::history::collect_rows;
use crate::storage::{ChatDb, OutgoingQueueEntry, OutgoingQueueStore};
use crate::types::MessageStatus;

/// Exponential backoff ladder for 1-to-1 store-and-forward delivery:
/// 5s -> 30s -> 5min (300s) -> 1h (3600s) -> 24h (86400s).
pub const BACKOFF_DELAYS_SECS: [i64; 5] = [5, 30, 300, 3600, 86_400];

/// Entries older than 30 days are automatically purged.
pub const QUEUE_TTL_SECS: i64 = 30 * 86_400;

/// Computes the backoff delay in seconds for a given zero-based retry index.
pub fn backoff_delay_secs(retry_count: u32) -> i64 {
    let idx = (retry_count as usize).min(BACKOFF_DELAYS_SECS.len() - 1);
    BACKOFF_DELAYS_SECS[idx]
}

impl OutgoingQueueStore for ChatDb {
    fn enqueue(&self, id: &str, peer_id: &str, payload: &[u8], now_ts: i64) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO outgoing_queue
                (id, peer_id, payload, created_at, retry_count, next_retry_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?4)",
            params![id, peer_id, payload, now_ts],
        )?;
        let _ = conn.execute(
            "UPDATE messages SET status = ?1 WHERE id = ?2",
            params![MessageStatus::Pending.as_str(), id],
        );
        Ok(())
    }

    fn fetch_due(&self, now_ts: i64, limit: usize) -> P2pResult<Vec<OutgoingQueueEntry>> {
        let conn = self.lock_conn()?;
        let lim = limit.clamp(1, 500) as i64;
        let mut stmt = conn.prepare_cached(
            "SELECT id, peer_id, payload, created_at, retry_count, next_retry_at
             FROM outgoing_queue
             WHERE next_retry_at <= ?1
             ORDER BY next_retry_at ASC, created_at ASC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![now_ts, lim], |r| {
            Ok(OutgoingQueueEntry {
                id: r.get(0)?,
                peer_id: r.get(1)?,
                payload: r.get(2)?,
                created_at: r.get(3)?,
                retry_count: r.get::<_, u32>(4)?,
                next_retry_at: r.get(5)?,
            })
        })?;
        collect_rows(rows)
    }

    fn mark_sent(&self, id: &str) -> P2pResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE messages SET status = ?1 WHERE id = ?2 AND status = 'pending'",
            params![MessageStatus::Sent.as_str(), id],
        )?;
        Ok(())
    }

    fn mark_delivered(&self, id: &str) -> P2pResult<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM outgoing_queue WHERE id = ?1", params![id])?;
        tx.execute(
            "UPDATE messages SET status = ?1 WHERE id = ?2",
            params![MessageStatus::Delivered.as_str(), id],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn schedule_retry(&self, id: &str, now_ts: i64) -> P2pResult<Option<i64>> {
        let conn = self.lock_conn()?;
        let row: Option<(i64, u32)> = conn
            .query_row(
                "SELECT created_at, retry_count FROM outgoing_queue WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((created_at, retry_count)) = row else {
            return Ok(None);
        };
        if now_ts.saturating_sub(created_at) >= QUEUE_TTL_SECS {
            conn.execute("DELETE FROM outgoing_queue WHERE id = ?1", params![id])?;
            let _ = conn.execute(
                "UPDATE messages SET status = ?1 WHERE id = ?2",
                params![MessageStatus::Failed.as_str(), id],
            );
            return Ok(None);
        }
        let delay = backoff_delay_secs(retry_count);
        let next_retry = now_ts.saturating_add(delay);
        conn.execute(
            "UPDATE outgoing_queue
             SET retry_count = ?1, next_retry_at = ?2
             WHERE id = ?3",
            params![retry_count.saturating_add(1), next_retry, id],
        )?;
        Ok(Some(next_retry))
    }

    fn purge_expired(&self, now_ts: i64) -> P2pResult<usize> {
        let cutoff = now_ts.saturating_sub(QUEUE_TTL_SECS);
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let expired_ids: Vec<String> = {
            let mut stmt =
                tx.prepare("SELECT id FROM outgoing_queue WHERE created_at <= ?1")?;
            let rows = stmt.query_map(params![cutoff], |r| r.get::<_, String>(0))?;
            collect_rows(rows)?
        };
        for id in &expired_ids {
            let _ = tx.execute(
                "UPDATE messages SET status = ?1 WHERE id = ?2 AND status != 'delivered'",
                params![MessageStatus::Failed.as_str(), id],
            );
        }
        let deleted = tx.execute(
            "DELETE FROM outgoing_queue WHERE created_at <= ?1",
            params![cutoff],
        )?;
        tx.commit()?;
        Ok(deleted)
    }
}

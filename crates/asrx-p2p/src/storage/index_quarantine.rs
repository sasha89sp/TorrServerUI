use rusqlite::{params, Connection, OptionalExtension};

use crate::error::P2pResult;
use crate::storage::history::collect_rows;
use crate::storage::index::normalize_infohash;
use crate::storage::QuarantinePolicy;
use crate::types::{FreshTorrentMeta, IndexedTorrent, TorrentCategory, TrustLevel};

/// Records a P2P-announced `FreshTorrentMeta` into `pending_torrents` quarantine.
/// Returns `Ok(true)` if the entry reached quorum (3-5 distinct peers + Web of Trust weight)
/// and was promoted into the verified `torrents` index.
pub(crate) fn submit_fresh_meta_inner(
    conn: &mut Connection,
    meta: &FreshTorrentMeta,
    peer_id: &str,
    peer_trust: TrustLevel,
    policy: &QuarantinePolicy,
    now_ts: i64,
) -> P2pResult<bool> {
    if peer_trust == TrustLevel::Blocked {
        return Ok(false);
    }
    let ih = normalize_infohash(&meta.infohash, &meta.magnet_uri);
    if ih.is_empty() || meta.title.trim().is_empty() || meta.magnet_uri.trim().is_empty() {
        return Ok(false);
    }

    let tx = conn.transaction()?;

    // Already verified in main index? Nothing to quarantine.
    let exists_main: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM torrents WHERE infohash = ?1",
            params![ih],
            |r| r.get(0),
        )
        .optional()?;
    if exists_main.is_some() {
        tx.commit()?;
        return Ok(false);
    }

    tx.execute(
        "INSERT OR IGNORE INTO pending_torrents
            (infohash, title, year, category, size, tracker, magnet_uri, added_at, first_seen_at, distinct_peers, weighted_trust)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 0.0)",
        params![
            ih,
            meta.title.trim(),
            meta.year.map(i64::from),
            meta.category.as_str(),
            meta.size as i64,
            meta.tracker.trim(),
            meta.magnet_uri.trim(),
            meta.added_at,
            now_ts,
        ],
    )?;

    let weight = peer_trust.quarantine_weight();
    tx.execute(
        "INSERT INTO pending_votes (infohash, peer_id, trust_weight, voted_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(infohash, peer_id) DO UPDATE SET
            trust_weight = MAX(pending_votes.trust_weight, excluded.trust_weight),
            voted_at = excluded.voted_at",
        params![ih, peer_id.trim(), weight, now_ts],
    )?;

    let (distinct_peers, weighted_trust): (u32, f64) = tx.query_row(
        "SELECT COUNT(DISTINCT peer_id), COALESCE(SUM(trust_weight), 0.0)
         FROM pending_votes
         WHERE infohash = ?1",
        params![ih],
        |r| Ok((r.get::<_, u32>(0)?, r.get::<_, f64>(1)?)),
    )?;

    tx.execute(
        "UPDATE pending_torrents
         SET distinct_peers = ?1, weighted_trust = ?2
         WHERE infohash = ?3",
        params![distinct_peers, weighted_trust, ih],
    )?;

    // Require BOTH multiple independent peers (>= 2 for high-trust WoT, or >= policy.min_distinct_peers)
    // AND weighted trust threshold so a single untrusted peer can NEVER inject directly into `torrents`.
    let required_peers = policy.min_distinct_peers.max(2);
    let wot_fast_track = distinct_peers >= 2 && weighted_trust >= policy.min_weighted_trust + 1.5;
    let promoted = (distinct_peers >= required_peers && weighted_trust >= policy.min_weighted_trust)
        || wot_fast_track;

    if promoted {
        tx.execute(
            "INSERT OR IGNORE INTO torrents
                (infohash, title, year, category, size, tracker, magnet_uri, added_at, pack_id)
             SELECT infohash, title, year, category, size, tracker, magnet_uri, added_at, 'p2p_verified'
             FROM pending_torrents
             WHERE infohash = ?1",
            params![ih],
        )?;
        tx.execute(
            "DELETE FROM pending_torrents WHERE infohash = ?1",
            params![ih],
        )?;
    }

    tx.commit()?;
    Ok(promoted)
}

/// Searches quarantined `pending_torrents` entries; results are tagged `is_verified = false` («Непроверено»).
pub(crate) fn search_pending(
    conn: &Connection,
    raw_query: &str,
    category: Option<&str>,
    tracker: Option<&str>,
    limit: usize,
) -> P2pResult<Vec<IndexedTorrent>> {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let pattern = format!("%{trimmed}%");
    let mut stmt = conn.prepare_cached(
        "SELECT infohash, title, year, category, size, tracker, magnet_uri, added_at
         FROM pending_torrents
         WHERE title LIKE ?1
           AND (?2 IS NULL OR category = ?2)
           AND (?3 IS NULL OR LOWER(tracker) = LOWER(?3))
         ORDER BY weighted_trust DESC, added_at DESC
         LIMIT ?4",
    )?;
    let rows = stmt.query_map(params![pattern, category, tracker, limit as i64], |r| {
        Ok(IndexedTorrent {
            infohash: r.get(0)?,
            title: r.get(1)?,
            year: r.get::<_, Option<i64>>(2)?.and_then(|y| u16::try_from(y).ok()),
            category: TorrentCategory::from_str_lossy(&r.get::<_, String>(3)?),
            size: r.get::<_, i64>(4)?.max(0) as u64,
            tracker: r.get(5)?,
            magnet_uri: r.get(6)?,
            added_at: r.get(7)?,
            is_verified: false,
        })
    })?;
    collect_rows(rows)
}

/// Purges stale unconfirmed quarantine records older than `max_age_days`.
pub fn purge_stale_pending(conn: &Connection, now_ts: i64, max_age_days: u32) -> P2pResult<usize> {
    let cutoff = now_ts.saturating_sub(i64::from(max_age_days) * 86_400);
    let deleted = conn.execute(
        "DELETE FROM pending_torrents WHERE first_seen_at < ?1",
        params![cutoff],
    )?;
    Ok(deleted)
}

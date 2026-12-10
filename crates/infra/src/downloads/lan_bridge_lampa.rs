use chrono::Utc;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::net::TcpStream;
use torrserver_core::LampaSyncRow;

use super::lan_bridge::LanBridgeState;
use super::lan_bridge_http::{query_param, write_simple_response, ParsedHttpRequest};
use super::lan_bridge_lampa_js::render_lampa_sync_js;

const MAX_LAMPA_KEYS: usize = 4000;
const ALLOWED_KINDS: [&str; 3] = ["file_view", "online_watched_last", "torrents_view"];

#[derive(Debug, Clone)]
struct StoredLampaEntry {
    rev: u64,
    payload_json: String,
    updated_at: i64,
}

/// In-memory Lampa timeline & progress store synchronized across TVs (`:8091/lampa/timeline`)
/// and persisted asynchronously to SQLite `lampa_timeline`.
/// Tracks a process `epoch` so TVs waking from standby after a PC restart automatically re-sync.
#[derive(Debug)]
pub struct LampaSyncStore {
    epoch: u64,
    rev: u64,
    entries: HashMap<(String, String), StoredLampaEntry>,
    dirty: HashMap<(String, String), (String, i64)>,
}

impl Default for LampaSyncStore {
    fn default() -> Self {
        Self {
            epoch: Utc::now().timestamp().max(1) as u64,
            rev: 0,
            entries: HashMap::new(),
            dirty: HashMap::new(),
        }
    }
}

impl LampaSyncStore {
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn seed_from_db(&mut self, rows: Vec<LampaSyncRow>) {
        for row in rows {
            if !is_allowed_kind(&row.kind) || row.key.trim().is_empty() {
                continue;
            }
            let k = (row.kind, row.key);
            if let Some(existing) = self.entries.get(&k) {
                if existing.updated_at >= row.updated_at {
                    continue;
                }
            }
            self.rev = self.rev.saturating_add(1);
            self.entries.insert(
                k,
                StoredLampaEntry {
                    rev: self.rev,
                    payload_json: row.payload_json,
                    updated_at: row.updated_at,
                },
            );
        }
        self.enforce_cap();
    }

    pub fn merge_kind_map(&mut self, kind: &str, map: &Map<String, Value>) -> usize {
        if !is_allowed_kind(kind) {
            return 0;
        }
        let now = Utc::now().timestamp();
        let mut changed = 0usize;
        for (raw_key, val) in map {
            let key = raw_key.trim();
            if key.is_empty() || key.len() > 256 || val.is_null() {
                continue;
            }
            let Ok(payload_json) = serde_json::to_string(val) else {
                continue;
            };
            if payload_json.len() > 16_384 {
                continue;
            }
            let map_key = (kind.to_string(), key.to_string());
            if let Some(prev) = self.entries.get(&map_key) {
                if prev.payload_json == payload_json {
                    continue;
                }
                if !should_accept_entry(kind, &prev.payload_json, val) {
                    continue;
                }
            }
            self.rev = self.rev.saturating_add(1);
            let rev = self.rev;
            self.entries.insert(
                map_key.clone(),
                StoredLampaEntry {
                    rev,
                    payload_json: payload_json.clone(),
                    updated_at: now,
                },
            );
            self.dirty.insert(map_key, (payload_json, now));
            changed += 1;
        }
        if changed > 0 {
            self.enforce_cap();
        }
        changed
    }

    pub fn snapshot_since(&self, since_rev: u64, client_epoch: u64) -> Value {
        let effective_since = if (client_epoch != 0 && client_epoch != self.epoch)
            || since_rev > self.rev
        {
            0
        } else {
            since_rev
        };
        let mut file_view = Map::new();
        let mut online_watched_last = Map::new();
        let mut torrents_view = Map::new();
        for ((kind, key), entry) in &self.entries {
            if entry.rev <= effective_since {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(&entry.payload_json) else {
                continue;
            };
            match kind.as_str() {
                "file_view" => {
                    file_view.insert(key.clone(), val);
                }
                "online_watched_last" => {
                    online_watched_last.insert(key.clone(), val);
                }
                "torrents_view" => {
                    torrents_view.insert(key.clone(), val);
                }
                _ => {}
            }
        }
        json!({
            "epoch": self.epoch,
            "rev": self.rev,
            "file_view": file_view,
            "online_watched_last": online_watched_last,
            "torrents_view": torrents_view
        })
    }

    pub fn take_dirty_rows(&mut self) -> Vec<LampaSyncRow> {
        if self.dirty.is_empty() {
            return Vec::new();
        }
        let drained = std::mem::take(&mut self.dirty);
        drained
            .into_iter()
            .map(|((kind, key), (payload_json, updated_at))| LampaSyncRow {
                kind,
                key,
                payload_json,
                updated_at,
            })
            .collect()
    }

    fn enforce_cap(&mut self) {
        if self.entries.len() <= MAX_LAMPA_KEYS {
            return;
        }
        let mut order: Vec<((String, String), u64)> = self
            .entries
            .iter()
            .map(|(k, v)| (k.clone(), v.rev))
            .collect();
        order.sort_by_key(|(_, rev)| *rev);
        let remove_n = self.entries.len().saturating_sub(MAX_LAMPA_KEYS);
        for (k, _) in order.into_iter().take(remove_n) {
            self.entries.remove(&k);
            self.dirty.remove(&k);
        }
    }
}

fn is_allowed_kind(kind: &str) -> bool {
    ALLOWED_KINDS.contains(&kind)
}

fn json_num_f64(val: &Value, field: &str) -> Option<f64> {
    let v = val.get(field)?;
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    v.as_str().and_then(|s| s.trim().parse::<f64>().ok())
}

fn json_num_u64(val: &Value, field: &str) -> Option<u64> {
    let v = val.get(field)?;
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    if let Some(f) = v.as_f64() {
        if f >= 0.0 {
            return Some(f as u64);
        }
    }
    v.as_str().and_then(|s| s.trim().parse::<u64>().ok())
}

/// Monotonic progress-preserving check: prevents a stale TV waking from standby
/// from overwriting a higher episode or further playback position from another TV.
fn should_accept_entry(kind: &str, prev_json: &str, next_val: &Value) -> bool {
    let Ok(prev_val) = serde_json::from_str::<Value>(prev_json) else {
        return true;
    };
    if !prev_val.is_object() || !next_val.is_object() {
        return true;
    }
    match kind {
        "file_view" => {
            let prev_pct = json_num_f64(&prev_val, "percent").unwrap_or(0.0);
            let next_pct = json_num_f64(next_val, "percent").unwrap_or(0.0);
            let prev_time = json_num_f64(&prev_val, "time").unwrap_or(0.0);
            let next_time = json_num_f64(next_val, "time").unwrap_or(0.0);
            if next_pct + 0.01 < prev_pct {
                return false;
            }
            if (next_pct - prev_pct).abs() <= 0.01 && next_time + 0.5 < prev_time {
                return false;
            }
            true
        }
        "online_watched_last" => {
            let prev_s = json_num_u64(&prev_val, "season").unwrap_or(0);
            let prev_e = json_num_u64(&prev_val, "episode").unwrap_or(0);
            let next_s = json_num_u64(next_val, "season").unwrap_or(0);
            let next_e = json_num_u64(next_val, "episode").unwrap_or(0);
            if (prev_s > 0 || prev_e > 0) && (next_s > 0 || next_e > 0) {
                return (next_s, next_e) >= (prev_s, prev_e);
            }
            true
        }
        _ => true,
    }
}

pub(super) async fn handle_lampa_request(
    stream: &mut TcpStream,
    snap: &LanBridgeState,
    lampa_store: &Mutex<LampaSyncStore>,
    req: &ParsedHttpRequest,
    path: &str,
    head_only: bool,
) -> bool {
    if matches!(req.method.as_str(), "GET" | "HEAD") && path.eq_ignore_ascii_case("/lampa-sync.js")
    {
        let js = render_lampa_sync_js(&snap.lan_ip, snap.port);
        write_simple_response(
            stream,
            "200 OK",
            "application/javascript; charset=utf-8",
            js.as_bytes(),
            head_only,
        )
        .await;
        return true;
    }

    if path.eq_ignore_ascii_case("/lampa/timeline") {
        if matches!(req.method.as_str(), "GET" | "HEAD") {
            let since = query_param(&req.query, "since")
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let epoch = query_param(&req.query, "epoch")
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let payload = lampa_store
                .lock()
                .map(|g| g.snapshot_since(since, epoch))
                .unwrap_or_else(|_| json!({ "epoch": 0, "rev": 0 }));
            let bytes = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
            write_simple_response(
                stream,
                "200 OK",
                "application/json; charset=utf-8",
                &bytes,
                head_only,
            )
            .await;
            return true;
        }
        if req.method == "POST" {
            let Ok(body) = serde_json::from_slice::<Value>(&req.body) else {
                write_simple_response(
                    stream,
                    "400 Bad Request",
                    "application/json; charset=utf-8",
                    br#"{"error":"invalid json"}"#,
                    false,
                )
                .await;
                return true;
            };
            let since = body.get("since").and_then(Value::as_u64).unwrap_or(0);
            let epoch = body.get("epoch").and_then(Value::as_u64).unwrap_or(0);
            let mut merged = 0usize;
            let resp_val = if let Ok(mut guard) = lampa_store.lock() {
                for kind in ALLOWED_KINDS {
                    if let Some(map) = body.get(kind).and_then(Value::as_object) {
                        merged += guard.merge_kind_map(kind, map);
                    }
                }
                let mut snap_val = guard.snapshot_since(since, epoch);
                if let Some(obj) = snap_val.as_object_mut() {
                    obj.insert("merged".to_string(), json!(merged));
                }
                snap_val
            } else {
                json!({ "epoch": 0, "rev": 0, "merged": 0 })
            };
            let bytes = serde_json::to_vec(&resp_val).unwrap_or_else(|_| b"{}".to_vec());
            write_simple_response(
                stream,
                "200 OK",
                "application/json; charset=utf-8",
                &bytes,
                false,
            )
            .await;
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_mismatch_and_stale_rev_reset_snapshot() {
        let mut store = LampaSyncStore::default();
        let mut map = Map::new();
        map.insert("ep5".into(), json!({"season": 1, "episode": 5}));
        assert_eq!(store.merge_kind_map("online_watched_last", &map), 1);

        let same_epoch = store.snapshot_since(store.rev, store.epoch());
        assert!(same_epoch["online_watched_last"].as_object().unwrap().is_empty());

        let old_epoch = store.snapshot_since(store.rev, store.epoch().wrapping_sub(99));
        assert_eq!(old_epoch["online_watched_last"]["ep5"]["episode"], 5);

        let future_rev = store.snapshot_since(9999, store.epoch());
        assert_eq!(future_rev["online_watched_last"]["ep5"]["episode"], 5);
    }

    #[test]
    fn monotonic_merge_blocks_downgrade() {
        let mut store = LampaSyncStore::default();
        let mut ep5 = Map::new();
        ep5.insert("show1".into(), json!({"season": 1, "episode": 5}));
        assert_eq!(store.merge_kind_map("online_watched_last", &ep5), 1);

        let mut ep4 = Map::new();
        ep4.insert("show1".into(), json!({"season": 1, "episode": 4}));
        assert_eq!(store.merge_kind_map("online_watched_last", &ep4), 0);

        let mut ep6 = Map::new();
        ep6.insert("show1".into(), json!({"season": 1, "episode": 6}));
        assert_eq!(store.merge_kind_map("online_watched_last", &ep6), 1);

        let mut fv80 = Map::new();
        fv80.insert("f1".into(), json!({"percent": 80, "time": 2400}));
        assert_eq!(store.merge_kind_map("file_view", &fv80), 1);

        let mut fv30 = Map::new();
        fv30.insert("f1".into(), json!({"percent": 30, "time": 900}));
        assert_eq!(store.merge_kind_map("file_view", &fv30), 0);
    }
}

use chrono::Utc;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::net::TcpStream;
use torrserver_core::LampaSyncRow;

use super::lan_bridge::LanBridgeState;
use super::lan_bridge_http::{query_param, write_simple_response, ParsedHttpRequest};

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
#[derive(Debug, Default)]
pub struct LampaSyncStore {
    rev: u64,
    entries: HashMap<(String, String), StoredLampaEntry>,
    dirty: HashMap<(String, String), (String, i64)>,
}

impl LampaSyncStore {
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

    pub fn snapshot_since(&self, since_rev: u64) -> Value {
        let mut file_view = Map::new();
        let mut online_watched_last = Map::new();
        let mut torrents_view = Map::new();
        for ((kind, key), entry) in &self.entries {
            if entry.rev <= since_rev {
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
            let payload = lampa_store
                .lock()
                .map(|g| g.snapshot_since(since))
                .unwrap_or_else(|_| json!({ "rev": 0 }));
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
            let mut merged = 0usize;
            let resp_val = if let Ok(mut guard) = lampa_store.lock() {
                for kind in ALLOWED_KINDS {
                    if let Some(map) = body.get(kind).and_then(Value::as_object) {
                        merged += guard.merge_kind_map(kind, map);
                    }
                }
                let mut snap_val = guard.snapshot_since(since);
                if let Some(obj) = snap_val.as_object_mut() {
                    obj.insert("merged".to_string(), json!(merged));
                }
                snap_val
            } else {
                json!({ "rev": 0, "merged": 0 })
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

/// Pure ES5 plugin for Lampa (Samsung Tizen Chromium 56+ & Android TV WebView safe).
fn render_lampa_sync_js(lan_ip: &str, port: u16) -> String {
    let fallback_base = format!("http://{}:{}", lan_ip, port);
    LAMPA_SYNC_JS_TEMPLATE.replace("__FALLBACK_BASE__", &fallback_base)
}

const LAMPA_SYNC_JS_TEMPLATE: &str = r#"(function () {
  'use strict';
  if (window.__tsuiLampaSyncLoaded) return;
  window.__tsuiLampaSyncLoaded = true;

  function detectBase() {
    try {
      var scripts = document.getElementsByTagName('script');
      for (var i = scripts.length - 1; i >= 0; i--) {
        var src = scripts[i].src || '';
        if (src.indexOf('lampa-sync.js') !== -1) {
          var m = src.match(/^(https?:\/\/[^\/]+)/i);
          if (m && m[1]) return m[1];
        }
      }
    } catch (e) {}
    return '__FALLBACK_BASE__';
  }

  var BASE = detectBase();
  var KEYS = ['file_view', 'online_watched_last', 'torrents_view'];
  var lastRev = 0;
  var lastSent = {};
  var applyingRemote = false;
  var pushTimer = null;
  var syncBusy = false;

  function readStore(key) {
    try {
      if (window.Lampa && Lampa.Storage) {
        var defVal = key === 'torrents_view' ? [] : {};
        return Lampa.Storage.get(key, defVal);
      }
      var raw = localStorage.getItem(key);
      return raw ? JSON.parse(raw) : (key === 'torrents_view' ? [] : {});
    } catch (e) {
      return key === 'torrents_view' ? [] : {};
    }
  }

  function writeStore(key, val) {
    try {
      if (window.Lampa && Lampa.Storage) {
        Lampa.Storage.set(key, val, true);
      } else {
        localStorage.setItem(key, JSON.stringify(val));
      }
    } catch (e) {}
  }

  function toMap(key, val) {
    var out = {};
    if (!val) return out;
    if (Object.prototype.toString.call(val) === '[object Array]') {
      for (var i = 0; i < val.length; i++) {
        var el = val[i];
        if (!el) continue;
        var k = (typeof el === 'object' && el.hash) ? String(el.hash) : String(el);
        if (k) out[k] = el;
      }
      return out;
    }
    if (typeof val === 'object') {
      for (var p in val) {
        if (Object.prototype.hasOwnProperty.call(val, p) && val[p] !== undefined && val[p] !== null) {
          out[p] = val[p];
        }
      }
    }
    return out;
  }

  function applyRemote(data) {
    if (!data || typeof data !== 'object') return;
    if (typeof data.rev === 'number' && data.rev > lastRev) {
      lastRev = data.rev;
    }
    applyingRemote = true;
    try {
      for (var i = 0; i < KEYS.length; i++) {
        var key = KEYS[i];
        var incoming = data[key];
        if (!incoming || typeof incoming !== 'object') continue;
        var hasProps = false;
        for (var check in incoming) {
          if (Object.prototype.hasOwnProperty.call(incoming, check)) { hasProps = true; break; }
        }
        if (!hasProps) continue;

        var curr = readStore(key);
        if (key === 'torrents_view' && Object.prototype.toString.call(curr) === '[object Array]') {
          var idxMap = toMap(key, curr);
          for (var tk in incoming) {
            if (Object.prototype.hasOwnProperty.call(incoming, tk)) idxMap[tk] = incoming[tk];
          }
          var mergedArr = [];
          for (var mk in idxMap) {
            if (Object.prototype.hasOwnProperty.call(idxMap, mk)) mergedArr.push(idxMap[mk]);
          }
          writeStore(key, mergedArr);
          lastSent[key] = toMap(key, mergedArr);
        } else {
          var obj = (curr && typeof curr === 'object') ? curr : {};
          for (var k in incoming) {
            if (Object.prototype.hasOwnProperty.call(incoming, k)) {
              obj[k] = incoming[k];
            }
          }
          writeStore(key, obj);
          lastSent[key] = toMap(key, obj);
        }
      }
    } catch (e) {}
    applyingRemote = false;
  }

  function collectDiffPayload() {
    var payload = { since: lastRev };
    var any = false;
    for (var i = 0; i < KEYS.length; i++) {
      var key = KEYS[i];
      var curMap = toMap(key, readStore(key));
      var prevMap = lastSent[key] || {};
      var diff = {};
      var keyChanged = false;
      for (var p in curMap) {
        if (!Object.prototype.hasOwnProperty.call(curMap, p)) continue;
        var curStr = JSON.stringify(curMap[p]);
        var prevStr = Object.prototype.hasOwnProperty.call(prevMap, p) ? JSON.stringify(prevMap[p]) : null;
        if (curStr !== prevStr) {
          diff[p] = curMap[p];
          keyChanged = true;
        }
      }
      if (keyChanged) {
        payload[key] = diff;
        lastSent[key] = curMap;
        any = true;
      }
    }
    return any ? payload : null;
  }

  function requestJson(method, url, bodyObj, cb) {
    try {
      var xhr = new XMLHttpRequest();
      xhr.open(method, url, true);
      xhr.timeout = 5000;
      if (bodyObj) xhr.setRequestHeader('Content-Type', 'application/json');
      xhr.onreadystatechange = function () {
        if (xhr.readyState !== 4) return;
        if (xhr.status >= 200 && xhr.status < 300) {
          try {
            cb(null, JSON.parse(xhr.responseText || '{}'));
          } catch (e) { cb(e); }
        } else {
          cb(new Error('HTTP ' + xhr.status));
        }
      };
      xhr.onerror = function () { cb(new Error('network')); };
      xhr.send(bodyObj ? JSON.stringify(bodyObj) : null);
    } catch (e) {
      cb(e);
    }
  }

  function pullThenPush() {
    if (syncBusy) return;
    syncBusy = true;
    var diff = collectDiffPayload();
    if (diff && lastRev > 0) {
      requestJson('POST', BASE + '/lampa/timeline', diff, function (err, data) {
        syncBusy = false;
        if (!err && data) applyRemote(data);
      });
    } else {
      requestJson('GET', BASE + '/lampa/timeline?since=' + encodeURIComponent(String(lastRev)), null, function (err, data) {
        syncBusy = false;
        if (!err && data) {
          applyRemote(data);
          var initialDiff = collectDiffPayload();
          if (initialDiff) {
            requestJson('POST', BASE + '/lampa/timeline', initialDiff, function (e2, d2) {
              if (!e2 && d2) applyRemote(d2);
            });
          }
        }
      });
    }
  }

  function schedulePush() {
    if (applyingRemote) return;
    if (pushTimer) clearTimeout(pushTimer);
    pushTimer = setTimeout(function () {
      pushTimer = null;
      pullThenPush();
    }, 800);
  }

  function attachListeners() {
    if (!window.Lampa || !Lampa.Storage) return false;
    try {
      if (Lampa.Storage.listener && Lampa.Storage.listener.follow) {
        Lampa.Storage.listener.follow('change', function (e) {
          if (e && (e.name === 'file_view' || e.name === 'online_watched_last' || e.name === 'torrents_view')) {
            schedulePush();
          }
        });
      }
      if (Lampa.Timeline && Lampa.Timeline.listener && Lampa.Timeline.listener.follow) {
        Lampa.Timeline.listener.follow('update', schedulePush);
      }
      if (Lampa.Player && Lampa.Player.listener && Lampa.Player.listener.follow) {
        Lampa.Player.listener.follow('destroy', schedulePush);
      }
    } catch (e) {}
    pullThenPush();
    setInterval(pullThenPush, 15000);
    document.addEventListener('visibilitychange', function () {
      if (!document.hidden) pullThenPush();
    });
    return true;
  }

  var bootTries = 0;
  var bootTimer = setInterval(function () {
    bootTries++;
    if (attachListeners() || bootTries > 40) {
      clearInterval(bootTimer);
    }
  }, 500);
})();
"#;

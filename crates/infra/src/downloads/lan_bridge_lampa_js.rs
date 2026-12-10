/// Pure ES5 plugin for Lampa (Samsung Tizen Chromium 56+ & Android TV WebView safe).
/// Syncs `file_view`, `online_watched_last`, and `torrents_view` across Smart TVs via
/// TorrServerUI LAN Bridge (`http://<LAN_IP>:8091/lampa/timeline`) with monotonic progress
/// merge, server-epoch reset after PC restarts, and live `Lampa.Timeline` cache refresh.
pub(super) fn render_lampa_sync_js(lan_ip: &str, port: u16) -> String {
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
  var lastEpoch = 0;
  var lastSent = {};
  var applyingRemote = false;
  var pushTimer = null;
  var syncBusy = false;

  function toNum(v) {
    if (typeof v === 'number' && !isNaN(v)) return v;
    if (typeof v === 'string') {
      var n = parseFloat(v);
      if (!isNaN(n)) return n;
    }
    return 0;
  }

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
        // Use noevent=false so Lampa UI refreshes live without requiring TV restart;
        // echo loops are suppressed by `applyingRemote = true`.
        Lampa.Storage.set(key, val, false);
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

  function shouldTakeIncoming(key, prevVal, nextVal) {
    if (!prevVal || typeof prevVal !== 'object' || !nextVal || typeof nextVal !== 'object') {
      return true;
    }
    if (key === 'file_view') {
      var pp = toNum(prevVal.percent);
      var np = toNum(nextVal.percent);
      if (np + 0.01 < pp) return false;
      if (Math.abs(np - pp) <= 0.01 && toNum(nextVal.time) + 0.5 < toNum(prevVal.time)) {
        return false;
      }
      return true;
    }
    if (key === 'online_watched_last') {
      var ps = Math.floor(toNum(prevVal.season));
      var pe = Math.floor(toNum(prevVal.episode));
      var ns = Math.floor(toNum(nextVal.season));
      var ne = Math.floor(toNum(nextVal.episode));
      if ((ps > 0 || pe > 0) && (ns > 0 || ne > 0)) {
        if (ns < ps || (ns === ps && ne < pe)) return false;
      }
      return true;
    }
    return true;
  }

  function refreshTimelineCache(entry, keyHash) {
    try {
      if (!window.Lampa || !Lampa.Timeline || !entry || typeof entry !== 'object') return;
      if (typeof Lampa.Timeline.update === 'function') {
        var payload = {
          hash: entry.hash || keyHash,
          time: toNum(entry.time),
          duration: toNum(entry.duration),
          percent: toNum(entry.percent)
        };
        Lampa.Timeline.update(payload);
      }
    } catch (e) {}
  }

  function applyRemote(data) {
    if (!data || typeof data !== 'object') return;
    if (typeof data.epoch === 'number' && data.epoch > 0) {
      if (lastEpoch !== 0 && data.epoch !== lastEpoch) {
        lastRev = 0;
      }
      lastEpoch = data.epoch;
    }
    if (typeof data.rev === 'number') {
      if (data.rev > lastRev || lastRev === 0) {
        lastRev = data.rev;
      }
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
          var arrChanged = false;
          for (var tk in incoming) {
            if (!Object.prototype.hasOwnProperty.call(incoming, tk)) continue;
            if (!Object.prototype.hasOwnProperty.call(idxMap, tk) ||
                JSON.stringify(idxMap[tk]) !== JSON.stringify(incoming[tk])) {
              idxMap[tk] = incoming[tk];
              arrChanged = true;
            }
          }
          var mergedArr = [];
          for (var mk in idxMap) {
            if (Object.prototype.hasOwnProperty.call(idxMap, mk)) mergedArr.push(idxMap[mk]);
          }
          if (arrChanged) writeStore(key, mergedArr);
          lastSent[key] = toMap(key, mergedArr);
        } else {
          var obj = (curr && typeof curr === 'object') ? curr : {};
          var objChanged = false;
          var updatedTimeline = [];
          for (var k in incoming) {
            if (!Object.prototype.hasOwnProperty.call(incoming, k)) continue;
            if (!shouldTakeIncoming(key, obj[k], incoming[k])) continue;
            if (JSON.stringify(obj[k]) !== JSON.stringify(incoming[k])) {
              obj[k] = incoming[k];
              objChanged = true;
              if (key === 'file_view') updatedTimeline.push({ k: k, v: incoming[k] });
            }
          }
          if (objChanged) {
            writeStore(key, obj);
            for (var u = 0; u < updatedTimeline.length; u++) {
              refreshTimelineCache(updatedTimeline[u].v, updatedTimeline[u].k);
            }
          }
          lastSent[key] = toMap(key, obj);
        }
      }
    } catch (e) {}
    applyingRemote = false;
  }

  function collectDiffPayload() {
    var payload = { since: lastRev, epoch: lastEpoch };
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
      xhr.ontimeout = function () { cb(new Error('timeout')); };
      xhr.send(bodyObj ? JSON.stringify(bodyObj) : null);
    } catch (e) {
      cb(e);
    }
  }

  function pullFirst(forceFull) {
    if (syncBusy) return;
    syncBusy = true;
    var reqSince = forceFull ? 0 : lastRev;
    var url = BASE + '/lampa/timeline?since=' + encodeURIComponent(String(reqSince)) +
              '&epoch=' + encodeURIComponent(String(lastEpoch));
    requestJson('GET', url, null, function (err, data) {
      if (!err && data) {
        applyRemote(data);
        var diff = collectDiffPayload();
        if (diff) {
          requestJson('POST', BASE + '/lampa/timeline', diff, function (e2, d2) {
            syncBusy = false;
            if (!e2 && d2) applyRemote(d2);
          });
          return;
        }
      }
      syncBusy = false;
    });
  }

  function pushOrPull() {
    if (syncBusy) return;
    if (lastEpoch === 0 || lastRev === 0) {
      pullFirst(false);
      return;
    }
    var diff = collectDiffPayload();
    if (diff) {
      syncBusy = true;
      requestJson('POST', BASE + '/lampa/timeline', diff, function (err, data) {
        syncBusy = false;
        if (!err && data) applyRemote(data);
      });
    } else {
      pullFirst(false);
    }
  }

  function schedulePush() {
    if (applyingRemote) return;
    if (pushTimer) clearTimeout(pushTimer);
    pushTimer = setTimeout(function () {
      pushTimer = null;
      pushOrPull();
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
    pullFirst(true);
    setInterval(pushOrPull, 12000);
    document.addEventListener('visibilitychange', function () {
      if (!document.hidden) pullFirst(false);
    });
    window.addEventListener('focus', function () {
      pullFirst(false);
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

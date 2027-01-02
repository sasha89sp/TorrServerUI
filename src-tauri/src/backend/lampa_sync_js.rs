//! Upgraded `lampa-sync.js` generator with two-way sync (`GET` + `POST /api/playback-position`),
//! automatic resume seek (including cross-release canonical fallback), `sendBeacon`/`keepalive`
//! flush on `ended`/`seeked`/`visibilitychange`/`pagehide`, and LWW timestamping (`pos_updated_at`).

pub fn build_lampa_sync_js(meta_json: &serde_json::Value) -> String {
    format!(
        r#"(function(){{
  var cfg = {meta_json};
  window.ASRX_LAN_BRIDGE = cfg;
  var PLUGIN_VER = '1.7.20';
  console.log('AsrX LAN Bridge ready v' + PLUGIN_VER + ':', cfg);
  function extractHash(u) {{
    if (!u || typeof u !== 'string') return '';
    var m = u.match(/[?&]link=([a-fA-F0-9]{{40}})/i) || u.match(/\/play\/([a-fA-F0-9]{{40}})/i) || u.match(/\b([a-fA-F0-9]{{40}})\b/);
    return m ? m[1].toLowerCase() : '';
  }}
  function extractIdx(u) {{
    if (!u || typeof u !== 'string') return 0;
    var m = u.match(/[?&]index=(\d+)/i);
    return m ? parseInt(m[1], 10) || 0 : 0;
  }}
  function looksLikeSeries(d, rawEp, plLen, fileName) {{
    if (plLen > 1 || rawEp > 1) return true;
    var fn = (fileName || '') + ' ' + ((d && d.title) || '');
    if (/\bs\d{{1,2}}[\s._-]*e\d{{1,3}}\b/i.test(fn)) return true;
    if (/\b\d{{1,2}}x\d{{1,3}}\b/i.test(fn)) return true;
    if (/(серия|выпуск|\bep\.?\s*\d+|\bepisode\s*\d+)/i.test(fn)) return true;
    if (d && d.card && (d.card.first_air_date || d.card.number_of_seasons > 0 || d.card.original_name)) return true;
    return false;
  }}
  function pad2(n) {{
    n = Math.max(0, Math.floor(n || 0));
    return (n < 10 ? '0' : '') + n;
  }}
  function buildCanonicalKey(d, isMovie, epIdx, fileName) {{
    var card = (d && d.card) || {{}};
    var kp = card.kinopoisk_id || card.kp_id || 0;
    var imdb = card.imdb_id || '';
    var prefix = '';
    if (kp && parseInt(kp, 10) > 0) prefix = 'kp:' + parseInt(kp, 10);
    else if (typeof imdb === 'string' && /^tt\d+$/i.test(imdb.trim())) prefix = 'tt:' + imdb.trim().toLowerCase();
    if (!prefix) return '';
    if (isMovie) return prefix + ':0';
    var fn = (fileName || '') + ' ' + ((d && d.title) || '');
    var se = fn.match(/\bs(\d{{1,2}})[\s._-]*e(\d{{1,3}})\b/i) || fn.match(/\b(\d{{1,2}})x(\d{{1,3}})\b/i);
    if (se) return prefix + ':s' + pad2(parseInt(se[1], 10)) + 'e' + pad2(parseInt(se[2], 10));
    return prefix + ':e' + pad2(epIdx > 0 ? epIdx : 1);
  }}
  function fmtSec(s) {{
    s = Math.max(0, Math.floor(s || 0));
    var h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
    var mm = (m < 10 ? '0' : '') + m, rr = (r < 10 ? '0' : '') + r;
    return h > 0 ? (h + ':' + mm + ':' + rr) : (mm + ':' + rr);
  }}
  function notify(txt) {{
    try {{
      if (window.Lampa && Lampa.Noty && Lampa.Noty.show) Lampa.Noty.show(txt);
    }} catch (e) {{}}
  }}
  function trySeek(sec, triesLeft, fromDev, fromCanon) {{
    if (triesLeft <= 0) return;
    var suffix = fromDev ? ' (' + fromDev + ')' : (fromCanon ? ' (другой релиз)' : '');
    try {{
      if (window.Lampa && Lampa.PlayerVideo && typeof Lampa.PlayerVideo.to === 'function') {{
        var vid = document.querySelector('video');
        if (!vid || (vid.readyState || 0) >= 1) {{
          Lampa.PlayerVideo.to(sec);
          notify('AsrX: продолжено с ' + fmtSec(sec) + suffix);
          return;
        }}
      }}
      var el = document.querySelector('video');
      if (el && (el.readyState || 0) >= 1 && isFinite(el.duration) && el.duration > sec + 5) {{
        el.currentTime = sec;
        notify('AsrX: продолжено с ' + fmtSec(sec) + suffix);
        return;
      }}
    }} catch (e) {{}}
    setTimeout(function(){{ trySeek(sec, triesLeft - 1, fromDev, fromCanon); }}, 800);
  }}
  var lastSent = 0;
  var resumeDone = false;
  var active = {{ hash: '', title: '', ep: 0, epLabel: '', fileName: '', pos: 0, dur: 0, isMovie: false, rawEp: 0, plLen: 0, canon: '' }};
  function syncDomVideoTime() {{
    try {{
      var el = document.querySelector('video');
      if (el && typeof el.currentTime === 'number' && isFinite(el.currentTime) && el.currentTime > 0) {{
        active.pos = el.currentTime;
      }}
      if (el && typeof el.duration === 'number' && isFinite(el.duration) && el.duration > 0) {{
        active.dur = el.duration;
      }}
    }} catch (e) {{}}
  }}
  function send(force, evName, useBeacon) {{
    if (!active.hash) return;
    if (evName !== 'start') syncDomVideoTime();
    var posInt = Math.floor(active.pos || 0);
    var durInt = Math.floor(active.dur || 0);
    if (evName === 'ended' && durInt >= 30 && posInt < durInt - 5) posInt = durInt;
    if (evName !== 'start' && posInt < 1 && evName !== 'ended') return;
    var now = Date.now();
    if (!force && now - lastSent < 10000) return;
    lastSent = now;
    var payload = JSON.stringify({{
      infohash: active.hash,
      title: active.title,
      position_secs: posInt,
      duration_secs: durInt,
      episode_idx: active.isMovie ? 0 : (active.ep || 0),
      episode_label: active.isMovie ? '' : (active.epLabel || ''),
      file_name: active.fileName || '',
      total_episodes: active.plLen > 1 ? active.plLen : 0,
      is_movie: !!active.isMovie,
      source: 'lampa',
      is_exact: true,
      pos_updated_at: now,
      canonical_key: active.canon || '',
      plugin_ver: PLUGIN_VER,
      diag_event: evName || 'timeupdate',
      diag_raw_ep: active.rawEp || 0,
      diag_pl_len: active.plLen || 0
    }});
    var url = cfg.base + '/api/playback-position';
    try {{
      if (useBeacon && navigator && typeof navigator.sendBeacon === 'function') {{
        var blob = new Blob([payload], {{ type: 'application/json' }});
        if (navigator.sendBeacon(url, blob)) return;
      }}
      fetch(url, {{
        method: 'POST',
        headers: {{ 'Content-Type': 'application/json' }},
        keepalive: !!useBeacon,
        body: payload
      }}).catch(function(){{}});
    }} catch (e) {{}}
  }}
  function pullAndResume(hash, fileIdx, isMovie, canonKey) {{
    if (!hash) return;
    try {{
      var q = cfg.base + '/api/playback-position?infohash=' + encodeURIComponent(hash)
        + '&file_index=' + encodeURIComponent(isMovie ? 0 : (fileIdx || 0));
      if (canonKey) q += '&canonical_key=' + encodeURIComponent(canonKey);
      fetch(q, {{ method: 'GET' }}).then(function(r){{ return r.ok ? r.json() : null; }}).then(function(data){{
        if (!data || !data.ok || !data.auto_resume || resumeDone) return;
        if (active.hash !== hash) return;
        var pos = 0, dur = 0, dev = '', fromCanon = false;
        if (data.matched_episode && data.matched_episode.position_secs >= 15) {{
          pos = data.matched_episode.position_secs;
          dur = data.matched_episode.duration_secs || 0;
          dev = data.matched_episode.last_device || '';
        }} else if (data.latest && data.latest.position_secs >= 15) {{
          var sameScope = isMovie || (data.latest.episode_idx === (fileIdx || 0));
          if (sameScope) {{
            pos = data.latest.position_secs;
            dur = data.latest.duration_secs || 0;
            dev = data.latest.last_device || '';
          }}
        }}
        if (pos < 15 && data.canonical_fallback && data.canonical_fallback.position_secs >= 15) {{
          pos = data.canonical_fallback.position_secs;
          dur = data.canonical_fallback.duration_secs || 0;
          dev = data.canonical_fallback.last_device || '';
          fromCanon = true;
        }}
        if (pos >= 15 && (dur === 0 || pos < dur * 0.95) && (active.pos || 0) < 10) {{
          resumeDone = true;
          trySeek(pos, 10, dev, fromCanon);
        }}
      }}).catch(function(){{}});
    }} catch (e) {{}}
  }}
  function bindPageLifecycle() {{
    try {{
      document.addEventListener('visibilitychange', function() {{
        if (document.visibilityState === 'hidden' && active.hash) {{
          send(true, 'visibilitychange', true);
        }}
      }});
      window.addEventListener('pagehide', function() {{
        if (active.hash) send(true, 'pagehide', true);
      }});
    }} catch (e) {{}}
  }}
  function hook() {{
    if (!window.Lampa || !Lampa.Player || !Lampa.Player.listener) return false;
    Lampa.Player.listener.follow('start', function(d) {{
      var url = (d && d.url) || '';
      active.hash = extractHash(url);
      var rawEp = extractIdx(url);
      var plLen = (d && d.playlist && d.playlist.length) || 0;
      var fileName = (d && d.playlist_item && (d.playlist_item.title || d.playlist_item.name)) || '';
      var isSeries = looksLikeSeries(d, rawEp, plLen, fileName);
      active.rawEp = rawEp;
      active.plLen = plLen;
      active.isMovie = !isSeries;
      active.ep = isSeries ? (rawEp > 0 ? rawEp : 1) : 0;
      active.title = (d && (d.title || (d.card && d.card.title))) || '';
      active.epLabel = isSeries ? fileName : '';
      active.fileName = fileName;
      active.canon = buildCanonicalKey(d, active.isMovie, active.ep, fileName);
      active.pos = 0;
      active.dur = 0;
      resumeDone = false;
      pullAndResume(active.hash, active.ep, active.isMovie, active.canon);
      send(true, 'start', false);
    }});
    Lampa.Player.listener.follow('timeupdate', function(d) {{
      if (d && typeof d.current === 'number') active.pos = d.current;
      if (d && typeof d.duration === 'number') active.dur = d.duration;
      send(false, 'timeupdate', false);
    }});
    Lampa.Player.listener.follow('pause', function() {{
      send(true, 'pause', false);
    }});
    Lampa.Player.listener.follow('seeked', function() {{
      send(true, 'seeked', false);
    }});
    Lampa.Player.listener.follow('ended', function() {{
      send(true, 'ended', false);
    }});
    Lampa.Player.listener.follow('destroy', function() {{
      send(true, 'destroy', true);
      active.hash = '';
      active.canon = '';
      resumeDone = false;
    }});
    return true;
  }}
  bindPageLifecycle();
  if (!hook()) {{
    var tries = 0;
    var t = setInterval(function(){{ tries++; if (hook() || tries > 40) clearInterval(t); }}, 500);
  }}
}})();
"#
    )
}

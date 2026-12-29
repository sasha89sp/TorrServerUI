//! Upgraded `lampa-sync.js` generator with two-way sync (`GET` + `POST /api/playback-position`),
//! automatic resume seek, safe series detection, and protection against zero-position overwrites.

pub fn build_lampa_sync_js(meta_json: &serde_json::Value) -> String {
    format!(
        r#"(function(){{
  var cfg = {meta_json};
  window.ASRX_LAN_BRIDGE = cfg;
  var PLUGIN_VER = '1.6.32';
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
  function trySeek(sec, triesLeft, fromDev) {{
    if (triesLeft <= 0) return;
    try {{
      if (window.Lampa && Lampa.PlayerVideo && typeof Lampa.PlayerVideo.to === 'function') {{
        var vid = document.querySelector('video');
        if (!vid || (vid.readyState || 0) >= 1) {{
          Lampa.PlayerVideo.to(sec);
          notify('AsrX: продолжено с ' + fmtSec(sec) + (fromDev ? ' (' + fromDev + ')' : ''));
          return;
        }}
      }}
      var el = document.querySelector('video');
      if (el && (el.readyState || 0) >= 1 && isFinite(el.duration) && el.duration > sec + 5) {{
        el.currentTime = sec;
        notify('AsrX: продолжено с ' + fmtSec(sec) + (fromDev ? ' (' + fromDev + ')' : ''));
        return;
      }}
    }} catch (e) {{}}
    setTimeout(function(){{ trySeek(sec, triesLeft - 1, fromDev); }}, 800);
  }}
  var lastSent = 0;
  var resumeDone = false;
  var active = {{ hash: '', title: '', ep: 0, epLabel: '', fileName: '', pos: 0, dur: 0, isMovie: false, rawEp: 0, plLen: 0 }};
  function send(force, evName) {{
    if (!active.hash) return;
    var now = Date.now();
    if (!force && now - lastSent < 10000) return;
    if (evName === 'start' && (active.pos || 0) < 5) {{
      // Send lightweight metadata only; backend preserves saved seconds for the same episode.
    }}
    lastSent = now;
    try {{
      fetch(cfg.base + '/api/playback-position', {{
        method: 'POST',
        headers: {{ 'Content-Type': 'application/json' }},
        body: JSON.stringify({{
          infohash: active.hash,
          title: active.title,
          position_secs: Math.floor(active.pos || 0),
          duration_secs: Math.floor(active.dur || 0),
          episode_idx: active.isMovie ? 0 : (active.ep || 0),
          episode_label: active.isMovie ? '' : (active.epLabel || ''),
          file_name: active.fileName || '',
          total_episodes: active.plLen > 1 ? active.plLen : 0,
          is_movie: !!active.isMovie,
          source: 'lampa',
          plugin_ver: PLUGIN_VER,
          diag_event: evName || 'timeupdate',
          diag_raw_ep: active.rawEp || 0,
          diag_pl_len: active.plLen || 0
        }})
      }}).catch(function(){{}});
    }} catch (e) {{}}
  }}
  function pullAndResume(hash, fileIdx, isMovie) {{
    if (!hash) return;
    try {{
      var q = cfg.base + '/api/playback-position?infohash=' + encodeURIComponent(hash) + '&file_index=' + encodeURIComponent(isMovie ? 0 : (fileIdx || 0));
      fetch(q, {{ method: 'GET' }}).then(function(r){{ return r.ok ? r.json() : null; }}).then(function(data){{
        if (!data || !data.ok || !data.auto_resume || resumeDone) return;
        if (active.hash !== hash) return;
        var pos = 0, dur = 0, dev = '';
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
        if (pos >= 15 && (dur === 0 || pos < dur * 0.95) && (active.pos || 0) < 10) {{
          resumeDone = true;
          trySeek(pos, 10, dev);
        }}
      }}).catch(function(){{}});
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
      active.pos = 0;
      active.dur = 0;
      resumeDone = false;
      pullAndResume(active.hash, active.ep, active.isMovie);
      send(true, 'start');
    }});
    Lampa.Player.listener.follow('timeupdate', function(d) {{
      if (d && typeof d.current === 'number') active.pos = d.current;
      if (d && typeof d.duration === 'number') active.dur = d.duration;
      send(false, 'timeupdate');
    }});
    Lampa.Player.listener.follow('pause', function() {{
      send(true, 'pause');
    }});
    Lampa.Player.listener.follow('destroy', function() {{
      send(true, 'destroy');
      active.hash = '';
      resumeDone = false;
    }});
    return true;
  }}
  if (!hook()) {{
    var tries = 0;
    var t = setInterval(function(){{ tries++; if (hook() || tries > 40) clearInterval(t); }}, 500);
  }}
}})();
"#
    )
}

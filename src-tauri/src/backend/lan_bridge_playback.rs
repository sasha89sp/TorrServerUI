//! Lampa & MSX playback position/episode sync endpoints for Smart LAN Bridge (`:8091`).

use std::path::Path;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use crate::backend::db_media_pos::{
    save_position_and_history_from_userdata, SaveMediaPositionInput,
};
use crate::backend::lan_bridge_http::ParsedHttpRequest;

pub async fn write_cors_json(
    stream: &mut TcpStream,
    status: &str,
    body: &[u8],
    head_only: bool,
) -> Result<(), String> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: POST, GET, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await.map_err(|e| e.to_string())?;
    if !head_only && !body.is_empty() {
        stream.write_all(body).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn build_lampa_sync_js(meta_json: &serde_json::Value) -> String {
    format!(
        r#"(function(){{
  var cfg = {meta_json};
  window.ASRX_LAN_BRIDGE = cfg;
  console.log('AsrX LAN Bridge ready:', cfg);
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
  var lastSent = 0;
  var active = {{ hash: '', title: '', ep: 0, epLabel: '', pos: 0, dur: 0 }};
  function send(force) {{
    if (!active.hash) return;
    var now = Date.now();
    if (!force && now - lastSent < 10000) return;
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
          episode_idx: active.ep || 0,
          episode_label: active.epLabel || '',
          source: 'lampa'
        }})
      }}).catch(function(){{}});
    }} catch (e) {{}}
  }}
  function hook() {{
    if (!window.Lampa || !Lampa.Player || !Lampa.Player.listener) return false;
    Lampa.Player.listener.follow('start', function(d) {{
      var url = (d && d.url) || '';
      active.hash = extractHash(url);
      active.ep = extractIdx(url);
      active.title = (d && (d.title || (d.card && d.card.title))) || '';
      active.epLabel = (d && d.playlist_item && d.playlist_item.title) || '';
      active.pos = 0;
      active.dur = 0;
      send(true);
    }});
    Lampa.Player.listener.follow('timeupdate', function(d) {{
      if (d && typeof d.current === 'number') active.pos = d.current;
      if (d && typeof d.duration === 'number') active.dur = d.duration;
      send(false);
    }});
    Lampa.Player.listener.follow('destroy', function() {{
      send(true);
      active.hash = '';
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

pub async fn handle_playback_position_route(
    stream: &mut TcpStream,
    userdata_dir: &Path,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Result<bool, String> {
    if req.path != "/api/playback-position" {
        return Ok(false);
    }
    if req.method == "OPTIONS" {
        write_cors_json(stream, "204 No Content", b"", true).await?;
        return Ok(true);
    }
    if req.method != "POST" {
        write_cors_json(stream, "405 Method Not Allowed", br#"{"ok":false}"#, head_only).await?;
        return Ok(true);
    }
    let smart = crate::backend::smart_prefs::load_smart_prefs(userdata_dir);
    if !smart.publish_tv_sync {
        write_cors_json(
            stream,
            "403 Forbidden",
            br#"{"ok":false,"error":"tv_sync_disabled"}"#,
            head_only,
        )
        .await?;
        return Ok(true);
    }
    let parsed: Result<SaveMediaPositionInput, _> = serde_json::from_slice(&req.body);
    let Ok(input) = parsed else {
        write_cors_json(stream, "400 Bad Request", br#"{"ok":false,"error":"invalid_json"}"#, head_only).await?;
        return Ok(true);
    };
    match save_position_and_history_from_userdata(userdata_dir, &input, true) {
        Ok(res) => {
            let body = serde_json::json!({ "ok": true, "result": res }).to_string();
            write_cors_json(stream, "200 OK", body.as_bytes(), head_only).await?;
        }
        Err(err) => {
            let body = serde_json::json!({ "ok": false, "error": err }).to_string();
            write_cors_json(stream, "500 Internal Server Error", body.as_bytes(), head_only).await?;
        }
    }
    Ok(true)
}

pub fn record_stream_hit_from_query(userdata_dir: &Path, path: &str, query: &str) {
    let mut hash = String::new();
    let mut ep_idx: i64 = 0;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "link" && v.len() >= 32 {
                hash = v.to_ascii_lowercase();
            } else if k == "index" {
                ep_idx = v.parse::<i64>().unwrap_or(0);
            }
        }
    }
    if hash.is_empty() {
        if let Some(rest) = path.strip_prefix("/play/") {
            let seg = rest.split('/').next().unwrap_or("");
            if seg.len() >= 32 && seg.chars().all(|c| c.is_ascii_hexdigit()) {
                hash = seg.to_ascii_lowercase();
            }
        }
    }
    if hash.is_empty() {
        return;
    }
    // Throttle DB writes during video HTTP Range bursts (at most once per 30 s per infohash).
    static LAST_HIT: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>> =
        std::sync::OnceLock::new();
    let map = LAST_HIT.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut g) = map.lock() {
        if let Some(ts) = g.get(&hash) {
            if ts.elapsed().as_secs() < 30 {
                return;
            }
        }
        if g.len() > 256 {
            g.retain(|_, ts| ts.elapsed().as_secs() < 60);
        }
        g.insert(hash.clone(), std::time::Instant::now());
    }
    let input = SaveMediaPositionInput {
        infohash: hash,
        title: String::new(),
        position_secs: 0,
        duration_secs: 0,
        episode_idx: ep_idx,
        episode_label: String::new(),
        source: "lampa".to_string(),
    };
    let ud = userdata_dir.to_path_buf();
    std::thread::spawn(move || {
        let _ = save_position_and_history_from_userdata(&ud, &input, true);
    });
}

//! Built-in browser (`asrx-browser`) Shadow DOM navigation toolbar & LAN Bridge bookmark API.
//! Provides Back/Forward/Reload, editable URL bar, SQLite bookmarks dropdown,
//! LibreGet capture button, and honest network route badge (`Прямое` / `VPN` / `Tor`).

use std::path::Path;

use serde::Deserialize;
use tokio::net::TcpStream;

use crate::backend::db_media_pos::BrowserBookmark;
use crate::backend::lan_bridge_http::ParsedHttpRequest;
use crate::backend::lan_bridge_playback::write_cors_json;
use crate::commands_playback::detect_browser_network_status;

#[derive(Debug, Deserialize)]
struct BookmarkBody {
    url: String,
    #[serde(default)]
    title: String,
}

fn open_db(userdata_dir: &Path) -> Result<rusqlite::Connection, String> {
    let conn = rusqlite::Connection::open(userdata_dir.join("app_data.db"))
        .map_err(|e| format!("open db failed: {e}"))?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 5000;");
    crate::backend::db_media_pos::ensure_browser_bookmarks_table(&conn)?;
    Ok(conn)
}

fn list_bookmarks_raw(userdata_dir: &Path) -> Vec<BrowserBookmark> {
    let Ok(conn) = open_db(userdata_dir) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT id, url, title, created_at FROM asrx_browser_bookmarks ORDER BY created_at DESC LIMIT 200",
    ) else {
        return Vec::new();
    };
    stmt.query_map([], |r| {
        Ok(BrowserBookmark {
            id: r.get(0)?,
            url: r.get(1)?,
            title: r.get(2)?,
            created_at: r.get(3)?,
        })
    })
    .map(|it| it.flatten().collect())
    .unwrap_or_default()
}

pub async fn handle_browser_api_route(
    stream: &mut TcpStream,
    userdata_dir: &Path,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Result<bool, String> {
    if !req.path.starts_with("/api/browser/") {
        return Ok(false);
    }
    if req.method == "OPTIONS" {
        write_cors_json(stream, "204 No Content", b"", true).await?;
        return Ok(true);
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/browser/status") => {
            let net = detect_browser_network_status(userdata_dir);
            let bookmarks = list_bookmarks_raw(userdata_dir);
            let body = serde_json::json!({ "ok": true, "network": net, "bookmarks": bookmarks }).to_string();
            write_cors_json(stream, "200 OK", body.as_bytes(), head_only).await?;
            Ok(true)
        }
        ("POST", "/api/browser/bookmark") => {
            let Ok(b) = serde_json::from_slice::<BookmarkBody>(&req.body) else {
                write_cors_json(stream, "400 Bad Request", br#"{"ok":false}"#, head_only).await?;
                return Ok(true);
            };
            let u = b.url.trim();
            if !u.starts_with("http://") && !u.starts_with("https://") {
                write_cors_json(stream, "400 Bad Request", br#"{"ok":false,"error":"invalid_url"}"#, head_only).await?;
                return Ok(true);
            }
            let title = if b.title.trim().is_empty() { u } else { b.title.trim() };
            if let Ok(conn) = open_db(userdata_dir) {
                let now = chrono::Utc::now().timestamp();
                let _ = conn.execute(
                    "INSERT INTO asrx_browser_bookmarks(url, title, created_at) VALUES(?1, ?2, ?3)
                     ON CONFLICT(url) DO UPDATE SET title = excluded.title, created_at = excluded.created_at",
                    rusqlite::params![u, title, now],
                );
            }
            let body = serde_json::json!({ "ok": true, "bookmarks": list_bookmarks_raw(userdata_dir) }).to_string();
            write_cors_json(stream, "200 OK", body.as_bytes(), head_only).await?;
            Ok(true)
        }
        ("POST", "/api/browser/bookmark-delete") => {
            if let Ok(b) = serde_json::from_slice::<BookmarkBody>(&req.body) {
                if let Ok(conn) = open_db(userdata_dir) {
                    let _ = conn.execute(
                        "DELETE FROM asrx_browser_bookmarks WHERE url = ?1",
                        rusqlite::params![b.url.trim()],
                    );
                }
            }
            let body = serde_json::json!({ "ok": true, "bookmarks": list_bookmarks_raw(userdata_dir) }).to_string();
            write_cors_json(stream, "200 OK", body.as_bytes(), head_only).await?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

pub fn build_browser_toolbar_script(
    libreget_port: u16,
    initial_net_mode: &str,
    initial_net_label: &str,
) -> String {
    let net_mode = initial_net_mode.replace('"', "");
    let net_label = initial_net_label.replace('"', "");
    format!(
        r#"(function(){{
  if (window.top !== window.self) return;
  const LG_API = 'http://127.0.0.1:{libreget_port}';
  const BR_API = 'http://127.0.0.1:8091';
  const BAR_ID = 'asrx-browser-toolbar-host';
  function mountBar() {{
    if (!document.body || document.getElementById(BAR_ID)) return;
    if (!document.body.dataset.asrxPadTop) {{
      document.body.dataset.asrxPadTop = document.body.style.paddingTop || '0px';
      document.body.style.paddingTop = '40px';
    }}
    const host = document.createElement('div');
    host.id = BAR_ID;
    host.style.cssText = 'position:fixed;top:0;left:0;right:0;z-index:2147483647;pointer-events:none;font-family:system-ui,-apple-system,sans-serif;';
    const shadow = host.attachShadow({{ mode: 'open' }});
    const style = document.createElement('style');
    style.textContent = `
      .bar {{ pointer-events:auto; display:flex; align-items:center; gap:6px; padding:5px 8px;
        background:rgba(12,15,22,0.95); border-bottom:1px solid rgba(255,255,255,0.14);
        backdrop-filter:blur(8px); color:#e5e7eb; font-size:12px; box-sizing:border-box; }}
      .bar.mini {{ width:auto; right:auto; margin:6px; border-radius:8px; border:1px solid rgba(255,255,255,0.16); }}
      button {{ border:1px solid rgba(255,255,255,0.12); background:rgba(255,255,255,0.06); color:#e5e7eb;
        border-radius:6px; padding:3px 7px; cursor:pointer; font:inherit; line-height:1.2; white-space:nowrap; }}
      button:hover {{ background:rgba(255,255,255,0.14); }}
      .addr {{ flex:1; min-width:120px; border:1px solid rgba(255,255,255,0.16); background:rgba(0,0,0,0.45);
        color:#f8fafc; border-radius:6px; padding:4px 8px; font:inherit; outline:none; }}
      .addr:focus {{ border-color:#22d3ee; }}
      .net {{ padding:2px 7px; border-radius:999px; font-weight:600; font-size:11px; white-space:nowrap;
        border:1px solid rgba(255,255,255,0.14); background:rgba(148,163,184,0.16); color:#cbd5e1; }}
      .net.vpn {{ background:rgba(16,185,129,0.18); border-color:rgba(16,185,129,0.4); color:#6ee7b7; }}
      .net.tor {{ background:rgba(168,85,247,0.2); border-color:rgba(168,85,247,0.45); color:#d8b4fe; }}
      .lg {{ color:#22d3ee; border-color:rgba(34,211,238,0.35); }}
      .dd {{ pointer-events:auto; position:fixed; top:38px; right:10px; width:min(360px,calc(100vw - 20px));
        max-height:280px; overflow:auto; background:rgba(12,15,22,0.98); border:1px solid rgba(255,255,255,0.16);
        border-radius:8px; padding:6px; box-shadow:0 12px 32px rgba(0,0,0,0.55); display:none; }}
      .dd.open {{ display:block; }}
      .bm-row {{ display:flex; align-items:center; gap:6px; padding:5px 6px; border-radius:6px; }}
      .bm-row:hover {{ background:rgba(255,255,255,0.08); }}
      .bm-link {{ flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;
        color:#e5e7eb; text-decoration:none; cursor:pointer; }}
      .bm-empty {{ padding:8px; color:#94a3b8; text-align:center; }}
    `;
    const bar = document.createElement('div');
    bar.className = 'bar';
    const mkBtn = (txt, title, fn, cls) => {{
      const b = document.createElement('button');
      b.type = 'button'; b.textContent = txt; b.title = title;
      if (cls) b.className = cls;
      b.onclick = fn; return b;
    }};
    const addr = document.createElement('input');
    addr.type = 'text'; addr.className = 'addr'; addr.value = location.href; addr.title = 'Введите URL и нажмите Enter';
    addr.addEventListener('keydown', (e) => {{
      if (e.key === 'Enter') {{
        let v = addr.value.trim();
        if (!v) return;
        if (!/^https?:\/\//i.test(v)) v = 'https://' + v;
        location.href = v;
      }}
    }});
    const netBadge = document.createElement('span');
    netBadge.className = 'net {net_mode}';
    netBadge.textContent = '{net_label}';
    netBadge.title = 'Маршрут сети браузера (через системный Win Прокси)';

    let bookmarks = [];
    const dd = document.createElement('div');
    dd.className = 'dd';
    const starBtn = mkBtn('☆', 'Добавить / убрать закладку', async () => {{
      const exists = bookmarks.some(b => b.url === location.href);
      const ep = exists ? '/api/browser/bookmark-delete' : '/api/browser/bookmark';
      try {{
        const r = await fetch(BR_API + ep, {{
          method: 'POST', headers: {{ 'Content-Type': 'application/json' }},
          body: JSON.stringify({{ url: location.href, title: document.title || location.hostname }})
        }});
        const j = await r.json();
        if (j && Array.isArray(j.bookmarks)) bookmarks = j.bookmarks;
        renderBookmarks();
      }} catch {{}}
    }});
    const listBtn = mkBtn('▾', 'Закладки браузера', () => {{
      dd.classList.toggle('open');
      if (dd.classList.contains('open')) refreshStatus();
    }});
    function renderBookmarks() {{
      const saved = bookmarks.some(b => b.url === location.href);
      starBtn.textContent = saved ? '★' : '☆';
      starBtn.style.color = saved ? '#fbbf24' : '#e5e7eb';
      dd.innerHTML = '';
      if (!bookmarks.length) {{
        const em = document.createElement('div'); em.className = 'bm-empty'; em.textContent = 'Закладок пока нет';
        dd.appendChild(em); return;
      }}
      bookmarks.forEach(bm => {{
        const row = document.createElement('div'); row.className = 'bm-row';
        const link = document.createElement('a'); link.className = 'bm-link';
        link.textContent = bm.title || bm.url; link.title = bm.url;
        link.onclick = () => {{ dd.classList.remove('open'); location.href = bm.url; }};
        const del = mkBtn('×', 'Удалить закладку', async () => {{
          try {{
            const r = await fetch(BR_API + '/api/browser/bookmark-delete', {{
              method: 'POST', headers: {{ 'Content-Type': 'application/json' }},
              body: JSON.stringify({{ url: bm.url }})
            }});
            const j = await r.json();
            if (j && Array.isArray(j.bookmarks)) bookmarks = j.bookmarks;
            renderBookmarks();
          }} catch {{}}
        }});
        row.appendChild(link); row.appendChild(del); dd.appendChild(row);
      }});
    }}
    async function refreshStatus() {{
      try {{
        const r = await fetch(BR_API + '/api/browser/status');
        const j = await r.json();
        if (j && j.network) {{
          netBadge.className = 'net ' + (j.network.mode || 'direct');
          netBadge.textContent = j.network.label || 'Прямое';
        }}
        if (j && Array.isArray(j.bookmarks)) bookmarks = j.bookmarks;
        renderBookmarks();
      }} catch {{}}
    }}
    const lgBtn = mkBtn('⬇ LibreGet', 'Передать видео/страницу в LibreGet', async () => {{
      const prev = lgBtn.textContent; lgBtn.textContent = '…';
      let streamUrl = '';
      try {{
        const vid = document.querySelector('video[src],video source[src]');
        if (vid && vid.src && vid.src.startsWith('http')) streamUrl = vid.src;
        if (!streamUrl && window.performance && performance.getEntriesByType) {{
          const hit = performance.getEntriesByType('resource').map(e => e.name).reverse().find(u => /\.(m3u8|mpd)(\?|$)/i.test(u));
          if (hit) streamUrl = hit;
        }}
      }} catch {{}}
      try {{
        const resp = await fetch(LG_API + '/api/download', {{
          method: 'POST', headers: {{ 'Content-Type': 'application/json' }},
          body: JSON.stringify({{ url: location.href, stream_url: streamUrl || undefined, title: document.title || '', referer: location.href, cookies: document.cookie || '' }})
        }});
        lgBtn.textContent = resp.ok ? '✓ Добавлено' : 'Ошибка';
      }} catch {{
        try {{ await navigator.clipboard.writeText(streamUrl || location.href); }} catch {{}}
        lgBtn.textContent = 'URL скопирован';
      }}
      setTimeout(() => {{ lgBtn.textContent = prev; }}, 2200);
    }}, 'lg');
    let collapsed = false;
    const toggleBtn = mkBtn('−', 'Свернуть / развернуть панель', () => {{
      collapsed = !collapsed;
      bar.classList.toggle('mini', collapsed);
      dd.classList.remove('open');
      document.body.style.paddingTop = collapsed ? (document.body.dataset.asrxPadTop || '0px') : '40px';
      [backBtn, fwdBtn, relBtn, addr, starBtn, listBtn, lgBtn].forEach(el => {{ el.style.display = collapsed ? 'none' : ''; }});
      toggleBtn.textContent = collapsed ? '☰' : '−';
    }});
    const syncAddr = () => {{
      if (document.activeElement !== addr && shadow.activeElement !== addr && addr.value !== location.href) {{
        addr.value = location.href;
        renderBookmarks();
      }}
    }};
    window.addEventListener('popstate', syncAddr);
    window.addEventListener('hashchange', syncAddr);
    setInterval(syncAddr, 1000);
    const backBtn = mkBtn('←', 'Назад', () => history.back());
    const fwdBtn = mkBtn('→', 'Вперёд', () => history.forward());
    const relBtn = mkBtn('↻', 'Обновить', () => location.reload());
    bar.append(backBtn, fwdBtn, relBtn, addr, starBtn, listBtn, netBadge, lgBtn, toggleBtn);
    shadow.append(style, bar, dd);
    document.body.appendChild(host);
    refreshStatus();
  }}
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mountBar);
  else mountBar();
}})();"#
    )
}

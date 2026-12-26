//! Built-in browser (`asrx-browser` / `rutracker-auth`) Shadow DOM toolbar.
//! Uses `on_navigation` (`asrx-cmd://`) so bookmarks, cookies, and master-password logins
//! work reliably on EVERY `https://` site even when Lampa LAN Bridge (:8091) is stopped.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, Url};
use tokio::net::TcpStream;

use crate::backend::activity::emit_activity;
use crate::backend::browser_vault;
use crate::backend::lan_bridge_http::ParsedHttpRequest;
use crate::backend::lan_bridge_playback::write_cors_json;

static BROWSER_TOKENS: OnceLock<(String, String)> = OnceLock::new();
static UNLOCK_LIMIT: OnceLock<Mutex<(u32, Option<Instant>)>> = OnceLock::new();
static BROWSER_DIRECT_FALLBACK: AtomicBool = AtomicBool::new(false);

pub fn set_browser_direct_fallback(active: bool) {
    BROWSER_DIRECT_FALLBACK.store(active, Ordering::Relaxed);
}

fn effective_browser_network(userdata_dir: &Path) -> (&'static str, String) {
    if BROWSER_DIRECT_FALLBACK.load(Ordering::Relaxed) {
        return ("direct", "Прямое (без VPN)".to_string());
    }
    let (_, mode, label) = crate::backend::vpn_split::resolve_browser_proxy(userdata_dir);
    (mode, label)
}

fn browser_tokens() -> &'static (String, String) {
    BROWSER_TOKENS.get_or_init(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let pid = std::process::id();
        let mut h1 = Sha256::new();
        h1.update(format!("cmd:{now}:{pid}:{:p}", &BROWSER_TOKENS).as_bytes());
        let mut h2 = Sha256::new();
        h2.update(format!("sync:{now}:{pid}:{:p}", &UNLOCK_LIMIT).as_bytes());
        let t1 = format!("{:x}", h1.finalize())[..32].to_string();
        let t2 = format!("__asrx_s_{}", &format!("{:x}", h2.finalize())[..20]);
        (t1, t2)
    })
}

fn js_escape_single(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace('"', "\\\"")
        .replace('\n', " ")
        .replace('\r', " ")
}

#[derive(Debug, Deserialize)]
struct BookmarkBody {
    url: String,
    #[serde(default)]
    title: String,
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
            let (px_mode, px_label) = effective_browser_network(userdata_dir);
            let net = serde_json::json!({ "mode": px_mode, "label": px_label });
            let bookmarks = browser_vault::list_bookmarks(userdata_dir);
            let body = serde_json::json!({ "ok": true, "network": net, "bookmarks": bookmarks }).to_string();
            write_cors_json(stream, "200 OK", body.as_bytes(), head_only).await?;
            Ok(true)
        }
        ("POST", "/api/browser/bookmark") => {
            let Ok(b) = serde_json::from_slice::<BookmarkBody>(&req.body) else {
                write_cors_json(stream, "400 Bad Request", br#"{"ok":false}"#, head_only).await?;
                return Ok(true);
            };
            let _ = browser_vault::toggle_bookmark(userdata_dir, &b.url, &b.title);
            let body = serde_json::json!({ "ok": true, "bookmarks": browser_vault::list_bookmarks(userdata_dir) }).to_string();
            write_cors_json(stream, "200 OK", body.as_bytes(), head_only).await?;
            Ok(true)
        }
        ("POST", "/api/browser/bookmark-delete") => {
            if let Ok(b) = serde_json::from_slice::<BookmarkBody>(&req.body) {
                let _ = browser_vault::delete_bookmark(userdata_dir, &b.url);
            }
            let body = serde_json::json!({ "ok": true, "bookmarks": browser_vault::list_bookmarks(userdata_dir) }).to_string();
            write_cors_json(stream, "200 OK", body.as_bytes(), head_only).await?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

#[cfg(desktop)]
fn push_browser_sync(app: &AppHandle, label: &str, userdata_dir: &Path, _domain: &str, toast: Option<(&str, bool)>) {
    let Some(win) = app.get_webview_window(label) else {
        return;
    };
    // Always derive login domain from the ACTUAL WebView URL, never from an untrusted query parameter.
    let actual_domain = win
        .url()
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    let (px_mode, px_label) = effective_browser_network(userdata_dir);
    let net = serde_json::json!({ "mode": px_mode, "label": px_label });
    let bookmarks = browser_vault::list_bookmarks(userdata_dir);
    let (vault_exists, vault_unlocked) = browser_vault::vault_status(userdata_dir);
    let logins = if vault_unlocked && !actual_domain.is_empty() {
        browser_vault::list_logins_for_domain(&actual_domain)
    } else {
        Vec::new()
    };
    let payload = serde_json::json!({
        "network": net,
        "bookmarks": bookmarks,
        "vault_exists": vault_exists,
        "vault_unlocked": vault_unlocked,
        "logins": logins,
        "toast": toast.map(|(msg, ok)| serde_json::json!({ "msg": msg, "ok": ok })),
    });
    let sync_name = &browser_tokens().1;
    let js = format!("window['{sync_name}'] && window['{sync_name}']({});", payload);
    let _ = win.eval(&js);
}

#[cfg(desktop)]
pub fn handle_browser_nav_action(app: &AppHandle, label: &str, userdata_dir: &Path, url: &Url) -> bool {
    if url.scheme() != "asrx-cmd" {
        return true;
    }
    let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
    // Authenticate toolbar actions against the per-launch secret token injected into the closed Shadow DOM closure.
    let expected_tok = &browser_tokens().0;
    if q.get("t").map(String::as_str) != Some(expected_tok.as_str()) {
        emit_activity(app, userdata_dir, "Браузер", "warn", "Отклонён неподписанный asrx-cmd://", url.host_str().unwrap_or(""), "Security", 0, None);
        return false;
    }
    let op = url.host_str().unwrap_or("");
    let domain = q.get("domain").map(String::as_str).unwrap_or("");
    match op {
        "sync" => push_browser_sync(app, label, userdata_dir, domain, None),
        "bookmark-toggle" => {
            let target_url = q.get("url").map(String::as_str).unwrap_or("");
            let title = q.get("title").map(String::as_str).unwrap_or("");
            match browser_vault::toggle_bookmark(userdata_dir, target_url, title) {
                Ok((added, _)) => {
                    let msg = if added { "★ Закладка сохранена" } else { "Закладка удалена" };
                    emit_activity(app, userdata_dir, "Браузер", "ok", msg, target_url, "SQLite", 0, None);
                    push_browser_sync(app, label, userdata_dir, domain, Some((msg, true)));
                }
                Err(err) => {
                    emit_activity(app, userdata_dir, "Браузер", "error", "Ошибка закладки", &err, "SQLite", 0, None);
                    push_browser_sync(app, label, userdata_dir, domain, Some((&err, false)));
                }
            }
        }
        "bookmark-delete" => {
            let target_url = q.get("url").map(String::as_str).unwrap_or("");
            match browser_vault::delete_bookmark(userdata_dir, target_url) {
                Ok(_) => push_browser_sync(app, label, userdata_dir, domain, Some(("Закладка удалена", true))),
                Err(err) => push_browser_sync(app, label, userdata_dir, domain, Some((&err, false))),
            }
        }
        "save-cookies" => {
            let cookies = q.get("cookies").map(String::as_str).unwrap_or("");
            match browser_vault::save_cookies_file(userdata_dir, domain, cookies) {
                Ok((path, cnt)) => {
                    let msg = format!("🍪 Сохранено {cnt} cookies");
                    emit_activity(app, userdata_dir, "Браузер", "ok", "Cookies сохранены", &format!("{domain}: {cnt} шт. -> {}", path.display()), "Cookies", 0, None);
                    push_browser_sync(app, label, userdata_dir, domain, Some((&msg, true)));
                }
                Err(err) => {
                    emit_activity(app, userdata_dir, "Браузер", "warn", "Cookies не сохранены", &err, "Cookies", 0, None);
                    push_browser_sync(app, label, userdata_dir, domain, Some((&err, false)));
                }
            }
        }
        "vault-unlock" => {
            if let Ok(mut g) = UNLOCK_LIMIT.get_or_init(|| Mutex::new((0, None))).lock() {
                if let Some(until) = g.1 {
                    if Instant::now() < until {
                        push_browser_sync(app, label, userdata_dir, domain, Some(("Слишком много попыток — подождите 60 с", false)));
                        return false;
                    }
                    g.0 = 0;
                    g.1 = None;
                }
            }
            let pw = q.get("pw").map(String::as_str).unwrap_or("");
            match browser_vault::unlock_or_init_vault(userdata_dir, pw) {
                Ok(cnt) => {
                    if let Ok(mut g) = UNLOCK_LIMIT.get_or_init(|| Mutex::new((0, None))).lock() {
                        *g = (0, None);
                    }
                    let msg = format!("🔑 Хранилище открыто ({cnt})");
                    emit_activity(app, userdata_dir, "Браузер", "ok", "Хранилище паролей открыто", &format!("Записей: {cnt}"), "Vault", 0, None);
                    push_browser_sync(app, label, userdata_dir, domain, Some((&msg, true)));
                }
                Err(err) => {
                    if let Ok(mut g) = UNLOCK_LIMIT.get_or_init(|| Mutex::new((0, None))).lock() {
                        g.0 += 1;
                        if g.0 >= 5 {
                            g.1 = Some(Instant::now() + Duration::from_secs(60));
                        }
                    }
                    emit_activity(app, userdata_dir, "Браузер", "warn", "Ошибка мастер-пароля", &err, "Vault", 0, None);
                    push_browser_sync(app, label, userdata_dir, domain, Some((&err, false)));
                }
            }
        }
        "vault-save" => {
            let u = q.get("user").map(String::as_str).unwrap_or("");
            let pw = q.get("pw").map(String::as_str).unwrap_or("");
            match browser_vault::save_login(userdata_dir, domain, u, pw) {
                Ok(_) => {
                    emit_activity(app, userdata_dir, "Браузер", "ok", "Логин сохранён", &format!("Домен: {domain}"), "Vault", 0, None);
                    push_browser_sync(app, label, userdata_dir, domain, Some(("🔑 Логин сохранён", true)));
                }
                Err(err) => push_browser_sync(app, label, userdata_dir, domain, Some((&err, false))),
            }
        }
        "vault-delete" => {
            let u = q.get("user").map(String::as_str).unwrap_or("");
            match browser_vault::delete_login(userdata_dir, domain, u) {
                Ok(_) => push_browser_sync(app, label, userdata_dir, domain, Some(("Логин удалён", true))),
                Err(err) => push_browser_sync(app, label, userdata_dir, domain, Some((&err, false))),
            }
        }
        _ => {}
    }
    false
}

pub fn build_browser_toolbar_script(
    libreget_port: u16,
    initial_net_mode: &str,
    initial_net_label: &str,
) -> String {
    let net_mode = js_escape_single(initial_net_mode);
    let net_label = js_escape_single(initial_net_label);
    let (cmd_tok, sync_name) = browser_tokens();
    format!(
        r#"(function(){{
  if (window.top !== window.self) return;
  const LG_API = 'http://127.0.0.1:{libreget_port}';
  const CMD_TOK = '{cmd_tok}';
  const BAR_ID = 'asrx-browser-toolbar-host';
  function sendCmd(op, params) {{
    const qs = new URLSearchParams(params || {{}});
    qs.set('t', CMD_TOK);
    const a = document.createElement('a');
    a.href = 'asrx-cmd://' + op + '/?' + qs.toString();
    a.style.display = 'none';
    (document.body || document.documentElement).appendChild(a);
    a.click();
    a.remove();
  }}
  function mountBar() {{
    if (!document.body || document.getElementById(BAR_ID)) return;
    if (!document.body.dataset.asrxPadTop) {{
      document.body.dataset.asrxPadTop = document.body.style.paddingTop || '0px';
      document.body.style.paddingTop = '42px';
    }}
    const host = document.createElement('div');
    host.id = BAR_ID;
    host.style.cssText = 'position:fixed;top:0;left:0;right:0;z-index:2147483647;pointer-events:none;font-family:system-ui,-apple-system,sans-serif;';
    const shadow = host.attachShadow({{ mode: 'closed' }});
    const style = document.createElement('style');
    style.textContent = `
      .bar {{ pointer-events:auto; display:flex; align-items:center; gap:5px; padding:5px 8px;
        background:rgba(12,15,22,0.96); border-bottom:1px solid rgba(255,255,255,0.14);
        backdrop-filter:blur(8px); color:#e5e7eb; font-size:12px; box-sizing:border-box; }}
      .bar.mini {{ width:auto; right:auto; margin:6px; border-radius:8px; border:1px solid rgba(255,255,255,0.16); }}
      button {{ border:1px solid rgba(255,255,255,0.12); background:rgba(255,255,255,0.06); color:#e5e7eb;
        border-radius:6px; padding:3px 7px; cursor:pointer; font:inherit; line-height:1.2; white-space:nowrap; }}
      button:hover {{ background:rgba(255,255,255,0.15); }}
      .addr, .inp {{ border:1px solid rgba(255,255,255,0.16); background:rgba(0,0,0,0.45);
        color:#f8fafc; border-radius:6px; padding:4px 8px; font:inherit; outline:none; box-sizing:border-box; }}
      .addr {{ flex:1; min-width:110px; }}
      .addr:focus, .inp:focus {{ border-color:#22d3ee; }}
      .net {{ padding:2px 7px; border-radius:999px; font-weight:600; font-size:11px; white-space:nowrap;
        border:1px solid rgba(255,255,255,0.14); background:rgba(148,163,184,0.16); color:#cbd5e1; }}
      .net.vpn {{ background:rgba(16,185,129,0.18); border-color:rgba(16,185,129,0.4); color:#6ee7b7; }}
      .net.tor {{ background:rgba(168,85,247,0.2); border-color:rgba(168,85,247,0.45); color:#d8b4fe; }}
      .lg {{ color:#22d3ee; border-color:rgba(34,211,238,0.35); }}
      .dd {{ pointer-events:auto; position:fixed; top:40px; right:10px; width:min(340px,calc(100vw - 20px));
        max-height:320px; overflow:auto; background:rgba(12,15,22,0.98); border:1px solid rgba(255,255,255,0.16);
        border-radius:8px; padding:8px; box-shadow:0 12px 32px rgba(0,0,0,0.55); display:none; color:#e5e7eb; font-size:12px; }}
      .dd.open {{ display:flex; flex-direction:column; gap:6px; }}
      .row {{ display:flex; align-items:center; gap:6px; padding:4px 6px; border-radius:6px; }}
      .row:hover {{ background:rgba(255,255,255,0.08); }}
      .link {{ flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; cursor:pointer; color:#e5e7eb; text-decoration:none; }}
      .toast {{ pointer-events:none; position:fixed; top:46px; left:50%; transform:translateX(-50%);
        padding:4px 10px; border-radius:999px; font-size:11.5px; font-weight:600; display:none;
        background:rgba(16,185,129,0.92); color:#041b13; box-shadow:0 6px 18px rgba(0,0,0,0.4); }}
      .toast.err {{ background:rgba(244,63,94,0.92); color:#fff; }}
      .empty {{ padding:6px; color:#94a3b8; text-align:center; font-size:11.5px; }}
    `;
    const bar = document.createElement('div'); bar.className = 'bar';
    const mkBtn = (txt, title, fn, cls) => {{
      const b = document.createElement('button'); b.type = 'button'; b.textContent = txt; b.title = title;
      if (cls) b.className = cls; b.onclick = fn; return b;
    }};
    const addr = document.createElement('input'); addr.type = 'text'; addr.className = 'addr'; addr.value = location.href;
    addr.addEventListener('keydown', (e) => {{
      if (e.key === 'Enter') {{
        let v = addr.value.trim(); if (!v) return;
        if (!/^https?:\/\//i.test(v)) v = 'https://' + v;
        location.href = v;
      }}
    }});
    const netBadge = document.createElement('span'); netBadge.className = 'net {net_mode}'; netBadge.textContent = '{net_label}';
    const toastEl = document.createElement('div'); toastEl.className = 'toast';
    let toastTimer = null;
    function showToast(msg, ok) {{
      toastEl.textContent = msg; toastEl.className = ok ? 'toast' : 'toast err'; toastEl.style.display = 'block';
      clearTimeout(toastTimer); toastTimer = setTimeout(() => {{ toastEl.style.display = 'none'; }}, 2600);
    }}
    let state = {{ bookmarks: [], vault_exists: false, vault_unlocked: false, logins: [] }};
    const bmDd = document.createElement('div'); bmDd.className = 'dd';
    const vaultDd = document.createElement('div'); vaultDd.className = 'dd';
    const starBtn = mkBtn('☆', 'Добавить / убрать закладку', () => {{
      sendCmd('bookmark-toggle', {{ url: location.href, title: document.title || location.hostname, domain: location.hostname }});
    }});
    const listBtn = mkBtn('▾', 'Закладки браузера', () => {{
      vaultDd.classList.remove('open'); bmDd.classList.toggle('open');
      if (bmDd.classList.contains('open')) sendCmd('sync', {{ domain: location.hostname }});
    }});
    const keyBtn = mkBtn('🔑', 'Логины и пароли (мастер-пароль)', () => {{
      bmDd.classList.remove('open'); vaultDd.classList.toggle('open');
      if (vaultDd.classList.contains('open')) sendCmd('sync', {{ domain: location.hostname }});
    }});
    const cookieBtn = mkBtn('🍪', 'Сохранить cookies сайта, чтобы не слетала сессия', () => {{
      sendCmd('save-cookies', {{ domain: location.hostname, cookies: document.cookie || '' }});
    }});
    function renderBookmarks() {{
      const saved = state.bookmarks.some(b => b.url === location.href);
      starBtn.textContent = saved ? '★' : '☆'; starBtn.style.color = saved ? '#fbbf24' : '#e5e7eb';
      bmDd.innerHTML = '';
      if (!state.bookmarks.length) {{
        const em = document.createElement('div'); em.className = 'empty'; em.textContent = 'Закладок пока нет'; bmDd.appendChild(em); return;
      }}
      state.bookmarks.forEach(bm => {{
        const r = document.createElement('div'); r.className = 'row';
        const a = document.createElement('a'); a.className = 'link'; a.textContent = bm.title || bm.url; a.title = bm.url;
        a.onclick = () => {{ bmDd.classList.remove('open'); location.href = bm.url; }};
        const del = mkBtn('×', 'Удалить закладку', () => sendCmd('bookmark-delete', {{ url: bm.url, domain: location.hostname }}));
        r.append(a, del); bmDd.appendChild(r);
      }});
    }}
    function autofill(u, p) {{
      const pwEl = document.querySelector('input[type="password"]');
      const userEl = document.querySelector('input[type="email"], input[name*="user" i], input[name*="login" i], input[name*="mail" i], input[type="text"]');
      if (userEl) {{ userEl.value = u; userEl.dispatchEvent(new Event('input', {{ bubbles: true }})); }}
      if (pwEl) {{ pwEl.value = p; pwEl.dispatchEvent(new Event('input', {{ bubbles: true }})); }}
      vaultDd.classList.remove('open');
      showToast('✓ Логин и пароль подставлены', true);
    }}
    function renderVault() {{
      vaultDd.innerHTML = '';
      if (!state.vault_unlocked) {{
        const lbl = document.createElement('div'); lbl.className = 'empty';
        lbl.textContent = state.vault_exists ? 'Введите единый мастер-пароль для открытия логинов:' : 'Создайте единый мастер-пароль для браузера (мин. 4 симв.):';
        const pwInp = document.createElement('input'); pwInp.type = 'password'; pwInp.className = 'inp'; pwInp.placeholder = 'Мастер-пароль';
        const go = mkBtn(state.vault_exists ? 'Открыть' : 'Создать', 'Разблокировать хранилище', () => {{
          if (pwInp.value.trim()) sendCmd('vault-unlock', {{ pw: pwInp.value.trim(), domain: location.hostname }});
        }});
        vaultDd.append(lbl, pwInp, go); return;
      }}
      const title = document.createElement('div'); title.style.fontWeight = '600'; title.textContent = 'Логины для ' + location.hostname;
      vaultDd.appendChild(title);
      if (!state.logins.length) {{
        const em = document.createElement('div'); em.className = 'empty'; em.textContent = 'Нет сохранённых логинов для этого сайта'; vaultDd.appendChild(em);
      }} else {{
        state.logins.forEach(en => {{
          const r = document.createElement('div'); r.className = 'row';
          const lbl = document.createElement('span'); lbl.className = 'link'; lbl.textContent = en.username;
          lbl.onclick = () => autofill(en.username, en.password);
          const fill = mkBtn('Вставить', 'Подставить в форму', () => autofill(en.username, en.password));
          const del = mkBtn('×', 'Удалить', () => sendCmd('vault-delete', {{ domain: en.domain, user: en.username }}));
          r.append(lbl, fill, del); vaultDd.appendChild(r);
        }});
      }}
      const uInp = document.createElement('input'); uInp.type = 'text'; uInp.className = 'inp'; uInp.placeholder = 'Логин / email';
      const pInp = document.createElement('input'); pInp.type = 'password'; pInp.className = 'inp'; pInp.placeholder = 'Пароль';
      const grab = document.querySelector('input[type="password"]');
      const grabU = document.querySelector('input[type="email"], input[name*="user" i], input[name*="login" i], input[name*="mail" i]');
      if (grabU && grabU.value) uInp.value = grabU.value;
      if (grab && grab.value) pInp.value = grab.value;
      const saveBtn = mkBtn('Сохранить логин', 'Зашифровать и сохранить', () => {{
        sendCmd('vault-save', {{ domain: location.hostname, user: uInp.value, pw: pInp.value }});
      }});
      vaultDd.append(uInp, pInp, saveBtn);
    }}
    try {{
      Object.defineProperty(window, '{sync_name}', {{
        value: function(p) {{
      if (!p) return;
      if (p.network) {{ netBadge.className = 'net ' + (p.network.mode || 'direct'); netBadge.textContent = p.network.label || 'Прямое'; }}
      if (Array.isArray(p.bookmarks)) state.bookmarks = p.bookmarks;
      if (typeof p.vault_exists === 'boolean') state.vault_exists = p.vault_exists;
      if (typeof p.vault_unlocked === 'boolean') state.vault_unlocked = p.vault_unlocked;
      if (Array.isArray(p.logins)) state.logins = p.logins;
      if (p.toast && p.toast.msg) showToast(p.toast.msg, p.toast.ok !== false);
      renderBookmarks(); renderVault();
        }},
        enumerable: false,
        writable: false,
        configurable: false
      }});
    }} catch {{}}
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
      collapsed = !collapsed; bar.classList.toggle('mini', collapsed);
      bmDd.classList.remove('open'); vaultDd.classList.remove('open');
      document.body.style.paddingTop = collapsed ? (document.body.dataset.asrxPadTop || '0px') : '42px';
      [backBtn, fwdBtn, relBtn, addr, starBtn, listBtn, keyBtn, cookieBtn, lgBtn].forEach(el => {{ el.style.display = collapsed ? 'none' : ''; }});
      toggleBtn.textContent = collapsed ? '☰' : '−';
    }});
    const syncAddr = () => {{
      if (document.activeElement !== addr && shadow.activeElement !== addr && addr.value !== location.href) {{
        addr.value = location.href; renderBookmarks();
      }}
    }};
    window.addEventListener('popstate', syncAddr);
    window.addEventListener('hashchange', syncAddr);
    setInterval(syncAddr, 1000);
    const backBtn = mkBtn('←', 'Назад', () => history.back());
    const fwdBtn = mkBtn('→', 'Вперёд', () => history.forward());
    const relBtn = mkBtn('↻', 'Обновить', () => location.reload());
    bar.append(backBtn, fwdBtn, relBtn, addr, starBtn, listBtn, keyBtn, cookieBtn, netBadge, lgBtn, toggleBtn);
    shadow.append(style, bar, bmDd, vaultDd, toastEl);
    document.body.appendChild(host);
    sendCmd('sync', {{ domain: location.hostname }});
  }}
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mountBar);
  else mountBar();
}})();"#
    )
}

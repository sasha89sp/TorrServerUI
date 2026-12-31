//! Local loopback HTTP bridge (:18765) + Manifest V3 browser extension exporter for LibreGet.
//! Accepts URLs, captured HLS/MPD streams, and cookies from Chrome/Edge/Firefox & built-in WebView.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::json;
use tauri::{AppHandle, Emitter};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Mutex as AsyncMutex};

use crate::backend::lan_bridge_http::{read_http_request, write_simple_response, ParsedHttpRequest};
use crate::backend::libreget_probe::probe_media_url;
use crate::backend::libreget_runner::spawn_libreget_download;
use crate::backend::libreget_types::{
    domain_from_url, load_libreget_config, write_domain_cookies_txt, LibreGetBridgeStatus,
    LibreGetDownloadRequest, DEFAULT_LIBREGET_BRIDGE_PORT,
};
use crate::backend::BackendState;

pub struct LibreGetBridgeState {
    running: AtomicBool,
    port: AtomicU16,
    received_count: AtomicU64,
    last_received_url: Mutex<String>,
    shutdown_tx: AsyncMutex<Option<oneshot::Sender<()>>>,
}

impl Default for LibreGetBridgeState {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            port: AtomicU16::new(DEFAULT_LIBREGET_BRIDGE_PORT),
            received_count: AtomicU64::new(0),
            last_received_url: Mutex::new(String::new()),
            shutdown_tx: AsyncMutex::new(None),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct BridgeDownloadBody {
    url: String,
    stream_url: Option<String>,
    title: Option<String>,
    quality: Option<String>,
    tool: Option<String>,
    cookies: Option<String>,
    cookies_netscape: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct BridgeCookieBody {
    domain: String,
    cookies: Option<String>,
    netscape: Option<String>,
}

impl LibreGetBridgeState {
    pub fn status(&self, userdata_dir: &Path) -> LibreGetBridgeStatus {
        let port = self.port.load(Ordering::Relaxed);
        let ext_dir = extension_dir_path(userdata_dir).to_string_lossy().to_string();
        let last = self
            .last_received_url
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        LibreGetBridgeStatus {
            running: self.running.load(Ordering::Relaxed),
            port,
            endpoint: format!("http://127.0.0.1:{port}"),
            extension_dir: ext_dir,
            received_count: self.received_count.load(Ordering::Relaxed),
            last_received_url: last,
        }
    }

    pub async fn start(
        &self,
        app: AppHandle,
        backend: Arc<BackendState>,
        port: u16,
    ) -> Result<LibreGetBridgeStatus, String> {
        let eff_port = if port < 1024 { DEFAULT_LIBREGET_BRIDGE_PORT } else { port };
        if self.running.load(Ordering::Relaxed) && self.port.load(Ordering::Relaxed) == eff_port {
            return Ok(self.status(&backend.userdata_dir));
        }
        self.stop().await;

        let listener = TcpListener::bind(("127.0.0.1", eff_port))
            .await
            .map_err(|e| format!("Порт LibreGet моста {eff_port} занят: {e}"))?;
        let (tx, mut rx) = oneshot::channel::<()>();
        *self.shutdown_tx.lock().await = Some(tx);
        self.port.store(eff_port, Ordering::Relaxed);
        self.running.store(true, Ordering::Relaxed);
        let userdata_dir = backend.userdata_dir.clone();

        tauri::async_runtime::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut rx => break,
                    res = listener.accept() => {
                        let stream = match res {
                            Ok((s, _)) => s,
                            Err(err) => {
                                crate::backend::hum_audio_proxy::log_module_event(
                                    "LibreGet",
                                    "warn",
                                    "Ошибка accept() моста браузера",
                                    &err.to_string(),
                                    None,
                                );
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                continue;
                            }
                        };
                        let app_c = app.clone();
                        let bk_c = backend.clone();
                        tokio::spawn(async move {
                            let _ = handle_bridge_conn(stream, app_c, bk_c).await;
                        });
                    }
                }
            }
            backend.libreget_bridge.running.store(false, Ordering::Relaxed);
        });

        Ok(self.status(&userdata_dir))
    }

    pub async fn stop(&self) {
        if let Some(tx) = self.shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        self.running.store(false, Ordering::Relaxed);
    }
}

fn is_allowed_bridge_origin(req: &ParsedHttpRequest) -> bool {
    let origin = req.headers.get("origin").map(|s| s.trim().to_ascii_lowercase());
    match origin.as_deref() {
        None | Some("") => true,
        Some(o) => {
            o.starts_with("chrome-extension://")
                || o.starts_with("moz-extension://")
                || o.starts_with("safari-web-extension://")
                || o.starts_with("http://127.0.0.1")
                || o.starts_with("http://localhost")
                || o.starts_with("tauri://")
                || o.starts_with("http://tauri.localhost")
                || o.starts_with("https://tauri.localhost")
        }
    }
}

async fn handle_bridge_conn(
    mut stream: TcpStream,
    app: AppHandle,
    backend: Arc<BackendState>,
) -> std::io::Result<()> {
    let Some(req) = read_http_request(&mut stream).await else {
        return Ok(());
    };
    let head_only = req.method == "HEAD";
    if req.method == "OPTIONS" {
        return write_simple_response(&mut stream, "204 No Content", "text/plain", b"", true).await;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/ping") | ("GET", "/api/health") | ("GET", "/") => {
            let tasks = backend.db.libreget_list_tasks().unwrap_or_default();
            let active = tasks.iter().filter(|t| t.status == "downloading").count();
            let body = json!({
                "ok": true,
                "app": "AsrX LibreGet",
                "version": env!("CARGO_PKG_VERSION"),
                "active_downloads": active,
                "total_tasks": tasks.len(),
            })
            .to_string();
            write_simple_response(&mut stream, "200 OK", "application/json; charset=utf-8", body.as_bytes(), head_only).await
        }
        ("GET", "/api/queue") => {
            let tasks = backend.db.libreget_list_tasks().unwrap_or_default();
            let body = serde_json::to_string(&tasks).unwrap_or_else(|_| "[]".to_string());
            write_simple_response(&mut stream, "200 OK", "application/json; charset=utf-8", body.as_bytes(), head_only).await
        }
        ("POST", "/api/cookies") => {
            if !is_allowed_bridge_origin(&req) {
                let body = json!({ "ok": false, "error": "Forbidden cross-origin cookie write" }).to_string();
                return write_simple_response(&mut stream, "403 Forbidden", "application/json; charset=utf-8", body.as_bytes(), head_only).await;
            }
            let parsed: BridgeCookieBody = serde_json::from_slice(&req.body).unwrap_or_default();
            let res = write_domain_cookies_txt(
                &backend.userdata_dir,
                &parsed.domain,
                parsed.netscape.as_deref(),
                parsed.cookies.as_deref(),
            );
            match res {
                Ok(p) => {
                    let body = json!({ "ok": true, "path": p.to_string_lossy() }).to_string();
                    write_simple_response(&mut stream, "200 OK", "application/json; charset=utf-8", body.as_bytes(), head_only).await
                }
                Err(e) => {
                    let body = json!({ "ok": false, "error": e }).to_string();
                    write_simple_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", body.as_bytes(), head_only).await
                }
            }
        }
        ("POST", "/api/probe") => {
            let parsed: BridgeDownloadBody = serde_json::from_slice(&req.body).unwrap_or_default();
            let target = parsed
                .stream_url
                .as_deref()
                .filter(|s| s.starts_with("http"))
                .unwrap_or(&parsed.url);
            match probe_media_url(&backend, target, parsed.tool.as_deref()).await {
                Ok(info) => {
                    let body = serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string());
                    write_simple_response(&mut stream, "200 OK", "application/json; charset=utf-8", body.as_bytes(), head_only).await
                }
                Err(e) => {
                    let body = json!({ "ok": false, "error": e }).to_string();
                    write_simple_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", body.as_bytes(), head_only).await
                }
            }
        }
        ("POST", "/api/download") => {
            if !is_allowed_bridge_origin(&req) {
                let body = json!({ "ok": false, "error": "Forbidden cross-origin download request" }).to_string();
                return write_simple_response(&mut stream, "403 Forbidden", "application/json; charset=utf-8", body.as_bytes(), head_only).await;
            }
            let parsed: BridgeDownloadBody = serde_json::from_slice(&req.body).unwrap_or_default();
            let target = parsed
                .stream_url
                .clone()
                .filter(|s| s.starts_with("http"))
                .unwrap_or_else(|| parsed.url.clone());

            let dl_req = LibreGetDownloadRequest {
                url: target.clone(),
                title: parsed.title,
                tool: parsed.tool,
                quality: parsed.quality,
                cookies_header: parsed.cookies,
                cookies_netscape: parsed.cookies_netscape,
                referer: parsed.referer.or_else(|| Some(parsed.url.clone())),
                user_agent: parsed.user_agent,
                ..Default::default()
            };

            match spawn_libreget_download(app.clone(), backend.clone(), dl_req) {
                Ok(task) => {
                    backend.libreget_bridge.received_count.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut g) = backend.libreget_bridge.last_received_url.lock() {
                        *g = target.clone();
                    }
                    let _ = app.emit(
                        "asrx://libreget-bridge-event",
                        json!({ "url": target, "title": task.title, "domain": domain_from_url(&task.url) }),
                    );
                    let body = json!({ "ok": true, "task": task }).to_string();
                    write_simple_response(&mut stream, "200 OK", "application/json; charset=utf-8", body.as_bytes(), head_only).await
                }
                Err(e) => {
                    let body = json!({ "ok": false, "error": e }).to_string();
                    write_simple_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", body.as_bytes(), head_only).await
                }
            }
        }
        _ => write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Not Found", head_only).await,
    }
}

pub fn extension_dir_path(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("modules").join("libreget-extension")
}

/// Generates a clean Manifest V3 browser companion extension for Chrome / Edge / Yandex / Firefox.
pub fn export_browser_extension(userdata_dir: &Path) -> Result<String, String> {
    let cfg = load_libreget_config(userdata_dir);
    let port = cfg.bridge_port;
    let dir = extension_dir_path(userdata_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Не удалось создать папку расширения: {e}"))?;

    let manifest = json!({
        "manifest_version": 3,
        "name": "AsrX LibreGet Companion",
        "version": "1.5.15",
        "description": "Отправка видео, потоков (.m3u8/.mpd), галерей и cookies в AsrX LibreGet",
        "permissions": ["activeTab", "cookies", "webRequest", "contextMenus", "storage"],
        "host_permissions": ["<all_urls>", format!("http://127.0.0.1:{port}/*")],
        "background": { "service_worker": "background.js", "scripts": ["background.js"] },
        "action": { "default_popup": "popup.html", "default_title": "Отправить в AsrX LibreGet" }
    });
    fs::write(dir.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap_or_default())
        .map_err(|e| e.to_string())?;

    let bg_js = format!(
        r#"const API = 'http://127.0.0.1:{port}';
const tabStreams = new Map();

chrome.webRequest.onBeforeRequest.addListener(
  (details) => {{
    if (details.tabId < 0) return;
    const u = details.url || '';
    if (!/\.(m3u8|mpd|mp4|webm)(\?|$)/i.test(u)) return;
    const prev = tabStreams.get(details.tabId) || [];
    if (!prev.includes(u)) {{
      tabStreams.set(details.tabId, [u, ...prev].slice(0, 12));
    }}
  }},
  {{ urls: ['<all_urls>'] }}
);

chrome.tabs.onRemoved.addListener((tabId) => tabStreams.delete(tabId));

chrome.runtime.onInstalled.addListener(() => {{
  chrome.contextMenus.create({{
    id: 'asrx-libreget-send',
    title: 'Скачать через AsrX LibreGet',
    contexts: ['page', 'link', 'video', 'audio', 'image']
  }});
}});

async function buildNetscapeCookies(urlStr) {{
  try {{
    const list = await chrome.cookies.getAll({{ url: urlStr }});
    if (!list || !list.length) return '';
    return list.map(c =>
      `${{c.domain}}\t${{c.domain.startsWith('.') ? 'TRUE' : 'FALSE'}}\t${{c.path}}\t${{c.secure ? 'TRUE' : 'FALSE'}}\t${{Math.floor(c.expirationDate || (Date.now()/1000 + 86400*30))}}\t${{c.name}}\t${{c.value}}`
    ).join('\n');
  }} catch {{ return ''; }}
}}

chrome.contextMenus.onClicked.addListener(async (info, tab) => {{
  const target = info.linkUrl || info.srcUrl || info.pageUrl || (tab && tab.url);
  if (!target) return;
  const netscape = await buildNetscapeCookies(target);
  fetch(`${{API}}/api/download`, {{
    method: 'POST',
    headers: {{ 'Content-Type': 'application/json' }},
    body: JSON.stringify({{
      url: target,
      title: (tab && tab.title) || '',
      referer: info.pageUrl || (tab && tab.url) || '',
      cookies_netscape: netscape
    }})
  }}).catch(() => {{}});
}});

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {{
  if (msg && msg.type === 'GET_TAB_STREAMS') {{
    sendResponse({{ streams: tabStreams.get(msg.tabId) || [] }});
    return true;
  }}
  if (msg && msg.type === 'EXPORT_COOKIES') {{
    buildNetscapeCookies(msg.url).then((cookies) => sendResponse({{ cookies }}));
    return true;
  }}
}});
"#
    );
    fs::write(dir.join("background.js"), bg_js.as_bytes()).map_err(|e| e.to_string())?;

    let popup_html = r#"<!doctype html>
<html lang="ru">
<head>
  <meta charset="utf-8" />
  <style>
    body { width: 320px; margin: 0; padding: 12px; font-family: system-ui, sans-serif; background: #14161b; color: #e6eaf0; font-size: 12px; }
    h3 { margin: 0 0 8px; font-size: 13px; display: flex; justify-content: space-between; align-items: center; }
    .dot { width: 8px; height: 8px; border-radius: 50%; display: inline-block; margin-right: 6px; }
    select, input, button { width: 100%; box-sizing: border-box; border-radius: 5px; border: 1px solid #2a2f38; background: #1c1f26; color: #e6eaf0; padding: 6px 8px; margin-top: 6px; font-size: 12px; }
    button { background: #17272e; border-color: #22d3ee; color: #22d3ee; font-weight: 600; cursor: pointer; margin-top: 10px; }
    label { display: flex; align-items: center; gap: 6px; margin-top: 8px; color: #949ba8; cursor: pointer; }
    label input { width: auto; margin: 0; }
    #status { margin-top: 8px; font-size: 11px; color: #949ba8; word-break: break-word; }
  </style>
</head>
<body>
  <h3><span>AsrX LibreGet</span><span id="bridge" style="font-size:11px;color:#949ba8"><span class="dot" style="background:#f59e0b"></span>Проверка…</span></h3>
  <input id="url" type="text" placeholder="URL страницы или потока" />
  <select id="streams"><option value="">Текущая страница (авто)</option></select>
  <select id="quality">
    <option value="best">Лучшее качество (MP4)</option>
    <option value="1080">1080p Full HD</option>
    <option value="720">720p HD</option>
    <option value="audio_mp3">Только аудио (MP3)</option>
    <option value="gallery">Галерея (gallery-dl)</option>
  </select>
  <label><input id="sendCookies" type="checkbox" checked /> Передать cookies сайта (для приватного контента)</label>
  <button id="sendBtn">Отправить в LibreGet</button>
  <div id="status"></div>
  <script src="popup.js"></script>
</body>
</html>
"#;
    fs::write(dir.join("popup.html"), popup_html.as_bytes()).map_err(|e| e.to_string())?;

    let popup_js = format!(
        r#"const API = 'http://127.0.0.1:{port}';
const elBridge = document.getElementById('bridge');
const elUrl = document.getElementById('url');
const elStreams = document.getElementById('streams');
const elQuality = document.getElementById('quality');
const elCookies = document.getElementById('sendCookies');
const elStatus = document.getElementById('status');

let currentTab = null;

fetch(`${{API}}/api/ping`).then(r => r.json()).then(d => {{
  elBridge.innerHTML = `<span class="dot" style="background:#34d399"></span>Онлайн :${{d.active_downloads || 0}} ак.`;
}}).catch(() => {{
  elBridge.innerHTML = `<span class="dot" style="background:#fb7185"></span>AsrX не запущен`;
}});

chrome.tabs.query({{ active: true, currentWindow: true }}, (tabs) => {{
  currentTab = tabs[0] || null;
  if (!currentTab) return;
  elUrl.value = currentTab.url || '';
  chrome.runtime.sendMessage({{ type: 'GET_TAB_STREAMS', tabId: currentTab.id }}, (res) => {{
    const list = (res && res.streams) || [];
    list.forEach((s) => {{
      const opt = document.createElement('option');
      opt.value = s;
      opt.textContent = s.split('?')[0].slice(-48);
      elStreams.appendChild(opt);
    }});
  }});
}});

document.getElementById('sendBtn').addEventListener('click', async () => {{
  const targetUrl = elStreams.value || elUrl.value.trim();
  if (!targetUrl) return;
  elStatus.textContent = 'Отправка…';
  let cookies_netscape = '';
  if (elCookies.checked && currentTab && currentTab.url) {{
    const res = await new Promise((resolve) => chrome.runtime.sendMessage({{ type: 'EXPORT_COOKIES', url: currentTab.url }}, resolve));
    cookies_netscape = (res && res.cookies) || '';
  }}
  try {{
    const resp = await fetch(`${{API}}/api/download`, {{
      method: 'POST',
      headers: {{ 'Content-Type': 'application/json' }},
      body: JSON.stringify({{
        url: targetUrl,
        title: (currentTab && currentTab.title) || '',
        quality: elQuality.value,
        tool: elQuality.value === 'gallery' ? 'gallerydl' : undefined,
        referer: (currentTab && currentTab.url) || '',
        cookies_netscape
      }})
    }});
    const data = await resp.json();
    elStatus.textContent = data.ok ? `Добавлено: ${{(data.task && data.task.title) || 'OK'}}` : (data.error || 'Ошибка');
  }} catch {{
    elStatus.textContent = 'Не удалось подключиться к AsrX (:18765)';
  }}
}});
"#
    );
    fs::write(dir.join("popup.js"), popup_js.as_bytes()).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().to_string())
}

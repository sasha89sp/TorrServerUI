//! Mobile- and TV-friendly onboarding HTML page served at `/go` and `/setup` on `:8091`.
//! Eliminates typing long plugin/TorrServer URLs on TV remotes by letting phones copy in 1 tap.

use axum::http::StatusCode;
use axum::response::Response;

use crate::backend::lan_axum_helpers::simple_no_cache_response;

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn build_lampa_setup_page_response(base_url: &str, head_only: bool) -> Response {
    let base = html_escape(base_url.trim_end_matches('/'));
    let short_plugin = format!("{base}/s");
    let full_plugin = format!("{base}/lampa-sync.js");
    let msx_url = format!("{base}/msx/start.json");
    let html = format!(
        r#"<!doctype html>
<html lang="ru">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1" />
  <title>AsrX Smart TV · Быстрое подключение Lampa</title>
  <style>
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0; padding: 16px;
      background: #111317; color: #e6eaf0;
      font-family: system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif;
      line-height: 1.45;
    }}
    .wrap {{ max-width: 540px; margin: 0 auto; display: flex; flex-direction: column; gap: 12px; }}
    .card {{
      background: #181a1f; border: 1px solid #2a2f38;
      border-radius: 10px; padding: 14px;
    }}
    h1 {{ margin: 0 0 6px; font-size: 18px; color: #22d3ee; }}
    h2 {{ margin: 0 0 8px; font-size: 14px; color: #e6eaf0; }}
    p {{ margin: 4px 0 8px; font-size: 13px; color: #949ba8; }}
    .url {{
      font-family: ui-monospace, Consolas, monospace;
      font-size: 13px; color: #fff;
      background: #111317; border: 1px solid #2a2f38;
      border-radius: 6px; padding: 9px 10px;
      word-break: break-all; margin-bottom: 8px;
    }}
    .btn {{
      display: inline-flex; align-items: center; justify-content: center;
      width: 100%; padding: 11px 14px; border-radius: 8px;
      border: 1px solid rgba(34, 211, 238, 0.5);
      background: rgba(34, 211, 238, 0.16); color: #22d3ee;
      font-size: 14px; font-weight: 600; cursor: pointer;
    }}
    .btn.alt {{
      border-color: #2a2f38; background: #202228; color: #e6eaf0;
    }}
    .btn:active {{ transform: scale(0.99); }}
    .toast {{
      position: fixed; left: 16px; right: 16px; bottom: 16px;
      max-width: 508px; margin: 0 auto; padding: 10px 14px;
      border-radius: 8px; background: #1e293b; border: 1px solid #22d3ee;
      color: #e6eaf0; font-size: 13px; text-align: center;
      display: none;
    }}
    .memo {{
      border-color: rgba(245, 158, 11, 0.4);
      background: rgba(245, 158, 11, 0.08);
    }}
    .memo strong {{ color: #fbbf24; }}
  </style>
</head>
<body>
  <div class="wrap">
    <div class="card">
      <h1>AsrX · Подключение Lampa ТВ</h1>
      <p>Скопируйте ссылку на телефон и вставьте на экран телевизора через приложение пульта («Google TV» для Яндекс ТВ или «SmartThings» для Samsung).</p>
    </div>

    <div class="card">
      <h2>1. Короткий URL плагина синхронизации</h2>
      <p>В Lampa: <b>Настройки → Расширения → Добавить плагин</b>. Достаточно добавить 1 раз — дальше обновляется сам.</p>
      <div class="url" id="u-short">{short_plugin}</div>
      <button class="btn" onclick="cp('u-short', 'Короткая ссылка плагина скопирована')">Скопировать плагин (/s)</button>
    </div>

    <div class="card">
      <h2>2. Адрес TorrServer для Lampa (порт :8091)</h2>
      <p>В Lampa: <b>Настройки → TorrServer → Основная ссылка</b>. Отдаёт фильтры, сортировку и отметки серий <code>/viewed</code>.</p>
      <div class="url" id="u-base">{base}</div>
      <button class="btn alt" onclick="cp('u-base', 'Адрес TorrServer :8091 скопирован')">Скопировать адрес :8091</button>
    </div>

    <div class="card">
      <h2>3. Без плагина через Media Station X</h2>
      <p>В приложении MSX на ТВ введите в <b>Settings → Start Parameter → Setup</b>:</p>
      <div class="url" id="u-msx">{msx_url}</div>
      <button class="btn alt" onclick="cp('u-msx', 'MSX URL скопирован')">Скопировать MSX URL</button>
      <p style="margin-top:8px;font-size:11.5px;">Полный URL плагина: <code>{full_plugin}</code></p>
    </div>

    <div class="card memo">
      <h2>Памятка для BubbleUPnP на Яндекс ТВ</h2>
      <p style="color:#e6eaf0;">Если при нажатии «На ТВ» BubbleUPnP выдаёт ошибку запуска видеоплеера (501), выдайте разрешение на ТВ:<br/>
      <strong>Настройки &gt; Приложения &gt; Доступ приложений &gt; Показывать поверх других приложений → BubbleUPnP (Вкл)</strong></p>
    </div>
  </div>
  <div class="toast" id="toast">Скопировано</div>
  <script>
    function showToast(msg) {{
      var t = document.getElementById('toast');
      t.textContent = msg;
      t.style.display = 'block';
      clearTimeout(window.__tt);
      window.__tt = setTimeout(function(){{ t.style.display = 'none'; }}, 2400);
    }}
    function cp(id, msg) {{
      var txt = document.getElementById(id).textContent.trim();
      if (navigator.clipboard && navigator.clipboard.writeText) {{
        navigator.clipboard.writeText(txt).then(function(){{ showToast(msg); }}).catch(function(){{ fallbackCp(txt, msg); }});
      }} else {{
        fallbackCp(txt, msg);
      }}
    }}
    function fallbackCp(txt, msg) {{
      var ta = document.createElement('textarea');
      ta.value = txt;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.focus(); ta.select();
      try {{ document.execCommand('copy'); showToast(msg); }} catch(e) {{ showToast('Выделите ссылку вручную'); }}
      document.body.removeChild(ta);
    }}
  </script>
</body>
</html>
"#
    );
    simple_no_cache_response(StatusCode::OK, "text/html; charset=utf-8", html.into_bytes(), head_only)
}

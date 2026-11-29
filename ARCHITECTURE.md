# ARCHITECTURE.md — Архитектура TorrServerUI

## 1. Слоистая архитектура (Cargo Workspace)
Однонаправленный граф зависимостей: `ui` ← `app` → `core`, `infra`, `platform`.

| Крейт | Путь | Ответственность | Привязка к ОС |
| --- | --- | --- | --- |
| `torrserver-core` | `crates/core` | Чистая бизнес-логика, модели, state-машины, шина событий, парсинг тегов качества/кодеков, слияние настроек (`revision`), локализация `ru`/`en`, реестр модулей (`AppModule`, `ModuleRegistry`). | 0% |
| `torrserver-infra` | `crates/infra` | SQLite (`app_data.db`, WAL, `VACUUM INTO`), атомарный `settings.json`, автомиграция `UserData/`, логирование с ротацией 1 МБ, паник-хук `crash.log`, далее WebDAV, шифрование, HTTP-клиенты TorrServer и трекеров. | 0% (пути через `platform`) |
| `torrserver-platform` | `crates/platform` | Единственный ОС-зависимый слой: пути `UserData/`, проверка прав записи, системная тема и акцент Windows, далее Single Instance, трей, автозапуск, DPAPI, `WM_DROPFILES`, приоритет, поиск плееров, `wry`, метрики процесса. | 100% |
| `torrserver-ui` | `crates/ui` | Исключительно `.slint`-файлы, дизайн-токены (`Theme`), локализованные строки (`Strings`), векторные SVG-иконки. Бизнес-логика отсутствует. | 0% |
| `torrserver-app` | `crates/app` | Бинарник `TorrServerUI.exe`: `main.rs`, CLI-парсер, стек 8 МБ + Per-Monitor V2 DPI-манифест, фоновый рантайм `tokio`, ViewModel/Adapter-мост к Slint UI. | Bootstrap |

## 2. Модель потоков
- **Главный поток (UI Thread, стек 8 МБ):** инициализация CLI/паник-хука и цикл событий Slint. Любой дисковый I/O, SQLite и сеть запрещены.
- **Фоновый рантайм (`tokio` multi-thread):** сохранение `settings.json`, запросы SQLite (`spawn_blocking`), бэкапы, Watchdog, WebDAV, парсинг трекеров.
- **Обратная связь в UI:** исключительно через `slint::invoke_from_event_loop` с готовыми проекциями данных.

## 3. Структура `UserData/`
Располагается рядом с `TorrServerUI.exe` на Windows (либо по пути `--data-dir`, либо в стандартном XDG/AppData на других ОС):

```text
UserData/
├── settings.json           # schema_version = 2, revision: u64, atomic .tmp + rename, extra flatten
├── app_data.db             # SQLite WAL, busy_timeout = 5000, user_version = 1
├── secrets.enc             # Зашифрованные секреты (Этап 6)
├── crash.log               # Отчёты паник с backtrace
├── Logs/
│   └── torrserver-ui.log   # Ротация при достижении 1 МБ
├── Exports/                # Экспорт .json, профайлер, Markdown-снимки
├── Backups/                # До 3 ротируемых копий БД через VACUUM INTO
├── modules/                # Внешние плагины .exe для ModuleRegistry
└── torrserver/
    ├── ts_cache/
    ├── playlists/
    ├── torrents/
    ├── posters/            # Кеш метаданных и постеров (TTL 7 дней)
    └── webview2/           # Профиль Edge WebView2
```

## 4. Схема SQLite (`app_data.db`, `PRAGMA user_version = 1`)
- `kv_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL)`
- `workspace_presets(id TEXT PRIMARY KEY, name TEXT NOT NULL, layout_json TEXT NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL)`
- `torrents_notes(hash TEXT PRIMARY KEY, note TEXT NOT NULL, watched_files_json TEXT NOT NULL, updated_at INTEGER NOT NULL)`

При штатном завершении вызывается `PRAGMA wal_checkpoint(TRUNCATE)`. В режиме Read-Only Fallback база открывается с `?immutable=1`.

## 5. Сборка Windows x64 Portable
- Таргет: `x86_64-pc-windows-msvc`
- Линковка: `-C target-feature=+crt-static -C link-arg=/STACK:8388608`
- Профиль `release`: `lto = "thin"`, `codegen-units = 1`, `strip = true`, `opt-level = "s"`
- Windows-манифест: `PerMonitorV2` DPI awareness + Windows 10/11 compatibility.

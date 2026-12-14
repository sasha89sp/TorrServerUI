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
Располагается рядом с `TorrServerUI.exe` на Windows, в `~/Library/Application Support/TorrServerUI` на macOS, в директории данных приложения на Android (либо по пути `--data-dir`):

```text
UserData/
├── settings.json           # schema_version = 2, revision: u64, atomic .tmp + rename, extra flatten
├── app_data.db             # SQLite WAL, busy_timeout = 5000, user_version = 2
├── secrets.enc             # Зашифрованные секреты (DPAPI/Keychain или Мастер-пароль)
├── crash.log               # Отчёты паник с backtrace
├── Logs/
│   └── torrserver-ui.log   # Ротация при достижении 1 МБ
├── Exports/                # Экспорт .json, .m3u, профайлер, Markdown-снимки
├── Backups/                # До 3 ротируемых копий БД через VACUUM INTO
├── Downloads/              # Офлайн-загрузки (MatriX .part / aria2c)
├── vpn/                    # Рабочий каталог локального SOCKS5-прокси AmneziaWG
├── modules/                # Внешние плагины и aria2/ (aria2c)
└── torrserver/
    ├── ts_cache/
    ├── playlists/
    ├── torrents/
    ├── posters/            # Кеш метаданных и постеров (TTL 7 дней)
    └── webview2/           # Профиль Edge WebView2
```

## 4. Схема SQLite (`app_data.db`, `PRAGMA user_version = 2`)
- `kv_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL)`
- `workspace_presets(id TEXT PRIMARY KEY, name TEXT NOT NULL, layout_json TEXT NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL)`
- `torrents_notes(hash TEXT PRIMARY KEY, note TEXT NOT NULL, watched_files_json TEXT NOT NULL, updated_at INTEGER NOT NULL)`
- `playlists(id TEXT PRIMARY KEY, name TEXT NOT NULL, is_system INTEGER NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL)` — системные *Мой* (`mine`), *Общее* (`shared`) и пользовательские плейлисты.
- `playlist_torrents(playlist_id TEXT NOT NULL, torrent_hash TEXT NOT NULL, added_at INTEGER NOT NULL, PRIMARY KEY (playlist_id, torrent_hash))` — связь M:N между плейлистами и раздачами.
- `offline_downloads(id TEXT PRIMARY KEY, torrent_hash TEXT NOT NULL, torrent_title TEXT NOT NULL, file_id INTEGER NOT NULL, file_name TEXT NOT NULL, save_path TEXT NOT NULL, size_bytes INTEGER NOT NULL, downloaded_bytes INTEGER NOT NULL, status TEXT NOT NULL, backend TEXT NOT NULL, watched INTEGER NOT NULL, error_message TEXT NOT NULL, updated_at INTEGER NOT NULL)`

При штатном завершении вызывается `PRAGMA wal_checkpoint(TRUNCATE)`, а также гарантированно останавливаются AmneziaWG-прокси, On-Demand `aria2c`, Wake Lock и Android Foreground Service. В режиме Read-Only Fallback база открывается с `?immutable=1`.

## 5. Сборка и платформенные возможности (`PlatformCapabilities`)
- **Windows x64 Portable (`x86_64-pc-windows-msvc`):** `-C target-feature=+crt-static -C link-arg=/STACK:8388608`, `PerMonitorV2` DPI manifest, PE `MZ`-проверка при установке MatriX, DPAPI, Win32 Wake Lock, Edge WebView2 (`--proxy-server`).
- **macOS:** `~/Library/Application Support/TorrServerUI`, `LaunchAgent` plist, Keychain (`security`), `caffeinate` Wake Lock, `IINA`/`MPV`/`VLC`, `open -R`, `chmod +x`, плавные скругления в `Theme`.
- **Android / Mobile:** компактная верхняя шапка (`MobileHeader`), нижняя навигация, Android Foreground Service hook, `AudioFocus`/`BECOMING_NOISY`/`MediaSession` для музыки, скрытие неподдерживаемых десктопных настроек и `aria2c`.
- Профиль `release`: `lto = "thin"`, `codegen-units = 1`, `strip = true`, `opt-level = "s"`.

## 6. Подсистема «Моя волна (музыка)» (Часть 1 из 6)
- **Домен (`torrserver-core`):** `music.rs` (настройки `MusicSettings`, флаги мини-плееров, фильтры жанров/поджанров/языка/эпохи, модели треков, чартов и релизов), `music_filter.rs` (отсев аудиокниг/подкастов/видео, парсинг `Artist - Title`), `music_query.rs` (умный планировщик запросов по вкусам, полураспад давности, похожие артисты, антиповтор 30 треков и лимит 2 трека артиста подряд).
- **Инфраструктура (`torrserver-infra`):**
  - `db_music.rs` + `db_music_sync.rs`: таблицы `music_tastes` и `music_tracks` в `app_data.db` (идемпотентные колонки формата/битрейта/частоты/разрядности/ReplayGain) и путь-независимый WebDAV-обмен `music_sync.json` (сохраняет локальные `saved_path` при слиянии).
  - `music_tags.rs`: декодирование тегов, длительности, качества, ReplayGain и встроенных обложек через `lofty` + автоисправление `Windows-1251 → UTF-8` (`encoding_rs`).
  - `music_charts.rs`: бесключевой каскад обложек (`Deezer → iTunes → MusicBrainz`), чарты («Топ»: Deezer / Apple Music RSS) и похожие исполнители (`Deezer Related` / `MusicBrainz`).
  - `music_radio.rs`: извлечение треков, отменяемая HTTP-буферизация в `UserData/torrserver/music_cache/` и сохранение в `UserData/Downloads/Music/`.
- **Платформа (`torrserver-platform`):**
  - `audio_player.rs` + `audio_player_desktop.rs`: выделенный аудиопоток `"asrx-audio"` на `rodio` 0.20 (`symphonia-all`), поддержка `ReplayGain`, `try_seek`, автопереключение на новый аудиовыход ОС (`cpal::default_output_device`).
  - `media_controls.rs`: мультимедийные клавиши и метаданные ОС через `souvlaki` (Windows SMTC по `HWND`, macOS Now Playing, Linux MPRIS).
  - `android_audio.rs` + `AndroidMusicPlayer.kt`: системный `MediaPlayer`, `AudioManager` AudioFocus/ducking, `ACTION_AUDIO_BECOMING_NOISY`, `MediaSession` и синхронизация уведомления в `TorrServerForegroundService`.
- **Приложение (`torrserver-app`):** `music_state.rs`, `music_wave.rs` (500 мс мониторинг, pre-buffer за 15–20 с, автопропуск при застое >10 с, лимит 1–2 активных торрентов в MatriX RAM), `music_discovery.rs`, `music_explore.rs` (Топ и Поиск с раскрытием треков), `music_media.rs` (теги/обложки/ТВ/OS Media/WebDAV), `music_actions.rs`, `music_bridge.rs`, `music_bridge_wire.rs`.


# ARCHITECTURE.md — Архитектура TorrServerUI

## 1. Слоистая архитектура (Cargo Workspace)
Однонаправленный граф зависимостей: `ui` ← `app` → `core`, `infra`, `platform`, `rqbit`.

| Крейт | Путь | Ответственность | Привязка к ОС |
| --- | --- | --- | --- |
| `torrserver-core` | `crates/core` | Чистая бизнес-логика, модели, state-машины, шина событий, парсинг тегов качества/кодеков, слияние настроек (`revision`), локализация `ru`/`en`, реестр модулей (`AppModule`, `ModuleRegistry`), трейт и реестр статистики хранилища (`StorageStatsProvider`, `StorageStatsRegistry`). | 0% |
| `torrserver-infra` | `crates/infra` | SQLite (`app_data.db`, WAL, `VACUUM INTO`), атомарный `settings.json`, автомиграция `UserData/`, логирование с ротацией 1 МБ, паник-хук `crash.log`, WebDAV, шифрование, HTTP-клиенты TorrServer и трекеров, провайдеры статистики хранилища, LAN-мост `/offline/<id>` + `/music/<id>`. | 0% (пути через `platform`) |
| `torrserver-platform` | `crates/platform` | Единственный ОС-зависимый слой: пути `UserData/`, проверка прав записи, системная тема и акцент, Single Instance, трей, автозапуск, DPAPI/Keychain/Keystore, `WM_DROPFILES`, приоритет, поиск плееров, `wry`, метрики процесса, проверка Wi-Fi сети Android (`ConnectivityManager`). | 100% |
| `torrserver-rqbit` | `crates/rqbit` | Изолированный встроенный BitTorrent-движок на `librqbit = "=9.1.0"` (`default-features = false, features = ["rust-tls"]`): On-Demand `Session` (автовыключение через 45 с простоя), выборочная загрузка (`only_files`), сидирование, fastresume, DHT/PEX/UPnP и живые лимиты скорости. | 0% |
| `torrserver-ui` | `crates/ui` | Исключительно `.slint`-файлы, дизайн-токены (`Theme`), локализованные строки (`Strings`), векторные SVG-иконки. Бизнес-логика отсутствует. | 0% |
| `torrserver-app` | `crates/app` | Бинарник `AsrX`: `main.rs`, CLI-парсер, стек 8 МБ + Per-Monitor V2 DPI-манифест, фоновый рантайм `tokio`, ViewModel/Adapter-мост к Slint UI. | Bootstrap |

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
├── Downloads/              # Офлайн-загрузки (librqbit / aria2c / MatriX)
│   └── Music/              # Сохранённые треки (<torrent_subdir>/<original_name> для валидного хэша)
├── rqbit_state/            # Fastresume и состояние On-Demand сессии librqbit
├── vpn/                    # Рабочий каталог локального SOCKS5-прокси AmneziaWG
├── tor/                    # Изолированное хранилище встроенного Tor arti-client (state/, cache/)
├── Updates/                # Скачанные и проверенные по SHA-256 обновления AsrX (2-шаговый апдейтер)
├── modules/                # Внешние плагины и aria2/ (aria2c)
└── torrserver/
    ├── ts_cache/
    ├── playlists/
    ├── torrents/
    ├── torrents_meta/      # Кеш оригинальных .torrent (<hash>.torrent) для быстрого сидирования
    ├── music_cache/        # Временный аудиокэш буферизации «Моей волны»
    ├── posters/            # Кеш метаданных и постеров (TTL 7–14 дней)
    └── webview2/           # Профиль Edge WebView2
```

## 4. Схема SQLite (`app_data.db`, `PRAGMA user_version = 2`)
- `kv_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL)`
- `workspace_presets(id TEXT PRIMARY KEY, name TEXT NOT NULL, layout_json TEXT NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL)`
- `torrents_notes(hash TEXT PRIMARY KEY, note TEXT NOT NULL, watched_files_json TEXT NOT NULL, updated_at INTEGER NOT NULL)`
- `playlists(id TEXT PRIMARY KEY, name TEXT NOT NULL, is_system INTEGER NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL)` — системные *Мой* (`mine`), *Общее* (`shared`) и пользовательские плейлисты.
- `playlist_torrents(playlist_id TEXT NOT NULL, torrent_hash TEXT NOT NULL, added_at INTEGER NOT NULL, PRIMARY KEY (playlist_id, torrent_hash))` — связь M:N между плейлистами и раздачами.
- `offline_downloads(id TEXT PRIMARY KEY, torrent_hash TEXT NOT NULL, torrent_title TEXT NOT NULL, file_id INTEGER NOT NULL, file_name TEXT NOT NULL, save_path TEXT NOT NULL, size_bytes INTEGER NOT NULL, downloaded_bytes INTEGER NOT NULL, status TEXT NOT NULL, backend TEXT NOT NULL, watched INTEGER NOT NULL, error_message TEXT NOT NULL, updated_at INTEGER NOT NULL)`

При штатном завершении и перед применением обновления вызывается `PRAGMA wal_checkpoint(TRUNCATE)`, а также гарантированно останавливаются все прокси-движки (внешний AmneziaWG, встроенный Rust AmneziaWG и On-Demand Tor `arti-client`), On-Demand `librqbit`, `aria2c`, LAN-мост, аудиоплеер, локальный `TorrServer MatriX`, Wake Lock и Android Foreground Service. В режиме Read-Only Fallback база открывается с `?immutable=1`.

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

## 7. Единый движок загрузок (`librqbit`), единое сидирование и Хранилище (Часть 2 из 6)
- **Изолированный 6-й крейт `torrserver-rqbit` (`crates/rqbit`):**
  - Инкапсулирует `librqbit = "=9.1.0"` (`default-features = false, features = ["rust-tls"]`, без `http-api`/`webui`) под дефолтной фичей `engine`, не загрязняя `core` и `infra`.
  - `lib.rs` (типы конфигурации, статуса, метрик и снимков сессии), `manager.rs` (ленивый запуск `Session`, выборочное добавление `only_files`, опрос прогресса и сидирования) и `control.rs` (пауза/возобновление, `remove_task_keep_files`, живые лимиты скорости, автопауза на стриминге и автоматическое завершение `Session` через 45 с простоя).
- **Единое сидирование и защита файлов (`crates/app/src/{downloads_rqbit,downloads_rqbit_seeding,downloads_worker}.rs`):**
  - Общий цикл управляет загрузкой и раздачей фильмов, сериалов и сохранённых треков «Моей волны» (`MusicTrack`), проверяет наличие файлов на диске перед раздачей и на фоновом тике (`sweep_deleted_seeding_files`), соблюдает лимиты скорости, 5 режимов автостопа (`Off` / `Ratio1` / `Ratio2` / `TimedHours` / `UntilExit`), автопаузу при видеостриминге и Android Wi-Fi-only (`ConnectivityManager::isOnUnmeteredWifi()`).
  - При сохранении треков `music_radio.rs` использует хэш-совместимую структуру `UserData/Downloads/Music/<torrent_subdir>/<original_torrent_file_name>`, а `.torrent` кешируются в `UserData/torrserver/torrents_meta/`.
- **Безопасный `LAN HTTP` (`/offline/<id>` + `/music/<id>`) и расширяемое «Хранилище и очистка»:**
  - `lan_bridge.rs` / `lan_bridge_conn.rs` обслуживают `/music/<id>/...` строго по белому списку ID сохранённых треков из SQLite с полной поддержкой `HTTP Range` (`206 Partial Content`).
  - `crates/core/src/storage_stats.rs` определяет расширяемый контракт `StorageStatsProvider` + `StorageStatsRegistry`, а `crates/infra/src/storage_providers.rs` регистрирует провайдеры *Фильмы и сериалы*, *Сохранённая музыка* и *Временный кэш и бэкапы* с отображением через `storage_manager_card.slint`.

## 8. Гибридный обход блокировок (`VpnBackend`), зеркала, 2-шаговый апдейтер и «Благодарности» (Часть 3 из 6)
- **Доменный слой (`torrserver-core`):**
  - `vpn_types.rs`: типы `VpnBackendKind` (`External` / `EmbeddedRust` / `Auto`), `TorSettings` (`enabled`, `bridges`, `bridge_lines()`), `VpnStatus` и детектор AWG 2.0+ (`uses_awg_v2_extensions`).
  - `mirrors.rs`: `parse_mirror_list`, дефолтные резервные цепочки зеркал RuTor / RuTracker / JacRed, константа `RUTRACKER_ONION_MIRROR` и помощник `is_onion_host`.
  - `credits.rs`: статический реестр `OPEN_SOURCE_CREDITS` (9 ключевых Open Source проектов, лицензии, роли и URL).
- **Инфраструктура (`torrserver-infra`):**
  - `vpn/{mod,socks5,awg_obfs,external_awg,embedded_awg,embedded_awg_stack,embedded_tor}.rs`: единый трейт `VpnBackend` с 3 реализациями (`ExternalAwgBackend`, `EmbeddedRustAwgBackend` на `boringtun 0.7.1` + `smoltcp 0.12.0` под фичей `embedded-awg`, и On-Demand `EmbeddedTorBackend` на `arti-client 0.26.0` с `onion-service-client`/`bridge-client`/`pt-client` под фичей `embedded-tor`), общий локальный `socks5h://` сервер и AWG 2.0+ автофолбэк.
  - `vpn_proxy.rs`: оркестратор `HybridVpnManager`, держащий активный AWG-движок и On-Demand Tor-клиент с единым `shutdown_all()`.
  - `app_updater.rs`: 2-шаговый безопасный апдейтер с обязательной проверкой `SHA-256` по `checksums.txt`, прямым переименованием `.exe` → `.old.exe` на Windows (без `.bat`) и очисткой старых `.old.exe`/`.exe.old` при запуске.
- **Приложение и UI (`torrserver-app`, `torrserver-ui`):**
  - `vpn_failover.rs`: гибридная цепочка отказоустойчивости (`Direct → AmneziaWG → Embedded Tor` + прямой маршрут `.onion → Tor`) для поиска, `.torrent`, метаданных и встроенного браузера (никогда не затрагивает MatriX и `librqbit`/`aria2c`).
  - `vpn_bridge.rs` + `vpn_warp.rs`: выбор движка AmneziaWG, управление встроенным Tor и мостами, импорт конфигов и подбор WARP IP.
  - `app_updater_bridge.rs` + `app_updater_apply.rs`: Шаг 1 скачивания в `UserData/Updates/`, Шаг 2 явного применения (бэкап + чистая остановка всех движков + WAL truncate + замена) и привязка `AboutCreditsCard` (`about_credits_card.slint`) и `TorSettingsSection` (`tor_settings_section.slint`).

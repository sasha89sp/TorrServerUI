# ARCHITECTURE.md — Архитектура TorrServerUI

## 1. Слоистая архитектура (Cargo Workspace)
Однонаправленный граф зависимостей: `ui` ← `app` → `core`, `infra`, `platform`, `rqbit`, `asrx-p2p`.

| Крейт | Путь | Ответственность | Привязка к ОС |
| --- | --- | --- | --- |
| `torrserver-core` | `crates/core` | Чистая бизнес-логика, модели, state-машины, шина событий, парсинг тегов качества/кодеков, слияние настроек (`revision`), локализация `ru`/`en`, реестр модулей (`AppModule`, `ModuleRegistry`), трейт и реестр статистики хранилища (`StorageStatsProvider`, `StorageStatsRegistry`). | 0% |
| `torrserver-infra` | `crates/infra` | SQLite (`app_data.db`, WAL, `VACUUM INTO`), атомарный `settings.json`, автомиграция `UserData/`, логирование с ротацией 10 МБ × 5 архивов, паник-хук `crash.log`, WebDAV, шифрование, HTTP-клиенты TorrServer и трекеров, провайдеры статистики хранилища, LAN-мост `/offline/<id>` + `/music/<id>`. | 0% (пути через `platform`) |
| `torrserver-platform` | `crates/platform` | Единственный ОС-зависимый слой: пути `UserData/`, проверка прав записи, системная тема и акцент, Single Instance, трей, автозапуск, DPAPI/Keychain/Keystore, `WM_DROPFILES`, приоритет, поиск плееров, `wry`, метрики процесса, проверка Wi-Fi сети Android (`ConnectivityManager`). | 100% |
| `torrserver-rqbit` | `crates/rqbit` | Изолированный встроенный BitTorrent-движок на `librqbit = "=9.1.0"` (`default-features = false, features = ["rust-tls"]`): On-Demand `Session` (автовыключение через 45 с простоя), выборочная загрузка (`only_files`), сидирование, fastresume, DHT/PEX/UPnP и живые лимиты скорости. | 0% |
| `asrx-p2p` | `crates/asrx-p2p` | Изолированный 7-й крейт P2P-сообщества и офлайн-индекса (фича `p2p-community` в `app`): `storage` (`chat.db` + изолированная `torrents_index.db` + карантин + `index_builder`), контракты `network`, `updater` (M-of-N Ed25519 кворум) и `ui_bridge`. 0% DPAPI/реестра/Slint. | 0% |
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
├── settings.json           # schema_version = 2, revision: u64, секции portable/device_local (совместим с плоским v2)
├── design.json             # Argus Studio: 6 тем, 18 px-ползунков, GridMode, капсулы, декораторы (atomic .tmp + rename)
├── layout.json             # 5 профилей устройств, 7 зон, diff-переопределения вкладок, is_new миграция (atomic)
├── app_data.db             # SQLite WAL, busy_timeout = 5000, user_version = 2 (медиатека и плейлисты)
├── secrets.enc             # Зашифрованные секреты (DPAPI/Keychain или Мастер-пароль)
├── crash.log               # Отчёты паник с backtrace
├── Logs/
│   └── torrserver-ui.log   # Ротация при достижении 10 МБ (до 5 архивов .log.1..5)
├── Exports/                # Экспорт .json, .m3u, профайлер, Markdown-снимки
├── Backups/                # До 3 ротируемых копий БД через VACUUM INTO
├── Downloads/              # Офлайн-загрузки (librqbit / aria2c / MatriX)
│   └── Music/              # Сохранённые треки (<torrent_subdir>/<original_name> для валидного хэша)
├── rqbit_state/            # Fastresume и состояние On-Demand сессии librqbit
├── vpn/                    # Рабочий каталог локального SOCKS5-прокси AmneziaWG
├── tor/                    # Изолированное хранилище встроенного Tor arti-client (state/, cache/)
├── p2p/                    # Портативное хранилище asrx-p2p (без DPAPI и системного реестра)
│   ├── chat.db             # SQLite WAL + FTS5 (7 таблиц, XChaCha20Poly1305 room keys)
│   ├── torrents_index.db   # Строго изолированный FTS5 офлайн-индекс (текст + magnet, без картинок)
│   ├── blobs/              # Кэш P2P-вложений (управляется через «Хранилище и очистка»)
│   ├── exports/            # JSONL-экспорты истории и компактный зашифрованный авто-бэкап
│   ├── device_identity.enc # Локальный ключ устройства (НЕ синхронизируется по WebDAV)
│   └── bootstrap_cache.json# Проверенный M-of-N кворумный кэш bootstrap.json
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

## 9. Крейт `asrx-p2p`: локальное хранилище, офлайн-индекс и M-of-N кворум (Часть 4 из 6 — Фаза 2)
- **Строгая 4-слойная архитектура внутри `crates/asrx-p2p` (фича `p2p-community` в `crates/app`):**
  1. **`storage/` (0% зависимости от сети и Slint):**
     - `db.rs` + `history.rs` + `history_rows.rs`: `ChatDb` (`chat.db`, WAL, `busy_timeout = 5000`, `user_version = 1`), 7 таблиц (`messages` + `messages_fts`, `catalog_items` + `catalog_fts`, `bookmarks`, `outgoing_queue`, `peers`, `rooms`, `attachments`), HLC-сортировка, дедупликация по `id`, авто-извлечение закладок, pure-Rust шифрование `rooms.encrypted_room_key` (`Argon2id` + `XChaCha20Poly1305` с AAD `room_id:epoch`).
     - `queue.rs`: `OutgoingQueueStore` (`pending → sent → delivered`), backoff `5с → 30с → 5м → 1ч → 24ч`, автоочистка через 30 дней.
     - `export.rs`: `ExportService` (атомарный экспорт JSONL + опциональный prune с сохранением `is_pinned = 1`, компактный зашифрованный авто-бэкап `postcard + zstd + XChaCha20Poly1305`).
     - `index.rs` + `index_sync.rs` + `index_quarantine.rs` + `builder.rs` + `bin/index_builder.rs`: строго изолированная `torrents_index.db` (WAL + FTS5, без постеров), снапшоты `torrents_index.db.zst` с проверкой `BLAKE3`, инкрементальные дельты, опциональные паки трекеров, карантин `pending_torrents` / `pending_votes` (3 независимых пира + Web of Trust) и CLI-сборщик `index_builder` (JacRed FileDB, CSV/TSV, XML).
     - Провайдеры `ChatDbStorageProvider`, `TorrentIndexStorageProvider` и `P2pBlobsStorageProvider`, реализующие `torrserver_core::StorageStatsProvider`.
  2. **`network/` (0% зависимости от Slint):** публичные контракты `P2pNetwork`, `WireEnvelope`, `WirePayload`, `NetworkCommand`, `NetworkEvent`, `P2pRuntimePolicy` (Эко-режим по умолчанию OFF + Android Wi-Fi/батарея) и портативный `LocalDeviceIdentity` с детектором конфликта `session_nonce`.
  3. **`updater/`:** `BootstrapConfig`, `DynamicConfig`, `IndexSnapshotManifest`, `IndexDeltaManifest`, `QuorumVerifier` (строгая проверка M-of-N Ed25519 + защита от rollback `epoch` + кэш `bootstrap_cache.json`), контракты `BootstrapFetcher` и `IndexSyncService`.
  4. **`ui_bridge/`:** `P2pStatusView`, `P2pUiCommand`, `P2pUiEvent`, `P2pUiSink`, `P2pBridgeHandle` (`tokio::sync::mpsc`) и `FallbackSearchBridge`.
- **Интеграция в хост `crates/app` (`p2p_bridge.rs`):**
  - `AppController.p2p: Arc<P2pContext>` лениво открывает `UserData/p2p/torrents_index.db` только при наличии файла и запросе (0 RAM/CPU в простое).
  - При пустой онлайн-выдаче `search_bridge.rs` (видео/общий поиск) и `music_discovery.rs` / `music_explore.rs` («Моя волна») автоматически обращаются к локальному FTS5-индексу.
  - `downloads_aria2_helpers.rs` и `downloads_actions.rs` добавляют категории `chat.db`, `torrents_index.db` и очищаемый `p2p_blobs` в единый экран «Хранилище и очистка».

## 10. Сетевой слой `asrx-p2p/src/network/` (Часть 5 из 6 — Фаза 2)
- **Изоляция и инварианты:** весь каталог `crates/asrx-p2p/src/network/` полностью изолирован от `Slint`, Windows DPAPI и системного реестра; использует только `Result` (`P2pResult<T>`) без паник и держит каждый модуль в пределах `<= 450` строк.
- **Протоколы ALPN и транспорт:**
  - `endpoint.rs`: `P2pEndpoint` поверх `iroh >= 1.0.3` (`presets::N0`), постоянный `SecretKey`, кастомные relay URL из `DynamicConfig`, `relay-only` (`.clear_ip_transports()`), `MemoryLookup` для ручных `IP:port` и прямые соединения с `DirectMessageHandler` (`ALPN_DIRECT`, возврат `AckKind::Delivered`).
  - `gossip.rs`: `GossipService` поверх `iroh-gossip = "0.103"` (`max_message_size = 64 KiB`, разреженный меш `D = 6..=8`, детерминированные топики комнат).
  - `discovery.rs`: 3-уровневое обнаружение (`MemoryLookup` контактов → подписанные LAN UDP-мультикаст маяки `239.255.77.77:41955`, отключаемые в `relay-only` → `iroh` DHT/Pkarr и relay).
- **Идентичность, география, безопасность и Web of Trust:**
  - `identity.rs`: портативное хранилище ключей (`Argon2id` + `XChaCha20Poly1305`), BIP39 12/24-словные seed-фразы (`bip39 = "2.1"`), экспорт/импорт зашифрованных бэкапов с `IdentityWarning::MultiDeviceEndpointConflict` и детектором `session_nonce`.
  - `geo.rs` + `geo_data.rs`: встроенный каталог стран/городов, `BLAKE3("geo:<cc>:<city>")` / `BLAKE3("geo:<cc>:general")` + `#shard_index`, подсказка при `< 5` пирах, авто-шардинг `500..=1000` (обычный) и `2000..=3000` (`slow_mode`).
  - `protocol.rs` + `protocol_packets.rs`: версионированный (`u8`) проводной формат и 18 типов пакетов (`postcard`), лимиты `64 KiB` gossip и `5 KB` / `8 KB` превью.
  - `security.rs` + `antispam.rs`: E2EE `XChaCha20Poly1305` (24-байтовый nonce + `key_epoch` AAD), защита HLC `> +5 мин`, `InviteTicket`, мульти-админная ротация ключей (`ban_and_rotate_key`, `KeyRequest`/`KeyGrant`, `AdminUpdate`) и `RoomAntiSpamGuard` (`slow_mode`, `max_msg_chars`, `ban_list`, BLAKE3 micro-PoW для новичков `< 24ч`).
  - `voting.rs`: `VoteGuard` + `WebOfTrust` (обязательный BLAKE3 PoW, веса `1.0/0.5/0.3/0.1`, потолок неизвестных `0.5`, штраф `< 7д` `0.25x`, порог `4.0` + 64-hex `content_blake3_hash` для `Software`, мгновенная `EmergencyBlockedMalware` при `ReportMalware`).
- **Синхронизация и файловый обмен:**
  - `sync.rs`: `GroupSyncHandler` / `GroupSyncClient` по `ALPN_SYNC` (Anti-Entropy с 2–3 соседями и дельта-выборка) + `CatalogSnapshotVerifier` (приём только по M-of-N кворуму или консенсусу `>= 3..=5` независимых пиров с дозапросом дельты `since_hlc`).
  - `files.rs` + `files_tft.rs`: прямой QUIC `ALPN_FILES` (вне gossip), `BLAKE3`-чанки, докачка `ChunkBitmap`, `FileTicket`, превью `<= 5 KB`, обязательное сидирование с проверкой `P2pRuntimePolicy`, `ChunkChallenge`/`ChunkProof` и `TitForTatScheduler` (`32 KiB/s` для фрирайдеров).
- **Тестовое покрытие:** `network_unit_tests.rs`, `network_geo_files_tests.rs` и 2-узловые живые интеграционные тесты `iroh` в `network_iroh_integration.rs`.

## 11. Единый апдейтер, политика хранения, мост `ui_bridge` и UI «Сообщество» (Часть 6 из 6 — финал Фазы 2)
- **Единый `updater/` (`crates/asrx-p2p/src/updater/` + `crates/app/src/p2p_updater_host.rs`):**
  - `manifests.rs` + `quorum.rs` + `cold_start.rs`: M-of-N Ed25519 кворум для `bootstrap.json`, `DynamicConfig`, `IndexSnapshotManifest`, `IndexDeltaManifest`, `AppUpdateManifest`, топика `system_updates_topic()` и `RotationEpochConsensus`.
  - Цепочка холодного старта: редактируемый GitHub/зеркала (`bootstrap.json`) → DoH DNS TXT → локальный `UserData/p2p/bootstrap_cache.json`, с опциональным фолбэком через `VpnBackend` (`AmneziaWG` / встроенный `Tor`) и без жёстко зашитых единственных URL.
  - Волновое P2P-обновление бинарника и индекса: строгий anti-rollback по `version`/`epoch`, приоритет загрузки P2P (`ALPN_FILES`) с проверкой `BLAKE3` → фолбэк на GitHub Releases (`SHA-256`), и только 2-шаговое ручное применение пользователем после бэкапа и чистой остановки всех движков.
- **Политика очистки `retention.rs` + `retention_helpers.rs` (`crates/asrx-p2p/src/storage/`):**
  - TTL **90 дней** для обычных групповых комнат и `0` (бессрочно) для `Direct1to1`, `PublicChannel` (гео-чаты) и `CatalogRoom`.
  - Автоматическая защита `UntouchableSet` (`is_pinned`, `magnet:`, `FileTicket`, активные закладки и записи таблицы `rooms`) с сохранением `magnet:`-ссылок при очистке текста (`preserve_magnet_and_tickets`).
  - LRU-кэш вложений в `UserData/p2p/blobs/` с порогом по умолчанию `5 ГиБ` и жёстким минимумом `1 ГиБ` (`MIN_BLOB_CACHE_BYTES`), безопасная очистка `clear_evictable_blobs_safe` для единого экрана «Хранилище и очистка» и суточный `VACUUM`.
- **Неблокирующий мост `ui_bridge/` и оркестрация в `crates/app`:**
  - `commands.rs`, `worker.rs`, `worker_state.rs`, `worker_rooms.rs`, `worker_ops.rs`, `worker_ops_extra.rs`: выделенный OS-поток `"p2p-worker"` с внутренним однопоточным runtime и `mpsc`-каналами (`P2pBridgeHandle`).
  - **Эко-режим по умолчанию OFF:** при старте `P2pContext` не открывает ни одного сокета `iroh`, потребляя 0 МБ сетевого стека и 0% CPU до явного включения пользователем.
  - `p2p_ui_sink.rs` (`SlintP2pSink`), `p2p_ui_bridge.rs`, `p2p_ui_community.rs`, `p2p_bridge.rs`: проецирование событий через `slint::invoke_from_event_loop` в `P2pState` (`p2p_state.slint`), экспорт/импорт BIP39 seed-фраз и `.axid`-бэкапов, защита от конфликта устройств и чистая остановка `P2pContext::shutdown()` при выходе/обновлении.
- **UI «Сообщество» (`crates/ui`) и финализация:**
  - Единственный новый пункт в боковой/нижней навигации `Сообщество` (`tab-index = 9`), `community_view.slint` + `community_tabs.slint` (4 вкладки: *Мои чаты*, *Рядом и Гео*, *Поиск в каталоге*, *Узел P2P* с виртуализованными `ListView`) и прямая передача `magnet:` в `DownloadBackend` / `TorrServer MatriX`.
  - Карточка настроек `p2p_settings_card.slint` (Эко-режим, `relay-only`, ручной `IP:port`, BIP39/бэкап, TTL 90 дн. и LRU-лимит кэша вложений), расширенный `OPEN_SOURCE_CREDITS` (13 проектов, включая `iroh`, `argon2`, `chacha20poly1305`, `blake3`, `bip39`, `postcard`, `zstd`) в `credits.rs` и 10 МБ × 5 ротация логов в `logging.rs`.
- **Тестовое покрытие Части 6:** `part6_dod_tests.rs`, `part6_retention_dod_tests.rs` и `part6_network_dod_tests.rs` (холодный старт, кворум и anti-rollback, TTL/Untouchables/LRU >= 1 GiB/VACUUM, Эко-режим 0 сокетов → включение → shutdown, офлайн-очередь DM, PoW-голосование и конфликт портативной идентичности).

## 12. Разделение поиска, универсальный Share, счётчик VPN-трафика и полировка «Моей волны»
- **Счётчик VPN-трафика поиска (`crates/core/src/vpn_traffic.rs`, `vpn_bridge.rs`):** атомарный учёт байт по запросам, реально проходящим через `AmneziaWG` или встроенный `Tor`, с помесячной статистикой (`YYYY-MM`) в `settings.json`.
- **Бэкап исходного кода (`crates/infra/src/github_source_backup.rs`, `local_backup.rs`, `webdav.rs`):** загрузка ZIP-архива репозитория GitHub в `asrx_source.zip` с включением в `manifest.json` и синхронизацией WebDAV; UI-переключатель разблокируется 5 нажатиями на версию.
- **Шеринг (`crates/app/src/share_bridge.rs`, `crates/platform/src/android_share.rs`, `ShareHelper.kt`, `share_state.slint`, `share_modal.slint`):** на Android вызывает `Intent(ACTION_SEND)` через JNI, на ПК — `ShareModal` (Telegram, карточка, Magnet, LAN HTTP URL).
- **Разделение поиска по вкладкам (`crates/core/src/downloads_search.rs`, `crates/app/src/{search_bridge,downloads_search_bridge,downloads_worker,downloads_rqbit,downloads_aria2}.rs`, `downloads_search_state.slint`, `downloads_search_panel.slint`):** `SearchState` жёстко фильтрует выдачу только до фильмов и сериалов (`All / Movies / Series`), а `DownloadsSearchState` внутри «Загрузки (Офлайн)» выполняет универсальный поиск по всем категориям с поддержкой прямой загрузки целой папки/раздачи (`file_id == 0`).
- **Музыкальные улучшения (`music.rs`, `downloads_rqbit_seeding.rs`, `lan_bridge_app.rs`, `music_mini_player.slint`, `music_sidebar_player.slint`, `music_settings_card.slint`, `music_library_tab.slint`):** бейджи качества аудио с Hi-Res подсветкой в мини-плеерах, настройка `auto_seed_saved_tracks` (выкл по умолчанию) и кнопка массовой раздачи «Раздавать все сохранённые».




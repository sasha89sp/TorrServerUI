# ATLAS.md — Карта файлов репозитория TorrServerUI

## Документация и CI/CD
- `AGENTS.md` — регламент разработки, лимиты размера файлов и правила коммитов.
- `SPEC.md` — полная функциональная спецификация модулей TorrServerUI.
- `ARCHITECTURE.md` — слоистая архитектура, потоки, схема SQLite и структура `UserData/`.
- `DESIGN_SYSTEM.md` — токены Windows 11 Fluent Design и адаптивность Slint UI.
- `ATLAS.md` — актуальная карта файлов репозитория.
- `DECISIONS.md` — журнал архитектурных решений (ADR) и реестр крейтов.
- `HANDOFF.yaml` — статус этапов сборки и точный следующий шаг.
- `BUGS.md` — известные ограничения ОС и среды.
- `CHANGELOG.md` — история версий (встраивается в бинарник через `include_str!`).
- `Cargo.toml` — корневой манифест Cargo workspace (5 крейтов, профиль `release`).
- `.github/workflows/build-windows.yml` — автосборка Windows x64 portable (`TorrServerUI-win-x64-portable.zip`).

## Слой `core` (`crates/core` — 0% привязки к ОС)
- `crates/core/Cargo.toml` — манифест крейта `torrserver-core`.
- `crates/core/src/lib.rs` — публичные реэкспорты доменного слоя.
- `crates/core/src/settings.rs` — `AppSettings` (`schema_version = 2`, `revision`, `extra`, `EngineSettings`, `PlayerSettings`, `SearchSettings`, `WebDavSettings`, `WorkspaceSettings`, `update_repo`), валидация версии и слияние.
- `crates/core/src/models.rs` — доменные модели раздач, файлов, пиров, пресетов, `LayoutMode` и парсер тегов качества/кодеков.
- `crates/core/src/torrents_logic.rs` — нормализация magnet/infohash, восстановление трекеров, извлечение magnet из буфера, фильтры, сортировка, форматы байтов/скорости.
- `crates/core/src/metadata.rs` — модели каскада метаданных (`TorrentMetadata`, `FrameItem`, `TorrentDetailsData`), 16-точечный буфер `SpeedHistory`, нормализация названия (`clean_media_title`) и детектор кодеков файлов (`detect_file_codec`).
- `crates/core/src/search.rs` — модели поиска (`SearchProvider`, `SearchResult`, фильтры качества/провайдера, сортировка), парсер размеров (`parse_human_size`) и дедупликация результатов (infohash + нормализованное название).
- `crates/core/src/history.rs` — доменная модель истории просмотров и избранного (`HistoryStore`, `HistoryEntry`, лимит 200 записей с сохранением избранных).
- `crates/core/src/sync.rs` — модели WebDAV (`WebDavProvider`, `BackupSchedule`, `WebDavSettings`), Workspace (`WorkspaceSettings`, `WorkspaceLayoutPayload`, дефолтные пресеты), `SecretBundle`, `DbConflictResolution` и сравнение SemVer (`is_newer_version`).
- `crates/core/src/diagnostics.rs` — модели самопроверки (`SelfCheckItem`), профайлера (`ProfilerSample`), статуса `crash.log`, обновлений (`AppUpdateInfo`), генератор Markdown-снимка без секретов (`build_ai_markdown_snapshot`) и фильтрация логов.
- `crates/core/src/events.rs` — потокобезопасная шина событий `EventBus`.
- `crates/core/src/modules.rs` — трейт `AppModule` и реестр модулей `ModuleRegistry` (встроенные + внешние `.exe`).
- `crates/core/src/i18n/mod.rs` — определение `StringsBundle` и маршрутизатор локализации `strings_for`.
- `crates/core/src/i18n/ru.rs` — русская локализация (`StringsBundle`, все этапы 0–7).
- `crates/core/src/i18n/en.rs` — английская локализация (`StringsBundle`, все этапы 0–7).

## Слой `platform` (`crates/platform` — 100% ОС-абстракция)
- `crates/platform/Cargo.toml` — манифест крейта `torrserver-platform`.
- `crates/platform/src/lib.rs` — экспорт всех платформенных сервисов и `os_summary`.
- `crates/platform/src/paths.rs` — разрешение `UserData/`, путей миграции (`data/`, `config.json`) и проверка прав записи.
- `crates/platform/src/theme.rs` — чтение темы Windows (`AppsUseLightTheme`) и акцентного цвета (`DWM\AccentColor`).
- `crates/platform/src/single_instance.rs` — Single Instance (`CreateMutexW` по SHA-256 пути `UserData/` + IPC `interprocess` `SHOW`).
- `crates/platform/src/tray.rs` — системный трей Windows (`tray-icon` в выделенном Win32 message-loop потоке + RGBA-иконка).
- `crates/platform/src/autostart.rs` — автозапуск (Выкл / ярлык `.lnk` через `WScript.Shell` / реестр `HKCU\...\Run`, `--minimized`, детектор `needs_repair`).
- `crates/platform/src/window_win.rs` — геометрия окна и мультимонитор, `DWMWA_USE_IMMERSIVE_DARK_MODE`, перехват `WM_DROPFILES`, фокус окна и запуск браузера.
- `crates/platform/src/priority.rs` — переключение приоритета процесса (`NORMAL` / `ABOVE_NORMAL`) для оболочки и PID движка.
- `crates/platform/src/clipboard.rs` — нативный Win32 буфер обмена (`CF_UNICODETEXT`: чтение и запись UTF-8).
- `crates/platform/src/dialogs.rs` — нативные системные файловые диалоги (`rfd`) для `.torrent`, `.exe` и `.json`.
- `crates/platform/src/player.rs` — автопоиск 13+ видеоплееров Windows (стандартные пути, Scoop/Choco/WinGet/WindowsApps, реестр, ассоциации) и запуск с CLI-аргументами или `.m3u` fallback.
- `crates/platform/src/webview_win.rs` — изолированное опциональное окно Windows Edge WebView2 (`wry` на STA COM-потоке) для авторизации/Cloudflare RuTracker, перехвата `magnet:` и извлечения cookies (`cookies_for_url`).
- `crates/platform/src/dpapi.rs` — обёртка Windows DPAPI (`CryptProtectData` / `CryptUnprotectData` с `CRYPTPROTECT_UI_FORBIDDEN`, очистка памяти через `zeroize`).
- `crates/platform/src/profiler.rs` — Win32 Live-профайлер (`GetProcessTimes`, `K32GetProcessMemoryInfo`, `GetProcessHandleCount`, `GetGuiResources` для GDI/USER) и безопасный запуск внешних модулей строго внутри `UserData/modules/`.

## Слой `infra` (`crates/infra` — хранилище, БД, TorrServer API, логи)
- `crates/infra/Cargo.toml` — манифест крейта `torrserver-infra`.
- `crates/infra/src/lib.rs` — публичные экспорты инфраструктуры.
- `crates/infra/src/storage.rs` — инициализация `UserData/`, автомиграция, Read-Only Fallback и сканер `UserData/modules/`.
- `crates/infra/src/settings_store.rs` — загрузка и атомарная запись `settings.json` (`.tmp` + `rename`) с защитой от даунгрейда схемы.
- `crates/infra/src/db.rs` — SQLite (`app_data.db`: WAL, `busy_timeout = 5000`, `user_version = 1`, `?immutable=1`, `VACUUM INTO` с ротацией 3 копий, `wal_checkpoint(TRUNCATE)`).
- `crates/infra/src/logging.rs` — файловый логгер `torrserver-ui.log` с ротацией 1 МБ и буфером 300 событий.
- `crates/infra/src/crash.rs` — паник-хук с записью backtrace в `UserData/crash.log`.
- `crates/infra/src/torrents_backup.rs` — локальный бэкап раздач (`torrents_saved.json`, `torrents_links.json`, `torrents_meta.json`), сверка с Web UI, автовосстановление и экспорт/импорт JSON.
- `crates/infra/src/torrserver/mod.rs` — экспорты подсистемы движка TorrServer.
- `crates/infra/src/torrserver/client.rs` — HTTP-клиент TorrServer (`/echo` + детект Silo, `/torrents`, `/torrent/upload`, `/settings`, `/playlist`, Basic Auth, URL потока).
- `crates/infra/src/torrserver/details.rs` — запрос `POST /torrents` (`action: get`) и парсинг `file_stats`, пиров/роя, постера, JSON Lampa и URL темы трекера.
- `crates/infra/src/torrserver/releases.rs` — загрузчик версий MatriX с GitHub (3 попытки, прогресс, проверка заголовка PE `MZ`, установка локального `.exe`).
- `crates/infra/src/torrserver/network.rs` — определение локального и LAN IPv4 адреса (UDP-проба) для Smart TV.
- `crates/infra/src/torrserver/manager.rs` — менеджер локального процесса `TorrServer` (`CREATE_NO_WINDOW`, переподключение, приоритет, Watchdog после 3 сбоев, `keep_alive_on_exit`).
- `crates/infra/src/metadata/mod.rs` — оркестратор 5-уровневого каскада метаданных, дисковый кеш 7 дней (`UserData/torrserver/posters/<hash>.json`) и загрузчик изображений с проверкой magic bytes (`JPEG`/`PNG`/`WEBP`).
- `crates/infra/src/metadata/providers.rs` — провайдеры уровней 1–3: TorrServer/Lampa, HTML RuTracker/RuTor (`og:image`, `postImg`), Kinopoisk Unofficial API v2.1/v2.2.
- `crates/infra/src/metadata/external.rs` — провайдеры уровней 4–5: IMDb Suggestion + JSON-LD (`application/ld+json`) и Wikidata (`P345`) → RuWikipedia REST summary.
- `crates/infra/src/search/mod.rs` — параллельный агрегатор поиска (`run_aggregated_search`) и «Топ 24ч» (`run_top24_fetch`) с дедупликацией и сбором предупреждений.
- `crates/infra/src/search/rutor.rs` — HTTP-парсер поиска и «Топ 24ч» RuTor + общие HTML-утилиты.
- `crates/infra/src/search/rutracker.rs` — HTTP-клиент и парсер RuTracker (`WINDOWS_1251` через `encoding_rs`, HTTP/SOCKS5-прокси, Cookie, детект Cloudflare/логина, загрузка magnet со страницы темы).
- `crates/infra/src/search/jacred.rs` — JSON API провайдер поиска и «Топ 24ч» JacRed.
- `crates/infra/src/history_store.rs` — загрузка и атомарная запись истории/избранного `UserData/torrserver/history.json` (`.tmp` + `rename`, RO-safe).
- `crates/infra/src/secrets.rs` — хранилище секретов `UserData/secrets.enc`: Windows DPAPI и кроссплатформенный мастер-пароль (`Argon2id` + `ChaCha20-Poly1305` AEAD, атомарная запись).
- `crates/infra/src/webdav.rs` — WebDAV-клиент (`PROPFIND`, `MKCOL`, `.sync.lock` 120 с, `GET`/`PUT`/`DELETE` по белому списку имён, `sha256_hex`).
- `crates/infra/src/updates.rs` — проверка обновлений GitHub Releases, инспекция и очистка `crash.log`, атомарный экспорт диагностических артефактов в `UserData/Exports/`.

## Слой `ui` (`crates/ui` — 100% Slint UI)
- `crates/ui/Cargo.toml` — манифест крейта `torrserver-ui`.
- `crates/ui/build.rs` — компиляция `ui/main.slint` в стиле Fluent (`slint-build`).
- `crates/ui/src/lib.rs` — экспорт сгенерированных Slint-компонентов.
- `crates/ui/ui/main.slint` — корневое `MainWindow` с адаптивностью Desktop / Compact / Mobile, Read-Only баннером и пробросом свойств/колбэков.
- `crates/ui/ui/theme.slint` — глобальный синглтон `Theme` (Dark / Light + системный акцент).
- `crates/ui/ui/strings.slint` — глобальный синглтон `Strings` (`ru`/`en`).
- `crates/ui/ui/types.slint` — структуры моделей Slint (`DiagnosticLogRow`, `TorrentSummaryRow`, `PlayerRow`, `TorrentFileRow`, `FrameThumbRow`, `PeerRow`, `SpeedPoint`, `SearchResultRow`, `HistoryItemRow`, `WorkspacePresetRow`, `ModuleOrderRow`, `ExternalModuleRow`, `SelfCheckRow`, `DetachedItemRow`).
- `crates/ui/ui/details_state.slint` — глобальный синглтон `DetailsState` (состояние и колбэки правой панели деталей, лайтбокса и опционального ключа Kinopoisk).
- `crates/ui/ui/search_history_state.slint` — глобальные синглтоны `SearchState` и `HistoryState` (поиск, Топ 24ч, конфиг RuTracker, история и избранное).
- `crates/ui/ui/stage67_state.slint` — глобальные синглтоны `SyncSecurityState`, `WorkspaceState` и `DiagnosticsState` (SecretStore, WebDAV, конфликты БД, пресеты, Live-профайлер, самопроверка и обновления).
- `crates/ui/ui/detached_window.slint` — нативное открепляемое окно `DetachedWindow` для модулей Workspace.
- `crates/ui/ui/components/sidebar.slint` — 3-режимный сайдбар (`220px` / `56px` / `0px`).
- `crates/ui/ui/components/statusbar.slint` — нижний статус-бар `28px`.
- `crates/ui/ui/components/mobile_nav.slint` — нижняя мобильная навигация `56px` (`44×44px`).
- `crates/ui/ui/components/details_inspector.slint` — правая панель деталей раздачи с переключателем вкладок Обзор / Файлы / Кадры / Пиры и кнопками Смотреть / `.m3u`.
- `crates/ui/ui/components/details_overview_tab.slint` — вкладка «Обзор» (постер, рейтинги KP/IMDb, жанры, синопсис, кнопки «Обновить инфо» / «Тема на трекере», заметка SQLite).
- `crates/ui/ui/components/details_files_tab.slint` — вкладка «Файлы» (фильтр «Только видео», отметки просмотра, бейджи кодеков, воспроизведение конкретного `file_id`).
- `crates/ui/ui/components/details_frames_peers.slint` — вкладки «Кадры» (2-колоночная сетка превью) и «Пиры» (16-точечный live-график скорости + таблица пиров).
- `crates/ui/ui/components/frame_lightbox.slint` — полноэкранный модальный лайтбокс просмотра кадров с навигацией `←`/`→` и закрытием.
- `crates/ui/ui/components/torrents_view.slint` — экран раздач: телеметрия, быстрое добавление (Magnet/буфер/`.torrent`), фильтры с счётчиками, сортировка и действия над строками.
- `crates/ui/ui/components/search_view.slint` — экран «Поиск и Топ 24ч»: провайдеры RuTor/RuTracker/JacRed, панель прокси/Cookie, кнопка `RuTracker WebView2`, фильтры качества и сортировка.
- `crates/ui/ui/components/history_view.slint` — экран «История и Избранное»: фильтр Все / Избранное, поиск, очистка истории, воспроизведение с автодобавлением.
- `crates/ui/ui/components/workspace_view.slint` — экран «Рабочее пространство»: сетки 1/3, 2/3, 3/3, SQLite-пресеты, порядок модулей, открепление в `DetachedWindow`, внешние `.exe`-модули.
- `crates/ui/ui/components/diagnostics_view.slint` — экран «Диагностика и Профайлер»: автопроверка, Live-профайлер (2 с), статус/очистка `crash.log`, фильтр логов и экспорт Markdown-снимка для ИИ.
- `crates/ui/ui/components/sync_security_card.slint` — карточки `SecretStore` (DPAPI / Мастер-пароль) и `WebDAV` (провайдеры, расписание бэкапов, тест, синхронизация) внутри Настроек.
- `crates/ui/ui/components/db_conflict_modal.slint` — модальный диалог разрешения конфликта `app_data.db` (Оставить локальную / Облачную / Бэкап + Облачную / Отмена).
- `crates/ui/ui/components/engine_settings_card.slint` — карточка настроек движка TorrServer (Local/Remote, Basic Auth, MatriX, LAN IP, `/settings`, опциональный Kinopoisk API Key).
- `crates/ui/ui/components/players_settings_card.slint` — карточка видеоплееров (автопоиск, свой `.exe`, CLI-аргументы).
- `crates/ui/ui/components/settings_view.slint` — экран настроек приложения (движок, плееры, безопасность/WebDAV, внешний вид, Windows OS, SQLite).
- `crates/ui/ui/components/secondary_views.slint` — экран «О программе» (проверка обновлений GitHub Releases + встроенный `CHANGELOG.md`).
- `crates/ui/ui/icons/*.svg` — векторные иконки (`menu`, `download`, `search`, `history`, `layout`, `activity`, `settings`, `info`, `external`).

## Слой `app` (`crates/app` — точка входа `TorrServerUI.exe`)
- `crates/app/Cargo.toml` — манифест бинарного крейта `TorrServerUI`.
- `crates/app/build.rs` — встраивание Per-Monitor V2 манифеста и стека 8 МБ на MSVC.
- `crates/app/app.manifest` — Windows 10/11 Per-Monitor V2 DPI-aware манифест.
- `crates/app/src/main.rs` — точка входа, Single Instance, паник-хук, инициализация SecretStore/Workspace/Diagnostics, фоновые циклы (Watchdog, планировщик бэкапов, Self-Check, 2s Profiler), трей, `run_event_loop_until_quit`, `shutdown_on_exit` и `wal_checkpoint`.
- `crates/app/src/cli.rs` — парсер `--data-dir` и `--minimized` / `-m`.
- `crates/app/src/os_bridge.rs` — мост Win32 `HWND`: геометрия окна, DWM dark titlebar, `WM_DROPFILES` (загрузка `.torrent`), системный трей и фокус окна.
- `crates/app/src/engine_state.rs` — потокобезопасное состояние движка (`EngineContext`: менеджер, бэкап, кэш раздач, плееры, релизы, телеметрия).
- `crates/app/src/engine_bridge.rs` — фоновые сервисы (Watchdog 1.6 с / 5 с, автовосстановление раздач, монитор буфера обмена 1.2 с, обновление UI).
- `crates/app/src/engine_actions.rs` — асинхронные действия управления движком (скачивание MatriX, локальный `.exe`, рестарт, push/pull `/settings`, пересканирование плееров и IP).
- `crates/app/src/torrent_actions.rs` — асинхронные действия с раздачами (добавление Magnet/`.torrent`, запуск видеоплеера, Drop, удаление, копирование Magnet, `.m3u`, экспорт/импорт JSON).
- `crates/app/src/engine_callbacks.rs` — привязка колбэков раздач, движка (с сохранением пароля в SecretStore) и плееров к `MainWindow`.
- `crates/app/src/details_state.rs` — потокобезопасное состояние правой панели деталей (`DetailsContext`) и сериализация просмотренных `file_id`.
- `crates/app/src/details_ui.rs` — проекция метаданных, файлов, пиров, лайтбокса (`slint::Image::load_from_path`) и 16-точечного графика скорости в `DetailsState`.
- `crates/app/src/details_bridge.rs` — привязка колбэков `DetailsState`, каскад метаданных, сохранение Kinopoisk API Key в SecretStore, воспроизведение файлов и заметки SQLite.
- `crates/app/src/search_state.rs` — потокобезопасное состояние поиска (`SearchContext`) и истории (`HistoryContext`), конвертеры фильтров и сортировки.
- `crates/app/src/search_bridge.rs` — привязка `SearchState`, агрегированный поиск и «Топ 24ч», резолвер magnet RuTracker и сохранение cookies в SecretStore.
- `crates/app/src/search_webview.rs` — запуск изолированного Edge WebView2 (`wry`) для RuTracker с перехватом `magnet:` и сохранением cookies в SecretStore.
- `crates/app/src/history_bridge.rs` — привязка `HistoryState`, запись просмотров при запуске плеера, атомарное сохранение `history.json`, автодобавление раздачи при воспроизведении из истории.
- `crates/app/src/sync_security_state.rs` — потокобезопасное состояние `SecretStore` и отложенного конфликта WebDAV БД (`SyncSecurityContext`, `PendingDbConflict`).
- `crates/app/src/sync_security_bridge.rs` — привязка `SyncSecurityState`, переключение DPAPI/Мастер-пароль, разблокировка/блокировка и асинхронное сохранение секретов.
- `crates/app/src/webdav_sync.rs` — WebDAV-синхронизация (`.sync.lock`, `revision` merge, `VACUUM INTO` снапшот, конфликт БД) и планировщик бэкапов Daily/Weekly.
- `crates/app/src/workspace_bridge.rs` — управление сетками 1/3–3/3, SQLite-пресетами, порядком модулей и запуском внешних `.exe` из `UserData/modules/`.
- `crates/app/src/detached_window.rs` — создание и обновление нативных открепляемых окон `DetachedWindow` для модулей.
- `crates/app/src/diagnostics_bridge.rs` — привязка `DiagnosticsState` (фильтры логов, экспорт/копирование AI Markdown, экспорт профайлера, очистка `crash.log`, проверка обновлений GitHub).
- `crates/app/src/diagnostics_tasks.rs` — фоновые задачи диагностики: автопроверка (7 подсистем), 2-секундный Live-профайлер и композиция Markdown-снимка без секретов.
- `crates/app/src/ui_strings_stage67.rs` — синхронизация строк локализации `ru`/`en` для экранов Этапов 6–7.
- `crates/app/src/ui_sync.rs` — синхронизация темы, локализации `ru`/`en`, логов (включая `DiagnosticsState.filtered_logs`), настроек движка, плееров и списка раздач со Slint UI.
- `crates/app/src/viewmodel.rs` — контроллер `AppController`, связывающий `core`/`infra`/`platform` со Slint UI (`include_str!("../../../CHANGELOG.md")`).

## Превью в Google AI Studio Build (не входит в `.exe`)
- `src/App.tsx` — оболочка превью в AI Studio: отображает приложенный интерактивный Fluent-симулятор и сводку по Cargo workspace.
- `public/assets/aistudio/torrserverui_ui_windows_11_fluent_ca638b77.html` — приложенный интерактивный UI-симулятор Windows 11 Fluent.

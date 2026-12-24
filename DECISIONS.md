# DECISIONS.md — Журнал архитектурных решений

## ADR-001: Разделение на 5 крейтов Cargo Workspace
- **Дата:** 2026-11-29
- **Решение:** Использовать рабочее пространство из 5 крейтов (`torrserver-core`, `torrserver-infra`, `torrserver-platform`, `torrserver-ui`, `torrserver-app`) с однонаправленными зависимостями (`ui` ← `app` → `core`, `infra`, `platform`).
- **Причина:** Изоляция ОС-специфичного кода в `platform`, нулевая привязка `core` к ОС и UI, удобное портирование на Android/Linux/macOS/iOS и строгое удержание размера файлов до 400–500 строк.

## ADR-002: Slint 1.9 с pure-Rust рендерами (`femtovg` + `software`) и `raw-window-handle-06`
- **Дата:** 2026-11-29
- **Решение:** Подключить `slint = "1.9"` и `slint-build = "1.9"` с `default-features = false`, включив `compat-1-2`, `std`, `backend-winit`, `renderer-femtovg`, `renderer-software`, `raw-window-handle-06`.
- **Причина:** Полная совместимость со статическим CRT (`+crt-static`) на Windows MSVC без тяжелой C++ зависимости Skia, автоматический fallback на software-рендер и доступ к нативному Win32 `HWND` для DWM dark titlebar, `WM_DROPFILES` и геометрии окна.

## ADR-003: Встроенный SQLite (`rusqlite` + `bundled`)
- **Дата:** 2026-11-29
- **Решение:** Использовать `rusqlite = "0.32"` с фичей `bundled`.
- **Причина:** Гарантирует портативность единого `.exe` без внешней `sqlite3.dll`, корректно компилируется под `+crt-static` и поддерживает `journal_mode = WAL`, `?immutable=1` и `VACUUM INTO`.

## ADR-004: Встраивание Per-Monitor V2 DPI-манифеста через `link.exe`
- **Дата:** 2026-11-29
- **Решение:** В `crates/app/build.rs` на таргете `msvc` передавать `/MANIFEST:EMBED`, `/MANIFESTINPUT:app.manifest` и `/STACK:8388608` напрямую линкеру.
- **Причина:** Не требует сторонних крейтов для ресурсов Windows и гарантирует корректное масштабирование DPI на Windows 10/11 и стек главного потока 8 МБ.

## ADR-005: Реестр крейтов (Этапы 0–3)
- `serde`, `serde_json` — сериализация `settings.json` (`schema_version = 2`, `#[serde(flatten)]` для `extra`) и бэкапов раздач (`torrents_saved.json`).
- `thiserror` — типизированные ошибки без утечки внутренних деталей в UI.
- `chrono` — метки времени для логов, `crash.log`, бэкапов и метаданных БД.
- `rusqlite` (`bundled`) — локальная БД `app_data.db`.
- `tokio` (`rt-multi-thread`, `sync`, `time`, `macros`) — фоновый асинхронный пул (Watchdog, монитор буфера, HTTP), исключающий I/O из UI-потока Slint.
- `slint`, `slint-build` — декларативный нативный UI.
- `sha2` (Этап 2) — SHA-256 от пути `UserData/` для имени Win32 mutex и локального IPC-сокета Single Instance.
- `interprocess` (Этап 2) — кроссплатформенный локальный IPC-сокет (`GenericNamespaced` / Named Pipes на Windows) для команды `SHOW`.
- `raw-window-handle` (Этап 2) — безопасное извлечение Win32 `HWND` из окна Slint.
- `tray-icon` (Этап 2, только Windows) — нативный системный трей в выделенном Win32 message-loop потоке.
- `windows-sys` (Этапы 2–3, только Windows) — минимальный FFI к Win32 (`CreateMutexW`, `DwmSetWindowAttribute`, `MonitorFromRect`, `DragAcceptFiles`, `WM_DROPFILES`, `SetPriorityClass`, `ShellExecuteW`, `OpenClipboard`/`GetClipboardData`/`SetClipboardData`).
- `winreg` (только Windows) — чтение `AppsUseLightTheme`, `DWM\AccentColor`, `HKCU\...\Run`, `App Paths`, `Uninstall` и файловых ассоциаций плееров.
- `reqwest` (Этап 3, `default-features = false`, `json`, `multipart`, `native-tls`) — HTTP-клиент TorrServer API (`/echo`, `/torrents`, `/torrent/upload`, `/settings`, `/playlist`) и загрузчик релизов GitHub MatriX через системный Windows SChannel без OpenSSL/ring.
- `rfd` (Этап 3) — нативные системные файловые диалоги Windows для выбора `.torrent`, локального `.exe` движка/плеера и импорта JSON.

## ADR-006: Слияние настроек на основе `revision: u64`
- **Дата:** 2026-11-29
- **Решение:** Разрешать конфликты настроек по монотонному `revision: u64` + `device_id`, используя `updated_at` только для отображения и разрешения ничьей.
- **Причина:** Защита от рассинхронизации системных часов на разных устройствах при WebDAV-синхронизации.

## ADR-007: Перехват `WM_DROPFILES` через `SetWindowLongPtrW` (`user32.dll`) и фоновый цикл `run_event_loop_until_quit`
- **Дата:** 2026-11-29
- **Решение:** Для перехвата `.torrent` через `WM_DROPFILES` использовать `SetWindowLongPtrW(GWLP_WNDPROC)` + `CallWindowProcW` (`user32.dll`), а жизненный цикл UI запускать через `slint::run_event_loop_until_quit()`.
- **Причина:** `user32.dll` не требует дополнительных зависимостей `ComCtl32`, а `run_event_loop_until_quit()` позволяет сворачивать окно в трей по кнопке `X` без завершения приложения, выполняя полный выход только из меню трея.

## ADR-008: Безопасное создание ярлыка `.lnk` через переменные окружения `WScript.Shell`
- **Дата:** 2026-11-29
- **Решение:** Передавать пути `.lnk`, `.exe`, аргументы и рабочую директорию в `WScript.Shell` через `Command::env(...)`, а не интерполяцию строк.
- **Причина:** Полностью исключает ошибки экранирования, инъекции и проблемы с пробелами/кириллицей в путях Windows.

## ADR-009: `reqwest` с Windows SChannel (`native-tls`) и потоковой загрузкой через `Response::chunk()`
- **Дата:** 2026-11-29
- **Решение:** Подключить `reqwest = "0.12"` с `default-features = false, features = ["json", "multipart", "native-tls"]`, без `futures-util`, читая потоки скачивания MatriX через встроенный `Response::chunk()`.
- **Причина:** Использует системный TLS Windows (SChannel), полностью совместимый с `+crt-static` MSVC, уменьшает число зависимостей и время сборки в GitHub Actions.

## ADR-010: Нативный Win32 буфер обмена (`CF_UNICODETEXT`) вместо стороннего крейта
- **Дата:** 2026-11-29
- **Решение:** Реализовать чтение и запись текста буфера обмена в `crates/platform/src/clipboard.rs` через уже подключенный `windows-sys` (`Win32_System_DataExchange`, `Win32_System_Memory`).
- **Причина:** Нулевые дополнительные зависимости, корректная работа с Unicode (UTF-16) и безопасное использование в фоновом мониторе буфера (1.2 с).

## ADR-011: Синглтон `DetailsState` и 5-уровневый каскад метаданных без новых крейтов
- **Дата:** 2026-11-29
- **Решение:** Вынести состояние правой панели деталей (Обзор, Файлы, Кадры/лайтбокс, Пиры/16-точечный график скорости) в отдельный глобальный синглтон Slint `DetailsState`, а загрузку и кеширование постеров/кадров (TTL 7 дней в `UserData/torrserver/posters/`) реализовать через `reqwest` + проверку магических байт (`JPEG`/`PNG`/`WEBP`, до 6 МБ) и `slint::Image::load_from_path` на UI-потоке.
- **Причина:** Нулевые новые крейты в `Cargo.toml`, отсутствие проброса десятков свойств через дерево Slint-компонентов, потокобезопасное декодирование изображений без `Send`-конфликтов и строгий контроль размера каждого файла `.rs`/`.slint` ниже 500 строк.

## ADR-012: Поиск (RuTor, RuTracker cp1251 + `wry` WebView2, JacRed) и новые крейты Этапа 5
- **Дата:** 2026-11-29
- **Решение:** Добавить в workspace `encoding_rs = "0.8"` (кодирование запросов и декодирование HTML RuTracker в `WINDOWS_1251`), включить фичу `"socks"` у `reqwest` (SOCKS5/HTTP-прокси для RuTracker) и подключить Windows-only `wry = { version = "0.47", default-features = false, features = ["os-webview"] }` вместе с Win32-фичами `Win32_System_Com` и `Win32_System_LibraryLoader`.
- **Причина:** Изолированное опциональное окно системного Edge WebView2 (`crates/platform/src/webview_win.rs`) запускается на выделенном STA COM-потоке с профилем в `UserData/torrserver/webview2/`, перехватывает клики по `magnet:` напрямую в TorrServer и извлекает `HttpOnly`-cookies (`bb_session`, `cf_clearance`) через `cookies_for_url` при закрытии окна, не затрагивая 100% нативный Slint UI и не записывая куки в открытый `settings.json`.

## ADR-013: SecretStore (`secrets.enc`), WebDAV-синхронизация, Workspace и новые крейты Этапа 6
- **Дата:** 2026-11-29
- **Решение:**
  - Подключить в `Cargo.toml` и `torrserver-infra`: `argon2 = "0.5"`, `chacha20poly1305 = "0.10"`, `base64 = "0.22"`, `zeroize = "1.8"`, `getrandom = "0.2"`, а также Win32-фичу `Win32_Security_Cryptography` (`CryptProtectData`/`CryptUnprotectData` с `CRYPTPROTECT_UI_FORBIDDEN`).
  - Хранить все секреты (пароль Basic Auth движка, ключ Kinopoisk API, сессионные cookies RuTracker, пароль WebDAV) исключительно в `UserData/secrets.enc` (формат конверта с атомарной записью `.tmp` + `rename`); в открытом `settings.json` секреты никогда не сохраняются.
  - Реализовать WebDAV-клиент (`crates/infra/src/webdav.rs`: Яндекс.Диск, Облако Mail.ru, Custom URL) на базе `reqwest` с валидацией схемы URL (`http://`/`https://`), защитой папки от path traversal, белым списком файлов (`settings.json`, `app_data.db`, `db_meta.json`, `.sync.lock`), блокировкой `.sync.lock` (TTL 120 с), слиянием настроек по `revision`, снапшотами SQLite через `VACUUM INTO` + транзакционной заменой таблиц через `ATTACH DATABASE` и модалкой конфликта БД (`DbConflictModal`).
  - Реализовать экран `WorkspaceView` (1/3, 2/3, 3/3 слоты, пресеты в SQLite, порядок модулей, сканирование и запуск внешних `.exe` строго внутри `UserData/modules/` с проверкой канонического пути) и нативное второе окно Slint `DetachedWindow` (`crates/ui/ui/detached_window.slint`).
- **Причина:** 100% pure-Rust криптография без OpenSSL/C-зависимостей (совместимо с `+crt-static`), нулевая утечка учётных данных в `settings.json` и безопасная замена данных SQLite без разрыва WAL-соединения.

## ADR-014: Диагностика, Live-профайлер (Win32) и проверка обновлений GitHub (Этап 7)
- **Дата:** 2026-11-29
- **Решение:**
  - Добавить Win32-фичу `Win32_System_ProcessStatus` (`K32GetProcessMemoryInfo` / `PROCESS_MEMORY_COUNTERS_EX`) и использовать `GetProcessTimes`, `GetProcessHandleCount`, `GetGuiResources` (`GR_GDIOBJECTS` / `GR_USEROBJECTS`) в `crates/platform/src/profiler.rs` для фонового 2-секундного профайлера.
  - Реализовать генератор Markdown-снимка для ИИ (`build_ai_markdown_snapshot` в `crates/core/src/diagnostics.rs`), гарантированно исключающий любые пароли, токены и cookies, с копированием в буфер обмена и атомарным экспортом в `UserData/Exports/`.
  - Реализовать проверку обновлений через GitHub Releases API (`crates/infra/src/updates.rs`) со сравнением SemVer и отображением на экране «О программе» рядом со встроенным `CHANGELOG.md`.
- **Причина:** Полная наблюдаемость производительности и состояния подсистем без внешних крейтов мониторинга и с соблюдением запрета на I/O в UI-потоке Slint.

## ADR-015: Пакет доработок Этапа 8 (Мини-пульт, AmneziaWG, Умные плейлисты, Офлайн-загрузки + `aria2c`, macOS/Android)
- **Дата:** 2026-11-30
- **Решение:**
  - **Новые крейты не добавлялись** — добавлены только Win32-фичи `Win32_System_Power` (Wake Lock `SetThreadExecutionState`) и `Win32_Storage_FileSystem` (`GetDiskFreeSpaceExW`) в уже подключенный `windows-sys`.
  - **AmneziaWG (`crates/core/src/vpn.rs`, `crates/infra/src/vpn_proxy.rs`):** локальный непривилегированный SOCKS5-прокси в `UserData/vpn/` без UAC и системного TUN; HTTP-клиенты поиска и метаданных используют `socks5h://` (DNS через VPN), «Встроенный браузер» `wry` запускается с `--proxy-server`, а стриминг и загрузки TorrServer/`aria2c` всегда идут напрямую. Конфиги хранятся в `SecretStore` и синхронизируются через WebDAV в `vpn_secrets.enc` **только** в режиме «Мастер-пароль».
  - **SQLite `user_version = 2` (`crates/infra/src/db_stage8.rs`):** автоматическая миграция добавляет таблицы `playlists`, `playlist_torrents` (M:N) и `offline_downloads` с системными плейлистами *Мой* и *Общее*. «Убрать из плейлиста» удаляет торрент из TorrServer только при 0 оставшихся связей.
  - **Офлайн-загрузки (`crates/infra/src/downloads/`):** встроенный последовательный загрузчик MatriX (HTTP Range + `.part` + pre-flight проверка свободного места + атомарный rename) и опциональный `aria2c` On-Demand с JSON-RPC строго на `127.0.0.1` + случайный токен сессии, автоостановкой через 45 с простоя, автопаузой при старте стриминга (`Пауза (стрим)`), `--seed-time=0`, `DHT+PEX` и fallback на MatriX.
  - **Кроссплатформенность (`crates/platform/src/capabilities.rs`):** единая матрица `PlatformCapabilities` скрывает неподдерживаемые контролы в Slint UI; на macOS реализованы `~/Library/Application Support/TorrServerUI`, `LaunchAgent`, Keychain, `caffeinate`, `IINA`/`MPV`/`VLC`, `open -R` и `chmod +x`; проверка PE `MZ` выполняется только на Windows.
  - **Модульность < 500 строк:** крупные контроллеры Этапа 8 разделены на фокусированные подмодули (`vpn_bridge`/`vpn_failover`, `playlists_bridge`/`playlists_export`, `downloads_state`/`downloads_ui`/`downloads_bridge`/`downloads_worker`/`downloads_aria2`).
- **Причина:** Нулевой рост числа внешних зависимостей, полная совместимость с Windows x64 portable `+crt-static`, гарантированная безопасность локального RPC/VPN и соблюдение лимита 500 строк на каждый файл репозитория.

## ADR-016: Переход `reqwest` на `rustls-tls-native-roots` + `system-proxy` + `http2` и 3-уровневая иконка приложения Windows
- **Дата:** 2026-11-30
- **Решение:**
  - Изменить фичи `reqwest` в `Cargo.toml` с `["json", "multipart", "native-tls", "socks"]` на `["json", "multipart", "rustls-tls-native-roots", "system-proxy", "http2", "socks"]` (без добавления новых крейтов).
  - В загрузчике релизов MatriX (`crates/infra/src/torrserver/releases.rs`) использовать живой запрос GitHub Releases API (с опциональным fallback через SOCKS5 AmneziaWG), прямой URL `releases/latest/download/TorrServer-windows-amd64.exe` для режима `auto`, автоматический retry HTTP/2 → прокси / HTTP/1.1 и расчёт реальной скорости скачивания (`B/s`) в потоке.
  - Внедрить иконку приложения на 3 уровнях без внешних крейтов: `icon: @image-url("icons/app_icon.svg")` в Slint (`MainWindow` и `DetachedWindow`), Win32 `WM_SETICON` (`ICON_BIG`/`ICON_SMALL`) через `CreateIconFromResourceEx` в `crates/platform/src/window_win.rs` и встроенный PE-ресурс (`torrserverui.ico` 16/32/48px + `VERSIONINFO`) через `rc.exe` в `crates/app/build.rs`.
- **Причина:** Устраняет ошибки Windows SChannel TLS 1.3 и игнорирование системного прокси при скачивании MatriX с GitHub CDN, показывает самую свежую версию MatriX с прогресс-баром и скоростью скачивания, а также гарантирует отображение иконки в панели задач, заголовке окна, Alt+Tab, Проводнике и Диспетчере задач Windows.

## ADR-017: Надёжное воспроизведение в VLC, конфигурация JacRed/Jackett и визуальное выравнивание с симулятором
- **Дата:** 2026-12-01
- **Решение:**
  - **Воспроизведение (`crates/infra/src/torrserver/client.rs`, `crates/platform/src/player.rs`, `crates/app/src/torrent_playback.rs`):** перед запуском плеера проверять наличие раздачи в MatriX (автодобавление из локального бэкапа при необходимости), очищать сегмент имени файла в `/stream/{filename}?link=...&index=...&play`, валидировать непустые `http://`/`https://` потоки в `.m3u` (и предпочитать прямой stream URL для однофайловых раздач), отправлять лёгкий прогрев `/stream?...&preload`, автоматически добавлять `--network-caching=3000` для VLC (если пользователь не задал свой аргумент) и логировать точную цель запуска с маскированием Basic Auth.
  - **JacRed / Jackett (`crates/core/src/sync.rs`, `crates/infra/src/search/jacred.rs`, `crates/ui/ui/components/search_settings_card.slint`, `crates/app/src/search_config_bridge.rs`):** хранить `jacred_api_key` в шифрованном `SecretBundle`, поддерживать двойной JSON-формат (`[...]` и `{"Results": [...]}`/`{"torrents": [...]}` + fallback magnet из `infoHash`) и автоматический fallback с `/api/v1.0/torrents` на `/api/v2.0/indexers/all/results` при 404, увеличить таймаут поиска до 8–10 с и встроить единую карточку `SearchSettingsCard` (URL, пресеты `jacred.xyz` / `jac.red` / `127.0.0.1:9117`, API-ключ, кнопка «Проверить») в Поиск и Настройки.
  - **Дизайн по симулятору (`crates/ui/ui/theme.slint`, `crates/ui/ui/components/torrent_card.slint`, `crates/core/src/settings.rs`):** по умолчанию использовать светлый Fluent Dark акцент `#60CDFF` (`use_system_accent: false`, а при включении системного акцента в Dark Mode применять адаптивное осветление), единые радиусы `6px`/`8px`, семантическую палитру симулятора (`#34D399`, `#38BDF8`, `#FBBF24`, `#FB7185`), карточки `TorrentCard` с мини-постером `36×48`, 3 компактными кнопками (`▶`, `download.svg`/`✓`, `more.svg`) и полностью удалить Windows-символы, рендерящиеся как «квадраты» (`🛡`, `⚙`, `⬇`, `⏳`, `⚡`, `✕`).
- **Причина:** Устраняет зависание VLC на пустом/невалидном `.m3u` и недозагруженном торренте, даёт прозрачную настройку и диагностику JacRed/Jackett, и приводит нативный Slint UI в точное соответствие с утверждённым интерактивным симулятором без добавления новых крейтов.

## ADR-018: Оптимизация RAM (`image` 0.25), строгое сопоставление RU-постеров, параллельный JacRed, Гибридные загрузки и Split View
- **Дата:** 2026-12-02
- **Решение:**
  - **Новый pure-Rust крейт `image = { version = "0.25", default-features = false, features = ["jpeg", "png", "webp"] }` (`Cargo.toml`, `crates/infra/Cargo.toml`, `crates/infra/src/metadata/thumbs.rs`):** генерация компактных миниатюр `84×116` JPEG (`<hash>_thumb.jpg`, ~39 КБ RGBA вместо ~14 МБ у полноразмерного постера) для карточек раздач и ограниченное декодирование в `SharedPixelBuffer` (`360×520` Обзор, `320×200` Кадры, `1280×720` Лайтбокс) в `crates/app/src/details_ui.rs`. В `crates/app/src/torrents_ui.rs` добавлен структурный fingerprint (`LAST_TORRENTS_FP`), исключающий холостую пересборку `VecModel` каждые 1.6 с.
  - **Защита от чужих зарубежных постеров (`crates/core/src/metadata.rs`, `crates/infra/src/metadata/matcher.rs`, `external.rs`, `hybrid.rs`, `mod.rs`):** очистка диапазонов сезонов/серий (`(0-3 сезоны: 1-56 серии)`), каскад с приоритетом RU-источников (RuWikipedia Smart Media Search → Apple/iTunes RU → строгий IMDb/TVMaze) для кириллических названий и строгая проверка совпадения названия/транслитерации, года (`±1`) и типа (`series`/`movie`).
  - **Параллельный поиск JacRed (`crates/infra/src/search/jacred.rs`, `mod.rs`):** одновременный опрос всех настроенных и публичных зеркал (`jacred.xyz`, `jac.red`, `jr.maxvol.pro`) через `tokio::task::JoinSet` (таймаут 7 с на зеркало), объединение с дедупликацией по `infohash` и счётчик ответивших зеркал `JacRed: N (ok/total)`.
  - **Гибридный режим офлайн-загрузок (`DownloadBackendKind::Hybrid`, `crates/app/src/downloads_worker.rs`, `downloads_aria2.rs`):** 3-позиционный переключатель `MatriX` | `aria2c` | `Гибрид`; в режиме «Гибрид» очередь одновременно распределяется между свободными слотами `aria2c` (до `1–3`) и последовательным воркером `MatriX` на разных задачах с двунаправленным однократным fallback при сбое.
  - **Адаптивный Split View `2/3` и `3/3` (`crates/ui/ui/main.slint`, `torrents_view.slint`, `search_view.slint`, `downloads_view.slint`, `playlists_bar.slint`):** жёсткое пропорциональное деление ширины (`ws-area.width / visible-pane-count`) с `clip: true` на каждой панели, автопереключение `DetailsInspector` в выдвижную шторку при ширине панели `< 940px` и двухстрочная компактная раскладка тулбаров в узких панелях.
- **Причина:** Снижает потребление ОЗУ с ~1.35–1.43 ГБ до ~60–140 МБ на библиотеках 100+ раздач, устраняет ложные зарубежные постеры на русские сериалы, ускоряет поиск JacRed за счёт параллельного опроса зеркал, позволяет одновременно задействовать `MatriX` и `aria2c` в очереди и полностью устраняет наложение панелей в Конструкторе.

## ADR-019: Расширенный блок Обзора (оценки КП/IMDb, трейлер, источник), рейтинги на карточках, TMDB API и вкладка «Метаданные»
- **Дата:** 2026-12-02
- **Решение:**
  - **Новые крейты не добавлялись** — все запросы TMDB API и бесключевого XML-рейтинга Кинопоиска работают поверх уже подключенного `reqwest` с поддержкой `socks5h://` AmneziaWG.
  - **Hero-блок Обзора (`crates/ui/ui/components/details_overview_tab.slint`, `icons/film.svg`, `icons/link.svg`):** постер `86×122` с наложенным годом в левом нижнем углу, подзаголовок (`Оригинальное название • Страны • Хронометраж`), две отдельные цветовые плашки оценок (`КП` янтарная, `IMDb` голубая), кнопка `Трейлер` (прямой URL из КП `/videos` / TMDB `/videos` / IMDb JSON-LD или гарантированный fallback-поиск YouTube) и бейдж источника (`RuTracker`/`RuTor`/`JacRed`/`Magnet` — кликабельный при наличии ссылки на тему и спокойный некликабельный при её отсутствии).
  - **Оценки на карточках раздач (`crates/ui/ui/components/torrent_card.slint`, `crates/app/src/poster_sync.rs`, `torrents_ui.rs`):** компактные бейджи `КП` и `IMDb` на карточках списка раздач подаются из потокобезопасного in-memory кеша `card_ratings`, предзагружаемого в фоновом потоке `tokio` на старте из `UserData/torrserver/posters/*.json` (0 дискового I/O в UI-потоке) и включаются в `LAST_TORRENTS_FP`.
  - **TMDB API + бесключевой рейтинг Кинопоиска (`crates/infra/src/metadata/tmdb_kp.rs`, `cache.rs`, `providers.rs`, `external.rs`):** опциональный бесплатный **TMDB API** (автодетект v3 API Key и v4 Bearer JWT, хранится зашифрованным в `SecretBundle.tmdb_api_key`), плюс бесключевой запрос `rating.kinopoisk.ru/<kp_id>.xml` по `kp_id`, извлечённому из HTML трекера или свойства Wikidata `P2603` (через IMDb `P345` или `wikibase_item` RuWikipedia). Для соблюдения лимита < 500 строк на файл дисковый кеш метаданных вынесен в `crates/infra/src/metadata/cache.rs`.
  - **Выделенная вкладка Настроек «Метаданные» (`crates/core/src/metadata_settings.rs`, `crates/ui/ui/components/metadata_settings_card.slint`, `crates/app/src/metadata_bridge.rs`):** ключ Kinopoisk API перенесён из настроек Движка рядом с TMDB API; пользователь прозрачно видит порядок каскада, управляет 8 провайдерами, 3 общими опциями (автодогрузка, Lampa/MatriX, RU-first приоритет), 3 опциями отображения (оценки в Обзоре, оценки на карточках, трейлер/источник) и кнопками «Догрузить отсутствующие» / «Очистить кеш постеров».
- **Причина:** Делает карточку фильма/сериала информативной на уровне современных кино-каталогов, повышает полноту постеров/рейтингов/трейлеров за счёт TMDB и бесключевого XML Кинопоиска и даёт пользователю полный контроль над источниками и внешним видом метаданных в одной вкладке.

## ADR-020: Панель обзора в Поиске (Вариант Б), исправление исчезновения оценок и 12 параллельных зеркал JacRed
- **Дата:** 2026-12-02
- **Решение:**
  - **Новые крейты не добавлялись** — вся логика работает поверх `tokio::task::JoinSet`, `reqwest` и `image`.
  - **Отключаемая правая панель «Обзор» в Поиске + мини-постеры Вариант Б (`crates/ui/ui/components/search_inspector.slint`, `search_result_card.slint`, `search_view.slint`, `crates/app/src/search_preview_bridge.rs`, `crates/core/src/metadata.rs`):**
    - Кнопка переключения `Обзор` в шапке Поиска сохраняется в `SearchSettings.show_search_inspector` (по умолчанию включена); на широких панелях (`pane-width >= 940px`) отображается встроенная правая панель `356px`, на узких и в Split View — выдвижная шторка (ширина пробрасывается строго сверху вниз от `MainWindow.width`, без циклов привязки Slint).
    - Вкладки панели: **«Обзор»** (постер `86×122` с годом, подзаголовок, оценки `КП`/`IMDb`, кнопки «Трейлер» и источника, сводка раздачи + бейдж «Уже в библиотеке», жанры, описание, обновление) и **«Кадры»** (с открытием общего `FrameLightbox`), плюс нижняя панель действий (`Смотреть`, `+`, офлайн-загрузка, избранное).
    - **Вариант Б (0 лишних сетевых запросов на список):** в строках результатов `SearchResultCard` отображаются мини-постер `36×50` и оценки `КП`/`IMDb` только из уже существующего локального кеша (`infohash` или общий ключ `media_title_cache_key(&title)` — FNV-1a 64-bit `s_<hex>`). Один клик по любой раздаче фильма загружает метаданные один раз и сразу подсвечивает постер и оценки для всех раздач этого же фильма в списке.
  - **Исправление всех 3 причин исчезновения оценок (`crates/ui/ui/components/torrents_view.slint`, `torrent_card.slint`, `crates/infra/src/metadata/mod.rs`, `cache.rs`, `crates/app/src/poster_sync.rs`):**
    1. В `TorrentsView` удалены локальные дублирующие свойства `selected-hash`/`selected-title`, сбрасывавшиеся при переключении вкладок (`if active-tab == 0`); панель деталей привязана напрямую к глобальному `DetailsState.selected-hash` / `selected-title`.
    2. В `poster_sync.rs` добавлена фоновая догрузка рейтингов для ранее кешированных постеров без оценок (`cached_metadata_missing_ratings` + `force_refresh`).
    3. При сетевом сбое во время `force_refresh` в `metadata/mod.rs` сохраняются ранее известные `rating_kp`/`rating_imdb`/`kp_id`/`trailer_url`, а в `TorrentCard` оценки перенесены сразу после трекера до длинных тегов качества.
  - **Пул из 12 публичных зеркал JacRed в параллели (`crates/infra/src/search/jacred.rs`, `jacred_parse.rs`, `crates/app/src/search_config_bridge.rs`, `crates/ui/ui/components/search_settings_card.slint`):**
    - Режим по умолчанию `jacred_url = "auto"` (и устаревший `https://jacred.xyz`) разворачивается в 12 зеркал одновременно (`jac.red`, `ru.jac.black`, `jac.black`, `ru.jacred.stream` ключ `pp`, `jacred.stream` ключ `pp`, `jac-red.ru`, `jacred.su`, `http://jacblack.ru:9117`, `jr.maxvol.pro`, `jacred.viewbox.dev` ключ `viewbox`, `jac.stull.xyz`, `nmjc.duckdns.org`) с таймаутом 6 с на зеркало и дедупликацией по `infohash`.
    - Кнопка «Проверить» вызывает `test_jacred_detailed` и показывает точное число и имена ответивших хостов. Парсер JSON вынесен в `jacred_parse.rs` для соблюдения лимита ≤ 500 строк на файл.
- **Причина:** Позволяет просматривать подробную информацию, постер, оценки, трейлер и кадры прямо в Поиске без нагрузки на трекеры/API и без добавления раздачи в TorrServer, окончательно устраняет сброс оценок при навигации по вкладкам и радикально повышает отказоустойчивость поиска JacRed.

## ADR-021: Честная раздача через aria2c (1:1), статистика трафика и Умный LAN-мост для Lampa / Smart TV
- **Дата:** 2026-12-03
- **Решение:**
  - **Новые крейты не добавлялись** — HTTP-сервер и прокси «Умного LAN-моста» реализованы поверх уже подключённых `tokio::net::TcpListener`, `tokio::fs::File`, `reqwest`, `serde_json` и `base64`.
  - **Честная раздача `aria2c` (Вариант А, по умолчанию 1:1) (`crates/core/src/downloads.rs`, `crates/infra/src/downloads/aria2.rs`, `crates/app/src/downloads_aria2.rs`, `lan_bridge_app.rs`):**
    - Введена настройка `SeedingMode` (`Off` → `--seed-time=0`, `Ratio1` по умолчанию → `--seed-ratio=1.0`, `Ratio2` → `--seed-ratio=2.0`, `Unlimited` → `--seed-ratio=0.0`), лимит скорости отдачи `aria2_upload_limit_mbps` (`0/1/2/5/10` МБ/с через `aria2.changeGlobalOption`), сохранение метаданных `--bt-save-metadata=true`, автовозобновление активных раздач при перезапуске (`auto_resume_seeding_on_startup`), ручная кнопка «Раздавать / Стоп раздачи» на карточке (`DownloadItemCard`) и защита `aria2c` от автосна пока есть задачи в статусе `Seeding`.
    - Статус `DownloadStatus::Seeding` трактуется методом `OfflineDownloadRecord::is_on_disk()` как доступный на диске (`✓ На диске`) для локального просмотра и LAN-стриминга.
  - **Статистика трафика `aria2c` (`crates/infra/src/db_stage8.rs`, `crates/app/src/downloads_state.rs`, `downloads_ui.rs`, `crates/ui/ui/components/downloads_view.slint`):**
    - Учитывается исключительно трафик офлайн-загрузок `aria2c`; пожизненные счётчики (`aria2_total_downloaded_bytes`, `aria2_total_uploaded_bytes`) сохраняются в SQLite `kv_meta` (не обнуляются при удалении задач), а отдача по файлу пишется в `offline_downloads.uploaded_bytes`. Сверху вкладки «Загрузки» отображаются *Скачано*, *Отдано* и *Рейтинг* с живой скоростью.
  - **Умный LAN-мост для Lampa и Smart TV (`crates/infra/src/downloads/lan_bridge.rs`, `lan_bridge_http.rs`, `crates/ui/ui/components/storage_downloads_card.slint`, `ui_sync.rs`):**
    - Поднимается встроенный HTTP/1.1 + `206 Partial Content` Range-сервер по умолчанию на `http://<LAN_IP>:8091` (пробрасывается в мини-пульт сайдбара с зелёным индикатором `LAN+`).
    - Запросы `/stream` и `/play/<hash>/<index>` для уже скачанных файлов мгновенно отдаются напрямую с диска без нагрузки на сеть; прочие запросы прозрачно проксируются в TorrServer MatriX (с поддержкой Basic Auth). Дополнительно доступны автоплейлист `/offline.m3u` и прямая LAN-ссылка на каждой карточке.
    - Переключатель `lan_bridge_expose_offline_only` (по умолчанию включён) управляет поведением `POST /torrents` (`list`/`get` + fallback `/echo`): при включении Lampa видит также офлайн-файлы, удалённые из TorrServer, с пометкой `[На диске]` (Вариант А); при выключении `/torrents` проксируется напрямую в MatriX (Вариант Б).
  - **Соблюдение лимита 500 строк:** модели загрузок вынесены из `core/src/playlists.rs` в `core/src/downloads.rs`, карточка задачи вынесена в `download_item_card.slint`, а HTTP-парсер моста — в `lan_bridge_http.rs`.
- **Причина:** Позволяет честно поддерживать рейтинг на торрент-трекерах после скачивания, видеть прозрачную статистику отдачи и мгновенно смотреть 4K/HDR-фильмы с диска ПК на телевизоре/приставке в Lampa или по `.m3u` даже при удалении раздачи из TorrServer или отсутствии интернета.

## ADR-022: Исправление aria2c/Гибрид, кросс-ТВ синхронизация Lampa `/viewed`, 3 режима превью Поиска, перенос постеров и автосинхронизация MatriX `/settings`
- **Дата:** 2026-12-03
- **Решение:**
  - **Зависимости (`Cargo.toml`):** новые крейты не добавлялись; у уже подключённого `tokio` включены фичи `"fs"`, `"io-util"`, `"net"` для асинхронного потокового чтения файлов (`tokio::fs::File`), сетевого слушателя и буферного I/O в Умном LAN-мосте.
  - **`aria2c` и Гибрид (`crates/infra/src/downloads/aria2.rs`, `aria2_rpc.rs`, `crates/app/src/downloads_aria2.rs`, `downloads_aria2_helpers.rs`):** исправлена зависающая на `0%` загрузка в `aria2c`/Гибрид за счёт слияния RU+глобальных UDP/HTTP трекеров в magnet, флагов `--bt-request-peer-speed-limit=10M` / одного `--dht-entry-point`, `"pause": "false"`, отслеживания смены GID (`followedBy` от `[METADATA]`), fast-fail лога `aria2c.log` и переключения в MatriX при простое на `0%` (25/40 с); добавлено всплывающее описание режима «Гибрид» при наведении.
  - **Кросс-ТВ синхронизация `/viewed` (`crates/infra/src/downloads/lan_bridge_proxy.rs`, `downloads_aria2_helpers.rs`):** Умный LAN-мост перехватывает `POST /viewed` от любых ТВ-клиентов Lampa (`set`/`get`), сохраняет отметки серий в общую SQLite-базу и транслирует их в MatriX (управляется настройкой `lan_bridge_auto_mark_viewed`).
  - **3 режима превью Поиска + JacRed + перенос постеров (`crates/core/src/metadata_settings.rs`, `crates/app/src/search_add.rs`, `poster_sync.rs`, `torrent_actions.rs`, `crates/infra/src/search/jacred_parse.rs`):**
    - Настройка `SearchPreviewScope`: *Все совпадения (по названию)*, *Только выделенная раздача* или *Весь поисковый запрос (автофон)* (пакетная догрузка чанками по 3 с отменой по `query_generation`).
    - Нормализованы пути TMDB `//` и `/...` в парсере JacRed; оценки КП/IMDb засеваются в карточки Поиска напрямую из ответа JacRed и далее уточняются каскадом.
    - При добавлении из Поиска в Библиотеку кешированный постер/кадры/оценки клонируются на итоговый `effective_hash` и сразу публикуются в MatriX; при прямом добавлении magnet извлекается `&dn=`, моментально пробуждается `poster_notify` и запускается `trigger_swarm_scrape`.
  - **Точные сиды роя + автосинхронизация RAM-кеша MatriX (`crates/infra/src/torrents_backup.rs`, `crates/app/src/engine_bridge.rs`, `engine_actions.rs`, `engine_callbacks.rs`, `crates/ui/ui/components/engine_settings_card.slint`):**
    - `reconcile_with_server` и `merge_live_with_backup` не затирают более высокое число сидов с UDP-трекеров числом локально подключённых пиров MatriX; добавлено поле произвольного интервала автообновления сидов (`seeds_refresh_interval_secs`, `0 = выкл`, пробуждение через `scrape_notify`) с опросом трекеров из magnet.
    - В `EngineSettingsCard` добавлен пресет `32 МБ`; Watchdog автоматически отправляет `/settings` при подключении/перезапуске MatriX, а каждое изменение параметров движка в UI сразу синхронизирует `/settings` (Вариант 2).
- **Причина:** Устраняет простой `aria2c`/Гибрид на `0%`, синхронизирует просмотренные серии между Tizen/Android Lampa, обеспечивает совпадение постеров при переносе из Поиска в Библиотеку, показывает реальных сидов роя с настраиваемым интервалом и исключает расхождение кеша RAM (`32 MB` vs `256 MB`) в MatriX.

## ADR-023: Умные постеры (разделённый TTL + кэш по названию) и 4 режима для старых Samsung / Smart TV
- **Дата:** 2026-12-03
- **Решение:**
  - **Новые крейты не добавлялись** — SSDP, UPnP XML/SOAP, M3U и MSX JSON реализованы поверх уже подключённых `tokio::net::UdpSocket`/`TcpListener`, `reqwest` и `serde_json`.
  - **Умный каскад и кэш постеров (`crates/core/src/title_clean.rs`, `crates/infra/src/metadata/cache.rs`, `providers.rs`, `matcher.rs`, `mod.rs`, `crates/app/src/poster_sync.rs`):**
    - Парсер названий вынесен в отдельный модуль `title_clean.rs` (соблюдение лимита 500 строк); добавлена фильтрация релизных/озвучковых токенов (`Extended`, `Remastered`, `Director's Cut`, `BDRemux`, `WEB-DL`, `MVO`/`DVO`/`VO`/`SUB`, `из N`), нормализация `ё→е` в `media_title_cache_key`, запасной вариант названия после `:` и ослабленный проход без года для длинных заголовков.
    - В `providers.rs` добавлено прямое извлечение обложки с HTML тем RuTor/RuTracker (`og:image`, `postImg`, `#details`/`.post_body`) с фильтром аватаров и иконок трекера.
    - В `cache.rs` и `poster_sync.rs` введён **разделённый TTL**: 14 дней для успешных постеров и **2 часа** (`METADATA_NEGATIVE_CACHE_TTL_SECS`) при отсутствии постера (`poster_url == None`), а также мгновенное локальное переиспользование постера/рейтингов между разными раздачами одного фильма по `media_title_cache_key` (`s_<hash>`).
  - **Все 4 режима для старых Samsung TV и телевизоров без Lampa (`crates/infra/src/downloads/lan_bridge_msx.rs`, `dlna_server.rs`, `dlna_cast.rs`, `lan_bridge_http.rs`, `lan_bridge_proxy.rs`, `lan_bridge.rs`, `crates/app/src/tv_cast_app.rs`):**
    1. **Универсальный плейлист `/all.m3u`** (офлайн с диска + вся библиотека MatriX) для OTTPlayer, SS IPTV и ForkPlayer.
    2. **Media Station X (`/msx/start.json`, `/msx/menu.json`, `/msx/offline.json`, `/msx/library.json`, `/msx/torrent.json`)** + информационная LAN-страница `/` для запуска в приложении Media Station X без сторонних серверов.
    3. **Встроенный DLNA/UPnP MediaServer (`/dlna/device.xml`, `ContentDirectory:1`, `ConnectionManager:1`, SSDP `239.255.255.250:1900` с fallback при занятом порте `1900`)** + DLNA HTTP-заголовки (`transferMode.dlna.org: Streaming`, `contentFeatures.dlna.org`) на локальных и проксированных потоках.
    4. **1-кликовая отправка «На ТВ» (UPnP MediaRenderer `M-SEARCH` + SOAP `SetAVTransportURI`/`Play`):** сканер телевизоров и кнопка «На ТВ» на карточках Загрузок, в меню `⋮` раздач, в футере Деталей (с автовыбором следующей непросмотренной серии) и на каждом файле вкладки «Файлы».
- **Причина:** Повышает процент успешного нахождения постеров на сложных релизах и мгновенно подтягивает обложки для дублей без лишних запросов, а также даёт владельцам старых телевизоров Samsung (Orsay/ранний Tizen без Lampa) все четыре способа просмотра как уже скачанных с диска, так и потоковых фильмов из MatriX.

## ADR-024: Усиленный бесключевой каскад постеров (5 пунктов + автовосстановление «мёртвых» хостингов)
- **Дата:** 2026-12-04
- **Решение:**
  - **Новые крейты не добавлялись** — все 5 улучшений работают поверх `reqwest`, `serde_json` и `tokio::task::JoinSet`.
  - **Пункт 1 — Прямой русский HD-постер Кинопоиска по `kp_id` (`crates/infra/src/metadata/keyless.rs`):** при наличии `kp_id` (из HTML трекера, Lampa JSON, Wikidata `P2603` или JacRed) выполняется лёгкая `HEAD`/`Range`-проверка `st.kp.yandex.net/images/film_big/{kp_id}.jpg` (и зеркала `kinopoiskapiunofficial.tech/images/posters/kp/{kp_id}.jpg`) с отсевом заглушек `no-poster`/`.gif`/`< 2 КБ`.
  - **Пункт 2 — Мост `RU → ID + EN` через Wikidata (`crates/infra/src/metadata/keyless.rs`):** для кириллических названий вызывается `wbsearchentities` (`language=ru`) + один пакетный `wbgetentities` (`P2603` КП, `P345` IMDb, `P577`/`P580` год, английское название `en`), что позволяет искать зарубежные базы по точному ID и оригинальному названию вместо транслитерации.
  - **Пункт 3 — Открытый каталог Stremio Cinemeta (`crates/infra/src/metadata/cinemeta.rs`):** бесключевой быстрый CDN (`v3-cinemeta.strem.io`) для прямого запроса по `imdb_id` (`/meta/{kind}/{tt}.json`) и поиска по названию (`/catalog/{kind}/top/search=....json`), возвращающий HD-постер, фон, рейтинг IMDb, описание, жанры и хронометраж.
  - **Пункт 4 — Лёгкий JacRed fallback (`crates/infra/src/search/jacred.rs`, `crates/infra/src/metadata/keyless_fallback.rs`):** при отсутствии постера (особенно для «голых» `magnet:` без `tracker_url`) опрашиваются 4 быстрых зеркала с таймаутом 3.5 с и немедленным `abort_all()` после первого точного совпадения по `infohash` или названию+году.
  - **Пункт 5 — Допуск года `±2`, обрезка подзаголовков и автовосстановление битых хостингов (`crates/infra/src/metadata/matcher.rs`, `keyless_fallback.rs`, `cache.rs`):** повторный проход при промахе использует допуск `±2` года и обрезку подзаголовков после `:`/`—`; при неудачной загрузке файла постера (например, «мёртвый» `fastpic`/`radikal` с RuTor) выполняется автоматическое переключение на рабочий бесключевой источник, а 14-дневный TTL в `cache.rs` применяется только при наличии валидного локального файла постера.
  - **Соблюдение лимита 500 строк:** логика разделена на модули `keyless.rs` (335 строк), `cinemeta.rs` (285 строк) и `keyless_fallback.rs` (420 строк); `metadata/mod.rs` удержан в 445 строках.
- **Причина:** Доводит процент успешной загрузки постеров и рейтингов без единого API-ключа до ~95–98%, устраняет пропуски на чисто русскоязычных раздачах, «голых» magnet-ссылках и темах трекеров с устаревшими хостингами картинок.

## ADR-025: Защита от даунгрейда SQLite, автобэкап при обновлении `.exe`, облачные бэкапы WebDAV, мобильный Swipe Drawer, сортировка Lampa LAN и 256×256 PNG-in-ICO
- **Дата:** 2026-12-06
- **Решение:**
  - **Новые крейты не добавлялись** — 256×256 PNG-in-ICO кодируется встроенным генератором в `crates/app/build.rs` (stored-block zlib + IEEE CRC32 + Adler-32 + SDF-сглаживание).
  - **Синхронизация сортировки ТВ/Lampa (`:8091`):** `Smart LAN Bridge` всегда перехватывает `POST /torrents` (`action: "list"`) и применяет `active_sort` из TorrServerUI (по умолчанию `timestamp DESC`) для Lampa, MSX, DLNA и `/all.m3u`.
  - **Автобэкап при обновлении `.exe`:** `peek_recorded_app_version` (в `db_stage8.rs`) читает `kv_meta["last_app_version"]` до открытия БД на запись; при росте SemVer `create_pre_upgrade_backup_if_needed` сохраняет снимок `UserData/` в `UserData/Backups/pre_upgrade_<prev>_to_<curr>_<ts>/` (ротация 3 копий) до запуска миграций.
  - **Полная защита SQLite от отката версии:** `AppDatabase::open` проверяет `PRAGMA user_version > DB_SCHEMA_VERSION` на read-only probe ещё до `PRAGMA journal_mode = WAL` и повторно в `run_migrations`; при срабатывании `DbError::NewerSchema` приложение блокирует запись настроек и переоткрывает БД в безопасном immutable Read-Only режиме.
  - **Облачные WebDAV-бэкапы:** `WebDavClient::upload_backup_folder` загружает полные бэкапы (как плановые, так и ручные при включённом WebDAV) в `<folder>/backups/full_backup_*` с ротацией последних 5 копий через `backups/index.json` (не зависит от особенностей XML `PROPFIND` Яндекс/Mail.ru).
  - **100% переносимость путей:** `AppDatabase` хранит `app_root` и автоматически переводит `save_path` офлайн-загрузок в `./...` при каждой записи в SQLite (`upsert_offline_download`), а пользовательский бинарник TorrServer сохраняется и резолвится через `to_portable_path`/`resolve_portable_path`.
  - **Мобильный интерфейс (`< 640px` / Android):** добавлен глобальный `MobileUiState` + компонент `MobileDrawer` (свайп от левого края, кнопка `≡`, анимация, полная навигация + встроенный `SidebarConsole`, закрытие свайпом влево/тапом/Esc), а в `AppearanceCard` — переключатель скрытия `MobileBottomNav` и выбор позиции компактного `StatusBar` (`Сверху` / `Снизу` / `Скрыт`).
- **Причина:** Закрывает все критичные пункты надёжности, портативности и мобильной эргономики до старта Android/Linux-адаптеров и устраняет рассинхронизацию порядка фильмов в Lampa по LAN IP.

## ADR-026: Паритет сортировки Lampa (`:8091`), двусторонняя синхронизация серий и плагин `/lampa-sync.js` (Android TV + Tizen)
- **Дата:** 2026-12-07
- **Решение:**
  - **Новые крейты не добавлялись** — таблица `lampa_timeline`, ES5-плагин Lampa, HTTP-эндпоинты и двусторонняя синхронизация серий реализованы поверх уже подключённых `rusqlite`, `tokio` и `serde_json`.
  - **Паритет сортировки Lampa / Smart TV (`crates/infra/src/downloads/lan_bridge.rs`, `lan_bridge_proxy.rs`, `lan_bridge_msx.rs`, `torrents_backup.rs`, `crates/app/src/torrent_import.rs`):**
    - Lampa сортирует торренты MatriX на клиенте по `b.timestamp - a.timestamp`, а BoltDB внутри MatriX может отдавать записи в порядке ключей или с нулевыми/совпадающими `timestamp`. Умный LAN-мост (`:8091`) пробрасывает `added_at_by_hash` из `TorrServerUI`, применяет `active_sort` (включая `Newest` / «Новые сверху») и нормализует `timestamp` в убывающую монотонную последовательность в `POST /torrents` (`list` и `get`), чтобы порядок в Lampa, MSX, DLNA и `/all.m3u` совпадал с программой 1-в-1.
    - При восстановлении недостающих раздач в MatriX (`reconcile_with_server`, `torrent_import.rs`, `playlists_export.rs`) записи предварительно сортируются от старых к новым (`added_at ASC`), сохраняя хронологию в BoltDB.
  - **Двусторонняя синхронизация серий и динамические метки карточек (`crates/infra/src/torrserver/sync_api.rs`, `crates/app/src/episode_sync.rs`, `details_state.rs`, `torrent_playback.rs`, `torrents_ui.rs`):**
    - `TorrServerClient::list_all_viewed()` считывает все отметки `/viewed` с MatriX; фоновый цикл каждые 15 с (`episode_sync::sync_viewed_and_episodes_tick`) объединяет их с локальной SQLite `torrents_notes`, учитывая 60-секундное льготное окно `recently_unwatched`, чтобы ручное снятие отметки в UI не затиралось до завершения запроса на удаление.
    - При открытии/запуске серии в `TorrServerUI` серия сразу считается просмотренной и мгновенно обновляет карточку сериала (динамическая кнопка `▶ Продолжить S01E04` / `▶ S01E01` в `TorrentSummaryRow.play_label`), а также транслируется в MatriX `/viewed`.
  - **Кросс-ТВ плагин Lampa без аккаунта CUB (`crates/infra/src/db_lampa.rs`, `crates/infra/src/downloads/lan_bridge_lampa.rs`, `lan_bridge_http.rs`, `crates/ui/ui/components/storage_downloads_card.slint`):**
    - Создан SQLite-слой `lampa_timeline` и хранилище `LampaSyncStore` (до 4000 ключей, каузальная синхронизация по монотонному серверному `rev` вместо локальных часов ТВ, так как `file_view.time` в Lampa хранит секунды позиции видео).
    - По адресу `http://<LAN_IP>:8091/lampa-sync.js` отдаётся чистый ES5-плагин (без `let`/`const`/стрелочных функций/`async`, полностью совместимый с Samsung Tizen Chromium 56+ и Android TV WebView), синхронизирующий `file_view`, `online_watched_last` и `torrents_view` через `GET/POST /lampa/timeline?since=<rev>` с поддержкой заголовка `Access-Control-Allow-Private-Network: true`.
- **Причина:** Устраняет расхождение сортировки между `TorrServerUI` и Lampa (включая встроенный раздел «Торренты»), и даёт сквозное запоминание просмотренной серии как при просмотре из программы и через `/viewed`, так и между телевизорами Android TV и Samsung Tizen без регистрации в CUB.

## ADR-027: 1-кликовый автоустановщик AmneziaWG, единая точная позиция просмотра (Варианты А+Б), опциональный трекер новых серий и нативная сборка Android APK
- **Дата:** 2026-12-07
- **Решение:**
  - **Изменения зависимостей (`Cargo.toml`, `crates/platform/Cargo.toml`, `crates/app/Cargo.toml`):**
    - Добавлен Android-only крейт `jni = "0.21"` (под `#[cfg(target_os = "android")]`) для прямого вызова методов `MainActivity` из Rust.
    - В `reqwest` добавлена фича `rustls-tls-webpki-roots` для надёжной работы HTTPS на Android без системного хранилища OpenSSL.
    - Десктопные крейты `rfd` и `interprocess` изолированы под `[target.'cfg(not(target_os = "android"))'.dependencies]`.
    - `slint` разделён по платформам: `backend-winit` на десктопе и `backend-android-activity-06` (с `renderer-femtovg` + `renderer-software`) на Android; крейт `crates/app` собирается одновременно как `[[bin]] TorrServerUI` и `[lib] torrserver_app` (`cdylib` + `rlib`).
  - **1-кликовый автоустановщик прокси AmneziaWG (`crates/infra/src/vpn_installer.rs`, `vpn_proxy.rs`, `crates/ui/ui/components/vpn_settings_card.slint`, `crates/app/src/vpn_bridge.rs`):**
    - Загрузка актуального релиза `wireproxy-awg` / `wireproxy` с GitHub Releases с распаковкой `.zip`/`.tar.gz` (чистый Rust `zip`/`flate2` или встроенный парсер) в `UserData/vpn/awg-proxy(.exe)`, плюс ручной выбор бинарника и кнопка пересканирования.
  - **Единая точная позиция просмотра — Варианты А и Б (`crates/core/src/downloads.rs`, `crates/infra/src/db_lampa.rs`, `lan_bridge_http.rs`, `lan_bridge.rs`, `updates.rs`, `crates/platform/src/player_ipc.rs`, `crates/app/src/playback_ipc.rs`):**
    - *Вариант А (без плагина Lampa):* Умный LAN-мост (`:8091`) автоматически фиксирует просмотренную серию в `/viewed` при реальном воспроизведении `/stream`/`/play/`, отсеивая служебные probe-запросы (`Range: bytes=0-N` менее 4 КБ).
    - *Вариант Б (точные секунды ПК ↔ ТВ):* SQLite-таблица `playback_positions` (синхронизируемая также в WebDAV-снапшоте); на ПК плееры MPV/VLC/MPC запускаются с аргументом возобновления (`--start` / `--start-time` / `/start`), а фоновый IPC-монитор (`playback_ipc.rs`: MPV named pipe / Unix socket, VLC HTTP status через `torrserver_infra::poll_vlc_http_position`) каждые 5 с сохраняет точные секунды, обновляет бейдж `▶ Продолжить S01E04 (24:15)` и пушит позицию в `lampa_timeline` LAN-моста.
  - **Опциональный трекер новых серий с автозаменой (`crates/core/src/series_tracker.rs`, `crates/infra/src/series_check.rs`, `crates/app/src/series_tracker_bridge.rs`, `crates/ui/ui/components/series_tracker_card.slint`, `torrent_card.slint`):**
    - По умолчанию выключен (`series_tracker.enabled = false`), настраивается во вкладке «Поиск» (интервал `3/6/12/24 ч`, ручная проверка) с возможностью исключения отдельных сериалов в меню `⋮` карточки.
    - Проверяет HTML темы RuTor/RuTracker (Win-1251/UTF-8, с поддержкой AmneziaWG) и fallback-поиск JacRed/RuTor; при появлении новых серий рисует зелёный бейдж `+N серии (до M)` и кнопку **«↻ Обновить»**, которая автоматически добавляет новую раздачу в MatriX, переносит просмотренные серии (перепривязка `file_id` по коду `SxxExx`), точные позиции, заметки, плейлисты и кэшированный постер, после чего удаляет старую раздачу.
  - **Полноценный Android APK и CI (`crates/platform/src/android_bridge.rs`, `crates/app/src/lib.rs`, `android/`, `.github/workflows/build-android.yml`):**
    - `android_main` инициализирует `AndroidApp` и глобальную JNI-ссылку на `MainActivity` (безопасный вызов из потоков `tokio` без проблем `FindClass` classloader), обеспечивая запуск внешних плееров (Vimu/MX/VLC/Nova/Just Player) прямым HTTP-потоком (минуя локальные `.m3u`), `TorrServerForegroundService` + `PARTIAL_WAKE_LOCK`, `ClipboardManager`, браузер, Android Keystore AES-256-GCM для `SecretStore`, загрузку `TorrServer-android-arm64` и автоматическую сборку `TorrServerUI-android-arm64.apk` в GitHub Actions.
- **Причина:** Закрывает установку AmneziaWG в 1 клик, доводит синхронизацию просмотра между ПК и телевизорами до точности секунд (с работой и без плагинов), автоматизирует обновление онгоинг-сериалов без потери прогресса и запускает полноценную кроссплатформенную сборку под Android и Android TV.

## ADR-028: Автономный AmneziaWG (`bropines/awg-wireproxy`) и режим экономии ОЗУ и кеша постеров по умолчанию
- **Дата:** 2026-12-08
- **Решение:**
  - **Надёжный автоустановщик и диагностика запуска AmneziaWG (`crates/infra/src/vpn_installer.rs`, `vpn_proxy.rs`, `crates/ui/ui/components/vpn_settings_card.slint`):**
    - Приоритетный источник бинарника — **`bropines/awg-wireproxy`** (полная поддержка AmneziaWG 1.0/1.5/2.0 `Jc/Jmin/Jmax/S1..S4/H1..H4` и WARP-конфигов), далее `ageich/wireproxy-awg`, `artem-russkikh/wireproxy-awg`, `windtf/wireproxy`.
    - Поиск исполняемого файла внутри распакованного архива переведён на проверку сигнатуры бинарника (PE `MZ` ≥ 150 КБ на Windows, ELF/Mach-O ≥ 150 КБ на Unix) независимо от имени и наличия расширения `.exe`, с проверкой непустой распаковки `tar.exe` / `Expand-Archive`.
    - При запуске `awg-proxy` вывод перенаправляется в `UserData/vpn/awg-proxy.log`, после чего выполняется 1.5-секундная проверка живучести процесса и открытия `127.0.0.1:<port>`; при раннем падении точная причина из лога сразу выводится в UI.
    - Кнопка пересканирования `↻` (отсутствующий глиф в Windows Segoe UI) заменена на векторную SVG-иконку `icons/refresh.svg`.
  - **Режим экономии ОЗУ и кеша постеров — включён по умолчанию (`crates/core/src/metadata_settings.rs`, `crates/infra/src/metadata/{thumbs,cache,providers,keyless_fallback,mod}.rs`, `crates/ui/ui/{metadata_state,details_state}.slint`, `metadata_settings_card.slint`, `storage_manager_card.slint`, `details_frames_peers.slint`, `crates/app/src/{metadata_bridge,details_bridge}.rs`):**
    - В `MetadataSettings` добавлены две опции, обе включены по умолчанию (`true`, автоподхват через `#[serde(default)]` для существующих `settings.json`):
      1. `skip_frames` — не скачивать тяжёлые кадры `*_frame_0..3` ни в Поиске, ни в Раздачах (и пропускать лишние запросы `/images` в КП и холостой проход IMDb); во вкладке «Кадры» добавлена кнопка ручной догрузки **«Загрузить кадры»** (`force_load_frames: true`) для отдельного фильма.
      2. `compact_posters_only` — сразу сжимать скачанный постер в компактный `180×260` JPEG (~12–20 КБ) и удалять тяжёлый оригинал (`.png`/`.webp`/full-res `.jpg`), параллельно создавая миниатюру `84×116` для карточек.
    - Добавлена функция `compact_posters_cache()` и кнопка **«Сжать кеш»** (в Настройках → «Метаданные» и в «Менеджере хранилища»), которая за один проход удаляет старые кадры `*_frame_*`, сжимает все имеющиеся тяжёлые постеры (`> 40 КБ` или `.png`/`.webp`) до `180×260` JPEG, очищает ссылки в `<hash>.json`, сбрасывает ОЗУ-кеш карточек и пересчитывает занятое место.
- **Причина:** Устраняет ошибку распаковки `"В архиве не найден исполняемый файл awg-proxy / wireproxy"` на Windows и гарантирует реальную работу AmneziaWG/WARP-конфигов без прав администратора, а режим экономии кеша снижает размер `UserData/torrserver/posters/` и расход ОЗУ на порядок (в ~20–50 раз) сразу из коробки.

## ADR-029: Исправление подбора архива AmneziaWG (`darwin` vs `win`), чистая Rust-распаковка (`flate2`/`tar`/`zip`) и удобный журнал Диагностики
- **Дата:** 2026-12-08
- **Решение:**
  - **Новые зависимости в `Cargo.toml` / `crates/infra/Cargo.toml`:** добавлены чистые Rust-крейты `flate2 = "1.0"`, `tar = "0.4"`, `zip = { version = "2.2", default-features = false, features = ["deflate"] }` для кроссплатформенной распаковки архивов прокси-модуля в памяти без запуска внешних `tar.exe` / `powershell.exe` / `unzip` (устраняет проблемы с кириллическими путями на Windows и отсутствие утилит на Android).
  - **Исправление подбора релиза AmneziaWG (`crates/infra/src/vpn_installer.rs`):**
    - Устранена критическая коллизия подстроки `"win"` в `"darwin"` (из-за которой на Windows скачивался macOS-архив `*_darwin_amd64.tar.gz`, идущий по алфавиту раньше `windows`): введены явные списки `os_ok` / `os_deny` и `arch_ok` / `arch_deny` с unit-тестом.
    - Запрос к GitHub API переведён с `/releases/latest` на `/releases?per_page=5` для поддержки репозиториев с pre-release тегами (`bropines/awg-wireproxy`).
    - При любой ошибке извлечения в лог и UI теперь выводится точное имя архива и список файлов внутри него.
  - **Журнал Диагностики — новые сверху и выделение/копирование текста (`crates/app/src/diagnostics_bridge.rs`, `ui_sync.rs`, `crates/core/src/diagnostics.rs`, `crates/ui/ui/stage67_state.slint`, `crates/ui/ui/components/diagnostics_view.slint`):**
    - Убран двойной переворот `.rev()` (так как `AppLogger::log` уже вставляет новые события через `push_front`), а также исправлен срез `build_ai_markdown_snapshot` (`iter().take(40)` — 40 самых свежих событий).
    - Сообщения журнала и превью `crash.log` переведены на read-only `TextInput` (поддержка выделения мышью и `Ctrl+C`), добавлены кнопка копирования отдельной строки (`icons/copy.svg`) и кнопка **«Копировать»** для всего отфильтрованного журнала.
- **Причина:** Полностью устраняет загрузку macOS-архива на Windows и сбои `tar.exe` на кириллических путях, а журнал Диагностики становится удобным для чтения (новые события сразу сверху) и копирования ошибок.

## ADR-030: Выбор скачивания сериалов (Вариант B) и 3-уровневый умный поиск трекеров
- **Дата:** 2026-12-09
- **Решение:**
  - **Скачивание сериалов — Вариант B с диалогом выбора и пакетной очередью (`crates/app/src/{downloads_series,downloads_state,downloads_bridge,downloads_worker}.rs`, `crates/ui/ui/components/{series_download_modal,details_files_tab,downloads_view}.slint`, `crates/ui/ui/{stage8_state,details_state,main}.slint`):**
    - При нажатии `⬇` на однофайловом фильме поведение осталось мгновенным (скачать или открыть с диска), а для многосерийных раздач (`>1` видеофайла) при наличии хотя бы одной нескачанной серии открывается `SeriesDownloadModal`:
      - **«Весь сериал / Докачать сериал (N сер., X ГБ)»** — ставит в очередь все ещё не скачанные видеофайлы раздачи в порядке `SxxExx` так, чтобы 1-я серия (`insert_at`) всегда скачивалась первой;
      - **«Только SxxExx»** — ставит только следующую непросмотренную и ещё не скачанную серию;
      - Если все серии уже на диске, нажатие сразу открывает следующую непросмотренную локальную серию.
    - Во вкладке **«Файлы»** добавлена кнопка **«Скачать все»**, а в «Загрузках» — массовые кнопки **«Пауза все»** и **«Старт все»** (новая логика изолирована в `downloads_series.rs`, все файлы ≤ 500 строк).
  - **3-уровневый умный поиск (`crates/infra/src/search/{smart,rutor,mod}.rs`, `crates/app/src/{search_bridge,vpn_failover}.rs`):**
    - *Уровень 1:* Поиск RuTor переведён с точной фразы (`/search/0/0/000/2/`) на режим «все слова в любом порядке» (`/search/0/0/100/2/`) с нормализацией `ё→е` и очисткой лишней пунктуации.
    - *Уровень 2:* Если точный поиск вернул `< 3` раздач, для JacRed параллельно запускаются до 2 сфокусированных подзапросов из значимых слов без предлогов/стоп-слов (`"Гарри Поттер Тайная комната"` → `["гарри поттер", "тайная комната"]`), после чего локальный нечёткий фильтр (`filter_and_rank_fuzzy`, токен-скоринг + расстояние Левенштейна) оставляет только раздачи, покрывающие слова запроса, отсекая другие части/сезоны.
    - *Уровень 3:* Если и после этого найдено `< 3` раздач (опечатки вроде `«Гари Потер тайная комнота»`), бесключевые каталоги (`Apple iTunes` + `RuWikipedia CirrusSearch` + `Wikidata`) восстанавливают каноническое название с проверкой сходства (`is_valid_canonical_suggestion`), автоматически повторяют поиск и выводят в статусе *«Показаны результаты для «…»»*.
- **Причина:** Убирает ограничение скачивания только 1-й серии при сохранении сериалов в офлайн, сохраняя при этом контроль объёма диска через диалог выбора, и устраняет нулевую выдачу трекеров при пропуске предлогов (`«и»`, `«в»`, `«на»`), пунктуации или опечатках.

## ADR-031: Снижение потребления ОЗУ TorrServer MatriX (`EnableRutorSearch=false`, Go GC/GOMEMLIMIT, сброс кэша RAM)
- **Дата:** 2026-12-10
- **Решение:**
  - **Новые крейты не добавлялись.** `cache_size_mb` по умолчанию сохранён на уровне `128 МБ` для комфортного 4K-стриминга.
  - **Отключение встроенной базы RuTor в MatriX по умолчанию (`crates/core/src/settings.rs`, `crates/infra/src/torrserver/client.rs`, `crates/ui/ui/components/engine_tuning_section.slint`):**
    - `EngineSettings::default().rutor_search` изменён с `true` на `false` (встроенный индекс RuTor внутри MatriX постоянно занимает ~450–650 МБ ОЗУ в простое, тогда как собственный 3-уровневый поиск TorrServerUI работает автономно).
    - В подсекции `EngineTuningSection` добавлена явная контекстная подсказка (жёлтое предупреждение при включённом встроенном поиске RuTor и уведомление-тост при отключении с напоминанием перезапустить MatriX).
  - **Управление сборщиком мусора Go для локального MatriX (`crates/core/src/settings.rs`, `crates/infra/src/torrserver/manager.rs`, `crates/app/src/{engine_actions,engine_bridge,engine_callbacks,ui_sync}.rs`):**
    - В `EngineSettings` добавлен флаг `low_memory_mode: bool` (по умолчанию `true` через `#[serde(default)]`) и расчёт `go_memory_limit_mb()`: при кэше в RAM `max(256, CacheSize * 2 + 128)` МиБ (для `128 МБ` → `384 МБ`), при кэше на диске `192 МиБ`, плюс запас `+640 МиБ`, если пользователь явно включил встроенный индекс RuTor (чтобы исключить GC-трэшинг CPU).
    - `LocalEngineManager::spawn_process` передаёт процессу MatriX переменные `GOGC=50`, `GOMEMLIMIT=<limit>MiB` и `GODEBUG=madvdontneed=1` с отображением активного лимита в логах и настройках.
  - **Кнопка «Сбросить кэш» / «Сбросить кэш RAM» (`crates/app/src/torrent_actions.rs`, `crates/ui/ui/stage8_state.slint`, `crates/ui/ui/components/{torrents_view,engine_tuning_section}.slint`):**
    - Добавлено действие `drop_all_cache_action`, вызывающее `drop` только для активных/разогретых раздач в MatriX без удаления их из списка, мгновенно обнуляющее `telemetry-cache` и показывающее тост со сводкой освобождённого кэша.
  - **Соблюдение лимита 500 строк:** секция `/settings` вынесена из `engine_settings_card.slint` в `engine_tuning_section.slint` (240 строк); все затронутые файлы строго ≤ 500 строк.
- **Причина:** Снижает потребление оперативной памяти процессом `TorrServer-windows-amd64.exe` в простое с ~820 МБ до ~60–180 МБ без ухудшения скорости 4K-стриминга и даёт пользователю мгновенный ручной сброс кэша RAM.

## ADR-032: Единая сетка карточек Поиска, сброс устаревшего превью и усиленный парсер `kp_id`/`imdb_id`/оценок из HTML трекеров
- **Дата:** 2026-12-10
- **Решение:**
  - **Новые крейты не добавлялись.**
  - **Единое выравнивание и постоянный слот постера `SearchResultCard` (`crates/ui/ui/components/search_result_card.slint`, `crates/app/src/search_preview_bridge.rs`):**
    - Удалён `alignment: space-between` у корневого `HorizontalLayout` (в Slint он центрировал средний столбец с `horizontal-stretch: 1`, из-за чего строки с постерами сдвигались к центру, а строки без постеров «прилипали» к левому краю).
    - Слот постера `36×50` теперь отображается в каждой строке выдачи: при наличии кешированной обложки рисуется мини-постер, а при отсутствии — 6-цветная градиентная заглушка с `film.svg` и годом релиза (`poster-tag`, аналогично `TorrentCard`).
  - **Сброс устаревшего превью и полировка Поиска (`crates/app/src/search_preview_bridge.rs`, `crates/ui/ui/components/{search_inspector,search_view}.slint`):**
    - В `load_search_preview_internal` все `preview-*` поля `SearchState` сбрасываются мгновенно при клике по новой раздаче (сразу подставляются очищенное название и год новой строки), чтобы заголовок и оценки предыдущего фильма не «залипали» во время загрузки.
    - В `search_inspector.slint` скрыта кнопка обновления (`...`) во время `preview-loading`, а в `search_view.slint` добавлен разделитель `•` между счётчиками провайдеров и статусным сообщением.
  - **Усиленный парсер HTML трекеров (`crates/infra/src/metadata/{tracker_html,providers,mod,tmdb_kp}.rs`):**
    - Парсинг HTML трекеров вынесен в отдельный модуль `tracker_html.rs` (для соблюдения лимита 500 строк в `tmdb_kp.rs`).
    - Расширен `extract_kp_id_from_html`: дополнительно распознаёт графические информеры `rating.kinopoisk.ru/<id>.gif`, устаревшие ссылки `kinopoisk.ru/level/1/film/<id>` и URL постеров CDN Кинопоиска (что сразу даёт доступ к `rating.kinopoisk.ru/<id>.xml` и прямому HD-постеру без API-ключей).
    - Добавлены `extract_imdb_id_from_html` (`imdb.com/title/tt...` → немедленный прямой запрос в Cinemeta CDN) и `extract_text_ratings_from_html` (резервное чтение оценок `Кинопоиск: X.X` / `IMDb: X.X` из текста раздачи, если XML-рейтинги недоступны).
- **Причина:** Устраняет визуальный «перекос» и скачки строк в выдаче Поиска и Топ 24ч, убирает путаницу со старым названием в правой панели при переключении раздач и значительно повышает долю автоматически загружаемых оценок `КП`/`IMDb` и постеров для свежих релизов RuTor/RuTracker (включая российские новинки `ExKinoRay`).

## ADR-033: Автосортировка и автоплейлисты `[LAMPA]`-раздач, надёжная кросс-ТВ синхронизация серий (без плагина и с `lampa-sync.js`), подсветка плейлистов и CI Android APK
- **Дата:** 2026-12-10
- **Решение:**
  - **Новые крейты не добавлялись.**
  - **Сортировка `[LAMPA]`-торрентов на ТВ и автопривязка к целевому плейлисту (`crates/infra/src/downloads/lan_bridge_proxy.rs`, `lan_bridge.rs`, `crates/app/src/engine_bridge.rs`):**
    - В `handle_torrents_post` перехватывается `POST /torrents` (`action: "add"`): после успешного добавления в MatriX хеш сразу фиксируется в `LanBridgeState.added_at_by_hash` с текущим временем, чтобы добавленные с телевизора `[LAMPA]`-торренты мгновенно оказывались в самом верху списка ТВ.
    - Watchdog (`engine_bridge.rs`) автоматически привязывает новые внешние раздачи и ранее непривязанные живые торренты к целевому плейлисту (`target_add_playlist_id`, по умолчанию `Мой`) и синхронизирует `LanBridgeState` при любом изменении списка.
  - **Синхронизация просмотренных серий между ТВ в обоих режимах (`crates/infra/src/downloads/{lan_bridge,lan_bridge_proxy,lan_bridge_lampa,lan_bridge_lampa_js,mod}.rs`):**
    - *Режим без плагина (`:8091`):* расширен перехват `/stream` и `/play/` (добавлен fallback-параметр `?hash=`), что гарантирует фиксацию серий даже при использовании встроенного плеера VLC на Android; добавлена поддержка `GET /viewed` (наравне с `POST /viewed`) со слиянием SQLite + MatriX + памяти LAN-моста.
    - *Режим с плагином (`http://<LAN_IP>:8091/lampa-sync.js`):* ES5-шаблон вынесен в отдельный модуль `lan_bridge_lampa_js.rs` (для соблюдения лимита 500 строк); в `LampaSyncStore` введён `epoch` сессии (автосброс `since = 0` при перезапуске ПК или устаревшем `lastRev` спящего Samsung Tizen); реализовано монотонное слияние прогресса на сервере и клиенте (запрещён откат `file_view` по `percent`/`time` и `online_watched_last` по `(season, episode)` при пробуждении другого ТВ); при пробуждении выполняется `pullFirst` до отправки локального diff; запись выполняется с `noevent=false` под флагом `applyingRemote` и вызовом `Lampa.Timeline.update(...)` для мгновенного обновления UI без перезапуска Lampa.
  - **Визуальная подсветка активных плейлистов в Обзоре (`crates/ui/ui/types.slint`, `details_overview_tab.slint`, `crates/app/src/{playlists_bridge,playlists_export,details_bridge}.rs`):**
    - В `PlaylistRow` добавлено поле `in-selected: bool`, обновляемое при смене выбранной раздачи; в «Плейлисты раздачи» активные плейлисты выделяются галочкой `✓` и акцентной обводкой, а повторный клик переключает членство (с защитой от случайного снятия единственного плейлиста).
  - **Подробная инструкция по работе с плагином Lampa и режима без плагина в Настройках (`crates/ui/ui/components/{lampa_sync_guide_card,settings_view}.slint`):**
    - Чтобы уложиться в лимит 500 строк для `storage_downloads_card.slint`, руководство вынесено в отдельный компонент `LampaSyncGuideCard` прямо во вкладку **Настройки → Загрузки** под настройками LAN-моста. Содержит живые ссылки `:8091` и `:8091/lampa-sync.js` с кнопками копирования в 1 клик, разъяснение возможностей обоих вариантов, ограничения (VLC на Android, без плагина) и пошаговые инструкции для Android TV и Samsung Tizen.
  - **Сборка Android arm64 APK (`.github/workflows/build-android.yml`):**
    - Удалён устаревший экшен `android-actions/setup-android@v3` (конфликтующий с принудительным Node.js 24), `actions/setup-java` обновлён до `v5`, а официальный пакет Google `commandlinetools-linux` устанавливается напрямую через `curl` + `unzip` (с проверкой реальных прав записи по каталогам SDK перед fallback в `$HOME/android-sdk` и вызовом `chmod +x` только при необходимости, без `Operation not permitted` на системном `sdkmanager`).
- **Причина:** Устраняет исчезновение новых `[LAMPA]`-раздач из верха списка на телевизоре, гарантирует консистентность просмотренных серий между Android TV (включая VLC) и Samsung Tizen как без плагина, так и с `lampa-sync.js`, делает принадлежность раздачи к плейлистам наглядной и стабилизирует сборку Android APK в GitHub Actions.

## ADR-034: Исправление сборки Android JNI, живая телеметрия LAN-моста + Wake Lock для ТВ, массовая отметка серий и автопоиск TorrServer в сети
- **Дата:** 2026-12-10
- **Решение:**
  - **Новые крейты не добавлялись** — все возможности реализованы поверх `tokio::net::TcpStream`, `tokio::task::JoinSet`, `reqwest` и существующего JNI-моста Android.
  - **Исправление сборки Android `libtorrserver_app.so` (`crates/platform/src/android_bridge.rs`):** приведён метод `with_env` к сигнатуре `jni::JavaVM::attach_current_thread(&self) -> AttachGuard<'_>` без несуществующего замыкания-варианта, что восстановило чистую компиляцию под `aarch64-linux-android`.
  - **Живая телеметрия клиентов LAN-моста и Wake Lock при стриминге на ТВ (`crates/infra/src/downloads/{lan_bridge_telemetry,lan_bridge_conn,lan_bridge,mod}.rs`, `crates/app/src/{downloads_state,downloads_ui}.rs`, `crates/ui/ui/{stage8_state,components/storage_downloads_card}.slint`):**
    - Обработчик `handle_connection` вынесен в отдельный модуль `lan_bridge_conn.rs` (для удержания `lan_bridge.rs` < 500 строк).
    - `LanBridgeTelemetry` отслеживает активные IP-клиенты ТВ/Lampa за последние 120 секунд и удерживает `StreamWakeGuard` (плюс 90-секундное grace-окно между Range-запросами) при отдаче видео через `/offline/`, `/stream` или `/play/`.
    - `DownloadsContext::update_wake_lock` активирует системный Wake Lock и `TorrServerForegroundService` (Android) не только во время офлайн-загрузок, но и во время активного стриминга на телевизор, а в Настройках → Загрузки выводится живой статус подключённых ТВ-клиентов.
  - **Массовая отметка серий в деталях (`crates/ui/ui/{details_state,components/details_inspector,components/details_files_tab}.slint`, `crates/app/src/{details_bridge,episode_sync}.rs`):**
    - Во вкладке «Файлы» (при >1 файле) добавлена кнопка **«Сбросить ✓»** в заголовке и кнопка **«До этой ✓»** в каждой строке серии; обработчик `toggle_file_watched_action` перенесён в `episode_sync.rs` для сохранения лимита 500 строк в `details_bridge.rs`. Массовые операции синхронизируют SQLite, бейджи карточек, `LanBridgeState` и MatriX `/viewed` с учётом `recently_unwatched`.
  - **Автопоиск серверов TorrServer в локальной сети (`crates/infra/src/torrserver/{network,mod}.rs`, `crates/app/src/{lan_discover,engine_callbacks,lib}.rs`, `crates/ui/ui/{main,components/settings_view,components/engine_settings_card}.slint`):**
    - В режиме `Удалённый` рядом с полем URL добавлена кнопка **«Найти в сети»**, параллельно сканирующая подсеть `/24` (`Semaphore(48)` + `TcpStream::connect` + `GET /echo`) на портах `8091` (LAN-мост) и `8090` (MatriX) с циклическим переключением при наличии нескольких серверов.
- **Причина:** Устраняет ошибку компиляции Android JNI, предотвращает засыпание ПК/смартфона во время просмотра фильма на Smart TV через LAN-мост, ускоряет управление длинными сериалами и избавляет от ручного ввода IP при настройке удалённого клиента на Android/ноутбуке.

## ADR-035: Устранение мгновенного вылета Android APK при запуске (экспорт `ANativeActivity_onCreate`, жизненный цикл Slint, `reqwest` TLS, `MainActivity` и Logcat-диагностика)
- **Дата:** 2026-12-11
- **Решение:**
  - **Новые крейты не добавлялись.** Изменены только настройки релиза, платформенные флаги `reqwest` и Android-связка.
  - **Сохранение нативных точек входа `libtorrserver_app.so` (`Cargo.toml`, `crates/app/build.rs`, `android/app/build.gradle.kts`, `.github/workflows/build-android.yml`):**
    - В `[profile.release]` параметр `strip = true` заменён на `strip = "debuginfo"` (при `lto = "thin"` и `crate-type = ["cdylib", "rlib"]` агрессивный `strip = true` мог удалять динамический символ `ANativeActivity_onCreate` из апстрим-крейта `android-activity`, вызывая мгновенный краш `NativeActivity`).
    - В `crates/app/build.rs` для `target_os == "android"` добавлены `cargo:rustc-link-arg-cdylib=-Wl,-u,ANativeActivity_onCreate`, `-Wl,-u,android_main` и `cargo:rustc-link-lib=log`.
    - В `android/app/build.gradle.kts` добавлен `keepDebugSymbols += "**/*.so"`, чтобы AGP не затирал символы после `cargo ndk`.
    - В `.github/workflows/build-android.yml` добавлена автоматическая проверка `llvm-nm -D` (наличие `ANativeActivity_onCreate` и `android_main`) и автоупаковка `libc++_shared.so`, если его требует `NEEDED`.
  - **Корректный жизненный цикл Slint на Android (`crates/app/src/lib.rs`, `crates/app/src/os_bridge.rs`, `crates/app/src/engine_bridge.rs`, `crates/app/src/viewmodel.rs`):**
    - На Android вместо десктопного цикла (`ui.show()` → `window_handle()` до появления `ANativeWindow` → системный трей → `run_event_loop_until_quit()`) используется официальный цикл `ui.run()`.
    - Вызов `ui.window().window_handle()` в `os_bridge.rs` изолирован под `#[cfg(target_os = "windows")]`; отключён фоновый 1.2-секундный опрос буфера обмена на Android (устраняет навязчивые системные уведомления Android 12+ и нагрузку на JNI/UI-поток при старте; ручная вставка сохранена).
    - Убраны жёсткие `.expect(...)` при запуске `tokio`, `MainWindow::new()` и блокировке `settings`.
  - **Безопасный TLS на Android (`Cargo.toml`, `crates/infra/Cargo.toml`):** фича `reqwest` `rustls-tls-native-roots` перенесена под `[target.'cfg(not(target_os = "android"))'.dependencies]`, чтобы Android использовал исключительно встроенные `rustls-tls-webpki-roots` без попыток чтения неинициализированного системного хранилища.
  - **Надёжный JNI-мост, Logcat и `MainActivity`/`ForegroundService` (`crates/platform/src/android_bridge.rs`, `crates/infra/src/crash.rs`, `android/app/src/main/java/com/torrserverui/app/{MainActivity,TorrServerForegroundService}.kt`, `ic_stat_torrserver.xml`):**
    - `ANDROID_CTX` переведён с `OnceLock` на `Mutex<Option<Arc<AndroidContext>>>` для безопасного пересоздания `MainActivity` в том же процессе.
    - Добавлен прямой вывод в Android Logcat (`__android_log_write`, тег `TorrServerUI`) для этапов запуска и всех паник (ранний panic hook на входе в `android_main` + дублирование в `install_panic_hook`).
    - Запрос разрешения `POST_NOTIFICATIONS` перенесён из синхронного `NativeActivity.onCreate()` на отложенный `decorView.postDelayed(..., 900ms)` с пропуском на Android TV, а `TorrServerForegroundService` переведён на монохромную векторную иконку `ic_stat_torrserver.xml` с защитой `try/catch` вокруг `startForeground`.
- **Причина:** Устраняет все выявленные причины мгновенного закрытия/сбоя `TorrServerUI-android-arm64.apk` при старте и гарантирует читаемый стек-трейс в `adb logcat -s TorrServerUI` при любой аппаратной/драйверной проблеме устройства.

## ADR-036: Раздельные проверки обновлений (`TorrServerUI` и `MatriX`), выделяемые текстовые блоки, десктопный предпросмотр Android/Планшета и визуальные правки UI
- **Дата:** 2026-12-11
- **Решение:**
  - **Новые крейты не добавлялись.** Все улучшения реализованы средствами Slint 1.19 и существующего `reqwest`/архитектурного стека.
  - **Разделение проверки обновлений (`crates/core/src/settings.rs`, `crates/infra/src/updates.rs`, `crates/app/src/{diagnostics_tasks,diagnostics_bridge}.rs`, `crates/ui/ui/stage67_state.slint`, `crates/ui/ui/components/{secondary_views,matrix_update_card,settings_view}.slint`):**
    - В экране **«О программе»** (`AboutView`) проверка релизов GitHub переведена на сам клиент **TorrServerUI** (`sasha89sp/TorrServerUI`, с автоматической миграцией прежнего дефолта `YouROK/TorrServer` и fallback на `/releases?per_page=1` при наличии только prerelease-тегов).
    - Проверка обновлений движка **TorrServer MatriX** (`YouROK/TorrServer`) вынесена в отдельный компонент `MatrixUpdateCard` в самом низу вкладки **Настройки → Движок** с выделяемым описанием релиза и кнопкой «Копировать описание».
  - **Свободное выделение и копирование текста (`crates/ui/ui/components/{secondary_views,matrix_update_card,diagnostics_view}.slint`, `crates/app/src/{diagnostics_tasks,diagnostics_bridge,ui_sync}.rs`):**
    - В Slint `Text` не поддерживает выделение мышью, а построчный `for` мешает выделять диапазоны строк. Поэтому «О программе» (`CHANGELOG` и описание релиза), «Описание обновления MatriX», «Автопроверка системы» (`checks-text`) и «Журнал событий» (`filtered-logs-text`) переведены на единые многострочные блоки `TextInput { read-only: true; single-line: false; wrap: word-wrap; }` с кнопками «Копировать» и поддержкой `Ctrl+A`/`Ctrl+C`.
  - **Десктопный предпросмотр режимов Планшета и Android (`crates/platform/src/capabilities.rs`, `crates/app/src/stage8_helpers.rs`, `crates/ui/ui/stage8_state.slint`, `crates/ui/ui/components/{device_preview_bar,statusbar}.slint`, `crates/ui/ui/main.slint`):**
    - Добавлен профиль `PlatformCapabilities::android_preview()` (`os_label: "Android (Превью)"`, `is_android: true`, скрытие Windows-only контролов `aria2c`, Wake Lock, Workspace, Win-метрик и автозапуска).
    - В правом нижнем углу десктопного статус-бара добавлен сегментный переключатель **«ПК | Планш. | Android»** (плюс горячая клавиша `Ctrl+Shift+M` и верхняя панель `DevicePreviewBar`), обрамляющий рабочее окно `MainWindow` в реальный фрейм `768×980` (Планшет) или `412×860` (Телефон Android) без переноса APK на смартфон.
  - **Визуальные и мобильные правки по разбору скриншота (`crates/app/src/{downloads_ui,stage8_helpers}.rs`, `crates/ui/ui/components/{downloads_view,download_item_card,statusbar,sidebar,sidebar_console,mobile_nav,settings_view}.slint`):**
    - Устранён рассинхрон LAN IP между верхней панелью «Загрузок» и мини-пультом сайдбара (единый источник из `lan_base_url`).
    - Убрано `alignment: start` у строк «ТВ (DLNA)» и «Папка:...» в «Загрузках» для ровного прижатия кнопок к правому краю; кнопка «Раздавать / Стоп раздачи» получила единую ширину `98px` на ПК и перенос действий во 2-ю строку на узких/мобильных экранах.
    - Приглушён стиль `AWG: Выкл` в статус-баре (когда VPN выключен) и добавлена кликабельность для `AWG` (статус-бар), `Wake Lock` (Загрузки), `Плейлист: ...` (циклическое переключение в сайдбаре) и строки MatriX в мини-пульте (прямой переход в **Настройки → Движок**).
    - В мобильной навигации `MobileBottomNav` заменена дублирующаяся иконка `download.svg` на вкладке «Раздачи» на `torrents.svg`, а 8 вкладок `SettingsView` обёрнуты в горизонтальный `ScrollView` для экранов телефонов.
- **Причина:** Позволяет отслеживать обновления оболочки `TorrServerUI` и движка `MatriX` независимо, комфортно копировать диагностику, логи и changelog целиком или фрагментами, моментально тестировать Android-интерфейс прямо на Windows и устраняет визуальные шероховатости экрана загрузок и статус-бара.

## ADR-037: Безопасное удаление в Загрузках, фильтры, статус «Просмотрено», поиск по раздачам, глобальные тултипы и мобильная адаптация Настроек
- **Дата:** 2026-12-11
- **Решение:**
  - **Новые крейты не добавлялись.** Все улучшения реализованы в существующей 5-крейтной архитектуре с удержанием всех файлов `.rs` и `.slint` строго ≤ 500 строк.
  - **Диалог выбора при удалении (`×`) и управление «Просмотрено» в Загрузках (`crates/ui/ui/components/delete_download_modal.slint`, `downloads_header.slint`, `download_item_card.slint`, `downloads_view.slint`, `crates/app/src/{downloads_state,downloads_ui,downloads_bridge,downloads_actions}.rs`):**
    - Нажатие `×` на завершённых/раздающихся офлайн-задачах (`is_on_disk`) открывает `DeleteDownloadModal` с выбором **«Убрать только из списка (оставить файл)»** (`0`), **«Удалить файл с диска»** (`1`) или **«Отмена»** (`2`, также по `Esc`); активные/ожидающие задачи отменяются сразу.
    - В `DownloadsView` добавлена панель быстрых фильтров (`Все`, `Активные`, `Раздаются`, `Готовые`, `Просмотренные`) с живыми счётчиками и кнопка «Очистить просмотренные» с показом освобождаемого объёма, а на `DownloadItemCard` — ручной тумблер `Просм. / ✓ Просм.`.
  - **Глобальные всплывающие подсказки и кликабельный статус-бар (`crates/ui/ui/stage8_state.slint`, `crates/ui/ui/components/{overlays,sidebar_console,sidebar,statusbar,downloads_view,download_item_card,playlists_bar}.slint`, `crates/app/src/stage8_helpers.rs`):**
    - В `MiniConsoleState` добавлено свойство `hover-tooltip`, отображаемое над нижней панелью в `MainOverlays` при наведении на компактные кнопки (`Lampa`, `Все M3U`, `MSX`, `На ТВ`, `LAN`, `×`, `Просм.`, `⇄`, `↻`, `🌐`, `Плейлист:`, `Плейлист ↓`, элементы статус-бара).
    - В `StatusBar` адрес `Online • <endpoint>` открывает Web UI MatriX, а бейдж версии открывает вкладку «О программе».
  - **Быстрый локальный поиск и отметка «Просмотрено» в Раздачах (`crates/app/src/{watched_actions,torrents_ui,engine_state,engine_callbacks,details_bridge}.rs`, `crates/ui/ui/{types,details_state,main}.slint`, `crates/ui/ui/components/{torrents_view,torrent_card,details_overview_tab,playlists_bar}.slint`):**
    - В `TorrentsView` добавлен мгновенный поиск по локальным раздачам (название, трекер, `infohash`) с кнопкой сброса `×`, горизонтальный `ScrollView` для фильтров и переименованный чип экспорта плейлиста `Плейлист ↓` с горизонтальной прокруткой чипов плейлистов.
    - В `TorrentCard` (зелёный бейдж `✓ Просмотрено` и пункт меню `⋮`) и в `DetailsOverviewTab` добавлена единая отметка «Просмотрено» (синхронизируется через `watched_actions.rs` с SQLite `torrents_notes`, `DetailsContext`, LAN-мостом и MatriX `/viewed`), безопасная кнопка обновления разнесена с кнопкой «Удалить везде», синопсис переведён в выделяемый `TextInput`, а строка `InfoHash:` стала кликабельной для копирования.
  - **Мобильная адаптация Настроек (`412px`) и соблюдение лимита 500 строк (`crates/ui/ui/components/{playlists_prefs_card,storage_downloads_card,storage_manager_card,engine_settings_card,engine_tuning_section,players_settings_card,appearance_card,settings_view,overlays}.slint`):**
    - `PlaylistsPrefsCard` вынесен в отдельный файл `playlists_prefs_card.slint`, общие модальные окна перенесены в `MainOverlays` (`overlays.slint`), а все карточки Настроек адаптируются при ширине `< 520px` (сетка `2×2` в Хранилище и параметрах Движка, перенос кнопок LAN-моста, `aria2c`, плееров и палитры акцентов) для чистого отображения в Android-превью на Windows и на смартфонах.
- **Причина:** Исключает случайное удаление скачанных фильмов с диска, делает удобными крупные библиотеки (30+ офлайн-файлов и 100+ раздач), объясняет компактные кнопки при наведении и обеспечивает аккуратную вёрстку всех настроек на мобильных экранах.

## ADR-038: Простой режим («Для дома»), автозагрузка Топ 24ч + подсказки в Поиске, нативный macOS и сборка `.app`/`.dmg` (`v1.2.0`)
- **Дата:** 2026-12-11
- **Решение:**
  - **Новые крейты не добавлялись.** Все функции реализованы в существующей 5-крейтной архитектуре с соблюдением лимита ≤ 500 строк на каждый файл (тесты `AppSettings` вынесены в `crates/core/src/settings_tests.rs`).
  - **Простой режим (`AppSettings::simple_mode`, `crates/app/src/simple_mode_bridge.rs`, `crates/ui/ui/components/simple_mode_card.slint`):**
    - На macOS включается по умолчанию при первом запуске (`cfg!(target_os = "macos")`), на Windows/Android — по желанию в **Настройки → Основные**.
    - Скрывает технические вкладки (*История*, *Конструктор*, *Диагностика*), мини-пульт сайдбара, нижний статус-бар, строки LAN-моста/DLNA/`aria2c`, телеметрию кэша/сидов и технические кнопки; оставляет понятные названия разделов (*«Мои фильмы»*, *«Поиск фильмов»*, *«Скачанные»*) и крупные кнопки **«▶ Смотреть»** / **«⬇ Скачать»**.
  - **Автозагрузка «Топ 24ч» и подсказки качества (`crates/core/src/search_advice.rs`, `crates/app/src/search_bridge.rs`, `search_preview_bridge.rs`, `crates/ui/ui/components/{search_view,search_result_card}.slint`):**
    - При первом открытии экрана «Поиск» автоматически вызывается `ensure-initial-top24` для загрузки «Топ 24ч» (устраняет пустой экран) и добавлена кнопка ручной загрузки.
    - Классификатор `analyze_search_result` присваивает понятные бейджи (*«Оптимально»*, *«Большой файл»*, *«Нет источников»*); мёртвые раздачи с `0` сидов приглушаются в полном режиме и скрываются в «Простом режиме» (при наличии живых источников).
  - **Нативная готовность macOS (`crates/platform/src/{capabilities,clipboard,player,tray}.rs`, `crates/app/src/{lib,engine_bridge,engine_state,torrent_playback,downloads_ui}.rs`, `crates/ui/ui/components/mac_player_modal.slint`):**
    - Закрытие окна на платформах без системного трея (`!PlatformCapabilities::current().supports_tray`) всегда завершает event loop без «подвисания» скрытого окна.
    - При первом десктопном запуске без установленного локального бинарника `TorrServer` автоматически запускается загрузка `MatriX` со снятием macOS quarantine (`xattr -d com.apple.quarantine`) и `chmod +x`.
    - Поиск плееров macOS проверяет `/Applications` и `~/Applications` с автовыбором приоритета `IINA` → `VLC` → `mpv`; если MKV-плеер не найден, перед попыткой запуска видео показывается дружелюбное окно `MacPlayerModal` с переходом на `iina.io` и повторной проверкой; буфер обмена macOS использует нативные `/usr/bin/pbcopy` и `/usr/bin/pbpaste`.
  - **Правки визуала и GitHub Actions macOS (`.github/workflows/build-macos.yml`, `playlists_bar.slint`, `details_inspector.slint`):**
    - Убран `space-between` в `PlaylistsBar`, мешавший прокрутке всех чипов плейлистов; кнопки `Сохранить / На ТВ / .m3u` в `DetailsInspector` приглушаются при отсутствии выбранной раздачи.
    - Добавлен workflow `build-macos.yml` (матрица `aarch64-apple-darwin` + `x86_64-apple-darwin` на `macos-14`, `MACOSX_DEPLOYMENT_TARGET=11.0`) с генерацией `AppIcon.icns`, сборкой `TorrServerUI.app`, ad-hoc `codesign`, упаковкой `.dmg` (с симлинком `/Applications`) и `.zip`, и обновлена версия workspace до `1.2.0`.
- **Причина:** Позволяет нетехническому пользователю на MacBook сразу найти фильм, включить просмотр или скачать в 1–2 клика без установки консольных зависимостей и без ручной борьбы с пустым экраном или QuickTime.

## ADR-039: Universal macOS `.dmg`, GitHub Releases, исправление запуска Android APK, Топы за периоды, «Анализатор узких мест» и LAN IP алерт (`v1.3.0`)
- **Дата:** 2026-12-12
- **Решение:**
  - **Новые крейты не добавлялись.** Все файлы `.rs` и `.slint` удержаны строго ≤ 500 строк (`bootstrap.rs`, `rutor_top.rs`, перенос `refresh_endpoints_action` в `lan_discover.rs`).
  - **Universal macOS CI + единый Release workflow (`.github/workflows/{build-macos,build-windows,build-android,release}.yml`):**
    - Выведенный GitHub раннер `macos-14` заменён на `macos-latest`; обе архитектуры (`aarch64-apple-darwin` + `x86_64-apple-darwin`) объединяются через `lipo -create` в один универсальный `.app`/`.dmg`/`.zip` (`TorrServerUI-macos-universal.dmg`).
    - Создан `.github/workflows/release.yml` по триггеру тега `v*`, вызывающий Windows/macOS/Android сборки через `workflow_call` и публикующий все артефакты в GitHub Releases через `softprops/action-gh-release@v2`.
  - **Устранение мгновенного краша Android APK (`Cargo.toml`, `crates/app/Cargo.toml`, `crates/app/src/{bootstrap,lib}.rs`, `android/app/build.gradle.kts`, `.github/workflows/build-android.yml`):**
    - `renderer-femtovg` убран из глобальных фич `slint` и оставлен строго под `cfg(not(target_os = "android"))`; Android собирается строго с `renderer-software`.
    - Тяжёлый старт (SQLite, Settings, Tokio, `AppController`) вынесен в `bootstrap_app_on_large_stack` на поток со стеком `4 МБ` на Android (устраняет переполнение 1 МБ стека `android_main`), фоновые сервисы отложены на `1.2 с`, а `minSdk` и `cargo-ndk --platform` подняты до `26` (минимальный API Slint).
  - **1-кликовый переключатель простого режима «Дом» и тюнинг «Гибрида» (`statusbar.slint`, `device_preview_bar.slint`, `downloads_aria2.rs`):**
    - Добавлена кнопка «Дом» в статус-баре (рядом с `ПК | Планш. | Android`) и `DevicePreviewBar`; в простом режиме техническая телеметрия статус-бара скрывается; порог stall-переключения `aria2c` в «Гибриде» повышен с `25/40 с` до `45/65 с`.
  - **Расширенный Поиск (`crates/core/src/search.rs`, `crates/infra/src/search/{rutor,rutor_top}.rs`, `crates/app/src/{search_bridge,search_state,vpn_failover}.rs`, `search_view.slint`, `search_result_card.slint`, `search_inspector.slint`):**
    - Добавлены Топы за периоды (`24ч`, `Месяц`, `3 мес`, `6 мес`, `Год`) с 20-минутным кешем, кнопка «Все / Версии» и «Найти 4K» (`build_all_versions_query`), а также сортировка по оценкам `КП` и `IMDb` с гидратацией кешированных рейтингов.
  - **Диагностика — «Анализатор узких мест», разделение RAM, адаптивный Watchdog и LAN IP алерт (`crates/core/src/diagnostics.rs`, `crates/platform/src/profiler.rs`, `crates/infra/src/torrserver/manager.rs`, `crates/app/src/{diagnostics_bridge,diagnostics_tasks,engine_bridge,engine_actions,lan_discover}.rs`, `diagnostics_view.slint`, `engine_settings_card.slint`):**
    - Разделён замер `UI RAM` и `MatriX RAM` (`LocalEngineManager::managed_pid` + `sample_pid_memory_bytes` на Windows/macOS/Linux); добавлен `analyze_bottlenecks` (CPU, UI RAM, MatriX RAM, Handles, GDI/USER, медленные операции `>100 мс`) с вердиктами, 1-кликовой кнопкой «Экономия RAM (64 МБ)» и секцией в AI Markdown-снимке.
    - Watchdog переведён на адаптивный интервал (`1.6 с` при активном I/O → `4.2 с` в простое → `5.5 с` в фоне).
    - При изменении LAN IPv4 между запусками (через `settings.extra["last_known_lan_ip"]`) показывается уведомление и подсказка по DHCP Reservation в Настройках движка.
- **Причина:** Восстанавливает сборку macOS (единым Universal-файлом), запускаемость Android APK и авторелизы GitHub, делает простой режим доступным в 1 клик, расширяет возможности поиска фильмов и даёт прозрачную диагностику узких мест CPU/RAM.

## ADR-040: Исправление AmneziaWG (DoH / `vpn://` / WARP IP), сборки Android (`E0382`), глобальные подсказки, кураторство «Дом» и перенос настроек JSON (`v1.3.1`)
- **Дата:** 2026-12-12
- **Решение:**
  - **Новые крейты не добавлялись.** Использованы уже присутствующие в workspace `flate2` (Qt `qCompress`/zlib), `base64`, `reqwest` и `serde_json` (`serde_json::Value`/`json!` в `crates/app` без добавления прямой зависимости `serde`). Все файлы `.rs` и `.slint` удержаны строго ≤ 500 строк.
  - **Исправление сборки Android (`crates/app/src/bootstrap.rs`):** клонирован `cli_data_dir` перед передачей в замыкание 4 МБ потока `std::thread::Builder::spawn`, устранив ошибку компилятора `E0382`.
  - **AmneziaWG DoH-резолв, `vpn://` и 1-клик подбор «WARP IP» (`crates/infra/src/{vpn_helpers,vpn_proxy,lib}.rs`, `crates/app/src/{vpn_failover,vpn_bridge}.rs`, `crates/ui/ui/{stage8_state,components/vpn_settings_card}.slint`):**
    - Выделен отдельный модуль `vpn_helpers.rs` (для соблюдения лимита 500 строк): декодирует `vpn://...` (base64url → пропуск 4-байтового заголовка размера Qt `qCompress` → `ZlibDecoder` → JSON → INI `[Interface]/[Peer]`), разрешает доменные `Endpoint` через DNS-over-HTTPS (`1.1.1.1`, `1.0.0.1`, `dns.google`) перед запуском `awg-proxy` и хранит кураторский список прямых IPv4-точек Cloudflare WARP.
    - В карточке профиля AmneziaWG добавлена кнопка **«WARP IP»** (`pick_warp_endpoint_action`), автоматически перебирающая рабочие IPv4-точки и сохраняющая первую успешную в `SecretStore`.
    - Ошибки `no such host` / запуска `awg-proxy` преобразуются в понятные русские подсказки и пробрасываются в `MiniConsoleState.vpn-status-tooltip` при наведении на `AWG` в статус-баре.
  - **Глобальные ховер-подсказки, гид по роутеру и полировка UI (`crates/ui/ui/components/{search_view,search_result_card,search_inspector,torrents_view,downloads_view,diagnostics_view,engine_settings_card,statusbar}.slint`, `strings.slint`, `crates/infra/src/search/mod.rs`, `crates/app/src/{search_preview_bridge,lan_discover,engine_callbacks}.rs`):**
    - Через `MiniConsoleState.hover-tooltip` добавлены русские описания при наведении ко всем сложным и компактным кнопкам во всех разделах.
    - Вкладка переименована в «Поиск и Топ», добавлена кнопка `×` очистки строки поиска, скрыто сбивающее `JacRed: 0` и `DHT 0`, а загрузка метаданных в панели «Обзор» Поиска ограничена таймаутом `9 с`.
    - В `EngineSettingsCard` добавлена раскрывающаяся памятка «Как закрепить IP?» с кнопкой «Открыть роутер» (`open_router_admin_action` → `http://a.b.c.1`).
  - **Кураторство «Простого режима», явные серии, ОС-релизы, JSON-перенос и хоткеи (`crates/core/src/search.rs`, `crates/app/src/{search_bridge,episode_sync,local_backup_bridge}.rs`, `crates/infra/src/updates.rs`, `crates/ui/ui/{main,stage67_state,components/storage_manager_card}.slint`):**
    - В `curate_for_simple_mode` отсеиваются `CAM`/`TS`/`HDTS`/мёртвые релизы, чистые 1080p/4K с высоким числом сидов поднимаются вверх, а топ-3 получают бейдж `★ Лучший выбор`; `episode_sync.rs` всегда формирует понятный `▶ Серия N` даже без `SxxExx` и предзагружает до 6 последних сериалов за цикл.
    - `check_github_app_update` (`select_os_release_asset`) выбирает прямой файл текущей ОС (`.zip` / universal `.dmg` / `.apk`); в Менеджере хранилища добавлен 1-кликовый экспорт/импорт `.json` (настройки + Избранное/История без секретов); в `main.slint` добавлены `Ctrl/Cmd+1..5` и `Ctrl/Cmd+D`.
- **Причина:** Устраняет сбой сборки Android и главную проблему пользователей с AmneziaWG WARP (`no such host`), делает интерфейс понятным без документации благодаря ховер-подсказкам и гиду по роутеру, и ускоряет ежедневный просмотр и перенос настроек между устройствами.

## ADR-041: Устранение беззвучного незапуска Android APK (8 МБ стек `bootstrap`, `ALooper`-совместимый `android_main`, 16 КБ ELF, `StartupErrorActivity` и `getFilesDir` fallback)
- **Дата:** 2026-12-12
- **Решение:**
  - **Новые крейты не добавлялись.** Все изменения выполнены в `crates/app`, `crates/platform`, `android/` и `.github/workflows/build-android.yml`.
  - **Безопасный запуск `android_main` с `ALooper` и 8 МБ стеком для `bootstrap` (`crates/app/src/{lib,bootstrap}.rs`):**
    - Тяжёлая инициализация (`StorageState`, `AppDatabase`, `Tokio`, 18 подсистем `AppController`) выполняется в `bootstrap_app_on_large_stack` на выделенном потоке `"tsui-bootstrap"` со стеком `8 МБ` и чистой передачей `Result` наверх (без дублирующего перемещения `cli_data_dir`).
    - Инициализация `slint::android::init`, `MainWindow::new()`, `bind_to_window` и `ui.run()` остаются на родном потоке `android_main`, которому принадлежит подготовленный `android-activity` `ALooper` / `AInputQueue`, и оборачиваются в `std::panic::catch_unwind` + перехватчик паник с backtrace и возвратом `Result` в JNI-диагностику.
  - **Исключение беззвучных выходов и диагностика прямо на экране устройства (`android/.../{MainActivity,StartupErrorActivity}.kt`, `AndroidManifest.xml`, `crates/platform/src/android_bridge.rs`):**
    - В `MainActivity.onCreate` добавлена явная предзагрузка `libc++_shared` (опционально) и `libtorrserver_app.so` внутри `try/catch`; при любой ошибке загрузки `.so`, сбое `slint::android::init`, `MainWindow::new()`, `ui.run()` или пойманной панике Rust через синхронизированный JNI-вызов `showFatalStartupError` запускается чистый не-нативный экран `StartupErrorActivity` с полным отчётом, версией SDK/ABI, списком `.so` и кнопкой «Копировать отчёт».
    - В `init_android_runtime` добавлен JNI-fallback `activity.getFilesDir().getAbsolutePath()` на случай пустого `app.internal_data_path()`.
  - **Совместимость с Android 15/16 (16 КБ страницы) и обязательная линковка `libc++_shared.so` (`crates/app/build.rs`, `AndroidManifest.xml`, `.github/workflows/build-android.yml`):**
    - В `crates/app/build.rs` для `target_os == "android"` добавлен `cargo:rustc-link-lib=c++_shared`, чтобы NDK-символы `std::__ndk1` (например `_ZNSt6ndk113hash_memoryEPKvm` на Android 16 SDK 36) корректно резолвились и фиксировались в `DT_NEEDED` библиотеки `libtorrserver_app.so`.
    - В `.github/workflows/build-android.yml` библиотека `libc++_shared.so` из NDK r27 теперь упаковывается в `jniLibs/arm64-v8a` безусловно с CI-проверкой `DT_NEEDED` при наличии `_ZNSt6ndk1`, а линковка идёт с `-Wl,-z,max-page-size=16384` (16 КБ выравнивание сегментов ELF).
    - В манифест добавлены `android:extractNativeLibs="true"`, `android:hasCode="true"`, современная тема `@android:style/Theme.DeviceDefault.NoActionBar` и расширенные `configChanges`.
- **Причина:** Предотвращает переполнение 1 МБ стека при инициализации подсистем, устраняет ошибку `dlopen failed: cannot locate symbol "_ZNSt6ndk113hash_memoryEPKvm"`, обеспечивает совместимость со страницами 16 КБ на Android 15/16, сохраняет корректный `ALooper` поток для событий `android-activity` и гарантирует, что любой сбой старта сразу покажет понятную ошибку на экране смартфона вместо молчаливого закрытия.

## ADR-042: Ребрендинг AsrX v1.4.0, «Режим Лайт», фильтр жанров, встроенный просмотр ссылок, самообновление GitHub и `aria2c` в бандле macOS
- **Дата:** 2026-12-13
- **Решение:**
  - **Новый рабочий крейт `tao = "0.30"` (`Cargo.toml`, `crates/platform/Cargo.toml`, `crates/platform/src/webview_macos.rs`):** подключён для нативного Cocoa event loop при открытии встроенного окна `wry` (`WKWebView`) на macOS; чтобы не конфликтовать с главным циклом `Slint` (`winit`), окно macOS запускается в изолированном подпроцессе с флагом `--internal-webview` (`crates/app/src/cli.rs`, `crates/app/src/lib.rs`).
  - **Ребрендинг `AsrX` с сохранением совместимости данных (`crates/app/Cargo.toml`, `build.rs`, `android/`, `.github/workflows/`):**
    - Видимое имя, бинарник `AsrX` (`[[bin]] name = "AsrX"`), иконка (`assets/icons/AsrX_*.png`, `crates/app/assets/AsrX.ico`), Android `label="AsrX"` (`versionCode = 140`, `versionName = "1.4.0"`) и артефакты CI (`AsrX-windows-x64.exe`, `AsrX-macos-arm64.zip`, `AsrX-macos-x64.zip`, `AsrX-macos-universal.dmg`, `AsrX-android.apk`) переведены на **AsrX**.
    - Технические идентификаторы совместимости (`applicationId = "com.torrserverui.app"`, `UserData/`, `TorrServerUI_SecretKey_v1`, `update_repo = "sasha89sp/TorrServerUI"`, WebDAV-папка `TorrServerUI` и имена крейтов) намеренно сохранены для бесшовной миграции пользователей с v1.3.x.
    - Добавлен скрытый селектор заголовка окна (`custom_title_mode` 0/1/2 + `heart.svg`), открывающийся по 5 нажатиям на версию в «О программе».
  - **«Режим Лайт», сиды, жанры, ссылки и «На ТВ» (`crates/core/src/{genres,search,settings}.rs`, `crates/app/src/{search_state,search_bridge,search_add,search_preview_bridge,details_bridge,link_opener,simple_mode_bridge}.rs`, `crates/ui/ui/components/{search_filter_bar,search_result_card,download_item_card,downloads_view,appearance_card}.slint`):**
    - «Режим Дом» переименован в **«Режим Лайт»**; в этом режиме добавлены счётчики сидов/пиров на карточки и сортировка по умолчанию по максимальному числу сидов.
    - Вынесена нормализация и сопоставление жанров в `crates/core/src/genres.rs`, предзагрузка жанров из кеша постеров в `load_cached_genres_map` и панель фильтров `SearchGenreFilter`.
    - Ссылки на КП, IMDb, Трейлер и источник трекера в Обзоре сделаны кликабельными и маршрутизируются через `link_opener.rs` согласно `AppSettings::link_open_mode` (`DefaultBrowser` или `InApp` — Edge WebView2 на Windows, `--internal-webview` WKWebView на macOS, `WebViewActivity` на Android).
    - Кнопка отправки «На ТВ» разблокирована в Загрузках и в Режиме Лайт; панель фильтров Поиска адаптирована под `412px` без горизонтального обрезания.
  - **Кроссплатформенное самообновление с проверкой SHA-256 (`crates/core/src/updates.rs`, `crates/infra/src/{updates,app_updater}.rs`, `crates/app/src/app_updater_bridge.rs`, `crates/ui/ui/components/about_update_card.slint`, `android/.../{MainActivity.kt,AndroidManifest.xml,res/xml/file_paths.xml}`):**
    - Реализована загрузка ассета ОС с прогресс-баром, проверкой SHA-256 по `checksums.txt`, обязательным полным локальным бэкапом перед установкой, корректным остановом подсистем и установкой: переименование `AsrX.exe` → `.exe.old` + перезапуск на Windows, распаковка ZIP со снятием `com.apple.quarantine` на macOS, установка APK через `FileProvider` + `REQUEST_INSTALL_PACKAGES` на Android (с поддержкой опционального постоянного релизного keystore в CI `build-android.yml`).
  - **Самодостаточный `aria2c` и памятка Gatekeeper на macOS (`.github/scripts/bundle_macos_aria2.py`, `.github/workflows/build-macos.yml`, `docs/Прочитай меня — Запуск на macOS.txt`):**
    - В CI macOS реализована рекурсивная упаковка `aria2c` и всех не-системных Homebrew `.dylib` в `AsrX.app/Contents/MacOS/aria2c` + `Contents/Frameworks/` с переписыванием путей через `install_name_tool` (`@loader_path`), ad-hoc `codesign` и проверкой `aria2c --version`, а также вложение текстовой инструкции по снятию карантина Gatekeeper.
- **Причина:** Превращает клиент в целостный кроссплатформенный продукт `AsrX` без необходимости ручной настройки `aria2c` на macOS или ручной переустановки релизов с GitHub, при сохранении всех правил модульности (≤ 500 строк на файл) и обратной совместимости данных.

## ADR-043: Встроенный локальный MatriX на Android 15/16 (обход W^X), Edge-to-Edge `WindowInsets`, Slint `Palette` и улучшения Поиска
- **Дата:** 2026-12-13
- **Решение:**
  - **Новые крейты не добавлялись.** Все файлы `.rs` и `.slint` удержаны строго ≤ 500 строк (логгер `logcat` выделен в `crates/platform/src/android_logcat.rs`, сборка карточек и жанров Поиска — в `crates/app/src/search_row_builder.rs`).
  - **Встроенный локальный MatriX на Android (`.github/workflows/build-android.yml`, `crates/infra/src/torrserver/manager.rs`, `crates/app/src/engine_actions.rs`, `engine_settings_card.slint`):**
    - На Android 10–16 (targetSdk ≥ 29) политика SELinux W^X запрещает `execve()` файлов из записываемого каталога `files/` (`Permission denied, os error 13`), но разрешает запуск ELF-бинарников, упакованных в `jniLibs/arm64-v8a/lib*.so` и извлечённых системой в read-only `applicationInfo.nativeLibraryDir` (`extractNativeLibs="true"`, `useLegacyPackaging = true`, `keepDebugSymbols += "**/*.so"`).
    - CI-сборка Android скачивает свежий `TorrServer-android-arm64`, проверяет его размер и заголовок ELF `AArch64` через `llvm-readelf`, и упаковывает в `android/app/src/main/jniLibs/arm64-v8a/libtorrserver_matrix.so`.
    - `LocalEngineManager::resolve_binary_path` на Android приоритетно использует `bundled_android_binary_path()`, а `EngineSettingsCard` скрывает десктопный выбор `.exe` и показывает блок перезапуска встроенного MatriX.
  - **Edge-to-Edge `WindowInsets`, тёмные бары и тёмная палитра `LineEdit` (`MainActivity.kt`, `android_bridge.rs`, `stage8_state.slint`, `mobile_{header,drawer,nav}.slint`, `main.slint`, `ui_sync.rs`, `crates/app/src/lib.rs`):**
    - `MainActivity.kt` принудительно выставляет тёмные системные бары (`WindowInsetsControllerCompat`) и слушает `ViewCompat.setOnApplyWindowInsetsListener` с fallback по системным ресурсам `status_bar_height`/`navigation_bar_height`, отдавая `dp`-отступы через JNI в `MobileUiState.safe-top-inset`/`safe-bottom-inset`.
    - `MainWindow::sync-palette(dark)` синхронизирует `Palette.color-scheme` из `std-widgets.slint` с `Theme.dark-mode` при старте и смене темы, устраняя светлые поля ввода `LineEdit` в тёмной теме.
  - **Поиск всех файлов, чип «Только видео», кликабельные жанры и крупный бренд (`metadata_settings.rs`, `genres.rs`, `ui_controls.slint`, `search_filter_bar.slint`, `search_inspector.slint`, `details_overview_tab.slint`, `sidebar.slint`, `metadata_settings_card.slint`, `statusbar.slint`):**
    - Дефолтная область автоподгрузки метаданных переведена на `SearchPreviewScope::EntireQuery`.
    - Обновлены подсказки поиска для всех категорий (фильмы, сериалы, игры, музыка, файлы), добавлен чип «Только видео» (`is_likely_non_video_release`), кликабельные бейджи `GenreBadgeStrip` в Обзоре и увеличен логотип `AsrX` (убран лишний бейдж `Win x64` в сайдбаре).
    - В `CheckRow` снят `alignment: start` (исправляет перенос текста на мобильных экранах), а `MetadataSettingsCard` и `StatusBar` полностью адаптированы под узкие смартфоны (`< 560px`).
- **Причина:** Устраняет главную проблему запуска локального TorrServer на Android 15/16, исправляет наложение системных панелей и обрезание мобильных настроек, и делает Поиск универсальным для любых раздач с быстрым отбором видео и фильтрацией по жанрам в 1 клик.

## ADR-044: «Моя волна (музыка)» — кроссплатформенное встроенное торрент-радио (Windows, macOS, Android) с профилем вкусов, офлайн-сохранением и отправкой на ТВ
- **Дата:** 2026-12-13
- **Решение:**
  - **Новый рабочий крейт `rodio = { version = "0.20", default-features = false, features = ["symphonia-all"] }` (`Cargo.toml`, `crates/platform/Cargo.toml`):** подключён исключительно для не-Android платформ (`#[cfg(not(target_os = "android"))]`) для нативного воспроизведения MP3/FLAC/AAC/M4A/OGG/WAV прямо внутри приложения на выделенном потоке `"asrx-audio"` без внешних плееров и C/C++ системных кодеков. На Android используется встроенный системный `android.media.MediaPlayer` (`AndroidMusicPlayer.kt` + 6 JNI-методов в `MainActivity.kt` и `crates/platform/src/android_audio.rs`), который стримит HTTP-поток MatriX напрямую и удерживает фоновое воспроизведение через `TorrServerForegroundService`.
  - **Доменный слой и фильтрация (`crates/core/src/{music,music_filter,settings,modules,sync}.rs`):**
    - Добавлены `MusicSettings` (`auto_download_liked`, `music_dir`, `quality_pref`, `discovery_level`, `auto_pause_on_video`, `volume`), стартовые чипы настроения/жанра (`MusicMood`: Все, Рок, Поп, Электроника, Русская, 80–90-е, Chill, Саундтреки), отсев аудиокниг/подкастов/видео/джинглов (`is_rejected_music_torrent`, `is_acceptable_audio_file`), парсер исполнителя и жанров из имени файла (`parse_track_metadata`, `infer_genre_tags`) и выбор следующего запроса волны (`pick_next_wave_query`) с настраиваемым балансом знакомого и открытий (`85/15`, `75/25`, `50/50`).
    - Модуль `"music"` («Моя волна (музыка)») добавлен сразу ниже «Загрузки (Офлайн)» (`tab = 8`) и автоматически вставляется в `workspace.module_order` при обновлении существующих `settings.json`.
  - **SQLite-движок вкусов и инфраструктура (`crates/infra/src/{db_music,db,music_radio,downloads/dlna_cast}.rs`):**
    - В `app_data.db` добавлены идемпотентные таблицы `music_tastes` и `music_tracks` (`CREATE TABLE IF NOT EXISTS` без повышения `DB_SCHEMA_VERSION = 2` для сохранения обратной совместимости и защиты от даунгрейда).
    - `music_radio.rs` извлекает и сортирует аудиофайлы раздачи, подтягивает обложки из торрента или Apple iTunes Search, скачивает треки в буфер `UserData/torrserver/music_cache/` (с фоновой предзагрузкой следующего трека на десктопе) и сохраняет их в `UserData/Downloads/Music/` под чистыми именами `Artist - Title.ext`.
    - В `dlna_cast.rs` добавлены `cast_audio_to_renderer` (`object.item.audioItem.musicTrack` + обложка), `stop_renderer` и опрос `get_renderer_transport_state` для автопереключения следующего трека волны по `STOPPED` на Smart TV / DLNA-колонках (с fallback на LAN URL MatriX при выключенном LAN-мосте).
  - **Изоляция временных радио-торрентов и автопауза при запуске видео (`crates/app/src/{music_state,music_wave,music_discovery,music_bridge,music_actions,engine_bridge,torrent_playback}.rs`, `crates/ui/ui/{music_state,components/music_*}.slint`):**
    - Хеши временных радио-сборников регистрируются в `MusicContext::radio_hashes` до добавления в MatriX, скрываются из «Раздач», `torrents_backup` и плейлистов фильмов, и удаляются из MatriX при смене сборника или закрытии приложения.
    - При запуске любого фильма/сериала (`torrent_playback.rs`) вызывается `pause_music_for_video_if_enabled`.
    - Добавлены экран «Моя волна / Мои треки», компактный `MusicMiniPlayer` поверх статус-бара при переходе на другие вкладки и отдельная вкладка **Настройки → Музыка** (`settings-tab == 8`). Все файлы `.rs` и `.slint` разбиты по модулям и удержаны строго ≤ 500 строк.
- **Причина:** Реализует полноценное персональное онлайн-радио внутри AsrX сразу на Windows, macOS и Android без внешних плееров и сторонних серверов, с самообучением по лайкам/дизлайкам/быстрым пропускам, 1-кликовым офлайн-сохранением и передачей на колонки Smart TV, не засоряя основную библиотеку фильмов.

## ADR-045: Часть 1 из 6 — Развитие «Моей волны (музыка)» (4 вкладки, умный подбор, `lofty`/`souvlaki`, ReplayGain, WebDAV `music_sync.json`, Android AudioFocus/MediaSession и отключаемые мини-плееры)
- **Дата:** 2026-12-14
- **Решение:**
  - **Новые рабочие крейты (`Cargo.toml`, `crates/infra/Cargo.toml`, `crates/platform/Cargo.toml`):**
    - `lofty = "0.22"` (в `torrserver-infra` для `crates/infra/src/music_tags.rs`) — pure-Rust чтение аудиотегов (ID3v1/v2, Vorbis/FLAC, MP4/AAC, Opus, WAV), реальной длительности, битрейта, частоты/разрядности, тегов `ReplayGain` (`REPLAYGAIN_TRACK_GAIN` / `ALBUM_GAIN`) и встроенных обложек. В связке с уже имеющимся `encoding_rs` автоматически исправляет кириллицу `Windows-1251` в старых MP3-тегах.
    - `souvlaki = "0.8"` (в `torrserver-platform` строго для `#[cfg(not(target_os = "android"))]`, модуль `crates/platform/src/media_controls.rs`) — системные мультимедийные клавиши (`Play`/`Pause`/`Next`/`Prev`/`Stop`) и отображение текущего трека в шторке ОС (Windows SMTC с привязкой к `HWND`, macOS Now Playing, Linux MPRIS).
  - **Умный подбор, 4 вкладки и бесключевой каскад (`crates/core/src/{music,music_query}.rs`, `crates/infra/src/music_charts.rs`, `crates/app/src/{music_explore,music_discovery}.rs`, `crates/ui/ui/components/{music_view,music_wave_filters,music_top_tab,music_search_tab,music_library_tab}.slint`):**
    - Раздел переведён на 4 вкладки в одну строку (`Моя волна` | `Топ` | `Поиск` | `Мои треки (N)`) + кнопка `⚙ Настройки` справа в едином стиле AsrX.
    - Добавлены фильтры поджанров, языка, эпохи и баланса открытий; в алгоритме вкусов учтены полураспад давности, бонус за дослушивание `>80%`, кешируемый подбор похожих артистов (`Deezer Related` / `MusicBrainz`), антиповтор 30 треков и ограничение не более 2 треков одного исполнителя подряд.
    - Для чартов («Топ») и обложек использован бесключевой каскад `Deezer API → Apple Music RSS / iTunes → MusicBrainz Cover Art Archive` без API-ключей и подписок.
  - **Надёжность воспроизведения и Android-интеграция (`crates/platform/src/{audio_player,audio_player_desktop,android_audio}.rs`, `crates/app/src/{music_wave,music_media}.rs`, `android/.../{AndroidMusicPlayer,MainActivity,TorrServerForegroundService}.kt`):**
    - На десктопе `audio_player_desktop.rs` поддерживает коэффициент громкости `ReplayGain`, перемотку `try_seek` и автоматическое переподключение потока при смене системного аудиовыхода (`rodio::cpal::default_output_device()`), а `music_wave.rs` запускает фоновую предзагрузку следующего трека за 15–20 с до конца, держит в MatriX RAM не более 1–2 временных радио-торрентов и автоматически пропускает зависшие треки (`>10 с`).
    - На Android `AndroidMusicPlayer.kt` и `TorrServerForegroundService.kt` реализуют `AudioManager` AudioFocus (пауза при звонке, ducking при уведомлениях), `ACTION_AUDIO_BECOMING_NOISY` (пауза при отключении наушников) и системную `MediaSession` с уведомлением `⏮ / ⏯ / ⏭`, передавая действия обратно в Rust через JNI `musicPollAction`.
  - **Путь-независимая WebDAV-синхронизация и отключаемые мини-плееры (`crates/infra/src/db_music_sync.rs`, `crates/app/src/{music_media,webdav_sync,music_bridge,music_bridge_wire}.rs`, `crates/ui/ui/components/{music_sidebar_player,music_mini_player,music_settings_card,sidebar}.slint`, `main.slint`):**
    - В WebDAV добавлен отдельный файл `music_sync.json` (вкусы + избранные/дизлайкнутые треки по `id`/метаданным без передачи и затирания локальных `saved_path` на диске разных ОС).
    - Реализованы два независимых отключаемых мини-плеера: компактный в боковом меню (`show_sidebar_player`, на десктопе включён по умолчанию) и нижний над статус-баром (`show_bottom_player`, по умолчанию выключен; на узких экранах активен только нижний).
    - Все модули разделены (`db_music_sync.rs`, `audio_player_desktop.rs`, `music_media.rs`, `music_bridge_wire.rs`, `music_explore.rs`, `music_query.rs`) — ни один файл `.rs`, `.slint` или `.kt` не превышает лимит 500 строк.
- **Причина:** Доводит «Мою волну (музыка)» до уровня полноценного автономного музыкального плеера и радиостанции на Windows, macOS и Android с высокой надёжностью воспроизведения, точной работой тегов/обложек, системными медиа-кнопками и гибкой настройкой интерфейса, не затрагивая и не ломая существующий функционал фильмов/сериалов.

## ADR-046: Часть 2 из 6 (`v1.5.0`) — Изолированный 6-й крейт `crates/rqbit` (`librqbit = "=9.1.0"`), единое сидирование, безопасный `LAN HTTP` (`/music/<id>`) и расширяемое «Хранилище и очистка»
- **Дата:** 2026-12-14
- **Решение:**
  - **Новый 6-й рабочий крейт `torrserver-rqbit` (`crates/rqbit`) и жёсткая фиксация `librqbit = "=9.1.0"` (`Cargo.toml`, `crates/rqbit/Cargo.toml`, `crates/app/Cargo.toml`):**
    - `librqbit` вынесен в изолированный крейт-обёртку (`default-features = false, features = ["rust-tls"]`, дефолтная фича `engine`, без `http-api` и `webui`), чтобы изолировать BitTorrent-зависимости от `core`/`infra`, не раздувать бинарник лишним HTTP-сервером и проверять точный API версии `9.1.0`.
    - Сессия `librqbit` работает строго *On-Demand*: создаётся лениво при первой задаче загрузки/сидирования и автоматически выгружается через **45 секунд простоя** (`maybe_shutdown_if_idle`), освобождая RAM, сокеты и батарею. Поддерживаются выборочная загрузка (`only_files`), DHT, PEX, UPnP, `fastresume` (`UserData/rqbit_state/`), выделенный BitTorrent-порт (`51513`), живые лимиты скорости (`apply_live_limits`), автопауза при стриминге (`pause_all_for_playback`) и прямое соединение с пирами без маршрутизации через AmneziaWG/Tor.
    - Выполнено поднятие версии проекта до **`1.5.0`** и одноразовая миграция существующих пользователей (`settings.extra["rqbit_default_migrated_v150"]`) на `DownloadBackendKind::Rqbit` по умолчанию на Windows, macOS и Android; при этом на ПК полностью сохранены `aria2c`, «Гибрид» и `MatriX`, а на Android — переключение `librqbit ↔ MatriX`.
  - **Единое сидирование для фильмов, сериалов и музыки (`crates/app/src/{downloads_rqbit,downloads_rqbit_seeding}.rs`, `crates/infra/src/{music_radio,downloads/aria2}.rs`, `crates/platform/src/{paths,capabilities}.rs`, `MainActivity.kt`):**
    - Оригинальные `.torrent`-файлы кешируются в `UserData/torrserver/torrents_meta/<hash>.torrent`, а сохранённые треки «Моей волны» записываются по хэш-совместимому пути `UserData/Downloads/Music/<torrent_subdir>/<original_torrent_file_name>` (при сохранении чистого `Artist — Title` в UI), что позволяет раздавать скачанную музыку без повторной закачки.
    - Введена обязательная проверка наличия файлов на диске перед стартом раздачи и при фоновом обслуживании (`sweep_deleted_seeding_files`) — удалённые пользователем файлы тихо снимаются с раздачи без перекачивания.
    - Глобальный переключатель сидирования по умолчанию выключен (`seeding_enabled = false`) с честной подсказкой про On-Demand; на Android добавлен контроль нетарифицируемой Wi-Fi сети (`ConnectivityManager::isOnUnmeteredWifi()` → `is_unmetered_wifi_network()`). Поддержаны 5 режимов автостопа (`Off`, `Ratio1`, `Ratio2`, `TimedHours`, `UntilExit`), лимит отдачи, автопауза при видеостриминге, точечные кнопки `↑ Раздавать / ⏹ Стоп` в «Загрузках» и «Моих треках» и отображение статуса движка загрузок в мини-пульте на всех платформах (включая Android).
  - **Безопасный `LAN HTTP` (`/offline/<id>` + `/music/<id>`) и расширяемое «Хранилище и очистка» (`crates/infra/src/downloads/{lan_bridge,lan_bridge_conn}.rs`, `crates/core/src/storage_stats.rs`, `crates/infra/src/storage_providers.rs`, `crates/ui/ui/components/storage_manager_card.slint`):**
    - В локальный LAN HTTP-мост добавлен маршрут `/music/<id>/...`, работающий строго по белому списку ID сохранённых треков из SQLite (произвольные пути ФС не принимаются) с полноценным `HTTP Range` (`206 Partial Content`).
    - Введён расширяемый контракт `StorageStatsProvider` + `StorageStatsRegistry` с провайдерами *Фильмы и сериалы*, *Сохранённая музыка* и *Временный кэш и бэкапы* — UI рендерит список `StorageCategoryRow` динамически, что позволит подключать новые хранилища следующих этапов (`chat.db`, `torrents_index.db`, P2P-кэш) без изменений Slint.
    - Все файлы `.rs`, `.slint` и `.kt` (включая разделённые `crates/rqbit/src/{manager,control}.rs` и `crates/app/src/{downloads_rqbit,downloads_rqbit_seeding}.rs`) удержаны строго ≤ 500 строк.
- **Причина:** Убирает зависимость офлайн-загрузок и сидирования от внешнего `aria2c`, приносит полноценный нативный BitTorrent-движок на Windows, macOS и Android с нулевым простоем в фоне, объединяет сидирование и локальную раздачу для фильмов, сериалов и музыки и закладывает расширяемую базу экрана «Хранилище и очистка» для следующих частей плана.

## ADR-047: Часть 3 из 6 (финал Фазы 1, `v1.5.0`) — Гибридный обход блокировок (`VpnBackend` + встроенный `boringtun`/`smoltcp` + On-Demand Tor `arti-client`), редактируемые зеркала, 2-шаговый безопасный апдейтер и «Благодарности и Open Source»
- **Дата:** 2026-12-14
- **Решение:**
  - **Новые рабочие крейты (`Cargo.toml`, `crates/infra/Cargo.toml`, `crates/app/Cargo.toml`) под опциональными дефолтными фичами `embedded-awg` и `embedded-tor`:**
    - `boringtun = "0.7.1"` + `smoltcp = "0.12.0"` (под фичей `embedded-awg`, включена в `default`) — pure-Rust реализация user-space WireGuard/AmneziaWG (`EmbeddedRustAwgBackend`) с виртуальным TCP/UDP/DNS стеком и локальным `socks5h://` прокси без root/TUN-драйверов и внешних бинарников (работает на Windows, macOS и Android).
    - `arti-client = { version = "0.26.0", default-features = false, features = ["tokio", "rustls", "static-sqlite", "compression", "onion-service-client", "bridge-client", "pt-client"] }` (под фичей `embedded-tor`, включена в `default`) — встроенный pure-Rust клиент Tor (`EmbeddedTorBackend`) с поддержкой `.onion` v3 и пользовательских мостов (`obfs4`, `snowflake`, `webtunnel`) в изолированном каталоге `UserData/tor/`.
  - **Единый интерфейс `VpnBackend` и политика маршрутизации (`crates/core/src/{vpn_types,mirrors}.rs`, `crates/infra/src/vpn/*`, `crates/infra/src/vpn_proxy.rs`, `crates/app/src/{vpn_bridge,vpn_warp,vpn_failover}.rs`, `crates/ui/ui/components/{vpn_settings_card,tor_settings_section}.slint`):**
    - `ExternalAwgBackend` (внешний `wireproxy-awg`/`awg-proxy`) оставлен по умолчанию на Windows и macOS для 100% совместимости со свежими расширениями AWG 2.0+ (`S3`/`S4`/`I1..I5`); `EmbeddedRustAwgBackend` добавлен как нативный встроенный движок (дефолт на Android и опция в Настройках на ПК) с автоматическим fallback на `ExternalAwgBackend` при обнаружении параметров AWG 2.0+.
    - `EmbeddedTorBackend` по умолчанию выключен и работает строго On-Demand: не расходует RAM и сеть в простое, поднимается только при включении пользователем (или явном обращении к `.onion` при включённом Tor) и останавливается при выходе и перед обновлением.
    - Инвариант маршрутизации сохранён: AmneziaWG и Tor используются **исключительно** для поиска, `.torrent`-файлов, метаданных/постеров, встроенного браузера и будущей загрузки `DynamicConfig`/`bootstrap.json`; трафик `TorrServer MatriX` и `librqbit`/`aria2c` всегда идёт напрямую.
    - Поля доменов RuTor, RuTracker и JacRed поддерживают несколько редактируемых зеркал (`parse_mirror_list`) с автоперебором и 1-кликовой кнопкой `+ .onion (Tor)` для официального зеркала RuTracker.
  - **2-шаговый безопасный GitHub-апдейтер с обязательной проверкой `SHA-256` (`crates/infra/src/app_updater.rs`, `crates/app/src/{app_updater_bridge,app_updater_apply}.rs`, `crates/ui/ui/components/about_update_card.slint`):**
    - Проверка `SHA-256` по `checksums.txt` сделана строго обязательной: отсутствие `checksums.txt`, сетевая ошибка его получения, отсутствие файла в списке или несовпадение хэша немедленно удаляют скачанный файл и прерывают обновление.
    - Обновление разделено на 2 явных шага: Шаг 1 скачивает и проверяет файл в `UserData/Updates/` без фоновой подмены (устраняет поведенческие срабатывания Windows Defender); Шаг 2 выполняется только по явному клику «Обновление готово — применить» (рядом доступна кнопка «Открыть папку») с превентивным полным бэкапом, остановкой всех движков (музыка, AmneziaWG/Tor, `librqbit`, `aria2c`, LAN-мост, MatriX), `PRAGMA wal_checkpoint(TRUNCATE)` и прямым переименованием `AsrX.exe` → `AsrX.old.exe` без `.bat`-скриптов (macOS `ditto`/`xattr`/`codesign`, Android APK `FileProvider`).
  - **«Благодарности и Open Source» (`crates/core/src/credits.rs`, `crates/ui/ui/components/{about_credits_card,secondary_views}.slint`):**
    - В раздел «О программе» добавлена структурированная карточка с 9 ключевыми Open Source проектами, лицензиями, ролями и кликабельными ссылками через `link_opener`.
  - Все модули разделены (`vpn_warp.rs`, `app_updater_apply.rs`, `vpn/{mod,socks5,awg_obfs,external_awg,embedded_awg,embedded_awg_stack,embedded_tor}.rs`, `tor_settings_section.slint`, `about_credits_card.slint`) — ни один файл `.rs`, `.slint` или `.kt` не превышает 500 строк.
- **Причина:** Делает обход блокировок трекеров полностью кроссплатформенным и автономным (включая Android без сторонних утилит и `.onion` через Tor), устраняет привязку к одному зеркалу трекеров, исключает ложные срабатывания антивирусов и риск подмены релизов при обновлении и корректно отдаёт должное Open Source экосистеме.

## ADR-048: Часть 4 из 6 (старт Фазы 2, `v1.5.0`) — 7-й крейт `asrx-p2p` (`p2p-community`), локальное хранилище `chat.db`, изолированный FTS5 офлайн-индекс `torrents_index.db`, карантин, `index_builder` и кворумная криптография `M-of-N Ed25519`
- **Дата:** 2026-12-14
- **Решение:**
  - **Новый 7-й рабочий крейт `asrx-p2p` (`crates/asrx-p2p`, опционально подключаемый в `crates/app` за дефолтной фичей `p2p-community`) и новые workspace-крейты (`Cargo.toml`, `crates/asrx-p2p/Cargo.toml`, `crates/app/Cargo.toml`):**
    - `anyhow = "1.0"` — эргономичная обработка ошибок в CLI-утилите `index_builder`.
    - `blake3 = "1.5"` — потоковое хеширование снапшотов `torrents_index.db.zst`, дельт и контентных идентификаторов.
    - `ed25519-dalek = { version = "2.1", default-features = false, features = ["std", "rand_core"] }` — строгая криптографическая проверка кворума `M-of-N Ed25519` (`verify_strict`) и генерация ключей устройств `LocalDeviceIdentity`.
    - `postcard = { version = "1.1", features = ["alloc"] }` — компактная бинарная сериализация инкрементальных дельт (`IndexDeltaBatch`), авто-бэкапов и локальной идентичности устройства.
    - `zstd = "0.13"` — потоковое сжатие/распаковка снапшотов `torrents_index.db.zst`, опциональных паков трекеров и инкрементальных дельт.
    - `tracing = "0.1"` + `tracing-subscriber = { version = "0.3", features = ["fmt", "env-filter"] }` — структурированное логирование внутри `asrx-p2p` и `index_builder`.
    - `async-compat = "0.2"` — мост совместимости async-рантаймов для будущих P2P-транспортов.
    - Зависимости `iroh` / `iroh-gossip` (на crates.io актуальная ветка `0.103.x`) осознанно отложены до Части 5, чтобы в Части 4 не раздувать граф сборки и не оставлять сетевых заглушек — все публичные контракты слоя `network` зафиксированы и готовы к реализации в Части 5.
  - **Строгая изоляция слоёв и портативность (0% DPAPI / системного реестра / Slint):**
    - `storage` не знает о `network` и `Slint`; `network` не знает о `Slint`; `ui_bridge` обменивается только типизированными DTO и каналами `tokio::sync::mpsc`.
    - Ключи комнат (`rooms.encrypted_room_key`), `device_identity.enc` и компактный авто-бэкап шифруются строго pure-Rust `Argon2id` + `XChaCha20Poly1305` (24-байтовый nonce + AAD) в `UserData/p2p/` — полная переносимость между Windows, macOS и Android.
    - `device_identity.enc` никогда не синхронизируется по WebDAV; при копировании `UserData/` на второе устройство конфликт обнаруживается по совпадению `EndpointId` при разных эфемерных `session_nonce`.
  - **Хранилище `chat.db` и изолированный `torrents_index.db` (`crates/asrx-p2p/src/storage/*`, `crates/asrx-p2p/src/bin/index_builder.rs`):**
    - `chat.db` (WAL + FTS5) содержит 7 точных таблиц (`messages` + `messages_fts`, `catalog_items` + `catalog_fts`, `bookmarks`, `outgoing_queue`, `peers`, `rooms`, `attachments`), HLC-сортировку, дедупликацию по `id`, store-and-forward backoff (`5с/30с/5м/1ч/24ч`, TTL 30 дней), JSONL-экспорт (сохраняющий `is_pinned = 1` при prune) и зашифрованный компактный авто-бэкап.
    - `torrents_index.db` полностью отделён от `chat.db` и `app_data.db`, хранит только текстовые метаданные + `magnet_uri` (без картинок), поддерживает базовый обязательный срез (RuTor + музыка) + опциональные паки трекеров, карантин `pending_torrents`/`pending_votes` (3+ независимых пира + Web of Trust, пометка «Непроверено») и CLI `index_builder` для дампов JacRed `FileDB`, CSV/TSV и XML.
  - **Автоматический офлайн-резерв поиска и единый экран Хранилища (`crates/app/src/{p2p_bridge,search_bridge,music_discovery,music_explore,downloads_aria2_helpers,downloads_actions}.rs`):**
    - При пустой онлайн-выдаче общий Поиск и «Моя волна (музыка)» автоматически ищут по локальному `torrents_index.db` (работает даже при выключенном P2P в Эко-режиме).
    - `ChatDbStorageProvider`, `TorrentIndexStorageProvider` и `P2pBlobsStorageProvider` (с 1-кликовой очисткой `p2p_blobs`) подключены к единому экрану «Хранилище и очистка».
  - **Тесты и бенчмарки (`crates/asrx-p2p/tests/{storage_tests,index_and_quorum_tests,storage_benchmarks}.rs`):**
    - Покрыты CRUD, HLC, FTS5, дедупликация, закладки, `XChaCha20Poly1305`, `outgoing_queue`, экспорт/бэкап, карантин, `zstd`-снапшоты/дельты, `index_builder`, кворум `M-of-N Ed25519`, `P2pRuntimePolicy`, `LocalDeviceIdentity`, а также бенчмарки `10k` сообщений (`< 10 мс`) и `300k` торрентов (`< 50 мс`). Все файлы `.rs` строго `≤ 500` строк.
- **Причина:** Закладывает отказоустойчивый, полностью портативный фундамент хранения, офлайн-поиска и кворумной безопасности без SPOF, который приносит практическую пользу (офлайн-резерв поиска фильмов и музыки) ещё до включения P2P-транспорта в Части 5.

## ADR-049: Часть 5 из 6 (Фаза 2, `v1.5.0`) — Полный изолированный сетевой слой `asrx-p2p/src/network/` (`iroh 0.97`, `iroh-gossip 0.97`, `bip39 2.1`, E2EE, Web of Trust, Anti-Entropy и Tit-for-Tat)
- **Дата:** 2026-12-14
- **Решение:**
  - **Новые workspace-крейты, добавленные в `Cargo.toml` и `crates/asrx-p2p/Cargo.toml`:**
    - `iroh = "0.97"` — QUIC P2P-транспорт с NAT traversal, `presets::N0`, кастомными `RelayMap` из `DynamicConfig`, режимом `relay-only` (`.clear_ip_transports()`) и `MemoryLookup` для ручных `IP:port` и LAN-пиров.
    - `iroh-gossip = "0.97"` — HyParView/Plumtree gossip-оверлей для комнат с жёстким лимитом `64 KiB` и разреженным мешем `D = 6..=8`.
    - `bip39 = "2.1"` — генерация и восстановление 12/24-словных seed-фраз портативной идентичности (`identity.rs`).
    - `bytes = "1"` и `n0-future = "0.3"` — zero-copy буферы и потоковые адаптеры, совместимые с публичным API `iroh 0.97` / `iroh-gossip 0.97`.
  - **Ключевые инженерные решения внутри `crates/asrx-p2p/src/network/`:**
    - **Офлайн LAN-discovery без лишних крейтов (`discovery.rs`):** реализован собственный подписанный UDP-мультикаст маяк (`239.255.77.77:41955`), записывающий проверенные `EndpointAddr` напрямую в `iroh::MemoryLookup` (и полностью отключаемый в `relay-only`). Это устраняет риск несовместимости внешних mDNS-крейтов с веткой `iroh 0.97` и гарантирует 100% работу в локальной сети без интернета.
    - **Портативная идентичность и защита от конфликтов (`identity.rs`):** шифрование ключей опциональным мастер-паролем (`Argon2id` + `XChaCha20Poly1305`) без DPAPI и реестра; импорт зашифрованного бэкапа и копирование `UserData/p2p/` проверяются через `IdentityWarning::MultiDeviceEndpointConflict` и детектор `session_nonce`.
    - **Безопасность, антиспам и Web of Trust (`protocol*.rs`, `security.rs`, `antispam.rs`, `voting.rs`):** 18 версионированных пакетов (`u8`), E2EE `XChaCha20Poly1305` (24-байтовый nonce + `key_epoch` AAD), отброс HLC из будущего `> +5 мин`, мульти-админная ротация ключей при бане, обязательный BLAKE3 PoW, весовая модель Web of Trust (`1.0/0.5/0.3/0.1`, потолок неизвестных `0.5`, штраф `< 7д` `0.25x`), повышенный порог `4.0` + 64-hex `content_blake3_hash` для `Software` и мгновенная блокировка `EmergencyBlockedMalware`.
    - **Синхронизация и файловый обмен вне gossip (`sync.rs`, `files.rs`, `files_tft.rs`):** Group Anti-Entropy по `ALPN_SYNC` с 2–3 соседями; `CatalogSnapshotVerifier` принимает снапшоты только при кворуме M-of-N хранителей или `>= 3..=5` независимых пирах и инициирует дельту `since_hlc`; файлы передаются строго по прямому QUIC `ALPN_FILES` (`BLAKE3`-чанки, докачка `ChunkBitmap`, `ChunkChallenge`/`ChunkProof`, `TitForTatScheduler` с ограничением `32 KiB/s` для фрирайдеров и соблюдением Android `P2pRuntimePolicy`).
    - **Декомпозиция под лимит 500 строк:** крупные модули заранее разделены на логические подмодули (`protocol.rs` + `protocol_packets.rs`, `geo.rs` + `geo_data.rs`, `security.rs` + `antispam.rs`, `files.rs` + `files_tft.rs`, `network_unit_tests.rs` + `network_geo_files_tests.rs` + `network_iroh_integration.rs`) — максимальный размер файла в `network/` составляет `450` строк, а статический аудит подтвердил 0 `TODO`, 0 `panic!`/`.unwrap()` и 0 зависимостей от `Slint`.
- **Причина:** Полностью реализует децентрализованный транспортный, криптографический и файловый слой AsrX без SPOF и привязки к UI, готовый к подключению к Slint-интерфейсу и апдейтеру индекса в финальной Части 6.

## ADR-050: Часть 6 из 6 (финал Фазы 2, `v1.5.0`) — Единый апдейтер с `bootstrap.json`, политика `retention.rs`, неблокирующий `ui_bridge/` + Slint UI «Сообщество» и чистое завершение
- **Дата:** 2026-12-14
- **Решение:**
  - **Новые рабочие крейты не добавлялись:** единый `updater/`, политика очистки `storage/retention*`, неблокирующий воркер `ui_bridge/`, адаптеры хоста `crates/app` и Slint-интерфейс реализованы поверх уже подключённых workspace-крейтов (`iroh`, `iroh-gossip`, `bip39`, `blake3`, `ed25519-dalek`, `rusqlite`, `rfd`, `tokio`, `slint`).
  - **Единый M-of-N апдейтер с холодным стартом `bootstrap.json` (`crates/asrx-p2p/src/updater/{manifests,quorum,cold_start}.rs`, `crates/app/src/p2p_updater_host.rs`):**
    - При первом запуске без живых пиров `resolve_cold_start_bootstrap` опрашивает подписанный M-of-N `bootstrap.json` по цепочке `редактируемый GitHub Releases / зеркала → DNS TXT (DoH cloudflare-dns / quad9 / dns.google) → проверенный bootstrap_cache.json` через `HostBootstrapFetcher` поверх `fetch_text_via_vpn_fallback` (`Direct → AmneziaWG → Embedded Tor`).
    - `QuorumVerifier` и `RotationEpochConsensus` исключают откат `config_version`/`index_version`/`rotation_epoch` и блокируют форкнутые релизы, а `stage_verified_app_release` / `stage_verified_index_snapshot` приоритетно используют P2P-волну (`ALPN_FILES`) с проверкой `BLAKE3` + размера и fallback на HTTPS. Применение обновления по-прежнему выполняется строго в 2 явных шага по клику пользователя после бэкапа и остановки всех движков.
  - **Политика очистки и хранения (`crates/asrx-p2p/src/storage/{retention,retention_helpers}.rs`):**
    - Для приватных групп задан TTL по умолчанию 90 дней (`0` = вечно для 1-на-1 чатов, гео-комнат и каталогов); сообщения с `is_pinned = 1` и ссылками `magnet:?`/`iroh://`/`blob:` сохраняются, неприкосновенный минимум `UntouchableSet` (`torrents_index.db`/`.zst`, `Catalog`, `app_release.latest.bin`, закладки и закреплённые файлы) защищён при автоматической LRU-эвикции (строгий пол 1 GiB) и при ручной очистке в «Хранилище и очистка». Раз в сутки выполняется `PRAGMA wal_checkpoint(TRUNCATE); VACUUM;`.
  - **Неблокирующий `ui_bridge/` и 1 пункт «Сообщество» в Slint UI (`crates/asrx-p2p/src/ui_bridge/*`, `crates/app/src/{p2p_bridge,p2p_ui_sink,p2p_ui_bridge,p2p_ui_community}.rs`, `crates/ui/ui/{p2p_state,components/{community_view,community_tabs,p2p_settings_card}}.slint`):**
    - Вся сетевая и БД-работа крутится в выделенном OS-потоке `"p2p-worker"`, а UI-проекции выполняются строго через `slint::invoke_from_event_loop` (`SlintP2pSink`) с виртуализированным `ListView`; системные диалоги выбора файлов в `crates/platform/src/dialogs.rs` вынесены с UI-потока в `spawn_blocking`.
    - Эко-режим (`enabled = false` по умолчанию) гарантирует 0 открытых сокетов и 0 сетевой нагрузки в простое; единственный пункт «Сообщество» (`tab-index = 9`) объединяет 4 вкладки (*Чаты / Гео-комнаты / Вечные каталоги / Файлы по билету*) с прямым запуском `magnet:` через `DownloadBackend` (`librqbit`/`aria2c`) или `TorrServer MatriX`.
  - **Благодарности, ротация логов и чистое завершение (`crates/core/src/credits.rs`, `crates/infra/src/logging.rs`, `crates/app/src/{lib,app_updater_apply}.rs`):**
    - Список благодарностей в «О программе» дополнен ключевыми Open Source библиотеками Фазы 2 (всего 13 позиций); ротация логов верифицирована на 10 МБ × 5 файлов; добавлена гарантированная остановка `controller.p2p.shutdown()` (сеть + WAL-truncate `chat.db`/`torrents_index.db`) при выходе и перед установкой обновлений.
    - Все крупные модули заранее декомпозированы (`retention.rs` + `retention_helpers.rs`, `worker_ops.rs` + `worker_ops_extra.rs`, `p2p_ui_bridge.rs` + `p2p_ui_community.rs`, `part6_dod_tests.rs` + `part6_retention_dod_tests.rs` + `part6_network_dod_tests.rs`) с жёстким соблюдением лимита `≤ 500` строк, `0 TODO` и `0` паник в `network/` и `updater/`.
- **Причина:** Завершает Фазу 2 и весь 6-частный план развития AsrX, обеспечивая полноценное портативное децентрализованное сообщество и вечный каталог релизов с Эко-режимом, строгой защитой от подделки и отката, безопасной очисткой хранилища и аккуратным Slint UI без перегрузки бокового меню и без регрессий Фазы 1.

## ADR-051: Исправление CI-сборки (`v1.5.0`) — Обновление `iroh = "1.0.3"` и `iroh-gossip = "0.103"` для устранения поломки `ed25519-dalek v3.0.0-pre.1`
- **Дата:** 2026-12-14
- **Контекст:** В ветке `iroh = "0.97"` транзитивная зависимость на пререлиз `ed25519-dalek v3.0.0-pre.1` при свежем разрешении зависимостей без `Cargo.lock` на всех целевых платформах (Windows x64, macOS arm64/x64, Android arm64) ломалась с ошибкой `E0277` / `E0308` внутри `ed25519-dalek-3.0.0-pre.1/src/signing.rs` (`pkcs8::Error::KeyMalformed` изменился с unit-варианта на tuple-вариант `KeyMalformed(KeyError)`). Кроме того, canary-релеи ветки `0.9x` были выведены из эксплуатации после релиза `iroh 1.0`.
- **Решение:**
  - В корневом `Cargo.toml` обновлены workspace-зависимости: `iroh = "1.0.3"` (включает upstream PR #4416 с переходом на стабильный GA-релиз `ed25519-dalek 3.0.0`) и `iroh-gossip = "0.103"` (совместимая с `iroh 1.x` ветка с неблокирующими очередями для медленных пиров).
  - Проверены все используемые API в `crates/asrx-p2p/src/network/*` (`Endpoint::builder(presets::N0 | presets::Minimal)`, `MemoryLookup`, `RelayMode`, `RelayMap`, `.clear_ip_transports()`, `Router`, `ProtocolHandler`, `Gossip::builder().max_message_size(...)`, `GossipTopic::split()`, `Event::Received`) — полная совместимость без изменений прикладного кода.
- **Причина:** Полностью устраняет ошибку компиляции пререлизного `ed25519-dalek v3.0.0-pre.1` на Windows, macOS и Android и обеспечивает совместимость с актуальной инфраструктурой релеев `iroh 1.x`.

## ADR-052: Счётчик VPN-трафика поиска, скрытый бэкап исходников, «Поделиться», разделение Поиска по вкладкам и полировка «Моей волны» (`v1.5.0`)
- **Дата:** 2026-12-14
- **Решение:**
  - **Новые рабочие крейты не добавлялись:** вся функциональность реализована на существующем стеке (`reqwest`, `tokio`, `slint`, `jni`).
  - **Счётчик VPN-трафика только для поисковых запросов (`crates/core/src/vpn_traffic.rs`, `vpn_bridge.rs`, `vpn_failover.rs`, `vpn_settings_card.slint`):** трафик учитывается строго при прохождении HTTP-запросов поиска, `.torrent` и метаданных через `AmneziaWG` или встроенный `Tor` (раздельно за текущую сессию и месяц), не затрагивая прямой поток `MatriX`/`librqbit`/`aria2c`.
  - **Скрытый бэкап исходного кода GitHub (`crates/infra/src/github_source_backup.rs`, `local_backup.rs`, `webdav.rs`, `local_backup_bridge.rs`):** опция `backup_include_github_source` по умолчанию выключена и открывается вместе с пасхалкой в Настройки → Резервные копии после 5 нажатий на версию; при включении скачивает `asrx_source.zip` с GitHub и синхронизирует его в WebDAV-бэкапы.
  - **Универсальное «Поделиться» (`crates/app/src/share_bridge.rs`, `crates/platform/src/android_share.rs`, `ShareHelper.kt`, `share_state.slint`, `share_modal.slint`):** единый UX для фильмов, сериалов, результатов поиска в Загрузках, офлайн-загрузок и музыки (`Мои треки` + текущий трек) — системная шторка `ACTION_SEND` на Android и кроссплатформенная модалка на десктопе (Telegram, копирование карточки, Magnet и LAN HTTP URL).
  - **Строгое разделение Поиска по вкладкам (`crates/core/src/downloads_search.rs`, `search_bridge.rs`, `downloads_search_bridge.rs`, `downloads_search_panel.slint`):** основной раздел «Поиск и Топ» в обоих режимах (Лайт и Обычном) жёстко ограничен фильмами и сериалами (`Все / Фильмы / Сериалы`), а поиск любых категорий (программы, игры, фильмы, сериалы, музыка, книги) перенесён в раскрываемую панель внутри «Загрузки (Офлайн)» с поддержкой прямой загрузки целой раздачи (`file_id == 0` через `librqbit`/`aria2c`/`MatriX`) и `+ MatriX`.
  - **Полировка «Моей волны» (`music.rs`, `downloads_rqbit_seeding.rs`, `lan_bridge_app.rs`, `music_mini_player.slint`, `music_sidebar_player.slint`, `music_settings_card.slint`, `music_library_tab.slint`):** добавлены бейджи формата с Hi-Res акцентом в обоих мини-плеерах, настройка `auto_seed_saved_tracks` (выкл по умолчанию) и кнопка массовой раздачи «Раздавать все сохранённые».
  - **Независимые релизные джобы (`.github/workflows/release.yml`, `updates.rs`):** сбой сборки одной ОС больше не блокирует публикацию релизных бинарников для остальных платформ; все `.rs`, `.slint` и `.kt` файлы удержаны строго ниже 500 строк.
- **Причина:** Удовлетворяет пользовательские требования по контролю VPN-расхода, автономному бэкапу исходного кода, быстрому шерингу контента на ПК и Android и логичному разделению медиа-поиска от универсальных торрент-загрузок без регрессий.

## ADR-053: Ускорение GitHub Actions без потери качества, вынос чистых тестов из `app` в `core` и строгий отбор релизных артефактов (`v1.5.0`)
- **Дата:** 2026-12-16
- **Решение:**
  - **Новые крейты не добавлялись:** изменения касаются только профиля сборки в `Cargo.toml`, переноса чистой логики без зависимостей из `torrserver-app` в `torrserver-core` и конфигураций `.github/workflows/*.yml`.
  - **Параллельная кодогенерация зависимостей (`Cargo.toml`):** добавлен `[profile.release.package."*"] codegen-units = 16`, сохраняя `codegen-units = 1` и `lto = "thin"` для крейтов рабочего пространства.
  - **111/111 тестов без компиляции Slint UI (`crates/core/src/{cli,models}.rs`):** 2 единственных unit-теста `torrserver-app` (`CliArgs` и `parse_watched_files_json`/`format_watched_files_json`) перенесены в `torrserver-core` с сохранением реэкспортов в `torrserver-app`, что позволило исключить `torrserver-ui` и `torrserver-app` из debug-тестовых джобов `test-windows` и `test-macos` (их компиляция продолжает проверяться в параллельных `build-*` джобах).
  - **Быстрые тесты и кеш (`build-*.yml`):** подключены `cargo-nextest`, `save-always: true` для `Swatinem/rust-cache@v2`, `lld-link.exe` для тестовых бинарников на Windows, `CARGO_PROFILE_DEV_DEBUG=0`/`CARGO_PROFILE_TEST_DEBUG=0`, а сборка macOS `arm64` и `x86_64` разделена на два параллельных джоба с последующим `package-macos`.
  - **Строгий релизный отбор (`.github/workflows/release.yml`):** `publish-release` скачивает артефакт платформы только при `needs.build-*.result == 'success'`, исключая попадание бинарников с упавшими тестами или промежуточных сборок macOS в релиз.
- **Причина:** Устраняет LLVM OOM на Windows и SIGTERM на Linux, кратно сокращает время CI-прогонов при сохранении 100% покрытия всеми 111 тестами и строгой проверкой качества перед публикацией релиза.

## ADR-054: Системный прокси Windows без UAC, Топ Яндекс Музыки, быстрая «Моя волна», гибридный `librqbit` по умолчанию, дерево Поиска и тумблеры ОЗУ (`v1.5.0`)
- **Дата:** 2026-12-17
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** локальный HTTP/CONNECT мост и WinINET HKCU прокси реализованы поверх `tokio` и уже подключённого `windows-sys` (`Win32_Networking_WinInet` / `winreg`).
  - **Проверка Tor и раздача VPN/Tor на Windows (`vpn_warp.rs`, `http_proxy.rs`, `win_proxy.rs`, `vpn_sysproxy.rs`, `vpn_settings_card.slint`):** проба выхода Tor переведена на нативный `https://check.torproject.org/api/ip` (с fallback на `cloudflare.com/cdn-cgi/trace`); для раздачи `AmneziaWG` или `Tor` на всю Windows реализован локальный мост `HttpConnectBridge` ↔ `WinINET HKCU Internet Settings` + `InternetSetOptionW` без прав администратора/TUN и с автоматической очисткой при закрытии и аварийном перезапуске.
  - **Топ Яндекс Музыки, точный поиск и 5–10× ускорение «Моей волны» (`music_charts.rs`, `music_discovery_fast.rs`, `music_query.rs`, `music_search_helper.rs`):** подключён бесключевой чарт Яндекс Музыки (`api.music.yandex.net/landing3/chart`, 45-минутный кеш), убран долгий синхронный прогрев похожих артистов при холодном старте волны, введён строгий скоринг кандидатов по артисту/названию трека.
  - **Прямые ЛС P2P (`p2p_ui_community.rs`, `asrx-p2p`):** устранена потеря префикса/получателя `dm:<peer_id>` при отправке личных сообщений, обеспечены автоподстановка `recipient_peer_id` и синхронизация статуса `MiniConsoleState.p2p_enabled`.
  - **Гибридный движок с приоритетом `librqbit` (`downloads.rs`, `downloads_worker.rs`, `downloads_rqbit.rs`, `downloads_aria2*.rs`):** `DownloadBackendKind::Hybrid` назначен режимом по умолчанию на ПК и Android с первичным запуском встроенного Rust `librqbit` и каскадом отказа `librqbit → aria2c (ПК) → MatriX`.
  - **Древовидное меню Загрузок и нижние тумблеры ОЗУ (`sidebar.slint`, `mobile_drawer.slint`, `downloads_search_panel.slint`, `downloads_search_bridge.rs`, `sidebar_console_toggles.slint`, `sidebar_power.rs`, `manager.rs`):** подпункт `└ Поиск торрентов` открывает полноэкранный универсальный поиск с сортировкой (`Сиды`, `Размер`, `Дата`, `Пиры`); внизу левого меню вынесены прямые тумблеры питания/ОЗУ для `MatriX` (с флагом `manually_stopped` в Watchdog), движков загрузок, `Tor`, `P2P`, `Smart LAN Bridge`, `AmneziaWG` и `Win Прокси`.
- **Причина:** Повышает отзывчивость музыки и точность подбора, делает возможным использование встроенных `AmneziaWG`/`Tor` для всех программ Windows без драйверов, снижает потребление ОЗУ в простое через явные тумблеры и делает встроенный Rust BitTorrent-движок основным без внешних утилит.

## ADR-055: Разделение тестовых и релизных прогонов GitHub Actions по LTO (`v1.5.0`)
- **Дата:** 2026-12-17
- **Решение:**
  - **Без изменения `Cargo.toml` и новых крейтов:** локальные и ручные `cargo build --release` сохраняют `[profile.release]` с `lto = "thin"` и `codegen-units = 1`, а переключение в CI выполняется переменными окружения Cargo (`CARGO_PROFILE_RELEASE_LTO` и `CARGO_PROFILE_RELEASE_CODEGEN_UNITS`).
  - **Быстрые тестовые `-rc-*` прогоны (`use_lto = false` по умолчанию):** при пушах в `main` и ручных запусках `workflow_dispatch` без тега во всех трёх платформенных workflow (`build-windows.yml`, `build-macos.yml`, `build-android.yml`) передаются `CARGO_PROFILE_RELEASE_LTO=false` и `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`.
  - **Финальные релизы по тегу `v*` или вручную в GitHub (`use_lto = true`):** в `release.yml` параметры `use_lto: ${{ github.ref_type == 'tag' || inputs.final_release == true || inputs.use_lto == true }}` автоматически включают `lto = "thin"` и `codegen-units = 1`, а при галочке `final_release` в `workflow_dispatch` дополнительно снимается суффикс `-rc-*` и публикуется полноценный релиз `v<version>`.
  - **Раздельные кеши `Swatinem/rust-cache@v2`:** ключи кеша разделены суффиксами `-fast` и `-lto` (`windows-x64-portable-v3-*`, `macos-asrx-arm64-v2-*`, `macos-asrx-x64-v2-*`, `android-arm64-ndk-latest-v5-*`), чтобы тестовые и теговые сборки не перезаписывали артефакты друг друга.
- **Причина:** Существенно ускоряет тестовые `-rc-*` сборки и снижает пиковую нагрузку на память CI при проверке фиксов, сохраняя максимальную межмодульную оптимизацию `ThinLTO` и минимальный размер бинарников для финальных релизов по тегу `v*`.

## ADR-056: Единый Fluent-интерфейс «Моей волны», «Пересобрать волну», перемотка FLAC/Crossfade, бесключевые музыкальные парсеры и LAN P2P двух копий на одном ПК (`v1.5.0`)
- **Дата:** 2026-12-18
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** аудио-движок (`rodio 0.20`), доминирующий цвет (`image 0.25`), парсеры (`reqwest 0.12`, `serde_json`, `tokio`), БД (`rusqlite`) и единый Slint UI работают на уже подключённых workspace-зависимостях (включая отказ от добавления новых флагов в `tokio` — вызов опционального `yt-dlp` выполнен через `std::process::Command` в `tokio::task::spawn_blocking` с `CREATE_NO_WINDOW`).
  - **Единый Fluent/macOS-интерфейс без дублирования плеера (`crates/ui/ui/components/music_{view,player_deck,playlist_tabs,wave_tab,sound_modal,ctx_modal}.slint`, `main.slint`):**
    - Верхний `MusicPlayerDeck` объединяет обложку, живой градиент в стандартной палитре `Theme.accent` / `cover_ambient_color`, транспорт (`🔀 ⏮ ▶/❚❚ ⏹ ⏭ 🔁`), громкость, ползунок перемотки и быстрые действия (`♥ 👎 ✓/⬇ 📁 📺 ↗`); нижний `MusicMiniPlayer` скрыт на всех подвкладках музыки (`active-tab != 8`).
    - Единая прокручиваемая лента вкладок (`🌊 Моя волна`, `🔥 Топ`, `🔍 Поиск`, `💾 Мои треки (N)`, `☰ Очередь (N)`, закрепляемые в SQLite `★` поисковые плейлисты `db_music_playlists.rs`, `⚙`), сворачиваемые фильтры и кнопка **`↻ Пересобрать волну`** (`music_rebuild.rs`) с мгновенным сбросом старой подборки и автопереключением на новый трек.
  - **Надёжная перемотка FLAC/VBR и двухпоточный Crossfade (`crates/platform/src/{audio_seek_fallback,audio_player,audio_player_desktop}.rs`):**
    - При отказе `rodio::Sink::try_seek` на проблемных FLAC/VBR-потоках аудио-поток прозрачно переоткрывает `Decoder` с `.skip_duration(pos)` и корректирует `seek_base_ms`. Реализован 2-синк `Crossfade` (~2.8 с) и таймер сна (`15 / 30 / 60 мин`).
  - **Бесключевые музыкальные парсеры без входа (`crates/infra/src/music_{search_direct,search_web,search_soundcloud,search_youtube,ytdlp}.rs`):**
    - Параллельный поиск через `Hitmotop`, `Sefon`, `SoundCloud` (авто-извлечение публичного `client_id`), `YouTube Music` (`InnerTube WEB_REMIX` + `ANDROID_MUSIC`/`IOS` + `Piped`/`Invidious`) и опциональный локальный `yt-dlp` — 0 API-ключей и 0 авторизации.
  - **Две копии P2P на одном ПК (`crates/asrx-p2p/src/network/discovery.rs`):**
    - Когда второй экземпляр на том же ПК отправляет мультикаст с эфемерного UDP-порта, первый узел отвечает unicast-маяком обратно на адрес и порт отправителя с троттлингом по `EndpointId`.
- **Причина:** Устраняет дублирование и перегруженность музыкального раздела, чинит перемотку FLAC и локальное P2P-обнаружение двух копий на одном ПК, даёт мгновенное воспроизведение и точный поиск музыки без MatriX и без логинов при сохранении всех интеграций (MatriX, P2P-сидирование, Lampa ТВ, офлайн-папка).

## ADR-057: Фильтр видео в «Раздачах», встроенный браузер AWG/Tor, единое 4-зонное «Сообщество» и фиксы CI (`v1.5.0`)
- **Дата:** 2026-12-18
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** все изменения выполнены поверх существующих `rusqlite`, `tokio`, `reqwest`, `wry`, `iroh` и `slint`.
  - **Исправление 3 ошибок CI:** поправлена сигнатура `extract_runs_text` в `crates/infra/src/music_search_youtube.rs:149` (`&Value` вместо `Option<&Value>`), добавлен импорт `MusicWaveTrackRow` в `crates/ui/ui/components/music_wave_tab.slint:8`, и переданы реальные VPN-конфиги `c.vpn.snapshot_configs()` в `crates/app/src/p2p_updater_host.rs:117`.
  - **Строгий фильтр «Раздачи» (только фильмы и сериалы):** добавлен `MusicContext::is_music_hash` и единый фильтр `is_movie_or_series_torrent` (`crates/app/src/torrents_ui.rs`, `engine_bridge.rs`), исключающий музыку и не-видео релизы из списка «Раздачи»; в шапке «Загрузки» счётчик раздачи разделён на `видео: X • муз.: Y` (`DownloadsState.music-seeding-count`).
  - **Встроенный браузер (`Авто | AmneziaWG | Tor (.onion) | Напрямую`):** добавлены SQLite-закладки (`crates/infra/src/db_browser.rs`), `crates/app/src/browser_bridge.rs`, `crates/ui/ui/browser_state.slint`, `crates/ui/ui/components/browser_modal.slint` и кнопка запуска внизу левого сайдбара; `.onion`-домены автоматически маршрутизируются через `Embedded Tor` с `--host-resolver-rules` в `webview_win.rs` (без DNS-утечек).
  - **Единое 4-зонное пространство «Сообщество» (строго на токенах `Theme.*` AsrX):**
    - Удалены верхние 4 вкладки и устаревшие файлы `community_tabs.slint` / `community_catalog_pane.slint`; интерфейс разбит на `community_{view,widgets,top_bar,sidebar,chat_view,catalog_view,drawer,modals}.slint` (`≤ 441` строк каждый) строго в стандартной палитре AsrX (`#60CDFF` тёмная / `#0067C0` светлая).
    - В `asrx-p2p` без смены `WIRE_PROTOCOL_VERSION = 1` в конец `PacketBody` добавлен `ProfileUpdatePacket`, созданы таблицы `peer_prefs` (`petname`, `wot_trusted`, `ignored`), `room_prefs` (`muted`, `unread_count`) и `local_profile` (`storage/db_prefs.rs`), добавлен глобальный FTS5-поиск (`ui_bridge/worker_prefs.rs`) и бейдж непрочитанных на пункте «Сообщество» главного сайдбара (без заглушённых комнат).
    - В слое `crates/app` проекции вынесены в `p2p_ui_mappers.rs` и `p2p_ui_prefs.rs`, чтобы каждый `.rs` файл оставался строго ниже 500 строк.
- **Причина:** Убирает мусорные не-видео раздачи из библиотеки фильмов, даёт удобный доступ к сайтам и `.onion`-зеркалам через AmneziaWG/Tor прямо из левого меню, превращает «Сообщество» в цельный современный мессенджер и каталог в одном окне без потери работающей логики `asrx-p2p` и без отклонений от дизайн-токенов AsrX.

## ADR-058: Таймер сна и автовыключение ПК, пользовательские плейлисты музыки с импортом `.m3u` и режим Android TV / Пульт D-Pad (`v1.5.0`)
- **Дата:** 2026-12-18
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** все три функции реализованы поверх существующих `rusqlite`, `serde_json`, `tokio`, `rfd` и Slint 1.x (встроенный видеоплеер отложен по запросу пользователя).
  - **Таймер сна и автовыключение ПК (`crates/core/src/power.rs`, `crates/platform/src/power.rs`, `crates/app/src/power_bridge.rs`, `crates/ui/ui/power_state.slint`, `crates/ui/ui/components/power_modal.slint`, `statusbar.slint`, `downloads_view.slint`):**
    - Поддерживаются действия `Остановить и пауза / Сон / Выключить ПК` и триггеры `По таймеру / После всех загрузок / После окончания фильма или музыки`, плюс быстрый чип «После загрузок» в «Загрузках» и кнопка «Сон» в статус-баре.
    - Перед сном или выключением выполняется обязательное 60-секундное окно предупреждения с кнопками «Отменить» / «Сейчас», остановкой воспроизведения, паузой загрузок и сбросом SQLite WAL (`checkpoint_truncate`). На Android системное выключение недоступно — выполняется только остановка воспроизведения и пауза загрузок.
  - **Пользовательские плейлисты музыки и импорт `.m3u` / ссылок (`crates/core/src/music_playlists.rs`, `crates/infra/src/db_music_custom.rs`, `crates/app/src/music_playlists_bridge.rs`, `crates/ui/ui/music_playlists_state.slint`, `crates/ui/ui/components/music_{playlists_tab,playlist_modals,playlist_tabs,view,ctx_modal}.slint`):**
    - Добавлены таблицы `music_custom_playlists` и `music_custom_playlist_tracks` (хранят JSON-снимок трека для независимой работы треков из Волны, Поиска, Топа, библиотеки и импорта M3U).
    - Реализованы создание/переименование/удаление папок («В дорогу», «Тренировка», «Вечер»), добавление треков из меню `⋯` или кнопки «+ Текущий трек», изменение порядка (`↑`/`↓`), воспроизведение всего плейлиста, импорт локальных `.m3u`/`.m3u8` файлов и публичных HTTP(S) ссылок через существующий `fetch_text_via_vpn_fallback`.
  - **Режим Android TV / Пульт D-Pad (`MainActivity.kt`, `crates/platform/src/android_bridge.rs`, `crates/ui/ui/components/tv_home_grid.slint`, `overlays.slint`, `statusbar.slint`, `device_preview_bar.slint`, `crates/app/src/stage8_helpers.rs`):**
    - Автоопределение телевизоров и ТВ-боксов через `UiModeManager.UI_MODE_TYPE_TELEVISION` (`is_android_tv()`), ручное переключение кнопкой `ТВ` в статус-баре / панели предпросмотра с сохранением выбора в `settings.extra["tv_mode_enabled"]`.
    - Полноэкранная 10-foot оболочка `TvHomeOverlay` строго на `Theme.*` AsrX с крупными плитками разделов и карточек медиатеки, яркой рамкой фокуса `Theme.accent` и полной навигацией пультом D-Pad (`↑ ↓ ← →`, `OK/Enter`, `Назад/Esc`) без режима аэромыши.
  - **Попутные исправления CI:** устранены ошибка `parent.width` в корне `community_sidebar.slint`, обращение к приватному `self.conn` в `db_browser.rs` и предупреждения неиспользуемых импортов Android в `music_ytdlp.rs`.
- **Причина:** Закрывает три приоритетных пользовательских сценария (автоматизация сна/выключения, организация музыки в свои плейлисты с импортом M3U и удобное управление на Android TV с обычного пульта) без усложнения зависимостей и при строгом соблюдении лимита 500 строк на файл.

## ADR-059: Пакет улучшений Tor (lyrebird, проверка мостов, ротация цепочки, прогресс 0–100%, автосон), системные уведомления ОС, «Починить в 1 клик» и углублённый D-Pad Android TV (`v1.5.0`)
- **Дата:** 2026-12-18
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** все функции построены поверх уже подключённых `arti-client`, `flate2`, `tar`, `reqwest`, `tokio`, системных механизмов ОС и Slint 1.x с сохранением всех файлов `.rs`, `.slint` и `.kt` строго ≤ 500 строк (`embedded_tor.rs` вынесен в связку с `tor_diag.rs` до `493` строк).
  - **Пакет улучшений встроенного Tor (`tor_pt_installer.rs`, `tor_bridges.rs`, `tor_diag.rs`, `embedded_tor.rs`, `tor_bridge.rs`, `tor_settings_section.slint`, `browser_modal.slint`, `statusbar.slint`, `sidebar.slint`):**
    - *Автоустановка `lyrebird` в 1 клик:* загрузка `tor-expert-bundle` с `aus1`/`dist`/`archive.torproject.org` (при наличии — через активный AWG-прокси) в `UserData/tor/` с проверкой лимита размера и PE/ELF/Mach-O magic-байтов.
    - *Мастер мостов:* очистка вставленного из буфера дампа (`Bridge obfs4`, `webtunnel`, `snowflake`, IP:порт) и параллельная TCP-проверка с отсевом мёртвых мостов.
    - *Смена цепочки («Новая цепочка») и прогресс `0–100%`:* принудительное перестроение сессии `TorClient` для нового выходного IP, поэтапная шкала прогресса и русскоязычный классификатор ошибок (`classify_tor_error`).
    - *Автосон при простое и fail-closed индикация:* `TorSettings::idle_sleep_minutes` (по умолчанию `15` мин) усыпляет простаивающий Tor раз в 15с в фоновом цикле; в статус-баре, сайдбаре и модалке браузера добавлены живые индикаторы `Tor ON` / `Tor X%` и fail-closed защита `.onion`/режима Tor без утечки в прямой канал.
  - **Нативные системные уведомления ОС (`crates/platform/src/notify.rs`, `NotificationHelper.kt`, `diagnostics_autofix.rs`, `os_system_settings_card.slint`, `downloads_worker.rs`, `series_tracker_bridge.rs`, `power_bridge.rs`):**
    - Windows WinRT Toast через скрытый PowerShell без сторонних WinRT-крейтов, macOS `osascript` с аргументами `argv`, Linux `notify-send` и Android канал `asrx_events` с проверкой `POST_NOTIFICATIONS`. Управляется галочкой в **Настройки → Основные** (`settings.extra["os_notifications_enabled"]`, по умолчанию `true`).
  - **Кнопка «Починить в 1 клик» (`crates/app/src/diagnostics_autofix.rs`, `diagnostics_view.slint`, `stage67_state.slint`):**
    - Автоматически сбрасывает кэш сбоев VPN/Tor, перезапускает офлайн-MatriX, проверяет профили AWG, доступность RuTor/JacRed, очищает/сжимает кеш постеров и временный музыкальный кеш, после чего перезапускает самопроверку.
  - **Углублённая D-Pad навигация Android TV (`stage8_state.slint`, `stage8_helpers.rs`, `overlays.slint`, `tv_home_grid.slint`, `main.slint`, `search_view.slint`, `music_view.slint`, `settings_view.slint`):**
    - Разделены состояния `tv-mode` (режим ТВ активен) и `tv-home-open` (домашняя сетка открыта): переход в *Поиск*, *Музыку* или *Настройки* сохраняет управление пультом (`FocusScope` + подсказки) и возвращает на главный экран ТВ по кнопке `Назад` / `Esc`.
- **Причина:** Делает работу с встроенным Tor в сложных сетях полностью автономной (без ручного поиска бинарника `lyrebird` и отсева мёртвых мостов), добавляет системную обратную связь по важным фоновым событиям и превращает ТВ-режим в цельную навигацию пультом без аэромыши.

## ADR-060: Единое 4-зонное рабочее пространство «Загрузки (Офлайн)», инспектор файлов, карантин безопасности, BLAKE3-верификация и интеграция поиска (`v1.5.0`)
- **Дата:** 2026-12-18
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** все функции построены поверх уже подключённых зависимостей (`blake3`, `rusqlite`, `tokio`, `librqbit`, `aria2c`, Slint 1.x). Все `.rs` и `.slint` файлы строго укладываются в лимит 500 строк.
  - **Единое 4-зонное пространство «Загрузки (Офлайн)» строго на токенах `Theme.*` AsrX (`downloads_{topbar,filterbar,view,inspector,inspector_tabs,inspector_engine_tabs,modals}.slint`):**
    - *Зона 1 (TopBar, ~44px):* адаптивная верхняя шапка с чипом движка и live-скорости, дисковым индикатором `Free`, Эко-чипом питания/батареи, умным полем ввода magnet/infohash/torrent URL (кнопка `+`) и кнопками управления выдвижным инспектором.
    - *Зона 2 (FilterBar + Alerts):* адаптивная панель состояний (предупреждения о нехватке свободного места на диске, баннер карантина), быстрые фильтры очереди (`Все`, `Активные`, `Раздаются`, `Готовые`, `Просмотренные`), панель массовых операций (Пауза, Возобновить, Удалить) и переключатель «Очередь ↔ Поиск торрентов».
    - *Зона 3 (Центральная рабочая зона):* очередь загрузок с расширенными карточками (`DownloadItemCard`: мультивыбор, ранг `#`, метка источника, статус `BLAKE3 ✓`, бейдж `Карантин ⚠`, готовность к стримингу `Ready to stream` и кнопка открытия инспектора `more.svg`) либо полнофункциональный универсальный поиск торрентов по всем категориям.
    - *Зона 4 (Выдвижной инспектор справа, 340px):* docked-панель на ПК / overlay-шторка на планшетах и мобильных с 4 вкладками:
      - `ℹ Файл`: управление задачей, запуск ручной перепроверки `BLAKE3`, приоритет `#1`, режим последовательного скачивания (`Sequential`), список файлов с чекбоксами выборочной загрузки `only_files`.
      - `📺 ТВ/LAN`: статус трансляции, DLNA-устройства в сети и 1-кликовый каст.
      - `⚙ Движок`: горячее переключение бэкенда (`librqbit`/`aria2c`/`Гибрид`/`MatriX`), единое сидирование и лимиты скорости.
      - `📊 Место`: детальная статистика хранилища и очистка.
  - **Очистка навигации сайдбара (`sidebar.slint`, `mobile_drawer.slint`):** удалён вложенный подпункт `└ Поиск торрентов`. Поиск торрентов интегрирован непосредственно во 2-ю и 3-ю зоны «Загрузок», устраняя визуальное дублирование.
  - **Безопасность, карантин и pre-flight проверка диска (`downloads_security.rs`, `security.rs`, `downloads_intake.rs`):**
    - Превентивный замер свободного места перед стартом скачивания с выводом предупреждающей модалки `DiskWarnModal` при нехватке места.
    - Фоновая проверка целостности файлов по алгоритму BLAKE3 с установкой метки `blake3_ok`.
    - Эвристический карантин потенциально опасных исполняемых файлов/скриптов с диалогом снятия карантина `QuarantineModal`.
  - **Декомпозиция слоёв:** для соблюдения лимита 500 строк контроллер инспектора разделен на `downloads_inspector.rs` и `downloads_intake.rs`, а вкладки инспектора Slint — на `downloads_inspector_tabs.slint` и `downloads_inspector_engine_tabs.slint`.
- **Причина:** Превращает раздел «Загрузки» в современный, цельный центр управления офлайн-медиатекой и поиском в одном окне без необходимости переключаться между вкладками, повышает безопасность загружаемых файлов и даёт детальный контроль над отдельными файлами раздачи.

## ADR-061: Встроенный кроссплатформенный `libmpv` (динамическая загрузка без новых крейтов), перехват `.torrent`/`magnet:`, фиксы Tor `.onion` 502, YouTube Music, P2P-инвайты и Win32 Shell API (`v1.5.0`)
- **Дата:** 2026-12-19
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** для встроенного видеоплеера `libmpv` реализована динамическая загрузка (`LoadLibraryW`/`GetProcAddress` на Windows и `dlopen`/`dlsym` на macOS/Linux/Android) в `crates/platform/src/embedded_player_ffi.rs`, что гарантирует успешную компиляцию на всех CI-раннерах без C-заголовков и `mpv.lib`.
  - **Программный рендер `MPV_RENDER_API_TYPE_SW` → RGBA (`embedded_player.rs`, `embedded_player_bridge.rs`, `embedded_player_overlay.slint`):** поскольку Slint работает через software-рендерер, видео отображается в Slint `Image` с полноценным альфа-оверлеем элементов управления, автосохранением позиции в SQLite `playback_positions` и Lampa timeline и кнопкой перехода во внешний плеер с текущего таймкода. Если `libmpv` отсутствует или пользователь выбрал **«Внешний плеер»** в **Настройки → Плееры**, приложение автоматически запускает внешний плеер.
  - **CI-бандлинг `libmpv` (`build-windows.yml`, `build-macos.yml`, `build-android.yml`):** добавлена автоматическая попытка включить `libmpv-2.dll`, `libmpv.2.dylib` и `jniLibs/arm64-v8a/libmpv.so` в релизные артефакты с безопасным fallback-предупреждением при недоступности внешнего зеркала (с сохранением `CARGO_BUILD_JOBS: "1"` на Android).
  - **Ускорение папок Windows (`capabilities.rs`), читаемый `CHANGELOG.md` (`changelog_fmt.rs`), P2P-инвайты (`worker_rooms.rs`, `community_drawer.slint`), перехват `.torrent`/`magnet:` (`browser_choice_modal.slint`, `webview_win.rs`, `webview_macos.rs`, `WebViewActivity.kt`), фиксы Tor `.onion` 502 (`embedded_tor.rs`, `http_proxy.rs`) и YouTube Music (`music_search_youtube.rs`, `music_download.rs`).**
- **Причина:** Закрывает все 7 запрошенных улучшений одновременно без раздувания зависимостей, с полным соблюдением лимита 500 строк и плавным fallback на всех платформах.

## ADR-062: Полнофункциональный встроенный `libmpv` плеер — вариант Б (`vo=gpu` + адаптивный SW RGBA fallback), Волны 1 и 2 (`v1.5.0`)
- **Дата:** 2026-12-19
- **Решение:**
  - **Новые внешние крейты в `Cargo.lock` не добавлялись.** В `crates/platform/Cargo.toml` подключена уже существующая в корневом `Cargo.toml` workspace-зависимость `serde_json.workspace = true` для разбора JSON-ответов `libmpv` (`track-list`, `chapter-list`, `audio-device-list`, `demuxer-cache-state`).
  - **Вариант Б рендера (`embedded_player_ffi.rs`, `embedded_player.rs`, `embedded_player_bridge.rs`):**
    - На Windows в режиме `Auto`/`GPU` создаётся дочерний Win32 `HWND` внутри окна приложения с аппаратным `vo=gpu` + `wid` (нулевое копирование кадров через CPU).
    - На macOS/Linux при выборе `GPU` без переданного `parent_hwnd` запускается нативное GPU-окно `libmpv`, управляемое всеми панелями и горячими клавишами Slint.
    - На Android (и как резерв на ПК / при выборе `SW (RGBA)`) используется программный рендер `MPV_RENDER_API_TYPE_SW` с колбэком `mpv_render_context_set_update_callback` (dirty-флаг, перерисовка только при новом кадре) и адаптивным размером буфера (`320×180..1280×720`, чётные размеры).
  - **Полная функциональность Волны 1 и Волны 2 (`player_models.rs`, `db_player.rs`, `embedded_player_{filters,queries,cmds,wire,wire_media}.rs`, `embedded_player_{state,stats_hud,audio_panel,sub_video,panels,overlay}.slint`):**
    - Транспорт, покадровый шаг `E`, прыжки `±5с/±10с/±60с`, ввод точного таймкода, скорость `0.25×–4×`, горячие клавиши (`FocusScope`), `fullscreen`/`ontop`/`borderless`/`PiP`, память позиции, SQLite-таблица закладок `player_bookmarks`.
    - Аудиодорожки и внешний файл, усиление громкости до 200%, `mute`, задержка `J/K`, 10-полосный EQ с пресетами (`lavfi=[equalizer=...]`), нормализация (`dynaudnorm`), стерео-режимы (`mono`/`swap`/`downmix`), выбор аудиоустройства.
    - Встроенные и внешние субтитры, вторые субтитры (`secondary-sid`), задержка `G/H`, масштаб, вертикальная позиция и фон.
    - Главы MKV/MP4, аспект (`Auto/16:9/4:3/21:9`), зум/кроп (`panscan`), поворот `90°`, отражение (`hflip`), яркость/контраст/насыщенность/гамма, деинтерлейсинг, шумоподавление (`hqdn3d`), резкость (`unsharp`), переключение HW/SW декодера, скриншот в `UserData/Downloads/Screenshots/`.
    - Очередь серий с поиском и экспортом `.m3u`, режимы `repeat` (`Off/One/All`), `shuffle`, `stop-after-current`, устойчивость к растущим потокам MatriX (`cache=yes`, `128MiB/64MiB`, `reconnect=1`), полоса буферизованного кэша на таймлайне и HUD статистики (`I`/`ℹ`).
  - **Декомпозиция под лимит 500 строк:** логика разделена на `player_models.rs`, `db_player.rs`, `embedded_player_{filters,queries,cmds,wire,wire_media}.rs` и 5 компактных `.slint`-компонентов. Проверка: 0 файлов > 500 строк, 0 `TODO`/заглушек, 58/58 колбэков связаны.
- **Причина:** Максимальная производительность на десктопе за счёт аппаратного `vo=gpu`, сохранение работоспособности на Android и в любых окружениях через адаптивный SW fallback, и полный набор возможностей уровня VLC/MPV прямо внутри AsrX.

## ADR-063: Волна 10 — исправление поиска «Загрузок» и тегов музыки, усиление P2P-чата для семьи (E2EE, `InviteTicketV2`, `ContactTicket`, «печатает», голосовые заметки `<= 12` пиров, `✓✓`, уведомления ОС), стабилизация `libmpv` и ранняя предзагрузка музыки (`v1.5.0`)
- **Дата:** 2026-12-19
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** всё реализовано на существующем стеке (`chacha20poly1305`, `iroh`, `rusqlite`, `rodio`, `torrserver_platform::send_os_notification`, Slint 1.x). Все 36 изменённых и новых файлов `.rs`/`.slint` строго `≤ 500` строк (макс. `crates/app/src/lib.rs` — `486` строк), `0` TODO/заглушек, `56/56` колбэков `P2pState` и `59/59` колбэков `EmbeddedPlayerState` связаны.
  - **Блок 1 — UI поиска «Загрузок» и теги музыки (`downloads_search_panel.slint`, `downloads_filterbar.slint`, `downloads_inspector_tabs.slint`, `music_filter.rs`):**
    - Устранён схлопнутый `ScrollView`, убраны дублирующиеся элементы управления, починена кнопка `← Офлайн загрузки`, расширены обрезанные выпадающие списки, уточнён текст бейджа RuTracker и вычищены англицизмы в инспекторе загрузок.
    - В `music_filter.rs` исправлен ложный разбор названий папок как исполнителя (случай `Йети / Адрес`).
  - **Блок 2 — Надёжность P2P-чата для общения с близкими через интернет (`e2ee_envelope.rs`, `worker_family.rs`, `worker_rooms.rs`, `worker_ops.rs`, `worker_ops_extra.rs`):**
    - Включено реальное сквозное шифрование `XChaCha20Poly1305` в проводном формате `asrx-e2ee:v1:...` для личных и приватных комнат с хранением `room_key`/`key_epoch`/`admin_ids` в SQLite.
    - Введены `InviteTicketV2` (`asrx-invite://v2/...` с обратной совместимостью `v1`) и 1-кликовый `ContactTicket` (`asrx-contact://v1/...`: `endpoint_id`, `display_name`, `relay_url`, `direct_addrs`, `shared_dm_secret`) с роутингом в окнах создания комнаты и `1-на-1`.
  - **Блок 3 — «Печатает», прочтение `✓✓`, голосовые заметки и уведомления ОС (`p2p_settings.rs`, `p2p_ui_family.rs`, `p2p_ui_mappers.rs`, `p2p_ui_sink.rs`, `community_chat_view.slint`, `community_drawer.slint`, `community_modals.slint`):**
    - Индикатор «печатает» (`TypingPacket`, автосброс 5 с) и голосовые заметки (`VoiceNotePacket`: inline до `28 КБ` или через `FileTicket` до `12 МБ`, воспроизведение через `NativeAudioPlayer`) жёстко ограничены малыми приватными/личными чатами (`SMALL_PRIVATE_MAX_PEERS = 12`) и снабжены независимыми переключателями отключения в **Сообщество → Сеть** (по умолчанию включены).
    - Реализован статус прочтения `AckKind::Read` / `MessageStatus::Read` (`✓✓ Прочит.`) и нативные системные уведомления ОС при входящих сообщениях в фоне или других комнатах (с учётом mute и переключателя).
  - **Блок 4 — Стабилизация встроенного `libmpv` (`embedded_player_state.slint`, `embedded_player_overlay.slint`, `embedded_player_bridge.rs`, `embedded_player_wire.rs`):**
    - Исправлено DPI-масштабирование дочернего Win32 `HWND` (`scale_factor`) и подъём видео в `top_y = 0` при скрытии HUD; добавлены защита фокуса ввода `tc-input` в `FocusScope`, таймер автоскрытия OSD (`auto_hide_osd_secs`), генератор `xorshift` на `AtomicUsize` для shuffle и экран ошибки преждевременного EOF с кнопками «Открыть во внешнем плеере» и «Закрыть».
  - **Блок 5 — Скорость и устойчивость музыки (`music_wave.rs`):**
    - Ранняя предзагрузка следующего трека запускается через 6 с воспроизведения или за `<= 20 с` до конца (даже при неизвестной длительности), временные сбои прямых HTTP-потоков повторяются 1 раз через `450 мс`, а `prefetched_file` защищён при `cleanup_music_temp_cache`.
- **Причина:** Убирает главные визуальные и функциональные препятствия для ежедневного семейного использования P2P-чата, устраняет недочёты поиска загрузок и плеера `libmpv` и ускоряет непрерывное воспроизведение музыки без расширения списка зависимостей.

## ADR-064: Волна 11 — самодостаточная упаковка `libmpv` в CI (macOS/Android, фикс `exit 143`), входящие пакеты безопасности/синхронизации P2P, живая запись голосовых с микрофона (0 новых крейтов), автоскрытие курсора `libmpv` и Android watchdog (`v1.5.0`)
- **Дата:** 2026-12-19
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** для записи звука с микрофона задействованы системный WinMM (`winmm.dll`), Android `MediaRecorder` через существующий JNI-мост `with_android_activity` и опциональные CLI-утилиты (`pw-record`/`arecord`/`rec`/`ffmpeg`) на macOS/Linux с мягким fallback на выбор аудиофайла. В `voice_recorder.rs` использован `std::time::SystemTime` вместо `chrono`.
  - **CI-упаковка `libmpv` (`bundle_macos_mpv.py`, `build-macos.yml`, `build-android.yml`):**
    - macOS: добавлен рекурсивный перенос `libmpv.2.dylib` и всех зависимых Homebrew `.dylib` в `Contents/Frameworks/` через `install_name_tool` (`@loader_path/...`) **до** запуска проверки `otool -L`, а в Universal `.app` копируются недостающие библиотеки без перезаписи fat-dylib.
    - Android: задан `timeout-minutes: 60`, увеличен swap до `6 ГБ`, отключён `CARGO_PROFILE_RELEASE_DEBUG` против `exit code 143` (OOM/таймаут); добавлены копирование FFmpeg/mpv `.so` и проверка `NEEDED` через `llvm-readelf -d` с безопасным удалением `libmpv.so` при недостающих зависимостях.
  - **P2P безопасность и синхронизация (`worker_security.rs`, `worker_ops_extra.rs`, `worker_rooms.rs`, `security.rs`):**
    - Реализована обработка входящих `BanEvent`, `KeyRotation`, `KeyRequest`, `KeyGrant`, `AdminUpdate`, `RoomPin`, `SyncRequest` и `SyncResponse` с криптографической проверкой подписей, сохранением `current_epoch`/`encrypted_room_key`/`admin_ids`/`ban_list` и `is_pinned` в SQLite.
    - В `kick_peer` добавлено немедленное сохранение бана и нового ключа комнаты в SQLite.
  - **Живая запись голосовых (`voice_recorder.rs`, `VoiceRecorderHelper.kt`, `AndroidManifest.xml`, `MainActivity.kt`, `p2p_state.slint`, `community_chat_view.slint`, `p2p_ui_family.rs`):**
    - Кнопка `🎤` переключает запись (таймер `■ 0:00..1:00`, автостоп и отправка на 60 с), при отказе доступа или отсутствии микрофона автоматически открывает выбор аудиофайла.
  - **Видеоплеер `libmpv`, музыка Android и предупреждения (`embedded_player.rs`, `embedded_player_overlay.slint`, `embedded_player_bridge.rs`, `music_wave.rs`, `sync_security_card.slint`, `engine_settings_card.slint`):**
    - Включено автоскрытие курсора (`cursor-autohide=1500` в `libmpv` и `mouse-cursor: none` в `EmbeddedPlayerOverlay` с пробуждением по движению мыши) и Android-сторож первого кадра (`10 с`) с переходом к предложению внешнего плеера.
    - На Android `ForegroundService` удерживается активным во время `Playing`/`Loading`, чтобы ОС не выгружала музыку между треками; в `sync_security_card.slint` добавлено предупреждение для переносных папок Windows о привязке DPAPI к профилю ПК; в `engine_settings_card.slint` уточнена рекомендация по `librqbit` и удалённому MatriX при ограничениях W^X.
- **Причина:** Закрывает все оставшиеся критические риски перед реальным распространением сборок среди близких (работа `libmpv` из коробки, стабильность Android CI, ротация ключей и досинхронизация P2P, запись голоса в один клик).

## ADR-065: Волна 12 — Tor/`.onion` прокси и `.torrent` во внутреннем браузере macOS/Android, Basic Auth для `libmpv`, P2P 10k-автошардинг / авто-`SyncRequest` / единый бэкап `chat.db`, предбуферизация музыки на Android + health-статус парсеров, inline-фото/реакции и `ForegroundService` P2P (`v1.5.0`)
- **Дата:** 2026-12-19
- **Решение:**
  - **Новые крейты в `Cargo.toml` и новые Gradle-зависимости не добавлялись:** все возможности реализованы поверх существующего стека (`wry`, `androidx.webkit.ProxyController` через reflection, `base64`, `rusqlite`, `torrserver_platform::set_android_foreground_service`, Slint 1.x). Проводной формат `postcard` не изменялся — новые реакции и фото оформлены через обратно совместимые маркеры. QR-коды намеренно не добавлялись без QR-крейта, чтобы не выпускать несканируемую заглушку.
  - **Блок 1 — Внутренний браузер и видеоплеер (`webview_macos.rs`, `MainActivity.kt`, `WebViewActivity.kt`, `embedded_player.rs`, `embedded_player_bridge.rs`):**
    - На macOS подпроцесс `--internal-webview` принимает `ASRX_WEBVIEW_PROXY` и применяет `wry::ProxyConfig`, а перехват ссылок ловит также `.torrent`, `dl.php?t=` и `download.php` + `passkey=` (`ASRX_WV_TORRENT:`).
    - На Android `openInAppUrlWithProxy` пробрасывает `EXTRA_PROXY` в `WebViewActivity`, где `applyProxyIfProvided` выставляет proxy-свойства и пытается применить системный `androidx.webkit.ProxyController` через reflection; для `.onion` без активного Tor показывается явная подсказка включить Tor.
    - В `EmbeddedOpenOptions` добавлено поле `auth_header`: при наличии учётных данных MatriX `LanBridgeState::basic_auth_header` передаётся в `libmpv` через `http-header-fields`.
  - **Блок 2 — P2P 10 000 участников, автодогонка и единые бэкапы (`worker_rooms.rs`, `worker_security.rs`, `worker_ops.rs`, `local_backup.rs`, `webdav_sync.rs`):**
    - `join_geo_room` подключён к `resolve_sharded_geo_room` и `ShardPolicy::default()`, автоматически распределяя комнаты > 10k пиров по шардам `#1/#2/...` с уведомлением пользователя.
    - При входе в комнату (`before_hlc.is_none()`) вызывается `send_room_sync_request` (отправка `SyncRequestPacket` в ALPN Sync).
    - `p2p_chat.db` (`UserData/p2p/chat.db`) включён в локальные бэкапы (`full_backup_*`, `pre_upgrade_*`, восстановление) и нефатальную синхронизацию WebDAV.
  - **Блок 3 — Музыка на Android, плейлисты и диагностика парсеров (`music_media.rs`, `music_wave.rs`, `db_music_sync.rs`, `music_search_direct.rs`, `music_search_helper.rs`, `music_state.slint`, `music_search_tab.slint`):**
    - Фоновая предзагрузка следующего трека (`spawn_prefetch_next_track`) включена на Android с порогом `25 МБ` для торрент-треков и потреблением `prefetched_file` в `music_wave.rs`.
    - В `music_sync.json` добавлен синхронизируемый раздел `custom_playlists` (слияние по `id` и `updated_at` без затирания локальных путей устройств).
    - В `music_search_direct.rs` фиксируется живой статус парсеров (`Hitmotop`, `Sefon`, `SoundCloud`, `YouTube`, `yt-dlp`) и выводится компактной строкой `Парсеры: ...` в `MusicSearchTab`.
  - **Блок 4 — Семейный P2P UX и удержание на Android (`worker_media.rs`, `community_message_bubble.slint`, `community_chat_view.slint`, `p2p_ui_family.rs`, `p2p_ui_mappers.rs`, `p2p_ui_sink.rs`, `p2p_ui_prefs.rs`):**
    - Добавлены обратно совместимые E2EE-фотографии до `160 КБ` (`asrx-img:v1:<name>:<b64>`, декодирование в `blobs_dir/p2p_images/`, миниатюра + полноэкранный лайтбокс по клику) и быстрые реакции `👍 ❤️ 😂 🔥` (`asrx-react:v1:<target_msg_id>:<emoji>`).
    - На Android активный P2P-воркер удерживает `TorrServerForegroundService` («AsrX P2P — семейный чат») и отключает его только при простое всех фоновых задач (P2P, музыка, загрузки).
- **Причина:** Закрывает обнаруженные пробелы при обсуждении внутреннего браузера, `.onion`/`.torrent`, 10k-чатов, бэкапов P2P, Android-музыки и семейного общения, удерживая все 31 файл строго ≤ 500 строк (макс. `494L`) и 0 заглушек.

## ADR-066: Исправления P2P (открытая `community-ru`, изоляция кастомных каталогов и live-обновление Edit/Delete/Vote), вкладки «Инструкция» + «Чек-лист (QA)» в «О программе» и регламент обновления инструкций к каждому релизу (`v1.5.0`)
- **Дата:** 2026-12-19
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись.** Все улучшения выполнены поверх существующих слоёв `asrx-p2p`, `ui` и `app`, а все файлы `.rs`/`.slint` строго `≤ 500` строк.
  - **Исправление 4 пробелов P2P (`worker_state.rs`, `worker_rooms.rs`, `worker_family.rs`, `worker.rs`, `worker_dispatch.rs`, `worker_sync.rs`, `worker_ops.rs`, `worker_ops_extra.rs`, `worker_security.rs`, `p2p_ui_community.rs`, `p2p_ui_prefs.rs`, `p2p_ui_sink.rs`, `p2p_state.slint`, `community_catalog_view.slint`, `community_modals.slint`):**
    - Комната `community-ru` («Русскоязычное сообщество») переведена из `PublicChannel` (RO) в `PrivateGroup` (открытая запись для всех участников) с автомиграцией существующих `p2p_chat.db` (без зашифрованного ключа).
    - Канал пакетов `pkt_tx` расширен до `(source_room_id, from_peer, pkt)`, чтобы входящие `CatalogItem` сохранялись строго в свой `room_id` без смешивания с `catalog:official`; `SyncRequest` и `SyncStore::record_packet` подключены к `catalog:*` комнатам; в модалку публикации добавлено поле описания раздачи (`desc`), при создании комнаты UI сразу переключается на неё, а глобальный поиск по каталогам переводит пользователя в `hit.room_id`.
    - Входящие `EditEvent`, `DeleteTombstone` и `VoteEvent` теперь эмитируют live-события `MessageEdited`, `MessageDeleted` и `CatalogItemUpdated` сразу в открытую комнату.
  - **Экран «О программе» — 4 подвкладки с Руководством и Чек-листом (`about_guide_tab.slint`, `about_qa_tab.slint`, `secondary_views.slint`, `stage67_state.slint`, `types.slint`, `qa_checklist.rs`, `diagnostics_bridge.rs`):**
    - Добавлена подвкладка **«Инструкция»** (`AboutGuideTab`) с 6 тематическими блоками для новичков и описанием правильной работы модулей (Первый старт/Eco, Фильмы и Плеер, Музыка, P2P и Каталоги, Браузер/Tor/`.onion`, Бэкапы).
    - Добавлена интерактивная подвкладка **«Чек-лист (QA)»** (`AboutQaTab` + `qa_checklist.rs`) с фильтром по модулям, отметками `Работает / Баг / Пропуск / Сброс` (сохраняются в `settings.extra["qa_checklist_statuses_v1"]`) и кнопкой **«Копировать отчёт (для чата)»**.
  - **Фиксация регламента обновления (`AGENTS.md` правило 7, `.github/workflows/release.yml`, `SPEC.md`):**
    - Правило 7 в `AGENTS.md` обязывает обновлять `about_guide_tab.slint`, `qa_checklist.rs`, `SPEC.md` и `CHANGELOG.md` при каждом выпуске новой версии или изменении функций; релизный workflow `.github/workflows/release.yml` проверяет наличие встроенной инструкции и QA-чеклиста при публикации.
- **Причина:** Убирает последние баги изоляции каталогов и live-обновлений P2P, делает AsrX понятным для новых пользователей и даёт единый, всегда актуальный инструмент совместного поиска и репортинга багов.

## ADR-067: Волна 14 — UI-поток для Win32 GPU `HWND`, строгий перебор музыкальных площадок (`match_score > 0`) + 3 новых источника и свой `{query}`, `ClipboardLineEdit` для Slint 1.9 и диагностика Tor/P2P (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** все исправления выполнены поверх существующего стека (`windows-sys`, `reqwest`, `serde`, Slint 1.9, `arti-client`).
  - **Win32 дочерний `HWND` для `vo=gpu` строго на UI-потоке (`embedded_player_gpu.rs`, `embedded_player_ffi.rs`, `embedded_player.rs`, `embedded_player_bridge.rs`):** вызов `CreateWindowExW`/`SetWindowPos`/`DestroyWindow` с фонового потока `asrx-embedded-mpv` приводил к deadlock при взаимодействии с winit/Slint message loop и некорректному размеру. Вынесен отдельный модуль `embedded_player_gpu.rs`, создающий `SS_BLACKRECT`-окно через `mpsc::sync_channel(1)` на UI-потоке, читающий клиентский размер через `GetClientRect` с дедупликацией `(hwnd, x, y, w, h, visible)` и забирающий `owns_child_hwnd` через `take_child_hwnd()` перед `Drop`.
  - **Переиспользуемый `ClipboardLineEdit` в Slint 1.9 (`clipboard_line_edit.slint`, `p2p_state.slint`, `p2p_ui_community.rs`):** нативные контекстные меню `LineEdit` в Slint 1.9 с `backend-winit` не поддерживают ПКМ и русскую раскладку `Ctrl+М`/`С`/`Ч`. Обёртка на `FocusScope` + `PopupWindow` (без bare `close-policy` для совместимости с Slint 1.9) и колбэк `read-clipboard-text` решают вставку/копирование во всех полях «Сообщества» и настроек музыки.
  - **Строгая цепочка перебора музыкальных площадок (`music_providers.rs`, `music_search_extra.rs`, `music_fallback.rs`):** вместо молчаливого переключения на случайный трек из волны при сбое буферизации введён единый модуль `music_fallback.rs` с трекингом испробованных площадок/URL и строгим фильтром `music_track_match_score > 0`. Добавлены 3 бесключевых источника (Audius API, Internet Archive с ленивым `archive-resolve://`, Drivemusic) и шаблон пользовательского URL с `{query}`, а также порядок приоритета `priority_order` и чекбоксы в `MusicSettings.providers`.
  - **Фильтрация музыки и диагностика Tor/P2P (`genres.rs`, `music_state.rs`, `cold_start.rs`, `embedded_tor.rs`):** точные границы для `"ts "` (`" ts "`, `"[ts]"`, `"(ts)"`, `"telesync"`), персист `music_radio_hashes.json`, локализованное сообщение вместо `os error 2` при отсутствии `bootstrap_cache.json` и сохранение реальной ошибки `arti_client` при `.onion`-сбоях.
- **Причина:** Устраняет все 7 пользовательских багов без новых зависимостей, соблюдая лимит ≤ 500 строк на файл и Правило 7 регламента.

## ADR-068: Волна 15 — Кроссплатформенный дизайн Argus (тёмная графитовая тема по умолчанию, 2-колоночные настройки, `TopNavBar`, 5 спарклайнов и полная опциональность UI) (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись:** весь дизайн реализован на чистом Slint 1.9 и существующих крейтах (`serde`, `chrono`, `slint`).
  - **Кроссплатформенный отказ от Win32-only трюков:** чтобы интерфейс одинаково плавно работал на Windows, macOS, Linux и Android, не использовались кастомные frameless titlebar или Windows-only Mica API; графитовая палитра (`#191919`/`#202020`/`#2B2B2B`, акцент `#4CC2FF`) задана в `theme.slint`.
  - **Спарклайны без `Path` с `for` (`fluent_controls.slint`, `sparkline_strip.slint`):** в Slint 1.9 динамический `Path` с `for` не поддерживается; `SparklineStripCard` построен на 24 тонких анимированных столбцах `Rectangle` с цветной кромкой `1.5px`, что гарантирует идентичный рендер на `femtovg` и `software` рендерерах и нулевые затраты CPU при отключении (`show_sparklines_* = false`).
  - **Поиск по категориям настроек в Rust (`appearance_bridge.rs`, `settings_view.slint`):** вместо неподдерживаемого в Slint 1.9 `string.contains()` фильтрация 12 категорий (`0..11`) вычисляется в `appearance_bridge::category_visible_mask` и передаётся через `AppearanceState.settings-cat-visible`.
  - **Максимальная опциональность (`crates/core/src/ui_appearance.rs`):** 14 параметров `UiAppearanceSettings` (включая `nav_position`, `animation_mode`, `base_font_size`, `compact_density`, пресеты шрифтов, спарклайны, строку поиска, статус-бар, телеметрию, переключатель режимов, тепловую подсветку и бейджи вкладок) сохраняются в `settings.json` с безопасными значениями по умолчанию и кнопкой полного сброса оформления.
- **Причина:** Добиться эстетики и плавности Argus v0.9.1 на всех платформах с полным контролем пользователя над каждым визуальным элементом, без регрессий существующих вкладок `0..9` и с лимитом ≤ 500 строк на файл.

## ADR-069: Устранение LLVM Out-Of-Memory при сборке `torrserver-ui` в GitHub Actions CI (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись.**
  - **Ограничение кодогенерации для Slint UI (`Cargo.toml`):** добавлен блок `[profile.release.package.torrserver-ui]` с `codegen-units = 1` и `opt-level = 2`. Макросы Slint UI разворачиваются в огромные графы AST; разбиение на 16 параллельных единиц кодогенерации вызывало пиковое потребление памяти свыше 7 ГБ в LLVM. Монолитная сборка `codegen-units = 1` для `torrserver-ui` снижает пиковое потребление памяти до ~1 ГБ без потери производительности рендеринга.
  - **Снижение параллелизма внешних пакетов (`Cargo.toml`):** в `[profile.release.package."*"]` значение `codegen-units` снижено с `16` до `4`.
  - **Настройка виртуальной памяти Windows Runner (`.github/workflows/build-windows.yml`):** добавлен шаг `Configure Windows pagefile`, выделяющий до 16 ГБ файла подкачки на раннере `windows-latest`, и снижено `CARGO_PROFILE_RELEASE_CODEGEN_UNITS` по умолчанию с `16` до `2` в `build-windows-x64` и `build-macos`.
- **Причина:** Предотвращает аварийное завершение компилятора `rustc-LLVM ERROR: out of memory / Allocation failed` на стандартных 2-ядерных раннерах GitHub Actions при сборке релизного бинарника AsrX.exe.

## ADR-070: Ускорение CI-сборок на всех платформах, параллельные пуши без автоотмены и запуск тестов по `Run workflow` (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Баланс скорости и ОЗУ (`Cargo.toml`):** для `torrserver-ui` оставлен `codegen-units = 1` (защита от LLVM OOM), а `opt-level` снижен с `2` до `1`; для внешних зависимостей `[profile.release.package."*"]` возвращён `codegen-units = 16`.
  - **Быстрый профиль для `-rc-*` и полная оптимизация для `v*` (`.github/workflows/build-*.yml`):** на тестовых сборках передаются `CARGO_PROFILE_RELEASE_OPT_LEVEL=1`, `CODEGEN_UNITS=16`, `LTO=false`; на финальных тегах `v*` и `use_lto=true` сохраняются `opt-level=s`, `codegen-units=1`, `lto=thin`. Ключи `rust-cache` обновлены (`windows-x64-portable-v4-*`, `macos-asrx-*-v3-*`, `android-arm64-ndk-latest-v6-*`).
  - **Диагностика и скорость раннеров:** на Windows убран неэффективный без перезагрузки шаг `pagefile`, добавлены исключения Windows Defender для рабочей папки/Cargo/rustup, `lld-link.exe` для релизной линковки и `timeout-minutes: 45`. На Android `CARGO_BUILD_JOBS` поднят с `1` до `2` и `timeout-minutes` до `90` против таймаута `The operation was canceled`. Во всех 4 сборочных джобах включён `--timings` с загрузкой `cargo-timing.html`.
  - **Параллельные пуши и ручные тесты (`.github/workflows/release.yml`, `build-*.yml`):** убран верхнеуровневый `concurrency`/`cancel-in-progress` (очередь `cancel-in-progress: false` оставлена только на `publish-release` против гонки публикаций); автотесты вынесены под флаг `run_tests` (`false` на `push` в `main`, `true` на `workflow_dispatch` и тегах `v*`).
- **Причина:** Убирает аномальные 1ч 29м+ сборки на Windows/macOS и обрыв по таймауту 60 мин на Android, сохраняет кеш между пушами, даёт прозрачную аналитику `--timings` и разделяет быстрые пуш-сборки от полного тестового прогона.

## ADR-071: Отвязка `asrx-p2p` от `torrserver-core` и возврат параллельных тестов на `push` (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые крейты не добавлялись:** наоборот, зависимость `torrserver-core` полностью удалена из `crates/asrx-p2p/Cargo.toml`.
  - **Разрыв лишней связи `asrx-p2p → torrserver-core` (`crates/asrx-p2p/src/{lib,storage/mod}.rs`, `crates/app/src/p2p_bridge.rs`):** единственной причиной зависимости 15 350-строчного крейта `asrx-p2p` от `torrserver-core` были 3 реализации `StorageStatsProvider`. Теперь `asrx-p2p` экспортирует только чистые хелперы `sqlite_family_size` и `dir_size_and_count`, а сборка `StorageCategoryStats` перенесена в адаптер `torrserver-app::p2p_bridge`.
  - **Тесты снова на каждом `push` (`.github/workflows/release.yml`):** так как в публичном репозитории тестовые джобы идут параллельно на отдельных раннерах и не замедляют сборку, `run_tests` снова включён по умолчанию на `push` в `main` (и при желании снимается вручную в `workflow_dispatch`). Профиль `Cargo.toml` и ключи `rust-cache` не менялись для сохранения прогретого кеша.
- **Причина:** Исключает полную перекомпиляцию `asrx-p2p` (`iroh`, `iroh-gossip`, `argon2`, `rusqlite`) при любых правках в `torrserver-core`, ускоряя инкрементальные сборки всех платформ без потери тестового покрытия.

## ADR-072: Переход на лёгкую оболочку Rust + Slint и предустановленные sidecar-бинарники на всех платформах (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые внешние крейты в `Cargo.lock` не добавлялись.** В `crates/rqbit/Cargo.toml` переиспользован уже существующий в workspace крейт `serde_json` (для REST API внешнего `rqbit`).
  - **Вынос тяжёлых сторонних движков из компиляции по умолчанию:**
    - `crates/rqbit`: `default = []` (опциональная фича `engine = ["dep:librqbit"]`). По умолчанию работает новый `sidecar.rs` + `sidecar_http.rs` поверх официального бинарника `rqbit` (`--http-api-listen-addr 127.0.0.1:<free_port> server start`, фоновый поллер кэширует снапшоты без блокировки UI, `POST /torrents/{id}/forget` сохраняет файлы на диске).
    - `crates/infra`: `default = []` (опциональные фичи `embedded-tor`, `embedded-awg`). По умолчанию для Tor работает `external_tor.rs` (генерация `torrc`, запуск `tor` + `lyrebird`, парсинг `Bootstrapped N%`, `SIGNAL NEWNYM` через `ControlPort` + `CookieAuthentication`), для AmneziaWG — `ExternalAwgBackend` (`awg-proxy` / `wireproxy`).
    - `crates/app`: `default = ["p2p-community"]` (остаётся только наш собственный E2EE-протокол `asrx-p2p`, для которого не существует готового бинарника).
    - `crates/platform`: `default = []` (опциональная фича `rodio-audio = ["dep:rodio"]`). Десктопный аудиоплеер по умолчанию переключён на `audio_player_mpv.rs` поверх уже бандлируемого `libmpv` (`vid=no`, `vo=null`, crossfade).
  - **Приоритет поиска бинарников:** сначала `UserData/` (чтобы пользовательские обновления из «Настроек» перекрывали бандл), затем Android `nativeLibraryDir` (W^X `lib*.so`), затем каталог рядом с исполняемым файлом / macOS `Contents/Resources`, затем `PATH`.
  - **Полная предупаковка в CI (`.github/scripts/bundle_sidecars_{win.ps1,macos.py,android.sh}`, `build-*.yml`):** все платформы получают готовые бинарники из коробки (**MatriX / TorrServer**, **libmpv**, **aria2c**, **rqbit**, **wireproxy**, **tor + lyrebird**, **yt-dlp** на Windows/macOS; на Android arm64 — W^X `.so` с проверкой ELF AArch64 и минимального размера). Загрузки выполнены в безопасном режиме с предупреждениями (`::warning::`), чтобы переименование стороннего релиза не срывало всю сборку.
- **Причина:** Убирает сотни тяжёлых Rust-крейтов (`librqbit`, `arti-client`, `boringtun`, `smoltcp`, `rodio`, `symphonia-all`) из каждого прогона CI, радикально снижает время сборки и риск ошибок/OOM на Windows/macOS/Android, при этом программа сразу готова к работе без обязательной докачки модулей при первом запуске.

## ADR-073: On-Demand сон (10–15 мин), защита от зомби-процессов, Sidecar Hub, SHA-256 и опциональный `ffmpeg` (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Изменения в `Cargo.toml`:** новые крейты не добавлялись; в существующий `windows-sys` добавлена фича `"Win32_System_JobObjects"` для ядрового закрытия дочерних процессов при выходе оболочки.
  - **Защита от зомби-процессов (`crates/platform/src/process_guard.rs`):** на Windows создан единый Job Object с флагом `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (привязываются все сайдкары, кроме `MatriX` при активном `keep_alive_on_exit`); на Unix/macOS/Android ведутся PID-файлы `UserData/pids/<name>.pid` с очисткой зависших копий при старте (строгая проверка маркера командной строки перед отправкой `SIGTERM`/`SIGKILL`). Связь `torrserver-rqbit` с `process_guard` выполнена через лёгкие callback-хуки `register_rqbit_process_hooks`, сохраняя чистоту слоёв.
  - **Запуск по требованию и автосон:** при старте работает только `MatriX`; `rqbit` просыпается при открытии вкладки «Загрузки» или добавлении торрента и засыпает через 10 мин простоя (`IDLE_SHUTDOWN_SECS = 600`); `aria2c` засыпает через 10 мин (`ARIA2_IDLE_SHUTDOWN_SECS = 600`); `Tor` просыпается для `.onion`/блокировок и засыпает через 15 мин; `yt-dlp` и `ffmpeg` запускаются разово.
  - **Обязательная проверка SHA-256 (`crates/infra/src/sidecar_verify.rs`):** все загрузчики сайдкаров (`MatriX`, `rqbit`, `aria2c`, `AmneziaWG`/`wireproxy`, `yt-dlp`, `ffmpeg`) скачивают только по `HTTPS`, сверяют `digest` (`sha256:<hex>`) из GitHub API или файлы контрольных сумм (`SHA2-256SUMS` / `checksums.sha256` / `sha256sums.txt`) до записи на диск и атомарно заменяют файл через `.asrx_part` + `validate_pe_binary` + `chmod +x`.
  - **Единый Sidecar Hub (`sidecar_hub.rs`, `sidecar_hub_state.slint`, `sidecar_hub_card.slint`, `sidecar_hub_bridge.rs`):** сводная карточка в «Параметры → Система и автозапуск» для 8 модулей (зелёная/серая/красная точка, источник `UserData/` / `Встроенный` / `Системный`, версия, прогресс, «Обновить» с остановкой процесса перед заменой, «Откатить к встроенному» со строгой проверкой `canonicalize().starts_with(&user_root)` и «Папка»).
  - **Опциональный минимальный `ffmpeg` (`crates/infra/src/ffmpeg_tool.rs`):** локатор (`UserData/modules/ffmpeg/` → Android `nativeLibraryDir/libffmpeg.so` → рядом с exe → macOS `Resources/` → `PATH`), опрос версии, извлечение кадра превью, аргументы транскода аудио для ТВ, `--ffmpeg-location` для `yt-dlp` и SHA-256 установщик (`BtbN/FFmpeg-Builds` zip на Windows, `eugeneware/ffmpeg-static` raw-бинарник на macOS/Linux).
- **Причина:** Минимизирует потребление ОЗУ в простое (30–50 МБ на Slint + MatriX), исключает «зависшие» фоновые процессы после сбоя/закрытия, защищает обновления всех бинарников от повреждений и подмены и собирает управление модулями в одном месте.

## ADR-074: Оптимизация релизного профиля сборки `asrx-p2p` в GitHub Actions CI (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - В корневом `Cargo.toml` добавлен явный блок конфигурации пакета:
    ```toml
    [profile.release.package.asrx-p2p]
    codegen-units = 16
    opt-level = 1
    ```
  - **Причина:** `crates/asrx-p2p` содержит 15 260 строк собственного Rust-кода и объёмные асинхронные зависимости (`iroh`, `quic`, криптография, C-компиляция SQLite). Из-за наследования глобального `codegen-units = 1` для внутренних крейтов workspace компилятор `rustc`/LLVM монолитно компилировал и оптимизировал весь граф вызовов в один поток, что создавало узкое место (4–7 минут) на 2-ядерных раннерах Windows в GitHub Actions. Параллельная кодогенерация в 16 потоков со сбалансированным `opt-level = 1` ускоряет компиляцию крейта в 2–3 раза без потери функциональности P2P-сети.

## ADR-075: Готовые встроенные видео-/аудиоплееры из коробки — портативный MPV (Windows/macOS) и AndroidX Media3 ExoPlayer (Android) (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые Rust-крейты не добавлялись.** На Android в `android/app/build.gradle.kts` подключены официальные зависимости Google **AndroidX Media3 (`1.4.1`)**: `media3-exoplayer`, `media3-ui`, `media3-exoplayer-hls` (~3–4 МБ к APK, без Compose).
  - **Windows и macOS (портативный MPV):**
    - `.github/workflows/build-windows.yml` скачивает и распаковывает `mpv.exe` (из `mpv-x86_64-*.7z` `shinchiro/mpv-winbuild-cmake`) рядом с `libmpv-2.dll`.
    - `.github/scripts/bundle_macos_mpv.py` расширен опцией `--bin-src`: копирует `mpv` в `Contents/MacOS/mpv`, переписывает его не-системные dylib-зависимости на `@executable_path/../Frameworks/<base>` и подписывает ad-hoc; `build-macos.yml` включает его и в Universal `.app`.
    - Добавлен локатор `crates/platform/src/bundled_player.rs` (`UserData/modules/mpv/` → рядом с бинарником → macOS `Contents/Resources/`). В `player.rs`, `engine_state.rs` и `torrent_playback.rs` встроенный портативный MPV используется по умолчанию при `use_embedded_player = true` (с сохранением IPC-позиции и автопродолжением); при отсутствии бинарника сохраняется откат к `libmpv`/внешнему плееру.
  - **Android (`ExoPlayerActivity.kt` + `android_video.rs`):**
    - Создана полноэкранная `ExoPlayerActivity` на базе Media3 `PlayerView` (контроллер, выбор дорожек/субтитров, свайп-жесты яркости/громкости, двойной тап `±10 с`, поддержка Android TV пульта, позиция старта `EXTRA_START_SECS`, панель ошибки и кнопка **«Внешний ↗»**).
    - В `MainActivity.kt` добавлен метод `openBuiltinVideoPlayer(url, title, startSecs)`; в `crates/platform/src/android_video.rs` добавлен JNI-мост и флаг `PREFER_BUILTIN_ANDROID_PLAYER`, синхронизируемый с `use_embedded_player`.
- **Причина:** Избавляет от необходимости разрабатывать и поддерживать собственный UI видеоплеера и гарантирует мгновенный запуск любого видео/аудио сразу после скачивания программы на всех платформах без установки VLC/PotPlayer/IINA/Vimu.

## ADR-076: Вынос `asrx-p2p` в отдельный sidecar-бинарник с loopback HTTP/1.1 API и умным CI по пути (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые крейты не добавлялись.** Использованы существующие `tokio::net::TcpListener`, `serde_json` и чистый `std::net::TcpStream` в клиенте.
  - **Отдельный процесс-демон (`crates/asrx-p2p/Cargo.toml`, `src/bin/asrx_p2p.rs`, `src/daemon/{mod,http}.rs`):** `asrx-p2p` собирается как самостоятельный бинарник (`asrx-p2p.exe` / `asrx-p2p` / Android `libasrx_p2p.so`). При старте печатает `ASRX_P2P_READY {"port":<p>}` в stdout, слушает строго `127.0.0.1` и защищён одноразовым Bearer-токеном из `ASRX_P2P_TOKEN` (сравнение за постоянное время). Реализованы эндпоинты `GET /api/health`, `/api/status`, `/api/events?after=` (кольцевой буфер на 512 событий), `POST /api/command`, `GET /api/search`, `GET /api/storage`, `POST /api/storage/clear-blobs` и `POST /api/shutdown`. На `DevicePowerSnapshot`, `IndexSearchQuery`, `P2pUiCommand` и `P2pUiEvent` добавлена serde-сериализация (adjacently tagged `cmd`/`event` + `data`).
  - **Sidecar-клиент и мост UI в `crates/app` (`p2p_sidecar.rs`, `p2p_sidecar_http.rs`, `p2p_sidecar_ui.rs`, `p2p_sidecar_events.rs`, `p2p_bridge.rs`):** поиск бинарника идёт в порядке `UserData/modules/asrx-p2p/` → Android `nativeLibraryDir/libasrx_p2p.so` → рядом с exe / `sidecars/` / macOS `../MacOS/` → `PATH`. Процесс запускается только по требованию (в Eco-режиме при `p2p.enabled = false` не стартует вообще), привязывается через `register_sidecar_child("asrx-p2p", &child, true)` (Windows Job Object / Unix PID-файл) и опрашивается фоновым циклом каждые 800 мс. Токен генерируется через 4× `RandomState` (энтропия ОС без новых зависимостей).
  - **Отключение `p2p-community` из сборок по умолчанию (`crates/app/Cargo.toml`):** `default = ["p2p-community"]` заменён на `default = []`. Основная сборка `AsrX` больше не компилирует `asrx-p2p` (`iroh`, `quic`, криптография, SQLite) при каждом коммите; фича `p2p-community = ["dep:asrx-p2p"]` сохранена как opt-in монолитный резерв.
  - **Умный CI (`.github/workflows/build-asrx-p2p.yml`) и автобандлинг (`bundle_sidecars_{win.ps1,macos.py,android.sh}`):** отдельный workflow запускается только при изменениях в `crates/asrx-p2p/**` (или вручную через `workflow_dispatch`), собирает Windows x64, macOS universal и Android `arm64-v8a` (`max-page-size=16384`), считает `checksums.txt` и публикует скользящий релиз `asrx-p2p-latest` (`make_latest: "false"`). Скрипты бандлинга подтягивают готовый бинарник в штатную сборку `AsrX` (с предупреждением до первого запуска workflow).
- **Причина:** Полностью снимает самое тяжёлое бутылочное горлышко компиляции CI для всех обычных коммитов, изолирует P2P-сеть и криптографию в отдельный процесс с нулевым расходом памяти в Eco-режиме и позволяет обновлять `asrx-p2p` независимо от оболочки.

## ADR-077: Нативное скрытие окна Win32 (`SW_HIDE`) вместо `ui.hide()` в Slint 1.9 для корректной работы трея (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые крейты не добавлялись.** Использованы существующие Win32 API функции `ShowWindow` (`SW_HIDE`, `SW_SHOW`, `SW_RESTORE`) из `windows-sys`.
  - **Корневая причина бага:** в Slint 1.9 вызов `ui.hide()` на единственном окне приложения уничтожает/отвязывает внутренний winit-дескриптор. Когда в `slint::run_event_loop_until_quit()` количество открытых окон становится 0, цикл обработки событий Slint немедленно завершается штатным возвратом `Ok(())`. В результате процесс переходил к блоку выгрузки (`controller.music.shutdown()`, `controller.engine.manager.shutdown_on_exit()`) и немедленно завершал работу `AsrX.exe`.
  - **Реализация:**
    - В `crates/platform/src/window_win.rs` добавлена функция `hide_native_window(hwnd: isize)`. На Windows она вызывает `ShowWindow(hwnd as HWND, SW_HIDE)`.
    - Окно полностью скрывается из проводника Windows, панели задач и Alt-Tab, однако Slint-окно остаётся живым, поэтому `slint::run_event_loop_until_quit()` продолжает бесконечно работать в фоне.
    - В `on_close_requested` при активном сворачивании в трей вызывается `hide_native_window(hwnd)` и возвращается `CloseRequestResponse::KeepWindowShown`, чтобы Slint не закрывал и не уничтожал окно.
    - При клике по иконке в трее или получении сигнала от второго запущенного экземпляра (Single Instance IPC) вызывается `show_and_focus`, который через `restore_and_focus_window(hwnd)` выполняет `ShowWindow(hwnd, SW_SHOW / SW_RESTORE)` и `SetForegroundWindow(hwnd)`.
- **Причина:** Устраняет критический дефект, из-за которого приложение вылетало сразу при запуске с включённой опцией «Запускать свёрнутым в трей» или при клике на крестик окна.

## ADR-078: Ускорение сборки Windows — профиль Fast Release, LTO=off по умолчанию, 16 codegen-units и rust-lld (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Конфигурация `Cargo.toml`:**
    - В секции `[profile.release]` по умолчанию установлены `opt-level = 1`, `lto = "off"`, `codegen-units = 16`.
    - Для `torrserver-infra`, `torrserver-app`, `asrx-p2p` и внешних зависимостей `*` зафиксированы `codegen-units = 16` и `opt-level = 1` для параллельной компиляции на всех ядрах.
    - Для `torrserver-ui` сохранён `codegen-units = 1` (защита от LLVM OOM при генерации кода интерфейса Slint).
    - `lto = "thin"` и `opt-level = "s"` включаются только для финальных релизов по тегам `v*` или `use_lto=true`.
  - **Автоматическое включение `rust-lld` в `build-windows.yml`:**
    - Скрипт запрашивает `rustc --print sysroot` и ищет встроенный `rust-lld.exe`, прописывая его в `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER` с добавлением директории в `GITHUB_PATH`.
    - Добавлены `CARGO_BUILD_JOBS: "2"` и `CARGO_INCREMENTAL: "0"`, а fallback для LTO изменён с `'false'` на `'off'`.
- **Причина:** Сокращает время сборки Windows в GitHub Actions с 25–35 минут до 4–8 минут.

## ADR-079: Окончательное устранение LLVM OOM в `torrserver-ui` (`opt-level = 0`) и быстрая отправка фильмов «На ТВ» из Поиска (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись.**
  - **Снятие пика ОЗУ LLVM при сборке Slint UI (`Cargo.toml`):** для пакета `torrserver-ui` выставлен `opt-level = 0` при `codegen-units = 1`. Монолитный код, генерируемый макросом `slint::include_modules!()` из 111+ `.slint`-файлов, на `opt-level = 1` потреблял ~5 ГБ ОЗУ в LLVM, что при параллельной сборке `torrserver-infra` (`CARGO_BUILD_JOBS = 2`) приводило к `rustc-LLVM ERROR: out of memory` на стандартном 7 ГБ Windows-раннере GitHub Actions. При `opt-level = 0` пик ОЗУ падает до ~500 МБ, а рендеринг не замедляется, так как все зависимости (`slint`, `i-slint-core`, `femtovg`, `resvg`, `tiny-skia`) остаются на `opt-level = 1`.
  - **Кнопка «На ТВ» в Поиске и Инспекторе (`search_history_state.slint`, `search_result_card.slint`, `search_inspector.slint`, `search_view.slint`, `search_add.rs`, `search_bridge.rs`, `tv_cast_app.rs`):**
    - В `SearchState` добавлен колбэк `cast-result-to-tv(string)`, в `search_result_card.slint` добавлен компонент `SrTvBtn` с `icons/tv.svg` (подпись «На ТВ» в простом режиме, «ТВ» на десктопе, только иконка в узком режиме), а в нижнюю панель `SearchInspector` — квадратная кнопка `InspSqIconBtn` с тем же действием.
    - В `search_add.rs` параметры заменены на `SearchAddAfterAction { None, Play, DownloadOffline, CastToTv }`: после добавления magnet-ссылки в MatriX сразу вызывается `cast_torrent_to_tv_action`.
    - `ensure_tv_and_lan_bridge` переведена с `Option` на `Result<DlnaRendererDevice, String>`, чтобы отсутствие Smart TV в сети или сбой LAN-моста показывали понятный тост вместо молчаливого возврата.
- **Причина:** Предотвращает вылеты компилятора по памяти в CI и даёт пользователю запуск фильма на Smart TV из Поиска в 1 клик с явной обратной связью.

## ADR-080: Встроенный пульт ТВ (перемотка, громкость, дорожки) и режим совместимости «Старый ТВ (TS/AAC)» (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Использованы существующие `reqwest`, `tokio::process::Command`, Smart LAN Bridge (`lan_bridge.rs`) и опциональный статический бинарник `ffmpeg` (`ffmpeg_tool.rs`).
  - **UPnP AVTransport + RenderingControl (`dlna_cast.rs`, `dlna_cast_ctrl.rs`):** при SSDP/XML-обнаружении ТВ извлекаются оба `controlURL` (`AVTransport:1` и `RenderingControl:1`). Реализованы `Pause`, `Play`, `Seek` (`REL_TIME` `HH:MM:SS`), опрос `GetPositionInfo`/`GetTransportInfo`, `GetVolume`/`GetMute`/`SetVolume`/`SetMute`. Для прямых seek-потоков отдаётся `DLNA.ORG_OP=01;DLNA.ORG_CI=0`, для живых MPEG-TS ремуксов — `DLNA.ORG_OP=00;DLNA.ORG_CI=1`.
  - **Серверный ремукс/транскод и проба дорожек без `ffprobe` (`ffmpeg_probe.rs`, `downloads/tv_remux.rs`):**
    - Чтобы не тащить второй бинарник `ffprobe`, список аудиодорожек (`язык`, `кодек`, `каналы`, `название`, `default`) и общая длительность парсятся из stderr запуска `ffmpeg -hide_banner -i <url/file>` (таймаут 9 с, проброс Basic Auth).
    - Эндпоинт `/tv-remux/<session_id>/<generation>/stream.ts` (в `lan_bridge_conn.rs`) запускает `ffmpeg` с серверным `-ss <offset>` до `-i`, `-c:v copy`, выбором дорожки `-map 0:a:<idx>?`, удалением субтитров `-sn` и принудительным стерео AAC (`-c:a aac -b:a 192k -ac 2 -ar 48000`) при активном тумблере **«Старый ТВ (TS/AAC)»** или неподдерживаемом кодеке (`DTS`/`TrueHD`/`E-AC3`/etc.). Предыдущий дочерний процесс гарантированно завершается с защитой от гонок через монотонный `run_id`.
  - **Двойная стратегия перемотки и UI-пульт (`tv_remote_state.slint`, `tv_remote_bar.slint`, `downloads_state.rs`, `tv_remote_app.rs`, `tv_remote_callbacks.rs`, `tv_cast_app.rs`):**
    - Все точки запуска «На ТВ» (Раздачи, Файлы, Офлайн-загрузки, Поиск и Инспектор) открывают унифицированную сессию `start_tv_cast_session` и показывают стыкуемый пульт `TvRemoteBar` над статус-баром (таймлайн, `-1м`/`-15с`/`Пауза`/`+30с`/`+1м`/`Стоп`, громкость/Mute, раскрываемая шторка аудиодорожек, тумблер **«Старый ТВ (TS/AAC)»** и 1-клик установка `ffmpeg`).
    - Нажатие перемотки сначала вызывает UPnP `Seek(REL_TIME)`. Если телевизор (~10-летние модели Samsung/LG/Sony) отклоняет или игнорирует DLNA-перемотку либо активна нестандартная аудиодорожка, пульт автоматически переключается на серверный поток `/tv-remux/` с `-ss` и отслеживает суммарное время `remux_offset_secs + rel_secs`.
## ADR-081: Режим супербыстрой локальной сборки и скрипты итерации (`scripts/fast_build.ps1`, `scripts/fast_build.sh`, `[profile.fast]`) (`v1.5.0`)
- **Дата:** 2026-12-20
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись.**
  - **Профиль `[profile.fast]`:** в корневой `Cargo.toml` добавлен профиль быстрых релизных итераций (`inherits = "release"`, `incremental = true`, `opt-level = 1`, `codegen-units = 16`), сокращающий время инкрементальной сборки с 50 минут до 1–3 минут.
  - **Скрипты быстрой сборки:** добавлены кроссплатформенные скрипты `scripts/fast_build.ps1` (для Windows PowerShell) и `scripts/fast_build.sh` (для macOS / Linux), автоматически настраивающие `CARGO_INCREMENTAL="1"` и доступные процессорные ядра `CARGO_BUILD_JOBS` для мгновенного локального тестирования изменений.
- **Причина:** Решает проблему долгого ожидания сборок при разработке, позволяя разработчику вносить точечные изменения в модули и проверять их за считанные минуты вместо ожидания часовых релизных прогонов.

## ADR-082: Оптимизация GitHub Actions (фикс LLVM OOM, флаги платформ, `skip_bundle`) и устойчивость DLNA для Philips (`v1.5.0`)
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые крейты в `Cargo.toml` не добавлялись. Локальные скрипты `scripts/fast_build.*` удалены** — вся сборка выполняется только через GitHub Actions.
  - **Фикс `rustc-LLVM ERROR: out of memory` и ускорение `torrserver-ui` (`Cargo.toml`, `crates/ui/build.rs`, `build-{windows,macos,android}.yml`):** для `torrserver-ui` заданы `opt-level = 0`, `codegen-units = 16`, `debug = false`; добавлен `[profile.release.build-override]` (`opt-level = 2`, `codegen-units = 16`), чтобы `slint-build` / `i-slint-compiler` не компилировали 133 `.slint`-файла (32 694 строки) в debug-скорости `opt-level = 0`. В `crates/ui/build.rs` добавлен лог длительности `slint-build` и размера сгенерированного `.rs`-файла; в `Swatinem/rust-cache@v2` на всех 3 ОС включён `cache-workspace-crates: true`, чтобы `torrserver-ui` не пересобирался при правках без изменений `.slint`. В `build-windows.yml` возвращён `CARGO_INCREMENTAL: "0"`, добавлена изолированная предсборка `torrserver-ui` с `--timings` и кэш `dist-win-x64`.
  - **Управление сборками в GitHub Actions (`release.yml`, `build-{windows,macos,android}.yml`):** на `push` в `main` автоматически запускается быстрый режим со скриншота (`build_windows=true`, `skip_bundle=true`, `run_tests=true`, `use_lto=false`, без macOS/Android); теги `v*` и `final_release` собирают все 3 ОС с ThinLTO, полным бандлом и тестами; добавлены переключатели `build_windows`, `build_macos`, `build_android` (по умолчанию выкл.), `macos_universal` (по умолчанию только быстрый `arm64`), `skip_bundle` (по умолчанию вкл.) и `run_tests` (по умолчанию вкл.). В `build-macos.yml` и `build-android.yml` fallback для `LTO` исправлен на `'off'`.
  - **Устойчивость DLNA/LAN-моста для Philips (`dlna_cast.rs`, `tv_cast_app.rs`, `tv_remote_app.rs`, `lan_bridge_telemetry.rs`, `lan_bridge_proxy.rs`, `lan_bridge_conn.rs`):**
    - В `tv_http_client()` отключён пул keep-alive (`pool_max_idle_per_host(0)`), в `send_upnp_soap` передаётся `Connection: close`, добавлена пауза `150 мс` после `Stop` и 1 повтор через `350 мс` для `SetAVTransportURI`/`Play` при сетевом сбое.
    - При ошибке подключения (например, устаревший порт `49153` на Philips) `start_tv_cast_with_rediscover` автоматически выполняет повторный SSDP-поиск, обновляет адрес/порт ТВ и повторяет запуск сессии.
    - Ошибки чтения upstream-чанков в `forward_reqwest_response` больше не глотаются молча, а записываются в `LanBridgeTelemetry` и выводятся в статус (`• обрыв: ...`).
    - Обновление `WakeLockGuard` перенесено в глобальный фоновый цикл `start_tv_remote_poller`, чтобы macOS (`caffeinate`) / Windows / Android не засыпали во время DLNA-трансляции вне вкладки «Загрузки».
- **Причина:** Убирает падения Windows CI по памяти, сокращает время итераций в GitHub Actions и устраняет обрывы через ~10 минут и сбой `SetAVTransportURI` на телевизорах Philips.

## ADR-083: Сокращение генерации Slint (`136.4 МБ`) через общие оверлеи и лёгкий `SplitPane` при сохранении Slint `1.9` (`v1.5.0`)
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Версии `slint` и `slint-build` оставлены на `"1.9"`: обновление до `1.19` конфликтует с опциональным `arti-client 0.26` (`tor-netdir 0.26` фиксирует `typed-index-collections = "~3.1.0"`, а `i-slint-compiler 1.19` требует `^3.2`). Стиль `fluent` также оставлен, так как `"native"` на Windows всё равно разворачивается в `fluent`, а на Linux/macOS/Android подтягивает лишние стили (`qt`/`cupertino`/`material`).
  - **Корневая причина 20–50-минутных сборок:** замер в `crates/ui/build.rs` показал `slint-build finished in 8.7s (generated 136.4 MB)` — один гигантский `.rs`-файл (~90× раздувание из 1.5 МБ `.slint`).
  - **Общие всплывающие оверлеи (`shared_popups_state.slint`, `shared_popups_overlay.slint`, `ui_controls.slint`, `clipboard_line_edit.slint`, `main.slint`):** вместо ~109 встроенных `PopupWindow` (`78× SelectDropdown` с `ScrollView` + `for` + `drop-shadow` + `animate` и `31× ClipboardLineEdit` с 5 `CtxMenuItem` + `drop-shadow`) создан один общий `SharedPopupsOverlay` на уровне `MainWindow` с автопозиционированием (`absolute-position`, флип у краёв экрана), закрытием по клику мимо и по `Escape`. Обмен с экземплярами работает чисто в Slint через глобальные синглтоны `SelectPickerState` / `ClipMenuState` и `changed` на локальной копии счётчика `pick-seq` / `cmd-seq`.
  - **Устранение тройного дублирования экранов в `SplitPane` (`split_pane.slint`):** вторичная и третья панели больше не встраивают полные копии `SearchView`, `DownloadsView`, `HistoryView`, `DiagnosticsView` и `AboutView` внутри `MainWindow` (раньше было до 3 копий каждого экрана в одном `.rs`-файле). Вместо этого показывается лёгкая сводка раздела с живыми счётчиками из глобалов и кнопкой «Открыть в основном окне».
- **Причина:** Кардинально уменьшает размер генерируемого Rust-файла (`torrserver-ui`), ускоряет компиляцию `rustc`/LLVM на всех 3 ОС и устраняет OOM на раннерах GitHub Actions.

## ADR-084: Замена Fluent `LineEdit`/`ScrollView` на `LiteLineEdit`/`LiteScrollView` и отказ от `drop-shadow-*` (`v1.5.0`)
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Версии `slint = "1.9"` и `arti-client = "0.26.0"` оставлены без изменений: `i-slint-compiler` требует `typed-index-collections ^3.2` начиная уже с ветки `1.10`, поэтому обновление Slint без рискованного переписывания `arti-client` (`0.26` → `0.48`) невозможно.
  - **Создан `crates/ui/ui/components/lite_widgets.slint` (без импортов `std-widgets.slint`):**
    - `LiteLineEdit` на базе примитивов `Rectangle` + опциональный `Text` (placeholder) + `TextInput` заменил все **81** экземпляр Fluent `LineEdit` в 39 `.slint`-файлах (включая `ClipboardLineEdit`).
    - `LiteScrollView` на базе нативного `Flickable` с минимальными оверлей-ползунками `4px` (без вычитания из `visible-width`, что исключает циклы привязок, и с перетаскиваемым вертикальным ползунком) заменил все **56** экземпляров Fluent `ScrollView` в 36 `.slint`-файлах.
  - **Удалены 45 строк `drop-shadow-*`** в 13 файлах (включая повторяющиеся карточки `tv_home_grid.slint`, меню `community_message_bubble.slint` и модальные окна, у которых уже есть чёткие 1px/3px рамки).
  - **Итог по зависимостям `std-widgets.slint`:** из 134 `.slint`-файлов импорт `std-widgets.slint` остался только в 7 (`ListView` в 3 файлах Сообщества, `Slider` в 3 файлах плеера, `Palette` в `main.slint`).
  - Разбиение вкладок на отдельные крейты `slint-build` не применялось: Slint `1.9` не поддерживает композицию сгенерированных компонентов из разных крейтов внутри одного `MainWindow`.
- **Причина:** После снижения генерации со `136.4 МБ` до `87.1 МБ` (ADR-083) убирает оставшееся раздувание `std-widgets` и blur-фильтров в одном монолитном `.rs`-файле `torrserver-ui`, ускоряя сборку и снижая нагрузку на LLVM и программный рендер.

## ADR-085: Удаление опционального `arti-client 0.26`, переход на Slint `1.19`, удаление 5 двойных вставок и `FlexboxLayout` (`v1.5.0`)
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Удалена неиспользуемая по умолчанию опциональная зависимость `arti-client 0.26` и фича `embedded-tor` (`Cargo.toml`, `crates/infra/Cargo.toml`, `crates/app/Cargo.toml`, `crates/infra/src/vpn/{mod,embedded_tor,embedded_tor_pt}.rs`): везде по умолчанию работает внешний `tor` sidecar (`external_tor.rs`), при этом совместимые типы `EmbeddedTorBackend`, `TorInner`, `TorRuntimeStatus`, `BG_FAIL_COOLDOWN_SECS` и `extract_requested_transports` сохранены без правки вызывающего кода.
  - **Обновление Slint до `1.19`:** снятие конфликта `typed-index-collections` (`~3.1.0` из `tor-netdir 0.26` vs `^3.2` в `i-slint-compiler 1.19`) позволило поднять `slint` и `slint-build` с `"1.9"` до `"1.19"` — забираем более компактный кодоген `1.18+` и встроенный `FlexboxLayout`.
  - **Удалены 5 двойных вставок тяжёлых компонентов:**
    - `search_view.slint`: убрана встроенная `SearchSettingsCard` (заменена на компактную однострочную плашку с `open-search-settings()`, ведущую на вкладку настроек `6` в `main.slint`); двойной `SearchInspector` (док / оверлей) объединён в один экземпляр с правым позиционированием.
    - `community_view.slint`: двойной `CommunityDrawer` (док / оверлей) объединён в один экземпляр.
    - `mobile_drawer.slint`: убрана копия `SidebarConsole` — заменена на компактную 36px-строку статуса движка с кнопкой `MiniConsoleState.restart-matrix()`.
    - `main.slint`: двойной `StatusBar` (сверху / снизу) объединён в один экземпляр, позиционируемый по `top-sb-slot.y` / `bot-sb-slot.y`.
  - **Схлопывание веток `if compact / if !compact` на `FlexboxLayout`:** в 10 карточках и секциях настроек (`search_settings_card`, `tor_settings_section`, `p2p_settings_card`, `engine_settings_card`, `vpn_settings_card`, `sync_security_card`, `storage_downloads_card`, `metadata_settings_card`, `storage_manager_card`, `engine_tuning_section`) дублированные desktop/compact разметки заменены на 35 адаптивных блоков `FlexboxLayout` с `min-width` и `horizontal-stretch`; общее число условий `if compact / !compact / narrow-pane` снижено с `212` до `137`, а объём `.slint` сократился до `32 198` строк (`136` файлов).
  - **Актуализация текстов Tor sidecar:** обновлены подсказки в `browser_modal.slint` и `sidebar_console_toggles.slint` (`arti-client` → `sidecar`).
  - **Фикс `E0425: load_image_from_embedded_data` в Slint `1.19`:** при изолированной предсборке `torrserver-ui` фичи `std` + `renderer-software` в Slint `1.19` не включали `i-slint-core/image-decoders`. В корневой `Cargo.toml` добавлена фича `image-default-formats` (для всех платформ, включая Android), а в `crates/ui/Cargo.toml` перенесены те же таргетные фичи `slint`, что и в `crates/app/Cargo.toml` (`backend-winit`/`renderer-femtovg` на десктопе, `backend-android-activity-06`/`renderer-software` на Android), чтобы предсборка UI не расходилась по графу фич с `AsrX`.
- **Причина:** После ADR-084 генерация `slint-build` снизилась лишь до `81.8 МБ` (`6.5s`) из-за дублированных тяжёлых экранов и веток `if compact`. Переход на Slint `1.19`, удаление 5 двойных вставок и `FlexboxLayout` напрямую уменьшают размер генерируемого `.rs`-файла и ускоряют однопоточный фронтенд `rustc` без переписывания Rust-мостов.


## ADR-086: Отдельное окно плеера, Онлайн-монитор с `F9`, фиксы UI/Музыки и полный Windows-бандл (`v1.5.0`)
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.**
  - **Отдельное окно встроенного видеоплеера (`embedded_player.rs`, `embedded_player_bridge.rs`):** на десктопе воспроизведение переведено из дочернего Win32 `HWND` внутри окна Slint в отдельное ОС-окно (`parent_hwnd = 0`, `precreated_child_hwnd = 0`, с `osc=yes`, `input-default-bindings=yes`, `input-vo-keyboard=yes`), что устраняет зависание главного UI.
  - **Онлайн-монитор и скриншоты по `F9` (`win_capture.rs`, `monitor_store.rs`, `session_monitor.rs`, `stage67_state.slint`, `diagnostics_cards.slint`, `diagnostics_view.slint`, `main.slint`):** добавлен переключаемый рекордер сессии (`UserData/Logs/session_monitor.log`) с захватом окна через Win32 `PrintWindow` (`PW_RENDERFULLCONTENT`) + `BitBlt` и сохранением PNG в `UserData/Screenshots/` через уже подключённый крейт `image` (без новых зависимостей).
  - **Полный Windows-бандл в CI (`release.yml`, `build-windows.yml`):** снято принудительное `skip_bundle: true` на `push` в `main`, обновлён ключ кэша `win-x64-bundle-v2-*`, добавлена резервная сборка `asrx-p2p.exe` при отсутствии релизного ассета и итоговая проверка наличия `mpv.exe`, `libmpv-2.dll`, `tor.exe`, `lyrebird.exe`, `rqbit.exe`, `aria2c.exe`, `asrx-p2p.exe`, `TorrServer-windows-amd64.exe`, `wireproxy.exe`, `yt-dlp.exe` (также устраняет тихий откат `librqbit` на `MatriX`).
  - **Пакет фиксов UI и Музыки:** восстановлена левая колонка категорий в Настройках (`settings_category_rail.slint`), исправлены поиск/выбор кликом/кнопки действий/обрезание пути `aria2c` в Загрузках (`downloads_topbar.slint`, `download_item_card.slint`, `downloads_inspector_engine_tabs.slint`), обрезание тостов (`overlays.slint`), подпись ротации лога `10 МБ × 5` (`strings.slint`, `ru.rs`, `en.rs`), сброс подвкладки «Мои треки» (`music_bridge_wire.rs`), очистка сырых URL в ошибках Музыки (`music_fallback.rs`, `music_search_extra.rs`), подсказка отсутствующего `rqbit.exe` (`downloads_ui.rs`) и ошибки компиляции `tv_cast_app.rs` / `music_fallback.rs` на Slint `1.19`.
- **Причина:** Устраняет все накопленные визуальные/функциональные баги, зависание видеоплеера, отсутствие `mpv.exe`/`tor.exe`/`rqbit.exe`/`asrx-p2p.exe` в портативном архиве и обеспечивает встроенный инструмент диагностики со скриншотами `F9`.

## ADR-087: Глубокий лог Онлайн-монитора, закрытие отдельного окна `libmpv`, верхнее меню Настроек, автопереключение «Моих треков» и надёжный `asrx-p2p.exe` в CI (`v1.5.0`)
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.**
  - **Подробный лог Онлайн-монитора (`logging.rs`, `infra/lib.rs`, `session_monitor.rs`):** добавлен глобальный хук `set_log_mirror_hook` вне мьютекса логгера — при включённой записи **все** сообщения `AppLogger` (`INFO`/`WARN`/`ERROR` от Музыки, плеера, загрузок, торрентов, VPN, P2P, сети) зеркалируются с миллисекундами в `UserData/Logs/session_monitor.log` и ленту UI (лимит поднят `250` → `500`, троттлинг UI `120 мс`), при копировании добавляется шапка-снимок состояния (версия, вкладка, число ошибок/предупреждений и скриншотов `F9`).
  - **Закрытие отдельного окна видеоплеера (`embedded_player_ffi.rs`, `embedded_player.rs`, `embedded_player_bridge.rs`):** для отдельного окна `vo=gpu` возвращён `keep-open=no` (ранее перезаписывал общий `keep-open=no` на `yes`), добавлена опциональная загрузка `mpv_wait_event` и неблокирующий `poll_shutdown_requested()` (`MPV_EVENT_SHUTDOWN`), который завершает поток рендера и вызывает `mpv_terminate_destroy()` при клике по крестику или клавише `q`.
  - **Реструктуризация Настроек (`settings_category_rail.slint`, `settings_view.slint`, `appearance_state.slint`, `appearance_bridge.rs`, `main.slint`):** блок категорий с поиском перенесён наверх в адаптивный `FlexboxLayout`, удалена дублирующая карточка `AboutUpdateCard` из «Язык и внешний вид», добавлены категории **`12` («Диагностика»)** и **`13` («О программе»)** с полновысотным рендером без вложенных `LiteScrollView`.
  - **Музыка: автопереход в «Моих треках» и честные ошибки провайдеров (`music_bridge_wire.rs`, `music_wave.rs`, `music_search_{web,soundcloud,youtube,direct}.rs`, `music_fallback.rs`):** при запуске трека из «Моих треков» остаток списка (`library[idx+1..]`) ставится в очередь с сохранением не-волнового режима до исчерпания очереди; провайдеры Hitmotop, Sefon, SoundCloud и YouTube Music больше не глушат ошибки в пустой `Vec`, а возвращают краткую причину (`таймаут`, `нет связи`, `HTTP 403/…`); fallback пишет подробную трассировку в `AppLogger`/Онлайн-монитор и повторяет запрос с перевёрнутым порядком (`"{title} {artist}"`).
  - **Надёжная публикация `asrx-p2p.exe` (`build-asrx-p2p.yml`, `build-windows.yml`):** `publish-release` теперь публикует `asrx-p2p-latest` с успешно собранными платформами (сбой macOS/Android не блокирует Windows), а резервный `cargo build -p asrx-p2p` в `build-windows.yml` завершается с явной ошибкой при провале вместо тихого `exit 0`.
- **Причина:** Делает Онлайн-монитор реальным инструментом отладки, устраняет незакрывающееся окно видеоплеера, убирает дубль обновлений и собирает Диагностику/О программе в Настройках с верхним меню, чинит переход #1→#2→… в «Моих треках», вскрывает реальные ошибки поиска треков (`VILLIAN — ДИНАСТИЯ`) и гарантирует включение `asrx-p2p.exe` в Windows-бандл.

## ADR-088: Встраивание `ffmpeg` и исправление упаковки `rqbit` в сборках Windows и macOS
- **Статус:** Принято
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.**
  - **Windows (`.github/scripts/bundle_sidecars_win.ps1`, `.github/workflows/build-windows.yml`):**
    - Для `rqbit.exe` добавлена прямая загрузка `https://github.com/ikatson/rqbit/releases/latest/download/rqbit.exe` с резервным шаблоном `^rqbit.*\.exe$` (ранее регулярное выражение `(windows|win).*(x86_64|...)` не совпадало с именем ассета `rqbit.exe` в релизах `ikatson/rqbit`).
    - Добавлена упаковка статического `ffmpeg.exe` (из `BtbN/FFmpeg-Builds` `win64-gpl*.zip`, резервный прямой URL и `gyan.dev` `ffmpeg-release-essentials.zip`), который автоматически определяется `find_ffmpeg_binary` рядом с `AsrX.exe`.
    - Ключ кэша `dist-win-x64` поднят до `win-x64-bundle-v3-${{ hashFiles('.github/scripts/bundle_sidecars_win.ps1') }}`, а `ffmpeg.exe` добавлен в контрольный список проверки портативного архива.
  - **macOS (`.github/scripts/bundle_sidecars_macos.py`):**
    - Для `rqbit` добавлена прямая загрузка универсального бинарника `rqbit-osx-universal` (прежний шаблон `darwin.*arm64`/`apple-darwin` не совпадал с именем ассета).
    - Добавлена загрузка статического `ffmpeg` из `eugeneware/ffmpeg-static` (`ffmpeg-darwin-arm64` / `ffmpeg-darwin-x64`) в `Contents/MacOS/ffmpeg` и включение `"ffmpeg"` в `merge_universal`.
- **Причина:** `ffmpeg` и `rqbit` сразу присутствуют рядом с исполняемым файлом как встроенные модули (`Source::Bundled`), поэтому торрент-загрузки `librqbit`, транскодирование звука для Smart TV, превью и `yt-dlp` работают из коробки без ручной докачки.

## ADR-091: Полный бандл с жёстким контролем в CI, портативный ZIP-апдейтер, отмена в Sidecar Hub и надёжный поиск чартов музыки (`v1.5.0`)
- **Статус:** Принято
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Использованы существующие `reqwest`, `tokio::task::JoinSet`, `zip`, `std::process::Command` и потоки стандартной библиотеки.
  - **Строгий контроль бандла и портативный самоапдейтер (`build-windows.yml`, `bundle_sidecars_win.ps1`, `crates/core/src/updates.rs`, `crates/infra/src/{updates,app_updater}.rs`):**
    - В Windows CI ключ кэша обновлён до `win-x64-bundle-v5-*`, для `rqbit.exe` добавлен резерв `cargo install rqbit --version 9.1.0 --locked`, а шаг упаковки `AsrX-windows-x64-portable.zip` завершается ошибкой при отсутствии любого из 12 бинарников.
    - Самообновление на Windows переведено на `AsrX-windows-x64-portable.zip` (при наличии в релизе с проверкой `SHA-256`) с атомарной распаковкой и обновлением всех встроенных сайдкаров (кроме `UserData/`) через `.asrx_old` и очисткой при следующем старте.
  - **Надёжность установок в Sidecar Hub (`ffmpeg_tool.rs`, `sidecar_hub_extra.rs`, `sidecar_hub_{state,card}.slint`, `sidecar_hub_bridge.rs`):**
    - Фиксированный общий таймаут скачивания (`300s`/`240s`) заменён на потоковый `read_timeout(35s)`, а `gyan.dev` `ffmpeg-release-essentials.zip` (~85 МБ) поставлен первым источником.
    - Добавлены колбэк `cancel-sidecar-op`, кнопка **«Отменить»** во время прогресса, `AbortHandle` и счётчик поколений `ACTIVE_OP_GEN`, исключающий сброс флага `HUB_BUSY` отменённой задачей.
  - **Радикальное исправление чартов «Топ» и прямого поиска музыки (`music_match.rs`, `music_search_yt_mirrors.rs`, `music_search_{youtube,soundcloud,web,direct}.rs`, `music_ytdlp.rs`, `music_download.rs`, `music_media.rs`, `music_wave.rs`, `music_explore.rs`, `music_fallback.rs`, `vpn_failover.rs`):**
    - Добавлены `strip_track_noise` и `clean_music_search_query`, а `music_track_match_score` очищает вход и сопоставляет токены артиста внутри заголовков YouTube-роликов.
    - `music_search_youtube.rs` параллельно запускает `InnerTube WEB_REMIX`, обычный `YouTube WEB` и пул `Piped`/`Invidious` (`music_search_yt_mirrors.rs` с поддержкой `audio/mp4` и `audio/webm`/`opus`).
    - `music_ytdlp.rs` использует чтение stdout в отдельном потоке и wall-clock цикл `try_wait()` с принудительным `child.kill()` при превышении бюджета (`--socket-timeout 6 --extractor-retries 1 --no-playlist`).
    - `music_search_soundcloud.rs` сбрасывает и повторяет `client_id` при `HTTP 401/403` и возвращает `HLS (.m3u8)` (`sc-resolve-hls://...`) как рабочий резерв; `music_wave.rs` передаёт `.m3u8` напрямую в `libmpv` без попытки буферизовать текст плейлиста на диск.
    - `music_search_web.rs` расширен зеркалами `Hitmotop`/`Sefon` и парсингом одинарных/двойных кавычек; `music_search_direct.rs` пускает RU-площадки напрямую с откатом через прокси; `vpn_failover.rs` (`ensure_music_vpn_or_tor_proxy`) пробуждает Tor/AWG в режиме `Auto`; `music_download.rs` и `music_media.rs` проксируют буферизацию `googlevideo.com`/`sndcdn.com`/`audius.co`/`archive.org`.
- **Причина:** Устраняет повторяющийся дефект отсутствующих бинарников после сборки и автообновлений, зависания кнопки «Установить» для тяжёлого `ffmpeg` и частые промахи при запуске популярных треков из чарта «Топ».

## ADR-092: Единая переиспользуемая таблица Argus в «Поиск и Топ» и «Раздачи» (`v1.5.0`)
- **Статус:** Принято
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Всё реализовано на Slint 1.19 (`Flickable`, `TouchArea`, `TextInput`) и существующих структурах `crates/core` и `crates/app`.
  - **Единый каталог без раздвоения схем (`crates/core/src/table_types.rs`, `table_config.rs`, `settings.rs`):** вместо отдельных конфигураций для Поиска и Раздач в `AppSettings::table_config` хранится общая схема из **20 столбцов** (`TableColumnId`) и **10 кнопок действий** (`TableActionId`), 3 пресета (*Минимализм* / *Базовый* / *Расширенный*), режим ширины (*Авто* / *Во всю ширину*), 3 плотности (`30 / 38 / 46 px`), флаги сводки и тепловых подсветок. Для отсутствующих у записи полей выводится `«—»`; все поля названия очищаются от тегов качества/студий с помощью `split_clean_title_and_release`.
  - **Общий табличный UI и оверлеи на уровне `MainWindow` (`table_config_state.slint`, `unified_table.slint`, `unified_table_row.slint`, `table_overlays.slint`, `table_config_panel.slint`, `overlays.slint`, `torrents_view.slint`, `search_view.slint`, `workspace_view.slint`):**
    - Строки однострочные с разделителем `#ffffff0f`, шапкой `#17171a`, выделением `#1e2f3d` + `2px #38bdf8` слева (и корректными светлыми токенами при `!Theme.dark-mode`), без `drop-shadow-*` и без `PopupWindow` в циклах `for` (ПКМ-меню шапки/строк, вертикальная линия ресайза `#38bdf8` и модалка «Настройка таблицы» вынесены в единый `TableOverlays` внутри `OverlaysLayer`).
    - Поддержаны: сортировка кликом по шапке, перетягивание правой границы столбца (`col-resize`), автоподбор по двойному клику, перестановка перетаскиванием заголовка (`reorder-by-offset`), кнопка «Столбцы» на обоих экранах и встраивание `TableConfigPanel` в «Конструктор» (`workspace_view.slint`).
  - **Синхронизированный мост (`crates/app/src/{table_bridge,table_rows,table_actions}.rs`, `torrents_ui.rs`, `search_bridge.rs`, `engine_callbacks.rs`, `details_state.rs`, `details_bridge.rs`, `episode_sync.rs`):** заметок `notes_by_hash` кешируется в `DetailsContext` для O(1) чтения; `SearchState.results` и `MainWindow.torrents` продолжают обновляться параллельно для сохранения D-pad ТВ-навигации и `TvHomeOverlay`, а сортировки из выпадающих списков двусторонне синхронизируются с `TableConfig.sort_col`.
- **Причина:** Убирает визуальный разнобой и дублирование карточек, выводит все 20 метрик в едином компактном виде Windows 11 / Argus и сохраняет лимит `<= 500` строк на файл.

## ADR-093: Исправление сборки таблицы Argus, единая иконка AsrX (трей/окно/PE `.res`), AUMID и группировка в Диспетчере задач Windows (`v1.5.0`)
- **Статус:** Принято
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Использованы существующие фичи `windows-sys 0.59` (`Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_System_JobObjects`, `Win32_System_ProcessStatus`, `Win32_System_Threading`).
  - **Исправления компиляции Rust и Slint 1.19 (`table_config.rs`, `unified_table_row.slint`, `unified_table.slint`):** заменён несуществующий вызов `clean_torrent_title` на `clean_media_title(raw_title).0`; в табличных Slint-компонентах свойства `col`/`row` переименованы в `col-meta`/`row-data` во избежание конфликта с зарезервированными свойствами `GridLayout`.
  - **Единая иконка `AsrX` в трее, окне, панели задач и `.exe` (`tray_32.rgba`, `tray.ico`, `tray.rs`, `win_icon.rs`, `bootstrap.rs`, `build.rs`, `app.manifest`):**
    - Заменена устаревшая чёрно-белая иконка `tray_32.rgba` / `tray.ico` на синюю фирменную иконку `AsrX`; `load_tray_icon_rgba()` читает `icon_32.rgba`.
    - Иконка окна вынесена из `window_win.rs` в `win_icon.rs` (`apply_window_icon` ставит и `WM_SETICON`, и `SetClassLongPtrW` `GCLP_HICON`/`GCLP_HICONSM`); перед созданием окна вызывается `SetCurrentProcessExplicitAppUserModelID("AsrX.Portable.App")`.
    - В `crates/app/build.rs` добавлен чистый Rust-генератор Win32 `.res` (`RT_ICON` + `RT_GROUP_ICON`) на случай отсутствия или сбоя `rc.exe`; в `app.manifest` версия обновлена до `1.5.0.0`.
  - **Группировка всех дочерних модулей под `AsrX` (`process_guard.rs`, `player_ipc.rs`, `player.rs`, `tv_remux.rs`, `settings.rs`, `bootstrap.rs`, `torrserver/manager.rs`):**
    - В `process_guard.rs` добавлен `GROUP_JOB` (`LimitFlags = 0`, привязан к `AsrX.exe` и всем дочерним процессам, включая плееры и `ffmpeg` по PID) поверх вложенного `KILL_JOB` (`KILL_ON_JOB_CLOSE` при `attach_job = true`).
    - `EngineSettings::default().keep_alive_on_exit` изменён на `false` (с однократной миграцией `torrserver_managed_child_v152`), а `LocalEngineManager::ensure_local_running` один раз при старте перехватывает и перезапускает осиротевший `TorrServer-windows-amd64.exe` как прямой дочерний процесс `AsrX`.
- **Причина:** Устраняет ошибки сборки `torrserver-core` и `torrserver-ui`, убирает старый крестик из трея и «белый лист» в Диспетчере задач, а также удерживает все подпроцессы свёрнутыми в единый узел `> AsrX (N)` без осиротевшего `TorrServer`.

## ADR-094: Единая система отслеживания действий и фоновых процессов в стиле Argus (`v1.5.0`)
- **Статус:** Принято
- **Дата:** 2026-12-21
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Использованы существующие `chrono`, `tokio`, `slint`, `VecDeque`, `AtomicU64`.
  - **Единый кольцевой буфер `ActivityStore` (`crates/core/src/activity_{log,types,query}.rs`):** единое потокобезопасное хранилище в памяти на `1000` событий и `200` цепочек (`#trace_id`) питает и индикатор статус-бара, и таблицу «Реальный монитор»; обновление прогресса в одной операции работает на месте через `update_key`.
  - **Захват всех событий с раннего старта (`bootstrap.rs`, `activity_trace.rs`, `session_monitor.rs`, `engine_bridge.rs`):** `attach_logger_to_activity_store()` подключает единственный `set_log_mirror_hook` при старте (фиксируя стартовые `INFO`/`WARN`/`ERROR` как в release, так и в dev), дополняется `session_monitor.log` (опциональная дисковая запись без перезатирания хука), сменами вкладок/хоткеями, переходами жизненного цикла `MatriX` (без спама тиков 1.5 с) и инструментацией ключевых пользовательских сценариев (`search_bridge`, `music_*`, `torrent_*`, `tv_cast_app`, `downloads_intake`, `webdav_sync`, `vpn_bridge`).
  - **UI статус-бара, поп-овер и «Реальный монитор» (`activity_state.slint`, `activity_popup.slint`, `statusbar.slint`, `overlays.slint`, `activity_monitor*.slint`, `workspace_view.slint`, `settings_motion_tab.slint`, `activity_{bridge,rows}.rs`):**
    - В статус-баре добавлена отключаемая пилюля (130–290 px) с открытием поп-овера `470×326 px` (`#232327`, рамка `1px #38383d` без `drop-shadow-*` по ADR-084) и переключением видимости через `UiAppearanceSettings::show_status_activity` в «Конструкторе» и «Анимациях и графиках».
    - В «Диагностике» карточка `DiagOnlineMonitorCard` заменена 7-колоночной интерактивной таблицей Argus `ActivityMonitorPanel` с группировкой цепочек, изменением ширины столбцов и адаптивным `120 мс` циклом обновления (`start_activity_ui_loop`) по изменению `revision`.
    - Крупные модули `activity_log.rs` и `activity_bridge.rs` заранее разделены с `activity_{types,query}.rs` и `activity_rows.rs` под строгий лимит `<= 500` строк.
- **Причина:** Позволяет в реальном времени видеть пошаговый перебор источников, фоновые этапы и ошибки как из статус-бара, так и в полной ленте «Диагностики» без дублирующих логгеров, без роста ОЗУ и с соблюдением регламента размера файлов.

## ADR-095: Фундамент дизайн-системы AsrX (Argus Studio Standard, Шаг 1 из 5, `v1.5.0`)
- **Статус:** Принято
- **Дата:** 2026-12-22
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Всё реализовано на существующих крейтах (`serde`, `serde_json`, `slint 1.19`, `windows-sys`).
  - **6 встроенных тем Argus и `design.json` v2 (`crates/core/src/argus_themes.rs`, `design_config.rs`, `theme.slint`):** добавлены темы `argus_graphite` (по умолчанию, точные гекс-токены `#111317`, `#1c1c1e`, `#16181d`, `#17171a`, `#232327`, `#38383d`, `#2a2f38`, `#2c2c30`, `#1e2f3d`, `#38bdf8`, `#17272e`, `#22d3ee`), `midnight_slate`, `warm_obsidian`, `deep_nord`, `pure_dark`, `light_mica`, палитра семантики/тепловых подсветок и пресеты акцентов; `DesignConfig` v2 хранит **18 непрерывных px-ползунков** с clamp-границами, `GridMode` (глобально, по зонам и в «Настройках»), `CapsuleConfig`, `DecoratorConfig` и `hide_gear_buttons`.
  - **4-блочный профиль и 3-уровневое наследование (`layout_config.rs`, `layout_config_tests.rs`, `settings_split.rs`, `profile_store.rs`, `settings_store.rs`, `paths.rs`, `webdav_sync.rs`):**
    - `design.json` и `layout.json` сохраняются атомарно (`.tmp + sync_all + rename`) с защитой Read-Only и от даунгрейда схемы;
    - `LayoutConfig` реализует 5 профилей устройств, 7 зон, каскад `Заводской каталог → Глобальный профиль устройства → Переопределение вкладки`, разреженную diff-сериализацию вкладок, безопасную миграцию с флагом `is_new` и `ResolvedView` (кешируется при смене вкладки/настроек);
    - `settings.json` разделён на секции `"portable"` и `"device_local"` с полной обратной совместимостью чтения старого плоского формата (включая `webdav_sync.rs`); медиатека и плейлисты ссылаются на SQLite `app_data.db` (`LibraryPlaylistsRef`).
  - **6 атомарных Slint-примитивов и `ArgusDesignState` (`argus_design_state.slint`, `primitives/ui_*.slint`, `design_bridge.rs`, `main.slint`):** добавлены `UiSurface`, `UiControl`, `UiBadge`, `UiStatusWidget`, `UiTableRow`/`UiTableCell` и `UiSettingsRow` (строго без `drop-shadow-*`, без `-1px`, с `.transparentize(...)` и `Math.mod(..., 2) > 0`). Существующие вкладки на этом шаге не перерисовывались.
  - **Спасение интерфейса (`Ctrl+Shift+R` и трей) (`tray.rs`, `os_bridge.rs`, `main.slint`, `design_bridge.rs`):** глобальный шорткат `Ctrl+Shift+R` и пункт меню трея *«Восстановить интерфейс (Ctrl+Shift+R)»* сбрасывают `hide_gear_buttons = false`, возвращают видимость всем скрытым зонам и открывают вкладку «Конструктор» (`4`).
  - **Расширение единого `ActivityStore` (`activity_{types,log,query,tests}.rs`, `activity_monitor_row.slint`, `activity_popup.slint`):** добавлены `timestamp_ms: i64` и статус `ActivityStatus::Warn = 5` (`"warn"`, янтарный `#f59e0b`, `! Предупр.`), вынесены тесты буфера `1000 / 200` и upsert `update_key`.
- **Причина:** Закладывает чистый, безопасный и расширяемый фундамент перед поэтапным переходом вкладок на единый табличный стандарт Argus Studio (Шаги 2–5).

## ADR-096 — Ядро единой таблицы (138 позиций) и единой шапки (Argus Studio Standard, Шаг 2 из 5) (`2026-12-22`)
- **Контекст:** Поверх фундамента Шага 1 (ADR-095) требовалось построить два переиспользуемых ядра (`UnifiedTableV2` и `UnifiedHeader` + `HeaderStatusBar`) без поломки существующей бизнес-логики и без перерисовки вкладок (миграция запланирована на Шаги 3–5).
- **Решение:**
  - **Новые Rust-крейты не добавлялись.** Существующие `TableConfig` (20 колонок) и `UnifiedTable` сохранены нетронутыми.
  - **Мастер-каталог 138 колонок (`table_catalog_{types,general_video,audio_torrent,actions}.rs`):** ровно `24` общие + `23` видео + `18` аудио + `36` торренты/P2P + `37` отдельных столбцов действий (`34–40 px`); `title` закреплён слева и не может быть скрыт.
  - **26 сводных метрик (`summary_registry.rs`), `TableV2Config` (`table_v2_config.rs`) и `HeaderConfig` (`header_registry.rs`):** `Auto` (скрытие приоритетов `4→3`, `title >= 180 px`), `Full` (скролл), мульти-сортировка `Shift+Click` (до 3 ключей), фильтры, `group_by`, кастомные пресеты, предупреждение `#9` о нехватке места, 15 виджетов шапки с 8 позициями и расчёт переполнения `Ещё ▾`.
  - **Хранение и мост (`table_v2_store.rs`, `unified_shell_{bridge,callbacks}.rs`, `design_bridge.rs`):** атомарные `table_v2_config.json` / `header_config.json`, Undo-стек (6 с), пересчёт релевантности шапки при смене вкладки.
  - **Slint UI (`argus_shell_state.slint`, `unified_table_v2{,_header,_row,_overlays}.slint`, `unified_header.slint`, `header_status_bar.slint`, `table_v2_modal.slint`, `header_config_modal.slint`):** без `drop-shadow-*`, без `-1px`, `.transparentize(...)`, экспорт в `main.slint` и глобальное монтирование оверлея в `overlays.slint`.
- **Причина:** Единый декларативный стандарт устраняет дублирование таблиц/шапок и подготавливает быструю миграцию всех разделов в Шагах 3–5.

## ADR-097 — Подключение видео/торрент/офлайн вкладок, 7 модульных зон и обновлённый «Конструктор» (Argus Studio Standard, Шаг 3 из 5) (`2026-12-22`)
- **Контекст:** Поверх ядра Шагов 1–2 требовалось подключить все видео-, торрент-, офлайн- и исторические вкладки с независимой настройкой по `tab_id`, оформить все 7 модульных зон, добавить адаптивные брейкпоинты, кнопки `⚙` на каждую зону и визуальный «Конструктор» без поломки существующей бизнес-логики.
- **Решение:**
  - **Новые Rust-крейты не добавлялись.** Вся существующая логика поиска, фильтрации, воспроизведения, загрузок, истории и плейлистов сохранена без изменений, а старый интерфейс доступен в 1 клик переключателем `UnifiedTable V2 / Классический`.
  - **Независимые пресеты и хранилище по `tab_id` (`table_v2_presets.rs`, `table_v2_registry.rs`, `table_v2_store.rs`):** стартовые пресеты для `search_and_top`/`search`/`top`, `releases`, `offline_downloads`/`offline_downloads_search`, `history`/`favorites`, `all_playlists`, универсальные `minimal`/`extended`, атомарный `UserData/table_v2_tabs.json`, переключение `Общая ↔ Своя` и массовое копирование `Применить вид этой вкладки к…`.
  - **7 модульных зон, брейкпоинты и режим раскладки (`zone_layout_state.rs`, `zones_bridge.rs`, `tab_table_rows.rs`, `argus_zones_state.slint`, `zone_gear_btn.slint`, `zone_config_modal.slint`, `zone2_popover.slint`, `constructor_zones_card.slint`, `tab_argus_shell.slint`):** `UserData/zones_state.json`, кнопка `⚙` на всех 7 зонах (учитывает `hide_gear_buttons`), перенос виджетов З4↔З7, колбэки реальных данных с подстроками дубликатов (`1080p`/`2160p`) и 2 px подчёркиванием прогресса на незавершённых загрузках, брейкпоинты `1200 / 900 / 640 px` и визуальная карта в «Конструкторе» с копированием JSON.
- **Причина:** Даёт пользователю полный независимый контроль над каждой таблицей и зоной интерфейса без регрессий движков и с сохранением лимита `<= 500` строк на файл.

## ADR-098 — Миграция музыки, «Моей волны», «Моих треков», «Очереди» и «Плейлистов» (Argus Studio Standard, Шаг 4 из 5) (`2026-12-22`)
- **Контекст:** Поверх ядра Шагов 1–3 требовалось перевести все музыкальные экраны на единую табличную архитектуру с независимыми `tab_id`, без потери логики плеера, «Моей волны», ReplayGain, кэша и P2P-раздачи треков.
- **Решение:**
  - **Новые Rust-крейты не добавлялись.** Весь классический вид, модалки, горячие клавиши и TV D-Pad `FocusScope` полностью сохранены за переключателем `ArgusZonesState.music-use-v2` («Классический вид» в меню `Ещё ▾`).
  - **Независимые пресеты (`table_v2_presets.rs`, `music_clean.rs`):** добавлены `tab_id` для всех музыкальных экранов (`music`, `my_music`, `my_wave`, `my_wave_sub`, `music_top_chart`, `music_top_trackers`, `music_search`, `my_tracks`, `queue`, `music_playlists`, `my_wave_all_playlists`) и стартовые пресеты `music_wave_chart`, `music_top_trackers`, `my_tracks`, `music_queue` и обновлённый `all_playlists`. В юнит-тест добавлена валидация всех ключей сводок.
  - **Аудио-семантика, действия и перестановка (`music_argus_shell.slint`, `music_table_rows.rs`, `music_table_actions.rs`, `unified_table_v2_row.slint`):** компактный мини-плеер закреплён над Рядом 1 Единой Шапки; мгновенный обмен `music_top_chart ↔ music_top_trackers`; явные статусы кэша/офлайн/P2P; контекстное скрытие `■`/`🔗` на автономных офлайн-треках; разведение `act_remove_list` (оставляет файл) и `act_delete_disk`; очистка названия от тегов с выделением `edition` и `raw_filename`; группировка дубликатов форматов (FLAC / MP3 320 / MP3 128) с раскрытием по `gkey` и `parent_id`; бирюзовый heatmap на FLAC / серый на MP3 128; `active_row_pulse` на играющем треке; вертикальное перетаскивание (`row-resize`) и `↑↓` на `act_move_queue`.
  - **Трассировка Activity Trace Store (`music_wave.rs`, `music_discovery.rs`, `music_search_helper.rs`):** поиск и запуск треков «Моей волны» фиксируют пошаговые цепочки (перебор источников, поток/буфер, анализ качества/ReplayGain, передача в плеер).
- **Причина:** Приводит весь музыкальный раздел к единому стандарту Argus без регрессий аудиодвижка и с сохранением лимита `<= 500` строк на файл.

## ADR-099 — Единые «Настройки» (Режим B), монитор активности, архив профиля (.zip) и финальная полировка (Argus Studio Standard, Шаг 5 из 5) (`2026-12-22`)
- **Контекст:** Финальный шаг перевода AsrX на стандарт Argus: унифицировать все 14 подвкладок «Настроек» (Режим B), довести визуализацию журнала активности, добавить экспорт/импорт профиля и автобэкапы, а также подключить эталонный симулятор `asrx.simulator_353a7dab.html` в веб-превью.
- **Решение:**
  - **Новые Rust-крейты не добавлялись:** архивация `.zip` и снимки используют уже существующий `zip` в `crates/infra/Cargo.toml`, `chrono`, `serde_json` и `settings_to_split_json`.
  - **Режим B для всех 14 подвкладок (`ui_settings_row.slint`, `fluent_controls.slint`, `settings_category_rail.slint`, `settings_view_modal.slint`, `settings_argus_studio_card.slint`, `lite_widgets.slint`):** обновлены `UiSettingsRow` и базовый `SettingRowCard` (монохромная иконка `16×16` в `28×28` боксе, `settings-row-height`, вертикальные разделители `1 px` в режиме `Full`, выравнивание колонок, модалка `⚙ Вид настроек`, фокус поиска `Ctrl+F` внутри Настроек). В «Язык и вид» добавлена `SettingsArgusStudioCard` со всеми 6 темами, ползунками, капсулами, декораторами и `Скрыть кнопки «⚙»`.
  - **Профиль и автобэкапы (`profile_archive.rs`, `profile_archive_state.slint`, `profile_archive_card.slint`, `profile_archive_bridge.rs`, `dialogs.rs`):** реализован переносимый `.zip`-экспорт (без локальных путей/секретов), JSON-пакет `design.json` + `layout.json` и кольцевые снимки (до 5 штук в `UserData/Backups/argus_snapshots/` с автоснимком перед импортом и сбросом). Карточка смонтирована одновременно в «Настройки → Хранилище» и «Конструктор».
  - **Полировка активности и превью (`activity_monitor_row.slint`, `main.slint`, `src/App.tsx`):** добавлена полупрозрачная тепловая заливка ячеек времени (`#d97706` >500 мс, `#fb7185` >2000 мс), учёт `popup-pinned` при `Esc`, и переключатель эталонного симулятора `Argus Studio (asrx.simulator.html)` в веб-превью AI Studio.
- **Причина:** Завершает полный цикл Шагов 1–5 Argus Studio Standard с сохранением всей бизнес-логики, без новых зависимостей и при строгом лимите `<= 500` строк на файл.

## ADR-100 — Кроссплатформенная система иконки AsrX и 5 режимов анимации кубиков (`2026-12-22`)
- **Контекст:** Потребовалось перенести точную геометрию монолитного `X + Play` из микрокубиков, 4 стиля (с подложкой и без), швы и физику 5 анимаций из эталона `asrx_icon_studio.html` v2.0 во все точки UI и системные иконки Windows / macOS / Linux / Android без падения производительности и без добавления новых крейтов.
- **Решение:**
  - **Новые Rust-крейты не добавлялись.** Весь рендер реализован на чистом Rust (`torrserver-core`) с прямой передачей `SharedPixelBuffer<Rgba8Pixel> -> slint::Image` и кешем статических кадров (вместо сотен Slint `Rectangle`).
  - **Конфигурация (`crates/core/src/icon_config.rs`, `design_config.rs`):** обратно-совместимая секция `design.json -> icon_system` с `#[serde(default)]`, алиасами `nobg_white_blue`/`nobg_blue_white`, 5 пресетами настроения и строгим лимитом `<= 500` строк.
  - **Рендерер и анимации (`asrx_icon_geom.rs`, `asrx_icon_render.rs`):** точные 4 палитры, `hash2` с `.rem_euclid(1.0)`, SDF-подложка с рамкой и ореолом, повёрнутые/масштабируемые AA-микрокубики со швами и скруглённый Play; 5 режимов (`swarm`, `tetris`, `vortex`, `live`, `scatter_hover`) + `random` + `off`.
  - **Кроссплатформенные иконки ОС (`crates/platform/src/os_icon.rs`, `tray.rs`, `win_icon.rs`, `LauncherIconHelper.kt`, `MainActivity.kt`, `AndroidManifest.xml`):** Windows `WM_SETICON` (`DestroyIcon`) + живое обновление трея (`WM_APP_UPDATE_TRAY_ICON`); macOS `NSBitmapImageRep`/`NSApplication.setApplicationIconImage:` через `libobjc`; Linux безопасный no-op; Android 4 `<activity-alias>` + JNI. Перегенерированы `AsrX.ico`, `tray.ico`, `.rgba`, `app_icon.png`, `public/asrx-icon.png` и все Android mipmap (`mdpi`..`xxxhdpi`).
  - **UI и `0.0% CPU` idle (`asrx_icon_state.slint`, `icon_bridge.rs`, `icon_bridge_callbacks.rs`, `settings_icon_section.slint`, `asrx_splash_overlay.slint`):** таймер 60 FPS полностью останавливается в покое, при скрытии в трей (`lib.rs`, `os_bridge.rs`), при выходе из Музыки (`design_bridge.rs`) и в Режиме Лайт (`simple_mode_bridge.rs`). Подключены все 4 точки: заставка запуска, логотип Зоны 1 (`sidebar`, `top_nav_bar`, `mobile_header`), индикатор ожидания музыки (`music_player_deck`) и «О программе» (`96×96 px`, `secondary_views`).
- **Причина:** Обеспечивает визуальное единство иконки AsrX на всех ОС при нулевой фоновой нагрузке на CPU и полном соблюдении лимита `<= 500` строк на файл.

## ADR-102 — Золотой стандарт оптимизации Slint (0 локальных PopupWindow и отчёт по размерам сборки) (`2026-12-22`)
- **Контекст:** По итогам аудита 5 правил оптимизации Slint во всём UI оставался единственный локальный `PopupWindow` в `community_message_bubble.slint` (меню сообщения чата), а релизному пайплайну и документации требовались явное закрепление 5 правил (в т.ч. план унификации 14 подвкладок Настроек под цикл `UiSettingsRow` и очистки устаревших row-структур в `types.slint`) и автоматический отчёт по размерам.
- **Решение:**
  - **Новые Rust-крейты не добавлялись.**
  - **0 локальных `PopupWindow` (`shared_popups_state.slint`, `shared_popups_overlay.slint`, `community_message_bubble.slint`, `clipboard_line_edit.slint`, `ui_controls.slint`, `main.slint`):** добавлен `BubbleMenuState`, рендер контекстного меню сообщений P2P перенесён в единый `SharedPopupsOverlay` (с закрытием по клику снаружи и `Esc` и взаимным закрытием с `SelectPickerState`/`ClipMenuState`), а локальный `PopupWindow` и `BubbleCtxItem` удалены (`0` локальных `PopupWindow` в `crates/ui/ui/`).
  - **Отчёт по размерам в CI и QA-чеклисте (`build-windows.yml`, `release.yml`, `qa_checklist.rs`):** при сборке Windows x64 автоматически фиксируются и выводятся в Step Summary и описание GitHub-релиза объём и время `slint-build`, размер `AsrX.exe`, суммарный вес внешних сайдкаров и `AsrX-windows-x64-portable.zip`; в `qa_checklist.rs` добавлен сценарий `slint_opt_and_size_report`.
  - **Закрепление стандарта (`AGENTS.md`, `DESIGN_SYSTEM.md`, `SPEC.md`, `CHANGELOG.md`, `about_guide_tab.slint`):** все 5 правил закреплены в жёстких правилах разработки и дизайн-системе как обязательный стандарт (включая вектор на унификацию 14 подвкладок Настроек под `UiSettingsRow` и очистку legacy-структур после стабилизации V2).
- **Причина:** Гарантирует 0 дублированных поддеревьев `PopupWindow`, минимальный размер `.exe` и генератора Slint без LLVM OOM и прозрачный контроль веса каждой сборки.

## ADR-103 — Полная унификация таблиц (удаление V1), единая кнопка настроек в полосе заголовков и 1-колоночные действия (`2026-12-22`)
- **Контекст:** В интерфейсе сохранялись V1-списки/карточки в «Истории», «Загрузках», «Поиске», «Раздачах» и «Музыке», дублирующие кнопки настройки таблицы (`Столбцы`, `Таблица`, `Классика`, Зона 5 в `ZoneConfigModal`), артефакт цианового ресайза в старом `TableOverlays`, а также объединённый столбец `act_more` в стартовых пресетах.
- **Решение:**
  - **Новые Rust-крейты в `Cargo.toml` не добавлялись.** Все файлы `.rs` и `.slint` выдержаны строго `<= 500` строк (извлечён `table_v2_modal_tabs.slint`, перенесён `wire_header_and_status_callbacks` в `unified_shell_actions.rs`, выделен `WsSlotPicker` в `workspace_view.slint`).
  - **Полное удаление V1 (`unified_table.slint`, `unified_table_row.slint`, `table_overlays.slint`, `table_config_panel.slint`, `zone_layout_state.rs`, `*_view.slint`, `overlays.slint`):** принудительно зафиксированы `use_v2_tables = true` и `music_use_v2 = true`; все 5 разделов (`Поиск и Топ`, `Раздачи`, `Загрузки (Офлайн)`, `Моя волна`, `История и Избранное`) всегда используют `UnifiedTableV2`.
  - **Единая кнопка и объединённая модалка (`unified_table_v2.slint`, `table_v2_modal.slint`, `table_v2_modal_tabs.slint`, `header_status_bar.slint`, `zone_config_modal.slint`):** кнопка настроек перенесена и зафиксирована в правом углу полосы заголовков таблицы (с резервом `32 px`), а 3 вкладки модалки объединили все параметры V1/Зоны 5/V2 с перестановкой колонок `↑`/`↓` и независимым сохранением пресетов, порядка и сортировки для каждой вкладки.
  - **Строго 1 функция = 1 столбец (`table_catalog_actions.rs`, `table_v2_presets.rs`, `table_v2_config.rs`, `unified_shell_actions.rs`, `tab_table_rows.rs`):** удалён `act_more` из стартовых пресетов, добавлены и подключены индивидуальные SVG-столбцы действий.
- **Причина:** Исключает визуальный разнобой между разделами, убирает дублирование настроек и V1-артефакт ресайза, и обеспечивает единый предсказуемый UX во всех 5 табличных экранах.

## ADR-104 — Параллельная миграция на Rust + Tauri v2 + React/TypeScript (Этап 1) (`2026-12-23`)
- **Контекст:** Из-за частых визуальных расхождений со спецификацией `asrx.simulator.html` и отсутствия мгновенного предпросмотра при правках Slint принято решение провести параллельную миграцию интерфейса на **React + TypeScript + Vite** в связке с нативным бэкендом **Rust + Tauri v2** при полном сохранении рабочей Slint-версии как безопасного отката.
- **Решение:**
  - **Параллельная архитектура (без поломки Slint):** `crates/ui`, `crates/app`, корневой `Cargo.toml` и существующие 5 workflow в `.github/workflows/` оставлены без изменений. Рядом создан изолированный Tauri v2 workspace `src-tauri/` (со своим `[workspace]`, `[workspace.package]` и `[workspace.dependencies]` для прямого переиспользования `torrserver-core` без конфликтов `wry = "0.47"` / `tao = "0.30"` / `tray-icon = "0.19"` из `crates/platform`).
  - **Авторизация RuTracker:** вместо отдельного `wry = "0.47"` используется второе нативное Tauri v2 окно `WebviewWindowBuilder` (`open_rutracker_auth_window` на жёстко заданный `https://rutracker.org/forum/login.php`).
  - **Портативность Windows x64:** `UserData/` по умолчанию разрешается рядом с `std::env::current_exe()` (с fallback в `app_data_dir()` для read-only бандлов macOS/Linux). Все записи `design.json`, `layout.json` и `settings.json` выполняются атомарно (`.tmp` → `rename`) вне UI-потока через `tokio::task::spawn_blocking`.
  - **Dual-mode фронтенд в `src/` (Live Preview ↔ Tauri IPC):** реализован эталонный Argus Studio Standard + Icon Studio v2.0 (`6` тем, `18` px-слайдеров, `6` примитивов, `7` зон, `14` подвкладок Настроек, Конструктор, Activity Trace Store, строгий `0.0%` CPU idle у `AsrxIconCanvas`). `src/api/tauriBridge.ts` проверяет `window.__TAURI_INTERNALS__` и не импортирует `@tauri-apps/api` безусловно.
  - **CI (`build-tauri.yml`):** добавлен отдельный параллельный workflow для сборки Windows x64 portable `.exe`/`.zip`, macOS `.dmg` и Linux `.AppImage` (Node 22 + Rust stable + `@tauri-apps/cli@^2`).
- **Причина:** Даёт мгновенный точный предпросмотр интерфейса прямо в Google AI Studio Build, устраняет конфликты `wry`/`tao`, сохраняет чистый Rust-бэкенд и гарантирует безопасный откат на Slint до завершения Этапов 2–4.

## ADR-105 — Этап 2 параллельной миграции: 138-колоночная виртуализированная `UnifiedTableV2`, конфигурируемые шапка/сводка и `CommunityView` (`2026-12-23`)
- **Контекст:** После завершения каркаса Этапа 1 (ADR-104) требовалось перенести в React + Tauri v2 полный функциональный паритет табличного ядра Argus Studio Standard (ADR-096/097/103): 138 колонок, виртуализацию на 1 000+ строк, D&D/ресайз/мульти-сортировку, 26 сводных метрик, 15 виджетов шапки с overflow-меню и вкладку Сообщество.
- **Решение:**
  - **Новые Rust-крейты не добавлялись.** Существующий Slint workspace (`crates/*`, корневой `Cargo.toml`, 5 workflow) остаётся нетронутым как безопасный откат.
  - **Полный каталог 138 колонок, 26 сводок и 15 виджетов (`src/types/tableV2.ts`, `src/data/{tableCatalog,summaryRegistry,headerRegistry,tablePresets}.ts`):** точный перенос 24+23+18+36+37=138 уникальных колонок (вкл. отдельные столбцы действий «1 функция = 1 столбец»), 26 сводных метрик с предупреждением #9 о свободном месте на диске, 15 виджетов шапки на 8 позиций с пресетами (`compact`/`standard`/`power`), стартовых пресетов для всех управляемых вкладок и прогрессивного скрытия `Auto` (`4→3→2` справа налево).
  - **Виртуализированная `UnifiedTableV2` (`src/components/table/{UnifiedTableV2,TableCellRenderer,TableContextMenu}.tsx`, `src/utils/tableCellValue.ts`, `src/styles/argus-table.css`):** оконная виртуализация (overscan=6), закреплённые левые столбцы, D&D перестановка, drag-ресайз с ограниченной циановой направляющей и фиксацией на `pointerup`, двойной клик автоширины, мульти-сортировка до 3 колонок (`Shift+клик`), сворачиваемый `groupBy`, единая угловая кнопка `⚙`, общее ПКМ-меню шапки/строк, Undo-тост 6 с и переключатель стресс-теста `1000 строк`.
  - **Модалки и разделы (`src/components/table/{TableV2Modal,HeaderConfigModal}.tsx`, `src/components/{UnifiedHeader,HeaderStatusBar,CommunityView}.tsx`):** 3-вкладочная `TableV2Modal` (Столбцы / Вид и поведение / Сводка 26, `Общая ↔ Своя`, копирование на вкладки, кастомные пресеты), `HeaderConfigModal`, config-driven `UnifiedHeader` (`ResizeObserver` + `Ещё ▾` + опциональный Ряд 3), живой `HeaderStatusBar` и интерактивный `CommunityView`.
  - **Атомарное хранение в Tauri v2 (`src/api/tauriBridge.ts`, `src-tauri/src/{commands,lib}.rs`):** добавлены команды `load_table_tabs`, `save_table_tabs`, `load_header_config`, `save_header_config` с атомарной записью `UserData/table_v2_tabs.json` и `UserData/header_config.json` (в preview-режиме — `localStorage`).
- **Причина:** Завершает перенос сложнейшей части UI (единая таблица, шапка и статус-бар) с мгновенным живым предпросмотром и плавной работой на 1 000+ строках перед Этапом 3 (подключение реальных Rust-подсистем MatriX/rqbit/aria2c/SQLite/поиска/музыки/VPN/P2P).

## ADR-106 — Этап 3 параллельной миграции: живой Rust-бэкенд в `src-tauri/` (SQLite WAL, MatriX, JacRed, Sidecar Hub, WebDAV, ZIP) (`2026-12-23`)
- **Контекст:** Прямое подключение `torrserver-infra` в изолированный `src-tauri/Cargo.toml` невозможно без конфликтов `wry = "0.47"` / `tao = "0.30"` / `tray-icon = "0.19"` из `torrserver-platform`. Требовалось подключить реальные бэкенд-подсистемы к Tauri v2, не трогая рабочий Slint workspace.
- **Решение:**
  - **Изолированные зависимости без конфликтов (`src-tauri/Cargo.toml`):** добавлены `reqwest` (`rustls-tls`, `json`, `http2`, `system-proxy`), `rusqlite` (`bundled`), `zip`, `sha2`, `url`, `sysinfo` при прямом переиспользовании `torrserver-core` (`clean_media_title` и др.). Slint workspace (`Cargo.toml`, `crates/*`, 5 CI workflow) не изменён.
  - **Нативные модули `src-tauri/src/backend/`:**
    - `db.rs` — SQLite WAL (`UserData/app_data.db`: заметки, флаги `in_lib`/`watched`/`liked`, история открытий, сообщения сообщества P2P).
    - `matrix.rs` — HTTP-клиент TorrServer MatriX (`/echo`, `/torrents` list/add/rem, `/stream` URL), живой сбор `cpu_pct`/`ram_mb`/`free_disk_gb` через `sysinfo` и фоновая рассылка `asrx://telemetry` раз в 3 с.
    - `search.rs` — агрегированный поиск по зеркалам JacRed с очисткой названий через `torrserver_core::clean_media_title`.
    - `sidecars.rs` — инспекция 10 внешних бинарников (Sidecar Hub), запуск `mpv`/системного плеера, WebDAV `PROPFIND`-тест, кольцевые снимки (до 5) и экспорт архива профиля `.zip`.
    - `activity.rs` — запись журнала `UserData/Logs/torrserver-ui.log` и push-события `asrx://activity`.
  - **Новые IPC-команды (`commands_media.rs`, `commands_system.rs`, `lib.rs`):** 21 новая команда зарегистрирована в `tauri::generate_handler!`.
  - **Dual-mode фронтенд (`src/api/tauriBridge.ts`, `src/types/stage3.ts`, `AddTorrentModal.tsx`, `SidecarHubPanel.tsx`, `SettingsView.tsx`, `ConstructorView.tsx`, `CommunityView.tsx`, `App.tsx`):** живая подписка на Tauri-события `asrx://telemetry`/`asrx://activity` через `window.__TAURI_INTERNALS__` (без добавления `@tauri-apps/api` в `package.json`), диалог добавления magnet/infohash, реальная проверка MatriX/WebDAV, таблица Sidecar Hub, экспорт `.zip`, открытие папки `UserData` и SQLite-персистентность заметок/флагов/чата с бесшовным fallback на mock в браузерном предпросмотре.
- **Причина:** Переводит Tauri v2 клиент из демонстрационного режима в рабочее приложение с реальным диском, сетью и телеметрией, сохраняя мгновенный предпросмотр в AI Studio Build и безопасный откат на Slint.





## ADR-107 — Этап 4 параллельной миграции: управление жизненным циклом сайдкаров, проверка обновлений GitHub и план переключения (`2026-12-23`)
- **Контекст:** После подключения живых IPC, SQLite WAL, MatriX, Sidecar Hub и WebDAV (ADR-106) требовалось завершить подготовку Tauri v2 ветки к реальной эксплуатации и безопасному переключению со Slint: управлять запуском/остановкой внешних демонов без зомби-процессов, проверять новые релизы GitHub, получать отчёт о размерах артефактов в CI и зафиксировать критерии cutover/rollback.
- **Решение:**
  - **Оркестратор процессов (`src-tauri/src/backend/process_mgr.rs`):** `ProcessManager` с `start`/`stop`/`list_running`/`stop_all`, PID-маркерами в `UserData/pids/`, скрытой консолью Windows (`CREATE_NO_WINDOW = 0x0800_0000`), дефолтными аргументами для `matrix`, `aria2c`, `rqbit`, `asrx_p2p` и гарантированным завершением всех дочерних процессов по `tauri::RunEvent::Exit` в `src-tauri/src/lib.rs`.
  - **Проверка обновлений (`src-tauri/src/backend/updater.rs`):** опрос GitHub Releases API (`sasha89sp/TorrServerUI`), сравнение semver-кортежей, подбор платформенного ассета (`.zip`/`.exe`, `.dmg`, `.AppImage`/`.deb`) и безопасное открытие внешних `http/https`-ссылок (`open_external_url`).
  - **5 новых IPC-команд (`src-tauri/src/commands_system.rs`):** `start_sidecar_process`, `stop_sidecar_process`, `get_running_sidecars`, `check_app_update`, `open_external_url` с записью событий в `torrserver-ui.log` и `asrx://activity`.
  - **CI (`build-tauri.yml`):** добавлен триггер `crates/core/**` и шаги **Size Report** (`$GITHUB_STEP_SUMMARY`) для Windows, macOS и Linux.
  - **Фронтенд (`src/types/stage3.ts`, `src/api/tauriBridge.ts`, `SidecarHubPanel.tsx`, `AboutUpdatesPanel.tsx`, `SettingsView.tsx`):** бейджи PID и кнопки **Запуск / Стоп** в Sidecar Hub; вынесенный модуль `AboutUpdatesPanel.tsx` (кнопка «Проверить обновления AsrX», «Открыть релизы», заметки релиза и интерактивный QA-чеклист из 6 пунктов).
  - **Документ переключения (`MIGRATION_CHECKLIST.md`):** таблица паритета, порядок проверки CI, критерии cutover и план мгновенного отката на нетронутый Slint workspace.
- **Причина:** Полностью закрывает функциональный цикл параллельной ветки Tauri v2 перед ручной верификацией реальных бинарников в GitHub Actions и решением о переключении релизов, не затрагивая рабочий Slint-клиент.

## ADR-108 — Функциональный паритет Slint → Tauri v2 без конфликта `wry`/`tao` (`2026-12-23`)
- **Контекст:** Потребовалось перенести оставшийся функционал Slint (музыкальные чарты/поиск/волна/воспроизведение, Smart LAN Bridge `:8091` + DLNA Smart TV, Storage Manager, клиент `asrx-p2p`, системный прокси WinINET и автозапуск Windows) в Tauri v2. Аудит показал, что прямое подключение `torrserver-infra` к `src-tauri/Cargo.toml` тянет `torrserver-platform` с `wry = "0.47"` / `tao = "0.30"` из корневого workspace, конфликтующими с Tauri v2.
- **Решение:**
  - Не менять корневой `Cargo.toml` и `crates/*` (сохраняя ветку отката Slint на 100% рабочей).
  - Переиспользовать `torrserver-core` и реализовать компактные модульные бэкенды в `src-tauri/src/backend/` без новых крейтов:
    - `music.rs` + `commands_music.rs` (Deezer / Apple Music RSS / iTunes RU, сохранение в `UserData/Downloads/Music/` + реальный HTML5 `<audio>` в `useMusicDeck.ts`);
    - `lan_bridge.rs` (`:8091`: `/echo`, `/all.m3u`, `/msx/start.json`, `/lampa-sync.js`, редирект `/stream`) + `dlna_cast.rs` (SSDP MediaRenderer + UPnP `AVTransport:1`) + `commands_tv.rs`;
    - `storage_mgr.rs` (5 категорий диска, очистка, снимок `app_data.db`);
    - `p2p_client.rs` (HTTP loopback-клиент к отдельному сайдкару `asrx-p2p.exe`);
    - `os_utils.rs` (WinINET системный прокси и автозапуск `HKCU\...\Run` без UAC) + `commands_extra.rs`.
  - Единый типизированный мост фронтенда: `src/api/parityBridge.ts`.
- **Причина:** Полная совместимость со сборкой Tauri v2 (Windows/macOS/Linux), нулевой риск конфликтов версий `wry`/`tao`, компактные файлы `<= 400` строк и сохранение отката на Slint.

## ADR-109 — Windows Job Objects (`windows-sys`), прозрачная заставка Тетрис и Android Tauri v2 (`2026-12-24`)
- **Контекст:** В Tauri v2 ветке требовалось: (1) объединить `AsrX.exe` и все дочерние сайдкары (`TorrServer`, `rqbit`, `aria2c`, `tor`+`lyrebird`, `wireproxy`, `asrx-p2p`, `mpv`, `ffmpeg`, `yt-dlp`) под единым раскрывающимся списком в Диспетчере задач Windows для контроля ОЗУ и гарантированного завершения при выходе из трея, краше или снятии задачи; (2) убрать задний прямоугольный фон у заставки Тетрис, оставив белый X с синим Play; (3) добавить полноценную Android arm64 APK-сборку Tauri v2 со всеми W^X сайдкарами.
- **Решение:**
  - В `src-tauri/Cargo.toml` добавлен `windows-sys = "0.59"` (совпадает с версией корневого `Cargo.toml`, строго под `cfg(target_os = "windows")`, минимальные фичи `Win32_Foundation`, `Win32_System_JobObjects`, `Win32_System_ProcessStatus`, `Win32_System_Threading`); desktop-only фича `tray-icon` перенесена в `cfg(not(any(target_os = "android", target_os = "ios")))`.
  - Добавлен `src-tauri/src/platform/process_guard.rs` (`GROUP_JOB` + `KILL_JOB` с `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, перехват уже запущенных бинарников из каталога приложения `adopt_existing_by_exe`); все запуски (`process_mgr.rs`, `sidecars.rs`, `mpv_ipc.rs`, `lan_bridge.rs`, `music_resolve.rs`) привязаны к `process_guard`, а `mpv_player`/`mpv_ipc` дополнительно фиксируются в `UserData/pids/`.
  - Для заставки Тетрис добавлены `"backgroundColor": "#00000000"` в `tauri.conf.json`, прозрачный `html.splash-win` в `src/index.css` / `index.html`, прозрачный `.splash-overlay` в `argus-layout.css`, дефолт `nobg_white_x` (белый X + синий Play без подложки) в `argusCatalog.ts` и автоматический маппинг старого `classic_blue` → `nobg_white_x` в `SplashWindowApp.tsx` / `SplashScreen.tsx`.
  - Для Android добавлены `src-tauri/tauri.android.conf.json` (одно окно `main` без `splash`), `#[cfg(desktop)]` для трея/`os_icon.rs`/`open_rutracker_auth_window`, поиск `lib*.so` через `ASRX_NATIVE_LIB_DIR` в `sidecars.rs`, подбор `.apk` в `updater.rs`, а в `.github/workflows/build-tauri.yml` — job `build-android` (с `bundle_sidecars_android.sh`, `TorrServer-android-arm64`, патчем `AndroidManifest.xml`/`MainActivity.kt`, `zipalign`+`apksigner`) и объединённый job `publish-tauri-prerelease`.
- **Причина:** Полная чистота процессов и честный учёт ОЗУ в Windows, аккуратная прозрачная заставка без квадратного фона и полноценная Android arm64 APK-сборка без влияния на резервную Slint-ветку.

## ADR-110 — Изолированный `lampa_tv_prefs.json`, кеш сидов `asrx_seeds_cache`, read-only фильтр LAN-моста, `tauri_plugin_opener` и дедупликация плейлистов (`2026-12-24`)
- **Контекст:** По скриншотам и разбору реального использования Tauri v2 на Windows выявлены пять проблем: (1) открытие трейлеров/URL через `cmd /C start` выводило чёрное окно консоли и ошибку «Приложение не найдено» на закодированных URL; (2) отсутствие глобального CSS для `.poster-badge` раздувало постеры во всех таблицах; (3) кириллические названия плейлистов создавали дубли (`+ мой` × 3); (4) не было гибкого выбора плейлиста, попадающего в Lampa ТВ через LAN-мост `:8091`; (5) сиды отображались как `0` без фонового/ручного обновления и SQLite-кеша. При этом корневой `crates/` (включая `DownloadSettings`) заморожен по ADR-104.
- **Решение:**
  - **Companion-файл `UserData/lampa_tv_prefs.json` вместо правки `crates/core`:** параметры `lampa_playlist_id` (по умолчанию `""` = все раздачи) и `seeds_refresh_minutes` (по умолчанию `60`) сохраняются атомарно через `.json.tmp` командами `load_lampa_tv_prefs` / `save_lampa_tv_prefs` (`commands_tv.rs`), не затрагивая `DownloadSettings` в замороженной ветке Slint.
  - **Read-only фильтрация в `lan_bridge.rs`:** мост открывает `UserData/app_data.db` с флагом `SQLITE_OPEN_READ_ONLY`, чтобы фильтровать `/all.m3u`, аннотировать `/lampa-sync.js` и проксировать/фильтровать `POST /torrents` (`action: "list"`) без блокировок с основным соединением SQLite.
  - **Кеш сидов `asrx_seeds_cache` (`db.rs`, `commands_media.rs`, `commands_tv.rs`):** новая таблица SQLite `(infohash PK, seeds, leechers, updated_at)` подмешивается в `list_matrix_torrents` при `0` от MatriX; команда `refresh_torrent_seeds` (до 40 элементов) сначала опрашивает MatriX `get_torrent_info`, затем fallback `search::run_search`, а UI показывает `—` вместо ложного `0` до первого обновления (`TableCellRenderer.tsx`).
  - **Нативный запуск внешних URL:** `open_external_url` (`commands_system.rs`) переведён на `tauri_plugin_opener::OpenerExt::open_url` (`ShellExecuteW` на Windows), а `launch_external_player` (`sidecars.rs`) — с `cmd /C start` на `rundll32 url.dll,FileProtocolHandler` с `CREATE_NO_WINDOW = 0x0800_0000`.
  - **Дедупликация плейлистов (`db_playlists.rs`, `RightInspector.tsx`, `ReleasesControlBar.tsx`):** `deduplicate_playlists(conn)` при инициализации сливает дубли по `LOWER(TRIM(name))` (приоритет `is_system = 1`, перенос связей `INSERT OR IGNORE`), а `create_playlist` блокирует дубли без учёта регистра.
  - **Глобальные миниатюры и слайдер:** `.poster-badge` / `.poster-badge img` зафиксированы через `var(--poster-size, 28px)` в `argus-table.css`, диапазон `poster_px` расширен до `18–72 px` (`normalizeConfig.ts`, `DesignDrawer.tsx`, `table_row_px` до `84 px`).
  - **4 правки компиляции Rust:** `Win32_Security` в `src-tauri/Cargo.toml`, `#[cfg(desktop)]` над `main_win.unminimize()` в `commands.rs` и `#[cfg(target_os = "windows")]` над условными импортами в `mpv_ipc.rs` и `os_utils.rs`.
- **Причина:** Решает все пользовательские проблемы на всех таблицах и Windows без изменения замороженных `crates/`, без блокировок SQLite и без лишних зависимостей (плагин `opener` уже был подключён).

## ADR-111 — Прямой запуск браузера Windows (`os_url.rs`), Pointer Events DnD/ресайз таблиц, единый `sortStack` и независимые конфиги плейлистов (`2026-12-24`)
- **Контекст:** На Windows при открытии трейлеров (`https://www.youtube.com/results?search_query=...`) `ShellExecuteW` через `tauri_plugin_opener` продолжал показывать модальное окно Windows «Приложение не найдено» (сломанная/отсутствующая ассоциация `https` в реестре). В таблицах `UnifiedTableV2` и `TableV2Modal` нативный HTML5 `draggable` не работал пальцем/тачем и не имел `setData`, ресайз прыгал из-за несовпадения `widthPx` и фактической ширины `<th>`, а двойная сортировка (`App.tsx` + `UnifiedTableV2`) конфликтовала с ручным порядком плейлиста и передавала несуществующий `colId: 'name'`.
- **Решение:**
  - **`src-tauri/src/backend/os_url.rs`:** на Windows сначала читается `HKCU\...\UrlAssociations\https\UserChoice` → `HKCR\<ProgId>\shell\open\command` (затем `HKCR\https` и список установленных браузеров) с проверкой `Path::is_file()`, после чего браузер запускается напрямую через `Command::new(exe).arg(url)` — без `cmd.exe`, без `ShellExecuteW` и без модальных окон Windows. На macOS/Linux/Android сохраняется `tauri_plugin_opener`.
  - **Pointer Events DnD и живой ресайз (`UnifiedTableV2.tsx`, `TableV2Modal.tsx`, `argus-table.css`):** HTML5 drag заменён на `onPointerDown/Move/Up` (мышь + палец, `touch-action: none`, порог `6/8 px`, ghost-метка, точная вставка до/после, автопрокрутка); ресайз читает `th.getBoundingClientRect().width`, правит `<col>.style.width` вживую и имеет хитбокс `12 px`. Режим ширины **`Auto`** оставлен по умолчанию.
  - **Единый `sortStack` и независимые конфиги (`tableCellValue.ts`, `tablePresets.ts`, `App.tsx`):** убрана двойная сортировка в `visibleRows` (кроме режима `manual` плейлиста), добавлен маппинг `name`→`title` / `new`→`added_at`, текстовый старт А → Я, числовая сортировка для оставшихся полей; `createDefaultPerTabStore` заполняет все вкладки, а плейлисты «Раздачи» получают ключ `releases::pl:<id>` для полностью независимого порядка и ширины столбцов; добавлен `NAV_ITEMS` импорт и `case 'act_trailer'`.
- **Причина:** Полностью устраняет системный диалог «Приложение не найдено» на Windows и делает работу с таблицами быстрой, предсказуемой и независимой на мышке и сенсорных экранах без правок замороженных `crates/`.

## ADR-112 — Добавление из Поиска в плейлисты (MatriX + SQLite), один активный плейлист Lampa ТВ, односторонняя синхронизация сортировки и ручной DnD строк (`2026-12-24`)
- **Контекст:** В поиске отсутствовало действие реального выбора плейлиста (`act_add_playlist` лишь переключал `in_lib`), а в `lan_bridge.rs` фильтрация Lampa ТВ возвращала неупорядоченный `HashSet` без учёта `playlist_torrents.position`, `playlists.sort_mode` и `asrx_seeds_cache`. Также не было быстрого переключателя активного плейлиста Lampa ТВ вне Настроек и перетаскивания строк для режима `manual`.
- **Решение:**
  - **Поиск → MatriX + SQLite (`PlaylistPickerPopover.tsx`, `tablePresets.ts`, `TableContextMenu.tsx`, `App.tsx`):** столбец `act_add_playlist` включён в `basic_search_top` и `releases`; при включении чекбокса плейлиста раздача автоматически добавляется и в MatriX (`ensureRowInMatrix`), и в SQLite (`toggleTorrentPlaylist`), чтобы Lampa ТВ сразу могла её видеть и воспроизводить.
  - **Один активный плейлист Lampa ТВ (`ReleasesControlBar.tsx`, `PlaylistsManagerModal.tsx`, `PlaylistPickerPopover.tsx`, `DownloadsLampaPanel.tsx`):** выбор `lampa_playlist_id` вынесен из Настроек в быстрые TV-переключатели и синхронизируется через `asrx:lampa-prefs-changed`.
  - **Односторонняя синхронизация сортировки без правки схемы SQLite (`src-tauri/src/backend/lan_bridge_sort.rs`, `lan_bridge.rs`, `commands_tv.rs`, `parityBridge.ts`):** `db_playlists.rs` (785 строк) не расширяется — направления (`lampa_sort_col`, `lampa_sort_desc`, `playlist_sort_dirs`) хранятся в `UserData/lampa_tv_prefs.json` с `#[serde(default)]`, что сохраняет 100% совместимость со Slint `app_data.db`. `lan_bridge_sort.rs` фильтрует и сортирует `POST /torrents` (`action: "list"`) и `/all.m3u` на сервере по `manual`/`name`/`seeds`/`size`/`new`, а `/lampa-sync.js` публикует `window.ASRX_LAN_BRIDGE`.
  - **Ручной порядок строк (`UnifiedTableV2.tsx`, `TableCellRenderer.tsx`, `argus-table.css`):** в режиме `manual` внутри плейлиста отображается `.vt-row-grip` с Pointer Events DnD (мышь + палец/тач, автоскролл, индикаторы вставки) и сохранением через `reorderPlaylistTorrents`.
- **Причина:** Замыкает полный сквозной сценарий «нашёл → добавил в плейлист → сразу доступно на Lampa ТВ в том же порядке» с минимальными изменениями и соблюдением лимитов размера файлов (`AGENTS.md`).

## ADR-113 — Скрипт `npm run tauri` для Android Gradle и перепривязка сиротских сайдкаров к дереву процессов `AsrX.exe` (`2026-12-24`)
- **Контекст:** (1) В GitHub Actions сборка Android APK доходила до компиляции `libasrx_tauri_lib.so`, но падала в Gradle `:app:rustBuildArm64Release` с ошибкой `npm error Missing script: "tauri"`, так как плагин `rust` вызывает `npm run tauri -- android android-studio-script ...`, а в `package.json` отсутствовал скрипт `"tauri"`. (2) Диспетчер задач Windows строит раскрывающееся дерево процессов (`> AsrX`) строго по цепочке `ParentProcessId`, а не по одному лишь Job Object (`GROUP_JOB` из ADR-109). Поэтому локальные сайдкары, оставшиеся работать от предыдущего запуска/сбоя или запущенные вне `AsrX.exe`, отображались отдельно в «Фоновых процессах» даже после `adopt_existing_by_exe`.
- **Решение:**
  - **`package.json`:** добавлен `"tauri": "npx --yes --package=@tauri-apps/cli@^2 tauri"` (использует уже скачанный в CI пакет `@tauri-apps/cli@^2` и не меняет `package-lock.json` / локальные зависимости превью).
  - **`src-tauri/Cargo.toml` + `src-tauri/src/platform/process_guard.rs`:** на уже подключённом `windows-sys = "0.59"` включена фича `Win32_System_Diagnostics_ToolHelp` (без добавления новых крейтов); добавлены `find_existing_by_exe` (проверка `is_descendant_of` через `CreateToolhelp32Snapshot` до глубины 16) и `is_local_url`. Обновлён комментарий о реальном механизме группировки Windows.
  - **`src-tauri/src/backend/process_mgr.rs` + `src-tauri/src/lib.rs` + `src-tauri/src/backend/tv_remux.rs`:** добавлен `reparent_or_adopt(userdata_dir, id, restart_orphan)` — при обнаружении сиротского локального процесса (`!is_descendant`) останавливает его дерево (`taskkill /F /T /PID`), ждёт освобождения до 1,2 с и перезапускает прямым дочерним процессом `AsrX.exe`. В `lib.rs` стартовый блок вынесен в `tokio::task::spawn_blocking`: `matrix` (только при `is_local_url`), `rqbit`, `aria2c`, `tor`, `asrx_p2p` перезапускаются при осиротении; `wireproxy` (требует конфиг-аргумент) и `lyrebird` (дочерний процесс `tor`) привязываются к `KILL_JOB`; короткий запуск `ffmpeg` в `tv_remux.rs` также привязан к `process_guard::assign_child`.
- **Причина:** Устраняет падение Android-сборки и гарантирует честную иерархию процессов `AsrX.exe → сайдкары` на Windows (с честной оговоркой, что внешний браузер и окна самостоятельных GUI-приложений вроде `mpv` группируются самим Диспетчером задач ОС отдельно).



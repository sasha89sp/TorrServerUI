# AGENTS.md — Регламент разработки TorrServerUI

## Роль и миссия
Мы создаём кроссплатформенное приложение **TorrServerUI** — портативный десктопный и мобильный клиент для TorrServer.

## Приоритет платформ и сборка
- Порядок реализации: **Windows x64 (portable)** → Android → Linux → macOS → iOS.
- Среда разработки: Google AI Studio Build → коммит в GitHub → автосборка GitHub Actions (на текущем этапе — Windows x64 portable `.exe`).
- Стек (параллельная миграция, ADR-104):
  - **Резервная текущая ветка (откат):** `Rust + Slint UI` (`crates/ui`, `crates/app`, существующие 5 workflow CI — не изменяются до завершения миграции).
  - **Целевая ветка (Этап 1 готов):** `Rust + Tauri v2` (`src-tauri/`) + `React + TypeScript + Vite` (`src/` — живой предпросмотр в Google AI Studio Build и единый фронтенд для Windows x64 portable, macOS DMG, Linux AppImage и будущего Tauri Mobile).
  - Авторизация RuTracker и обход Cloudflare в Tauri v2 выполняются через изолированное второе `WebviewWindow` (`open_rutracker_auth_window`) без отдельного `wry = "0.47"`.

## Жёсткие правила работы
1. **Лимит размера файла:** любой файл кода (`.rs`, `.slint`) строго до **400–500 строк**. При приближении к лимиту файл разбивается на подмодули заранее.
2. **Никаких заглушек и `TODO`:** каждый коммит должен компилироваться и содержать рабочую реализацию, а не пустые функции или `unimplemented!()`.
3. **Сверка перед правкой:** всегда читать актуальную версию файла перед изменением; не править код по памяти.
4. **Запрет молчаливых изменений:** не менять архитектуру слоёв (`ui` ← `app` → `core`, `infra`, `platform`) и не добавлять новые крейты в `Cargo.toml` без явного пояснения и фиксации в `DECISIONS.md`.
5. **Обязательные файлы в корне репозитория:**
   - `AGENTS.md` — этот регламент.
   - `SPEC.md` — функциональная спецификация модулей.
   - `ARCHITECTURE.md` — слои, потоки, БД, протоколы.
   - `DESIGN_SYSTEM.md` — визуальная документация и токены Slint.
   - `ATLAS.md` — только актуальная карта файлов (путь → назначение).
   - `DECISIONS.md` — журнал архитектурных решений (почему выбрано именно так).
   - `HANDOFF.yaml` — текущий статус, пройденные этапы и точный следующий шаг.
   - `BUGS.md` — известные баги и ограничения ОС.
   - `CHANGELOG.md` — единый источник истории версий (встраивается в бинарник через `include_str!` и отображается в UI).
6. **Правило завершения шага:** в конце каждого этапа обновлять `HANDOFF.yaml`, а при изменениях структуры или решений — `ATLAS.md`, `DECISIONS.md`, `CHANGELOG.md`. Если требование неоднозначно — задать вопрос, а не додумывать.
7. **Обязательное обновление инструкций и QA-чеклиста при релизе / изменении функций:** при выпуске любой новой версии (`Cargo.toml` / `CHANGELOG.md`) или добавлении/изменении пользовательского функционала разработчик **обязан** в том же коммите обновить:
   - `crates/ui/ui/components/about_guide_tab.slint` («О программе → Инструкция» для новичков и описания работы модулей);
   - `crates/app/src/qa_checklist.rs` («О программе → Чек-лист (QA)» — пошаговые сценарии проверки новых/изменённых функций);
   - `SPEC.md` и `CHANGELOG.md` (синхронное отражение изменений в пользовательской документации внутри сборки).
8. **Золотой стандарт оптимизации Slint (ADR-102 — компактный бинарник и минимум ОЗУ):**
   - **Ноль локальных `PopupWindow` (абсолютный запрет):** создавать `PopupWindow` внутри компонентов, строк и списков запрещено (`0` локальных экземпляров в `crates/ui/ui/`). Все селекты, меню полей ввода, контекстные меню (вкл. меню сообщений чата `BubbleMenuState`) и оверлеи рендерятся через единый слой (`shared_popups_overlay.slint` / `unified_table_v2_overlays.slint`).
   - **Разумный баланс `if` vs `visible`:** мелкие индикаторы/кнопки управляются через `visible` или `height: cond ? auto : 0px`; 17 списочных вкладок используют единый `UnifiedTableV2`; 14 подвкладок «Настроек» поэтапно сводятся к единому циклу `UiSettingsRow`.
   - **Единый `types.slint` без дублирования структур:** таблицы работают на универсальных `ArgusTableRowData`/`ArgusCellVal`/`ArgusColMeta`/`ArgusSummaryItem`; устаревшие специализированные row-структуры выводятся после стабилизации V2 без добавления новых дублей.
   - **Декораторы и ховер — строго на уровне строки, а не ячейки:** за ховер и клики отвечает один `TouchArea` на строку (`UiTableRow`), `DataCellV2` принимает лишь `row-hovered` (без градиентов и теней в ячейках — только плоская альфа-заливка).
   - **Профиль релизной сборки, рендерер и отчёт по размерам:** `torrserver-ui` собирается с `opt-level = 0`, `codegen-units = 16`, `debug = false` и лёгким `renderer-software`; в релизный чеклист и CI включается явный отчёт по размерам (`slint-build` МБ/время, `AsrX.exe` МБ, внешние сайдкары МБ).
9. **Обязательное повышение версии на `+0.01` при каждом push (Patch SemVer):**
   - Любой разработчик или агент перед каждым push / коммитом с изменениями в GitHub **обязан** повысить patch-версию на `1` (одну сотую): `1.5.1 → 1.5.2 → 1.5.3 → ...` (при достижении `x.y.99` → `x.(y+1).0` или по решению владельца).
   - Версия обновляется синхронно во всех следующих файлах Tauri v2:
     - `src-tauri/Cargo.toml` (`[workspace.package] version = "X.Y.Z"`);
     - `src-tauri/tauri.conf.json` (`"version": "X.Y.Z"`);
     - `src-tauri/tauri.android.conf.json` (`"version": "X.Y.Z"`);
     - `src-tauri/src/backend/mod.rs` (`user_agent("AsrX/X.Y.Z (Tauri v2)")`);
     - `CHANGELOG.md` (новый заголовок `## [X.Y.Z] - ГГГГ-ММ-ДД` с кратким списком изменений);
     - `HANDOFF.yaml` (`version: "X.Y.Z"`);
     - fallback-версии в UI: `src/App.tsx`, `src/components/BottomStatusBar.tsx`, `src/components/settings/AboutUpdatesPanel.tsx`, `src/api/tauriBridge.ts`.
   - `.github/workflows/build-tauri.yml` автоматически читает `version` из `src-tauri/tauri.conf.json` для тега релиза `vX.Y.Z-tauri.<run_number>`. Замороженные `crates/` не редактируются до завершения миграции (ADR-104).
10. **Обязательное единое логирование в «Реальный монитор» (Unified Observability Standard):**
    - Любая существующая и любая **новая** функция/кнопка/IPC-команда обязана писать трассу в единый «Реальный монитор» (`asrx://activity` + `UserData/Logs/activity-ring.jsonl` + ротируемый `torrserver-ui.log`), чтобы владелец мог прислать **один** выгруженный файл (`Единый лог (.txt)`) для полного разбора проблемы.
    - **Буфер и сохранение:** кольцевой буфер увеличен до **`10 000` событий** с автосохранением в `UserData/Logs/activity-ring.jsonl` (загрузка при старте, автоуплотнение при > 12 МБ, ротация `torrserver-ui.log` при > 8 МБ в `torrserver-ui.prev.log`). В таблице `DiagnosticsPanel` DOM-рендер ограничен порциями по 250 строк («Показать ещё / Все»).
    - **Что обязательно сохраняется:**
      - **UI (`src/utils/activityLogger.ts`):** нажатия кнопок/интерактивных элементов (`data-log-action`, `aria-label`, текст), запуск/успех/ошибка действий (`logUiAction` / `traceAsyncAction` с `trace_id` и `duration_ms`), глобальные ошибки JS (`window.onerror`), `unhandledrejection`, ошибки `<audio>`/`<video>` и откаты плееров (`mpv → WebAudio`).
      - **Backend (`src-tauri/src/backend/activity.rs`):** старт/стоп/перезапуск/ошибки сайдкаров (`amnezia-box` + хвост `amnezia-box-check.log`, `tor` + хвост `tor.log`, `NEWNYM`, `MatriX`, `rqbit`, `aria2c`, `mpv`), проверки внешнего IP и прокси, все IPC-команды `VPN/Tor`, `LibreGet`, `Hum`, `Музыка` (резолв, чарты, поиск, Play), `WebDAV`, `Обновление`, `БД`, `Диагностика`.
    - **Обязательная санитизация секретов:** `sanitize_log_text` (Rust) и `sanitizeClientLogText` (TS) маскируют `PrivateKey`, `PreSharedKey`, пароли, `cookie`/`set-cookie`, токены, `Authorization`/`Bearer` и длинные `vpn://`, `vless://`, `vmess://`, `trojan://`, `ss://`, `hy2://` URI до записи на диск и в UI.
    - **Единый экспорт:** команда `export_unified_log_bundle` («Диагностика → Единый лог (.txt)») собирает в один файл метрики системы/процессов, автопроверку, все до `10 000` событий монитора и хвосты `amnezia-box-check.log`, `amnezia-box.log`, `tor.log`, `crash.log`, `torrserver-ui.log`.
    - **Для всех будущих PR/правок:** добавляя новый `#[tauri::command]` (кроме лёгких read-only геттеров/поллинга) или пользовательскую кнопку действия с побочным эффектом, разработчик обязан вызвать `emit_activity` / `emit_activity_detailed` (с ошибками и длительностью `duration_ms`) и, если действие инициирует многошаговый сценарий, `logUiAction` / `traceAsyncAction` на фронте.

## Потоки и качество
- Главный UI-поток Slint **никогда** не выполняет дисковый I/O, SQLite-запросы или сетевые вызовы.
- Все тяжёлые операции выполняются в фоновом рантайме `tokio` с явными таймаутами; обновления UI передаются только через `slint::invoke_from_event_loop`.
- Пользователю показывается понятное локализованное сообщение об ошибке; техническая трассировка записывается в `UserData/Logs/torrserver-ui.log`.

## Последние зафиксированные изменения (2026-12-24, `6cc56c5` → `249adaf`)
> Подробный журнал всегда синхронизируется в `HANDOFF.yaml`, `CHANGELOG.md` и `ATLAS.md` при каждом значимом коммите.
- **`6cc56c5` (CPU / сортировка / SQLite):** добавлен `src-tauri/src/backend/telemetry.rs` (опрос 5 с, кэш `rqbit` 15/5 с, кэш ревизий 15 с), ограничен N+1 опрос `rqbit` до 20, увеличены интервалы в `App.tsx`/`CommunityView.tsx`; `handleChangeReleasePlaylist` сохраняет `tableStore` (`saveTableTabs`), убрана ложная перезапись `sort_mode` на `'new'`, `finished_at = 0` для незавершённых; `wal_checkpoint(PASSIVE)` в `db_playlists.rs` и явный путь `app_data.db` при fallback SQLite в память (`lib.rs`).
- **`59aaa7c` (Зона 2 / статус-бар):** в `LeftSidebar.tsx` аккордеон `Питание / ОЗУ` свёрнут по умолчанию, выровнен правый слот иконок (`38 px`), добавлен `<select>` цели `Win Прокси` (`AWG :10810` / `Tor :10809`) и индикатор `copy → check`; в `BottomStatusBar.tsx` живой `appVersion` и подпись `пинг <N> мс`; в `App.tsx` переименован `MatriX Web`, честные `amber`-статусы loopback и `WebDAV` (`лок. rev. N`, `muted`).
- **`1214e8a` (Музыка «Моя волна»):** `fetch_charts_with_fallback` в `commands_music.rs` (автооткат с Deezer/Apple RSS на 9 провайдеров + iTunes RU), браузерный `User-Agent` для `Hitmotop`/`Sefon`/`Drivemusic`, честная проброска ошибок в `tauriBridge.getMusicRows()` и автозагрузка с тостом в `App.tsx`.
- **`eeba450` (Android APK):** в `build-tauri.yml` заменён устаревший `android:extractNativeLibs="true"` на `packaging { jniLibs { useLegacyPackaging = true } }` в `build.gradle.kts` (AGP 9 / Gradle 9.9).
- **`2a0a3ea` (Windows Диспетчер задач):** включён `restart_orphan = true` для `wireproxy` и `lyrebird` в `src-tauri/src/lib.rs` (все 7 фоновых сайдкаров под `> AsrX`).
- **`249adaf` (UnifiedTableV2):** сохранён исходный индекс `origIdx` при сортировке по `#`, добавлен clamp `scrollTop` при смене списка, `Math.max(8, ...)` в `TableContextMenu.tsx` и единицы `МБ/с` в `TableCellRenderer.tsx`.
- **Фикс ширины столбцов при сортировке (`UnifiedTableV2.tsx`, `argus-table.css`, `3d04654` / `b11547c`):** убран `width: max-content`, добавлен гибкий spacer `<col className="vt-spacer-col" />` перед `⚙` (`max-width: 34px`), inline `minWidth` + живое обновление `tableRef.style.minWidth` при ресайзе и `minWidth: 0` на тексте заголовка — ширины столбцов зафиксированы при сортировке.
- **Подробная диагностика и Live-профайлер дерева процессов (`diagnostics_procs.rs`, `diagnostics.rs`, `stage3.ts`, `DiagnosticsPanel.tsx`):** добавлен полный обход дерева процессов `AsrX` (включая все `msedgewebview2.exe` и сайдкары: `PID`, `PPID`, `Роль`, `CPU %`, `RAM МБ`, `Вирт. МБ`, `Статус`), суммарные `total_cpu_pct`/`total_ram_mb` и память ОС, сортировка `RAM`/`CPU`/`PID`, история последних 40 замеров в `localStorage` со спарклайнами и пиками CPU/RAM, выгрузка дерева в отчёт Markdown/JSON/AI-снимок; обновление 2.5 с работает только при открытой вкладке «Диагностика».
- **Встроенный браузер по умолчанию + настройка режима (`commands.rs`, `lib.rs`, `tauriBridge.ts`, `SettingsView.tsx`):** добавлена IPC-команда `open_in_app_browser` (окно `asrx-browser` `WebviewWindow` с переиспользованием и `navigate`), в «Настройки → Система» добавлен выбор **«Открытие ссылок и трейлеров»** (`Встроенный браузер (WebView)` по умолчанию / `Внешний браузер (Chrome / ОС)`), с автооткатом на системный браузер при ошибке.

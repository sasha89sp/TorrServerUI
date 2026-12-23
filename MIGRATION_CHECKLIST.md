# Чек-лист переключения AsrX: Slint → Tauri v2

Документ фиксирует готовность параллельной ветки **Rust + Tauri v2 + React/TypeScript** (`src-tauri/` + `src/`) к замене основного клиента **Rust + Slint** (`crates/ui/`).

---

## 1. Статус параллельной миграции

| Этап | ADR | Содержание | Статус |
| --- | --- | --- | --- |
| Этап 1 | ADR-104 | Каркас Argus Studio Standard, Icon Studio v2.0, изолированный `src-tauri/`, portable `UserData/`, CI `build-tauri.yml` | Готово |
| Этап 2 | ADR-105 | `UnifiedTableV2` (138 колонок, виртуализация, D&D, ресайз, мульти-сортировка, `groupBy`, `1000 строк`), `UnifiedHeader`, `HeaderStatusBar` (26 метрик), `CommunityView` | Готово |
| Этап 3 | ADR-106 | Нативный бэкенд `src-tauri/src/backend/`: SQLite WAL, MatriX HTTP + `sysinfo` телеметрия, JacRed, Sidecar Hub, WebDAV `PROPFIND`, снимки, `.zip`, `torrserver-ui.log` | Готово |
| Этап 4 | ADR-107 | `ProcessManager` (Запуск/Стоп + PID-маркеры + автозавершение на выходе), проверка релизов GitHub, отчёт размеров в CI, интерактивный QA-чеклист | Готово |

---

## 2. Таблица паритета Slint → Tauri v2

| Подсистема | Slint (`crates/ui`) | Tauri v2 (`src-tauri` + `src`) | Примечание |
| --- | --- | --- | --- |
| Портативный `UserData/` | Да | Да | Рядом с `AsrX.exe`; fallback на `app_data_dir()` для macOS/Linux |
| Иконка AsrX + трей + Rescue | Да | Да | `asrx_icon_engine` + `TrayIconBuilder` + `asrx://rescue-layout` |
| Единая таблица (138 колонок) | Да | Да | Виртуализация, D&D, циановый ресайз, мульти-сортировка, Undo 6 с |
| Шапка (15 виджетов) и сводка (26) | Да | Да | `ResizeObserver` + меню `Ещё ▾` + warning #9 о диске |
| Настройки (14 подвкладок) | Да | Да | Единый 3-колоночный стандарт, живой поиск, капсулы |
| SQLite WAL (`app_data.db`) | Да | Да | Заметки, флаги, история, сообщения P2P-чата |
| TorrServer MatriX | Да | Да | `/echo`, список/добавление/удаление, `/stream` URL |
| Поиск JacRed + очистка имён | Да | Да | Переиспользует `torrserver_core::clean_media_title` |
| Sidecar Hub | Да | Да | Инспекция 10 бинарников, запуск/стоп 6 демонов, PID, `stop_all` при выходе |
| Автообновление (GitHub Releases) | Да | Да (проверка + ссылка) | Сравнение semver + подбор `.zip`/`.dmg`/`.AppImage` под ОС |
| WebDAV проверка (`PROPFIND`) | Да | Да | HTTP-код и задержка; E2EE sync добавляется после cutover при необходимости |
| Профиль `.zip` и снимки (до 5) | Да | Да | Без секретов, атомарная запись в `UserData/Backups/` |
| RuTracker WebView2 auth | Да (`wry`) | Да (`WebviewWindowBuilder`) | Изолированное окно без конфликтов версий `wry`/`tao` |
| Android / iOS | Да (Android) | Планируется отдельно | На текущем этапе фокус — Windows x64, macOS, Linux |

---

## 3. Проверка в GitHub Actions (перед переключением)

1. Открыть вкладку **Actions → Build Tauri v2 (Parallel Preview)**.
2. Запустить `workflow_dispatch` с `platforms: all`.
3. Убедиться, что все 3 джобы зелёные:
   - `build-windows-portable` → `AsrX-tauri-windows-x64.exe` и `AsrX-tauri-windows-x64-portable.zip`
   - `build-macos` → `.dmg`
   - `build-linux` → `.AppImage`
4. Проверить раздел **Summary** каждого запуска — таблица **Tauri v2 Size Report** (`AsrX.exe`, архив, `dist/`).
5. Скачать портативный Windows-архив, положить рядом проверенные сайдкары (`TorrServer-windows-amd64.exe`, `mpv.exe`, `rqbit.exe`, `aria2c.exe`, `tor.exe`, `wireproxy.exe`, `asrx-p2p.exe`) и пройти 6 пунктов в **Настройки → О программе → Чек-лист проверки Tauri v2 (QA)**.

---

## 4. Критерии переключения релизов (Cutover)

Переключение `release.yml` со Slint на Tauri v2 выполняется **только** когда подтверждено всё ниже:

- [ ] Зелёная сборка `build-tauri.yml` на Windows x64, macOS и Linux.
- [ ] Портативный `AsrX.exe` запускается без ошибок, создаёт `UserData/` и корректно закрывает все запущенные сайдкары (нет зомби-процессов в Диспетчере задач).
- [ ] Пройдены все 6 пунктов встроенного QA-чеклиста на реальном Windows x64.
- [ ] Подтверждена стабильность прокрутки `UnifiedTableV2` на 1 000 строках, перетаскивания колонок и сохранения `table_v2_tabs.json` / `header_config.json`.
- [ ] Зафиксировано решение пользователя о переносе автоматического релизного тега и сохранении/архивации Slint-workflow.

---

## 5. План безопасного отката (Rollback)

На протяжении всей параллельной миграции:

- Корневой `Cargo.toml`, каталог `crates/*` и 5 существующих Slint `.github/workflows/*.yml` **не модифицированы**.
- При любой критической регрессии в Tauri v2 достаточно:
  1. Продолжить выпуск релизов из существующих Slint-workflow (`release.yml` / `build-windows.yml`).
  2. Отключить триггер `push` в `.github/workflows/build-tauri.yml` (оставив `workflow_dispatch`), чтобы не тратить минуты CI.
  3. Сохранить `UserData/` — файлы конфигурации и SQLite остаются полностью переносимыми.

# Changelog — AsrX

Все заметные изменения проекта фиксируются в этом файле. Содержимое встраивается в бинарники `AsrX` через `include_str!` и отображается на экране «О программе».

## [1.7.49] - 2027-01-02
- **Фикс `отдано hash=1` в `/api/lampa-timelines { recent: true }` (`db_lampa_sync.rs`):**
  - Проверка `clean_hashes.is_empty()` вынесена до цикла по `asrx_media_state` (с дедупом `HashSet`, до 80 хэшей) — теперь предзагрузка на Android получает всю недавнюю историю и серии, а не только первую строку.
- **Хуки Android APK, надёжный `fetch keepalive` и диагностика мостов (`lampa_sync_js.rs` v1.8.8, `lan_bridge_playback.rs`):**
  - `play_hook`, `android_hook`, `torrent_file` и `external` переведены с `sendBeacon(application/json)` на `fetch(..., { keepalive: true })` (исправляет тихое отбрасывание запросов в кросс-доменном Android WebView).
  - Добавлены безопасные обёртки вокруг `Lampa.Android` (`openPlayer`, `openTorrent`, `play`, `open`) и подписка на `Lampa.Listener.follow('torrent_file', ...)`, а `installPlayerPlayHook()` перепроверяет `__asrxFn` и автоматически перевешивается при замене функции.
  - `/api/lampa-ping` теперь логирует наличие и состояние мостов (`hp`, `wp`, `wt`, `L.Android`, `w.Android`, `L.Torserver`), чтобы в Мониторе сразу был виден реальный путь запуска плеера в Android APK.
- **Фильтр субтитров в `record_stream_hit_from_query` (`lan_bridge_playback.rs`):**
  - Запросы `.srt`/`.smi`/`.sami`/`.ssa`/`.ass`/`.srr`/`.idx`/`.sub`/`.mpl`/`.txt`/`.vtt`/`.sup` больше не попадают в `LAN stream hit` и не создают фоновые записи `stream_db`.
- **Версия и документация (`1.7.48 → 1.7.49`):** обновлены все файлы Rule 9, `LampaSyncGuideCard.tsx`, `AboutUpdatesPanel.tsx`, `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.48] - 2027-01-02
- **Точное соотношение `2/3 + 1/3` у split-кнопки Play (`argus-table.css`):**
  - `.vt-play-split` переведена на `display: inline-grid; grid-template-columns: 2fr 1fr` (`min-width: 72px` в режиме `has-meta`) — раскрывающаяся стрелка `▾` теперь всегда ровно `1/3` ширины кнопки.
- **Новый формат виджета VPN: левая `1/3` меню + правая `2/3` график (`VpnTrafficWidget.tsx`, `ModuleVpnToggle.tsx`, `argus-layout.css`, `module_vpn.rs`):**
  - **Левая `1/3` (`VPN · Авто/Прямое/VPN ▾`)** открывает меню с кнопкой **«Включить / Выключить VPN»** и выбором 3 режимов маршрута вкладки (**`Авто`**, **`Прямое`**, **`VPN`**) через новый `setMode` в `useModuleVpnRoute`.
  - **Правая `2/3`** — график скорости и трафика; клик открывает окно статистики и счётчиков VPN (работает и в компактном `slim`-режиме).
  - В `module_vpn.rs` уточнено предупреждение при выключенном VPN в строгом режиме: *«VPN выключен — прямой доступ заблокирован»*.
- **Версия и документация (`1.7.47 → 1.7.48`):** обновлены все файлы Rule 9, `AboutUpdatesPanel.tsx`, `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.47] - 2027-01-02
- **Предзагрузка `recent: true` и синхронный хук `Lampa.Player.play` для Android (`lampa_sync_js.rs` v1.8.7, `lan_bridge_playback.rs`):**
  - На старте, при подключении и при возврате в окно (`visibilitychange`/`focus`) плагин подгружает `POST /api/lampa-timelines { recent: true }` в память (`recentCache`).
  - Добавлена обёртка `installPlayerPlayHook()` вокруг `Lampa.Player.play`: прямо перед запуском внешнего Android-плеера (`Vimu`/`MX`/`Nova`) синхронно регистрирует `lastStartedMeta` и подставляет сохранённую позицию в `d.timeline` и `Lampa.Timeline`, чтобы плеер стартовал с нужной секунды вместо `00:00` (и не затирал прогресс).
  - В «Реальный монитор» добавлено ключевое событие `ev=play_hook` с `seek(inj=...s,has_tl=0|1)`.
- **Убран спам `DLNA Browse` в Мониторе (`dlna_labels.rs`):**
  - Для папок `torrent:*` с `marked == 0` записи больше не пишутся (убраны 140+ лишних строк при фоновой индексации Vimu UPnP).
- **Версия и документация (`1.7.46 → 1.7.47`):** обновлены все файлы Rule 9, `LampaSyncGuideCard.tsx`, `AboutUpdatesPanel.tsx` (+ QA-сценарий `android_play_hook_dlna_quiet_v1747`), `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.46] - 2027-01-02
- **Увеличена правая часть раскрывающейся кнопки Play до `~1/3` (`argus-table.css`):**
  - Пропорция split-кнопки `act_play` переведена на `2/3` (`▶`) и `1/3` (`▾`, `min-width: 15–20 px`, стрелка `11 px`, удобнее нажимать мышью и пальцем).
- **График VPN в верхней панели разделён на 3 кликабельные части (`VpnTrafficWidget.tsx`, `ModuleVpnToggle.tsx`, `HeaderStatusBar.tsx`, `App.tsx`, `argus-layout.css`):**
  - График скорости продолжает занимать **всю** ширину карточки, а поверх него работают 3 зоны (`1/3` каждая, в т.ч. в компактном `slim`-режиме):
    - **левая 1/3** — включить/выключить VPN (`amnezia-box`);
    - **средняя 1/3** — переключить режим маршрута текущей вкладки (`Авто → VPN → Прямое`, через общий хук `useModuleVpnRoute`);
    - **правая 1/3** — открыть окно счётчиков трафика, профилей и сайтов VPN.
- **Версия и документация (`1.7.45 → 1.7.46`):** обновлены все файлы Rule 9, `AboutUpdatesPanel.tsx` (+ QA-сценарий `vpn_tri_zone_chart_v1746`), `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.45] - 2027-01-02
- **Фикс ошибки TypeScript (`TS2552` в `src/App.tsx`):** заменён несуществующий вызов `setTabSearchQuery(curTab, '')` на обновление `setTabSearchQueries`.
- **Разделённая кнопка Play в таблице (`TableCellRenderer.tsx`, `UnifiedTableV2.tsx`, `argus-table.css`):**
  - Для сериалов и записей с сохранённой позицией кнопка `act_play` оформлена как split-кнопка (по аналогии с виджетом плейлистов): **левая часть** (`▶`) сразу запускает воспроизведение с последней серии/позиции, **правая часть** (`▾`) открывает меню выбора серий / запуска сначала.
- **Версия и документация (`1.7.44 → 1.7.45`):** обновлены все файлы Rule 9, `AboutUpdatesPanel.tsx` (+ QA-сценарий `split_play_button_v1745`), `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.44] - 2027-01-02
- **Автоочистка поля поиска во всех вкладках после нажатия «Найти» / Enter (`App.tsx`, `HumView.tsx`, `LibreGetView.tsx`):**
  - После отправки текстового запроса во всех окнах поиска (`Фильмы`, `Офлайн загрузки`, `Музыка`, `История`, `Корзина`, `Hum`, `LibreGet` в режиме поиска) текст автоматически сбрасывается из поля ввода — запрос сохраняется в выпадающей истории и в заголовке результатов.
  - Вставка `magnet:` / `http(s)://` URL для скачивания в `LibreGet` и добавление торрента не сбрасываются преждевременно.
- **Версия и документация (`1.7.43 → 1.7.44`):** обновлены все файлы Rule 9, `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.43] - 2027-01-02
- **Фоновое автообновление списка ТВ при открытии поповера «На ТВ» (`TvQuickPopover.tsx`):**
  - При каждом открытии поповера (если с прошлого поиска прошло `>= 45 с`) запускается тихий фоновый `discoverAllTvs(2400)` без сброса текущего выбранного ТВ; найденные устройства обновляют словарь кэша (`saveCachedDlnaTv`) и объединяются со спящими/ранее сохранёнными ТВ.
  - В «Реальный монитор» пишутся события `Автообновление ТВ (поповер)` и `Автообновление ТВ: найдено N`.
- **Версия и документация (`1.7.42 → 1.7.43`):** обновлены все файлы Rule 9, `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.42] - 2027-01-02
- **Фикс рекурсии `Lampa.PlayerVideo.to()` и ожидания `avplay:IDLE` на Samsung (`lampa_sync_js.rs` v1.8.6):**
  - Добавлен флаг `pendingSeekBusy` (в `try ... finally`) вокруг `Lampa.PlayerVideo.to()`/`avplay.seekTo()` — устраняет мгновенное выгорание всех 12 попыток за `0.75 с` при синхронных событиях `play`/`playing`/`timeupdate`.
  - Пока `avplay` в состоянии `IDLE`/`NONE` с `pos=0 && dur=0`, попытки `triesLeft` не тратятся; окно ожидания увеличено `25 → 45 с`.
- **Сохранение `(1/20)` в `resume_text` при пустых `LAN stream hit` (`db_media_pos.rs`):**
  - При `!incoming_has_pos && !switching_episode && input.total_episodes <= 1` сохраняется существующий `prev_resume_text`, убирая подмену `(1/20)` на `(1/7)` в логах `approx_blocked`.
- **Версия и документация (`1.7.41 → 1.7.42`):** обновлены все файлы Rule 9, `LampaSyncGuideCard.tsx`, `AboutUpdatesPanel.tsx`, `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.41] - 2027-01-02
- **Фикс ошибки компиляции Rust (`E0597` в `dlna_labels.rs`, `1.7.40 → 1.7.41`):**
  - В `has_column` результат `rows.flatten().any(...)` вынесен в локальную переменную `found` перед возвратом, чтобы временный итератор освобождался до `stmt`.
  - В комментарии `dlna_labels.rs` и QA-сценарии `dlna_browse_labels_v1739` уточнено `Vimu / Nova`.

## [1.7.40] - 2027-01-02
- **Фикс гонки `seek_fail` на Samsung Tizen и защита от сброса прогресса (`lampa_sync_js.rs`, `lan_bridge_playback.rs`):**
  - В `lampa-sync.js v1.8.5` устранён параллельный перезапуск `attemptPendingSeek()` (`pendingSeekTimer`): 12 попыток больше не сгорают за `0.67 с` до буферизации видео; ожидание готовности увеличено до `25 с`.
  - Во время активного `pendingSeek` пассивные тики (`pv_time`/`timeupdate`/`poll`) не отправляются, а после `seek_fail` на `60 с` включается `seekFailGuard` (не позволяет первым `00:21` перезаписать сохранённый стоп `07:14`, сбрасывается при ручном `seeked`).
  - В `seek_fail` добавлена диагностика `diag_seek_info` (`engine`, `av`, `pos`, `target`, `tries`), которая отображается в «Реальном мониторе» как `seek(...)`.
- **Дедуп `pv_pause` и корректный `resume_text` при `approx_blocked` (`lampa_sync_js.rs`, `db_media_pos.rs`):**
  - Повторные события `pause`/`pv_pause` с той же `(hash, ep, pos)` в пределах `3 с` отбрасываются (вместо 5 одинаковых строк за 0.9 с).
  - В `db_media_pos.rs` при `stale_ignored || approx_blocked` сохраняется существующий `prev_resume_text` (исправляет `(1/7)` вместо `(1/20)` в логе `approx_blocked`).
- **Версия и документация (`1.7.39 → 1.7.40`):** обновлены все файлы Rule 9, `LampaSyncGuideCard.tsx`, `AboutUpdatesPanel.tsx` (+ QA-сценарий `samsung_seek_lock_v1740`), `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.39] - 2027-01-02
- **Метки прогресса и просмотренного в UPnP/DLNA Browse (`dlna_labels.rs`, `dlna_server.rs`, `mod.rs`):**
  - Новый модуль `dlna_labels.rs` (read-only SQLite с проверкой `PRAGMA table_info`) добавляет в `AsrX LAN → Библиотека MatriX` визуальные метки из `asrx_media_state` и `asrx_episode_progress`: `✓` для просмотренных, `[MM:SS]` или `[~NN%]` для начатых фильмов и серий, `[<позиция> · ✓X/Y]` / `[✓ X/Y]` для папок сериалов.
  - В «Реальный монитор» добавлено троттлированное событие `DLNA Browse: метки прогресса` (`отмечено X/Y`).
- **Версия и документация (`1.7.38 → 1.7.39`):** обновлены все файлы Rule 9, `ATLAS.md`, `SPEC.md`, `AboutUpdatesPanel.tsx` (+ QA-сценарий `dlna_browse_labels_v1739`), `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.38] - 2027-01-02
- **Защита от ложных `~95%` и шторма `close`-записей Nova Video Player (`lan_bridge_playback.rs`, `lan_axum_helpers.rs`):**
  - В `coalesce_stream_session` игнорируются хвостовые Range-пробы (`start_byte >= 90%` при `bytes_sent < 16 МБ`), а в `lan_axum_helpers.rs` запрещён скачок в `>=85%`/`~95%` без реально переданных `>=75%` байт (при сессии `<180 с`); добавлен троттлинг `should_save_coalesced_close` (`20 с` между записями), убирающий шторм из 10 одинаковых `~95%` событий.
- **Устранён бесконечный цикл `400 invalid_json` и расширен пинг (`lan_bridge_playback.rs`, `lampa_sync_js.rs`):**
  - В `POST /api/playback-position` добавлена нормализация `null`/float/строковых чисел и полный лог ошибки `serde_json` (с телом до `400` символов).
  - В `lampa-sync.js v1.8.4` очередь `flushQueue` удаляет записи при ответе `400`/`422` (не повторяет вечно каждые 45 с), а `GET /api/lampa-ping` дополнительно передаёт `player_iptv` (`pi`), `player_inner` (`pin`), `player_nw` (`pnw`) и `player_torrent` (`pt`).
- **Убран спам `WARN HTTP 400` на поиск субтитров (`lan_axum_helpers.rs`):**
  - Запросы отсутствующих файлов субтитров (`.srt`, `.smi`, `.sami`, `.ssa`, `.ass`, `.srr`, `.idx`, `.sub`, `.mpl`, `.txt`, `.vtt`, `.sup`) тихо возвращают `404 Not Found` без `WARN` в «Реальном мониторе».
- **Версия и документация (`1.7.37 → 1.7.38`):** обновлены все файлы Rule 9, `LampaSyncGuideCard.tsx`, `AboutUpdatesPanel.tsx` (+ QA-сценарий `nova_tail_queue_sub_v1738`), `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.37] - 2027-01-02
- **Фикс ошибки TypeScript (`TS18047` в `src/App.tsx`, `1.7.36 → 1.7.37`):** добавлена проверка `if (!saved)` перед чтением полей `SaveMediaPositionResult | null` в `flushPos` при закрытии `mpv`/`vlc` (с предупреждением в «Реальный монитор»).

## [1.7.36] - 2027-01-02
- **Lampa Sync v1.8.3: защита от отката на `destroy` Samsung Tizen и пинг плагина (`lampa_sync_js.rs`, `lan_routes_lampa.rs`, `lan_bridge.rs`, `lan_bridge_playback.rs`):**
  - В `lampa-sync.js v1.8.3` сохраняется последняя корректная позиция (`lastGoodPos`/`lastGoodAt`); при `destroy` / `visibilitychange` / `pagehide` игнорируется внезапный сброс `avplay.getCurrentTime()` вниз (метка `teardown_guard` в «Реальном мониторе»).
  - Добавлен диагностический эндпоинт `GET /api/lampa-ping`: сразу после загрузки плагина в «Реальном мониторе» видны `plugin_ver`, платформа (`plat`), `player`, `player_android` и `torrserver_use_link`.
  - Элементы офлайн-очереди в `flushQueue` помечаются `from_queue: true` (ES5-совместимо), чтобы сервер не переписывал реальные отметки времени накопленных офлайн-событий.
- **Компенсация расхождения часов ТВ (clock skew) и склейка сессий Android VLC (`lan_bridge_playback.rs`, `lan_axum_helpers.rs`):**
  - В `POST /api/playback-position` для живых запросов (`!from_queue`) при расхождении часов клиента с ПК > `15 с` подставляется серверное время `now_ms` (в лог пишется `skew=±Ns→server_ts`).
  - Добавлена склейка повторных `/stream`-соединений по ключу `hash|peer_ip|ep_idx` в пределах `90 с` (`coalesce_stream_session`): накопленные время и байты учитывают обе части сессии VLC (с `max_end_byte`), вместо сброса как `короткий просмотр`.
- **Лог закрытия `mpv` и быстрый старт `restore_missing_playlist_torrents` (`App.tsx`, `playlist_restore.rs`):**
  - При закрытии `mpv`/`vlc` в `startTrackedPolling` явно логируется результат сохранения финальной позиции (`Сохранена позиция при закрытии` / `stale_ignored` / `approx_blocked` / ошибка).
  - В `playlist_restore.rs` таймаут запроса уменьшен `5 → 3 с`, на `404`/`410` пропускаются лишние прокси для того же источника, добавлен общий лимит `6 с` на хэш, логируется истечение кеша промахов и атомарная запись `restore_miss.json` с отловом ошибок.
- **Версия и документация (`1.7.35 → 1.7.36`):** синхронно обновлены все файлы Rule 9 (вкл. устаревший `1.6.96` в `src/api/tauriBridge.ts`), `LampaSyncGuideCard.tsx`, `AboutUpdatesPanel.tsx` (+ QA-сценарий `lampa_tizen_skew_vlc_v1736`), `SPEC.md`, `CHANGELOG.md` и `HANDOFF.yaml`.

## [1.7.35] - 2027-01-02
- **Исправление сборки Rust (`matrix_lifecycle.rs`, `1.7.34 → 1.7.35`):**
  - Исправлен `match` результата `process_mgr.stop(..., "matrix")` в `tick_matrix_lifecycle`: вместо `Ok(())` обрабатывается `Ok(stopped: bool)` (с выводом `stopped={stopped}` в «Реальный монитор»).
  - Версия сборки обновлена до `1.7.35`.

## [1.7.34] - 2027-01-02
- **Опциональное энергосбережение, пробуждение и автосброс RAM-кэша MatriX (`matrix_lifecycle.rs`, `matrix_ensure.rs`, `settings_modules.rs`, `MatrixPlayersPanel.tsx`):**
  - Все 3 функции добавлены как **необязательные опции** в `Настройки → Движок MatriX и Плееры` (по умолчанию выключены, поведение как раньше):
    - **Автоостановка MatriX в простое (`idle_autostop_mins`: Выкл / 15 / 30 / 60 мин):** останавливает локальный процесс MatriX при полном отсутствии активных стримов (`LanStreamActiveGuard` + HLS), подключённого mpv/VLC, пиров/скорости MatriX и недавних обращений Lampa — в том числе когда окно свёрнуто в трей; LAN-мост `:8091` остаётся в работе. При выборе интервала автоматически включается опция пробуждения с ТВ/Lampa (с возможностью переключить её отдельно).
    - **Пробуждать MatriX по запросу Lampa / ТВ (`wake_on_lan_request`):** single-flight автозапуск локального MatriX с ожиданием `/echo` при обращении Lampa / LAN-моста (`POST /torrents`, `/stream*`, `/play/*`, `/all.m3u`, `/tv-remux/*`, `/api/hls/start` и `DLNA Browse`), не затрагивая фоновые опросы `device.xml`/SSDP.
    - **Автосброс RAM-кэша MatriX после просмотра (`auto_drop_cache_after_stream`):** через ~60 с после завершения стрима или плеера вызывает `/cache drop`, освобождая кольцевой буфер ОЗУ без остановки MatriX.
- **Документация, QA и версия (`AboutUpdatesPanel.tsx`, `ATLAS.md`, `1.7.33 → 1.7.34`):**
  - Обновлены «Инструкция», QA-сценарий (`matrix_eco_wake_cache_v1734`), `ATLAS.md`, `HANDOFF.yaml` и версия сборки `1.7.34`.

## [1.7.33] - 2027-01-02
- **Samsung Player Tizen (`avplay`) автопродолжение и двусторонний синк в Lampa Sync v1.8.2 (`lampa_sync_js.rs`, `lan_bridge_playback.rs`):**
  - В `lampa-sync.js v1.8.2` исправлен «ложный seek» на **Samsung Player Tizen**: вместо слепого вызова `Lampa.PlayerVideo.to()` при отсутствии HTML5 `<video>`, плагин дожидается готовности плеера (`Lampa.PlayerVideo.listener` `canplay`/`loadeddata`/`play`/`playing` или `webapis.avplay.getState() === 'READY'|'PLAYING'|'PAUSED'` или `duration > 0`), использует `webapis.avplay.seekTo` как резерв и показывает уведомление `AsrX: продолжено с MM:SS` **только после фактической проверки смещения часов плеера** (с событиями `seek_ok` / `seek_fail` в «Реальном мониторе»).
  - Подключены события **`Lampa.PlayerVideo.listener`** (`timeupdate`/`pause`/`seeked`/`ended`) и фоновый опрос каждые **8 с** (`readPlayerClock()` с чтением `webapis.avplay.getCurrentTime()`), а также поиск имени файла серии по массиву `d.playlist` — теперь прогресс с Samsung Tizen стабильно возвращается в AsrX и на Android TV.
- **Точная диагностика перезапуска Android Lampa APK и улучшенный потоковый прогресс VLC (`lan_bridge_playback.rs`, `lan_axum_helpers.rs`, `db_media_pos.rs`, `db_episodes.rs`):**
  - Статус загрузки плагина `/s` теперь проверяется **в рамках текущей сессии сервера** (`session_plugin_ips`), а не по старой записи в SQLite: если на Android TV в Lampa APK добавили `/s`, но не перезапустили приложение полностью, «Реальный монитор» сразу предупреждает о старом кэше APK.
  - Порог серверного сохранения примерного прогресса `~%` для потоков VLC снижен с `20с / 12 МБ` до **`15с / 6 МБ`** (тики каждые 20 с), короткие закрытия (`≥3с` и `≥512 КБ`) и удержание `approx` логируются в «Реальный монитор» без молчаливых пропусков.
  - Разрешено продвижение примерного прогресса VLC (`is_exact=false`) поверх более старой точной паузы (например, с `01:22` в `mpv`), если просмотр ушёл существенно дальше (`+15%` при известной длительности, `≥25%` при неизвестной и давнем стопе `<5 мин`) или досмотрен `≥92%` (автоотметка серии/фильма просмотренным).
- **UI, Инструкция и Версия (`LampaSyncGuideCard.tsx`, `AboutUpdatesPanel.tsx`, `1.7.32 → 1.7.33`):**
  - В карточке Lampa ТВ и «Инструкции» обновлена версия плагина (`v1.8.2`) и выделено обязательное полное закрытие/перезапуск Lampa APK после установки `/s`; добавлен QA-сценарий проверки Tizen AVPlay и сессионного `/s`; версия `1.7.33` синхронизирована во всех файлах проекта и `HANDOFF.yaml`.

## [1.7.32] - 2027-01-02
- **Серверный учёт прогресса потоков Android VLC + Lampa Sync v1.8.1 (`lan_axum_helpers.rs`, `lan_routes_media.rs`, `lan_bridge_playback.rs`, `lan_routes_lampa.rs`, `lampa_sync_js.rs`, `db_lampa_sync.rs`, `db_media_pos.rs`, `db_episodes.rs`):**
  - В реверс-прокси `proxy_matrix_stream_response` добавлен живой подсчёт прочитанных байт для непрерывных потоков `200 OK` и `206` (включая **Android VLC** с `range=false`): после `≥ 20 с` и `≥ 12 МБ` сохраняется примерный прогресс `~NN%` каждые 25 с и при закрытии плеера (а при досмотре `≥ 92%` за `≥ 45 с` серия/фильм отмечается просмотренной); распознавание `VLC / LibVLC / Kodi / BubbleUPnP` в `detect_client_label`.
  - Для `/s`, `/l.js`, `/lampa-sync.js`, `/go`, `/setup` и JSON API (`/api/*`, `/viewed`, `/torrents`) добавлены заголовки `Cache-Control: no-store, no-cache, must-revalidate` (TV-браузеры не используют устаревший кэш скрипта).
  - `lampa-sync.js` обновлён до **v1.8.1**: добавлен перехват `Lampa.Player.listener.follow('external', ...)` и сохранение `lastStartedMeta` в `localStorage` (`asrx_last_meta_v1`) на случай выгрузки WebView Lampa при запуске внешнего VLC.
  - Если клиент с того же IP запрашивает `/torrents` и `/stream` без загруженного `/s`, в «Реальный монитор» пишется разовое предупреждение, а в `LampaSyncGuideCard.tsx` подсвечивается подсказка про полный перезапуск Lampa и `http://` вместо `https://`.
- **Ускорение самопроверки ТВ, сохранность кэша устройств и выбор другого ТВ (`commands_dlna_diag.rs`, `parityBridge.ts`, `TvQuickPopover.tsx`):**
  - `dlna_self_check` не запускает лишний `GetProtocolInfo` (`+3 с`) при недоступном DLNA ТВ (`tv_reachable = false`), используя кэшированные возможности при наличии.
  - Кэш ТВ в `parityBridge.ts` переведён на словарь по `control_url` (`asrx.dlna.cached_tv_map.v1`, до 20 устройств): обнаружение других рендереров (например, `BubbleUPnP`) больше не затирает имя и флаг `is_samsung` у выбранного `75" Crystal UHD`.
  - В `TvQuickPopover.tsx` список ТВ предзаполняется из кэша всех ранее найденных устройств, а при недоступности выбранного ТВ сразу показывается кнопка **«Выбрать другой ТВ»**.
- **Версия (`1.7.31 → 1.7.32`):** синхронно повышена во всех файлах проекта, обновлены «Инструкция», QA-чеклист и `HANDOFF.yaml`.

## [1.7.31] - 2027-01-02
- **Исправление сборки Rust (`commands_tv_adb.rs`, `tv_adb.rs`):**
  - Добавлены точки с запятой после `match &res { ... emit_activity(...) }` в `tv_adb_install_tools` и `tv_adb_run_action` (`error[E0308]: expected (), found TauriActivityEvent`).
  - Устранено предупреждение `unused_assignments` для `exit_ok` в `run_adb_cmd_sync` (`let exit_ok = loop { ... break st.success(); };`).
- **Версия (`1.7.30 → 1.7.31`):** синхронно повышена во всех файлах проекта и `HANDOFF.yaml`.

## [1.7.30] - 2027-01-02
- **Двусторонний Lampa Sync v1.8 между всеми ТВ и AsrX (`lampa_sync_js.rs`, `db_lampa_sync.rs`, `lan_bridge_playback.rs`, `lan_routes_lampa.rs`):**
  - Добавлен batch-эндпоинт `/api/lampa-timelines` и обратная гидратация UI Lampa (`Lampa.Timeline.update` + `file_view`): просмотренные серии и точные таймкоды из AsrX (`mpv`) и других ТВ сразу отображаются галочками и полосами прогресса на карточках и в списках серий (включая кросс-релизный `canonical_key` fallback).
  - Перехват `Lampa.Timeline.update` (`source = "lampa_ext"`): сохраняет позиции и отметки даже при просмотре во **внешних Android-плеерах** (Vimu, MX Player, VLC, Nova) внутри Lampa.
  - Встроенная **офлайн-очередь `localStorage` (`asrx_sync_queue_v1`)** с LWW-метками времени `pos_updated_at`: если ПК с AsrX выключен или спит во время просмотра на ТВ, прогресс не теряется и автоматически досылается при пробуждении/появлении сети.
  - В настройки Lampa (`Lampa.SettingsApi`) добавлен раздел **«AsrX Sync»** (автоустановка TorrServer `:8091` и ручная отправка очереди); в реестр клиентов ТВ добавлены `last_title`, `last_resume` и `last_hash`; элементы `/msx/library.json` получили `titleFooter: "Прогресс: ..."`.
- **Установка плагина и настройка Android TV / Яндекс ТВ без ввода с пульта (`lampa_setup_page.rs`, `lan_bridge.rs`, `tv_adb.rs`, `commands_tv_adb.rs`, `QrCodeSvg.tsx`, `LampaSyncGuideCard.tsx`, `DownloadsLampaPanel.tsx`):**
  - Короткий URL плагина **`/s`** (и `/l.js`) + мобильная веб-страница **`/go`** (`/setup`) для копирования ссылок со смартфона в 1 тап; клиентские **QR-коды** (`/go`, `/s`, `MSX`) прямо в «Настройки → Загрузки и Lampa ТВ».
  - Встроенный **Wi-Fi ADB-помощник (`:5555`)**: автопоиск или загрузка официального `platform-tools` в `UserData/Bin`, проверка порта ТВ, ввод текста `/s` прямо в активное поле на экране ТВ (`adb shell input text`), открытие `/go` на ТВ и 1-кликовая выдача `SYSTEM_ALERT_WINDOW` для BubbleUPnP.
- **Памятка на будущее для Яндекс ТВ (`monet` + BubbleUPnP):**
  - Зафиксирована прямо в «Настройки → Загрузки и Lampa ТВ», на странице `/go`, в «О программе → Инструкция» и в поповере «На ТВ» при выборе BubbleUPnP (`Настройки > Приложения > Доступ приложений > Показывать поверх других приложений → BubbleUPnP`).
- **Версия (`1.7.29 → 1.7.30`):** синхронно повышена во всех файлах проекта, обновлены инструкция, QA-чеклист и `HANDOFF.yaml`.

## [1.7.29] - 2027-01-02
- **Подключение Android TV / Яндекс ТВ без Lampa (`kodi_client.rs`, `commands_kodi.rs`, `commands_tv_probe.rs`, `cast_client.rs`, `dlna_ssdp.rs`, `net_lan.rs`, `commands_cast.rs`, `commands_dlna_diag.rs`):**
  - Добавлена нативная поддержка **Kodi HTTP JSON-RPC (`:8080`, без пароля)** — поиск/подключение по IP (`IP:8080`), запуск прямого потока и HLS, пауза/стоп, перемотка, статус и громкость, включая подсказку в интерфейсе при включённом HTTP-пароле.
  - Расширен зонд **«По IP»** (`parse_lan_ip_and_port`, `tv_probe_ip`, `probe_dlna_device_by_ip`): принимает `IP` и `IP:порт`, выполняет 2-проходный unicast SSDP и параллельный HTTP-опрос типичных DLNA/UPnP-путей (**BubbleUPnP** `:58645`, `:49152`, `:49153`, `:9197`, `:1528`, DIAL `:8008`) + **Cast** (`:8009`) + **Kodi** (`:8080`).
  - Улучшен **Cast v2** (`cast_client.rs`, `commands_cast.rs`): поддержка ресиверов вроде **AirScreen / CastReceiver** (`transportId` с fallback и повторный `GET_STATUS`), подробная диагностика `LOAD_FAILED` (`reason`/`detailedErrorCode`), pre-probe через `ffprobe` для HEVC/10-bit/HDR/несовместимого аудио в режиме `Авто` → **HLS + H.264 + HDR tone-mapping + AAC** при сохранении явного `Direct`.
  - В самопроверке `dlna_self_check` добавлена проверка внешнего `http://{lan_ip}:8091/echo` (ловит блокировку брандмауэра Windows) и живой опрос статуса для `cast://` и `kodi://`.
- **Пульт, поповер и транспорт ТВ (`parityBridge.ts`, `tvTransport.ts`, `useDlnaRemote.ts`, `TvQuickPopover.tsx`, `DownloadsLampaPanel.tsx`, `DownloadsInspectorTabs.tsx`, `App.tsx`):**
  - В поповере ТВ снят пропуск автопроверки для `Cast`/`Kodi` (статус и кнопка «Тест ТВ» работают для всех протоколов), добавлен бейдж `[Kodi]`, подсказка `IP[:порт]` и сворачиваемая шпаргалка «Как подключить ТВ без Лампы?» (Kodi, BubbleUPnP, AirScreen / CastReceiver).
  - В `App.tsx` и `tvTransport.ts` убрана принудительная подмена `Direct → Авто` на Cast и добавлен автооткат `Direct/Авто → HLS` для Cast и Kodi.
- **Версия (`1.7.28 → 1.7.29`):** синхронно повышена во всех файлах проекта и `HANDOFF.yaml`.

## [1.7.28] - 2027-01-02
- **Исправление сборки Rust (`commands_cast.rs`):** в команде `tv_probe_ip` клиент `&backend.direct_http` заменён на `dlna_cast::tv_http_client()` (прямой HTTP-клиент без прокси для локальных TV-запросов).
- **Версия (`1.7.27 → 1.7.28`):** синхронно повышена во всех файлах проекта и `HANDOFF.yaml`.

## [1.7.27] - 2027-01-02
- **Поповер ТВ (`TvQuickPopover.tsx`, `commands_cast.rs`, `dlna_ssdp.rs`, `cast_discovery.rs`):**
  - Исправлены неработавшие классы кнопок `.btn` → `.argus-btn` (теперь режимы `Авто | Direct | MPEG-TS | HLS`, переключатель старта `С MM:SS / Сначала` и кнопки действий чётко подсвечиваются).
  - Добавлен компактный живой статус ТВ в шапку поповера, 25-секундный кэш автопроверки `dlna_self_check` (блок деталей раскрывается при ручном тесте «Тест ТВ» или при проблеме) и поле **«По IP»** (`tv_probe_ip`: проверяет Chromecast `:8009`, unicast SSDP DLNA `:1900` и диагностирует DIAL `:8008`).
  - В mDNS-поиске (`cast_discovery.rs`) добавлен приём multicast-ответов на `224.0.0.251:5353`.
- **Пульт DLNA и надёжность HLS (`DlnaRemoteBar.tsx`, `useDlnaRemote.ts`, `tvTransport.ts`, `tv_remux_hls.rs`, `App.tsx`):**
  - В пульт ТВ (обычный и `lite` режимы) добавлен бейдж текущего формата и кодека (`Direct · MKV H264`, `MPEG-TS · ffmpeg`, `HLS · NVENC/x264/copy`).
  - Увеличен таймаут старта HLS при перемотке (`seek_secs > 0`: `8.5 с → 17 с`), а автооткат `Direct → MPEG-TS → HLS` в `useDlnaRemote.ts` теперь сохраняет текущую/целевую позицию вместо сброса в `00:00`.
- **Версия (`1.7.26 → 1.7.27`):** синхронно повышена во всех файлах проекта и `HANDOFF.yaml`.

## [1.7.26] - 2027-01-02
- **Объединение столбцов «Серия», «Плей» и «Позиция / Серия» (`tableCatalog.ts`, `tablePresets.ts`, `argusCatalog.ts`, `mediaEpisodes.ts`, `TableCellRenderer.tsx`, `UnifiedTableV2.tsx`):**
  - Вместо трёх разрозненных колонок оставлена одна умная ячейка **«Смотреть / Серии / Поз.»** (`act_play`, колонки `season_episodes`, `resume_pos`, `act_resume` скрыты по умолчанию с однократной миграцией `asrx.merge_play_resume_v1`, но доступны для ручного включения).
  - Добавлена настройка **«Вид кнопки «Смотреть»»** (`playCellStyle` в `TablesConfigSubPanel.tsx` и `TableV2Modal.tsx`): по умолчанию **Капсула** (`▶ С2·Е5 · 14:20` / `▶ 42:15` / `▶ 12 сер.`), также доступны **Двухстрочная** и **Только значок**.
- **Умный запуск и единое окно выбора (`EpisodePickerPopover.tsx`, `App.tsx`):**
  - Новый односерийный фильм без сохранённой позиции запускается **сразу в 1 клик**; фильм с прогрессом открывает компактный диалог (**«Продолжить с MM:SS»** / **«Начать сначала (00:00)»** с полосой прогресса); сериалы и многофайловые раздачи открывают единый поповер продолжения, фильтров сезонов и списка серий.
  - Из окна «Смотреть / Серии» полностью убраны кнопки ТВ, чтобы не дублировать иконку телевизора.
- **Выбор серии и старта перенесён на соседнюю иконку ТВ (`TvQuickPopover.tsx`, `App.tsx`):**
  - В поповер ТВ добавлен выпадающий выбор серии (с подгрузкой файлов при необходимости) и переключатель старта **«С MM:SS / Сначала (00:00)»** с передачей `startSecsOverride` в `handleCastToTv`.
- **Версия (`1.7.25 → 1.7.26`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-141`.

## [1.7.25] - 2027-01-02
- **Автоматическая отправка на ТВ в 1–2 клика, защита от `701 Transition not available` и кнопка «Стоп ТВ» (`dlna_cast.rs`, `commands_cast.rs`, `parityBridge.ts`, `tvTransport.ts`, `TvQuickPopover.tsx`, `DownloadsLampaPanel.tsx`, `App.tsx`):**
  - В бэкенде добавлена `stop_and_wait_ready` (ожидание выхода ТВ из `TRANSITIONING`) и 3-кратный повтор при `701: Transition not available`; `dlna_cast_hls` теперь вызывает `stop_and_wait_ready` перед сменой потока.
  - Исправлен сброс залипшего режима `HLS`: добавлен явный режим `'direct'` в `TvStreamMode` и единая функция `applyDlnaStreamMode(controlUrl, mode, infohash?)`, очищающая устаревший `lastWorkingMode` и `hashModes[infohash]`.
  - В `handleCastToTv` добавлен автооткат при старте **`Direct → MPEG-TS → HLS`** (с пропуском при HTTP-ошибках MatriX и запоминанием сработавшего режима); HLS сохранён как резервная ступень.
  - В `TvQuickPopover.tsx`: автоматическая тихая проверка ТВ при открытии, статус транспорта (`играет` / `пауза` / `переключается…` / `на связи`), кнопка **«Стоп ТВ»**, 4-позиционный переключатель **`Авто | Direct | MPEG-TS | HLS`** и исправленный пробел между именем ТВ и бейджем режима (`75" Crystal UHD HLS`).
- **Чистота логов и двойной клик (`lan_bridge_playback.rs`, `TableCellRenderer.tsx`, `App.tsx`):**
  - Локальные запросы собственного `ffmpeg` больше не попадают в `LAN stream hit (без плагина Lampa)`.
  - Добавлен `stopPropagation` на `onDoubleClick` кнопок действий в строках таблицы (двойной клик по значку ТВ больше не запускает `mpv`).
  - В логе `MetaQueue` подпись обновлена с `достаточно_30д=` на `достаточно_7д=`.
- **Версия (`1.7.24 → 1.7.25`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-140`.

## [1.7.24] - 2027-01-02
- **Единое компактное меню ТВ прямо на значке в таблице (`TvQuickPopover.tsx`, `UnifiedTableV2.tsx`, `TableContextMenu.tsx`, `TableCellRenderer.tsx`, `RightInspector.tsx`, `App.tsx`):**
  - Левый клик по значку ТВ в строке таблицы (а также пункт «На ТВ (выбор / тест)…» в контекстном меню и кнопки «На ТВ» в правой панели) теперь открывает компактный поповер с автоподстройкой под границы экрана.
  - Внутри окна: главная кнопка отправки на текущий ТВ с бейджем режима (`Direct` / `MPEG-TS` / `HLS`, `*` если режим запомнен для релиза), быстрый выбор другого DLNA/Cast ТВ с повторным поиском, **«Проверить ТВ»** с компактным результатом прямо внутри окна (LAN, мост `:8091`, `ffmpeg`, статус ТВ, чипы форматов и кнопка применения рекомендованного режима) и прямой переход в «Настройки ТВ…».
  - Все ключевые действия внутри меню логируются в «Реальный монитор».
- **Версия (`1.7.23 → 1.7.24`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-139`.

## [1.7.23] - 2027-01-02
- **Исправлено пропадание описаний фильмов и сериалов (`mediaText.ts`, `releaseHelpers.ts`, `App.tsx`, `RightInspector.tsx`, `db_playlist_meta.rs`, `db_search_meta.rs`):**
  - Введены единые проверки заглушек `isRawOrPlaceholderDesc` (TS) и `is_placeholder_desc` (Rust) для строк `Источник: …`, `Загружено напрямую из…`, `описание пока не загружено`, `ещё не добавлена в MatriX`, `RuTracker (http…`: заглушки больше не сохраняются в SQLite и самоочищаются при чтении из `asrx_playlist_meta` и `asrx_search_meta`.
  - В `App.tsx` добавлено неразрушающее слияние `mergeSqliteMetaRecord` во всех точках записи в `sqliteMetaCacheRef`, `searchMetaCacheRef` и `playlistMetaCache` — ранее загруженное описание больше не затирается пустым/неполным объектом в памяти.
  - В `metaCheckState` снята 30-дневная блокировка (`META_RECHECK_TTL_MS` → `META_DESC_ONLY_TTL_MS`) для записей, у которых есть постер и рейтинг, но отсутствует описание.
  - В `RightInspector.tsx` показ описания переведён на `cleanMediaDescription` и `isRawOrPlaceholderDesc`, чтобы сырые заглушки трекеров не подменяли описание.
- **Версия (`1.7.22 → 1.7.23`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-138`.

## [1.7.22] - 2027-01-02
- **Умный поиск выключен по умолчанию (оставлен как опция) и исправлена отправка на ТВ (`modules234.ts`, `settings_modules.rs`, `App.tsx`):**
  - Параметр `smart_omnibox_enabled` по умолчанию переведён в `false` (возвращён привычный поиск по категориям; сама функция и переключатель в «Настройки → Поиск» сохранены).
  - В `SmartInputActionBar` (`onSendToTv`) прямой вызов `:8090` заменён на `handleCastToTv(added)` через LAN-мост `:8091` с сохранением `infohash`, эпизодов и пульта DLNA.
- **Стабильность пульта DLNA и памяти режимов ТВ (`parityBridge.ts`, `useDlnaRemote.ts`, `DlnaRemoteBar.tsx`, `App.tsx`):**
  - На современных (non-legacy) ТВ режимы отката `MPEG-TS`/`HLS` теперь сохраняются отдельно для конкретного `infohash` (`hashModes`, до 80 записей) и не перезаписывают глобальный режим `DIRECT` телевизора.
  - Исправлено сравнение `track_uri` в `useDlnaRemote.ts`: добавлена поддержка `/stream?link=...`, декодирование `&amp;` и сравнение пути+query независимо от хоста (`127.0.0.1` vs LAN IP), чтобы пульт не закрывался ложно.
  - Убран дублирующий вызов `DLNA SetVolume`: оставлен один `onPointerUp` на ползунках громкости и добавлен 250мс дедуп в `handleCommitVolume`.
- **Чистота диагностики ffmpeg и preflight LAN (`DownloadsLampaPanel.tsx`, `tv_remux_video.rs`, `commands_rest.rs`, `lan_bridge_playback.rs`):**
  - Кнопка «Проверить ffmpeg» теперь запускает `ffmpeg -hide_banner -version` через `probe_ffmpeg_version` (`__ffmpeg_check__`) вместо пробы `/echo` как видеофайла (убраны ложные `WARN аудио=0`).
  - В `lan_bridge_playback.rs` локальный 2-байтный preflight (`Range: bytes=0-1` или loopback) логируется как `LAN stream preflight (проверка перед отправкой на ТВ)` без записи в список ТВ и БД.
- **Версия (`1.7.21 → 1.7.22`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-137`.

## [1.7.21] - 2027-01-02
- **Восстановление резервного SSDP `0.0.0.0:0`, mDNS Cast `QU` и диагностика IP ответивших (`dlna_ssdp.rs`, `commands_tv.rs`, `cast_discovery.rs`, `commands_cast.rs`):**
  - В `dlna_ssdp.rs` рядом с физическим LAN-сокетом возвращён резервный сокет `0.0.0.0:0` (поведение до `v1.7.15` при сохранении обхода VPN), проверка `LOCATION` `http://`/`https://` сделана регистронезависимой, добавлены счётчик `noloc` и топ IP отправителей `peers=[ip:n]` (в `commands_tv.rs` теперь выводятся все найденные адаптеры, включая `(virt)`/`(pin)`).
  - В `cast_discovery.rs` добавлен резервный сокет `0.0.0.0:0` (с защитой `set_multicast_if_v4` только для непустого IP), отправка `QU` (`QCLASS=0x8001` для прямого unicast-ответа) вместе с `QM` (`0x0001`) и вывод `peers=[ip:n]` в `commands_cast.rs`.
- **Версия (`1.7.20 → 1.7.21`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-136`.

## [1.7.20] - 2027-01-02
- **Шаг 1 — Точная синхронизация позиций между всеми ТВ и платформами (`db_episodes.rs`, `db_media_pos.rs`, `commands_playback.rs`, `webdav_db.rs`, `webdav_sync.rs`, `webdav_worker.rs`, `lampa_sync_js.rs`, `BuiltinHlsPlayerModal.tsx`, `useDlnaRemote.ts`):**
  - В `asrx_media_state` и `asrx_episode_progress` добавлены раздельные поля `pos_updated_at` (UTC мс с автонормализацией старых секунд), `pos_is_exact` (`1` = точная позиция плеера, `0` = приблизительная оценка) и `progress_pct`, а также флаг `reset_position` (явный сброс в `0` вместо случайной перезаписи).
  - Слияние переведено на Last-Write-Wins строго по `pos_updated_at`: лайки/заметки не трогают время позиции, приблизительная оценка не затирает точную, `watched` считается через `MAX`, устаревшие тики отбрасываются с диагностикой в «Реальном мониторе».
  - В WebDAV-синхронизацию (`asrx_sync_v3` с обратной совместимостью с `v2`) включены позиции из `asrx_media_state` и вся таблица `asrx_episode_progress` с транзакционным LWW-слиянием и показом `+N серий` в уведомлении/логе (`WebDavSyncPanel.tsx`, `webdav_worker.rs`).
  - Плагин `lampa-sync.js` обновлён до `v1.7.20`: добавлены события `ended`, `seeked`, `visibilitychange`, `pagehide` с отправкой через `navigator.sendBeacon`/`fetch(..., { keepalive: true })`, передача `pos_updated_at` и защита от записи `0`. Во встроенном HLS-плеере и пульте DLNA добавлены аналогичные сбросы позиции.
- **Шаг 2 — Кросс-релизный канонический ключ и приблизительный Range для прямого DLNA (`db_media_pos.rs`, `db_episodes.rs`, `lan_bridge_playback.rs`, `lan_routes_media.rs`, `parityBridge.ts`, `App.tsx`):**
  - Добавлен `canonical_key` (`kp:<id>:0`, `kp:<id>:s01e02`, `tt:<id>:...`) и поиск `canonical_fallback` в `get_media_episode_position` и `GET /api/playback-position`: при открытии другого релиза (например, `4K` вместо `1080p`) позиция подхватывается с уведомлением «продолжено с другого релиза».
  - Для прямого воспроизведения через `DLNA MediaServer` без плагина Lampa добавлена троттлингуемая (30 с) оценка прогресса по `206 Content-Range` (`is_exact = false`, `source = "dlna_direct"`, отсечка заголовка `<3%` и хвоста MKV Cues `>93%`, никогда не перезаписывает точную позицию).
- **Версия (`1.7.19 → 1.7.20`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-135`.

## [1.7.19] - 2027-01-02
- **Исправление регресса поиска DLNA (`locs=2 xml=0`) после рефакторинга вокруг `axum` (`dlna_cast.rs`, `commands_tv.rs`, `dlna_ssdp.rs`):**
  - В `dlna_discover_tvs` возвращён выделенный `dlna_cast::tv_http_client()` (`.no_proxy()`, `pool_max_idle_per_host(0)`, `connect_timeout(3s)`, `UPnP/1.0 DLNADOC/1.50`) вместо общего `&backend.http` без `.no_proxy()`.
  - В `dlna_ssdp.rs` убрано молчаливое проглатывание ошибок XML через `.ok()?`: добавлен `SsdpScanStats.loc_diag` (с безопасной UTF-8 обрезкой пути) с компактным выводом исхода каждого найденного `LOCATION` (`ok(...)`, `http(...)`, `err(...)`, `body_err(...)`, `mediaserver`, `router_igd`, `no_avt`) в «Реальный монитор».
- **Чистота логов (`tauriBridge.ts`):** добавлен порог `SLOW` `3600 мс` для `cast_discover_tvs` (по аналогии с `dlna_discover_tvs`), чтобы убрать ложные предупреждения `WARN dur=2416ms`.
- **Версия (`1.7.18 → 1.7.19`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-134`.

## [1.7.18] - 2027-01-02
- **Шаг 1 — Умная строка поиска и автовыбор раздачи из «Топа» (`SearchSettingsExt`, `search_cfg`, `SearchSettingsPanel.tsx`, `smartInputRouter.ts`, `releaseAutoPicker.ts`, `SmartInputActionBar.tsx`, `TopPlayPickBar.tsx`, `UnifiedHeader.tsx`, `App.tsx`):**
  - В существующую секцию «Настройки → Поиск» добавлены 3 опции без параллельного `simple_mode` и без правки замороженного `crates/` (`#[serde(flatten)]` в `SearchSettingsExt`): `smart_omnibox_enabled` (`true`), `top_play_mode` (`auto | ask | list`), `top_release_profile` (`auto | light_6gb | hd_1080p | max_4k | tv_compat`).
  - Строка поиска распознаёт `magnet:`, `infohash`, `.torrent`, YouTube/RuTube/VK/SoundCloud и прямые `.mp4`/`.m3u8` ссылки с бейджем и контекстной строкой действий (`Смотреть` / `На ТВ` / `Скачать` или `В LibreGet` / `×`).
  - Клик `Play` на карточке «Топа»/каталога без infohash автоматически ищет, выбирает лучшую живую раздачу по профилю (`pickBestRelease`) и сразу запускает (`auto`) либо предлагает вариант с кнопками `Другой вариант` / `Все варианты` (`ask`).
- **Шаг 2 — Резервный встроенный HLS-плеер и прозрачный статус запуска (`PlayerSettingsExt`, `matrix`, `MatrixPlayersPanel.tsx`, `BuiltinHlsPlayerModal.tsx`, `PlayerFallbackAskModal.tsx`, `PlaybackLaunchStatusBar.tsx`, `App.tsx`):**
  - В существующую секцию «Настройки → MatriX / Плеер» добавлены 4 опции (`#[serde(flatten)]` в `PlayerSettingsExt`): `player_fallback_mode` (`builtin_hls | ask | off`), `builtin_player_engine` (`auto | hlsjs | native`), `auto_pick_single_file` (`true`), `startup_status_hints` (`true`).
  - При отказе запуска внешнего/встроенного `mpv`/`VLC` автоматически (или через компактный диалог в режиме `ask`) открывается адаптивный встроенный `16:9` HLS-плеер (`hls.js` + нативный `<video>` поверх `hlsStartRemux` с сохранением позиции и очисткой сессии при закрытии).
  - Над нижней панелью добавлена 1-строчная полоса статуса запуска видео (`Поиск раздачи → Подключение MatriX → Запуск плеера → Воспроизведение`) с кнопкой `Отмена` и автоскрытием.
- **Версия (`1.7.17 → 1.7.18`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-133`.

## [1.7.17] - 2027-01-02
- **Исправление сборки Rust/Tauri CI (`poster_proxy.rs`, `commands_cast.rs`, `cast_client.rs`):**
  - В `poster_proxy.rs` добавлен импорт `tokio::net::TcpStream` для асинхронного `TcpStream::connect` (`E0433`).
  - В `commands_cast.rs` добавлены точки с запятой после трёх `match &res` с вызовами `emit_activity` (`E0308`: ожидался `()` вместо `TauriActivityEvent`).
  - В `cast_client.rs` подавлены предупреждения deprecation для намеренного использования pure-Rust провайдера `rustls::crypto::ring::default_provider()`.
- **Версия (`1.7.16 → 1.7.17`):** синхронно повышена во всех файлах проекта и документации.

## [1.7.16] - 2027-01-02
- **Единый кроссплатформенный поиск `ffmpeg` (`tv_remux_video.rs`, `tv_remux.rs`, `tv_remux_srt.rs`, `tv_remux_hls.rs`, `dlna_cast.rs`):**
  - Введена единая функция `resolve_ffmpeg_binary` (`ffmpeg.exe`, `libffmpeg.so`, `ffmpeg` и `android_tools::tools_info().ffmpeg_path`), подключённая во всех модулях DLNA/HLS/SRT — устранена потеря FFmpeg на Android в `dlna_cast.rs`.
- **`ConnectionManager:1#GetProtocolInfo`, строгие `DLNA.ORG_PN` и дожим `Play` (`dlna_protocol.rs`, `dlna_ssdp.rs`, `cast_discovery.rs`, `dlna_cast.rs`, `lan_axum_helpers.rs`, `lan_routes_tv.rs`):**
  - Добавлен модуль `dlna_protocol.rs` с кэшируемым (15 мин) опросом `ConnectionManager:1#GetProtocolInfo` для реального определения поддержки `MKV`/`MP4`/`TS`/`HLS`/`HEVC`/`AC3`/`EAC3`/`DTS`/`AAC`/`FLAC` (и автоподбора аудио/перепаковки до старта воспроизведения).
  - В `contentFeatures.dlna.org` и DIDL-Lite проставляются строгие `DLNA.ORG_PN` профили (для `mp2t`/`mp4`/`mpeg`/`avi`/`mp3`/`audio/mp4`, без придуманных PN для `mkv`/`hls`/`flac`), добавлен атрибут `<res duration="H:MM:SS">` и однократный повтор `Play` при зависании ТВ в `PAUSED_PLAYBACK`/`STOPPED`.
- **1-клик «Самопроверка ТВ» (`commands_dlna_diag.rs`, `lib.rs`, `parityBridge.ts`, `DlnaSelfCheckCard.tsx`, `DownloadsLampaPanel.tsx`):**
  - Добавлены IPC-команды `dlna_get_protocol_info` и `dlna_self_check` с записью диагностики в «Реальный монитор», а также адаптивная карточка проверки в «Настройки → Загрузки / Lampa» (LAN IP, `:8091/echo`, `ffmpeg`, доступность ТВ, бейджи кодеков, русские подсказки и кнопка «Применить режим»).
- **Версия (`1.7.15 → 1.7.16`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-132`.

## [1.7.15] - 2027-01-02
- **Привязка SSDP / mDNS и ссылок ТВ к физическому LAN-адаптеру в обход VPN (`net_lan.rs`, `dlna_ssdp.rs`, `cast_discovery.rs`, `commands_tv.rs`, `commands_cast.rs`, `lib.rs`, `DownloadsLampaPanel.tsx`):**
  - В `net_lan.rs` добавлен учёт имён интерфейсов и признака виртуальности (`utun`/`tun`/`wintun`/`amnezia`/`docker` и диапазоны `198.18.0.0/15`, `100.64.0.0/10`, `172.17.x.x`), а также сохраняемый выбор основного LAN IP (`UserData/lan_preferred_ip.txt`).
  - `bind_ssdp_multicast_socket`, `dlna_ssdp` и `cast_discovery` переведены на `detect_physical_lan_ipv4s()` (жёсткий приоритет выбранного/физического LAN-интерфейса с `set_multicast_if_v4` без отправки multicast в VPN/TUN).
  - Добавлены IPC-команды `lan_list_interfaces` и `lan_set_preferred_ip`, строка «Адаптер LAN для ТВ (обход VPN)» в «Настройки → Загрузки / Lampa» и вывод списка LAN/pin в «Реальный монитор» при поиске DLNA/Cast.
- **Автооткат DLNA `direct → mpegts → hls` с запоминанием рабочего режима ТВ (`parityBridge.ts`, `useDlnaRemote.ts`, `App.tsx`, `DownloadsLampaPanel.tsx`):**
  - В `useDlnaRemote.ts` реализован 3-ступенчатый автооткат при тихом сбросе ТВ на `00:00`: `direct → MPEG-TS (H.264) → HLS (.m3u8)` с защитой от ручной блокировки режима пользователем и подробным логированием в «Реальный монитор».
  - После `5с` стабильного воспроизведения (`PLAYING`) выигравший режим (`direct`/`mpegts`/`hls`) сохраняется в профиле ТВ (`lastWorkingMode`), отображается бейджем «Проверен: …» в настройках и автоматически используется как `effectiveStreamMode` при следующих запусках (для `auto`-профиля).
- **Версия (`1.7.14 → 1.7.15`):** синхронно повышена во всех файлах проекта и документации; добавлено решение `ADR-131`.

## [1.7.14] - 2027-01-02
- **Миграция LAN-моста (`:8091..=8096`) на `axum 0.7` (`lan_bridge.rs`, `lan_axum_helpers.rs`, `lan_routes_media.rs`, `lan_routes_lampa.rs`, `lan_routes_tv.rs`, `dlna_server.rs`, `poster_proxy.rs`, `lan_bridge_playback.rs`, `browser_bar.rs`):**
  - Вместо самописного HTTP-сервера маршруты разнесены по модульным роутерам `axum::Router` с единым CORS-middleware, автоматической обработкой `HEAD` на `get(...)` и `ConnectInfo<SocketAddr>`.
  - Потоковая выдача локальных файлов и прокси `MatriX` переведены на `tokio_util::io::ReaderStream` + `tokio::io::duplex` с полной поддержкой `Range 206` и заголовков DLNA (`lan_bridge_http.rs` сохранён для `libreget_bridge.rs`).
- **Режим HLS (`.m3u8` + `.ts`) remux с аппаратным/CPU откатом (`tv_remux_hls.rs`, `lan_routes_tv.rs`, `lib.rs`):**
  - Добавлен кроссплатформенный генератор HLS-сессий (сегменты 4с, `event`-плейлист, `independent_segments+temp_file`, GOP на перекодировании, HW→CPU fallback, привязка PID через `process_guard`, проверка пути против traversal).
  - Реализованы маршруты `/api/hls/start`, `/api/hls/stop/:sid`, `/api/hls/:sid/index.m3u8`, `/api/hls/:sid/:seg`, фоновый GC неактивных сессий и принудительная очистка при выходе из трея/`RunEvent::Exit`.
- **Нативная поддержка Chromecast (`Google Cast`) без OpenSSL (`cast_discovery.rs`, `cast_client.rs`, `commands_cast.rs`, `dlna_cast.rs`, `dlna_ssdp.rs`):**
  - Добавлено чистое Rust-обнаружение mDNS `_googlecast._tcp.local` и ручной ввод IP (`probe_cast_device_by_ip` с ограничением частных/loopback IPv4).
  - Реализован клиент Cast v2 TLS/Protobuf поверх `tokio-rustls` + `rustls` (`ring`, без OpenSSL/`aws-lc-rs`/CMake) с `PING/PONG`, `CC1AD845`, управлением play/pause/stop/seek/volume/mute/status и полным логированием в «Реальный монитор».
  - Зарегистрированы 11 новых IPC-команд (`cast_discover_tvs`, `cast_probe_ip`, `cast_url`, `cast_control`, `cast_seek`, `cast_get_status`, `cast_set_volume`, `cast_set_mute`, `hls_start_remux`, `hls_stop_remux`, `dlna_cast_hls`).
- **Единый транспорт ТВ и UI (`tvTransport.ts`, `parityBridge.ts`, `useDlnaRemote.ts`, `DownloadsLampaPanel.tsx`, `DownloadsInspectorTabs.tsx`, `App.tsx`):**
  - Модель устройства расширена полями `protocol: 'dlna' | 'cast'` и `cast_port`; добавлен диспетчер `tvTransport.ts` (`dlna` MPEG-TS / `dlna` HLS / `cast`) и профиль `streamMode: 'auto' | 'mpegts' | 'hls'`.
  - В настройках Lampa/ТВ и инспекторе загрузок объединён поиск `DLNA + Cast`, добавлены бейджи `[Cast]`/`[DLNA]`, поле ручного ввода `Cast IP` и переключатель режима потока; `useDlnaRemote` автоматически завершает активные HLS-сессии при переотправке/закрытии.
- **Версия (`1.7.13 → 1.7.14`):** синхронно повышена во всех файлах проекта и документации; добавлено архитектурное решение `ADR-130`.

## [1.7.13] - 2027-01-01
- **Живой виджет скорости P2P с графиком, статистикой за месяц и поповером (`p2p_traffic_monitor.rs`, `SpeedTrafficWidget.tsx`, `SpeedTrafficPopover.tsx`, `VpnTrafficWidget.tsx`, `telemetry.rs`):**
  - Верхний виджет (`speed_chart`) и нижний чип (`speed_spark`) обновлены в стиле виджета VPN: плавная SVG-кривая с градиентной заливкой, пульсирующий индикатор и светящаяся конечная точка графика (аналогично доработан и `VpnSpeedTopTile`/`VpnSpeedBottomChip`).
  - Добавлен учёт трафика P2P (`MatriX` + `rqbit`) за сессию, текущий месяц и за всё время с сохранением в `UserData/p2p_traffic.json`; по клику открывается подробный адаптивный поповер (`SpeedTrafficPopover`: живые `↓ / ↑`, пики, двойной график `DL / UL`, карточки `Сессия / Месяц / Всего`, разбивка `MatriX` / `rqbit`, канал VPN/Tor, свободный диск, сброс счётчиков и переходы в «Движки»/«Монитор»).
- **Кэш метаданных Поиска и Топов (`asrx_search_meta`) с настраиваемым сроком хранения (`db_search_meta.rs`, `metadata.rs`, `metadata_cache.rs`, `commands_metadata.rs`, `MetadataSettingsPanel.tsx`, `App.tsx`):**
  - Добавлена таблица SQLite `asrx_search_meta` — сохраняет только метаданные (постер, описание, оценки КП/IMDb, ID, `topic_url`, год) без записи поисковой выдачи в плейлисты.
  - В «Настройки → Метаданные» добавлена настройка срока хранения (`meta_cache_ttl_days`: `0..=365` дней, по умолчанию `14`, `0` = выключено, быстрые пресеты `Выкл / 7 / 14 / 30 дн.`) со счётчиком записей и кнопкой очистки; тот же TTL синхронизирован с дисковыми кэшами `UserData/cache/posters` и `cache/ratings`.
- **Новая 3-я опция клика «Брать из кэша (если есть постер и описание)» и опция очереди (`metadata.ts`, `MetadataSettingsPanel.tsx`, `RightInspector.tsx`, `App.tsx`):**
  - В `selected_fetch_policy` добавлен режим `'poster_desc_ok'` (достаточно постера + описания без повторного сетевого поиска при клике по строке).
  - Добавлен отдельный переключатель `queue_skip_ratings_if_poster_desc` (по умолчанию выкл.) для пропуска поиска рейтингов в фоновой очереди, если у фильма уже есть постер и описание.
- **Исправления по сессионному логу `v1.7.12` (`boot.rs`, `commands.rs`, `matrix.rs`, `hum_stream.rs`, `sidecars.rs`, `commands_libreget.rs`, `useLibreGetWorkspace.ts`, `tauriBridge.ts`, `App.tsx`):**
  - Подавлены лишние стартовые ретраи `RETRY list_matrix_torrents` и 2-секундные задержки локального IPv6 `localhost`, когда режим `restore_last` осознанно не запускал `MatriX` (при наличии `MatriX` поведение прежнее).
  - Таймаут `Hum` `yt-dlp` сжат (`16s → 9s`, `--socket-timeout 6`), а потоки с ограничением `IOS_1MiB_throttled` больше не отдаются как fallback для треков длиннее `50с` (выводится подсказка включить AWG/Tor вместо обрыва на `1.44 MiB`).
  - Устранён двойной запуск `mpv.exe` при повторном/двойном клике (`stop_auxiliary_pid` перед запуском нового окна + `LAST_PLAY` debounce `3500 мс` на бэкенде + `1200 мс` защита на фронте в `useLibreGetWorkspace.ts`).
  - Откалиброваны пороги `slowThresholdForCmd` (`9000 мс`) для холодного запуска плеера (`launch_tracked_player_cmd`, `libreget_play_file`) и резолва аудио (`hum_resolve_stream`, `libreget_resolve_audio`).
- **Версия (`1.7.12 → 1.7.13`):** синхронно повышена во всех файлах проекта и QA-чеклисте.

## [1.7.12] - 2027-01-01
- **Исправление принудительного обновления метаданных (`force_refresh`, `metadata_ratings.rs`, `App.tsx`):**
  - В `enrich_metadata_with_ratings_with_prefetched` и `fetch_ratings_fresh` при `force_refresh = true` отключён ранний выход по старым полям и старые оценки очищаются перед новым прогоном RuTor / KP XML / IMDb / Cinemeta, а свежие оценки, постер, описание, ID и год перезаписывают прежние значения.
  - В `metaQueue` (`applySingleResult`), выборе строки и инспекторе (`applyResolvedMetaToApp`) добавлен учёт `forceOverwrite` с немедленным сохранением обновлённых метаданных и описания в SQLite `asrx_playlist_meta`.
- **Столбец «Обновить инфо» (`act_refresh`) в таблице и пресете «Лайт» (`App.tsx`, `tablePresets.ts`, `litePresetSnapshot.ts`):**
  - Реализован обработчик `act_refresh` в `handleRowAction` с поведением как в правом инспекторе: обновляет торрент-данные и сиды (`MatriX` / `rqbit`) и принудительно перезапрашивает метаданные (постер, описание, оценки КП/IMDb) с сохранением в SQLite и записью в «Реальный монитор».
  - Столбец `act_refresh` включён по умолчанию непосредственно перед кнопкой «Удалить» (`act_delete_disk`) в **«Фильмах» (`releases`)** и **«Офлайн загрузках» (`offline_downloads`)** для пресета «Лайт» (вкл. мягкую миграцию `asrx.lite_preset_act_refresh_v1` без сброса остальных колонок).
- **Версия (`1.7.11 → 1.7.12`):** синхронно повышена во всех файлах проекта и QA-чеклисте.

## [1.7.11] - 2027-01-01
- **Исправление сборки Rust (`music.rs`):** убран лишний `?` перед `.and_then(Value::as_array)` при разборе Apple Music RSS (`E0599` на `&serde_json::Value`).
- **Версия (`1.7.10 → 1.7.11`):** синхронно повышена во всех файлах проекта и документации.

## [1.7.10] - 2027-01-01
- **Переключение Lampa TV прямо из верхнего списка «Плейлист» (`ActivePlaylistWidget.tsx`, `App.tsx`):**
  - В раскрытом меню виджета «Плейлист» на вкладке «Фильмы» рядом со всеми плейлистами (включая `Все`) добавлена кликабельная иконка `TV`: клик сразу переключает `lampa_playlist_id`, обновляет конфиг Lampa TV, пишет событие в «Реальный монитор» и **оставляет меню открытым** для быстрой проверки нескольких списков.
- **Обновлённый пресет «Лайт» (`lite`) по умолчанию — вариант Б (`litePresetSnapshot.ts`, `normalizeConfig.ts`, `App.tsx`):**
  - Встроенный пресет «Лайт» обновлён по пользовательскому снимку (включая `vpn_speed_chart` вверху, `vpn_speed` снизу, настроенные колонки `offline_downloads` и обновлённую раскладку); добавлена однократная принудительная миграция `asrx.lite_preset_sync_v9`, а `normalizeConfig.ts` использует дефолтный `lite` для legacy-конфигов.
- **Ускорение старта, музыкальных чартов и каскада метаданных по логу `v1.7.9` (`App.tsx`, `music.rs`, `commands_music.rs`, `metadata_open_ratings.rs`, `metadata_ratings.rs`):**
  - Отложенный стартовый `fetch_top24` больше не запускается впустую при старте на не-поисковых вкладках (а на вкладке поиска/топа ждёт стабилизации прокси/движков).
  - `fetch_music_charts` и `search_music_tracks` распараллелены через `tokio::join!` с таймаутами `4 с`, убран дублирующий fallback по популярному запросу `"русские хиты"` (`24.4 с → ~1–4 с`).
  - В каскаде рейтингов убран лишний прогон `Tor` после `kp_xml empty(200)` и `imdb_pg waf_202`, `fetch_cinemeta_by_id` прекращает перебор при доступном ответе без ID, HTTP-таймауты сжаты до `4 с`, а `fetch_ratings_fresh` получил жёсткий `budget_cap` (`9 с / 10 с`).
- **Фикс DLNA для `mpeg4`/AVI на Samsung (`Crystal UHD`) и автооткат при тихом сбросе (`tv_remux_video.rs`, `dlna_cast.rs`, `parityBridge.ts`, `useDlnaRemote.ts`):**
  - Выделен отдельный флаг `needs_universal_h264` для устаревших кодеков (`mpeg4`, `msmpeg4v3`, `wmv3`, `vc1`, `vp8`, `flv1`, `theora`): Samsung продолжает получать `4K HEVC/HDR` напрямую (`direct-first`), а `mpeg4`/`.avi` сразу перекодируются в `H.264 + AAC` (при использовании уже кэшируемого `TV_PROBE_CACHE`).
  - В `useDlnaRemote` добавлено обнаружение тихого сброса ТВ (`STOPPED` / `NO_MEDIA_PRESENT` на `00:00` без перехода в `PLAYING`): записывается предупреждение в «Реальный монитор» и запускается однократный автооткат в `H.264 (remux)`.
- **Версия (`1.7.9 → 1.7.10`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `lampa_switch_lite_v9_dlna_mpeg4_v1710`.

## [1.7.9] - 2027-01-01
- **Монитор скорости и трафика VPN-канала (`vpn_traffic_monitor.rs`, `telemetry.rs`, `commands_modules_ext.rs`, `lib.rs`):**
  - Добавлен сбор реальной скорости `↓ / ↑`, трафика за сессию и активных доменов из уже встроенного в `amnezia-box` loopback `clash_api` (`http://127.0.0.1:{socks_port + 4}/connections`) — опрос идёт только при запущенном VPN, без новых сайдкаров.
  - Честное разделение маршрутов `vpn-out` / `direct` / `tor-out`: в режиме «Авто» прямой трафик сайтов РФ и торрентов (`MatriX`/`rqbit`) не смешивается с VPN.
  - Оживлены счётчики `month_rx/tx` и `total_rx/tx` в `amnezia_settings.json` (запись раз в 60 с и при остановке/отключении VPN; команда `reset_vpn_traffic_stats` сбрасывает и память, и диск). Добавлена IPC-команда `get_vpn_traffic_details` (дёргается только пока открыт поповер).
  - В «Реальный монитор» добавлены компактные разовые события подключения `clash_api`, недоступности (после 3 ошибок подряд) и сохранения трафика (`>= 1 МБ`).
- **Виджет скорости VPN в обоих местах с адаптивным поповером (`VpnTrafficWidget.tsx`, `BottomStatusBar.tsx`, `HeaderStatusBar.tsx`, `topStatusRegistry.ts`, `BarsConfigSubPanel.tsx`, `argusCatalog.ts`, `App.tsx`):**
  - Вариант А: компактный чип `VPN` в нижней панели статуса (`vpn_speed`) и подключаемая карточка/чип `VPN` с графиком в верхней полосе (`vpn_speed_chart`).
  - По клику открывается единый адаптивный поповер: статус/профиль, живая скорость `↓ / ↑` через VPN, счётчики `Сессия / За месяц / Всего`, отдельная строка `Мимо VPN (Direct)` (и `Tor`), топ-8 активных/недавних доменов, кнопка сброса и переход в «Настройки → VPN / Tor».
  - Добавлены однократные мягкие миграции (`asrx.bottom_add_vpn_speed_v1`, `asrx.top_status_add_vpn_speed_v1`) для существующих раскладок.
- **Версия (`1.7.8 → 1.7.9`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `vpn_traffic_monitor_v179`.

## [1.7.8] - 2027-01-01
- **«Оффлайн загрузки» строго для `rqbit` и открытие «Все» по умолчанию (`App.tsx`, `tabPlaylistsStore.ts`):**
  - В Tauri-сборке `dlCombinedPool`, `dlCounts`, `dlTabBase` и `visibleRows` (вкладка «Оффлайн загрузки») оставляют исключительно раздачи `rqbit` (`rq-*`), полностью исключая стриминг-кэш `MatriX` (кейсы «Дедмобиль», «Живая книга»).
  - По умолчанию в «Оффлайн загрузках» открывается плейлист `Все` (`'all'`), а `★ Избранное` остаётся строго для записей, отмеченных пользователем вручную звёздочкой (кнопка «Скачать» туда автоматически не добавляет; политика `always_favorites` по-прежнему уважается, если выбрана явно).
- **Корректное поведение не-видео раздач («Софт», «Игра», «Книга», «Файл») (`mediaText.ts`, `TableCellRenderer.tsx`, `App.tsx`):**
  - Добавлена общая проверка `isNonMediaTorrentRow(row)` для типов `Софт`, `Игра`, `Книга`, `Файл`.
  - Для не-видео раздач отключены авто-`FilesProbe`, запуск `mpv` (`act_play`) и поиск трейлера (`act_trailer`), а клик по обложке и основной кнопке действия сразу предлагает «Скачать (rqbit)».
  - На результатах поиска (`srch-*`), ещё не добавленных в `rqbit`, кнопка «Пауза» (`act_pause`) отключена с понятной подсказкой.
- **Чистые логи, быстрое закрытие заставки и отказ от `Tor` в Wikidata (`metadata_wikidata.rs`, `App.tsx`, `tauriBridge.ts`):**
  - В `lookup_wikidata_by_qid` и `lookup_wikidata` пропускаются `Tor`-клиенты (`Tor:skip(wd_timeout)`), что устраняет зависания по `15–36 с` после `HTTP 429` на `AWG`.
  - После `reportBootProgress(100)` вызывается отложенный `finishSplashTransition()` (`950 мс`), чтобы заставка закрывалась штатно без срабатывания `WatchdogTimeout (4510 мс)`.
  - В `slowThresholdForCmd` исправлена опечатка `'fetch_music_charts' → 'music_fetch_charts'`, а порог `SLOW` для `dlna_discover_tvs` поднят до `3600 мс`.
- **Версия (`1.7.7 → 1.7.8`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `rqbit_only_nonmedia_wd_v178`.

## [1.7.7] - 2027-01-01
- **Иконка Lampa TV в верхнем списке плейлистов (`ActivePlaylistWidget.tsx`, `App.tsx`):**
  - В раскрытом выпадающем меню виджета «Плейлист» напротив активного плейлиста Lampa TV отображается иконка `tv` (сопоставление строго по `p.id === lampa_playlist_id`, без показа в закрытой карточке/чипе); исправлена склейка названия и счётчика в тексте/логах (`★ Избранное (0)` вместо `★ Избранное0`).
- **Только реальные загрузки в «Оффлайн загрузках» (`App.tsx`):**
  - Из `dlCombinedPool` и `dlTabBase` убраны обычные фильмы из `MatriX` — на вкладке «Оффлайн загрузки» отображаются исключительно реальные загрузки (`rqbitRows`, `Офлайн`, `Кэш`, `Загрузка`, `Пауза`, `Раздача`, `progress > 0`, `downloaded_gb > 0`), чтобы удаление там не затрагивало библиотеку «Фильмы».
- **Метаданные и «Все версии» (`metadata_ratings.rs`, `App.tsx`):**
  - В `build_proxy_client_list` запущенный `AWG` добавляется как резервный fallback-клиент после `Direct` (если не задан `ForceDirect`/`never`/`off`), спасая от шторма `HTTP 429` и таймаутов по `5–18 с`.
  - В `apply_rutor_meta` проверенный `imdb_id` со страницы `RuTor` теперь заменяет устаревший/ошибочный кэшированный `tt`-идентификатор (например, кейс «В Арктику»: `tt27724113 → tt29414942`) с записью `imdb_id_replaced` в лог.
  - В `act_versions` («Все версии») добавлена очистка двуязычных склеек с хвостом (убирает `The Secret Life of Pets Ярроу` и скобки `[...]`, сохраняя чистое русское название).
- **Тайминги, старт и чистые логи (`tv_remux.rs`, `commands_tv.rs`, `music_providers.rs`, `SplashWindowApp.tsx`, `tauriBridge.ts`):**
  - Таймаут `ffmpeg probe` снижен с `12 с` до `6 с`; таймаут fallback-поиска в `refresh_torrent_seeds` снижен с `7 с` до `4 с`.
  - В `music_providers.rs` cooldown на `403` увеличен до `30 мин`, а при `>= 2` живых источниках и `>= 12` треках опрос завершается через `2,4 с` (без ожидания пустых медленных провайдеров).
  - В `SplashWindowApp.tsx` добавлен короткий опрос `getBootProgress()` (`250 мс`), чтобы заставка закрывалась сразу при `100%` вместо ожидания `WatchdogTimeout` (`4,5 с`).
  - В `tauriBridge.ts` добавлена функция `slowThresholdForCmd`: для LAN/DLNA-опросов порог `SLOW` поднят до `1800 мс`, для каста/probe/метаданных/поиска/сидов — до `6000 мс` (для локальных IPC оставлен `400 мс`).
- **Версия (`1.7.6 → 1.7.7`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `lampa_icon_offline_meta_tuning_v177`.

## [1.7.6] - 2027-01-01
- **Удаление отовсюду в 1 клик (`App.tsx`):**
  - Основная кнопка удаления (`act_delete_disk` / `list_remove`) теперь одним нажатием убирает запись сразу из **всех** плейлистов SQLite (включая `★ Избранное`, сбрасывая `in_lib`), удаляет раздачу из `MatriX` (если она там есть) и сохраняет копию в Корзину — больше не нужно удалять дважды. Действие «Убрать только из этого плейлиста» (`act_remove_list`) сохранено отдельно.
- **DLNA Smart TV: без шторма, проверка `HTTP 500` и прямой запуск `auto` (`dlna_cast.rs`, `dlna_ssdp.rs`, `App.tsx`, `useDlnaRemote.ts`):**
  - Перед `Stop` / `SetAVTransportURI` добавлен быстрый preflight-запрос `Range: bytes=0-1` к потоку `MatriX`: при `HTTP 4xx/5xx` (например, `HTTP 500` на раздаче без сидов) отправка останавливается сразу с понятной ошибкой, не вешая UPnP телевизора.
  - В режиме `auto` для `Samsung` и современных 4K ТВ включён приоритет **прямого запуска (`direct-first`)** без принудительного перекодирования `HDR10→SDR`; `remux_fallback` (включая `vh264=1` / `tm=1`) запускается только если ТВ реально отклонит прямой поток. В `detect_legacy_tv_model` добавлен явный белый список для `Crystal UHD`, `QLED`, `Neo QLED`, `The Frame`, `The Serif`, `OLED`, `Google TV`, `Android TV`.
  - В `handleCastToTv` добавлена блокировка параллельных отправок (`dlnaCastInFlightRef`), немедленный сброс старого пульта (`dlnaSession`) перед новым запуском и отказ от слепого `discoverTvs` + повторной отправки после сбоя сохранённого ТВ. В `useDlnaRemote` добавлен бэкофф опроса `GetPositionInfo` и закрытие пульта после 5 ошибок подряд (вместо 8).
- **`FilesProbe`, дубль «Все версии» и чистая транслитерация (`App.tsx`, `commands_media.rs`, `metadata_translit.rs`):**
  - Автозагрузка файлов/серий на результатах поиска (`srch-*`) выполняется только при наличии `topic_url` (убирает шторм 2,5-секундных таймаутов при сортировке выдачи); TTL отрицательного кэша в `inspect_torrent_files` увеличен с 15 до 30 минут, порог `WARN` поднят до `3000 мс`.
  - В `runSearchQuery` добавлена защита от дубля одинакового запроса в полёте / в течение `1500 мс`, а «Все версии» (`act_versions`) очищает скобки, хвосты `/ ...` и утекшие слова режиссёра из `row.artist`.
  - В `translit_latin_to_ru` добавлен фильтр английских стоп-слов и исключение окончания `-ts` множественного числа (например, `pets`), добавлен регрессионный тест для `"The Secret Life of Pets"`.
- **Версия (`1.7.5 → 1.7.6`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `delete_dlna_direct_search_translit_v176`.

## [1.7.5] - 2027-01-01
- **Плейлисты в SQLite как единственный источник правды (`releaseHelpers.ts`, `App.tsx`, `sqliteMediaRows.ts`):**
  - Добавлены `buildUnifiedReleasesPool()` и `buildPlaylistMetaRecord()`: единый пул объединяет все уникальные записи из всех плейлистов (`asrx_playlist_meta` + кэш метаданных) и живые раздачи `MatriX` (без подмешивания старых сиротских записей, которых нет ни в одном плейлисте и ни в движке). `MatriX` больше не затирает и не прячет плейлисты, а лишь добавляет живой статус (сиды, прогресс, кэш).
  - Добавлен `persistPlaylistMetaSnapshot()`: при **каждом** добавлении, создании, перемещении и отметке `★ Избранное` полный снимок карточки (название, год, тип, студия, трекер, качество, HDR, размер, файлы, `poster_url`, КП/IMDb, описание, `topic_url`, `kp_id`, `imdb_id`) сразу сохраняется в SQLite `asrx_playlist_meta`. В фоновой очереди метаданных убрано ограничение `orig.not_in_matrix`, чтобы обновления сохранялись для всех фильмов.
  - Загруженный на старте кэш `loadPlaylistMetaCache()` синхронизируется в `sqliteMetaCacheRef` через `sqliteMetaVersion`; убран залипающий `missingPlaylistRowsRef` (очередь метаданных берёт текущий список напрямую из `unifiedReleasePool`).
  - В `sqliteMediaRows.ts` убран последний технический fallback-трекер `SQLite` (заменён на `Плейлист`).
- **Одинаковые списки везде и удаление переключателя «Только в движке» (`App.tsx`, `ReleasesControlBar.tsx`):**
  - `unifiedReleasePool` подключён ко всем местам сразу: главная таблица «Фильмы» (включая «Фильмы → Все»), счётчики `releaseCounts`, бейдж «Фильмы» слева, очередь метаданных и «Настройки → Плейлисты» (теперь и слева, и справа одинаковые 11/N записей).
  - Переключатель `showMissingPlaylistRows` («Весь плейлист» / «Только в движке») полностью удалён из состояния и панели `ReleasesControlBar`, чтобы ничего не скрывало записи и не путало пользователя.
- **Версия (`1.7.4 → 1.7.5`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `single_source_playlists_v175`.

## [1.7.4] - 2027-01-01
- **Синхронные счётчики плейлиста (`App.tsx`):**
  - `releaseCounts` (бейдж «Фильмы» слева и чипы «Все / Избранное / 4K HDR / Сериалы / В кэше / Готовые») теперь учитывает объединённые записи активного плейлиста при включённом `showMissingPlaylistRows` — больше нет расхождения «Фильмы 1 / Все (1)» при «Избранное (11)» и «Записей 11». Счётчик `missingPlaylistCount` по-прежнему считается относительно живого `MatriX`.
- **Обновление описания и спокойные подписи (`releaseHelpers.ts`, `TableCellRenderer.tsx`, `ReleasesControlBar.tsx`):**
  - `updatePlaylistMetaCache()` теперь заменяет пустое описание и заглушку «описание пока не загружено» на реально загруженный текст (и не перетирает его обратно заглушкой).
  - Технические подписи `Нет в MatriX · SQLite` и `Только SQLite` / `Скрыты SQLite` заменены на понятные `в плейлисте` и `Весь плейлист` / `Только в движке` (и fallback-трекер `Плейлист`).
- **Автообновление `MatriX` и надёжный `DLNA Seek (701)` (`App.tsx`, `useDlnaRemote.ts`):**
  - Список `mediaRows` автоматически обновляется из `MatriX` после успешной отправки на ТВ (DLNA) и при возврате в «Фильмы» из «Настроек».
  - Повтор `DLNA Seek (701)` разрешён до 4 попыток (с бэкоффом `1800 + attempt * 900 мс`) даже при статусе `PLAYING`, если телевизор (например Samsung 75" Crystal UHD) ещё инициализирует индекс перемотки.
- **Фикс обрезки «Кэш RAM» (`HeaderStatusBar.tsx`):**
  - Горизонтальный скролл перенесён на внутренний контейнер чипов, а кнопка `Скрыть` закреплена справа без `sticky`-наложения — правый чип «Кэш RAM» больше не заезжает под `Скрыть`.
- **Версия (`1.7.3 → 1.7.4`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `playlist_counts_desc_dlna_ui_v174`.

## [1.7.3] - 2027-01-01
- **Автозапуск `MatriX` по требованию (`matrix_ensure.rs`, `commands_media.rs`, `commands_playback.rs`):**
  - Если `restore_last` не запустил `MatriX` при старте, а пользователь нажал «Смотреть» (локальный `:8090/stream`) или добавил торрент (`add_matrix_torrent`), `MatriX` теперь поднимается автоматически с ожиданием `/echo` (до 6 с) и логами `Автозапуск MatriX по требованию` / `MatriX готов` в «Реальном мониторе». Это же устраняет ошибку `mpv exit status: 2` (`connection refused` на мёртвом `:8090`).
- **Плеер `mpv` / `VLC` и отзывчивость UI (`mpv_ipc.rs`, `player_tracker.rs`, `process_mgr.rs`, `commands_playback.rs`):**
  - `last_mpv_log_tail()` теперь сначала извлекает реальные строки ошибок (`[e]`, `[f]`, `failed to open`, `connection refused`, `vo/gpu`, `metal`, `vulkan`, `libplacebo`, `dyld`) и отсекает шум завершения macOS (`Destroying client handle`, `Stopping RemoteCommandCenter`).
  - Уровень лога `mpv` расширен (`--msg-level=ipc=v,cplayer=v,vo=v,stream=v,all=warn`); добавлена явная метка `reason=stream_unreachable` и однократный безопасный повтор на macOS (`--vo=gpu --gpu-context=cocoa --hwdec=no`) при падении видеовыхода.
  - Добавлен безопасный `ProcessManager::stop_auxiliary_pid()` (с проверкой соответствия PID исполняемому файлу): перед запуском нового `VLC` или `mpv` предыдущий экземпляр, запущенный AsrX, закрывается (включая переключение `VLC ↔ mpv`) — больше не копятся лишние процессы `VLC` на 400+ МБ RAM.
  - `launch_tracked_player_cmd` переведён в `async` (`spawn_blocking`), чтобы не блокировать главный поток Tauri и не вызывать ложные `SLOW` задержки в `set_webview_audio_active` (~450 мс).
- **Чистота метаданных и отмена старой очереди (`metadata_match.rs`, `lan_bridge_sort.rs`, `commands_metadata.rs`, `App.tsx`):**
  - `fetch_rutor_topic_ratings`: при получении валидного HTML (`HTTP 200`, `>= 4 КБ`) через текущий маршрут (например `AWG`) даже без KP/IMDb ID (`no_ids`) поиск больше не откатывается на заблокированное `Прямое`.
  - Из вариантов названий отсеиваются мусорные теги (`Original`, `SAT`, `2x..6x`, `РУ`) и скобки с именами режиссёров перед годом (`(Юрий Морозов, Алексей Мамедов)`).
  - PDF-журналы и электронные книги (`PDF`, `DJVU`, `EPUB`, `FB2`, `MOBI`, `CBR`, `CBZ`, `журнал`) пропускаются в поиске метаданных на фронте и на бэкенде.
  - Фоновая очередь метаданных в `App.tsx` получила счётчик поколений `metaQueueGenRef` и сразу останавливается при смене вкладки, поискового запроса или топа.
- **Версия (`1.7.2 → 1.7.3`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `macos_mpv_matrix_vlc_meta_v173`.

## [1.7.2] - 2027-01-01
- **Единый умный режим VPN «Авто» (РФ напрямую, остальное через VPN) (`vpn_route_rules.rs`, `vpn_split.rs`, `amnezia_box_builder.rs`):**
  - Добавлен единый словарь `vpn_route_rules.rs`: LAN и пользовательский `custom_direct_domains` идут напрямую; `.onion` → Tor; пользовательский `custom_proxy_domains` и приоритетный список трекеров/заблокированных сервисов (`rutracker`, `rutor`, `nnmclub`, `lostfilm`, `jacred`, `youtube`, `tmdb`, `imdb`, `wikidata`, `spotify`, `soundcloud`, `deezer`, `github` и др.) идут через VPN; домены РФ (`.ru`, `.su`, `.рф`, `.by`, `.kz` и популярные РФ-сервисы/CDN `yandex.net`, `vk.com`, `hitmotop.com`, `sefon.pro`, `drivemusic.club`, `habr.com`, `okko.tv` и др.) идут напрямую; все неизвестные домены по умолчанию идут через VPN.
  - Добавлен временный кэш автообучения маршрутов (TTL 12 ч) с тихой записью в «Реальный монитор»: если прямой запрос получил признак блокировки (timeout/reset/TLS/403/451) и прокси сработал, домен временно переводится на VPN.
  - Те же самые списки `RU_DIRECT` и `FORCE_VPN` подключены в `amnezia_box_builder.rs` для `BypassRuLan` вместе с разделением `dns.rules` (`dns-direct` для прямых доменов, `dns-remote` для остальных; безопасный откат при `ResolveRuleMode::None`).
  - На единую политику переведены `music_stream_proxy.rs` (убран отдельный `prefer_direct_first`), `libreget_probe.rs` / `libreget_runner.rs` (по-URL `resolve_libreget_proxy_for_url`), `metadata_ratings.rs` и `updater_net.rs`.
- **Укрепления VPN, системного прокси и macOS (`os_utils.rs`, `process_guard.rs`, `sidecar_logs.rs`, `awg_config.rs`, `amnezia_box_config.rs`, `process_mgr.rs`, `vpn_failover.rs`, `boot.rs`, `build-tauri.yml`):**
  - Ошибки включения системного прокси больше не проглатываются (`process_mgr.rs`, `vpn_failover.rs`, `boot.rs`): пишутся в «Реальный монитор» и (в failover) в «Уведомления».
  - На macOS `networksetup` включает прокси только на активной службе маршрута по умолчанию (`route -n get default`), а при выключении чистит все службы с loopback-прокси `127.0.0.1`. Добавлен дисковый маркер владельца `UserData/vpn/system_proxy_owned.json` — после краша / Force Quit остаточный системный прокси сбрасывается при следующем запуске.
  - При падении `amnezia-box` или 2 неудачных проверках туннеля с выключенным `auto_failover` программа больше не оставляет «мёртвый» системный прокси, а сбрасывается на прямой интернет с уведомлением (без перебора других профилей).
  - Реализован Unix-поиск PID через `ps -axo pid=,ppid=,command=` в `platform/process_guard.rs` (очистка осиротевшего `amnezia-box` на macOS/Linux) и короткое ожидание `SIGTERM` (400 мс) перед `SIGKILL` (`wait_or_kill_child`).
  - `verify_awg_child` ждёт до 3 с и возвращает явную ошибку, если порт не открылся; `raw_full_json` теперь проверяется через `amnezia-box check`; в `build-tauri.yml` добавлен smoke-тест `amnezia-box version` для macOS; сообщения об отсутствии бинарников адаптированы под non-Windows.
- **Версия (`1.7.1 → 1.7.2`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md`, `VpnTorSettingsPanel.tsx` и QA-сценарий `smart_vpn_and_macos_hardening_v172`.

## [1.7.1] - 2027-01-01
- **Новый дефолтный пресет «Лайт» (v8) (`litePresetSnapshot.ts`, `argusCatalog.ts`, `App.tsx`):**
  - Встроен актуальный снимок «Лайт» с полным визуалом `v1.7.0` (`argus_graphite`, `#38bdf8`, `icon_system`, `downloads_top`, `movies_top`, `libreget_top`, порядок нижнего бара, `width_mode: "auto"`, `date_format: "dd.mm.yy"`, `hover_freeze: true`, `sidebar_power_expanded: true`, `left_blocks.audio: false`, включая `releases::pl:mine`).
  - Убрано принудительное `audio: true` в `buildBuiltinLitePreset()` — теперь уважается значение из пресета (`false`).
  - Миграция обновлена до `asrx.lite_preset_sync_v8` с принудительным применением нового «Лайт» и контрольной записью `Обновлён пресет Лайт (v8)` в «Реальный монитор».
- **Исправления по логу `v1.7.0`:**
  - **`metadata_ratings.rs`:** список `rejected_tts` запрещает повторное принятие отклонённого `tt` в шаге 6 (`cin_srch_skip_rejected`); устаревшие кэш-записи до `v1.6.98` с `rejected(year:` и `imdb_tsv(` без `skipped:cin_rejected` автоматически инвалидируются; `kp_xml` может перезаписывать неподтверждённый (без `imdb_id`) отличающийся рейтинг IMDb с логом `imdb_overwrite`.
  - **`metadata_ruwiki.rs`:** усилен фильтр не-медиа (отклоняются кинокомпании, студии, франшизы и заголовки с суффиксами `Entertainment` / `Productions` / `Pictures` / `Studios`).
  - **`mediaEpisodes.ts`:** `SERIES_TITLE_RE` и `isLikelySeriesRow` теперь учитывают `[S01]`, `-s01-`, `01x01-02-iz-08` в названии, релизе и `topic_url`.
  - **`useHumPlayer.ts`:** фоновый префетч следующего трека (`yt-dlp`) откладывается на `7000 мс` активного воспроизведения и отменяется при паузе/переключении.
  - **`search_rutor_top.rs` и `search.rs`:** таймаут на каждое clearnet-зеркало RuTor `/top` снижен до `4.5 с`, ожидание `JacRed Top` в `fetch_top24('24h')` ограничено `3.5 с`, добавлены замеры `rutor=...ms` / `jacred=...ms` в источник.
  - **`navTreeMeta.ts`:** подпись «Настройки» обновлена с `Sidecar Hub (11 движков)` на `Sidecar Hub (10 движков)`.
- **Версия (`1.7.0 → 1.7.1`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `lite_v8_and_log_fixes_v171`.

## [1.7.0] - 2027-01-01
- **Полная фиксация всего визуала в пресетах (`WorkspacePreset`, `presetDesignSanitize.ts`, `workspacePresets.ts`, `LeftSidebar.tsx`, `LayoutConstructorPanel.tsx`, `App.tsx`):**
  - В `design_snapshot` добавлены `theme`, `accent`, `use_system_accent` и полный `icon_system` (сетка, прозрачность швов, стили и анимации для заставки, шапки и иконок ОС).
  - В `WorkspacePreset` добавлены `width_mode`, `date_format`, `hover_freeze`, `show_dev_toolbar`, `sidebar_power_expanded`, `nav_tree_mode`, поля `collapsed`/`scope` в `zone_styles`, а также полное сохранение/применение `tab_zone_overrides` (`visible`, `collapsed`, `grid`, `capsules`, `scope`).
  - В `LeftSidebar.tsx` добавлена живая синхронизация блока «Питание / ОЗУ» по событию `asrx:sidebar-power-expanded`, а в `App.tsx` — живое применение `nav_tree_mode` и расширенный лог в «Реальный монитор».
  - Полная обратная совместимость со старыми JSON-пресетами: отсутствующие поля не перезаписывают текущие значения.
  - Санитайзеры вынесены в `src/utils/presetDesignSanitize.ts`, чтобы соблюдать лимит размера файлов (`AGENTS.md`).
- **Версия (`1.6.99 → 1.7.0`):** синхронно повышена, обновлены `HANDOFF.yaml`, `SPEC.md`, `ATLAS.md` и QA-сценарий `full_visual_preset_v170`.

## [1.6.99] - 2027-01-01
- **Разделённые кнопки (split-button) для «Топов» и «Плейлистов» (`ActiveTopFeedWidget.tsx`, `ActivePlaylistWidget.tsx`, `topFeedsCatalog.ts`, `argus-layout.css`, `App.tsx`):**
  - В обеих версиях виджетов (`card` и `chip`) кнопка разделена вертикальной линией: левая часть выполняет переход/обновление в 1 клик без раскрытия списка, правая часть со стрелкой `▾` (расширена до `34px` на узких экранах и Android) открывает выпадающее меню.
  - Для «Топы» (`Фильмы`), «Топы RuTor» (`Оффлайн загрузки`) и «Подборки / Топ клипов» (`LibreGet`, раздельно для видео и аудио) последний выбранный топ сохраняется в `localStorage`. В неактивном состоянии на кнопке отображается именно название последнего выбранного топа (приглушённо), клик слева сразу открывает его, а повторный клик слева по уже открытому топу обновляет подборку.
  - Для «Плейлист» во всех медиа-вкладках (включая возврат к загрузкам при активном `downloads_top` и возврат к плейлисту в `LibreGet` при активном поиске/подборке) клик слева мгновенно возвращает к выбранному плейлисту, не открывая меню.
  - Добавлено логирование быстрого перехода/обновления и открытия списков в «Реальный монитор».
- **Версия (`1.6.98 → 1.6.99`):** синхронно повышена на `+0.01`, обновлены `HANDOFF.yaml`, `SPEC.md` и QA-сценарий `split_top_playlist_v99`.

## [1.6.98] - 2027-01-01
- **Единый секционный парсер `rutor.info/top` и кэш всех 18 категорий (`search_rutor_top.rs`, `search_rutor.rs`, `search.rs`):**
  - Снят глобальный лимит в 100 строк для `/top`: HTML разбирается по заголовкам `<h2>` (с байт-безопасным ASCII-поиском) на все 18 рубрик за 1 HTTP-запрос с общим 10-минутным кэшем (`cache`/`network` и число секций в «Реальном мониторе»).
  - `Топ 24ч` теперь берёт строго первую секцию страницы (+ JacRed).
- **Объединённый виджет «Топы» в «Фильмах» и новый «Топы RuTor» в «Оффлайн загрузках» (`topFeedsCatalog.ts`, `ActiveTopFeedWidget.tsx`, `topStatusRegistry.ts`, `HeaderStatusBar.tsx`, `App.tsx`):**
  - В меню «Фильмы → Топы» добавлены заголовки-группы: *Подборки* (с уточнёнными подписями `Сериалы (по сидам)` / `Российские (по сидам)` без дублирования `/top`) и 11 видео-категорий *Категории RuTor /top* (`Зарубежные фильмы`, `Наши фильмы`, `Научно-популярные`, `Зарубежные сериалы`, `Наши сериалы`, `Телевизор`, `Мультипликация`, `Аниме`, `Иностранные релизы`, `Спорт и Здоровье`, `Юмор`).
  - В «Оффлайн загрузках» добавлен виджет `downloads_top` (с миграцией `asrx.top_status_add_dl_top_v1`) для не-видео разделов: `Музыка`, `Игры`, `Софт`, `Хозяйство и Быт`, `Книги`, `Другое`. Для них отключён авто-поиск КП/IMDb (в `skipTypes` добавлен тип `Книга`).
  - Добавлено логирование открытия меню и переключения рубрик в «Реальный монитор».
- **Фикс прозрачности и отката `cin_rejected` / `imdb_tsv` (`metadata_ratings.rs`):**
  - Если `cinemeta` отклоняет `tt` по году, `imdb_tsv` теперь явно помечается `(skipped:cin_rejected)` вместо загадочного `8.1 → no_rating`. При пустом `kp_xml` спорный `imdb_id` сбрасывается (`tt_cleared(...):cin_year_mismatch`), чтобы каскад мог найти правильное совпадение по названию и году.
- **Версия (`1.6.97 → 1.6.98`):** синхронно повышена на `+0.01`, обновлены `HANDOFF.yaml`, `SPEC.md`, `ATLAS.md` и QA-сценарий `rutor_top_sections_v98`.

## [1.6.97] - 2027-01-01
- **Фикс ошибок сборки TypeScript (`tsc --noEmit`) и Rust (`cargo check` на Linux/Windows/Android):**
  - `src/data/argusCatalog.ts`: добавлен обязательный fallback для `zones` в `buildBuiltinLitePreset()` (устранена ошибка `TS2322` `WorkspacePreset`).
  - `src/hooks/useHumPlayer.ts`: сброс `resolvingTrackIdRef.current = ''` вместо `null` (`TS2322`).
  - `src-tauri/src/backend/libreget_runner.rs`: добавлен импорт `std::sync::atomic::{AtomicU64, Ordering}` (`E0433`).
  - `src-tauri/src/backend/lan_bridge.rs`: исправлен fallback `android_tools::tools_info().ffmpeg_path` (`String` → `PathBuf::is_file()`, убрана `E0599`) и добавлен поиск `libffmpeg.so`.
  - `src-tauri/src/backend/updater_apply.rs`: заменён `SYNCHRONIZE` на `PROCESS_SYNCHRONIZE` из `windows_sys::Win32::System::Threading` (`E0425` на Windows).
- **Версия (`1.6.96 → 1.6.97`):** синхронно повышена на `+0.01`.

## [1.6.96] - 2027-01-01
- **Фикс 2 ошибок компиляции Rust (`E0425`):**
  - `src-tauri/src/backend/hum_ytm.rs`: `module` → `module_key` в вызове `log_module_event`.
  - `src-tauri/src/backend/libreget_bridge.rs`: добавлен импорт `ParsedHttpRequest` из `lan_bridge_http`.
- **Версия (`1.6.95 → 1.6.96`):** синхронно повышена на `+0.01`.

## [1.6.95] - 2027-01-01
- **Пакет 4 — финальное закрытие остатков аудита:**
  - **Android `ffmpeg`, `mpv`, музыка и скорость `rqbit` (`lan_bridge.rs`, `mpv_ipc.rs`, `music.rs`, `rqbit_client.rs`):** поиск `libffmpeg.so` на Android в `stream_ffmpeg_remux`; проверка `child.try_wait()` в `hum_mpv_play`; потоковое сохранение музыки с лимитом `200 МБ` и реальным расширением вместо жёсткого `.mp3`; перевод `speed_dl_mb`/`speed_ul_mb` из Мбит/с в МиБ/с (убрано завышение в 8×).
  - **Метаданные, провайдеры и атомарность (`metadata_open_ratings.rs`, `metadata_cascade.rs`, `music_providers.rs`, `commands.rs`, `commands_modules_ext.rs`):** продолжение перебора прокси при пустом `HTTP 200`; единичный `404`/`timed out` больше не банит муз. провайдера на 15 мин; уникальный PID+seq `.tmp` в `atomic_write_json` без предварительного `remove_file`; запись ошибки запуска VPN в «Реальный монитор» при `save_vpn_config`.
  - **Фронтенд (`tabStateStore.ts`, `portableUiState.ts`, `tabPlaylistsStore.ts`, `argusCatalog.ts`, `modulesExtBridge.ts`, `BottomStatusBar.tsx`, `HeaderStatusBar.tsx`):** `invalidateTabStateMemCache()` при гидратации `ui_state.json`; пропуск пустых записей/событий в `syncFavoritesItemKeys` и устранение двойного диспатча в `setActiveLocalTabPlaylist`; `try/catch` для `LITE_PRESET_RAW_JSON`; `isTauriRuntime()` проверки во всех preview fallback методах `modulesExtBridge`; очистка `window` drag-листенеров при размонтировании статус-баров.
- **Версия (`1.6.94 → 1.6.95`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `pkg4_audit_final_v95`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.94] - 2027-01-01
- **Пакет 3 — процессы, локальные мосты, аудиоплееры, инспектор и таблицы (по итогам аудита):**
  - **Процессы и автообновление (`process_mgr.rs`, `boot.rs`, `updater_apply.rs`, `libreget_runner.rs`):** проверка `exe` перед `kill_pid_tree` по старым `.pid`; `boot.rs` не перезапускает отключённые сайдкары; `cleanup_after_update` реально ждёт завершения `--wait-pid` (до 10 с); добавлен счётчик `lg_<ms>_<seq>` против коллизий ID задач.
  - **Локальные мосты, фильтры и кодеки (`hum_audio_proxy.rs`, `lan_bridge.rs`, `libreget_bridge.rs`, `lan_bridge_sort.rs`, `matrix.rs`, `hum_audio_chunk.rs`, `hum_lyrics.rs`, `torrent_bencode.rs`, `tv_remux.rs`):** циклы `accept()` больше не завершаются на разовой ошибке; `ffmpeg remux` отвечает `502` при 0 байт до заголовков; фильтр `"va "` проверяет границу слова (не режет `Nova`/`Diva`/`Java`/`Lava`); `hum_audio_chunk` не шлёт `206` без `Content-Range` и проверяет статус upstream; `hum_lyrics` не кэширует сетевой сбой на 30 дней; `checked_add` в bencode; `stderr` `ffmpeg` дренируется полностью.
  - **Аудиоплееры (`useMusicDeck.ts`, `useHumPlayer.ts`, `useLibreGetAudioPlayer.ts`):** сброс `lastResolvedRawRef` в `stopAndClearAudio` и `currentTrack` в deps; сброс `resolvingTrackIdRef` в `stop()` и безопасный `removeFromQueue` вне апдейтера `setQueue`; `togglePlay` ставит `isPlaying(true)` только после успешного `el.play()`, убран двойной тост.
  - **UI, инспектор, таблицы и плейлисты (`RightInspector.tsx`, `UnifiedTableV2.tsx`, `ThemeQuickToggle.tsx`, `PlaylistItemsPane.tsx`, `PlaylistsSettingsPanel.tsx`, `tablePresets.ts`, `App.tsx`):** «Выбрать все» и «Воспр.» на вкладке «Файлы» учитывают «Только видео»; стрелки ↑/↓ учитывают высоту липкой шапки; меню тем переворачивается вверх у нижнего края экрана; сброс `checked` при смене плейлиста, запрет переноса на самого себя и показ реального имени нового плейлиста; различающиеся подписи в `MANAGED_TABS` и валидация `sortStack`; массовые действия `ReleasesControlBar` работают по `visibleRows`.
- **Версия (`1.6.93 → 1.6.94`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `pkg3_processes_bridges_players_ui_v94`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.93] - 2027-01-01
- **Пакет 2 — сеть, VPN, Tor, WebDAV и безопасность (по итогам аудита):**
  - **YouTube через Tor и строгий VPN (`youtube_route.rs`, `hum_ytm.rs`, `poster_proxy.rs`, `libreget_probe.rs`, `search.rs`):** «Прямое» больше не исключает `Tor` в `order_youtube_clients_for` (исправлен пустой список в `vpn_only`); закрыты прямые откаты при `mod_vpn == "vpn"` / `always`; `search.rs` не кэширует fallback на `Top24` под ключами расширенных коллекций.
  - **`Win Прокси` (`App.tsx`):** переключение `AWG ↔ Tor` при включённом `Win Прокси` сразу вызывает `setWindowsSystemProxy(true, ...)` с логом и тостом (устранён рассинхрон UI и ОС).
  - **VPN watchdog и парсеры (`vpn_failover.rs`, `vpn_split.rs`, `vpn_parsers.rs`):** `auto_failover == false` запрещает автоматический сброс в прямой интернет при остановке/таймаутах; `is_lan_host` покрывает `172.16.0.0/12`, `169.254.0.0/16` и `[::1]`; `trojan://`/`hy2://` сохраняют полный `user:pass`.
  - **WebDAV (`webdav_sync.rs`, `webdav_db.rs`):** проверка активного чужого `.sync.lock` (< 120 с); `sync_manifest.json` на сервере и локально обновляется только при отсутствии ошибок; обновление `name`/`position`/`sort_mode` плейлистов учитывает `updated_at`.
  - **Безопасность локальных мостов и прокси (`poster_proxy.rs`, `libreget_bridge.rs`, `lan_bridge_playback.rs`, `lan_security.rs`):** ручной цикл редиректов (до 3) с проверкой `is_public_http_url` на каждом шаге и потоковое чтение с лимитом `MAX_IMAGE_BYTES`; проверка `Origin` на `POST /api/download`; проверка `publish_tv_sync` на `/viewed` (`add`/`rem`/`delete`); проверка `%2e`/`%2f`/`%5c` в `has_path_traversal`.
- **Версия (`1.6.92 → 1.6.93`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `pkg2_network_vpn_webdav_sec_v93`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.92] - 2027-01-01
- **Пакет 1 — исправление критичных крэшей, зависаний и потерь данных (по итогам аудита):**
  - **Зависания single-flight (`metadata_cache.rs`, `metadata_ratings.rs`, `hum_stream_cache.rs`):** `Notify::notify_waiters()` заменён на `tokio::sync::watch::channel(false)`, полностью исключая lost-wakeup deadlock при параллельных запросах рейтингов и аудиопотоков Hum/Музыки.
  - **UTF-8 паники (`search_rutracker.rs`, `music_resolve.rs`):** срезы по байтовым смещениям (`1200`, `1`, `220`) приведены к безопасным границам `is_char_boundary`.
  - **Безопасная Корзина (`db_trash.rs`, `commands_trash.rs`):** добавлен `peek_trash_items` и транзакционный `delete_trash_items`; записи удаляются из `asrx_trash` только после успешного восстановления (если MatriX оффлайн или API вернул ошибку — запись остаётся в Корзине с `warn` в Мониторе). При битом `row_json` подставляется полный шаблон `MediaRow`.
  - **Целостность плейлистов и кэша (`db_playlists_move.rs`, `playlist_restore.rs`):** `transfer_music_playlist_track` проверяет существование целевого плейлиста до переноса; `meta_record_to_missing_row` сохраняет `topic_url`, `kp_id`, `imdb_id`.
  - **Фронтенд (`App.tsx`, `DownloadsInspectorTabs.tsx`, `RightInspector.tsx`, `UnifiedTableV2.tsx`, `releaseHelpers.ts`, `tableCellValue.ts`, `useLibreGetWorkspace.ts`):** устранён бесконечный цикл `resolve_media_metadata` при `selected_fetch_policy === 'always_refresh'`; добавлены явный лог/тост при ошибках `★ Избранного` и удаления из MatriX (с откатом строк при сбое); нормализация `trashRows` и защитные проверки `row.files`, `row.infohash`, `row.title`, `url`/`extractor`.
- **Версия (`1.6.91 → 1.6.92`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `pkg1_critical_fixes_v92`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.91] - 2027-01-01
- **Фикс сбоя при открытии вкладки «История» (`Cannot read properties of undefined (reading 'length')`):**
  - **`db_media_pos.rs`:** при автозаписи позиции DLNA/LAN в `asrx_history` теперь записывается полный `MediaRow`-совместимый JSON (с `files: []`, `raw_name`, `year`, `tracker`, `quality`, `hdr`, `size_gb`, `progress`, `poster_code`, `poster_tint` и т.д.) вместо 7 урезанных полей.
  - **`db.rs` (`list_history`):** автоматическое дозаполнение недостающих полей в уже существующих урезанных записях `asrx_history`, чтобы старые БД открывались без сброса.
  - **`App.tsx` (`mergeDbStates`), `RightInspector.tsx`, `tableCellValue.ts`:** нормализация строк при слиянии и безопасные проверки `Array.isArray(row.files)` / `row.raw_name || row.title` (исправлены падения на `row.files.length` и `row.files.slice`).
  - **`ErrorBoundary.tsx`:** логирование пойманного сбоя рендера (`stack` + `componentStack`) в «Реальный монитор» и вывод стека компонентов на экране ошибки.
- **Версия (`1.6.90 → 1.6.91`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `history_partial_row_fix_v91`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.90] - 2027-01-01
- **Фикс сборки Vite / Tailwind CSS (`src/styles/argus-layout.css`):** исправлен разорванный блок `.z7-bar` (в `v1.6.87` правило `.z7-bar.is-reordering-widgets` было вставлено внутрь `.z7-bar`, оставив свойства и закрывающую `}` вне селектора — `CssSyntaxError: Missing opening {`); убран дубликат `overflow-x: auto`.
- **Версия (`1.6.89 → 1.6.90`):** синхронно повышена на `+0.01`.

## [1.6.89] - 2027-01-01
- **Сохранение `topic_url`, `kp_id` и `imdb_id` в SQLite (`asrx_playlist_meta`):**
  - **Схема и запись SQLite (`db_playlist_meta.rs`):** добавлены поля `topic_url`, `kp_id`, `imdb_id` с идемпотентными миграциями `ALTER TABLE`, защитой от перезаписи непустых значений при конфликте (`ON CONFLICT`), возвратом в `get_playlist_meta_map` и экспортом в `export_playlist_meta_for_ui`.
  - **Бэкенд метаданных (`metadata_cascade.rs`, `metadata_ratings.rs`):** в `ResolvedMetadata` добавлены `kp_id` и `topic_url` (сохраняется явный или восстановленный RuTor `topic_url` в `CachedRatings` и возвращается во фронтенд).
  - **Фронтенд и мгновенная гидратация (`metadata.ts`, `argus.ts`, `releaseHelpers.ts`, `sqliteMediaRows.ts`, `parityBridge.ts`, `tauriBridge.ts`, `App.tsx`):** `topic_url`, `kp_id` и `imdb_id` гидратируются в `MediaRow` сразу из SQLite при холодном старте (`buildInstantMediaRowsFromSqlite` и `mergeDbStates`), сохраняются в `mediaRows` autosave, очереди метаданных, клик-фетче и обработчике `RightInspector`. Повторные открытия и «Обновить инфо» сразу передают сохранённый `topic_url`, избегая повторного поиска по RuTor/RuWiki.
- **Версия (`1.6.88 → 1.6.89`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `sqlite_topic_kp_imdb_persist_v89`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.88] - 2027-01-01
- **Исправления по логу `v1.6.86` (транслит длинных названий, повтор `kp_xml`, дубли `isSeries` и `orig=`):**
  - **Многословный транслит (`metadata_translit.rs` + unit-тесты):** лимит слов поднят `3 → 7` (и букв `32 → 60`), добавлены русские предлоги/маркеры транслита (`" i "`, `" v "`, `" na "`, `" po "`, `" iz "`, `" ot "`, `" s "`, `" k "`, `" uznik"` и др.) — теперь `Garri Potter i uznik Azkabana` переводится в `гарри поттер и узник азкабана` (английские названия вроде `Harry Potter and the Prisoner of Azkaban` по-прежнему пропускаются).
  - **Восстановление RuTor по транслиту и очистка логов (`metadata_ratings.rs`):** `recover_rutor_topic_url` теперь вызывается и для распознанного транслита (`rutor_tr=...`), убран дублирующийся тег `orig=unk | orig=unk`, исправлена подпись источника (`TVMaze` → `RuTor / KP` или `RuTor / KP / IMDb`, если рейтинг пришёл из КП/RuTor).
  - **Повтор `kp_xml` (`metadata_open_ratings.rs`):** при пустом ответе `-/-` с `HTTP 200` выполняется 1 повтор через `300 мс` (с тегом `,r1` в Мониторе).
  - **Без дублей `isSeries=true/false` (`metadataBridge.ts`, `App.tsx`):** клик-фетч использует `isLikelySeriesRow(target)` (как инспектор и очередь), а `inflightMetaRequests` дедуплицируется по `ih:{infohash}`.
- **Версия (`1.6.87 → 1.6.88`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `metadata_translit_kp_retry_v88`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.87] - 2027-01-01
- **Нижний статус-бар: перетаскивание всех виджетов без распорки, «Службы», «Питание» и мини-аудиоплеер:**
  - **DnD и удаление внутреннего отступа (`BottomStatusBar.tsx`, `argus-layout.css`):** полностью убрана внутренняя распорка (`flex: 1`) — все виджеты идут подряд слева направо и свободно перетаскиваются мышкой (`pointerType=mouse`, порог `6 px`, вертикальный маркер вставки, защита от случайного клика `180 мс`, сохранение в `layout.bottom_status_widgets`, лог в «Реальный монитор»). Шестерёнка закреплена справа с горизонтальным скроллом на узких экранах.
  - **Новые портальные виджеты снизу (`QuickStatusPopovers.tsx`):**
    - **`services` («Браузер · Службы»):** дублирует список служб из левой панели с копированием LAN-адресов (`✓`) и обновлением статуса (`matrix`/`rqbit`), раскрывается вверх.
    - **`power` («Питание / ОЗУ»):** дублирует сетку `3×2` (`MatriX`, `Загрузки`, `Tor`, `P2P`, `Lampa`, `AWG`) и `Win Прокси` (`Amnezia :10808` / `Tor :10809`) с единым синхронным состоянием между левым меню и нижним баром.
    - **`mini_player` (мини-аудиоплеер):** компактные кнопки `◀ / ▶ / ▶|` и название трека в строке; клик раскрывает поповер вверх с обложкой, перемоткой, временем, лайком, звуком, текстом и стопом. На узких экранах (`< 640 px`) кнопки `Службы`, `Питание` и `Плеер` остаются доступными.
  - **Общий state и миграция (`argus.ts`, `BarsConfigSubPanel.tsx`, `LeftSidebar.tsx`, `App.tsx`, `litePresetSnapshot.ts`):** вынесены `sharedPowerModes`, `sharedMiniAudio`, `handleSharedTogglePower`, `winProxyTarget`; добавлена разовая миграция `asrx.bottom_status_extras_v1`.
- **Версия (`1.6.86 → 1.6.87`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `bottom_bar_dnd_power_services_miniplayer_v87`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.86] - 2027-01-01
- **Улучшения стабильности DLNA и Smart TV:**
  - **Параллельный опрос пульта (`dlna_remote.rs`):** `GetPositionInfo` и `GetTransportInfo` выполняются одновременно через `tokio::join!` (время ожидания снижено с `5.4 с` до `3.2 с`).
  - **Автовосстановление SSDP multicast (`dlna_server.rs`):** каждые `24 с` проверяется текущий `lan_ip`; при смене сети (пробуждение после сна, переключение Wi-Fi/Ethernet, VPN) или неудачном первом бинде сокет переподключается к multicast-группе и отправляет `ssdp:alive`.
  - **Определение старых LG/Sony (`dlna_ssdp.rs`):** расширен `detect_legacy_tv_model` (`LG LA/LB/LN/LM/LW/LS/LK/LD`, `Sony KDL-*`, `webOS 1/2`, `bravia internet`) без ложных срабатываний на современные OLED/QLED/KD-/XR-; добавлены unit-тесты.
  - **Debounce перемотки (`DlnaRemoteBar.tsx`):** `commitSeek` схлопывает быстрые клики `-30с`/`+30с` и движение ползунка в один `Seek` SOAP-запрос (`220 мс`), защищая старые ТВ от `701`/`429`.
  - **Пульт при касте музыки (`App.tsx`):** отправка трека на DLNA ТВ из `MusicDeckBar` теперь открывает `DlnaRemoteBar` и логирует действие в «Реальный монитор».
- **Примечание:** переключатель `encoderMode` (`auto` / `cpu`) в «Настройки → Загрузки и Lampa» уже присутствовал в `DownloadsLampaPanel.tsx` и оставлен без дублирования.
- **Версия (`1.6.85 → 1.6.86`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `dlna_stability_v86`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.85] - 2027-01-01
- **Строгий парсинг года, единый кэш `v11` и защита от «франкенштейна» в метаданных:**
  - **Новый модуль `src-tauri/src/backend/metadata_parse.rs` (+ Rust unit-тесты):** приоритет года в скобках `(YYYY)` / `(2023-2026)` и `[YYYY]` (правильно разбирает `1917 (2019)` и `2012 (2009)` без ложного захвата числа из названия), определение `OriginHint` (`ru` / `foreign` / `unk` по латинскому оригиналу, маркерам озвучки и тегам РФ), безопасная UTF-8 очистка релизных хвостов (`от ExKinoRay`, `| D, P | HDrezka Studio`), единый допуск `max_year_diff_for_query` (`±1` для 1-словных), `is_recent_release_year` (короткий TTL `12 ч` для новинок без оценок).
  - **Единый ключ кэша `v11|` с `disambig` (`en_title`) в обоих модулях (`metadata_ratings.rs`, `metadata_cascade.rs`):** устраняет коллизии омонимов (например, «Праздники (2023)» и «Праздники / Holi Day (2023)»).
  - **Запрет статей/кандидатов без года и «франкенштейна» (`metadata_ruwiki.rs`, `metadata_open_ratings.rs`, `metadata_cascade.rs`, `metadata_ratings.rs`):** статьи RuWiki без года отклоняются при известном `year_hint` (кроме явного `(фильм, YYYY)` в заголовке); IMDb Suggest, Cinemeta и TVMaze требуют год при `strict_year`; `fetch_cinemeta_by_id` проверяет год и отклоняет чужой `tt` с диагностикой `rejected(year:X!=Y)` (и сбросом ненадёжного `imdb_id`); `merge_cascade_meta` не смешивает поля из фильмов с расхождением года `> 1`; в «Реальный монитор» добавлен тег `orig=ru|foreign|unk`.
- **Версия (`1.6.84 → 1.6.85`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `metadata_v11_strict_match_v85`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.84] - 2027-01-01
- **Увеличение только значков действий до `200%`, динамическая граница описания и закрытие левой панели до края:**
  - **Отдельный масштаб значков действий (`tableV2.ts`, `mediaText.ts`, `tablePresets.ts`, `RowSizeSliders.tsx`, `TablesConfigSubPanel.tsx`, `TableV2Modal.tsx`):** добавлен `expandedIconScalePct` (`80%..200%`, шаг `5%`) и ползунок **«Размер значков действий»** — увеличивает **только** векторные SVG-значки и кнопки (`TableCellRenderer.tsx`, `argus-table.css`), не меняя шрифт названия (старый ползунок переименован в «Масштаб текста верхней строки»). Сохраняется в пользовательских пресетах таблиц.
  - **Динамическая граница описания и автоширина action-колонок (`UnifiedTableV2.tsx`):** горизонтальная граница между верхней строкой и описанием больше не фиксирована — по мере роста значков она плавно опускается (всегда оставляя `>= 40 px` под описание), а ширина `action_btn`-колонок расширяется пропорционально (`ceil(26 * scale + 12)`), чтобы значки до `200%` не обрезались.
  - **Закрытие левой панели как правой (`LeftSidebar.tsx`, `App.tsx`, `EdgeRestoreHandle.tsx`, `argus-layout.css`):** перетаскивание левого разделителя при `rawW < 110 px` приглушает панель (`closing-preview`) и при отпускании полностью скрывает её (`zones.left_nav.visible = false`) без потери `left_nav_px`; двойной клик по разделителю сворачивает/возвращает панель; добавлен язычок возврата посередине края (`panelLabel="левую панель"`, клик и вытягивание к центру, работает в `swapped`-режиме; скрыт при `nav_position=top` и `android`).
- **Версия (`1.6.83 → 1.6.84`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `icon_scale_200_and_left_edge_v84`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.83] - 2027-01-01
- **Перетаскивание всех верхних виджетов, выпадающие «Топы» (Фильмы и LibreGet) и закрытие правой панели до края:**
  - **Drag & Drop всех виджетов (`HeaderStatusBar.tsx`, `topStatusRegistry.ts`, `argus-layout.css`):** снято закрепление правых виджетов — `module_vpn`, `theme_toggle`, `context_status`, `hum_proxy`/`hum_engine`/`hum_buffer`, `lg_queue`/`lg_ytdlp`/`lg_bridge`, `movies_top`, `libreget_top` и все карточки/чипы теперь живут в едином массиве `perSection[section]` и свободно переставляются мышкой (pointer-drag с порогом `6 px`, вертикальный акцентный маркер вставки, защита от случайного клика после drag, сохранение и лог в «Реальный монитор»).
  - **Выпадающие виджеты «Топы» вместо полос (`ActiveTopFeedWidget.tsx`, `topFeedsCatalog.ts`, `ActivePlaylistWidget.tsx`, `App.tsx`, `LibreGetView.tsx`):** удалены отдельные полосы `MoviesTopBar` и `LibreGetTopBar` (освобождено `~48 px` высоты под таблицы). Весь выбор подборок (Фильмы: 8 топов + поиск + «Моя библиотека»; LibreGet: 12 видео- и 12 аудио-подборок + сброс) перенесён в раскрывающиеся портальные виджеты в верхнем статус-баре. Выбор плейлиста в «Фильмах» автоматически выходит из топа, а при активном топе карточка «Плейлист» приглушается.
  - **Правая панель: закрытие до края + двойной клик + язычок возврата (`EdgeRestoreHandle.tsx`, `PanelSplitter.tsx`, `App.tsx`, `ArgusIcon.tsx`):** при перетаскивании до `rawW < 140 px` панель тускнеет и при отпускании скрывается без потери сохранённой ширины `inspector_px`; двойной клик по разделителю сворачивает/возвращает панель; добавлен язычок посередине края (клик или вытягивание к центру, работает в `swapped`-режиме, в «Настройках» и на узких/touch экранах); добавлена недостающая иконка `chevron-left` в `ArgusIcon.tsx`.
  - **Миграция и пресет `Лайт` (`topStatusRegistry.ts`, `litePresetSnapshot.ts`):** добавлена разовая миграция `asrx.top_status_drag_all_v1`, обновлён встроенный снимок `Лайт`.
- **Версия (`1.6.82 → 1.6.83`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `top_bars_dnd_and_edge_handle_v83`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.82] - 2026-12-31
- **Пресет «Лайт» по умолчанию, перенос пользовательского снимка и очистка чекбоксов:**
  - **`litePresetSnapshot.ts`:** перенесён актуальный снимок «Лайт» (все 17 `perTab`, вкл. `releases::pl:favorites`, `active_playlist` во всех 5 разделах `top_status_config`, `tab_center_slots.settings.widgets = false`, восстановлен `tab_center_slots.offline_downloads`, `act_pick_files` + `season_episodes` left в `releases::pl:mine`, порядок кнопок в `history`).
  - **Очистка и нормализация снимка:** выключен `select_cb` и сброшен `checkboxMode: "always" → "hover"` во всех вкладках (`libreget`, `my_tracks`, `offline_downloads` и др.), удалено неиспользуемое поле `doubleClickAction`, в `releases` возвращена сортировка `added_at:desc`, `kp`/`imdb` подняты до `62 px`, расширены узкие колонки в `releases::feed`/`releases::pl:favorites` (`title: 268`, `season_episodes: 68`, `seeds: 80`, `size: 98`, `quality: 98`) и `offline_downloads` (`poster: 44`, `title: 209`, `progress: 92`, `speed_dl: 108`, `seeds: 80`, `playlist: 108`).
  - **По умолчанию `Лайт` (`argusCatalog.ts`, `tablePresets.ts`, `App.tsx`):** `DEFAULT_LAYOUT.active_workspace_preset_id` переключён на `'lite'`; добавлен `skipOneTimeMigrations` в `normalizePerTabTableStore` (снимок «Лайт» не искажается разовыми миграциями); добавлена миграция `asrx.hide_table_cb_v3` (сбрасывает `select_cb` и `checkboxMode: "always" → "hover"`); миграция `asrx.lite_preset_sync_v7` обновляет пресет «Лайт» и сразу применяет его на экран, если сейчас выбран `lite` (с сохранением `layout`, `design`, `table_store`, `header_config`, `top_status_config` и логом в «Реальный монитор»).
- **Версия (`1.6.81 → 1.6.82`):** синхронно повышена на `+0.01`, добавлен QA-сценарий `lite_default_preset_v82`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.81] - 2026-12-31
- **Исправления по логу `v1.6.80` и пресету `Лайт`:**
  - **Без дублей метаданных (`RightInspector.tsx`):** ключ сессии переведён строго на `infohash` (убран тройной параллельный вызов `resolve_media_metadata` при «Обновить инфо»).
  - **Без дублей сидов (`App.tsx`):** добавлены `seedsInflightRef` и 30-секундный cooldown `seedsLastRef` в `refreshSeedsForRows`.
  - **Остановка очереди метаданных на «Настройках» (`App.tsx`):** воркер проверяет `activeTabRef.current === 'settings'` перед запуском следующего элемента.
  - **Быстрый отказ `inspect_torrent_files` (`commands_media.rs`):** таймаут `matrix::get_torrent_info` ограничен `1200 мс`.
  - **Негативный кэш `404` постеров в UI (`TableCellRenderer.tsx`):** добавлен `FAILED_POSTER_URLS` (повторные ошибки и запросы не дублируются при смене вкладок).
  - **Персистентный cooldown муз. провайдеров (`music_providers.rs`):** `cache/music_provider_cooldowns.json` (15 мин TTL) переживает перезапуски программы.
  - **Диагностика `DLNA::SSDP` (`dlna_ssdp.rs`, `commands_tv.rs`):** при пустом результате логируются `sockets`, `probes`, `udp`, `locs`, `xml`.
  - **Пресет `Лайт` и лог клика (`litePresetSnapshot.ts`, `TablesConfigSubPanel.tsx`):** выключен `select_cb` для `libreget`; задан короткий `data-log-action="Виджеты и сводка →"`.
- **Версия (`1.6.80 → 1.6.81`):** синхронно повышена на `+0.01`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.80] - 2026-12-31
- **Исправлено добавление в `★ Избранное` и плейлисты из встроенного поиска, `Топ 24ч` и «Истории» (`src/App.tsx`):** добавлен `isFreshAddSource()` с учётом `inlineTabFeedRef` (`releases`, `offline_downloads`, `music`), `search_and_top`/`search`/`top` и `history` — такие добавления ставят текущую дату (`now`) и сразу появляются сверху; перенос и копирование между обычными плейлистами по-прежнему сохраняют исходный `added_at`.
- **Исправлен прозрачный фон выпадающего меню виджета «Плейлист» (`src/components/workspace/ActivePlaylistWidget.tsx`):** заменены несуществующие `var(--bg-elev)` / `var(--border-strong)` на реальные токены темы `var(--bg-elevated)` / `var(--border-modal)`.
- **Версия (`1.6.79 → 1.6.80`):** синхронно повышена на `+0.01`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.79] - 2026-12-31
- **Кликабельный виджет «Активный плейлист» в верхнем статус-баре (`ActivePlaylistWidget.tsx`, `topStatusRegistry.ts`, `HeaderStatusBar.tsx`, `App.tsx`):**
  - В реестр виджетов `Виджеты (верх)` добавлен `active_playlist` (включён по умолчанию для `Фильмы`, `Торренты`, `Музыка`, `Hum`, `LibreGet` через разовую миграцию `asrx.top_status_add_active_pl_v1`).
  - Показывает текущий плейлист и число записей (в обоих режимах: карточки 64 px и тонкая полоса 26 px); по клику открывает адаптивный портальный список (`document.body`, без обрезки `overflow-x`) для быстрого переключения плейлиста с логированием в «Реальный монитор» и кнопкой **`Настроить плейлисты…`**.
- **Версия (`1.6.78 → 1.6.79`):** синхронно повышена на `+0.01`, добавлен QA-пункт `active_playlist_widget_v79`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.78] - 2026-12-31
- **Единая настройка сводки и виджетов — Вариант А (`TablesConfigSubPanel.tsx`, `TablesPanelsSettingsPanel.tsx`, `TableV2Modal.tsx`, `App.tsx`):**
  - Удалена неработающая дублирующая вкладка «Сводка» из `Таблицы и столбцы` и `TableV2Modal`. Добавлена кнопка быстрого перехода **`Виджеты и сводка →`** в `Виджеты (верх)` — единый источник истины для всех 26 метрик (вкл. «В библиотеке»), графиков и плитки `Lampa TV`.
- **Исправления по логам сессии `v1.6.76` и скриншотам:**
  - **Встроенный браузер / трейлер через `AWG` (`commands.rs`):** `build_browser_window_safe` переведён на главный поток (`run_on_main_thread`); вместо заведомо невалидной попытки с чужим `proxy_url` на общем профиле добавлен изолированный ASCII-профиль `%LOCALAPPDATA%\AsrX\WebView2Browser_*` до отката на Direct, с расширенным логированием путей и обеих ошибок (`0x8007139F`).
  - **Предупреждение о пустом плейлисте `Lampa TV` (`App.tsx`):** если привязанный к ТВ плейлист пуст (например `Мой` после переноса записей в `★ Избранное`), плитка показывает янтарный статус `Мой · пусто (0)` с понятной подсказкой.
  - **Быстрее автоопрос файлов без `topic_url` (`commands_media.rs`):** таймаут `fetch_torrent_cache_bytes` снижен с `5 с` до `2.5 с`, когда `topic_url` отсутствует.
  - **15-минутный cooldown для упавших муз. провайдеров (`music_providers.rs`):** источники с `403`/`404`/ошибкой соединения (`Drivemusic`, `Sefon`, `Hitmotop`) временно пропускаются (`cooldown_15m`) вместо задержки старта на каждом запросе.
  - **Ширина колонок `КП` и `IMDb` (`tableCatalog.ts`):** увеличена с `58 → 62 px` (`min 48 → 52 px`) против обрезки заголовка.
- **Версия (`1.6.77 → 1.6.78`):** синхронно повышена на `+0.01`, добавлен QA-пункт `summary_single_source_v78`, обновлены `HANDOFF.yaml` и `SPEC.md`.

## [1.6.77] - 2026-12-31
- **Атомарный перенос и копирование в плейлистах с сохранением исходной даты (`db_playlists_move.rs`, `commands_playlists.rs`, `commands_music_ext.rs`, `lib.rs`, `tauriBridge.ts`, `modulesExtBridge.ts`, `App.tsx`, `PlaylistsSettingsPanel.tsx`):**
  - Добавлены транзакционные SQLite-команды `transfer_torrent_playlist` и `transfer_music_playlist_track` (единая транзакция вместо пары `toggle`).
  - При **переносе** и **копировании** между плейлистами (включая `★ Избранное`, `⇄`, галочки в поповере, создание нового плейлиста из строки и drag-and-drop в «Настройки → Плейлисты») сохраняется исходная дата `added_at` из источника (или минимальная существующая дата связи в базе).
  - При добавлении **из «Поиска»** по-прежнему ставится текущее время (`now`), чтобы свежие находки оказывались сверху.
  - Локальные вкладки (`Офлайн загрузки`, `Hum`, `LibreGet`) не изменялись.
- **Версия (`1.6.76 → 1.6.77`):** синхронно повышена на `+0.01`, добавлен QA-пункт `playlist_preserve_date_v77`, обновлены `SPEC.md`, `ATLAS.md` и `HANDOFF.yaml`.

## [1.6.76] - 2026-12-31
- **Фикс синтаксической ошибки JSX (`src/App.tsx`):** восстановлено открытие `{tracePopOpen && (` перед `<ActivityTracePopover />`, случайно удалённое при удалении `BulkPlaylistMovePopover` в `v1.6.74` (ошибка `TS1381` в CI).
- **Версия (`1.6.75 → 1.6.76`):** синхронно повышена на `+0.01` во всех файлах проекта.

## [1.6.75] - 2026-12-31
- **Фикс сборки TypeScript (`src/hooks/useDlnaRemote.ts`):** заменены 3 недопустимых вызова `logUiAction(..., 'info', ...)` на валидные значения `ActivityStatus` (`'ok'` / `'warn'` / `'ok'`), устранены ошибки `TS2345` в CI.
- **Защита от ложного закрытия пульта ТВ (`src/hooks/useDlnaRemote.ts`):** проверка внешней смены `track_uri` теперь декодирует URL (`decodeURIComponent`, `&amp;` → `&`), сравнивает в нижнем регистре и не закрывает пульт на собственных путях моста (`/tv-remux/`, `/offline/`, `/stream/`, `/play/`).
- **Версия (`1.6.74 → 1.6.75`):** синхронно повышена на `+0.01` во всех файлах проекта.

## [1.6.74] - 2026-12-31
- **Библиотека плейлистов в «Настройки → Плейлисты» в стиле закладок Firefox (`PlaylistsSettingsPanel.tsx`, `PlaylistTreeSidebar.tsx`, `PlaylistItemsPane.tsx`, `playlistFoldersStore.ts`, `SettingsView.tsx`, `SettingsRightNav.tsx`, `argusCatalog.ts`, `settingsSearchIndex.ts`, `App.tsx`):**
  - Полностью удалено модальное окно `PlaylistsManagerModal.tsx` — все кнопки «Плейлисты» и «Импорт / Экспорт» открывают новый раздел **`Настройки → Плейлисты`**.
  - Реализован двухпанельный менеджер для всех 5 коллекций (`Фильмы (MatriX)`, `Офлайн загрузки`, `Муз. плейлисты`, `Hum`, `LibreGet`): дерево **вложенных папок и подпапок** (создание, переименование, удаление с безопасным подъёмом вложенных элементов, сворачивание), виртуальный корень `Все записи`, перетаскивание плейлистов между папками и смена порядка, **drag-and-drop записей прямо на плейлист слева** (`Ctrl`/`Alt` — копировать), мультивыбор с `Shift`, поиск/сортировка, `Перенести` / `+ Копировать` / `Создать и перенести` / `Убрать`, нижняя карточка деталей, переключатель `Lampa TV`, политика запуска «При открытии» для каждой вкладки и кнопки импорта/экспорта (`Slint app_data.db`, `JSON`, `M3U`).
- **Чистые рабочие таблицы без чекбоксов и массовых баров (`tablePresets.ts`, `ReleasesControlBar.tsx`, `DownloadsControlBar.tsx`, `HumView.tsx`, `LibreGetView.tsx`, `App.tsx`):**
  - Убрана колонка `select_cb` из пресетов по умолчанию (миграция `asrx.hide_table_cb_v2` скрывает её в сохранённых `perTab`), удалены `BulkPlaylistMovePopover.tsx` и полосы массового выбора над рабочими таблицами.
  - Сохранены `★ Избранное`, одиночная кнопка `в плейлист` в строке/инспекторе и выпадающий список активного плейлиста в `ReleasesControlBar` (видимый и в `compact`-режиме).
- **Починка «Поиск и шапка», статус-бара, таблицы и кэша метаданных (`UnifiedHeader.tsx`, `BarsConfigSubPanel.tsx`, `headerRegistry.ts`, `HeaderStatusBar.tsx`, `UnifiedTableV2.tsx`, `metadata_cascade.rs`):**
  - Виджеты `row1_left` в `UnifiedHeader.tsx` теперь выводятся в порядке `w.order` (работает DnD); в `BarsConfigSubPanel.tsx` добавлены бейджи вкладок (`Везде` / `Фильмы` / `Поиск` / `Музыка` / `Медиа`), актуализирована подпись `Плейлист (★ Избранное / Мой / …)` и добавлена подсказка о скрытом слоте «Команды 1».
  - В `HeaderStatusBar.tsx` правый блок (`⚙` + `Скрыть`) закреплён `position: sticky; right: 0` — кнопка `Скрыть` больше не обрезается за краем экрана; в `App.tsx` скрытый слот `albums` в `Фильмах` переименован в **`Топы / подборки`**.
  - В `UnifiedTableV2.tsx` исправлен порядок хуков (`useMemo` для `allChecked` перенесён до `if (!layout.zones.table.visible) return null;`).
  - В `metadata_cascade.rs` ключ кэша повышен до `v10|` с добавлением латинского варианта названия при омонимии (`Праздники` RU vs `Праздники / Holi Day`).
- **Версия (`1.6.73 → 1.6.74`):** синхронно повышена на `+0.01`, обновлены QA-чеклист (`playlists_firefox_v74`), `SPEC.md` и `ATLAS.md`.

## [1.6.73] - 2026-12-31
- **Комплексная доработка DLNA / Smart TV (14 исправлений):**
  - **Точное определение старых ТВ (`dlna_ssdp.rs`, `parityBridge.ts`):** убраны ложные подстроки `ue`/`un`/`ps` и автоматическое причисление всех новых 4K Samsung/Philips/Sony к `is_legacy_tv`; проверяются только явные legacy-токены (`AllShare`/`Orsay`/`NetTV`/`NetCast`/`Saphi`/до-2016 серии `UE..[B-J]`, `PFL/PFH/PFT/PFK`).
  - **Неблокирующий мульти-NIC SSDP-поиск (`dlna_ssdp.rs`):** UDP-сокеты переведены в non-blocking режим с параллельной загрузкой XML-описаний (`JoinSet`) и нейтральной сортировкой ТВ по имени.
  - **Таймаут, реальная длительность и HDR tone-mapping (`tv_remux.rs`, `tv_remux_video.rs`, `lan_bridge.rs`, `dlna_cast.rs`):** в `probe_tv_audio_tracks` добавлен жёсткий таймаут `12 с` с чтением `stderr` в отдельном потоке и парсингом `Duration` (`duration_secs` пробрасывается в `DlnaCastResult` и пульт для шкалы, `≥90%` и следующей серии в `remux`); добавлен опциональный HDR10→SDR `zscale+tonemap` с проверкой фильтров и откатом; кэш кодировщиков/фильтров `ffmpeg` переведён с вечного `OnceLock` на TTL 10 мин.
  - **Кэш `.srt` со сдвигом таймкодов (`tv_remux_srt.rs`):** полная дорожка извлекается один раз на `media_url|sub={idx}`, а смещение `&ss=` пересчитывается в Rust без повторного запуска `ffmpeg`.
  - **Стабильность DLNA MediaServer и LAN-моста (`dlna_server.rs`, `lan_bridge.rs`, `lan_bridge_http.rs`, `commands_tv.rs`, `net_lan.rs`):** динамический `SystemUpdateID`/`UpdateID` (раздельные отпечатки offline/matrix), реальный `childCount` для `matrix`, `collect_offline_media` вынесен в `spawn_blocking`, `detect_lan_ip_fast()` с окном 15 с, резервный подбор порта `8091–8096`, нормализация absolute-form HTTP URI, честные `Accept-Ranges`/`DLNA_FLAGS_SEEKABLE`, явный пропуск `remux` для внешних HTTPS-ссылок (без скрытого `403`), обработка ошибки старта моста в `dlna_recast_remux` и троттлинг лога `GetVolume`.
  - **Индивидуальные профили ТВ и автозакрытие пульта (`DownloadsLampaPanel.tsx`, `useDlnaRemote.ts`, `DlnaRemoteBar.tsx`, `App.tsx`):** добавлен override-профиль для каждого ТВ (`Тип`, `Remux`, `H.264`, `Аудио`, `Сброс`); пульт автоматически закрывается при `NO_MEDIA_PRESENT`, смене `track_uri` на другой источник или 8 подряд ошибках соединения.
- **Версия (`1.6.72 → 1.6.73`):** синхронно повышена на `+0.01`, обновлены QA-чеклист (`dlna_hardening_v73`), `SPEC.md` и `ATLAS.md`.

## [1.6.72] - 2026-12-31
- **Массовый выбор и перенос между плейлистами во всех 5 медиа-вкладках (`Фильмы`, `Офлайн загрузки`, `Муз. плейлисты`, `Hum`, `LibreGet`):**
  - Включена колонка выбора `select_cb` с режимом `checkboxMode: "selection"` по умолчанию (`tablePresets.ts`, миграция `asrx.enable_playlist_cb_v1`, сенсорная доступность `.vt-hover-cb` в `argus-table.css`): чекбоксы не перегружают таблицу в покое, но появляются при наведении/выделении и позволяют отметить несколько строк или нажать **«Выбрать все»** в шапке таблицы.
  - Добавлен единый адаптивный поповер `BulkPlaylistMovePopover.tsx` (перенос `Перенести…` без дублей, копирование `+` с сохранением в исходном плейлисте, быстрое создание нового плейлиста с переносом) и кнопка **`Убрать`** (убирает отмеченные записи только из текущего плейлиста без удаления с диска или в Корзину).
  - Подключены пакетные операции в `tabPlaylistsStore.ts` (`toggleLocalTabPlaylistItems`, `moveLocalTabPlaylistItems`), `ReleasesControlBar.tsx`, `DownloadsControlBar.tsx`, `useHumWorkspace.ts` / `HumView.tsx`, `useLibreGetWorkspace.ts` / `LibreGetView.tsx` и `App.tsx` (вкл. панель выбора для `music_playlists`, синхронизацию системных `★ Избранное` и автосброс выделения при смене вкладки/плейлиста с трассировкой в «Реальный монитор»).
- **Версия (`1.6.71 → 1.6.72`):** синхронно повышена на `+0.01`, обновлены инструкция, `SPEC.md` и QA-чеклист в «О программе».

## [1.6.71] - 2026-12-31
- **Исправление перемотки DLNA Smart TV, ошибок `701` и `HTTP 429` (`dlna_cast.rs`, `dlna_remote.rs`, `commands_tv.rs`, `lan_bridge.rs`, `lan_security.rs`, `useDlnaRemote.ts`, `DlnaRemoteBar.tsx`):**
  - `dlna_cast_url` теперь принимает `start_secs` и возвращает `DlnaCastResult` (`mode`, `remux_active`, `start_secs`): при автоперепаковке (`remux(auto)`/`fallback`) поток сразу запускается с `&ss=<start_secs>`, исключая тройной каскад ошибок `DLNA Seek 701` на авто-продолжении.
  - В `seek_tv` и `send_set_uri_and_play` добавлены проверка `GetTransportInfo` и повторы `701` (`[500, 900]` мс для `Seek`, `[350, 650, 1000]` мс для `Play` с паузой 260 мс после `Stop`); прямой поток больше не переводится в `ffmpeg remux` при временном `TRANSITIONING` во время быстрой перемотки.
  - В `useDlnaRemote.ts` и `DlnaRemoteBar.tsx` убрана гонка `poll()` с зависимостью `seeking`, добавлена очередь слияния `recastWithRemux`, токен последовательности `seekSeqRef` и дедуп коммита ползунка (`onMouseUp` / `onTouchEnd` / `onKeyUp`).
  - В `lan_security.rs` и `lan_bridge.rs` семафор `remux` расширен до 3 слотов с ожиданием до `2.5 с` вместо мгновенного `429` и пропуском захвата слота на `HEAD`-запросах ТВ.
- **Запоминание позиции по сериям, откат с пульта ТВ и `remember_position` (`db_episodes.rs`, `db_media_pos.rs`, `commands_playback.rs`, `lib.rs`, `parityBridge.ts`, `useDlnaRemote.ts`, `App.tsx`):**
  - Добавлена команда `get_media_episode_position` и восстановление позиции конкретной серии из `asrx_episode_progress` при переключении серий (`App.tsx`, `apply_media_position`).
  - В `useDlnaRemote.ts` вечный флаг `isFreshRegress` заменён временным окном `regressGuardUntilRef` (только при `TRANSITION` или 10 с после перемотки вперёд/запуска) — перемотка назад с физического пульта ТВ больше не замораживает таймер и сохранение в SQLite.
  - Учёт настройки `remember_position` включён и для DLNA, и для локального плеера (`mpv`/`VLC`), добавлены сброс позиции при размонтировании пульта, стабильный ключ `localStorage` (`infohash:epIdx`), проброс `file_name` / `total_episodes` и поллинг трекинга раз в `2000 мс`.
- **Версия (`1.6.70 → 1.6.71`):** синхронно повышена на `+0.01`, обновлены инструкция, `SPEC.md` и QA-чеклист в «О программе».

## [1.6.70] - 2026-12-31
- **Общие «История» и «Корзина» + личный приоритетный плейлист «★ Избранное» во всех вкладках (`db_playlists.rs`, `db_music_playlists.rs`, `commands_tv.rs`, `lan_bridge_sort.rs`, `tabPlaylistsStore.ts`, `navTreeMeta.ts`, `SidebarNavList.tsx`, `UnifiedHeader.tsx`, `DownloadsControlBar.tsx`, `HumView.tsx`, `LibreGetView.tsx`, `App.tsx`):**
  - Убран отдельный раздел «Избранное» из левой навигации (`argusCatalog.ts`, `navTreeMeta.ts`); «История и Избранное» переименовано в общее «История» (рядом с общей «Корзиной»).
  - В каждой медиа-вкладке закреплён защищённый от удаления/переименования системный плейлист **«★ Избранное»** первым в списке (`favorites` / `mpl-favorites`), без авто-миграции старых записей из `Мой`/`Общее`/глобального `in_lib`.
  - Клик по `★` (`act_favorite`) / `♥` (`act_like`) добавляет и снимает элемент строго в «★ Избранном» текущей вкладки (без смешивания `Фильмов` и `Офлайн загрузок`).
  - Для новых пользователей вкладки и `Lampa TV` по умолчанию открывают «★ Избранное» (`lampa_playlist_id = 'favorites'`), запоминается последний открытый плейлист и доступна настройка политики запуска (*Последний открытый / Всегда ★ Избранное / Все записи / Конкретный плейлист*).
- **Явное перемещение между плейлистами (`⇄`) + `&dn=` в «Поделиться» и автоочистка поиска (`PlaylistPickerPopover.tsx`, `RightInspector.tsx`, `AddTorrentModal.tsx`, `App.tsx`):**
  - При сохранении мульти-плейлист чекбоксов (для `Lampa TV`) добавлена кнопка «Переместить в…» (`⇄`), добавляющая запись в целевой плейлист и убирающая из активного (`Фильмы`, `Муз. плейлисты`, `Офлайн загрузки`, `Hum`, `LibreGet`).
  - Кнопка «Поделиться» (`act_share`) добавляет `&dn=<название>` к magnet-ссылкам без `dn=`; `AddTorrentModal` подхватывает название из `&dn=` и ставит категорией активный плейлист / «★ Избранное»; после успешного добавления magnet или `.torrent` строка поиска автоматически очищается.
- **3 бесключевых фикса конвейера метаданных (`metadata_ratings.rs`, `metadata_ruwiki.rs`, `App.tsx`):**
  - Рейтинг `kp_xml` теперь перезаписывает догадку RuTor HTML, на чистых латинских названиях пропускается `wbsearchentities` (`wd:skip(latin)`), добавлена диагностика `lookup_ruwiki_meta_diag` (`rw:miss`/`rw:429`/`rw:cooldown_429`), и скрабятся устаревшие запечённые годы `2025` при `mergeDbStates`, если `2025` отсутствует в имени файла/названии.
- **Версия (`1.6.69 → 1.6.70`):** синхронно повышена на `+0.01`, обновлены инструкция и QA-чеклист в «О программе».

## [1.6.69] - 2026-12-31
- **Бесключевой перезапуск конвейера метаданных (`metadata_ruwiki.rs`, `metadata_wikidata.rs`, `metadata_cascade.rs`, `metadata_ratings.rs`):**
  - Добавлен единый запрос к RuWikipedia (`langlinks|pageprops|extracts|pageimages`) с возвратом EN-названия, `wikidata_qid`, года, постера и описания на русском, с фильтрацией страниц-неоднозначностей и не-медиа статей (`праздник`, `компьютерная игра`, `видеоигра`) и допуском года `±1` для однословных названий.
  - Поиск в Wikidata переведён на прямой кэшированный `lookup_wikidata_by_qid` (`wbgetentities`, кэш до `1500` записей) вместо массового `wbsearchentities`, который в `v1.6.68` упирался в `HTTP 429` на всех маршрутах.
  - В `try_itunes_ru` сужен допуск года для однословных запросов до `±1` и добавлена диагностическая метка `itunes_ru:ok(y=...)`.
- **Чистые годы, очистка шума и автовосстановление `topic_url` RuTor (`search_parse.rs`, `search_rutor.rs`, `search_rutracker.rs`, `rqbit_client.rs`, `metadata_match.rs`, `metadata_rutor_lookup.rs`):**
  - Убран синтетический год `2025` по умолчанию во всех парсерах раздач (`year_opt.unwrap_or(0)`), чтобы старые фильмы не получали ложную подсказку `yearHint=2025`.
  - В `NOISE_TAIL_WORDS` добавлены `web-rip`, `webrip-hevc`, `rip-hevc`, `rip-x265`, `rip-x264`; `WIKIDATA_UA` обновлён до `AsrX/1.6.69`.
  - Добавлено автовосстановление `topic_url` через `rutor.info`/`rutor.is` (`recover_rutor_topic_url`, таймаут `5 с`, кэш `14 д` / `6 ч`) для кириллических карточек без `kp_id`/`imdb_id`/`topic_url` по точному `infohash` или строгому совпадению `title_match_score >= 88 && year_matches(..., 1)`.
- **Гигиена кэшей `v9`/`v3`, защита от отравления `429` и перезапись по кнопке «Обновить инфо» (`metadata_cascade.rs`, `metadata_ratings.rs`, `commands_metadata.rs`, `metaCheckedStore.ts`, `metadata.ts`, `RightInspector.tsx`, `App.tsx`):**
  - Ключи дискового кэша подняты до `v9|`, ключи проверок фронта — до `asrx.meta_checked_at.v3` и `asrx.meta_miss_count.v2`.
  - Временные ошибки (`cooldown_429`, `HTTP 429`, таймаут, `error sending request`, `waf_202`, `waf_cooldown`) больше не записываются в дисковый кэш промахов и не помечаются как `'miss'` на фронте.
  - Потоки автоочереди метаданных снижены с `4` до `2` (потолок в `App.tsx` — `2`), размер пакета — с `40/30` до `24/18`.
  - Кнопка «Обновить инфо» в `RightInspector` теперь запускает и обновление торрента (`onRefreshInfo`), и принудительное обновление метаданных (`forceRefresh=true`, `forceOverwrite=true`) с полной перезаписью постера, `imdb_id`, оценок КП/IMDb, года и описания во всех таблицах и кэше плейлистов.
- **Версия (`1.6.68 → 1.6.69`):** синхронно повышена на `+0.01`.

## [1.6.68] - 2026-12-31
- **Портал «Недавние запросы» и слой шапки (`DualSearchBar.tsx`, `argus-layout.css`):**
  - Список истории поиска и фильтров (`HistoryDropdown`) вынесен в портал `document.body` (`position: fixed`, расчёт координат от поля ввода, ограничение по высоте/ширине вьюпорта и обновление при скролле/ресайзе) — больше не уходит под закреплённые колонки `Постер | Название | Серии`.
  - Для `.z3-header` слой поднят с `z-index: 25` до `z-index: 40` (выше `.sticky-left` `32` и `.vt-gear-th` `34`).
- **Точность метаданных по году, защита от утечки постеров и старт `AWG` (`App.tsx`, `RightInspector.tsx`, `metadata_wikidata.rs`, `metadata_open_ratings.rs`, `metadata_ratings.rs`):**
  - Год добавлен в ключи `metaAttemptKey` и в сопоставление строк (`isSameTitleAndYear`) во всех трёх точках применения метаданных (`applySingleResult`, `selectedRow`, `onMetadataResolved`), чтобы одноимённые релизы разных лет (например, «Праздники» `2023` и `2026`) не затирали друг друга.
  - В `RightInspector.tsx` состояние `resolvedMeta` теперь привязано к `row.id` (исключена утечка чужого постера между строками при переключении), а авто-запрос метаданных ждёт `enginesBooted` (ручная кнопка «Обновить инфо» работает сразу).
  - Фоновая загрузка `fetchTop24('24h')` при старте на других вкладках теперь также ждёт `enginesBooted` (с таймаутом 9,5 с), убирая 6-секундный простой старта.
  - `lookup_ruwiki_en_title` запрашивает краткий `extract` в том же запросе, отклоняет не-медиа статьи (как «Праздники» → `Holiday`) и статьи с другим годом; для однословных запросов в IMDb Suggest и Cinemeta допуск года сужен до `±1`.
- **Разовое скрытие дублирующей колонки `peers` (`tablePresets.ts`):**
  - Мягкая разовая миграция `asrx.hide_dup_peers_v1` скрывает `peers` на вкладках `releases`, где уже отображается `seeds` (колонку при желании можно вернуть через шестерёнку таблицы).
- **Версия (`1.6.67 → 1.6.68`):** синхронно повышена на `+0.01`.

## [1.6.67] - 2026-12-31
- **Исправление перекрытия «Поиск и сортировка» и переноса хэшей (`SearchOptionsPopover.tsx`, `argus-layout.css`, `RightInspector.tsx`):**
  - Выпадающее меню «Поиск и сортировка» вынесено в портал `document.body` с `position: fixed`, расчётом координат от кнопки и ограничением по размерам экрана (автопереворот вверх при нехватке места снизу) — больше не обрезается полосой «Топ и подборки» и липкой шапкой таблицы.
  - Для `.z3-header` задан `position: relative; z-index: 25`, чтобы выпадающие списки истории поиска не уходили под заголовки колонок таблицы.
  - В блоке «Описание» правого инспектора добавлен перенос длинных `infohash` (`overflow-wrap: anywhere; word-break: break-word`).
- **Целостность постеров и удаление дублирующей колонки «Пиры» (`poster_proxy.rs`, `tablePresets.ts`):**
  - В локальном прокси постеров добавлена проверка `Content-Length` и маркеров целостности JPEG (`0xFF 0xD9`), PNG (`IEND`) и WebP (`RIFF` size): обрезанные/битые изображения больше не кэшируются на 14 дней, а повреждённые файлы из кэша автоматически удаляются и перекачиваются (с записью в «Реальный монитор»).
  - Дублирующая колонка `peers` (`сиды/личи`) убрана из дефолтного пресета `releases`, где уже отображается `seeds`; колонка остаётся доступной в каталоге и пресете `extended`.
- **Бережное автообновление метаданных, cooldown Wikidata 429 и ожидание старта `AWG` (`metaCheckedStore.ts`, `metadata_wikidata.rs`, `App.tsx`):**
  - Карточки с постером и хотя бы одной оценкой (КП или IMDb) считаются достаточно заполненными и не перепроверяются автоочередью 30 дней; частичные — 7 дней; пустые промахи уходят в ступенчатый бэкофф `1д → 7д → 30д` (вместо 15 мин). Счётчики промахов хранятся в `asrx.meta_miss_count.v1` с обратной совместимостью по `asrx.meta_checked_at.v2`.
  - В `metadata_wikidata.rs` пауза после `HTTP 429` стала ступенчатой по маршруту (`5 → 15 → 45 мин`, учитывается также `wbgetentities`) со сбросом счётчика при успешном `200 OK`.
  - Автозапрос метаданных и сидов для выбранной строки на старте теперь ждёт `enginesBooted` (с существующим таймаутом 9,5 с), чтобы не уходить в медленный `Прямое` раньше подъёма `AWG`.
- **Версия (`1.6.66 → 1.6.67`):** синхронно повышена на `+0.01`.

## [1.6.66] - 2026-12-31
- **Совместимость DLNA Smart TV с Philips / старыми ТВ и 4K/HEVC (`tv_remux_video.rs`, `tv_remux.rs`, `lan_bridge.rs`, `dlna_cast.rs`, `dlna_remote.rs`, `commands_tv.rs`):**
  - В `ffmpeg probe` добавлен разбор видеодорожки (`codec`, разрешение, `10-bit`, `HDR10` / `bt2020`, `needs_legacy_transcode`) и включение видеосводки в «Реальный монитор».
  - Реализовано пересжатие `4K / HEVC / AV1 / VP9 / 10-bit → H.264 1080p` (`profile high`, `level 4.1`, `yuv420p`) с автовыбором аппаратного кодировщика (`VideoToolbox` на macOS, `NVENC / QSV / AMF` на Windows) и тихим откатом на `libx264` (`ultrafast`) до отправки HTTP-заголовков, если GPU-кодировщик не выдал кадры. Обычные `1080p H.264` идут через `-c:v copy`.
  - Введено разделение аудиопотоков по ТВ: для Samsung сохраняются `AC3 / EAC3 / AAC` (5.1 для HDMI-ARC); для Philips и других старых ТВ в режиме «Авто» `EAC3` переводится в `AC3 5.1` (`448k`), плюс явные режимы `AC3 5.1`, `AAC 2.0` и `Как есть`.
  - Теги `sec:CaptionInfoEx` / `sec:CaptionInfo` и заголовок `CaptionInfo.sec` отправляются **только** для Samsung TV; на Philips и других ТВ поток остаётся чистым (`-sn`).
  - Добавлена честная проверка на `HDR10 → SDR 8-bit без tone-mapping` (предупреждение в уведомлении и «Реальном мониторе») и защита от автопересжатия 4K на Android-хосте.
  - Все новые параметры маршрута `/tv-remux/stream.ts` (`vh264`, `amode`, `enc`, `samsung`, `aspect`) проходят строгую валидацию по белому списку.
- **Настройки Smart TV (`DownloadsLampaPanel.tsx`, `parityBridge.ts`, `useDlnaRemote.ts`, `App.tsx`):**
  - Обновлена строка «Перепаковка потока для старых ТВ (MPEG-TS)» (`Авто / Всегда / Выкл`) и добавлены 3 компактные строки: «Видео 4K / HEVC / 10-bit → H.264 1080p» (`Авто / Всегда / Выкл`), «Аудио для старых ТВ (EAC3 / DTS)» (`Авто / AC3 5.1 / AAC 2.0 / Как есть`) и «Кодировщик видео (4K → 1080p)» (`GPU → CPU / Только CPU`).
  - В кэше ТВ сохраняются `is_legacy_tv`, `is_samsung`, `model`, `manufacturer` (с fallback-определением по имени), а уведомление о графических субтитрах больше не хардкодит «Samsung DLNA».
- **Исправление сборки Rust/Tauri (`commands_tv.rs`, `player_tracker.rs`):**
  - `dlna_get_volume` переведена на возврат `Result<DlnaVolumeInfo, String>` (исправляет `E0277` и `E0597` в `tauri 2.13` для `async`-команд со `State`).
  - Убрано предупреждение `unused_mut` на Windows/Linux для `chosen_mpv` (остаётся изменяемым на macOS).
- **Версия (`1.6.65 → 1.6.66`):** синхронно повышена на `+0.01`.

## [1.6.65] - 2026-12-31
- **DLNA Smart TV — позиция, перемотка и автопродолжение (`useDlnaRemote.ts`, `commands_tv.rs`):**
  - Исправлен учёт смещения `remuxOffsetSecs` при переключении в `ffmpeg remux`: позиция больше не перезаписывается в SQLite значениями `00:05–00:07`, а сохраняется корректно.
  - Опрос `GetPositionInfo` ставится на паузу во время `Seek`/`recast` и защищён от устаревших откатов позиции; автопродолжение повторяет `Seek` до 3 раз при ошибке `701: Transition not available`.
  - В `remux`-режиме ручная перемотка сразу перезапускает поток с нужной секунды без лишнего `701`, а в прямом режиме сначала делает 1 повтор `Seek`.
- **DLNA Smart TV — громкость HDMI-ARC (`useDlnaRemote.ts`, `DlnaRemoteBar.tsx`, `commands_tv.rs`, `parityBridge.ts`):**
  - Убрано молчаливое проглатывание ошибок `SetVolume`/`SetMute`; добавлено логирование `rendering_control_url` и SOAP-ответов в «Реальный монитор».
  - После изменения громкости выполняется повторный `GetVolume`: если ТВ через HDMI-ARC / саундбар не изменил уровень, ползунок возвращается к фактическому значению и показывается подсказка `ARC`.
  - На десктопе добавлены кнопки `−`/`+` и `onPointerUp`/`onTouchEnd`; сохранённые ТВ кэшируются вместе с `rendering_control_url` и именем.
- **DLNA Smart TV — аудиодорожки 5.1, субтитры SRT и логи `ffmpeg` (`tv_remux.rs`, `lan_bridge.rs`, `dlna_cast.rs`, `dlna_remote.rs`, `commands_rest.rs`):**
  - Совместимые дорожки `AC3`/`EAC3`/`AAC` (включая 5.1) теперь копируются через `-c:a copy`; несовместимые многоканальные (`DTS`/`TrueHD`/`FLAC`) переводятся в `AC3 5.1` (`448k`), стерео — в `AAC 2.0`.
  - При выключенных субтитрах передаётся явный `-sn`; убран сломанный `-c:s dvbsub` для текстовых субтитров. Добавлен маршрут `/tv-sub/sub.srt` (ограничен локальными/LAN URL, с таймаутом и лимитом 8 МБ) и передача `sec:CaptionInfoEx` / `CaptionInfo.sec` для Samsung TV.
  - Захватывается хвост `stderr` у `ffmpeg remux` и логируется сводка найденных дорожек/кодеков в `tv_remux_probe_tracks`.
- **Маршрутизация `wikidata.org`, кэш ТВ и `mpv` (`vpn_split.rs`, `metadata_ratings.rs`, `App.tsx`, `DownloadsInspectorTabs.tsx`, `DownloadsLampaPanel.tsx`):**
  - `wikidata.org` направляется через активный `AWG`, когда модуль `movies` в режиме `auto` (и домен не внесён в ручные исключения прямого маршрута).
  - Повторный «На ТВ» использует кэш найденного ТВ (10 мин) без повторного 3с SSDP (с откатом на SSDP при ошибке) и не дублирует `addMatrixTorrent`, если релиз уже в библиотеке.
  - Закрытие `mpv` до первого тика IPC логируется как `до первого тика (старт ...с)` вместо вводящего в заблуждение `посл. 0с`.
- **Версия (`1.6.64 → 1.6.65`):** синхронно повышена на `+0.01`.

## [1.6.64] - 2026-12-31
- **Исправление сборки macOS `arm64` после удаления `arm64_sonoma` в Homebrew (`.github/scripts/bundle_macos_mpv.py`, `.github/workflows/build-tauri.yml`):**
  - В `bundle-arm64-sonoma` основным источником `mpv` для macOS 14 (`arm64`) теперь служат официальные сторонние сборки `stolendata` (`mpv-arm64-latest.tar.gz`, `0.40.0`, `0.39.0`) с автоматической проверкой `minos <= 14` по всем Mach-O файлам; бутылки Homebrew сохранены как резервный откат.
  - `bundle_mpv` поддерживает бандлинг автономного `Contents/MacOS/mpv` без обязательного `libmpv.2.dylib`, корректно разрешает `@executable_path/` зависимости, переносит все dylib в `Contents/Frameworks/` и безопасно распаковывает архивы.
  - Проверка `minos` в скрипте и CI переведена с `re.search` на `re.findall` для проверки максимальной версии во всех записях `LC_BUILD_VERSION`.
- **Версия (`1.6.63 → 1.6.64`):** синхронно повышена на `+0.01`.

## [1.6.63] - 2026-12-31
- **Плеер macOS 14 и диагностика VLC (`player_tracker.rs`, `sidecars.rs`, `.github/scripts/bundle_macos_mpv.py`, `.github/workflows/build-tauri.yml`):**
  - Исправлена ошибка компиляции в `query_vlc_http_status`: добавлено поле `error_hint` во все 4 ранних возврата (`vlc_http:write_failed`, `empty_response`, `bad_http`, `bad_json`) и диагностика `vlc_state=stopped`/`error`.
  - На macOS перед запуском встроенного `mpv` проверяется совместимость `minos` с текущей версией ОС (`macos_mpv_incompatible_reason`): несовместимый бандл пропускается без краша `SIGABRT`, пробуется системный/Homebrew `mpv`, а при его отсутствии — прямой переход на VLC HTTP.
  - Вывод `stderr` VLC перенаправляется в `UserData/Logs/vlc-last.log` с проверкой мгновенного выхода (`180 ms`).
  - Из `fetch_arm64_sonoma_mpv_from_homebrew` удалена бутылка `arm64_sequoia`; проверка `minos <= 14` в скрипте сборки и CI расширена на `Contents/MacOS/mpv` и все `Contents/Frameworks/*.dylib`.
- **Точность сидов и маршрутизация обновления (`matrix.rs`, `commands_tv.rs`, `commands_media.rs`):**
  - Убрана подстановка `total_peers` в `seeds` (`matrix.rs`) и `peers` в `leechers` (`commands_tv.rs`); `refresh_torrent_seeds` теперь использует `build_search_run_config` + `run_search_full` (с учётом AWG/Tor, зеркал, `api_key`, `rutracker_cookie`), чистит двуязычные названия через `clean_media_title` и **не перезаписывает** кэш SQLite нулями `(0, 0)` при промахе поиска. В `SeedRefresh` логируются `не найдено=...` и активный маршрут (`сеть=...`).
- **Негативный кэш проб файлов (`commands_media.rs`):**
  - При пустом `topic_url` в `inspect_torrent_files` добавлен 15-минутный in-memory кэш промахов (`source: "miss_cached"`, лимит 1000 записей) и таймаут `5 s` для `fetch_torrent_cache_bytes`.
- **Чистка предупреждений (`android_tools.rs`):** убрано лишнее начальное присваивание `cancelled = false` (`unused_assignments`).
- **Версия (`1.6.62 → 1.6.63`):** синхронно повышена на `+0.01`.

## [1.6.62] - 2026-12-31
- **Компактная кнопка «Поиск и сортировка» рядом с поиском (`SearchOptionsPopover.tsx`, `DualSearchBar.tsx`, `UnifiedHeader.tsx`, `argus.ts`, `tauriBridge.ts`, `App.tsx`, `search_rutor.rs`, `search_query_opts.rs`, `search.rs`, `search_presets.rs`, `commands_media.rs`):**
  - Внутрь строки поиска справа (без перекрытия поля ввода, крестика и `Ctrl+F`) добавлена аккуратная кнопка-ползунки (`sliders`), **выключенная по умолчанию** и автоматически подсвечивающаяся при сложных запросах (кавычки, `4+` слов) или активных параметрах.
  - В компактном поповере доступны режим совпадения (`По умолчанию` / `Фразу полностью` / `Все слова` / `Любое слово`), область поиска (`В названии` / `В названии и описании`), категория RuTor (`Любая` / `Фильмы` / `Наши фильмы` / `Сериалы` / `Наши сериалы` / `Мультфильмы` / `Аниме`), сортировка (`Сиды` / `Дата добавления` / `Размер` / `Название` + `↓ Убыв.` / `↑ Возр.`), а также объединённый блок «Доп. фильтры» (`Качество`, `Трекер`, `Только из «Мой»`).
  - Запросы в кавычках автоматически включают режим `Фразу полностью` (с подсказкой в поповере). Параметры передаются напрямую в RuTor (`/search/0/{cat}/{mode}/{sort}/...`), отключают нечёткий fallback при `exact`, единообразно фильтруют и сортируют выдачу всех трекеров и пишутся в «Реальный монитор» (`match=... | scope=... | cat=... | sort=...`).
- **Безопасное сжатие ОЗУ `TorrServer` в простое (`webview_suspend.rs`, `webview_trim.rs`, `matrix.rs`):**
  - При переходе окна в сон и на периодическом контроле каждые 60 с (при росте Working Set `> 48 МБ`) выполняется `K32EmptyWorkingSet` для процесса `TorrServer-windows-amd64.exe` **строго при простое**: внешний плеер не подключён (`!query_tracked_player_status().connected`) и `MatriX` отвечает без активной загрузки/отдачи/пиров (`is_matrix_idle`).
  - В «Реальный монитор» (`WebViewSleep`) добавлены записи `Сжатие RAM TorrServer (простой)` (`matrix=before->after MB | freed=... MB`) и причины пропуска (`reason=player_active` / `reason=matrix_busy`).
- **Версия (`1.6.61 → 1.6.62`):** синхронно повышена на `+0.01`.

## [1.6.61] - 2026-12-31
- **Защита сна WebView2 на стартовой заставке (`webview_suspend.rs`):** таймер `Ожидание сна WebView2` больше не срабатывает, пока открыто окно сплэша или не прошёл стартовый прогрев приложения (`boot_ready` / 4 с).
- **Исправление таймаута трекера `mpv` и диагностика (`mpv_ipc.rs`, `player_tracker.rs`, `parityBridge.ts`, `App.tsx`):** готовность IPC `mpv` теперь проверяется по свойству `pause` вместо `time-pos` (во время буферизации MatriX `time-pos` возвращает `null`), добавлен `error_hint` с последней ошибкой канала и хвостом лога `mpv` в предупреждение о таймауте.
- **Синхронизация старта с движками и дедупликация инспектора (`boot.rs`, `mod.rs`, `commands.rs`, `argus.ts`, `App.tsx`, `RightInspector.tsx`):** добавлен флаг `engines_booted` (`RuntimeInfo` + `asrx://engines-booted`); `MetaQueue` и фоновая загрузка чартов музыки ждут запуска движков/VPN (с предохранителем 9.5 с), чтобы не отправлять стартовые запросы в `Прямое` до подъёма `amnezia-box`. В `RightInspector` добавлен сессионный кэш `checkedMetaInSession`, устраняющий повторные `cache_first` запросы при переключении вкладок.
- **Точность метаданных, постеры и музыка (`metadata_cascade.rs`, `metadata_ratings.rs`, `metadata_open_ratings.rs`, `metadata_wikidata.rs`, `ExpandedMediaCard.tsx`, `music_resolve.rs`, `music_providers.rs`, `commands_music.rs`):**
  - Введён строгий фильтр по `y_hint` (`±2` года) и ограничение `TVMaze` строго сериалами (устранена подмена фильма «Праздники» (2023) на *The Holiday* (2006) и английское описание сериала); ключ кэша метаданных повышен с `v7` до `v8`.
  - `is_wikidata_cooling_down` теперь проверяет cooldown отдельно по каждому доступному маршруту (`&clients`), чтобы `429` на `Прямое` не блокировал `AWG`.
  - В `ExpandedMediaCard` убран `loading="lazy"`, добавлен `decoding="async"` и проверка минимальных размеров загруженного постера.
  - Обновлён парсинг SoundCloud `client_id`, добавлено зеркало `discoveryprovider.audius.co`, уменьшен таймаут Sefon до 5 с, а из начальной загрузки чартов музыки исключён медленный холодный вызов `yt-dlp` (оставлен для явного поиска пользователя).
- **Версия (`1.6.60 → 1.6.61`):** синхронно повышена на `+0.01`.

## [1.6.60] - 2026-12-30
- **Полный поиск и сжатие ОЗУ всех процессов `msedgewebview2.exe` (`webview_trim.rs`, `webview_suspend.rs`, `diagnostics_procs.rs`):**
  - Устранён пропуск процессов WebView2 (`webview=0` при обрыве `ParentProcessId` у Диспетчера WebView2 на Windows): поиск дополнен точечным анализом командной строки `msedgewebview2.exe` через `sysinfo` (`--webview-exe-name`, `WEBVIEW2_USER_DATA_FOLDER`, `UserData/WebView2`, `io.asrx.app`) и последующим обходом всех дочерних процессов (Диспетчер, GPU, Renderer, Network, Storage, Audio, Crashpad). Эти же процессы теперь корректно учитываются в «Настройки → Диагностика → Процессы».
  - В «Реальный монитор» (`WebViewSleep`) добавлена контрольная запись постановки таймера (`Ожидание сна WebView2`), раздельная статистика (`asrx=... MB`, `webview=... MB`, число процессов `webview=N`) и автоматическое повторное сжатие во сне каждые 60 с, если рабочий набор превысил `36 MB`.
  - На фронтенде (`App.tsx`, `AsrxIconCanvas.tsx`) фоновые интервалы и `requestAnimationFrame` иконки теперь останавливаются не только по `document.hidden`, но и по классу/событию `asrx-webview-sleeping`.
- **Версия (`1.6.59 → 1.6.60`):** синхронно повышена на `+0.01`.

## [1.6.59] - 2026-12-30
- **Полный паритет Android (Tauri v2, `aarch64` / `arm64-v8a`) с Windows portable:**
  - **Нативный Android-оверлей (`src-tauri/android-overlay/` + `.github/scripts/apply_android_overlay.py`):** локальный HTTP/1.1 loopback-мост `LocalBridgeServer` (`127.0.0.1` + одноразовый `X-Asrx-Token`), `AsrxForegroundService` для защиты фоновых движков (`MatriX`/`rqbit`/`VPN`/`Tor`), безопасный `FileProvider` и адаптивная иконка уведомлений.
  - **Видеоплеер Media3 (`ExoPlayerActivity.kt`, `player_tracker.rs`):** полноэкранный встроенный плеер с выбором аудиодорожек/субтитров, свайп-жестами яркости/громкости, двойным тапом `±10 с`, поддержкой Android TV D-Pad, кнопкой внешнего плеера и сквозным трекингом позиции просмотра (`resume`).
  - **Системный VPN TUN (`AsrxVpnService.kt`, `process_mgr.rs`, `amnezia_box_builder.rs`):** прозрачный Android `VpnService` поверх `libhev-socks5-tunnel.so` и `libamneziabox.so` без root-прав, автоматическая остановка на `direct`-откате и выходе.
  - **Встроенный WebView-браузер (`WebViewActivity.kt`, `commands.rs`, `commands_system_ops.rs`):** изолированное окно браузера для авторизации RuTracker и веб-ссылок с `ProxyController` (AWG/Tor), мостом LibreGet `:18765` и очисткой кэша.
  - **Медиа-инструменты и музыка (`AndroidToolsRunner.kt`, `android_tools.rs`, `libreget_*`, `hum_stream.rs`, `music_resolve.rs`, `tv_remux.rs`):** встроенные `youtubedl-android`, bundled Python `gallery-dl` и `libffmpeg.so` для анализа, поиска, скачивания, ремукса ТВ и резолва потоков `Hum` / «Музыки».
  - **Все сайдкары и самообновление (`bundle_sidecars_android.sh`, `build-tauri.yml`, `updater.rs`, `updater_apply.rs`, `sidecars.rs`):** сборка и упаковка 9 Android-бинарников (`libtorrserver.so`, `libamneziabox.so`, `librqbit_bin.so`, `libtor.so`, `liblyrebird.so`, `libasrx_p2p.so`, `libhev-socks5-tunnel.so`, `libffmpeg.so`, `youtubedl-android`/`gallery-dl`), установка `.apk` из GitHub Releases и автоочистка старых `.apk`.
- **Версия (`1.6.58 → 1.6.59`):** синхронно повышена на `+0.01`.

## [1.6.58] - 2026-12-30
- **Ускорение релизной сборки и кэширования в GitHub Actions (`build-tauri.yml`, `src-tauri/Cargo.toml`):**
  - Из `[lib]` в `src-tauri/Cargo.toml` удалён неиспользуемый `staticlib`, а в десктопных джобах (Windows / macOS / Linux) перед сборкой выставляется `crate-type = ["rlib"]` без лишней сборки `cdylib` (для Android сохранено `["cdylib", "rlib"]`); в `[profile.release]` выставлен `codegen-units = 4`.
  - В `build-windows-portable` добавлено исключение рабочего каталога и кэша Cargo из проверки Windows Defender на одноразовом раннере (`Add-MpPreference`).
  - Кэширование Cargo на десктопе переведено на `actions/cache@v4` с ключом по версии `rustc`, хешу зависимостей `Cargo.toml` (игнорируя смену `version`) и недельной ротацией — при обычных коммитах шаг сохранения кэша (`Post Cache`) больше не перезагружает `1.5+ ГБ` впустую. Добавлен кэш `node_modules` / `~/.npm` по `hashFiles('package.json')`.
- **Версия (`1.6.57 → 1.6.58`):** синхронно повышена на `+0.01`.

## [1.6.57] - 2026-12-30
- **Автоматическое усыпление WebView2 и сжатие ОЗУ при сворачивании (`webview_suspend.rs`):**
  - Через **20 секунд** после сворачивания окна в панель задач или скрытия в системный трей интерфейс переводится в спящий режим (`asrx://webview-sleep` + класс `html.asrx-webview-sleeping` для паузы CSS-анимаций), а на Windows выполняется безопасное сжатие рабочего набора памяти (`K32EmptyWorkingSet`) только для главного процесса `AsrX` и его дочерних `msedgewebview2.exe` (не затрагивая `MatriX`, `rqbit`, `amnezia-box`, `tor`, `mpv` и `asrx-p2p`).
  - Добавлена опция **«Настройки → Система → Усыплять интерфейс при сворачивании»** (`webview_sleep_on_minimize`, по умолчанию **включена**) с мгновенным пробуждением при отключении или возврате окна (`WindowEvent::Focused`, `Resized`, восстановление из трея).
  - **Защита воспроизведения WebAudio (`set_webview_audio_active`):** если играет музыка в `Hum`, «Моей волне» или `LibreGet`, DOM/CSS-усыпление пропускается (`mode=trim_only | reason=audio_playing`) чтобы не прерывать звук, а запуск трека во сне мгновенно будит интерфейс (`reason=audio_started`). Все замеры `before_mb → after_mb` и `freed_mb` записываются в «Реальный монитор» (`WebViewSleep`).
- **Версия (`1.6.56 → 1.6.57`):** синхронно повышена на `+0.01`.

## [1.6.56] - 2026-12-30
- **Очистка проекта и ускорение релизной сборки:**
  - Удалены временные вложения `public/assets/aistudio/` и избыточный шаг их удаления из `.github/workflows/build-tauri.yml` (каталог по-прежнему игнорируется в `.gitignore` и вычищается плагином `vite.config.ts`).
  - Из корневого `Cargo.toml` удалены мёртвые Slint-зависимости (`slint`, `slint-build`, `tao`, `wry`, `rodio`, `lofty`, `souvlaki`, `librqbit`, `boringtun`, `smoltcp`, `reqwest`, `rfd`, `tray-icon`, `interprocess`, `winreg`, `jni`, `image`, `windows-sys` и др.) и устаревшие профили `torrserver-ui`/`infra`/`app` — оставлены только зависимости `crates/core` и `crates/asrx-p2p`.
  - Из `crates/core` удалены 27 неиспользуемых модулей наследия Slint UI (31 файл: `activity_*`, `argus_themes`, `cli`, `design_config`, `diagnostics`, `events`, `header_registry`, `history`, `i18n/`, `layout_config*`, `modules`, `music_clean`, `music_playlists`, `player_models`, `power`, `search_advice`, `summary_registry`, `table_catalog_*`, `table_v2_*`, `zone_layout_state`) без потери ни одного типа, используемого `src-tauri` или `asrx-p2p`.
  - В `src-tauri/Cargo.toml` профиль `[profile.release]` переведён на `codegen-units = 8` и `lto = false` (при `opt-level = "s"` и `strip = true`) для заметного ускорения компиляции и линковки в CI.
- **Версия (`1.6.55 → 1.6.56`):** синхронно повышена на `+0.01`.

## [1.6.55] - 2026-12-30
- **Полное удаление `aria2c` и режима `Hybrid`:**
  - Из Rust-бэкенда (`src-tauri/`) удалены `aria2_client.rs`, RPC-команды `aria2_*`, мониторинг/перезапуск `aria2c` из `sidecars.rs`, `boot.rs`, `engine_restore.rs`, `process_mgr.rs`, `diagnostics_procs.rs`, `diagnostics_watch.rs`, `macos_power.rs`.
  - В интерфейсе и настройках оставлены **встроенный `rqbit`** (офлайн-загрузки торрентов на диск) и **TorrServer `MatriX`** (потоковый просмотр и резерв); старые настройки со значением `hybrid`/`aria2`/`aria2c` автоматически мигрируют на `rqbit` в `load_downloads_config` и `modulesBridge.ts`.
  - Из CI/CD (`.github/workflows/build-tauri.yml`, `bundle_sidecars_win.ps1`, `bundle_sidecars_linux.sh`, `bundle_sidecars_android.sh`) удалена загрузка/упаковка `aria2c` и удалён скрипт `.github/scripts/bundle_macos_aria2.py` (сборка macOS теперь не устанавливает Homebrew `aria2` и быстрее/компактнее).
- **Версия (`1.6.54 → 1.6.55`):** синхронно повышена на `+0.01`.

## [1.6.54] - 2026-12-30
- **macOS `mpv` совместим с macOS 14 Sonoma (`14.8.9`):**
  - В `.github/scripts/bundle_macos_mpv.py` добавлен подкоманда `bundle-arm64-sonoma`, загружающая Homebrew-bottle **`arm64_sonoma`** (fallback `arm64_ventura`/`arm64_monterey`/`arm64_sequoia`/`all`) с явным логированием выбранных тегов.
  - В `.github/workflows/build-tauri.yml` сборка `mpv` переведена на `bundle-arm64-sonoma`, а проверка `minos` в CI ужесточена с `> 15` до **`> 14`** (гарантия запуска на macOS 14.x / 15.x / 26.x).
- **Таблица «Фильмы → Все» (`releases`) в встроенном пресете «Лайт» (`asrx.lite_preset_sync_v6`):**
  - Колонки и сортировка `releases` синхронизированы с `releases::pl:mine` (`poster, title, act_play, act_tv, act_download, act_favorite, act_add_playlist, act_share, act_delete_disk, seeds, size, kp, imdb, quality, added_at, ...`, `sort=added_at:desc`, без закрепления `season_episodes`).
- **Версия (`1.6.53 → 1.6.54`):** синхронно повышена на `+0.01`.

## [1.6.53] - 2026-12-30
- **Исправлено падение встроенного `mpv` на macOS (`SIGABRT` / `dyld` symbol not found):**
  - В `.github/workflows/build-tauri.yml` и `build-asrx-p2p.yml` раннер `build-macos` переведён с `macos-latest` (macOS 26 Tahoe) на `macos-15` (Sequoia), чтобы Homebrew `mpv` / `libmpv.2.dylib` и `asrx-p2p` были совместимы с macOS 15 и ниже.
  - В `bundle_macos_mpv.py` и CI добавлена проверка `minos` (`otool -l`) с явной ошибкой при сборке под macOS > 15.
  - В `src-tauri/src/backend/sidecars.rs` добавлено прямое чтение Mach-O `LC_BUILD_VERSION` (без зависимости от `otool`/Xcode CLI): если встроенный `mpv` собран под более новую macOS, `inspect_all_sidecars` помечает его как `Несовместим` вместо ложного `READY`.
- **«Моя библиотека» (`releases::pl:mine`) в встроенном пресете «Лайт» (`asrx.lite_preset_sync_v5`):**
  - Снят случайный `pin: "left"` с колонки `season_episodes`, из-за которого она переносилась в самое начало таблицы перед кнопками действий `act_*` (теперь порядок колонок соответствует сохранённому пресету).
- **Разделены кнопки паузы плеера и загрузки + защита от дубля пресета:**
  - В `TableCellRenderer.tsx` и `App.tsx` разведены подписи и логи: `act_play` теперь подписан **«Пауза плеера» / «Продолжить просмотр»**, а `act_pause` — **«Пауза загрузки» / «Продолжить загрузку»**, чтобы в «Оффлайн загрузках» не путать паузу VLC с паузой `rqbit`.
  - В `handleApplyWorkspacePreset` добавлен debounce 250 мс от двойного применения пресета.
- **Обновление сидов (`commands_tv.rs`):** таймаут fallback-поиска увеличен с `3 с` до `6 с`, при таймауте кэш сидов больше не перезаписывается нулями (`0/0`).
- **Версия (`1.6.52 → 1.6.53`):** синхронно повышена на `+0.01`.

## [1.6.52] - 2026-12-30
- **Сортировка в пресетах раскладки (`workspacePresets.ts`, `App.tsx`, `types/argus.ts`):**
  - Исправлена ошибка, из-за которой `applyWorkspacePresetToState` перезаписывал сохранённый в пресете `sortStack` старой текущей сортировкой. Теперь пресет сохраняет и применяет `sortStack` и `tab_sort_overrides` по всем вкладкам и плейлистам; при применении пресета `releaseSort` синхронизируется с активным скоупом (`releases` / `releases::feed` / `releases::pl:<id>`), в «Реальный монитор» пишется `sortTabs=N`.
- **Переключатель `Пауза / Продолжить` в загрузках (`act_pause`):**
  - `rqbit_client.rs` теперь отдаёт явный флаг `"paused": state_str == "paused"` (в том числе для завершённых раздач на паузе).
  - Кнопка `act_pause` в `TableCellRenderer.tsx` динамически меняет иконку (`⏸ Пауза` ↔ `▶ Продолжить`), подсказку и активную подсветку, а обработчик в `App.tsx` переключает состояние для `rqbit`, `aria2c` и локальных строк с записью в «Реальный монитор».
- **Обновлён встроенный пресет «Лайт» (`litePresetSnapshot.ts`, миграция `asrx.lite_preset_sync_v4`):**
  - Установлен пользовательский JSON-пресет «Лайт» (точные зоны, колонки, видимость разделов и сортировки по 16 таблицам; удалено только устаревшее поле `doubleClickAction`).
- **Исправлена ошибка `LibreGet` (`yt-dlp`) `[Errno 22] Invalid argument` на Windows:**
  - В `libreget_runner_args.rs` добавлены `--trim-filenames 120` и `--encoding utf-8`, шаблон имени файла изменён с `%(title).120B [%(id)s].%(ext)s` на `%(title).80s [%(id)s].%(ext)s` (защита от разрезания UTF-8 и превышения `MAX_PATH`).
  - В `libreget_runner.rs` заданы `PYTHONUTF8=1` и `PYTHONIOENCODING=utf-8` для дочерних процессов `yt-dlp`/`gallery-dl`, в ошибку Монитора добавлен `dir=...`.
- **Версия (`1.6.51 → 1.6.52`):** синхронно повышена на `+0.01`.

## [1.6.51] - 2026-12-30
- **Две отдельные кнопки удаления с подтверждением (`act_remove_list` / `act_delete_disk`):**
  - Встроенный диалог подтверждения **`ConfirmDeleteModal`** вместо нативного `window.confirm` (клавиши `Esc` / `Enter`, запись подтверждения и отмены в «Реальный монитор»).
  - Чёткое разделение: **`act_remove_list`** («Убрать из списка / плейлиста», янтарная подсветка) — в плейлистах убирает **только из текущего плейлиста** (в MatriX остаётся), в `rqbit` делает `forget` (файлы на диске остаются), в «Избранном» снимает отметку, в «Истории» убирает в корзину. **`act_delete_disk`** («Удалить из MatriX / с диска», красная подсветка) — удаляет раздачу из MatriX / задачу и файлы `rqbit` с диска (с копией в Корзине) либо навсегда из Корзины.
- **Надёжная подгрузка серий в поиске и Топ-24:**
  - В `inspect_torrent_files` добавлена **прямая загрузка `.torrent` с `d.rutor.info/download/<id>`** (без добавления в MatriX и быстрее `iTorrents`/`Torrage`).
  - В `handleLoadRowFiles` добавлен пошаговый **опрос MatriX DHT** (до 10 попыток × `1.5 с`) с живым статусом в `EpisodePickerPopover` («Ищу .torrent на RuTor…» → «Жду список серий от пиров (2/10)…»).
- **Исправлены ошибки из лога `v1.6.50`:**
  - **`mpv` / `rqbit`:** `open_local_rqbit_file` теперь открывает локальный файл только при `detail.finished`, а недокачанные раздачи всегда стримит через `/torrents/{id}/stream/{idx}` (исправляет вылет `mpv` за `1.7–2.0 с` и `os error 2`).
  - **`search_torrents`:** `RuTracker HTTP 403` больше не превращает пустой ответ (например, при опечатке) в фатальную ошибку `ERROR`, если `RuTor`/`JacRed` отработали штатно.
  - **`rqbit_control_torrent`:** `HTTP 400` на `pause`/`start` (уже в нужном состоянии) обрабатывается мягко с автообновлением списка и записью в Монитор.
- **Чистка устаревшего кода:** удалены старая кнопка `Серии (10)` в `ExpandedDescPanel`, `expandedSeriesId` / `renderEpisodeDrawerContent`, `showSeriesBadge`, `showSeriesArrow`, `.vt-play-split` / `.vt-play-caret`, поля `doubleClickAction` / `seriesPlayMode`. Редактор столбцов не изменялся.
- **Версия (`1.6.50 → 1.6.51`):** синхронно повышена на `+0.01`.

## [1.6.50] - 2026-12-30
- **Максимально простое разделение `Play` / двойного клика / `На ТВ` / «Серии»:**
  - **`Play` и двойной клик / `Enter` по строке** теперь строго одинаковы (`App.tsx`, `UnifiedTableV2.tsx`, `TableCellRenderer.tsx`): всегда запускают/ставят на паузу **локальный системный плеер** (с начала или с последнего сохранённого места/серии) и больше **никогда** не перехватывают DLNA ТВ.
  - **`На ТВ` (`act_tv`)** работает по той же логике (не смотрели → сначала, смотрели → с последнего места/серии), но отправляет на DLNA ТВ; порог автопродолжения выровнен до **`>= 5` сек** (как в локальном плеере), проверка сериала объединена через `isLikelySeriesRow(row) || episodes.length > 1`.
  - **`EpisodePickerPopover` (открывается по клику на столбец «Серии»):** напротив каждой серии размещены две чёткие парные иконки — **`Play`** (локальный плеер) и **`На ТВ`** (DLNA ТВ); добавлена передача `onOpenSeriesPicker` и в расширенный режим строк `UnifiedTableV2.tsx`.
  - **Убран визуальный шум:** удалены оба лишних селекта (`Двойной клик по строке` и `При нажатии Play на сериале`) из `TablesConfigSubPanel.tsx` и `TableV2Modal.tsx`, стрелка `▾` у кнопки `Play` (`vt-play-split`) и дублирующий бейдж серий на постере в расширенном режиме.
- **Версия (`1.6.49 → 1.6.50`):** синхронно повышена на `+0.01`.

## [1.6.49] - 2026-12-30
- **Интерактивный столбец «Серии» (`season_episodes`):**
  - Переиспользован существующий столбец `season_episodes` (`tableCatalog.ts`, `tableCellValue.ts`, `TableCellRenderer.tsx`, `UnifiedTableV2.tsx`, `argus-table.css`): переименован в «Серии» (68 px, мин. 52 px).
  - Для одиночных фильмов ячейка пустая; для сериалов и раздач с `> 1` видеофайлом отображается компактная кликабельная кнопка с иконкой серий, счётчиком и `▾`, открывающая `EpisodePickerPopover` (с отметкой «где остановились», `▶`, кнопкой «На ТВ», фильтром сезонов и автоподгрузкой файлов). В лог Монитора пишется число найденных серий (`eps=N`).
  - Столбец включён по умолчанию в пресетах таблиц `releases`, `basic_search_top`, `history_favorites` (`tablePresets.ts`) и во встроенном пресете раскладки **`Лайт`** (`argusCatalog.ts`).
- **Пресет `Лайт` и размещение аудиоплееров (`argusCatalog.ts`, `App.tsx`):**
  - В `buildBuiltinLitePreset()` скрыты разделы `Музыка` (`my_wave`) и `Сообщество (iroh P2P)` (`community`); раздел **`Музыка · hum`** (`hum`) оставлен видимым.
  - Включён нижний левый мини-плеер (`left_blocks.audio: true`) на всех вкладках; миграция поднята до `asrx.lite_preset_sync_v3` (с записью в Монитор).
  - Полные нижние аудиоплееры (`HumPlayerBar`, `LibreAudioBar`, `MusicDeckBar`) теперь отображаются **только на своих вкладках** (`hum`, аудио-режим `libreget`, `my_wave`) и больше не перекрывают «Фильмы» и другие разделы.
- **Честная диагностика кэша рейтингов (`metadata_ratings.rs`):**
  - Добавлен `mark_cached_diag`: при отдаче сохранённого результата из 14-дневного кэша строка `diag` помечается префиксом `from=cache | ...`, чтобы исторические метки `AWG` не путались с живыми сетевыми запросами.
- **Версия (`1.6.48 → 1.6.49`):** синхронно повышена на `+0.01`.

## [1.6.48] - 2026-12-30
- **Автозагрузка файлов и определение сериалов по количеству видеофайлов (библиотека + поиск):**
  - Добавлена не засоряющая MatriX команда `inspect_torrent_files` (`commands_media.rs`): сначала read-only запрос в MatriX (`action: "get"`), затем публичный кэш `.torrent` (`iTorrents` / `Torrage`) с разбором файлов через `torrent_bencode.rs`.
  - В `App.tsx` добавлена отложенная автозагрузка файлов (`280ms`, дедуп по сессии) при выборе строки **в библиотеке и в поиске**, а также фоновая предзагрузка для первых 8 результатов поиска и Топ-24.
  - В `mediaEpisodes.ts` из подсчёта серий исключаются `sample.*` клипы (при наличии других видеофайлов), а при обнаружении `> 1` видеофайлов тип раздачи автоматически обновляется на `Сериал`.
- **Пульт DLNA (`DlnaRemoteBar.tsx`):**
  - Выбор серий переведён с отдельной раскрывающейся панели `.dlna-ep-panel` на стандартный нативный **`<select>`** (в едином стиле с `Звук`, `Субт` и `Экран`) в `default` и `lite` вариантах, с автоподгрузкой списка из MatriX при старте сессии и при фокусе/нажатии.
- **Исправление ошибок `DLNA Pause (701): Transition not available` (`useDlnaRemote.ts`, `App.tsx`):**
  - Живой `transportState` из опроса ТВ теперь синхронизируется в `activeVideoPlayback.paused`; при `701` повторно запрашивается реальный статус ТВ и отправляется корректная команда (`play`/`pause`) вместо повторного неверного `pause`.
- **Выравнивание `auto`-маршрутизации `Прямое ↔ VPN` по всем модулям:**
  - `hum_ytm.rs`: выделена общая `resolve_module_clients(module_key, target_url)` — `metadata_ratings` и `playlist_restore` переведены на `"movies"`, `libreget_audio` — на `"libreget"` с реальным URL, `music_resolve` и `music_stream_proxy` — на `"music"` вместо скрытого наследования `"hum"`.
  - `search_smart.rs`: добавлена `resolve_active_proxies_detailed` — в логах разделяются собственный процесс `AWG`/`Tor` и внешний слушатель (`AWG(ext)`/`Tor(ext)`).
  - `search.rs` / `search_rutracker.rs` / `commands_media.rs`: в режиме `auto` добавлен откат на `Прямое` для `RuTor`/`JacRed`/Топ-24 при сбое прокси; `RuTracker` переведён на учёт `module_vpn` (`auto`/`vpn`/`direct`), UA обновлён до `AsrX/1.6.48`, ошибки всех зеркал больше не «глотаются» молча.
  - `App.tsx`: до первого ответа `telemetry` в логе отображается `AWG:проверка` вместо `AWG:авто`.
- **Защита от двойного клика `Play` в `Hum` (`useHumPlayer.ts`):** добавлен синхронный `resolvingTrackIdRef`, исключающий параллельный двойной вызов `hum_resolve_stream` (без блокировки повторов после ошибки).
- **Версия (`1.6.47 → 1.6.48`):** синхронно повышена на `+0.01`.

## [1.6.47] - 2026-12-30
- **3 режима кнопки Play для сериалов (настройка `seriesPlayMode` в `Таблицы и столбцы` и модалке таблицы, сохраняется в пресетах):**
  - `Открыть список серий` (по умолчанию) — компактное окно `EpisodePickerPopover` с большой кнопкой «Продолжить Сx·Еy», вкладками сезонов, именами файлов, `▶`, `На ТВ` и автоподгрузкой из MatriX;
  - `Раскрыть серии под строкой` — встроенная панель `vt-ep-drawer` теперь работает и в **компактном**, и в **расширенном** режиме;
  - `Сразу продолжить последнюю + стрелка ▾` — мгновенный запуск последней сохранённой серии (исправлен жёсткий `fileIndex = 1` в `handlePlayRow`) и компактная стрелка `▾` рядом с кнопкой Play.
- **Всегда доступный список серий в пульте DLNA (`DlnaRemoteBar.tsx`, `App.tsx`):**
  - Кнопка **`Серии ▾`** теперь видна всегда (в `default` и `lite` режимах), даже если файлы ещё не подгружены или файл один — по клику раскрывается список с реальными именами файлов, подсветкой текущей серии, переключением в 1 клик и автоподгрузкой из MatriX (`handleDlnaLoadEpisodes`).
- **Исправления всех ошибок и предупреждений из лога `v1.6.46`:**
  - `toggle_tracked_player_pause_cmd` / `player_tracker.rs` / `App.tsx`: при закрытом `mpv` (`os error 2` / dead pipe) очищается устаревшее состояние и выполняется перезапуск плеера без ложного `ERROR`.
  - `handleCastToTv`: при переключении на DLNA ТВ отменяется 60-секундный таймер опроса `mpv` (убран `WARN: Таймаут подключения к плееру`).
  - `screenshot.rs`: отсутствие скриншотов `F9` за сессию возвращает `Ok(count: 0)` с логом `info` и жёлтым тостом вместо `ERROR`.
  - `App.tsx` (`MetaQueue`): передаётся `isLikelySeriesRow(item)` вместо `item.type === 'Сериал'`.
  - `dlna_cast.rs`: добавлено декодирование XML/HTML-сущностей (`75&quot; Crystal UHD` → `75" Crystal UHD`).
  - `hum_audio_proxy.rs`: события `Smart TV` пишутся с источником `"LanBridge"` вместо `"AudioProxy"`.
  - `telemetry.rs` / `App.tsx`: статус `AWG`/`Tor` учитывает реально открытый локальный SOCKS-порт через `resolve_active_proxies`.
  - `portableUiState.ts`: увеличен debounce `save_ui_state` (`400ms → 1200ms`) для снижения нагрузки при частых изменениях UI.
  - `RightInspector.tsx`: при заметном отличии имени файла от заголовка отображается компактная строка `Файл: ...`.
  - `TablesConfigSubPanel.tsx`: в логе применения пресета выводится `Общая` вместо `Поиск`, когда редактируются общие настройки.
- **Версия (`1.6.46 → 1.6.47`):** синхронно повышена на `+0.01`.

## [1.6.46] - 2026-12-30
- **Гибридная работа с сериалами в расширенной таблице (`mediaEpisodes.ts`, `ExpandedMediaCard.tsx`, `UnifiedTableV2.tsx`, `argus-table.css`):**
  - Исправлен баг индексации серий: `getEpisodeItems()` сохраняет точный 1-based `rawIdx` внутри исходного `row.files`, чтобы `.srt`/`.nfo`/`.jpg` не сдвигали воспроизведение и DLNA.
  - Кнопка **«Серии»** теперь отображается для сериалов даже до загрузки файлов (и компактным бейджем на постере при скрытом описании); клик при пустом списке автоматически подгружает файлы из MatriX.
  - В выдвижной панели: снят жёсткий лимит 60 файлов (прокручиваемая сетка), добавлены вкладки сезонов (`Все | Сезон 1 | Сезон 2`), подсветка последней серии, галочка `✓` для предыдущих серий, кнопки **`▶`** и **`📺` (На ТВ)** на каждой серии, а также «Продолжить Сx·Еy».
- **Выбор серии в мини-плеере DLNA (`DlnaRemoteBar.tsx`, `useDlnaRemote.ts`, `parityBridge.ts`, `App.tsx`):**
  - Добавлен компактный переключатель **`‹ [С1·Е3 из N ▾] ›`** в обеих версиях пульта (`default` и `lite`), видимый только для раздач с > 1 видеофайлом.
  - При отправке на ТВ по умолчанию выбирается сохранённая последняя серия (вместо жёсткого `raw_index=1`).
  - Добавлено автопредложение **«След. серия →»**, когда телевизор останавливается в конце серии (≥90% / последние 35 сек).
- **Исправления по логу `v1.6.45`:**
  - Автоопределение сериалов (`looks_like_series_title` / `isLikelySeriesRow`): `[01x01-07 из 08]`, `[02x01-13 из 17]`, `(сериал)`, `1 сезон`, `S01E` больше не уходят с `isSeries=false`.
  - Парсер года (`sanitize_release_year`): разрешения `1920x1080` / `1920×1080` / `1920p` больше не дают `yearHint=1920`.
  - Фильтр не-видео (`lan_bridge_sort.rs`, `commands_metadata.rs`): расширен для `mr3`/`МР3`/`мр 3`, `[чит.`, `аудиокниг`, фото-паков (`фото и картинки`, `1000 шт`, ` jpg`, `nsfw`, `эротика`) и topic URL `-mr3`/`audiobook`.
  - Телеметрия (`activity.rs`): санитизация пробелов в `trace_id` (`tr-smart tv-...` → `tr-smart-tv-...`) для корректного парсинга `key=value`.
  - Производительность: `save_ui_state` переведён в `async` + `spawn_blocking` с кэшем в памяти (убраны лаги ~1 с); `probe_tv_audio_tracks` получил `-probesize 10M -analyzeduration 3000000` и 10-минутный кэш per URL; `META_RECENT_CACHE` увеличен с 25 с до 5 мин (3 мин для промахов).
  - Hum (`useHumPlayer.ts`): отмена незавершённого `hum_resolve_stream` при паузе и защита предзагрузки от устаревших ответов.
  - Постеры (`posterFallback.ts`): добавлен откат с YouTube `hq720_custom_*.jpg` на `hqdefault.jpg` / `mqdefault.jpg`.
- **Версия (`1.6.45 → 1.6.46`):** синхронно повышена на `+0.01`.

## [1.6.45] - 2026-12-30
- **Статус-бары Lampa TV (`HeaderStatusBar` и `BottomStatusBar`) и подсказка `:8091`:**
  - Статус-бары всегда отображают именно плейлист, привязанный к Lampa TV (`lampa_playlist_id`), с мгновенным оптимистичным обновлением после смены `sort_mode`.
  - При выборе колонки, не поддерживаемой в Lampa (`imdb`, год и т.п.), отображается явный суффикс `(откат)` (например, `Мой · Новые ↓ (откат)`). Если в таблице открыт другой плейлист, подсказка явно сообщает об этом.
  - В «Настройки → Загрузки и Lampa TV» и подсказках статус-бара уточнено, что на ТВ нужно указывать порт **`:8091`** (а не `:8090` MatriX).
- **Пресеты раскладки (`LayoutConstructorPanel.tsx`, `workspacePresets.ts`):**
  - Добавлена кнопка **«Дублировать»** у каждого пресета (создаёт независимую копию с новым `id`, суффиксом `(копия)` и гарантированным снимком `nav_order`).
  - Копирование JSON всегда включает актуальный `nav_order`; при импорте JSON с уже существующим `id` создаётся новый пресет без перезаписи исходного; применение пресета без `nav_order` больше не сбрасывает видимость меню.
- **Lampa TV / метаданные / не-видео фильтр:**
  - Единый словарь `is_likely_audio_or_non_video_title` (`lan_bridge_sort.rs`) теперь используется и в `commands_metadata.rs` (`OpenRatings`), чтобы не тратить время на `Russian rock`, `Дискотека Авария`, `Disco90 Avtoradio` и подобные сборники.
  - В `is_audio_or_non_video_matrix_item` введён подсчёт аудио- vs видео-файлов — музыкальные раздачи с одним бонус-клипом также скрываются на ТВ.
  - Исправлен баг сигнатуры дедупликации лога `lan_bridge.rs` (добавлен `sort_ctx.sort_mode`).
  - В `metadata_open_ratings.rs` отфильтрованы смешанные кириллица/латиница слова (фикс запроса `Мaksим → aks.json`).
  - Добавлена дедупликация одновременных и повторных (25 с) вызовов `resolve_media_metadata` с `reason=inflight_dedup` и явные `reason=` коды промахов (`cooldown_429`, `net_block_or_no_vpn`, `waf_202`, `no_match`).
- **Компактная AI-телеметрия (`activityFormat.ts`, `activityLogger.ts`, `activity_store.rs`, `AGENTS.md`):**
  - Короткие сквозные trace ID (`t1`, `t2`, …) для кликов UI и `traceAsyncAction`.
  - Компактный формат «Копировать сессию»: дата вынесена в шапку один раз, строки `#seq HH:MM:SS.mmm STATUS mod::src [event] tid=... dur=... | ...`, схлопнуты повторяющиеся имена `SLOW` IPC.
  - Расширена санитизация секретов (`ndus`, `jstoken`, `passphrase`, `user:pass@` в URL) в TS и Rust.
- **Версия (`1.6.44 → 1.6.45`):** синхронно повышена на `+0.01`.

## [1.6.44] - 2026-12-29
- **Виджет Lampa TV в верхнем статус-баре (`HeaderStatusBar`):**
  - Виджет `lampa_tv` добавлен в каталог верхнего статус-бара `TOP_STATUS_CATALOG`, по умолчанию включён в секцию «Фильмы» (`DEFAULT_SECTION_WIDGETS.releases`) и пресет «Лайт».
  - Поддерживает оба режима: карточное представление `LampaTvTile` (иконка ТВ, подпись источника и сортировки, цветной акцент/янтарный статус) и компактную кнопку-чип в стиле `slim`; клик открывает «Настройки → Загрузки и Lampa TV».
  - При первом запуске выполнена миграция `'asrx.top_lampa_tv_v1'`.
- **Устранение расхождения плейлистов и порядка на Lampa TV (:8091):**
  - **Автоматическая фильтрация аудио и не-видео:** в `lan_bridge_sort.rs` добавлены `is_audio_or_non_video_matrix_item` (проверка категории, видео/аудио файлов торрента, названий альбомов/хитов/flac/дискографий через `torrserver_core::genres::is_likely_non_video_release`) и исключение аудио в `/all.m3u` — на телевизоре больше не появляются случайные музыкальные раздачи.
  - **1-в-1 выравнивание сортировки и монотонные таймстампы:** серверная сортировка MatriX на `:8091` нормализует секунды/мс, помещает нулевые даты в конец и перезаписывает монотонные таймстампы `item["timestamp"] = now - idx` в ответе `POST /torrents` (list), защищая от сбоя порядка клиентом Lampa.
  - **Диагностика в «Реальный монитор»:** добавлены записи модуля `Smart TV` при отдаче списка раздач на ТВ с числом отфильтрованного аудио и первыми 3 фильмами.
  - **Синхронизация источника и сортировки в UI:** префикс источника (`Все · Новые ↓` или `Мой · Новые ↓`), автоматическая синхронизация SQLite `sort_mode` и `lampa_tv_prefs.json` при смене плейлистов.
- **4 опциональные настройки визуального контраста и глубины (по умолчанию выключены, внешний вид без изменений):**
  - «Контраст таблицы и боковых зон» (`panel_depth_contrast`): боковые панели и шапка чуть темнее, тонкая рамка рабочей зоны.
  - «Акцентный тинт заголовка таблицы» (`accent_thead_tint`): лёгкий тонированный оттенок шапки колонок и разделителя.
  - «Акцентная подсветка карточек» (`expanded_card_accent`): подсветка карточек и постера при наведении в развёрнутом режиме.
  - «Матовые микро-пилюли рейтингов и качества» (`soft_metric_pills`): спокойные аккуратные подложки для КП/IMDb (≥ 7.5), сидов (≥ 100), 4K/1080p и HDR.
  - Настройки доступны в «Настройки → Внешний вид → Декораторы таблиц» и в шторке «Студия дизайна Argus» с логированием в «Реальный монитор».
- **Версия (`1.6.43 → 1.6.44`):** синхронно повышена на `+0.01`.

## [1.6.43] - 2026-12-29
- **Исправление сборки Rust (`metadata_cascade.rs`):**
  - В `resolve_open_cascade` переменная `tvm_res` переведена на `mut tvm_res` + `.take()`, устранена ошибка компиляции `E0382` (`use of moved value: tvm_res`) при ветвлении `is_series / !is_series`.
- **Переключатель темы рядом с VPN и пояснение на значке Lampa TV:**
  - В `HeaderStatusBar` прямо рядом с виджетом VPN (`ModuleVpnToggle`) добавлен компактный переключатель темы (`ThemeQuickToggle`) в общей стилистике (карточка или чип): клик мгновенно переключает тёмную ↔ светлую тему с запоминанием последней тёмной темы, правый клик / долгое нажатие открывает меню из всех 6 встроенных тем; переключение фиксируется в «Реальном мониторе».
  - На значке `Lampa` в статус-баре при наведении теперь подробно отображается принцип работы зеркала сортировки (6 поддерживаемых столбцов 1-в-1 + автооткат на дату от новых к старым при выборе любых других столбцов).
- **Обновлён встроенный пресет раскладки «Лайт» (`lite`):**
  - Замещён финальным снимком пользовательской раскладки (расширенные постеры в «Фильмах», «Оффлайн загрузках» и «Видеоклипах», компактная таблица в «Музыке», карточное представление `top_status_config`, 2-строчная шапка `power`, зафиксированные ширины панелей `238 / 261 px`, порядок/видимость всех столбцов `table_store` и виджет `lampa_tv` в статус-баре).
- **Версия (`1.6.42 → 1.6.43`):** синхронно повышена на `+0.01`.

## [1.6.42] - 2026-12-29
- **Прозрачная сортировка Lampa TV (:8091) с 6 режимами, автооткатом на дату и индикатором в статус-баре:**
  - **6-й режим — рейтинг Кинопоиска (`kp`):** в `lan_bridge_sort.rs` добавлено чтение рейтинга КП из SQLite `asrx_playlist_meta` и сортировка раздач для Lampa TV (`↑/↓`, записи без рейтинга КП остаются внизу списка от новых к старым); вариант «КП» добавлен в выпадающие списки сортировки `ReleasesControlBar` и `PlaylistsManagerModal`.
  - **Зеркало 6 столбцов + автооткат на «По дате (новые → старые)»:** при сортировке в «Моей библиотеке» / плейлистах по столбцам «Дата / Добавлено», «Название», «Сиды», «Размер», «КП» или «# / Ручной порядок» Lampa TV синхронизируется 1-в-1 (с учётом `↑/↓`). При выборе любого другого столбца (`IMDb`, `Год`, `Качество`, `Трекер` и т.д.) Lampa TV автоматически переводится на сортировку по дате от новых к старым (`new`, `desc: true`), не оставляя скрытых старых режимов; каждое переключение и откат логируются в «Реальный монитор».
  - **Индикатор статуса Lampa TV в статус-баре:** в `BottomStatusBar` (и пресеты «Основной» / «Лайт») добавлен компактный виджет `lampa_tv` с иконкой ТВ, текущим режимом/направлением (`Новые ↓`, `Сиды ↓`, `КП ↓`, `Название ↑`, `Ручная`) и подсказкой при автооткате; клик открывает «Настройки → Загрузки и Lampa».
- **Навигация «Музыка hum»:**
  - Пункт левого и мобильного меню «Музыка основной» переименован в **`Музыка`** с крошечным тихим суффиксом **`hum`** рядом (`9px`, приглушённый цвет без скобок и плашек).
- **Версия (`1.6.41 → 1.6.42`):** синхронно повышена на `+0.01`.

## [1.6.41] - 2026-12-29
- **Ускорение загрузки постеров, описаний и оценок без потери покрытия (100% открытые источники):**
  - **Параллельный backend-каскад (`metadata_cascade.rs`, `metadata_ratings.rs`, `commands_metadata.rs`):** провайдеры (iTunes RU, RuWikipedia, TVMaze, IMDb Suggest, префетч страницы RuTor `topic_url`, пары `KP XML + IMDb Suggest` и `IMDb TSV + Cinemeta`) теперь запрашиваются параллельно через `tokio::join!`; на Wikidata добавлен семафор (макс. 2 одновременных запроса с шагом 240 мс) для защиты от `HTTP 429`.
  - **Исправлен пропуск кэшем строк Топов с `topic_url`:** в кэше рейтингов и ключе `MetaQueue` учитывается наличие `topic_url`, поэтому прежняя проверка названия в библиотеке без `topic_url` больше не блокирует догрузку полного описания и постера со страницы RuTor (а при отсутствии и постера, и описания повтор разрешён уже через 15 минут).
  - **Поток метаданных быстрее (`MetaQueue` + настройки):** параллельность по умолчанию повышена `2 → 4` потока (на выбор `1 / 2 / 3 / 4 / 6`), увеличены размеры пачек (`30 / 40`), сокращена пауза между пачками (`450 → 60 мс`).
- **Жёсткая изоляция и фиксация сортировки для каждой вкладки, плейлиста и ленты Топа:**
  - Для лент внутри вкладок заведены собственные скоупы таблиц (`releases::feed`, `offline_downloads::feed`, `music::feed`), отдельные от библиотек и плейлистов (`releases`, `releases::pl:<id>`). Переход в «Топ 24ч» или клик по заголовкам столбцов больше не сбрасывает и не перезаписывает сортировку «Моей библиотеки» или других вкладок; выбор плейлиста и переключение пресета раскладки («Основной» / «Лайт») также сохраняют пользовательскую сортировку `sortStack` на всех вкладках.
- **Выбор строк в Топах, возврат кликом по меню и устранение лагов IPC:**
  - **1-клик в «Фильмы → Топ»:** `selectedRow` теперь включает строки активного `inlineTabFeed`, поэтому выбранный фильм/сериал из Топа сразу открывается в правом инспекторе `RightInspector`.
  - **Возврат в «Мою библиотеку»:** повторное нажатие на «Фильмы» (и «Оффлайн загрузки» / «Музыку») в левом меню при открытой ленте Топа/поиска сбрасывает её обратно на локальную библиотеку.
  - **Быстрый отклик при старте и выборе строк:** убраны лишние 3-секундные запросы `refresh_torrent_seeds` к MatriX для строк Топа (`not_in_matrix: true`, фильтр `srch-`), `get_running_sidecars` переведён в `async`, таймаут `/echo` при опросе MatriX сокращён `4000 → 1600 мс`.
- **Версия (`1.6.40 → 1.6.41`):** синхронно повышена на `+0.01`.

## [1.6.40] - 2026-12-29
- **Исправление сборки Rust (`src-tauri/src/backend/metadata.rs`):**
  - В `save_metadata_settings` исправлена инициализация `TauriMetadataSettings` с сохранением новых полей (`follow_table_sort`, `selected_fetch_policy`, `meta_concurrency`) через `..cur` (устранена ошибка компиляции `E0063` в CI).
- **Версия (`1.6.39 → 1.6.40`):** синхронно повышена на `+0.01`.

## [1.6.39] - 2026-12-29
- **Максимальный визуальный снимок в пресетах раскладки («Основной» / «Лайт» / свои + JSON):**
  - **Полные конфигурации таблиц (`table_store`):** пресет сохраняет и восстанавливает таблицы целиком для всех вкладок — порядок, видимость, ширины и закрепление (`pin`) всех столбцов (включая «Постер» и значки действий), высоту строк, масштаб ширины, режим «Компактный / Расширенный с постером», высоту расширенного постера, масштаб шапки карточки, показ описания, режим ширины (`auto`/`full`), итоги, тепловую подсветку, мини-графики, сортировку и группировку.
  - **Панели, шапка и полушапка (`header_config`, `top_status_config`, `telemetry_bar_widgets`):** пресет фиксирует пресет шапки (`compact`/`standard`/`power`), ширину и синхронизацию поиска, порядок/размещение/видимость виджетов шапки, карточки/шкалы верхнего статус-бара, виджеты телеметрии и взаимный обмен панелей (`panels_swapped`).
  - **Геометрия, сетка и капсулы (`design_snapshot` + `zone_styles`):** пресет сохраняет все 14 размеров интерфейса (`font_px`, высоты шапки/полушапки/строк/статус-баров, ширины левого и правого меню, поиска и колонок настроек, радиус и размер постера), режим и прозрачность сетки (включая переопределения каждой из 7 зон), стиль/размер капсул, декораторы строк и значки «⚙».
  - **Независимость от цвета и вкладки:** переключение пресета раскладки больше не сбрасывает выбранную цветовую тему, акцент, систему иконок и не переключает текущую/стартовую вкладку (кроме принудительного выхода со вкладки, скрытой в самом пресете).
- **Версия (`1.6.38 → 1.6.39`):** синхронно повышена на `+0.01`.

## [1.6.38] - 2026-12-29
- **Отдельный столбец «Постер» и выровненный двухуровневый расширенный режим таблиц (`UnifiedTableV2`):**
  - **Выделенный столбец «Постер» (`poster`, #2 в каталоге из 139 столбцов):** постер вынесен из столбца «Название» (`title`) в самостоятельный настраиваемый столбец во всех 14 встроенных пресетах и с автомиграцией сохранённых конфигураций. Его можно скрывать, закреплять, менять ширину или перемещать как любой другой столбец.
  - **Единая сетка колонок в компактном и расширенном режиме (`expanded_poster`):** в расширенном режиме слева на всю высоту строки (`rowSpan=2`) отображаются ведущие столбцы (`☑` и крупный постер с правильными пропорциями 2:3 / 1:1 / клип), справа верхняя 1/3 строки рендерит все видимые столбцы (`Название`, значки действий `act_*`, `КП`, `IMDb`, `Размер`, `Сиды`, `Дата` и др.) строго по вертикальной сетке под `<thead>` как в компактном виде, а нижние 2/3 занимают объединённую область с описанием, строкой мета-параметров и кнопкой «Серии (N)».
  - **Удобство прокрутки и выделения:** блок описания закрепляется при горизонтальной прокрутке (`sticky`) рядом с закреплённым постером, а выделение, ховер, зебра и перетаскивание строк охватывают обе подстроки как единую карточку.
- **Версия (`1.6.37 → 1.6.38`):** синхронно повышена на `+0.01`.

## [1.6.37] - 2026-12-29
- **Единые полные пресеты раскладки вместо отдельного Лайт-режима:**
  - Удалён старый отдельный «Лайт-режим» (`LiteModeSettingsPanel.tsx`, `liteModePreset.ts`, вкладка настроек `'lite'`, профиль `'lite'`, табличные пресеты `lite::*`, диалог подтверждения выхода и CSS `.is-lite`).
  - Расширен формат `WorkspacePreset` (`src/utils/workspacePresets.ts`): теперь один пресет целиком сохраняет видимость всех 7 зон, `header_rows`, `nav_collapsed`, `nav_position`, блоки левого меню (`left_blocks`), порядок и видимость разделов (`nav_order`), верхние слоты вкладок (`tab_center_slots`), переопределения зон вкладок (`tab_zone_overrides`), режим строк таблиц (`tab_row_view_modes`: компакт / постеры), позицию телеметрии, виджеты нижнего статус-бара и показ плашки «Скрытые панели».
  - В **«Настройки → Раскладка»** добавлены встроенные пресеты **«Основной»** и **«Лайт»**, кнопки перезаписи существующего пресета (`↻`), копирования JSON пресета в буфер (`Копировать JSON`), создания нового пресета и импорта/вставки готового JSON.
  - В нижней панели статуса (`BottomStatusBar`) вместо сегментного переключателя устройств выведено компактное выпадающее меню пресетов раскладки с отображением всех сохранённых пресетов и переходом к их настройке.
- **Версия (`1.6.36 → 1.6.37`):** синхронно повышена на `+0.01`.

## [1.6.36] - 2026-12-29
- **Умная очередь метаданных для Топов, поиска и библиотеки:**
  - Исправлено: при выборе Топа или inline-поиска в «Фильмах» (`inlineTabFeed.releases`) очередь метаданных теперь обрабатывает **весь текущий запрос** (постеры, описания и оценки), записывая результаты прямо в строки Топа/Поиска (в `applySingleResult`, клик-эффекте и `onMetadataResolved`).
  - Порядок очереди **всегда идёт сверху вниз строго в текущем порядке сортировки таблицы** (`sortMediaRows(rows, sortStack)` для библиотеки и `releasesFeedSort` для Топ/Поиска), а выбранная строка всегда идёт первой с наивысшим приоритетом.
  - Полностью загруженные записи в библиотеке берутся сразу из кэша SQLite / `playlistMetaCache` без повторных запросов в сеть.
- **Кнопки обновления метаданных:**
  - **«Обновить недостающие»** теперь учитывает не только постеры и рейтинги, но и **пустые/сырые описания**.
  - Рядом с ней закреплена кнопка **«↻ Обновить всё»** (принудительный `force_refresh` постеров, описаний, оценок и сидов для всего текущего списка, включая Топ/Поиск).
- **Настраиваемые опции по умолчанию (`Настройки → Метаданные` + `TauriMetadataSettings`):**
  - `follow_table_sort` (по умолчанию `true`) — очередь следует сортировке таблицы сверху вниз.
  - `selected_fetch_policy` (по умолчанию `'cache_first'`) — при клике по уже полностью загруженной строке брать из кэша либо всегда перепроверять сеть (`'always_refresh'`).
  - `meta_concurrency` (по умолчанию `2`) — настраиваемая параллельность очереди (`1 / 2 / 3` потока).
- **Версия (`1.6.35 → 1.6.36`):** синхронно повышена на `+0.01`.

## [1.6.35] - 2026-12-29
- **Углы скрытия и разворота боковых панелей:**
  - Кнопка скрытия левого меню перенесена в крайний верхний левый угол (`LeftSidebar.tsx`), кнопка скрытия правого остаётся в верхнем правом углу (`RightInspector.tsx`), а кнопки разворота `.panel-edge-restore` перенесены с середины экрана (`top: 50%`) в те же верхние углы (`top: 6px`).
- **Раздельная сортировка в «Фильмах»:**
  - Для режимов «Топ / Поиск» (`inlineTabFeed.releases`) заведено отдельное состояние `releasesFeedSort` (по умолчанию `seeds`, хранится в `localStorage`) — смена сортировки в Топе или поиске больше не перезаписывает сортировку основного плейлиста (`releaseSort` / `setPlaylistSortMode`).
- **Единый полноценный аудиоплеер снизу (без дублирования):**
  - Все три полноценных плеера (`MusicDeckBar`, `HumPlayerBar`, `LibreGetPlayerBar`) перенесены сверху в единый нижний док над `BottomStatusBar` (`placement="bottom"`). На каждой вкладке отображается только один активный плеер со всеми своими вкладко-специфичными функциями (`Волна`, лайки, тексты, очередь, DLNA, настройки). Убран дублирующий мини-бар и неактивный переключатель «Сверху» в `MusicSettingsPanel`.
- **«Видеоклипы» (`LibreGet`): отдельная панель подборок и выбор плеера:**
  - Добавлена выделенная строка `LibreGetTopBar` сразу под поиском с расширенными русскими подборками (`Клипы 4K`, `Русские хиты`, `Шансон и ретро`, `Русский рок`, `Концерты / Live`, `Трейлеры 2026`, `Фильмы`, `Стендап / Юмор`, `Подкасты`, `Ремиксы / Клуб` и аудио-подборки `Ретро 80–90-х`, `Шансон`, `В машину` и др.). Дублирующие мелкие пресеты убраны из нижней строки фильтров.
  - Обе панели подборок (`MoviesTopBar` и `LibreGetTopBar`) увеличены (`minHeight: 48px`, чипы `33px`, шрифт `12.8px`) — чуть крупнее строки поиска.
  - Добавлен переключатель плеера видеоклипов: **«Встроенный MPV»** / **«Встроенный браузер»** / **«Внешний плеер»** (с поддержкой `player_mode` в `commands_libreget.rs::libreget_play_file`).
- **Фиксы из лога и скриншота:**
  - Дедупликация параллельных вызовов `hum_resolve_stream` на фронте (`humResolveInflight` в `humBridge.ts`) и общий короткий кэш исхода на бэкенде (`hum_stream_cache.rs` / `hum_stream.rs`), чтобы ожидающий запрос не запускал `yt-dlp` повторно.
  - Декодирование HTML-сущностей и склеенного токена `amp` (`→ &`) в названиях Drivemusic (`music_providers.rs`).
  - Расширен фильтр мусора в «Фильмах»: добавлены `avtoradio`, `autoradio`, `disco90`, `radio90` (в `matrix.rs` и `App.tsx`) и строки `infohash:...` без видеофайлов.
- **Версия (`1.6.34 → 1.6.35`):** синхронно повышена на `+0.01`.

## [1.6.34] - 2026-12-29
- **Видеоплееры (единый источник правды и выбор внешнего плеера):**
  - Синхронизированы `settings.portable.player_mode` (`embedded_mpv` / `external_exe` / `system_default`), `player_settings.json` (`use_embedded_player`, `custom_exe_path`) и `settings.device_local.external_player_path` во всех трёх панелях (`SettingsView`, `MatrixPlayersPanel`, `LiteModeSettingsPanel`) через событие `asrx:player-settings-changed`.
  - В `App.tsx` и `player_tracker.rs` добавлена передача явного `player_mode`: в режиме «Встроенный mpv» старый `customPath` больше не отправляется (убраны ложные сообщения «откат на встроенный mpv»); режим «Системный ОС» сразу открывает системный плеер; в режиме «Внешний» при пустом пути используется автовыбор (VLC / IINA / системный).
  - В `Настройки → Система` добавлена строка выбора файла внешнего плеера (путь, «Выбрать…», найденные плееры, кнопка «Авто») без автоматического открытия диалога при пустом пути.
- **Метаданные, описания, год `2025` и фильтр музыки:**
  - Исправлен `onMetadataResolved` в `src/App.tsx`: теперь `description`, `imdb_id` и реальный `year` записываются в строки таблиц и в `playlistMetaCache` (описания сразу появляются в расширенных карточках таблицы и сохраняются между запусками).
  - Исправлена замена синтетического года `2025` (если `2025` отсутствует в `raw_name`/`title`) на реальный год из метаданных и в `onMetadataResolved`, и в фоновой очереди `applySingleResult`.
  - Параллельность фоновой очереди метаданных снижена с `3` до `2` (меньше `Wikidata HTTP 429`).
  - Усилен фильтр музыки в `matrix.rs` и `src/App.tsx` для раздач без списка видеофайлов (`Russian rock`, `THE BEST`, `Pt.`, `best of`, `greatest hits`, `320 kbps`, `vinyl`, `дискотека авария`, `сборник`).
- **Навигация, поиск и панель подборок в «Фильмах»:**
  - Панель `MoviesTopBar` («Топ и подборки») перенесена в `UnifiedHeader.belowSearchSlot` сразу под строкой поиска в «Фильмах».
  - Увеличена главная строка поиска (`DualSearchBar`: `40px`, `14px`, `maxWidth: 740px`), полоса подборок сделана чуть компактнее (`25px` кнопки, `minHeight: 34px`).
  - Переименованы и визуально выделены (крупнее иконка, строка и шрифт) 5 основных разделов левого меню: **«Фильмы»**, **«Оффлайн загрузки»**, **«Музыка»**, **«Музыка основной»**, **«Видеоклипы»** — с подробными описаниями их работы во всплывающей подсказке и `title`.
- **Версия (`1.6.33 → 1.6.34`):** синхронно повышена на `+0.01`.

## [1.6.33] - 2026-12-29
- **Хотфикс сборки Rust CI (`E0061` в `search.rs`):**
  - В `src-tauri/src/backend/search.rs` (`fetch_top24_full`) убран ошибочный вызов `emit_activity` с 4 аргументами; пометка об откате подборки (`fallback:{period}`) передаётся в `sources`/`errors`, а `commands_media.rs` (`fetch_top24`) штатно логирует `RuTor Топ ({period})` с уровнем `warn` при откате и `ok` при штатной загрузке.
- **Версия (`1.6.32 → 1.6.33`):** синхронно повышена на `+0.01`.

## [1.6.32] - 2026-12-29
- **Центрированная двойная панель поиска, отказ от отдельной вкладки «Поиск» и подборки «Топ» в «Фильмах»:**
  - **Двойная панель поиска (`DualSearchBar.tsx`, `UnifiedHeader.tsx`, `HumView.tsx`, `LibreGetView.tsx`):** на всех вкладках главная строка глобального поиска (плюс `magnet:`/`infohash` или URL в LibreGet) перенесена в центр, расширена и визуально выделена (`34px`, акцентная рамка/подсветка фокуса). Справа вынесен компактный локальный фильтр таблицы (`28px`), фильтрующий только текущие строки без сетевых запросов. Оба поля ведут независимую историю запросов с раскрытием по клику/фокусу, удалением отдельных строк и кнопкой «Очистить».
  - **Настройка лимита истории (`searchHistoryStore.ts`, `SearchSettingsPanel.tsx`):** добавлена настройка «Сколько запросов показывать в истории» (по умолчанию `20`, принимается любое положительное число `1..=1000`).
  - **Отказ от отдельной вкладки «Поиск» (`argusCatalog.ts`, `navTreeMeta.ts`, `src/App.tsx`):** пункт `search_and_top` убран из левого меню; сохранённые вкладки `search` / `search_and_top` / `top` автоматически перенаправляются в `Фильмы`. Поиск во вкладках «Фильмы», «Загрузки» и «Музыка» теперь выполняется прямо внутри активной вкладки с кнопкой быстрого возврата к библиотеке/загрузкам/фонотеке.
  - **Панель «Альбомы / Топ» в «Фильмах» (`MoviesTopBar.tsx`, `search_tops.rs`, `search_rutor.rs`, `search.rs`, `liteModePreset.ts`):** добавлена в слот `albums` (включена и в Основном, и в Лайт-режиме) с открытыми бесключевыми подборками RuTor/JacRed: `Моя библиотека`, `Топ 24ч`, `Топ месяц`, `Топ год`, `Топ за всё время`, `За 5 лет`, `Сериалы · Топ`, `4K HDR`, `Российские`.
- **Версия (`1.6.31 → 1.6.32`):** синхронно повышена на `+0.01`.

## [1.6.31] - 2026-12-29
- **Улучшение открытых метаданных (без API-ключей), фильтр музыки и точная дата добавления в «Фильмах», единый стиль виджета «Сеть»:**
  - **Открытый каскад метаданных (`metadata_wikidata.rs`, `metadata_open_ratings.rs`, `metadata_translit.rs`, `metadata_match.rs`, `metadata_cascade.rs`, `metadata_ratings.rs`, `commands_metadata.rs`):** глобальная блокировка Wikidata `429` заменена на раздельную по клиентам (`45s` + pacing `320ms`); добавлен per-client cooldown `180s` на IMDb HTML `waf_202`; исправлено приклеивание фамилии режиссёра после смены EN→RU в `split_mixed_ru_en`; добавлен fallback на RuWikipedia OpenSearch (`search_ruwiki_media_title`) для статей с уточнениями `(фильм)`/`(сериал)`; `lookup_ruwiki_en_title` теперь вызывается для кириллических релизов и при cooldown/промахе Wikidata; из RuTor HTML извлекаются описания (`Описание:` / `О фильме:` / `Сюжет:`); лимиты логов Монитора увеличены (`miss: 40→80`, `hit: 15→30`).
  - **Фронтенд метаданных и постеров (`metadataBridge.ts`, `posterFallback.ts`, `src/App.tsx`):** добавлена дедупликация одновременных запросов `resolve_media_metadata` (убраны двойные вызовы от инспектора и очереди); для `image.tmdb.org` / `m.media-amazon.com` приоритетно используется локальный `/api/poster-proxy`; по завершении батча очереди пишется сводка `Итог метаданных` (КП, IMDb, постеры, описания, пусто).
  - **Фильтр музыки и дата добавления в «Фильмах» (`matrix.rs`, `commands_media.rs`, `src/App.tsx`):** торренты MatriX классифицируются по реальным расширениям файлов (`file_stats`) и заголовку без подстановки фиктивного года `2025` и текущей даты `Utc::now()`; не-видео строки (`Трек`, `Альбом`, `Игра`, `Софт`) скрываются во вкладке «Фильмы» (остаются в MatriX и музыкальных разделах); в `list_matrix_torrents` и `visibleRows` подключена реальная дата добавления из `playlist_torrents.added_at`.
  - **Виджет маршрута «Сеть» (`ModuleVpnToggle.tsx`, `HeaderStatusBar.tsx`):** перерисован строго в стиле виджетов верхнего статус-бара (`.sb-chip clickable` в компактном режиме и карточка `MetricTile` в режиме карточек, без громоздкой капсулы и иконок) и теперь всегда отображается справа на **всех** вкладках.
  - **Старт (`p2p_client.rs`):** таймаут loopback-проверки `asrx-p2p` снижен с `2s` до `250ms`.
- **Версия (`1.6.30 → 1.6.31`):** синхронно повышена на `+0.01`.

## [1.6.30] - 2026-12-29
- **Настройка двойного клика в таблицах, единая пиксельная иконка на всех платформах и ужесточение проверок macOS:**
  - **Настройка двойного клика по строке (`src/types/tableV2.ts`, `tablePresets.ts`, `TablesConfigSubPanel.tsx`, `UnifiedTableV2.tsx`, `src/App.tsx`):** добавлена только в «Настройки → Таблицы» (Лайт не перегружается). Варианты: `Воспроизвести / Пауза` (по умолчанию), `Открыть карточку / инспектор`, `Раскрыть серии / файлы`, `Отправить на ТВ (DLNA)`, `Ничего (только выделить)`. Применяется и к двойному клику, и к клавише `Enter`, сохраняется в пользовательские пресеты таблиц и логируется в «Реальный монитор».
  - **Единая пиксельная иконка AsrX (`ClassicBlue`, 18×18 кубов + Play):** перегенерированы из эталонного движка `crates/core/src/asrx_icon_render.rs` все иконки: `src-tauri/icons/{icon.png,icon.ico,icon.icns,32x32.png,128x128.png,128x128@2x.png}` (Windows / macOS / Linux / Android), `assets/icons/AppIcon.icns`, `assets/icons/AsrX_{64,256,512,1024}.png`, `assets/icons/hicolor/*/apps/asrx.png`, `assets/icons/hicolor/scalable/apps/asrx.svg` и `assets/icons/tray/tray_{16,24,32}.png`. Старая гладкая версия полностью удалена; в `build-tauri.yml` пересборка `icon.icns` переведена на `assets/icons/AsrX_1024.png`.
  - **macOS CI и диагностика:** в `build-tauri.yml` добавлена строгая проверка наличия `rqbit`, `tor`, `lyrebird` (и предупреждение при отсутствии `asrx-p2p`), убран `|| true` из smoke-тестов `rqbit --help` и `ffmpeg -version`; в `dlna_cast.rs` хардкод `AsrX/1.5.15` заменён на `env!("CARGO_PKG_VERSION")`; в `commands_tv.rs` (`dlna_discover_tvs`) добавлено логирование найденных ТВ, LAN-интерфейсов и подсказки по разрешению «Локальная сеть» на macOS при пустом поиске; в `player_tracker.rs`, `sidecars.rs` и `commands_playback.rs` добавлены источник бинарника `mpv` (`Bundled` / `UserData` / `System/Brew`), длительность запуска и логирование ошибок/откатов в «Реальный монитор».
- **Версия (`1.6.29 → 1.6.30`):** синхронно повышена на `+0.01`.

## [1.6.29] - 2026-12-29
- **Фикс запуска фильмов в Lampa, синхронизация статуса движков, дочистка Лайт-режима и ускорение обновления сидов:**
  - **Lampa / Smart LAN Bridge (`lan_bridge.rs`, `lan_security.rs`, `lan_bridge_http.rs`):** в `POST /torrents` (`:8091`) разрешены безопасные операции чтения/проигрывания (`list`, `get`, `stat`, `preload`) при включённом `publish_lampa`, а в `is_trusted_lan_origin` добавлен строгий allowlist доменов Lampa (`lampa.mx`, `cub.rip`, `cub.red`, `lampa.app`, `lampa.land`, `lampac.pro`, `lampa.ru` и их поддомены по `http`/`https`). Прокси `/torrents` теперь передаёт реальный HTTP-статус MatriX. `LanBridgeState::start` принимает динамический `Arc<RwLock<String>>` для `matrix_url` — смена порта/адреса MatriX подхватывается без перезапуска моста. Добавлено логирование в «Реальный монитор» для `403` (`publish_lampa` / `Origin`), `502` и upstream-ошибок в `/torrents` и `proxy_matrix_stream`, а `lan_bridge_start` различает «уже запущен» и «запущен».
  - **Синхронизация статуса движков после старта (`src/App.tsx`):** добавлена подписка на `asrx://engines-booted` (`tauriBridge.subscribeEnginesBooted`) для немедленного обновления `runningSidecars`, `lanBridgeRunning` и `lanInfo` — устранена рассинхронизация, из-за которой в «Питание / ОЗУ» горело `○ Lampa` при реально запущенном мосте.
  - **Надёжность `MatriX` в `restore_last` (`boot.rs`):** добавлены предупреждения в «Реальный монитор», если локальный `MatriX` не удалось запустить или он отсутствовал в снимке `restore_last`.
  - **Лайт-режим (`src/App.tsx`):** удалены оставшиеся 5 жёстких проверок `layout.active_device_profile !== 'lite'` (для `TelemetryStripBar` в `above_bottom`, `DlnaRemoteBar` и нижних мини-плееров Hum/LibreGet/Музыки) и форсирование `motion-off`; `applyDeviceProfile` больше не перезаписывает глобальные эффекты `design.decorators` и `design.icon_system` при переключении в Лайт и обратно.
  - **Стабильность и скорость из анализа лога:** в `libreget_play_file` добавлен дебаунс 1.5 сек на повторный клик по тому же файлу (исключён двойной запуск `mpv.exe`); `refresh_torrent_seeds` ограничен пакетом до 20 раздач и переведён с последовательного перебора (до ~175 сек) на параллельные запросы (4 одновременно, таймаут fallback-поиска 3 сек).
- **Версия (`1.6.28 → 1.6.29`):** синхронно повышена на `+0.01`.

## [1.6.28] - 2026-12-29
- **Лайт-режим переведён на конструктор поверх основного режима (удалены дубли `src/components/lite/`):**
  - **Единый каркас вместо отдельного `LiteModeShell`:** удалены все 20 дублирующих файлов `src/components/lite/` (`getEpisodeFiles`/`cleanEpisodeLabel` перенесены в `src/utils/mediaEpisodes.ts`). Лайт-режим теперь работает как пресет конструктора (`src/utils/liteModePreset.ts`) поверх основного интерфейса, таблиц `UnifiedTableV2`, плееров и поиска (поведение поиска не менялось).
  - **Независимые раскладки и вид строк:** при переключении между Основным и Лайт-режимом раскладка и `rowViewMode` медиа-вкладок сохраняются и восстанавливаются отдельно (`asrx.layout_snapshot.*`, `asrx.row_view_snapshot.*`), поэтому правки одного режима не затирают другой.
  - **Стандартный пресет Лайт-режима:** левое меню (разделы + мини-плеер, без быстрой панели) с 5 упрощёнными разделами — «Фильмы» (`releases`), «Музыка» (`hum`), «Видеоклипы» (`libreget`), «Загрузки» (`offline_downloads`), «Настройки» (`settings`). Правый инспектор скрыт на медиа-вкладках (благодаря поддержке `tab_overrides[tab].zone_overrides.inspector.visible`), но остаётся доступен внутри настроек; по умолчанию на всех 4 медиа-вкладках включён расширенный вид строк (`expanded_poster`), верхний и нижний статус-бары, панель поиска; на «Музыке» и «Видеоклипах» — альбомы/подборки; на «Загрузках» — панель фильтров и добавления (`quick_2`).
  - **Новая вкладка «Настройки → Лайт» (`LiteModeSettingsPanel.tsx`):** открывается первой при клике на «Настройки» в Лайт-режиме; содержит переключатель Лайт-режима, сброс Лайт к стандарту, защиту выхода из Лайт-режима, быстрый выбор внешнего плеера (`Авто / VLC / IINA / Выбрать .app/.exe`) и быстрые переключатели разделов, блоков левого меню, правого инспектора, панелей вкладок и вида строк.
- **Версия (`1.6.27 → 1.6.28`):** синхронно повышена на `+0.01`.

## [1.6.27] - 2026-12-29
- **Фикс сборки macOS CI (`libhvf.dylib` / `mpv --version` Abort trap: 6):**
  - **`.github/scripts/bundle_macos_mpv.py`:** убрано переписывание `/usr/lib/libhvf.dylib` на несуществующий путь `/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Libraries/libhvf.dylib`, из-за которого `mpv --version` падал на этапе smoke-теста в CI (`Xcode 26.6`, exit code 134). Вместо этого при наличии зависимости `libhvf.dylib` скрипт автоматически собирает совместимую заглушку `Contents/Frameworks/libhvf.dylib` (`clang -dynamiclib`, `@loader_path/libhvf.dylib`) с точным списком `_HVF_*` символов из `nm -u`, совпадающей архитектурой (`lipo -archs`) и версиями Mach-O из `otool -L`, после чего единожды перелинковывает и подписывает зависимые библиотеки. Это одновременно чинит сборку CI и запускает встроенный `mpv` на macOS < 15.4 без `/usr/lib/libhvf.dylib`.
- **Версия (`1.6.26 → 1.6.27`):** синхронно повышена на `+0.01`.

## [1.6.26] - 2026-12-28
- **Кнопка отмены обновления, защита от обрыва на медленной скорости и починка компиляции Rust:**
  - **Кнопка отмены обновления (`cancel_app_update`, `updater_apply.rs`, UI):** добавлена возможность прервать скачивание обновления в любой момент. В backend внедрён атомарный флаг `UPDATE_CANCELLED` с проверкой на каждом чанке и автоматической очисткой временного файла `.part`; в IPC добавлена команда `cancel_app_update`; в интерфейсе добавлены кнопки «✕ Отменить» в карточке пакета и полосе прогресса («О программе → Автообновление»), а также кнопка быстрого сброса «✕» в нижней панели `VersionUpdateButton`.
  - **Защита от обрыва на медленном интернете (`updater_apply.rs`):** устранён жёсткий 300-секундный общий таймаут `reqwest`, обрывавший загрузку крупных релизов (~100 МБ) при скорости соединения ниже 350 КБ/с. Общий предохранительный таймаут увеличен до 1800 с, а чтение чанков переведено на таймаут неактивности (inactivity timeout) 60 секунд (`tokio::time::timeout` на каждом чанке): скачивание продолжается сколь угодно долго, пока поступают пакеты данных.
  - **Починка сборки Rust CI (`player_tracker.rs`, `commands_system_ops.rs`):** исправлена ошибка `cannot find type PathBuf in this scope` (импорт `std::path::PathBuf`) и предупреждение `unused variable: want_app` (`_want_app`).
- **Версия (`1.6.25 → 1.6.26`):** синхронно повышена на `+0.01`.

## [1.6.25] - 2026-12-28
- **Починка воспроизведения на macOS, запуск и HTTP-трекинг VLC, выбор внешних плееров:**
  - **macOS HTTP-трекинг VLC (`player_tracker.rs`):** бинарник VLC внутри пакета `.app` (`Contents/MacOS/VLC`) теперь автоматически распознаётся и запускается через `launch_vlc_with_http` с полным отслеживанием таймкода, серий и управления паузой/воспроизведением; добавлен автоматический откат на установленный VLC при сбое встроенного плеера.
  - **Выбор плеера в Finder и Лайт-режиме (`commands_system_ops.rs`, `LiteSettingsPanel.tsx`):** диалог выбора плеера на macOS теперь корректно принимает пакеты `.app` (`blocking_pick_file` с фильтром приложений); автопоиск плееров расширен на `~/Applications` и Homebrew (`/opt/homebrew/bin`); в Лайт-режиме добавлены кнопки быстрого выбора найденного плеера в 1 клик (`[Авто]`, `[VLC]`, `[IINA]`, `[Выбрать .app]`).
  - **Бандлинг MPV в CI (`bundle_macos_mpv.py`):** добавлена обработка зависимости `libhvf.dylib` для FreeType 2.15+, исключающая падение динамического линковщика `dyld: Library not loaded: /usr/lib/libhvf.dylib` на версиях macOS, где данная библиотека отсутствует в системе.
- **Версия (`1.6.24 → 1.6.25`):** синхронно повышена на `+0.01`.

## [1.6.24] - 2026-12-28
- **Единый фиксированный 3-колоночный каркас основного режима и перенос всех окон настроек в «Настройки»:**
  - **Закреплённый каркас (`App.tsx`, `LeftSidebar.tsx`, `HeaderStatusBar.tsx`, `BottomStatusBar.tsx`):** на всех вкладках основного режима (включая `Hum`, `LibreGet`, `Настройки`, `Сообщество`) сохраняется единая структура `Левое меню | Центральный блок | Правое меню` с закреплённым порядком слотов; активный аудиоплеер (`MusicDeckBar`, `HumPlayerBar`, `LibreGetPlayerBar` в аудио-режиме) всегда располагается строго под верхним статус-баром, а `BottomStatusBar` и `DlnaRemoteBar` — снизу на всех вкладках.
  - **Единая правая панель (`SettingsRightNav`, `HumLyricsPanel`, `LibreGetRightPanel`, `RightInspector`):** встраиваются в общий `.right-panel` с общим сплиттером ширины и кнопками скрытия/восстановления по краям; при скрытии боковых панелей центральная таблица автоматически расширяется.
  - **Настройка без всплывающих модалок (`TablesPanelsSettingsPanel`, `LayoutConstructorPanel`, `useSettingsSearch`):** настройки верхнего статус-бара, шапки, таблиц, нижней полосы и телеметрии перенесены в раздел «Настройки → Таблицы и панели»; `Hum` и `LibreGet` переведены на единый движок таблиц `UnifiedTableV2`.
- **Версия (`1.6.23 → 1.6.24`):** синхронно повышена на `+0.01`.

## [1.6.23] - 2026-12-28
- **Единый вид строк «Расширенный с постером» во всех таблицах (Основной режим + Лайт-режим) и кликабельные обложки:**
  - **Настройка вида строк (`RowSizeSliders`, `TableV2Modal`, `tablePresets.ts`):** добавлены переключатель `Компактный / Расширенный с постером (новый вид)`, ползунки `Размер постера` (`100–240 px`), `Размер верхнего блока (цифры)` (`80–130 %`) и галочка показа описания. В основном режиме по умолчанию сохранён `Компактный` вид (настройки и пресеты сохраняются отдельно для каждой вкладки), в «Лайт-режиме» по умолчанию включён `Расширенный с постером`.
  - **Единые таблицы Лайт-режима (`LiteModeShell`, `LiteSettingsPanel`, `UnifiedTableV2`, `LiteMusicView`, `LiteClipsView`):** «Фильмы» и «Загрузки» Лайт-режима переведены на единый движок `UnifiedTableV2` и общую модалку `TableV2Modal` (`Настройка таблицы`), а «Музыка» и «Видеоклипы» (включая `HumView` и `LibreGetView`) получили такой же расширенный карточный вид.
  - **Кликабельные постеры и обложки (`ExpandedMediaCard`, `TableCellRenderer`, `LitePoster`, `HumView`, `LibreGetView`):** в фильмах/торрентах клик по постеру открывает трейлер (`row.trailer_url` или поиск YouTube), в видеоклипах — воспроизводит клип, в музыке — переключает `Play / Пауза`.
- **Версия (`1.6.22 → 1.6.23`):** синхронно повышена на `+0.01`.

## [1.6.22] - 2026-12-28
- **Добор описаний в едином каскаде метаданных (Rust + Frontend):**
  - **Каскад метаданных (`metadata_cascade.rs`, `metadata_ratings.rs`, `metadata_open_ratings.rs`):** каскад больше не останавливается на источнике без текста описания (`IMDb Suggest`, `Wikidata`, рейтинги `КП/IMDb`) и добирает `description` из RuWikipedia / Apple iTunes RU / TVMaze / Stremio Cinemeta / IMDb JSON-LD; кеши без описания больше не консервируются на 7–14 дней (ключ кеша обновлён до `v7`, `metaCheckedStore` — до `v2` с 6-часовым окном при нехватке только описания).
  - **Приоритет видимых строк Лайт-режима (`App.tsx`, `LiteMediaTable.tsx`, `LiteModeShell.tsx`):** видимые отсортированные карточки Лайт-режима передаются в тот же приоритет очереди `resolveMediaMetadata`, чтобы верхние строки на экране догружались первыми.
  - **Диагностика (`commands_metadata.rs`, `App.tsx`):** добавлены сводный лог очереди метаданных (число строк на экране, в очереди, без описания и пропущенных кэшем) и поле `desc=N` в трассе `Поиск КП / IMDb`.
- **Сортировка по дате и единый логотип в Лайт-режиме:**
  - **Колонка `Дата` (`liteColumnConfig.ts`, `LiteMediaTable.tsx`, `LiteModeShell.tsx`, `lite-mode.css`):** добавлена видимая сортируемая колонка `Дата` (на основе общего `formatDateV2` / `normalizeTsMs` из `tableCellValue.ts`) в разделы «Фильмы» и «Загрузки», по умолчанию включена сортировка **`Дата ↓`** (сначала новые).
  - **Единый логотип (`LiteModeShell.tsx`):** статический квадрат `X` заменён на общий интерактивный компонент **`AsrxIconCanvas`** из основного режима.
- **Версия (`1.6.21 → 1.6.22`):** синхронно повышена на `+0.01`.

## [1.6.21] - 2026-12-28
- **1-к-1 паритет LibreGet и усиленное правило 14 в `AGENTS.md`:**
  - **`AGENTS.md` (Правило 14):** закреплён безусловный приоритет основного режима и запрет на расхождения функционала (любая нужная функция сначала реализуется в общем ядре и основном режиме, а в Лайт-режиме меняется только визуал).
  - **`LibreGetView.tsx` (Основной режим):** добавлены вкладка `★ Избранное (N)` поверх общего `libregetFavoritesStore.ts` (синхронно с Лайт-режимом), кнопка звёздочки в аудио- и видео-результатах поиска и сохранение запросов в общую историю `tab_libreget`.
- **Версия (`1.6.20 → 1.6.21`):** синхронно повышена на `+0.01`.

## [1.6.20] - 2026-12-28
- **Правило 14 в `AGENTS.md` и сведение всех дублей «Лайт-режима» к общему ядру (Single Source of Truth):**
  - **Удалены дубликаты в `src/components/lite/`:** `LiteDlnaRemote.tsx`, `LiteLyricsPanel.tsx`, `LiteSidebarMiniPlayer.tsx`, `liteFavoritesStore.ts`.
  - **Общие компоненты UI:** `DlnaRemoteBar` (`variant="lite"`), `HumLyricsPanel` (`variant="lite"` с автодогрузкой текста песни при просмотре другого трека), `SidebarMiniPlayer` (добавлена опциональная кнопка текста песни) и общие билдеры `buildHumMiniAudio` / `buildLibreGetMiniAudio` (`src/utils/audioMiniProps.ts`).
  - **Общие хранилища и кэш:** избранные фильмы — общий `favoritesPool` / `row.in_lib` (SQLite); любимая музыка — общий `humBridge.getLibrary()` / `toggleLike` с событием `HUM_LIBRARY_EVENT` (мгновенная синхронизация между `HumView` и «Лайт-режимом»); общий кэш `humBridge.homePicks()`; избранные видеоклипы — общий `src/utils/libregetFavoritesStore.ts` с одноразовой миграцией; история поиска — общие `tab_*` ключи (`tab_releases`, `tab_hum`, `tab_libreget`, `tab_offline_downloads`).
- **Версия (`1.6.19 → 1.6.20`):** синхронно повышена на `+0.01`.

## [1.6.19] - 2026-12-28
- **Единый автозагрузчик описаний в «Лайт-режиме», фиксы мини-плеера и карточки фильма, WebView2 и кэширование:**
  - **Автодогрузка описаний, рейтингов и постеров (`App.tsx`, `LiteModeShell.tsx`):** тот же самый `resolveMediaMetadata` `useEffect` теперь работает в лайт-режиме независимо от скрытого `activeTab` основного режима (включая `🔥 Топ 24ч` и поиск в `searchRows`).
  - **Визуальные фиксы (`lite-mode.css`, `LiteModeShell.tsx`):** исправлена специфичность `.lite-shell .lite-side-ctrl.main` (кнопка Play в левом мини-плеере снова яркая в тёмной и светлой темах); убран ложный вертикальный шов и скругление на `lite-movie-desc-cell`, описание выровнено строго под названием; повышена читаемость времени в плашке «Вы смотрели»; скрыта дублирующая строка `Результаты: «Топ 24ч»` (остаётся только для ручного поиска).
  - **WebView2 и стабильность прокси (`src-tauri/src/main.rs`):** убран флаг `--renderer-process-limit=1`, чтобы второе окно встроенного браузера с `proxy_url` не падало с `HRESULT(0x8007139F)` и не откатывалось на прямой интернет.
  - **Поиск и музыка (`LiteTopBar.tsx`, `useLiteMediaFeeds.ts`, `humBridge.ts`):** кнопка `Найти` блокируется и показывает `Ищем…` во время запроса; добавлен кэш `hum_home_picks` при сбросе поиска и защита от устаревших ответов при быстром переключении вкладок; очистка хвоста `• N просмотров` перед запросом текстов LRCLIB.
- **Версия (`1.6.18 → 1.6.19`):** синхронно повышена на `+0.01`.

## [1.6.18] - 2026-12-28
- **Фиксы поиска/пресетов и «Избранного», синхронная светлая тема, симметрия нижней панели и оптимизация ОЗУ:**
  - **Переключение фильтров после поиска (`LiteModeShell.tsx`):** клик по `🔥 Топ 24ч`, категориям фильмов или пресетам музыки/видеоклипов теперь всегда очищает строку поиска и предыдущий поисковый запрос.
  - **Надёжное «Избранное» с количеством (`liteFavoritesStore.ts`, `liteDownloadsHelper.ts`, `LiteTopBar.tsx`):** избранные фильмы сохраняются полными карточками `movieItems` (объединяются со свежими строками `mediaRows`/`searchRows`, не пропадают после перезапуска/нового поиска); на чипах `★ Избранное · N` выводятся живые счётчики во всех трёх разделах.
  - **Синхронная светлая/тёмная тема (`LiteAlertBar.tsx`, `LiteModeShell.tsx`, `App.tsx`, `lite-mode.css`):** в правый верхний угол простого режима добавлена кнопка `Светлая / Тёмная`, переключающая общую тему `design.theme` (`light_mica` ↔ последняя тёмная тема) синхронно для обоих режимов.
  - **Симметричный `BottomStatusBar.tsx`:** убран лишний второй `flex: 1` разделитель перед шестерёнкой — левая и правая группы виджетов выровнены по краям ровно.
  - **Снижение потребления ОЗУ (`useLiteVirtualWindow.ts`, `LiteMediaTable.tsx`, `src-tauri/src/main.rs`):** добавлена лёгкая виртуализация строк таблицы фильмов/загрузок (меньше DOM и декодированных постеров в памяти) и мягкие Windows-флаги `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` (`--disable-features=Translate,msPdfOOUI,msWebOOUI,msSmartScreenProtection --renderer-process-limit=1`, без отключения GPU).
- **Версия (`1.6.17 → 1.6.18`):** синхронно повышена на `+0.01`.

## [1.6.17] - 2026-12-28
- **Argus Graphite в «Лайт-режиме», настройки колонок в шапках таблиц, исправление описаний и поиска, кликабельная версия в статус-баре:**
  - **Описания фильмов (`src/App.tsx`, `src/components/lite/liteMediaHelpers.ts`):** в `applySingleResult` подключена запись `res.description` при автоподгрузке метаданных (когда текущее описание пустое или содержит сырую ссылку `Источник: RuTor (...)`); в `needsMeta` добавлена проверка на сырое описание. Пока описание ещё не пришло, вместо длинного URL отображается короткая аккуратная строка (`RuTor · 2026 — описание пока не загружено.`).
  - **Поиск видеоклипов и музыки (`LiteClipsView.tsx`, `LiteMusicView.tsx`):** убрана повторная жёсткая клиентская фильтрация `.includes(q)` для серверных результатов (она скрывала все 20 найденных клипов вроде `МакSим - Знаешь ли ты` с латинской `S`); клиентский фильтр оставлен только для локального режима `★ Избранное`.
  - **Стиль Argus Graphite и компактные столбцы (`src/styles/lite-mode.css`, `liteColumnConfig.ts`):** «Лайт-режим» оформлен в визуальном языке основного режима (тонкое Mica-свечение, графитовые поверхности, чёткие границы `1px`, активная полоса навигации, более компактные кнопки действий в сетке `table-layout: fixed`, чтобы `Смотреть`, `Трейлер`, `На ТВ`, `Скачать` не обрезались справа).
  - **Управление колонками прямо в таблице (`LiteTableHeaderRow.tsx`, `LiteSettingsPanel.tsx`):** раздел «Колонки и порядок в таблицах» убран из настроек простого режима; в конце заголовка каждой из 4 таблиц добавлена кнопка `⚙` (показ/скрытие колонок, замок фиксации и сброс вида/ширин). Добавлено **изменение ширины столбцов перетаскиванием разделителя** (с сохранением в `localStorage` и сбросом двойным кликом); заголовок колонки возвращён к виду **`Сиды`**.
  - **Кликабельная версия в нижней панели (`VersionUpdateButton.tsx`, `BottomStatusBar.tsx`):** нажатие на `v1.6.17` в основном и простом режимах проверяет обновления, показывает статус и по повторному нажатию скачивает с процентами прямо в кнопке и устанавливает обновление.
- **Версия (`1.6.16 → 1.6.17`):** синхронно повышена на `+0.01`.

## [1.6.16] - 2026-12-28
- **Удобство для новичков, полноценный DLNA-пульт, история поиска и сохранение состояния в «Лайт-режиме» (`src/components/lite/*`, `src/hooks/useDlnaRemote.ts`, `src/utils/searchHistoryStore.ts`, `src/components/UnifiedHeader.tsx`, `src/components/settings/SearchSettingsPanel.tsx`, `src/App.tsx`):**
  - В верхней панели простого режима (`LiteAlertBar`) добавлена **живая скорость (`↓ МБ/с` / `↑ МБ/с`)**, понятные русские названия (`Просмотр: Готово`, `Загрузки: Готово`, технические имена `MatriX`/`rqbit`/`aria2c` перенесены в подсказки), предупреждение при свободном месте на диске `< 10 ГБ` и кнопка **«Помощь»** (`LiteHelpModal`).
  - Добавлена плашка **«Продолжить просмотр»** (`LiteMediaTable`), понятные подписи скорости сидов (`Быстро / Средне / Медленно`), подсказки качества (`4K / Full HD / HD`) и **«Избранное»** (`liteFavoritesStore.ts`) со звёздочкой и фильтром `★ Избранное` в «Фильмах», «Музыке» и «Видеоклипах».
  - Внедрён **полноценный DLNA-пульт телевизора в лайт-режиме (`LiteDlnaRemote`)**, переиспользующий 100% логики основного режима через общий хук `useDlnaRemote.ts` (Play/Pause/Stop, ±30с, полоса перемотки, автопродолжение `С MM:SS`, аудиодорожки и субтитры через `ffmpeg remux`, масштаб экрана, громкость и mute, автосохранение позиции и отметка `≥90%`).
  - Добавлены меры безопасности: подтверждение перед удалением файлов (`LiteConfirmModal`), переключатели **«Зафиксировать колонки»** и **«Подтверждать выход из простого режима»** в настройках лайт-режима.
  - В простом режиме подключено **полное сохранение вкладки, фильтров, подборок, запросов, сортировки и позиции прокрутки** через `tabStateStore` (`litePrefsStore.ts`).
  - Добавлена **раздельная по вкладкам история поисковых запросов** (`searchHistoryStore.ts`) в основном режиме (`UnifiedHeader`) и простом режиме (`LiteTopBar`) с выпадающим списком при фокусе, удалением отдельных строк, кнопкой очистки и синхронным переключателем «Сохранять историю поиска» в обоих разделах настроек.
- **Версия (`1.6.15 → 1.6.16`):** синхронно повышена на `+0.01`.

## [1.6.15] - 2026-12-28
- **Дизайн карточек-строк, текст песен и аудио-режим клипов в «Лайт-режиме» (`src/components/lite/*`, `src/styles/lite-mode.css`, `src/App.tsx`):**
  - В разделе **«Фильмы»** реализована двухуровневая табличная строка (`rowSpan=2`): крупный постер слева задаёт высоту строки, сверху в **одну ровную линию** выстроены `Название · Год · [Сериал] · [Продолжить]`, `КП / IMDb`, `Качество`, `Размер`, `Сиды` и выровненные кнопки действий; снизу под всеми колонками **на всю ширину** выводится описание.
  - В настройках простого режима добавлен ползунок **«Размер постера и описания» (`70%–200%`, по умолчанию `110%`, `asrx.lite.poster_zoom.v1`)** с быстрыми пресетами (`80% / 110% / 150% / 200%`) — чем больше постер, тем выше строка и больше текста описания видно сразу при неподвижной верхней полосе данных.
  - В разделе **«Музыка»** (Hum) и в левом мини-плеере добавлена кнопка **`Текст`**, открывающая правую боковую панель **`LiteLyricsPanel`** (LRCLIB с синхронной подсветкой строк и перемоткой по клику); закрывается крестиком `✕` или повторным нажатием на `Текст`.
  - В разделе **«Видеоклипы»** (LibreGet) добавлена кнопка **`Как аудио`** с пояснением под шапкой и в подсказке: по умолчанию клип открывается как видео, а `Как аудио` воспроизводит только звук в фоне через существующий `libreAudioPlayer` и общий левый мини-плеер.
- **Версия (`1.6.14 → 1.6.15`):** синхронно повышена на `+0.01`.

## [1.6.14] - 2026-12-28
- **Исправление сборки Rust CI (Windows / macOS / Linux):**
  - `src-tauri/src/commands_libreget.rs` (`libreget_play_file`): ветка `Err(err)` обёрнута в блок `{ emit_activity(...); }` — устранена ошибка `E0308` (несовместимые типы веток `match`: `()` и `TauriActivityEvent`).
  - `src-tauri/src/commands_system_ops.rs`: `let mut d` заменён на затенение `let d = d.add_filter(...)` только под `#[cfg(target_os = "windows")]` — устранено предупреждение `unused_mut` на macOS и Linux.
- **Версия (`1.6.13 → 1.6.14`):** синхронно повышена на `+0.01`.

## [1.6.13] - 2026-12-28
- **Упрощённый контекстный поиск и настраиваемые таблицы в «Лайт-режиме» (`src/components/lite/*`, `src/styles/lite-mode.css`):**
  - Убран отдельный пункт **«Поиск»** из левого меню — осталось 5 разделов (`Фильмы`, `Музыка`, `Видеоклипы`, `Загрузки`, `Настройки`).
  - Поиск работает **прямо внутри текущей вкладки** с двумя явными способами сброса: крупный крестик **`✕`** в поле поиска (плюс полоса `Результаты: «…» · Сбросить`) и **повторное нажатие на активный раздел** в левом меню.
  - Раздел **«Загрузки»** объединяет оффлайн-файлы (фильмы из rqbit/aria2c + скачанные клипы LibreGet с фильтрами `Все`, `Готовые`, `В процессе`, `Фильмы`, `Клипы`) и **свободный поиск по всем торрентам без ограничений** с фильтрами `Все`, `Видео`, `Аудио`, `Программы`, `Файлы`.
  - В **«Фильмах»** убрано всплывающее окно при клике на строку (`LiteSeriesModal` удалён): в строке сразу отображаются **крупный постер** (клик по постеру запускает **трейлер**, при наведении виден значок `▶ Трейлер`), **описание** (до 3 строк) и бейдж **`Продолжить` / `Досмотрено`** (`row.resume` / `row.watched`).
  - Кнопка **`Серии`** раскрывает компактный список серий **аккордеоном прямо под строкой** (с показом позиции, на которой остановились).
  - Кнопки колонки **«Действия»** выровнены в ровную фиксированную табличную сетку (`.lite-actions-grid`) во всех 4 разделах; кнопка **`Трейлер`** сохранена.
  - Единая система **настройки и порядка колонок** (`liteColumnConfig.ts`, `useLiteColDrag.ts`): перетаскивание заголовков колонок мышью в любой из 4 таблиц + редактор колонок (вкл/выкл, вверх/вниз, сброс) в «Лайт-режим → Настройки».
- **Версия (`1.6.12 → 1.6.13`):** синхронно повышена на `+0.01`.

## [1.6.12] - 2026-12-28
- **Развитие изолированного «Лайт-режима» (`src/components/lite/*`, `src/styles/lite-mode.css`, `src/App.tsx`):**
  - Все списочные разделы («Фильмы», «Поиск», «Музыка», «Видеоклипы», «Загрузки») переведены на **крупные читаемые таблицы с сортировкой** по клику на заголовок колонки (включая сортировку по **Сидам** в фильмах/поиске).
  - В верхней строке статуса (`LiteAlertBar`) рядом с переключателем **VPN** добавлены понятные индикаторы движков: **`MatriX: В сети / Выкл`** и **`Торрент: rqbit / aria2c / Готов`**.
  - Прямо под строкой VPN добавлена **единая панель подборок и топов** для каждого раздела: в фильмах/поиске — `🔥 Топ 24ч` (загрузка `fetchTop24('24h')`), `Все`, `Фильмы`, `Сериалы`, `Мультфильмы`, `4K`; в музыке — `Топ России`, `Хиты`, `Для фона`, `Рок`, `Поп`, `В дорогу`; в видеоклипах — `Клипы России`, `Топ клипы`, `Новинки`, `Концерты`, `Танцевальные`, `Детские`.
  - В таблицу и общую карточку фильма/сериала (`LiteSeriesModal`) добавлены **описание** и кнопка **`Трейлер`** (`act_trailer`).
  - Раздел **«Музыка»** переведён на **Hum** (`humBridge` + `humPlayer`) с автозагрузкой популярной подборки и **компактным мини-плеером** (`LiteSidebarMiniPlayer`), закреплённым внизу левого меню во всех разделах Лайт-режима.
  - Добавлен новый раздел **«Видеоклипы»** (`LiteClipsView`) на базе **LibreGet** в видео-режиме (`Смотреть` — локальный файл или мгновенный запуск в браузере, `На ТВ` — через LAN URL или прямой URL, `Скачать` — оффлайн-загрузка с автообновляемым бейджем `Скачан`).
  - В «Загрузках» завершённые файлы (`≥100%`) помечаются бейджем **`Готово к просмотру`** с приоритетными кнопками `Смотреть` и `На ТВ`; пустое состояние содержит кнопку `Перейти к фильмам`.
- **Версия (`1.6.11 → 1.6.12`):** синхронно повышена на `+0.01`.

## [1.6.11] - 2026-12-28
- **Полноценный изолированный «Лайт-режим» (`src/components/lite/*`, `src/styles/lite-mode.css`, `src/App.tsx`, `src/index.css`):**
  - Обычный (экспертный) режим не изменён; при выборе профиля `Лайт` в нижней полосе включается отдельная крупная высококонтрастная оболочка `LiteModeShell` (вход и выход остаются в нижней панели профилей).
  - Крупные читаемые строки с масштабом текста (`Стандарт 100%` / `Крупный 115%` / `Очень крупный 128%`, `asrx.lite.scale.v1`), постеры с fallback-цепочкой (`LitePoster`), рейтинги КП/IMDb, **качество**, **размер**, **сиды простым языком** с цветной точкой скорости.
  - Три крупные подписанные кнопки в строке: **`Смотреть` / `Пауза`** (для сериалов открывает `LiteSeriesModal` с крупными кнопками серий), **`На ТВ`** (открывает `LiteCastModal` с реальным поиском DLNA-телевизоров), **`Скачать`** (ставит в оффлайн-загрузку и отображает прогресс в разделе «Загрузки»).
  - Верхняя полоса `LiteAlertBar`: заметная кнопка-переключатель **VPN** (`Включён` / `Выключен` / `Подключение…`) и простые оповещения на человеческом языке (не запущен сервис просмотра, выключен VPN, активная загрузка, трансляция на ТВ, важные ошибки).
  - Крупный раздел **«Музыка»** (`LiteMusicView`) с простым нижним аудиоплеером и упрощённый раздел **«Настройки»** (`LiteSettingsPanel`: размер текста, VPN, встроенный/внешний плеер и переход в полные настройки с кнопкой `← Назад в простой режим`).
  - Добавлено логирование переключения режимов и действий Лайт-режима в «Реальный монитор» (`logUiAction`).
  - Удалены временные прототипные файлы (`public/lite_mode_concept.html` и тестовые рендеры).
- **Версия (`1.6.10 → 1.6.11`):** синхронно повышена на `+0.01`.

## [1.6.10] - 2026-12-28
- **Логирование сайдкаров, проверка старта и защита macOS `TUN` (`sidecar_logs.rs`, `process_mgr.rs`, `backend/mod.rs`):**
  - Добавлен модуль `sidecar_logs.rs`: запись `stderr` сайдкаров (`matrix`, `rqbit`, `aria2c`, `asrx_p2p`) в `UserData/Logs/`, проверка быстрого падения через `try_wait()` (220 мс) с возвратом хвоста лога, завершение дерева дочерних процессов на Unix (`pkill -TERM -P` + `kill -TERM`).
  - Добавлена проверка `ensure_macos_tun_allowed`: режим `TUN` на macOS без прав root отклоняется с понятной ошибкой и рекомендацией использовать `SystemProxy`.
- **Укрепление системного прокси, автозапуска и подписей на macOS (`os_utils.rs`, `commands_extra.rs`, `commands_modules_ext.rs`, `vpn_failover.rs`):**
  - В `set_macos_system_proxy` добавлен SOCKS-only режим (для Tor `10809` / `socks=` отключаются HTTP/HTTPS-прокси, включается только SOCKS), проверка кодов возврата `networksetup` с возвратом ошибки при отказе на всех интерфейсах и выставлением `SYSTEM_PROXY_OWNED = true` только при реальном успехе.
  - Реализована реальная проверка `is_system_proxy_active()` на macOS через `networksetup -get*proxy`.
  - Реализован автозапуск на macOS через `~/Library/LaunchAgents/io.asrx.app.plist` (`off` / `normal` / `minimized`).
  - Добавлен `system_proxy_label()` — вместо жёсткого «Win Прокси» на macOS/Linux отображается «Системный прокси».
- **Скриншот `F9` и очистка кэша на macOS (`screenshot.rs`, `commands_system_ops.rs`):**
  - Реализован захват окна по `F9` на macOS через `/usr/sbin/screencapture -x -R` в логических точках с проверкой на чёрный/пустой кадр и подсказкой о разрешении «Запись экрана».
  - В `clear_browser_cache` добавлена очистка кэша WKWebView (`~/Library/Caches/io.asrx.app`) без удаления cookies и паролей.
- **Упаковка macOS-сайдкаров (`.github/scripts/bundle_macos_aria2.py`, `.github/scripts/bundle_sidecars_macos.py`):**
  - Добавлено разрешение `@rpath/` в `bundle_macos_aria2.py`; из `bundle_sidecars_macos.py` убран небезопасный fallback, копировавший динамический Homebrew `ffmpeg` без dylib.
- **Версия (`1.6.9 → 1.6.10`):** синхронно повышена на `+0.01`.

## [1.6.9] - 2026-12-28
- **Буфер обмена на macOS (`commands_system_ops.rs`, `activityFormat.ts`, `BottomStatusBar.tsx`, `ActivityTracePopover.tsx`, `DiagnosticsPanel.tsx`):**
  - Добавлена нативная Rust-команда `write_clipboard_text` (через `tauri-plugin-clipboard-manager`) и единый хелпер `copyTextToClipboard` с откатом на `navigator.clipboard` и `execCommand`. Устранена проблема WKWebView со сбросом user gesture после async IPC; ошибки теперь честно показываются в тосте и «Реальном мониторе».
- **Встроенный MPV, LibreGet и системный плеер (`mpv_ipc.rs`, `sidecars.rs`, `player_tracker.rs`, `commands_libreget.rs`, `LibreGetView.tsx`, `argusCatalog.ts`):**
  - Перехват `stderr` у `mpv` в `UserData/Logs/mpv-stderr.log` и проверка `child.try_wait()` сразу после запуска — при мгновенном падении (`dyld` / `@rpath` / `codesign`) реальная причина попадает в «Реальный монитор», а запуск автоматически откатывается на системный плеер.
  - Убран Windows-дефолт `C:\Program Files\mpv\mpv.exe` (и старые пути `C:\...` игнорируются на macOS/Linux).
  - Добавлена поддержка macOS `.app`-бандлов (`open -a`) и учёт настройки `use_embedded_player` в основном плеере и `LibreGet`.
- **Выбор внешнего плеера (`MatrixPlayersPanel.tsx`, `commands_system_ops.rs`):**
  - В «Настройки → Движок MatriX → Видеоплееры» добавлены поле пути `custom_exe_path`, кнопки выбора `.app`/файла (`pick_external_player`), сброса и автоматический список найденных плееров (`detect_external_players`: IINA, VLC, QuickTime Player, mpv, PotPlayer, MPC-HC).
- **Загрузки `rqbit` / `aria2c` (`App.tsx`, `commands_rest.rs`):**
  - `act_download` теперь корректно маршрутизирует `aria2` / `aria2c` и откат для `hybrid` на `aria2AddUri` с автозапуском и подробными логами. `aria2_add_uri` ждёт готовности RPC до 6 с и логирует ошибки запуска. `refreshAria2` учитывает оба имени `'aria2'` и `'aria2c'`.
- **macOS сборка: Tor `libevent*.dylib`, иконка и smoke-тесты (`.github/scripts/bundle_sidecars_macos.py`, `.github/workflows/build-tauri.yml`):**
  - В `bundle_tor()` добавлено копирование всех `*.dylib` из `tor-expert-bundle` (включая `libevent-2.1.7.dylib`) рядом с `tor`.
  - В macOS CI добавлена пересборка `src-tauri/icons/icon.icns` через `iconutil` (16..1024@2x со squircle-отступами), обновлён ключ кэша сайдкаров (`v5`) и добавлены проверки `mpv --version`, `aria2c --version`, `tor --version`, `rqbit --help`, `ffmpeg -version` и `otool -L`.
- **Версия (`1.6.8 → 1.6.9`):** синхронно повышена на `+0.01`.

## [1.6.8] - 2026-12-27
- **Явный тумблер отключения заставки (`IconStudioSection.tsx`, `settingsSearchIndex.ts`):**
  - В «Настройки → Анимации» в строку **«Заставка запуска (Splash)»** добавлен явный переключатель **`Вкл / Выкл`** (рядом со статусом), а выбор эффекта сборки (**Тетрис / Слёт / Вихрь / Случайный**) вынесен в отдельную строку **«Режим анимации заставки»**. Поиск по «отключить заставку» сразу находит нужную настройку.
- **Усиление стандарта самодиагностики (`AGENTS.md`, пункт 10):**
  - Зафиксировано обязательное правило без напоминаний: для каждой новой функции (включая UI/запуск/фильтры) сразу закладывать контрольную запись проверки в «Реальный монитор», а при любой неясной проблеме добавлять точечные диагностические замеры («чем проверяем») с компактным бюджетом.
- **Контрольные логи старта и фильтрации в «Реальный монитор» (`window_state.rs`, `commands.rs`, `commands_metadata.rs`, `commands_tv.rs`):**
  - Фиксируются решение показа/пропуска бесрамочного окна `splash` (`mode`, `style`, `reason`), длительность до показа главного окна (`Stage1Ready` / `WatchdogTimeout`), пропуск сырых `infohash:` в `resolve_media_metadata` (с бюджетом) и пакетная сводка `SeedRefresh`.
- **Версия (`1.6.7 → 1.6.8`):** синхронно повышена на `+0.01`.

## [1.6.7] - 2026-12-27
- **Выравнивание настроек и управление заставкой (`argus-layout.css`, `UiControl.tsx`, `IconStudioSection.tsx`, `SettingsView.tsx`):**
  - Исправлен сдвиг столбца статусов на широких строках (`.set-row-wide`, в т.ч. «5 пресетов иконки AsrX»): все статусы выровнены в одну вертикальную колонку, а широкая панель элементов переносится на чистую нижнюю строку.
  - Выровнена единая ширина `--capsule-w` (`220 px`) для выпадающих списков, переключателей, сегмент-кнопок (`14×14 / 18×18 / 24×24`), ползунков и одиночных кнопок (`▶ Показать заставку`), добавлен автосброс скролла при переключении разделов настроек.
  - В «Настройки → Анимации» добавлен явный выбор режима заставки (**Тетрис / Слёт / Вихрь / Случайный / Выкл (мгновенный старт)**) и отдельный выбор стиля её логотипа.
- **Бесрамочная заставка до показа окна и ощущение лёгкости запуска (`window_state.rs`, `lib.rs`, `commands.rs`, `SplashWindowApp.tsx`, `SplashScreen.tsx`, `App.tsx`):**
  - Главное окно `main` больше не показывается преждевременно в `setup()` до отрисовки UI; вместо этого на время быстрой инициализации открывается отдельное прозрачное бесрамочное окно `"splash"` (или пропускается полностью, если выбрано **«Выкл»**), а страховка-таймер гарантирует показ окна при любом сбое.
  - Убрано искусственное ожидание готовности фоновых движков (`1400 ms`) перед открытием окна: интерфейс становится доступен сразу после Stage 1 (дизайн + SQLite-кэш), фоновая загрузка музыкальных чартов отложена на `1.2 с`, чтобы не тормозить первый кадр.
- **Ускорение фоновых задач из лога (`commands_metadata.rs`, `commands_tv.rs`):**
  - `resolve_media_metadata` мгновенно пропускает сырые заголовки `infohash:...` и голые хеши без 10-секундных запросов в Wikidata/IMDb/Cinemeta.
  - `refresh_torrent_seeds` пропускает `infohash:...` и ограничивает резервный поиск трекеров таймаутом `5 с`.
- **Версия (`1.6.6 → 1.6.7`):** синхронно повышена на `+0.01`.

## [1.6.6] - 2026-12-27
- **Снижение нагрузки на CPU и GPU в простое (WebView2 + Backend):**
  - **Устранена вечная 60 fps анимация индикатора и логотипа (`activityFormat.ts`, `activityLogger.ts`, `BottomStatusBar.tsx`, `LeftSidebar.tsx`, `App.tsx`):** добавлен `hasActiveRunningTask` (проверяет только текущую сессию, отсеивает уже завершённые по `trace_id`/`update_key` и протухшие > 60 с `running`-записи); `traceAsyncAction` теперь использует `updateKey: traceId`, чтобы статус `running` заменялся на `ok`/`error` на месте; убрано постоянное 60 fps залипание `AsrxIconCanvas` после клика (ограничено вспышкой 1.8 с) и заменён 60 fps rAF-таймер watchdog на 1 с интервал.
  - **Фикс ложных `[ERROR]` и ререндеров буфера обмена (`commands_system_ops.rs`, `tauriBridge.ts`, `App.tsx`):** пустой или нетекстовый буфер обмена в `read_clipboard_text` теперь возвращает пустую строку вместо ошибки (без записи `[ERROR]` в `activity-ring.jsonl` и `torrserver-ui.log`); добавлена тихая фильтрация в `IPC_QUIET_POLL_CMDS`, блокировка повторных вызовов, интервал увеличен с `4 с` до `12 с` (только при активном окне + моментальная проверка по `focus`).
  - **Дедупликация телеметрии и троттлинг диагностики (`telemetry.rs`, `App.tsx`, `DiagnosticsPanel.tsx`):** `asrx://telemetry` отправляется с сервера только при изменении данных или раз в `30 с`, фронт сохраняет ссылки `telemetry`/`speedHistory` без лишних ререндеров, а опрос `DiagnosticsPanel` увеличен с `2.5 с` до `4 с` с троттлингом записи истории в `localStorage` (`12 с`).
- **Версия (`1.6.5 → 1.6.6`):** синхронно повышена на `+0.01`.

## [1.6.5] - 2026-12-27
- **Полная подготовка сборки macOS Apple Silicon (M1–M4) без ручной докачки и обрывов DLNA:**
  - **Защита DLNA от обрыва через ~10 мин (`macos_power.rs`, `Info.plist`, `diagnostics_watch.rs`, `commands_tv.rs`, `boot.rs`):** включён `NSAppSleepDisabled` (отключение App Nap) и автоматический `caffeinate -i -m -s -w <pid>` пока активны LAN-мост / DLNA / MatriX / rqbit / aria2c / LibreGet (экран может гаснуть, а Wi-Fi и потоки продолжают работать) с трассировкой в «Реальный монитор».
  - **Безопасное хранение данных (`lib.rs`):** на macOS `UserData/` принудительно размещается в `~/Library/Application Support/io.asrx.app/UserData`, а не внутри пакета `AsrX.app/Contents/MacOS/UserData`, чтобы замена приложения при обновлении никогда не стирала базу, настройки и загрузки.
  - **Полный комплект встроенных бинарников в `.dmg` (`build-tauri.yml`, `bundle_sidecars_macos.py`, `tor_config.rs`):** добавлена упаковка `mpv` + `libmpv.2.dylib`, `aria2c` и транзитивных Homebrew `.dylib` в `Contents/Frameworks/` с ad-hoc `codesign`, проброс `GeoIPFile`/`GeoIPv6File` в `torrc` и сборка standalone `gallery-dl` без требования Xcode CLT/Python.
  - **Автообновление macOS из `.dmg` (`updater.rs`, `updater_net.rs`, `updater_apply.rs`, `updater_macos.rs`):** включена поддержка `.dmg`, фильтрация релизов с macOS-ассетом, fallback `AsrX-tauri-macos-arm64.dmg` в `releases.atom` и фоновый скрипт (`hdiutil attach` → замена `.app` через `ditto` → `xattr -cr` → перезапуск).
  - **VPN на macOS (`amnezia_box_builder.rs`, `os_utils.rs`):** убрано несовместимое с Darwin имя `asrx-tun0` (используется автоподбор `utun`), а в `networksetup` прописаны исключения локальных подсетей (`localhost`, `127.0.0.1`, `192.168.0.0/16`, `10.0.0.0/8`, `*.local`), чтобы системный прокси не мешал DLNA.
  - **Инструкция установки (`docs/Прочитай меня — Запуск на macOS.txt`):** обновлена под v1.6.5 и автоматически вкладывается внутрь `AsrX-tauri-macos-arm64.dmg` и артефакта сборки (`AsrX-macOS-Install.txt`).
- **Версия (`1.6.4 → 1.6.5`):** синхронно повышена на `+0.01`.

## [1.6.4] - 2026-12-26
- **Фикс сборки Rust CI (`db_music_playlists.rs`, `db_music_taste.rs`):**
  - Заменена ошибочная ссылка `DbHandle` на `AppDb`, устранены все 11 ошибок компиляции (`E0432`, `E0599`, `E0277`) в `db_music_playlists.rs`, `db_music_taste.rs`, `commands_music.rs` и `commands_music_ext.rs`.
  - В `make_music_playlist_id` срез префикса переведён на безопасный по символам UTF-8 (`.chars().take(28)`), чтобы длинные кириллические названия плейлистов не вызывали панику.
- **Версия (`1.6.3 → 1.6.4`):** синхронно повышена на `+0.01`.

## [1.6.3] - 2026-12-26
- **Независимая высота строк и масштаб ширины таблиц в каждом разделе (`RowSizeSliders.tsx`, `tableV2.ts`, `tablePresets.ts`, `TableV2Modal.tsx`, `TableContextMenu.tsx`, `UnifiedTableV2.tsx`, `HumView.tsx`, `LibreGetView.tsx`, `App.tsx`):**
  - Добавлены два произвольных ползунка с отдельным сохранением для каждой вкладки/раздела (не глобально): **«Высота (толщина) строк»** (`24–84 px`) и **«Масштаб ширины таблицы»** (`60–180%`, шаг `5%`).
  - Постеры и миниатюры автоматически ограничиваются по высоте строки (`16 px+` в `UnifiedTableV2`, `18..56/80 px` в `Hum`/`LibreGet`), чтобы обложки не обрезались при компактном виде.
  - В `UnifiedTableV2` (все 17+ списочных вкладок) настройки вынесены в **«⚙ → Вид»** и в контекстное меню заголовка колонки (**«Высота и масштаб строк…»**), а также сохраняются внутри пользовательских пресетов и копируются при переносе вида на другие вкладки.
  - В `Hum` и `LibreGet` (аудио-поиск, видео-поиск и очередь загрузок) добавлена компактная кнопка **«Строки»** с сохранением значений через `tabStateStore`.
- **Версия (`1.6.2 → 1.6.3`):** синхронно повышена на `+0.01`.

## [1.6.2] - 2026-12-26
- **Разделение глобального поиска и локального фильтра вкладки (`src/App.tsx`):**
  - Вкладки `Поиск` (`search_and_top` / `search` / `top`) используют `searchTabQuery`, а остальные вкладки — независимый `tabFilterQueries[activeTab]`. Возврат с «Поиска» обратно на «Фильмы» больше не скрывает плейлист старым поисковым запросом; запросы из `act_versions`, `onQuickSearch` и буфера magnet пишутся в `searchTabQuery`.
  - Над `UnifiedTableV2` добавлена адаптивная плашка `Локальный фильтр вкладки: «…»` с кнопкой **«Сбросить»**.
- **Умная «Моя волна» в стиле Яндекс-волны (`music_wave.rs`, `music_providers.rs`, `db_music_taste.rs`, `commands_music.rs`, `useMusicDeck.ts`, `App.tsx`):**
  - Добавлено подробное логирование всех 9 музыкальных провайдеров (`Hitmotop`, `Sefon`, `Audius`, `SoundCloud`, `YTM`, `Drivemusic`, `Archive`, `Custom`, `yt-dlp`) в «Реальный монитор».
  - Мультисид-подбор с похожими артистами через Deezer (`fetch_deezer_related_artists`), ротация настроений и ограничение квоты от одного источника (чтобы чарт и Hitmotop не заполоняли список).
  - Локальный профиль вкусов в SQLite (`music_taste_tracks`): учитываются лайки, дизлайки (бан), запуски, дослушивания и пропуски `< 20 с` для режимов `Моё любимое` / `Баланс` / `Новые открытия`.
  - Бесконечное автопополнение очереди волны при `≤ 5` оставшихся треках (с `excludeKeys`, без прерывания воспроизведения).
- **Полное разделение музыкальных и кино-плейлистов (`db_music_playlists.rs`, `commands_music_ext.rs`, `PlaylistPickerPopover.tsx`, `App.tsx`):**
  - Треки и музыкальные вкладки работают **только** с SQLite-таблицами `music_custom_playlists` / `music_custom_playlist_tracks` (без `MatriX` и кнопки Lampa ТВ).
  - В `PlaylistPickerPopover` добавлен режим `mode="music"` с удалением муз. плейлистов и адаптивной шириной; во вкладке «Музыка → Плейлисты» добавлена панель выбора, создания и удаления муз. плейлистов с отображением их треков.
- **Версия (`1.6.1 → 1.6.2`):** синхронно повышена на `+0.01`.

## [1.6.1] - 2026-12-26
- **Надёжное хранение и ускорение тумблеров VPN по вкладкам (`module_vpn.rs`, `music_stream_proxy.rs`, `commands_music.rs`):**
  - Маршруты `module_routes` перенесены в отдельный файл `UserData/module_vpn_routes.json` (с чтением старых значений из `amnezia_settings.json`), чтобы сохранение настроек VPN, переключение профилей и автоперебор больше не сбрасывали тумблеры вкладок в «Авто».
  - `resolve_all_module_routes` теперь читает конфиг и проверяет порты AWG/Tor **один раз** вместо 9×2 (убран стартовый пик `~1.6 с`).
  - Вкладка «Музыка» (`music_fetch_charts`, поиск, `music_stream_proxy`) теперь учитывает свой выбранный режим (`auto` / `vpn` / `direct`).
- **Диагностика и фикс `mpv IPC` на Windows (`mpv_ipc.rs`, `player_tracker.rs`):**
  - Каждый запуск видео-`mpv` получает уникальный pipe (`\\.\pipe\asrx-mpv-<ms>-<seq>`), добавлен ретрай при `ERROR_PIPE_BUSY (231)`.
  - Добавлен `--log-file=UserData/Logs/mpv-last.log` и вывод реальной ошибки ОС / хвоста лога при сбое паузы `toggle_mpv_pause`.
  - Честный лог, если указанный `customPath` не найден на диске и произошёл откат на встроенный `mpv`.
- **Скорость, логи и корректные метки (`rqbit_client.rs`, `commands_metadata.rs`, `useHumPlayer.ts`, `App.tsx`):**
  - В `probe_rqbit` добавлена быстрая асинхронная TCP-проверка `120 мс` — убраны 2-секундные таймауты `rqbit_list_torrents` при выключенном `rqbit`.
  - В `commands_metadata.rs` добавлен дедуп логов рейтингов по `(title, has_rating)` на сессию — повторные заходы на вкладку больше не дублируют одни и те же строки.
  - Фоновый префетч Hum теперь останавливается/не стартует, когда играет LibreGet или «Музыка» (и запуск LibreGet ставит Hum на паузу).
  - Многофайловые фильмы/сборники больше не получают метку серии `С1` (`isMultiEpisode` / `dlnaMultiEp` проверяют `type === 'Сериал'` или паттерны `S01E01` / `1x02` / `серия`).
- **Версия (`1.6.0 → 1.6.1`):** синхронно повышена на `+0.01`.

## [1.6.0] - 2026-12-26
- **Фикс сборки Rust CI (Linux/Windows):**
  - `src-tauri/src/backend/module_vpn.rs`: исправлена ошибка `E0061` (удалён лишний аргумент `userdata_dir` при вызове `emit_app_notification`).
  - `src-tauri/src/commands_system_ops.rs`: удалён неиспользуемый импорт `launch_external_player`.
  - `src-tauri/src/backend/hum_stream.rs`: убран лишний `mut` при чтении `err_pipe`.
- **Версия (`1.5.99 → 1.6.0`):** синхронно повышена по правилу перехода `x.y.99 → x.(y+1).0`.

## [1.5.99] - 2026-12-26
- **Двусторонняя синхронизация ТВ (`Samsung TV` ↔ `Android TV` ↔ ПК `mpv`/`VLC`/`DLNA`):**
  - Добавлен `src-tauri/src/backend/lampa_sync_js.rs`: плагин `lampa-sync.js` теперь запрашивает `GET /api/playback-position?infohash=...&file_index=...` при старте и автоматически перематывает на сохранённое место с другого ТВ/ПК (учитывая настройку «Автопродолжение с места остановки» и уведомление Lampa). Исправлено ложное определение `is_movie=true` при пустом `playlist`.
  - В `lan_bridge_playback.rs` добавлена полная поддержка `GET /api/playback-position` и стандартного эндпоинта TorrServer **`POST /viewed`** (`list` / `add` / `rem`), чтобы **даже без плагина** Samsung TV и Android TV обменивались галочками просмотренных серий с AsrX и между собой.
- **По-серийный учёт и умный разбор имени файла (`db_episodes.rs`, `db_media_pos.rs`):**
  - Добавлены таблицы SQLite `asrx_episode_progress` (отдельный прогресс по каждой серии) и `asrx_tv_clients` (список подключившихся ТВ).
  - Реализован парсер `parse_episode_code`: распознаёт `S02E05`, `2x05`, `05 серия`, `Ep 05`, `E05` с мягким откатом на `index`.
  - Завершение одной серии `≥ 90%` отмечает только эту серию (не весь сериал); колонка «Позиция / Серия» отображает компактный формат `С1Е3 · 12:40 (3/8)` для сериалов и `42:10` для фильмов.
- **Сворачиваемая инструкция и список ТВ в настройках (`LampaSyncGuideCard.tsx`, `DownloadsLampaPanel.tsx`):**
  - Добавлен компактный раскрывающийся блок «Как работает синхронизация ТВ» со сравнением **«Без плагина» vs «С плагином `lampa-sync.js`»**, шагами настройки, кнопками копирования и живым списком подключавшихся устройств (`С плагином` / `Без плагина`, команда `get_lampa_tv_clients`).
- **Версия (`1.5.98 → 1.5.99`):** синхронно повышена на `+0.01`.

## [1.5.98] - 2026-12-26
- **Диагностическое логирование мульти-ТВ синхронизации Lampa (`lan_bridge.rs`, `lan_bridge_playback.rs`):**
  - В «Реальный монитор» (модуль `Smart TV`) теперь пишутся: тип устройства (`Samsung TV` / `Android TV` / `LG webOS` / `Philips TV` / `PC/Браузер`) + IP + фрагмент `User-Agent`, факт загрузки или отказа `/lampa-sync.js`, прямые запросы `LAN stream hit` без плагина (`raw_index`, `saved_ep`, `range`), отказы `403`/`400`/`405` и переходы `было → стало` (серия, секунды, источник, `diag_event`, `diag_raw_ep`, `diag_pl_len`, `is_movie`, `label_in`).
  - Добавлено предупреждение `warn` при сбросе серии из-за `is_movie=true` (`СБРОС серии (is_movie=true!)`). Логика синхронизации не менялась — идёт сбор данных для обсуждения двусторонней синхронизации и по-серийного учёта.
- **Версия (`1.5.97 → 1.5.98`):** синхронно повышена на `+0.01`.

## [1.5.97] - 2026-12-26
- **Независимый переключатель VPN для каждой вкладки (`Авто → VPN → Прямое`, по умолчанию `Авто`):**
  - Добавлены `src-tauri/src/backend/module_vpn.rs`, `src-tauri/src/commands_vpn_routes.rs` и единый компонент `src/components/workspace/ModuleVpnToggle.tsx` с общей синхронизацией состояния и честными подсказками области действия (`scope_note`: для `Фильмы`/`Торренты`/`RQbit` — метаданные/постеры/трекеры, P2P напрямую; для `Лампа` — прокси постеров для ТВ, LAN-поток напрямую; для остальных — все запросы вкладки).
  - Значок VPN размещён во всех 9 вкладках: `Hum`, `LibreGet`, `Музыка`, `Поиск`, `Фильмы`, `Торренты`, `Торренты RQbit`, `Лампа`, `Сообщества` (в `HeaderStatusBar`, `HumView`, `LibreGetView`, `CommunityView` и `DownloadsLampaPanel`). Системный `Win Прокси` не затрагивается.
  - `youtube_route.rs`, `libreget_audio.rs`, `hum_ytm.rs`, `libreget_probe.rs`, `poster_proxy.rs` и `commands_media.rs` теперь учитывают маршрут соответствующей вкладки.
  - Добавлено дедуплицированное уведомление `asrx://module-vpn-alert` с кнопкой быстрого переключения маршрута (`Включить VPN` / `Переключить на прямое` / `Режим «Авто»`), «Открыть VPN ↗» и «Скрыть на 1 ч».
- **Единая кнопка `Play ↔ Пауза` везде (аудио и видео):**
  - В `mpv_ipc.rs` и `player_tracker.rs` добавлены `toggle_mpv_pause`, `toggle_vlc_http_pause` и `toggle_tracked_player_pause` (`toggle_tracked_player_pause_cmd`).
  - `TableCellRenderer.tsx`, `UnifiedTableV2.tsx` и `RightInspector.tsx` теперь динамически меняют иконку и подпись между `Play` / `Пауза` / `Продолжить` для активной строки аудио, `mpv`/`VLC` и `DLNA`.
  - В `App.tsx` нажатие `Play` на уже активной строке ставит/снимает паузу вместо повторного запуска плеера; состояние синхронизируется с опросом трекера и пультом `DlnaRemoteBar`.
- **Версия (`1.5.96 → 1.5.97`):** синхронно повышена на `+0.01`.

## [1.5.96] - 2026-12-26
- **Единый трекинг «Позиция / Серия» (`mpv` IPC, внешний `VLC` HTTP, `rqbit`, `DLNA`, `Lampa`):**
  - Добавлен `src-tauri/src/backend/player_tracker.rs`: встроенный и внешний `mpv` теперь всегда запускаются с `--input-ipc-server` (исправлен баг, из-за которого после паузы висело только `С1` без времени) и `--start=<сек>`; внешний `VLC` автоматически отслеживается через локальный HTTP-интерфейс (`127.0.0.1`, случайный порт и временный пароль) и `--start-time=<сек>`.
  - Подключён трекинг позиции и автопродолжение для локальных раздач `rqbit` (`rq-*`).
  - `mpv_ipc.rs`: исправлено чтение вложенной секции `player` из `player_settings.json` (`render_mode`, `extra_args`/`custom_args`).
  - `App.tsx`: ожидание подключения к плееру увеличено до 60 сек (опрос каждые 3 сек), добавлена принудительная запись позиции на паузу и при закрытии плеера.
- **Автопродолжение с места остановки (настройка по умолчанию включена):**
  - В «Настройки → Плеер и движок» добавлен переключатель **«Автопродолжение с места остановки»** (`auto_resume` в `player_settings.json`, по умолчанию `true`): управляет `mpv --start`, `VLC --start-time` и автоперемоткой `DLNA Seek`.
- **DLNA и Lampa + живое обновление таблицы:**
  - `DlnaRemoteBar.tsx`: убрана блокировка опроса в свёрнутом окне (`!document.hidden`), добавлены передача серии/признака фильма, запись в SQLite при `pause`/`stop`/`seek`, автоперемотка при включённом `autoResume` и троттлинг ошибок в «Реальный монитор».
  - `lan_bridge_playback.rs`: в `lampa-sync.js` добавлена отправка позиции на `pause` и корректное определение фильма vs сериала; добавлен общий live-event `asrx://media-position-updated` для мгновенного обновления колонки «Позиция / Серия» от всех 4 источников (`mpv`, `vlc`, `dlna`, `lampa`) и синхронизация `dbStatesRef`.
- **Фикс `С1` у фильмов и `—` для непросмотренных:**
  - В `SaveMediaPositionInput` добавлен `is_movie`: при проигрывании фильма старая ошибочная метка `С1` сбрасывается и отображается чистое время (`MM:SS` / `H:MM:SS`); при переключении серии сбрасывается старая позиция.
  - Для непросмотренных раздач вместо `00:00` отображается `—` (`matrix.rs`, `tauriBridge.ts`, `tableCellValue.ts`).
- **Наблюдаемость («Реальный монитор»):** добавлены компактные события режима запуска плеера (`mpv_ipc` / `vlc_http` / `external`), подключения/таймаута, паузы, сохранения ключевых позиций, DLNA-ошибок и приёма синка от Lampa.
- **Версия (`1.5.95 → 1.5.96`):** синхронно повышена на `+0.01`.

## [1.5.95] - 2026-12-26
- **Маршрут YouTube для `Hum` и `LibreGet` (`youtube_route.rs`, `vpn_state.rs`, `VpnTorSettingsPanel.tsx`):**
  - В «Настройки → VPN / Tor» добавлен селект **«Маршрут YouTube (Hum и LibreGet)»**: **`Авто (AWG → напрямую)`** (по умолчанию), **`Сразу напрямую`** и **`Только через VPN`**.
  - В режиме `Авто` при `bot_check` от YouTube текущий узел VPN уходит в 15-минутный cooldown только для `yt-dlp`/InnerTube, поток автоматически запускается напрямую (VPN для остального продолжает работать). Cooldown сбрасывается при смене профиля VPN, перезапуске `amnezia-box` или изменении режима.
  - В `LibreGet` (`libreget_audio.rs`) добавлен полный перебор маршрутов с откатом на `Прямое` при `bot_check` / сбое `AWG`.
- **Умное уведомление (`asrx://youtube-bot-alert`, `App.tsx`):**
  - Дедупликация 1 раз в час на профиль; добавлены кнопки **«Открыть VPN ↗»** и **«Скрыть на 1 ч»** (сохраняется в `localStorage`) + запись в журнал «Настройки → Уведомления».
- **Версия (`1.5.94 → 1.5.95`):** синхронно повышена на `+0.01`.

## [1.5.94] - 2026-12-26
- **yt-dlp / Hum / LibreGet (диагностика и чистые логи):**
  - Добавлен общий хелпер `summarize_ytdlp_error` в `src-tauri/src/backend/hum_stream_cache.rs`: нормализует проверку на бота YouTube, таймауты и вырезает длинные wiki-ссылки.
  - `hum_stream.rs`: включён захват `stderr` (вместо `Stdio::null()`), при `bot_check` мгновенно отменяется лишний второй запуск `extractor_args=None` на том же прокси, в «Реальном мониторе» пишется точная причина (`bot_check` / ошибка / `timeout`).
  - `libreget_audio.rs` + `useLibreGetAudioPlayer.ts`: короткий человекочитаемый текст ошибки и `warn` на стороне плеера (без тройного спама `ERROR` и дампа ссылок wiki).
- **Hum prefetch (`useHumPlayer.ts`):**
  - Фоновая предзагрузка следующего трека выполняется только при `isPlaying === true` — убраны лишние запуски `yt-dlp` на старте приложения и при работе в других вкладках.
- **Метаданные (`metadata_cache.rs`, `commands_metadata.rs`):**
  - Добавлена сессионная дедупликация `should_sync_poster_to_matrix(infohash, poster_url)`, а `sync_poster_to_matrix` вынесен в фоновый `tokio::spawn` — повторные обращения к кэшированным карточкам больше не задерживают UI на ~680 мс.
- **LAN-мост / SSDP (`net_lan.rs`, `lan_bridge.rs`, `dlna_server.rs`, `commands_tv.rs`):**
  - TTL кэша LAN IP увеличен с 5 до 30 с, добавлен неблокирующий `detect_lan_ip_fast()` с фоновым обновлением, прогрев `detect_all_lan_ipv4s` для SSDP вынесен в `spawn_blocking`, в `lan_bridge_start` пишется реальное время `elapsed()`.
- **rqbit (`commands_playlists.rs`):**
  - В `rqbit_add_torrent` измеряется реальное время `elapsed()` вместо захардкоженных `25 ms` (с пометкой автозапуска `rqbit`).
- **Версия (`1.5.93 → 1.5.94`):** синхронно повышена на `+0.01`. (Политика маршрутизации YouTube через VPN/Direct + настройка/уведомление будут согласованы и добавлены следующим шагом.)

## [1.5.93] - 2026-12-26
- **Hum / Моя волна (ускорение в 8–10× и без дублей):**
  - Добавлен `src-tauri/src/backend/hum_stream_cache.rs` (TTL-кэш 10 мин + single-flight `Notify` для `hum_resolve_stream` и `music_resolve_stream_url`).
  - `hum_stream.rs`: запуск **`yt-dlp` первым** на `AWG`/`Direct` (пропуская таймауты `Tor` для YouTube при наличии прямого/AWG маршрута), InnerTube оставлен фолбэком.
  - `music_stream_proxy.rs`: для 30с превью/сломанных ссылок сначала опрашиваются быстрые HTTP-провайдеры (`Hitmotop`/`Sefon`/`Audius`), затем `Hum` / YouTube Music.
  - `useMusicDeck.ts`: синхронная пауза и сброс `<audio>` при смене трека (без утечки `dur` от предыдущего трека).
- **Встроенный браузер (`commands.rs`, `browser_bar.rs`, `App.tsx`):**
  - При откате WebView2 `0x8007139F` на прямой режим без VPN панель браузера честно переключается на **`Прямое (без VPN)`**, пишется `warn` в «Реальный монитор», и отправляется событие `asrx://browser-proxy-fallback` (тост/уведомление в UI); убрано двойное `__` в `route_slug`.
- **Старт / Наблюдаемость (`tauriBridge.ts`, `App.tsx`):**
  - Стартовая синхронизация `listMatrixTorrents(true)` пишет `retry` вместо ложных `ERROR` при ожидании запуска `MatriX`.
  - В `Экран готов` и срезе контекста на нетабличных вкладках (`community`, `libreget`, `hum`, `settings`) больше не выводится пул фильмов `169/169`.
  - В `аудио=` контекста лога приоритет отдан реально играющему плееру (`isPlaying`).
- **Музыка SEO-фильтр (`music_providers.rs`):**
  - Расширен фильтр SEO-спама по **`artist` + `title`** (`хитовый чел`, `домашние хиты`, `ровный фон`, `русские хиты 2026`, `трек для вечеринки`, `русские танцевальные новинки` и др.) — **часовые миксы сохранены** без ограничения длительности.
- **Метаданные, LRCLIB и восстановление плейлистов:**
  - `metadata_match.rs`: `4K` больше не дробится на `4 K`, отсеяны мусорные варианты (`ДБ`, `Movie`, чистые числа), файл уложен до `< 500` строк.
  - `metadata_open_ratings.rs`: при `strict_year` отбрасываются неоднозначные кандидаты без года (`sim < 92`) и несоответствия по году.
  - `hum_lyrics.rs`: таймаут LRCLIB `9 → 4 с`, пропуск `Tor` при наличии других маршрутов и мгновенный выход на `HTTP 404`.
  - `playlist_restore.rs`: проверка SQLite-кэша и `restore_miss.json` (чтение/запись один раз за пакет) до `probe_matrix`/`list_torrents`.
- **Версия (`1.5.92 → 1.5.93`):** синхронно повышена на `+0.01`.

## [1.5.92] - 2026-12-26
- **Фикс CI и очистка workspace:**
  - `src/components/settings/MusicSettingsPanel.tsx`: восстановлен импорт `invokeTauri` для кнопки выбора папки (`libreget_pick_folder`).
  - `src-tauri/src/commands_libreget.rs`: убрана лишняя `;` после `emit_activity` внутри `Ok(task) => { ... }` (`error[E0308]`).
  - Удалён неиспользуемый крейт `crates/rqbit` из корневого `Cargo.toml` и репозитория (`src-tauri` использует внешний сайдкар `rqbit.exe` через `rqbit_client.rs`).
- **Версия (`1.5.91 → 1.5.92`):** синхронно повышена на `+0.01`.

## [1.5.91] - 2026-12-26
- **Фаза 4 аудита — Глубокое ускорение и усиление CI:**
  - **UI-скорость и кэши (`tabStateStore.ts`, `releaseHelpers.ts`, `tableCellValue.ts`, `HeaderStatusBar.tsx`, `App.tsx`):** дебаунс `writeTabState` (`180 → 350 мс`); отложенное сохранение `updatePlaylistMetaCache` (`1500 мс` + flush при закрытии); `O(n)` предвычисление ключей в `sortMediaRows`; точные deps в `HeaderStatusBar` (без пересчёта на каждый 1-с тик телеметрии); стабилизированы deps аудио-эксклюзивности, таймера сидов (`mediaRowsRef`) и `visibleRows` в `App.tsx`.
  - **Постеры, тексты и рейтинги (`poster_proxy.rs`, `posterFallback.ts`, `hum_lyrics.rs`, `metadata_open_ratings.rs`, `lan_bridge_playback.rs`):** негативный кэш постеров (`FAILED_POSTERS` 10 мин + JS `failedPosterUrls`) и вынос `build_poster_clients` за цикл кандидатов; негативный кэш `"Не найдено"` в `hum_lyrics.rs`; cooldown учитывает `"Direct"` и `"Прямое"`; троттлинг записи хитов видео при HTTP Range-запросах (раз в 30 с).
  - **SQLite и логи (`db.rs`, `db_playlist_meta.rs`, `activity_store.rs`):** добавлены 3 индекса (`idx_asrx_history_infohash`, `idx_asrx_history_opened_at`, `idx_asrx_p2p_room_id`); `upsert_playlist_meta_batch` обёрнут в транзакцию `unchecked_transaction()`; `read_log_source_lines` читает только хвост до `256 KiB` через `SeekFrom::End`.
  - **CI (`ci-check.yml`):** добавлены `cargo test --manifest-path crates/core/Cargo.toml` и джоб `rust-windows-check` (`cargo check` на `windows-latest`).
- **Версия (`1.5.90 → 1.5.91`):** синхронно повышена на `+0.01`.

## [1.5.90] - 2026-12-26
- **Фаза 3 аудита — Таблицы, Светлая тема, Адаптивность `≥ 360 px`:**
  - **Светлая тема (`argus.css`, `argus-table.css`, `argus-layout.css`, `TopStatusWidgets.tsx`, `MusicDeckBar.tsx`, `HumPlayerBar.tsx`, `LibreGetPlayerBar.tsx`, `SidebarMiniPlayer.tsx`, `DiagnosticsPanel.tsx`, `App.tsx`):** добавлены CSS-токены `--track-bg`, `--card-subtle-bg`, `--subbar-bg` и контрастные `.is-light` варианты для `.hm-violet`/`.hm-teal`/`.hm-amber`/`.hm-emerald`; `.is-light` теперь берётся из `ARGUS_THEMES[design.theme]?.light`.
  - **`UnifiedTableV2` и `TableCellRenderer`:** `empty-state` использует `viewportW` вместо `100cqw`; исправлен `z-index` (`.vt-resize-handle` ниже `sticky-left` и `vt-gear-th`, добавлена тень разделителя у `⚙`); `visibleCols` фильтруется по `findColumnSpec` (защита `<colgroup>`); мемоизированы `orderedRows`, `allChecked`, `handleCellRowAction`, `TableCellRenderer` и `PosterThumb`; добавлен `aria-label` на кнопку `⚙`.
  - **Адаптивность `≥ 360 px` и модалки:** добавлены `.seg-row.wrap`, `@container (max-width: 600px)` для `.set-row`, `min(..., calc(100vw - 16px))` для `.z7-config-pop` и `.right-panel.overlay`, `auto-fit` сетки в `TableV2Modal`, гибкий слайдер в `HeaderConfigModal`, горизонтальный скролл в `HumView`/`LibreGetView` и авто-скрытие правых панелей на `< 960 px` в `HumView`, `LibreGetView`, `CommunityView`.
  - **Чистка UI:** удалена кнопка-заглушка микрофона в `CommunityView.tsx`; актуализированы названия разделов в `AboutUpdatesPanel.tsx`.
- **Версия (`1.5.89 → 1.5.90`):** синхронно повышена на `+0.01`.

## [1.5.89] - 2026-12-26
- **Фаза 2 аудита — усиление безопасности:**
  - **Санитизация логов (`activity_store.rs`, `activityLogger.ts`, `uiTraceContext.ts`, `tauriBridge.ts`):** исправлен обрыв после 1-го VPN-URI, добавлено маскирование JSON-значений в кавычках, `Bearer <token>`, полных строк `Cookie:`/`Set-Cookie:`, расширен список ключей (`token`, `secret`, `pass`, `pwd`, `session`, `x-api-key`, `sid`), добавлена санитизация значений аргументов IPC и сообщений об ошибках.
  - **Встроенный браузер (`browser_bar.rs`, `browser_vault.rs`):** закрытый Shadow DOM, случайный per-launch токен `t=` на все `asrx-cmd://`, домен логинов берётся из реального `win.url()`, лимит попыток на `vault-unlock` (5 попыток → пауза 60 с), безопасное экранирование JS-строк, constant-time сравнение MAC.
  - **Локальные мосты и постер-прокси (`lan_security.rs`, `lan_bridge.rs`, `lan_bridge_http.rs`, `poster_proxy.rs`, `libreget_bridge.rs`):** запрет path traversal (`/stream/../`), защита от SSRF в `poster_proxy` и `ffmpeg`-remux (+ семафор на 2 потока), проверка `Origin` на мутациях `POST /torrents` (`:8091`) и `POST /api/cookies` (`:18765`), проверка `Content-Length` до чтения тела постера и уникальные `.tmp`-файлы.
  - **`asrx-p2p` (`worker_security.rs`, `daemon/http.rs`):** отклонение пустой `admin_signature` в `RoomPinPacket`, отказ от ротации ключей с нулевым `invite_secret`, таймаут 10 с на чтение HTTP-запроса.
  - **Файлы, БД, обновления и CI (`commands_system.rs`, `commands_system_ops.rs`, `storage_mgr.rs`, `WebDavSyncPanel.tsx`, `updater_apply.rs`, `build-tauri.yml`):** `canonicalize` + проверка границ в `reveal_downloads_folder` и `verify_rqbit_files`; консистентный живой бэкап SQLite через `VACUUM INTO`; пароль WebDAV больше не сохраняется в `localStorage`; при наличии `checksums_url` требуется валидный SHA-256; workflow-level `permissions: contents: read` в `build-tauri.yml`.
- **Версия (`1.5.88 → 1.5.89`):** синхронно повышена на `+0.01`.

## [1.5.88] - 2026-12-26
- **Фаза 1 аудита — быстрые критичные фиксы и сломанные контракты:**
  - **`App.tsx`:** добавлен `top24AttemptedRef` (устранён бесконечный цикл `fetchTop24` при пустом ответе/ошибке); добавлен `mpvPollTimerRef` (устранена утечка накладывающихся 6-с таймеров `mpvGetStatus` и перезапись позиции прошлого видео); `dlnaRemoteEnabled` добавлен в deps `handleCastUrlToTv`; `rows_total` теперь берётся из пула активной вкладки; `top24` фиксируется в `finally`.
  - **Сломанные IPC и индексы SQLite:** `StorageBackupPanel.tsx` шлёт `{ design }` / `{ layout }` вместо `{ config }`; `MusicSettingsPanel.tsx` вызывает `libregetBridge.installTool('ytdlp')`; `sqliteMediaRows.ts` строит обратные карты `hash → (playlistId, addedAt)` из `plState.links` / `link_dates`; `commands_tv.rs` (`refresh_torrent_seeds`) читает ключи `"seeds"` / `"peers"` / `"leechers"` и больше не отравляет кэш через `results.first()`.
  - **Наблюдаемость (`v1.5.86–v1.5.87`):** `UI_BOOT_EXPECTED = ['sqliteCache', 'top24']` (без 12-с ожидания ленивой вкладки `Музыка`); `rafTick` запускается только при `!perfObs`; кнопка «Текущая сессия» в `DiagnosticsPanel.tsx` считает `sessionEvents.length`; `diagnostics_watch.rs` плавно сдвигает базу RAM после алерта; `activity_store.rs` стартует `JSONL_APPEND_COUNT` с `1`; `activity.rs` делает `flush_activity_writer()` перед очисткой буфера; `activity_writer.rs` не блокирует вызывающий поток на 600 мс и пишет синхронно при отказе треда.
  - **Аудио, VPN-сторож, Tor, метаданные и LibreGet:** добавлены `asrx:audio-exclusive` в `useHumPlayer` (`startRadioFromTrack`, `togglePlay`) и `useMusicDeck` (`nextTrack`, `prevTrack`, `togglePlay`); `run_watchdog_tick` вынесен из цикла телеметрии + `MissedTickBehavior::Skip` + `Drop`-гвард на `FAILOVER_IN_PROGRESS` + лог автоостановки `rqbit`; `tor_config.rs` задаёт `current_dir` для `tor --verify-config`; `metadata_cache.rs` + `metadata_ratings.rs` добавлен `InflightNotifyGuard` (`Drop`); `.kill_on_drop(true)` на `yt-dlp`/`gallery-dl`; `libreget_retry_task` удаляет старую задачу только после успешного запуска новой.
- **Версия (`1.5.87 → 1.5.88`):** синхронно повышена на `+0.01`.

## [1.5.87] - 2026-12-26
- **Доработка диагностики Observability v2:**
  - **Полный срез экрана (`src/App.tsx`):** `setUiContextProvider` теперь передаёт `selected` (выбранный фильм/трек), `audio` (`hum` / `lg` / `wave`: play/pause и позиция в сек.) и `net` (`AWG`, `Tor`, `MatriX`).
  - **UI Boot Waterfall (`src/utils/uiTraceContext.ts`, `src/utils/activityLogger.ts`, `src/App.tsx`):** собираются тайминги `hydrate`, `sqliteCache`, `top24`, `charts` и пишется одна строка `Сводка старта (UI Waterfall)` (или по таймауту 12 с).
  - **Фоновый сторож аномалий CPU/RAM (`src-tauri/src/backend/diagnostics_watch.rs`):** раз в ~60 с проверяет целевое дерево процессов `AsrX`; при скачке RAM `≥ 350 MB` от базы, `RAM ≥ 1800 MB` или `UI CPU ≥ 20%` пишет `[WARN] Аномалия ресурсов` (кулдаун 5 мин, без спама).
  - **Rust-паспорт в кнопках «Копировать сессию» (`commands_activity.rs`, `lib.rs`, `tauriBridge.ts`, `activityFormat.ts`, `BottomStatusBar.tsx`, `ActivityTracePopover.tsx`, `DiagnosticsPanel.tsx`):** добавлена команда `get_session_passport`; все 3 кнопки «Копировать сессию» автоматически подтягивают живой Rust-паспорт (ОС/CPU/RAM, `SQLite WAL`, сайдкары `X/11` с PID и размером) с таймаутом 450 мс.
- **Версия (`1.5.86 → 1.5.87`):** синхронно повышена на `+0.01`.

## [1.5.86] - 2026-12-26
- **Максимальная наблюдаемость и диагностика (Observability v2):**
  - **Фоновая очередь записи логов** (`src-tauri/src/backend/activity_writer.rs`): `torrserver-ui.log` и `activity-ring.jsonl` пишутся в выделенном потоке `asrx-log-writer` (мгновенный `flush` на `ERROR`, в трее и при выходе), не блокируя UI; лимит `sanitize_log_text`/`sanitizeClientLogText` поднят до `2400` символов.
  - **Boot Waterfall** (`src-tauri/src/lib.rs`, `src-tauri/src/backend/boot.rs`, `src/main.tsx`): замеряется инициализация `setup`, `probe`, `sidecars`, `amnezia_box`, `lan_bridge`, `libreget_bridge`, гидратация `ui_state.json`, и пишется итоговая строка `Сводка старта (Boot Waterfall)`.
  - **Сторож падений сайдкаров и Паспорт сессии** (`src-tauri/src/backend/diagnostics_watch.rs`, `process_mgr.rs`, `commands_activity.rs`, `src/utils/activityFormat.ts`): неожиданный выход управляемого сайдкара фиксируется с `exit_code`, аптаймом и хвостом `tor.log`/`amnezia-box.log`; сверху `AsrX_full_log_*.txt` и **«Копировать сессию»** добавлен `ПАСПОРТ СЕССИИ` (среда, сайдкары `X/11`, счётчики `ERRORS/WARNS/SlowIPC/LongTasks/MediaErr`, Топ-5 медленных операций).
  - **Перехват `invokeTauri` + `LongTask` + корреляция кликов** (`src/utils/uiTraceContext.ts`, `src/utils/activityLogger.ts`, `src/api/tauriBridge.ts`, `src/App.tsx`): ошибки IPC всегда логируются с аргументами (без секретов) и срезом экрана; медленные IPC `≥ 400 ms` — как `[WARN] Медленный IPC`; подвисания UI `≥ 180 ms` (`LongTask` / `rAF`) — как `[WARN] Подвисание UI`; клик запоминается на 2.5 с для связки «действие → последствия»; логируется `Экран готов` при смене вкладок.
  - **Монитор (`DiagnosticsPanel.tsx`):** добавлены фильтр **«Медленные»** и переключатель **«Глубокий лог»** (все нефоновые IPC на текущую сессию).
- **Версия (`1.5.85 → 1.5.86`):** синхронно повышена на `+0.01`.

## [1.5.85] - 2026-12-26
- **Фикс сборки Rust (`v1.5.83 → v1.5.85`) после разбиения модулей на ≤ 500 строк:**
  - `src-tauri/src/backend/search.rs` и `search_parse.rs`: поля `JacRedEndpoint` (`url`, `api_key`, `host_label`) сделаны `pub(crate)`, добавлен импорт `Instant`, удалены неиспользуемые импорты (`JoinSet`, `percent_encode_basic`, `HashMap`, `extract_host_label`).
  - `src-tauri/src/backend/updater.rs`: добавлен импорт `std::path::Path`, удалён неиспользуемый `Instant`.
  - `src-tauri/src/commands_system.rs`: добавлен импорт `serde_json::Value`.
  - `src-tauri/src/backend/db_playlists.rs` и `db_playlists_io.rs`: очищены неиспользуемые импорты (`Path`, `Local`, `PLAYLIST_MINE_ID`, `PLAYLIST_SHARED_ID`, `slugify_playlist_id`).
- **Версия (`1.5.84 → 1.5.85`):** синхронно повышена на `+0.01`.

## [1.5.84] - 2026-12-26
- **Снижение CPU у `AsrX.exe` в Диагностике (`src-tauri/src/backend/diagnostics_procs.rs`):** убран тяжёлый опрос CPU/RAM по **всем** процессам Windows (`ProcessesToUpdate::All`). Теперь 1-й проход берёт только PID/PPID-граф (`ProcessRefreshKind::nothing()`), а 2-й запрашивает CPU/RAM **только** для `AsrX.exe`, дочерних `msedgewebview2.exe` и наших сайдкаров.
- **Удалена устаревшая ветка Slint:** удалены `crates/ui`, `crates/app`, `crates/infra`, `crates/platform` и 4 старых воркфлоу (`build-windows.yml`, `build-macos.yml`, `build-android.yml`, `release.yml`), обновлены `members` в корневом `Cargo.toml`. Активные **`crates/core`**, **`crates/rqbit`** и **`crates/asrx-p2p`** полностью сохранены.
- **Очистка зависимостей и диска (`package.json`, `updater_apply.rs`, `commands_system_ops.rs`, `StorageBackupPanel.tsx`):**
  - Удалён неиспользуемый `autoprefixer` из `package.json` (`thiserror` оставлен — используется `crates/core`).
  - `cleanup_after_update()` автоматически удаляет старые пакеты в `UserData/Updates/`, оставляя не более одного последнего.
  - В «Настройки → Хранилище» добавлена кнопка **«Очистить кэш браузера»** (`clear_browser_cache`): удаляет временные папки `WebView2Browser_*`, не затрагивая `UserData/cookies/` и `UserData/browser_vault.enc`, и пишет освобождённый объём в «Реальный монитор».
- **Версия (`1.5.83 → 1.5.84`):** синхронно повышена на `+0.01`.

## [1.5.83] - 2026-12-26
- **Все `.rs`-файлы приведены к лимиту ≤ 500 строк (`AGENTS.md`, правило 1):**
  - `db_playlists.rs` (853) → `db_playlists.rs` (500) + `db_playlists_io.rs` (368);
  - `updater.rs` (843) → `updater.rs` (424) + `updater_apply.rs` (429) (re-export `pub use` сохраняет все вызовы);
  - `search.rs` (843) → `search.rs` (434) + `search_parse.rs` (422);
  - `commands_system.rs` (643) → `commands_system.rs` (352) + `commands_system_ops.rs` (301) (пути в `generate_handler!` в `lib.rs` обновлены);
  - `lib.rs` сокращён до **493 строк**.
- **Тема `ErrorBoundary.tsx`:** жёсткие цвета переведены на CSS-переменные с безопасным fallback (`var(--bg-base, #090a0d)` и др.).
- **Версия (`1.5.82 → 1.5.83`):** синхронно повышена на `+0.01`.

## [1.5.82] - 2026-12-26
- **Экономия ресурсов в фоне (`App.tsx`, `DlnaRemoteBar.tsx`, `webdav_worker.rs`):**
  - Добавлена проверка `document.hidden` в периодический опрос сидов (`seeds_refresh_minutes`) и 3-секундный опрос DLNA-ТВ.
  - В `webdav_worker.rs` добавлен **mtime-кэш в памяти** для `webdav_prefs.json` и `settings.json` — в простое файлы больше не парсятся каждые 12–30 с.
- **Надёжность (`vpn_failover.rs`, `webdav_sync.rs`):**
  - `save_running_engines_snapshot` вызывается сразу при автопереключении / запуске профиля VPN в `vpn_failover.rs`.
  - Убран единственный боевой `.unwrap()` на `Method::from_bytes(b"MKCOL")` (заменён на `.map_err(...)`).
- **Светлая тема бегунков плееров (`HumPlayerBar.tsx`, `LibreGetPlayerBar.tsx`, `MusicDeckBar.tsx`, `SidebarMiniPlayer.tsx`):** жёсткий цвет `#e0f2fe` заменён на `var(--bg-elevated)`.
- **Версия (`1.5.81 → 1.5.82`):** синхронно повышена на `+0.01`.

## [1.5.81] - 2026-12-26
- **Гидратация `UserData/ui_state.json` до первого рендера (`src/main.tsx`):** при копировании папки программы на новый ПК последняя вкладка, фильтры, трек и `meta_checked_at` восстанавливаются уже с **первого** запуска (с таймаутом безопасности `600 мс`).
- **Мгновенный снимок движков после автостарта (`src-tauri/src/backend/boot.rs`):** `save_running_engines_snapshot` вызывается сразу после автозапуска сайдкаров и мостов (снимок выживает даже при аварийном завершении).
- **Tor `obfs4` с кириллическими путями на Windows (`src-tauri/src/backend/tor_config.rs`):** если путь до `lyrebird.exe` не-ASCII и без 8.3 short path, бинарник автоматически копируется в ASCII-совместимый `tor_dir`.
- **Cooldown 2 мин для `imdb_sg` / `cinemeta` на прямом канале (`src-tauri/src/backend/metadata_open_ratings.rs`):** исключает повторные зависания по 6–18 с при выключенном AWG; `kp_xml` (КиноПоиск) работает без ограничений.
- **`src-tauri/src/lib.rs`:** приведён к лимиту ≤ 500 строк (`501`).
- **Версия (`1.5.80 → 1.5.81`):** синхронно повышена на `+0.01`.

## [1.5.80] - 2026-12-26
- **Фикс вылета встроенного браузера `HRESULT(0x8007139F)` (`src-tauri/src/commands.rs`):**
  - Добавлен общий хелпер `build_browser_window_safe`: каждый маршрут получает собственный профиль (`WebView2Browser_direct`, `WebView2Browser_awg_10808`, `WebView2Browser_tor_10809`), чтобы WebView2 не падал из-за смены `proxy_url` на одной папке профиля.
  - При `ERROR_INVALID_STATE` (`0x8007139F`) добавлен автоматический откат без `data_directory` (и, при необходимости, на прямой режим) с записью причины в «Реальный монитор»; статус «Открыт встроенный браузер» логируется только **после** успешного `.build()`.
- **Убран дублирующий нижний мини-плеер (`src/App.tsx`):** `UnifiedMiniAudioBar` скрыт, когда видно левое меню с `SidebarMiniPlayer`, и остаётся только фоллбэком для мобильного режима / скрытого левого меню.
- **Версия (`1.5.79 → 1.5.80`):** синхронно повышена на `+0.01`.

## [1.5.79] - 2026-12-26
- **Портативное сохранение всего UI-состояния в `UserData/ui_state.json` (`commands_playback.rs`, `portableUiState.ts`, `tabStateStore.ts`, `audioSessionStore.ts`, `metaCheckedStore.ts`):**
  - Все вкладки, последняя активная вкладка, активный плеер, аудиосессии (очередь, трек, секунда, `playing`/`paused`) и `meta_checked_at` теперь автоматически зеркалируются в **`UserData/ui_state.json`** (debounce 400 мс + сброс на `beforeunload`/`pagehide`) — при копировании папки на другой ПК всё переносится вместе с программой.
- **Мгновенный сброс таймеров `tabStateStore` (180 мс):** добавлен `flushAllTabStates()` на `beforeunload`/`pagehide`, чтобы не потерялся последний клик прямо перед закрытием.
- **Живое сохранение размера и положения окна (`window_state.rs`, `lib.rs`):** `schedule_save_window_state` пишет `window_state.json` с debounce **500 мс** на событиях `Resized` / `Moved` (не теряется даже при аварийном завершении).
- **Версия (`1.5.78 → 1.5.79`):** синхронно повышена на `+0.01`.

## [1.5.78] - 2026-12-26
- **Фикс запуска Tor (`src-tauri/src/backend/tor_config.rs`):** заменено `DataDirectory "<windows-path>"` на относительное **`DataDirectory .`**, а в `format_torrc_path` все `\` приводятся к `/` (убирает ошибку `Reading config failed` из-за escape-последовательностей Windows-путей в `torrc`).
- **Снимок движков для мостов (`commands_tv.rs`, `commands_libreget.rs`):** `save_running_engines_snapshot` вызывается также при запуске/остановке `lan_bridge` и `libreget_bridge`.
- **Пустая таблица «Торренты» и инспектор (`UnifiedTableV2.tsx`, `App.tsx`):** убрана урезанная серая полоса `140 px` (empty-state теперь заполняет высоту таблицы с прозрачным фоном), а при `0` записях в «Торрентах» правый инспектор больше не показывает чужой фильм из «Фильмов».
- **Стабильная сортировка по дате в «Фильмах» (`src/utils/sqliteMediaRows.ts`):** для записей без даты привязки ставится `0` вместо `nowSec - rows.length` — порядок больше не прыгает при подгрузке `MatriX`.
- **Дедуп и фильтр музыкальных сборников (`App.tsx`, `commands_metadata.rs`):** стартовый `fetchTop24('24h')` защищён `top24InFlightRef` (убирает двойной Top24 и дубль `Клифф Бут`); расширен фильтр не-видео (`va `, `100 hits`, `best of the best`, `classic rock`, `авторадио`, `русский хит`, `music 100`, `new rap`, `сборник`).
- **Восстановление аудиосессии всех плееров (`src/utils/audioSessionStore.ts`, `useHumPlayer.ts`, `useLibreGetAudioPlayer.ts`, `useMusicDeck.ts`, `App.tsx`):** сохраняются `lastAudioOwner`, очередь (до 60), последний трек, точная секунда и статус `playing`/`paused` (сброс на диск раз в 3 с и на `beforeunload`/`pagehide`); при перезапуске активный плеер возвращается на ту же секунду — играл значит играет, был на паузе значит на паузе.
- **Версия (`1.5.77 → 1.5.78`):** синхронно повышена на `+0.01`.

## [1.5.77] - 2026-12-26
- **Удалена Lite-сборка (`.github/workflows/build-tauri.yml`, `src-tauri/src/backend/updater.rs`):** убран `AsrX-tauri-windows-x64-lite.zip`. Теперь в релизах Windows остаются только:
  - полный **`AsrX-tauri-windows-x64-portable.zip`** (все 11 сайдкаров и весь функционал);
  - отдельный голый **`AsrX-tauri-windows-x64.exe`** для быстрой ручной замены.
- **Версия (`1.5.76 → 1.5.77`):** синхронно повышена на `+0.01`.

## [1.5.76] - 2026-12-26
- **Фильмы — локальный кэш оценок без повторного спама при перезапуске (`src/utils/metaCheckedStore.ts`, `App.tsx`, `ReleasesControlBar.tsx`):**
  - Добавлена постоянная метка времени проверки метаданных (`asrx.meta_checked_at.v1`, TTL **7 дней**): уже проверенные фильмы (включая свежие релизы без КП/IMDb) больше **не** перепроверяются в фоне при каждом перезапуске.
  - **При клике (выборе) раздачи:** обновляются сиды, а метаданные (постер / КП / IMDb) дозапрашиваются **только если чего-то не хватает** и только для выбранного фильма.
  - **Кнопка «Обновить недостающие»** обновляет сиды и перепроверяет только строки с пустым постером / КП / IMDb; рядом добавлена компактная опция **`↻ Всё`** для принудительного `force_refresh` всех фильмов.
- **Версия (`1.5.75 → 1.5.76`):** синхронно повышена на `+0.01`.

## [1.5.75] - 2026-12-26
- **LibreGet — локальный аудио-прокси + кэш + защита от двойного клика (`libreget_audio.rs`, `commands_libreget.rs`, `useLibreGetAudioPlayer.ts`):**
  - Аудиопоток LibreGet теперь заводится через единый **`hum_audio_proxy`** с тем же клиентом `AWG` / `Tor` / `Прямое`, что использовал `yt-dlp` (устраняет несовпадение IP для `googlevideo.com` и даёт Range 206).
  - Добавлены TTL-кэш на 10 мин и **single-flight блокировка** по URL (и на фронте через `resolvingUrlRef`, и в Rust): повторный клик «Слушать» больше не сбрасывает успешный запрос и не спавнит второй `yt-dlp`.
  - Таймаут `yt-dlp` поднят `20с → 30с` (`--socket-timeout 10 --retries 1`), добавлено логирование `waiting` / `playing` в «Реальный монитор».
- **Hum — честный прогресс и буферизация (`useHumPlayer.ts`):**
  - Отключён фейковый `+1с` тикер прогресса в `isTauriRuntime()`.
  - Исправлен баг `AbortError`, при котором всё равно выставлялся `setIsPlaying(true)`.
  - Добавлено отслеживание `waiting` / `playing` / `canplay` (объединено с `loadingStream`) и запись этих событий в «Реальный монитор».
- **Дедупликация и чистка названий (`App.tsx`, `metadata_match.rs`, `metadata_translit.rs`):**
  - `top24InFlightRef` защищает от двойного запроса `RuTor Top24` на старте.
  - Поиск рейтингов дедуплицируется по нормализованному названию (`metaNormTitleKey`), чтобы дубли 1080p/4K/WEB-DLRip не слали параллельные запросы.
  - Из названий удаляются `web-dlrip-avc`, `webrip-avc`, `rip-avc`, `p1`, `p2` и префиксы ТВ-каналов (`Nat Geo Wild:`, `Viasat History:`, `Discovery:`, `BBC:` и т. д.).
- **Память состояния всех вкладок и последней открытой вкладки (`src/utils/tabStateStore.ts`, `App.tsx`, `HumView.tsx`, `LibreGetView.tsx`, `CommunityView.tsx`):**
  - После перезапуска открывается **последняя активная вкладка** (`asrx.last_active_tab.v1`) и последний подраздел настроек.
  - При переключении вкладок и перезапуске сохраняются: `Поиск` (режим, запрос, фильтры, до 100 результатов; уход с вкладки больше не сбрасывает `searchQuery`), `Hum` (подвкладка, пресет, фильтр, запрос, `homeData`/`searchData`/`browseData` — ноль лишних перезагрузок), `LibreGet` (режим, категория, провайдер, запрос, до 40 результатов, фильтр очереди, правая панель), `Сообщество` (комната, фильтры, вкладка панели, черновик).
- **Версия (`1.5.74 → 1.5.75`):** синхронно повышена на `+0.01`.

## [1.5.74] - 2026-12-26
- **CI (`.github/workflows/build-tauri.yml`):**
  - На обычный `push` теперь собирается только **Windows x64 portable** (для текущих тестов).
  - В ручном запуске **Run workflow (`workflow_dispatch`)** добавлен выпадающий список **`platforms`** (`windows`, `all`, `android`, `macos`, `linux`) и флаг **`publish_release`** (по умолчанию `false`).
  - Кроссплатформенная разработка сохраняется: `ci-check.yml` по-прежнему гоняет `tsc --noEmit`, `vite build` и `cargo check` на Linux при каждом пуше.
- **Версия (`1.5.73 → 1.5.74`):** синхронно повышена на `+0.01`.

## [1.5.73] - 2026-12-26
- **Фикс сборки CI (`src-tauri/src/backend/vpn_split.rs`):** устранён `error[E0599]` — вместо `cfg.base.route_mode` (`VpnRouteMode`: `Proxy | SystemProxy | Tun`) использовано правильное поле **`cfg.base.routing_scope`** (`VpnRoutingScope`: `BypassRuLan | ProxyListOnly | All`); в `is_ru_domain` добавлены `.by` и `.kz`.
- **Версия (`1.5.72 → 1.5.73`):** синхронно повышена на `+0.01`.

## [1.5.72] - 2026-12-26
- **Настройки — компактная верхушка и ровный нижний статус-бар (`SettingsView.tsx`, `App.tsx`):**
  - Убрана тонкая верхняя инфо-строка (`Настройки → ... · Единый табличный стандарт · Portable · v...`), а **статус-бар 62 px (`.z4-bar`) сохранён** в самом верху центральной колонки; счётчик результатов поиска и мобильная кнопка `Разделы ▾` перенесены в правую часть статус-бара.
  - **`BottomStatusBar`** (через слот `bottomSlot`) перенесён внутрь центральной колонки настроек: теперь правое меню `SettingsRightNav` идёт строго **от самого верха до самого низа**, а нижний статус-бар больше не заходит под него. Элемент `<audio>` для `LibreGet` вынесен из условного рендера в `.center-workspace`, чтобы воспроизведение не прерывалось при переключении в «Настройки».
- **Фикс снимка движков при автообновлении (`src-tauri/src/backend/updater.rs`):** вызов `engine_restore::save_exit_snapshot_once(...)` добавлен **строго ДО** `process_mgr.stop_all(...)`, чтобы автообновление не перезаписывало снимок пустым списком; число и состав сохранённых движков пишутся в «Реальный монитор».
- **Память аккордеона «Питание / ОЗУ» (`LeftSidebar.tsx`):** состояние раскрытия сохраняется в `localStorage` (`asrx.sidebar_power_expanded`) и восстанавливается после перезапуска.
- **Версия (`1.5.71 → 1.5.72`):** синхронно повышена на `+0.01`.

## [1.5.71] - 2026-12-26
- **Мгновенная загрузка «Фильмы (Lampa TV Matrix)» (`src/utils/sqliteMediaRows.ts`, `src/App.tsx`):**
  - Старт разделён на **2 этапа**: мгновенный локальный (только диск/SQLite, **ноль сети**) и фоновый (сетевые запросы вынесены из блокирующего `Promise.all`).
  - Раздел **`Фильмы (Lampa TV Matrix)`** теперь строится **сразу из SQLite `asrx_playlist_meta` + привязок `plState`** (постеры, описания, год, качество, КП/IMDb и плейлисты видны мгновенно без ожидания `MatriX` и музыкальных провайдеров).
  - Добавлен фоновый быстрый повтор **`listMatrixTorrents()`** (`0 → 1 → 2 → 4 → 6 с`) с записью времени первого показа из SQLite и синхронизации `MatriX` в «Реальный монитор».
- **Версия (`1.5.70 → 1.5.71`):** синхронно повышена на `+0.01`.

## [1.5.70] - 2026-12-26
- **Встроенный браузер через VPN без `Win Прокси` (`commands.rs`, `browser_bar.rs`, `vpn_split.rs`):** окна `asrx-browser` и `rutracker-auth` получают `WebviewWindowBuilder::proxy_url` (`http://127.0.0.1:10808` для `AWG` / `socks5://127.0.0.1:10809` для `Tor`) и изолированный портативный профиль `UserData/WebView2Browser`; бейдж маршрута отражает реальный прокси окна.
- **Единые `Split Rules` для Rust-модулей (`vpn_split.rs`, `poster_proxy.rs`, `updater_net.rs`, `hum_ytm.rs`):** списки **`Всегда напрямую`** (`custom_direct_domains`), **`Всегда через VPN`** (`custom_proxy_domains`) и политика `route_mode` из `amnezia_settings.json` теперь управляют порядком маршрутов в постерах, обновлениях и `Hum`.
- **Русская подборка `Hum` при зарубежном VPN (`hum_ytm.rs`):** `hum_home_picks` ставит в начало русские хиты (`русские хиты новинки`), чтобы выход через EU/US VPN не подменял главную подборку.
- **Сворачиваемая памятка VPN (`VpnGuideSection.tsx`, `VpnTorSettingsPanel.tsx`):** внизу «Настройки → VPN / Tor» добавлена строка **«Как работает VPN и на что он влияет»** (по умолчанию свёрнута в 1 строку) со схемой работы и таблицей модулей «Через VPN / Напрямую».
- **Версия (`1.5.69 → 1.5.70`):** синхронно повышена на `+0.01`.

## [1.5.69] - 2026-12-26
- **Фикс сборки CI (`App.tsx`, `navTreeMeta.ts`):**
  - Переименован новый SQLite-кэш ref в `App.tsx`: `playlistMetaCacheRef` → **`sqliteMetaCacheRef`** (устранена коллизия `TS2451` / `PARSE_ERROR` с существующим `playlistMetaCacheRef` на строке 1724).
  - В `navTreeMeta.ts` тип `NAV_ITEM_META` изменён с `Partial<Record<TabId, NavItemTooltipMeta>>` на `Partial<Record<string, NavItemTooltipMeta>>` (устранён конфликт `TS2322` со свойством `constructor` из `TabId`).
- **Версия (`1.5.68 → 1.5.69`):** синхронно повышена на `+0.01`.

## [1.5.68] - 2026-12-26
- **Редизайн «Сообщество (iroh P2P)» в едином 3-колоночном каркасе (`CommunityView.tsx`, `argusCatalog.ts`, `navTreeMeta.ts`):**
  - В левом меню переименовано в **`Сообщество (iroh P2P)`** (обновлена и подсказка при наведении с реальным стеком).
  - Центр: тонкая инфо-строка с модулями (`iroh QUIC`, `gossip`, `E2E`, `SQLite WAL`, `BLAKE3`) → **верхний `62 px` статус-бар** (`Демон P2P`, кликабельный `Узел (копир.)`, `Пиры`, `Комнаты`, шкала `База / Blobs`, кликабельный **`Эко-режим`**) → компактная панель (`Поиск по сообщениям…`, `Файлы`, `Закладки`, `P2P`) → комнаты и лента сообщений.
  - Правая панель (**`P2P | Файлы | Закладки`**) идёт на **всю высоту** от самого верха до низа; внутри вкладки `Сеть` добавлена карточка **`Модули сообщества`** с реальным составом `crates/asrx-p2p`. Нижний статус-бар (`BottomStatusBar`) и весь функционал сохранены.
- **Регламент (`AGENTS.md`):** добавлено правило **13** («Золотой стандарт 3-колоночной компоновки экранов AsrX»).
- **Версия (`1.5.67 → 1.5.68`):** синхронно повышена на `+0.01`.

## [1.5.67] - 2026-12-26
- **Единый верхний статус-бар в «Истории и Избранном» и «Корзине» (`topStatusRegistry.ts`, `TopStatusConfigModal.tsx`):**
  - Разделы `history` и `trash` подключены к верхнему **`62–64 px` статус-бару** с графиками, карточками и настройкой **`⚙`** (`Музыка`, `Торренты`, `Фильмы`, `Поиск`, `История`, `Корзина`).
  - Нижний статус-бар программы (`BottomStatusBar`), правый инспектор и все кнопки/действия обеих вкладок полностью сохранены.
- **Обновлённый мини-аудиоплеер в левом меню (`SidebarMiniPlayer.tsx`, `LeftSidebar.tsx`, `App.tsx`):**
  - Обложка **`30×30`** со свечением, живой мини-эквалайзер (`.ax-eq`), переход к разделу по клику на название/бейдж (`Волна` / `Hum` / `LG`).
  - **Рабочая перемотка** (кликабельный градиентный скраббер `#06b6d4 → #34d399` + таймкоды `m:ss`), **`Mute`**, **кнопка лайка `♥`** (для `Волна` и `Hum`), **`‹` / круглая `Play-Pause` / `›` / `■`** и компактный режим полосы иконок (`52 px`).
- **Версия (`1.5.66 → 1.5.67`):** синхронно повышена на `+0.01`.

## [1.5.66] - 2026-12-26
- **Встроенный браузер — закладки, `Cookies` и пароли (`browser_bar.rs`, `browser_vault.rs`, `smart_prefs.rs`, `commands.rs`):**
  - Закладки переведены с `http://127.0.0.1:8091` на нативный перехват `on_navigation` (`asrx-cmd://`) — теперь работают на **любых `https://`-сайтах** даже при выключенном Lampa LAN-мосте, с явным тостом `✓ / ✗` и записью в «Реальный монитор».
  - Добавлены кнопка **`🍪`** (сохранение `document.cookie` в `UserData/cookies/<domain>.txt` в формате Netscape) и кнопка **`🔑`** (логины/пароли в портативном **`UserData/browser_vault.enc`**, зашифрованном единым **мастер-паролем** через `smart_prefs`, с автозаполнением формы входа).
- **Постоянный SQLite-кэш «Фильмы (Lampa TV Matrix)» (`commands_playback.rs`, `parityBridge.ts`, `App.tsx`):** подключена существующая таблица **`asrx_playlist_meta`** — постеры, описания и оценки КП/IMDb мгновенно подставляются при старте и автоматически сохраняются после обогащения (без повторных запросов).
- **Фикс восстановления движков (`engine_restore.rs`, `lib.rs`, `commands_system.rs`):** при выходе из трея (`"quit"`) снимок теперь сохраняется **СТРОГО ДО `stop_all()`** с защитой `save_exit_snapshot_once` от перезаписи в `RunEvent::Exit`, а также обновляется при каждом ручном старте/стопе сайдкара.
- **Пустое состояние широких таблиц (`UnifiedTableV2.tsx`):** сообщение `Ничего не найдено...` и кнопка `Сбросить фильтры` центрируются по видимому окну (`position: sticky; left: 0`), а не по полной ширине ~1900 px таблицы.
- **Левое меню (`argusCatalog.ts`, `navTreeMeta.ts`, `SidebarNavList.tsx`, `LeftSidebar.tsx`, `argus-layout.css`):**
  - Переименованы пункты: **`Поиск`**, **`Фильмы (Lampa TV Matrix)`**, **`Торренты (RQBit Matrix)`**, **`Музыка (Торренты...)`**.
  - Включено **`Дерево связей`** по умолчанию (переключатель в шапке левого меню, аккуратная обрезка длинных названий `...`).
  - Добавлена карточка-подсказка при наведении на любой пункт с описанием модуля и чипами связей (скрывается на touch-устройствах).
- **Версия (`1.5.65 → 1.5.66`):** синхронно повышена на `+0.01`.

## [1.5.65] - 2026-12-26
- **Редизайн «Настроек» в 3-колоночном каркасе (`SettingsRightNav.tsx`, `SettingsView.tsx`, `argus-layout.css`, `App.tsx`):**
  - **Правое меню на всю высоту** (от самого верха до самого низа, на экранах `< 960 px` выезжает по кнопке **`Разделы ▾`**): в самом верху **`Поиск (Ctrl+F)`** и рядом кнопка **`Капсулы: Вкл/Выкл`**, ниже — все **16 разделов** по 4 группам (`Интерфейс`, `Система и сеть`, `Контент`, `Сервис`) с живыми счётчиками совпадений/уведомлений, внизу — **`Логи / F9`** и **`О прогр.`**.
  - **Центральная колонка:** тонкая верхняя статус-строка (`Настройки → <Раздел>`, `Portable · v1.5.65`, число совпадений) → **живой `62 px` статус-бар** (`.z4-bar` + `GaugeTile`/`MetricTile`: **`Сайдкары`**, **`Сеть`**, **`WebDAV`**, **`Уведомления`**, **`CPU / RAM`**, **`Раздел`**, **`Диагностика ↗`**) → все 16 панелей настроек на полную оставшуюся высоту.
  - Переданы 3 опциональных пропса из `App.tsx` (`appVersion`, `telemetry`, `runningSidecarsCount`); нижний статус-бар программы (`BottomStatusBar`) полностью сохранён.
- **Версия (`1.5.64 → 1.5.65`):** синхронно повышена на `+0.01`.

## [1.5.64] - 2026-12-26
- **Редизайн `LibreGet` в 3-колоночном каркасе с режимами `Аудио` / `Видео` (`useLibreGetAudioPlayer.ts`, `LibreGetPlayerBar.tsx`, `LibreGetRightPanel.tsx`, `LibreGetView.tsx`, `App.tsx`, `LeftSidebar.tsx`):**
  - По умолчанию открывается режим **`Аудио`** (сохраняется в `localStorage`); в режиме **`Видео`** аудиоплеер полностью скрыт (управление при фоновом воспроизведении остаётся в мини-плеере левого сайдбара **`LG`** с кнопками `‹ / Play-Pause / ›`).
  - **Живая очередь аудиоплеера** (`Shuffle / Prev / круглая Play-Pause / Next / Repeat`, громкость, защита от гонок `reqSeqRef`, общая с «Моей волной» и `Hum` позиция **`Снизу / Сверху`** `asrx.music_player_position`, взаимная пауза `asrx:audio-exclusive`, логирование в «Реальный монитор»).
  - **Правая панель на всю высоту** (не перекрывается плеером) с 3 вкладками: **`Форматы`** (`Probe` с превью, плейлистом, прокси, дедупом, `format_id` и субтитрами), **`Очередь`** (`↑/↓/×/Очистить`), **`Cookies`** (экспорт расширения, встроенный браузер, импорт Netscape/header Cookies).
  - Верхний **62 px статус-бар** (`GaugeTile`, `Задачи`, кликабельные `yt / gal / ff`, переключатель **`Мост :18765`**, маршрут `AWG/Tor`), компактная шапка с **`Фильтры ▾`** (источник, движок, все 9 качеств), **`Браузер`**, **`Ещё ▾`** (вкл. выдвижной ящик **`Настройки LibreGet`** со всеми чекбоксами и путём сохранения), вкладки `Результаты / Все / Активные / Готовые / Ошибки`, чипы подборок и **`Фильтр…`**.
  - Починена битая иконка «На ТВ» (`cast` → `tv`).
- **Версия (`1.5.63 → 1.5.64`):** синхронно повышена на `+0.01`.

## [1.5.63] - 2026-12-26
- **Редизайн `Hum` в 3-колоночном каркасе (`HumPlayerBar.tsx`, `HumView.tsx`):**
  - Правая панель **`Сейчас и текст`** (`HumLyricsPanel`) теперь идёт на **всю высоту** окна (от самого верха до самого низа) и больше не перекрывается плеером.
  - Новый **3-зонный `HumPlayerBar`** строго внутри центральной колонки (обложка со свечением, живой мини-эквалайзер, `Shuffle / Prev / круглая Play-Pause / Next / Repeat`, градиентный скраббер `#06b6d4 → #34d399`, пилюля громкости, `Радио`, `♥`, `Текст` и меню `⋯` с пунктами `Позиция: Снизу/Сверху`, `Стоп`, `Движок: WebAudio/mpv`, `ReplayGain`, `Таймер сна`, `Сохранить трек офлайн`).
  - Общая с «Моей волной» настройка позиции плеера **`Снизу / Сверху`** (`asrx.music_player_position` + событие `asrx:music-player-position`, по умолчанию **`Снизу`**).
  - Верхний **62 px статус-бар** (`GaugeTile` `OPUS/битрейт`, `Треков`, `Альбомов`, `Движок`, `Маршрут`, `Таймер` при активности), однострочная шапка, **6 чипов подборок** (`РФ`, `Зарубеж.`, `Рок`, `Электро`, `Lo-Fi`, `В дорогу`), компактная сворачиваемая карусель альбомов (`82 px`) и автоскрытие пустого столбца **`Альбом`**.
- **Версия (`1.5.62 → 1.5.63`):** синхронно повышена на `+0.01`.

## [1.5.62] - 2026-12-26
- **Новый 3-зонный аудиоплеер «Моей волны» (`MusicDeckBar.tsx`, `argus-layout.css`, `MusicSettingsPanel.tsx`, `App.tsx`):** обложка `40×40` с мягким свечением при воспроизведении, живой мини-эквалайзер (3 полоски), `Shuffle / Prev / круглая Play-Pause / Next / Repeat`, широкий градиентный прогресс-бар (`#06b6d4 → #34d399`), пилюля громкости, `♥ / 👎 / ↓ / Волна / ⋯` и настройка позиции **`Снизу`** *(по умолчанию, над нижним статус-баром)* или **`Сверху`** *(над 64 px статус-баром с графиками)*.
- **Компактная шапка «Моей волны» (`UnifiedHeader.tsx`, `MusicWaveFilterBar.tsx`):** в пресете `compact` убрано дублирующее меню `Действия ▾` (объединено с `Ещё ▾`), а фильтры волны (`Жанр / Поджанры / Язык / Настроение / Баланс / Формат`) свёрнуты в единую кнопку **`Фильтры ▾`**.
- **Исправления функционала и выдачи (`commands_music.rs`, `music_providers.rs`, `modulesExtBridge.ts`, `tablePresets.ts`, `TableCellRenderer.tsx`):** подключён фильтр **`Баланс`** (`familiarity`) с авто-пересборкой волны (`debounce 350 мс`), отсеяны длинные SEO-сборники `Hitmotop` (`> 68` символов / «в спортзал», «для пробежки», «фоновая музыка» и т.п.), добавлен явный бейдж **`30с`** у превью `Deezer/iTunes` и скрыты по умолчанию пустые колонки `ReplayGain / BPM / Настроение / Реакция`.
- **Версия (`1.5.61 → 1.5.62`):** синхронно повышена на `+0.01`.

## [1.5.61] - 2026-12-26
- **Верхний статус-бар с графиками (`topStatusRegistry.ts`, `TopStatusWidgets.tsx`, `TopStatusConfigModal.tsx`, `HeaderStatusBar.tsx`, `App.tsx`):**
  - Поднят **выше `UnifiedHeader`** во всех 4 разделах (**`Моя волна`**, **`Загрузки`**, **`Раздачи`**, **`Поиск`**); старая полоса под шапкой удалена.
  - По умолчанию режим **`Карточки (64 px)`** с лёгкими `<svg>`-графиками (**скорость ↓/↑**, **шкала диска**, **кэш RAM**, **прогресс очереди**, **баланс FLAC/MP3**, **средние КП/IMDb**); в настройках доступно переключение на **`Тонкий (26 px)`**.
  - Кнопки **`Шапка`** и **`Таблица`** спрятаны внутрь настройки **`⚙`** (с возможностью вернуть их на полосу галочками).
  - Свои пресеты под каждый раздел, ручное Показать/Скрыть и порядок (**`drag-and-drop` + `↑/↓`**) для всех 32 виджетов, кнопки «Сброс» и «Ко всем»; хранение портативно в `UserData\WebView2`.
  - Убран дубль индикатора свободного места (`81.5 ГБ`) из `DownloadsControlBar.tsx`.
- **Версия (`1.5.60 → 1.5.61`):** синхронно повышена на `+0.01`.

## [1.5.60] - 2026-12-26
- **Фикс `Tor` (`process_mgr.rs`, `tor_config.rs`, `commands_system.rs`):** запуск с `current_dir` и относительным `-f torrc` (без кириллицы в CLI-аргументе), ASCII-резерв `%PUBLIC%\AsrX\tor` / `C:\AsrX_tor` если 8.3-имена отключены на NTFS; `start_sidecar_process` теперь всегда пишет `Err` запуска в «Реальный монитор».
- **Кэш промахов `iTorrents/Torrage` (`playlist_restore.rs`):** недоступные infohash запоминаются на **24 ч** в `UserData/cache/restore_miss.json` (старт больше не ждёт ~14 с на мёртвых хешах).
- **Компактная шапка «Загрузки (Офлайн)» (`DownloadsControlBar.tsx`, `App.tsx`):** по умолчанию `compact` (`Фильтры ▾` со статусами и качеством, `81.5 ГБ`, `+ Magnet / .torrent`, `Очередь ▾`), убран дубль `Сорт.: Прогресс` в обоих режимах.
- **Версия (`1.5.59 → 1.5.60`):** синхронно повышена на `+0.01`.

## [1.5.59] - 2026-12-26
- **Компактная шапка «Раздачи (Lampa ТВ)» (`ReleasesControlBar.tsx`, `App.tsx`):** по умолчанию `compact={headerConfig.preset === 'compact'}` — убраны дубли `Мой ▾`, `+ Добавить ▾`, `Ещё ▾` и `Сорт.: Новые`, срезы (`Все / Избранное / 4K HDR / Сериалы / В кэше / Готовые / Скрыты SQLite`) свёрнуты в единый поповер **`Фильтры ▾`**.
- **Wikidata `429` и обратный транслит (`metadata_translit.rs`, `metadata_ratings.rs`):** фильтр ложной транслитерации длинных иностранных названий (`> 3` слов / без русских маркеров), прямой переход в `RuWikipedia` langlinks при `cooldown_429` для `ChernoeZerkalo` и аналогов.
- **Честный статус `MatriX` и аудио-бар (`BottomStatusBar.tsx`, `App.tsx`):** нижний виджет теперь показывает `MatriX выкл · ...` (жёлтая точка), когда `telemetry.online === false`; стоящий на паузе бар `LibreGet` скрывается, если играет `Hum` или `Волна`.
- **Версия (`1.5.58 → 1.5.59`):** синхронно повышена на `+0.01`.

## [1.5.58] - 2026-12-26
- **Фикс сборки Rust (`lan_bridge.rs:293`):** исправлена ошибка `E0308` (`return Ok(true)` → `return Ok(())` в `handle_conn` для роута `/api/poster-proxy`).
- **Версия (`1.5.57 → 1.5.58`):** синхронно повышена на `+0.01`.

## [1.5.57] - 2026-12-26
- **Единая настраиваемая шапка поиска (`UnifiedHeader.tsx`, `SearchHeaderWidgets.tsx`, `headerRegistry.ts`, `HeaderConfigModal.tsx`, `App.tsx`, `argus-layout.css`):**
  - Объединён отдельный `SearchPresetBar` в единую систему `HeaderConfig` (**20 виджетов** с ручным Показать/Скрыть и выбором ряда/поповера/меню «Ещё»).
  - **По умолчанию — 1 строка (`Компакт`):** `Видео | Музыка | Торренты` слева, поиск в центре, `Найти`, **`Топ · 24ч ▾`** справа, съёмные чипы активных фильтров, единая кнопка `Фильтры ▾`, одна кнопка `↻`, меню `Ещё ▾` (с пунктом `Настроить шапку…`).
  - Доступны все 3 пресета: **`Компакт (1 строка)`**, **`Стандарт (2 строки)`**, **`Расшир. (3 строки)`**; в `standard` убраны дубли (`↻ ×2`, `FLAC/MP3` в `Качестве`, лишний `Сорт.`).
  - Поправлен `overflow: visible` и `@media (max-width: 680px)` на `.z3-row` для поповеров и узких экранов.
- **Версия (`1.5.56 → 1.5.57`):** синхронно повышена на `+0.01`.

## [1.5.56] - 2026-12-26
- **Фикс сборки TS (`HumView.tsx`):** `runSearch` теперь принимает `(nextFilter = filter, overrideQuery?: string)`, устранена ошибка `TS2554` на кнопке «Русская».
- **Каскад постеров (`metadata_ratings.rs`, `metadata_cascade.rs`, `metadata_match.rs`, `metadata_translit.rs`):** поиск постера через Cinemeta / IMDb / `metahub.space` больше не пропускается после попадания в локальный `imdb_tsv`; добавлены разделение смешанных `RU + EN` названий без `/` и обратная транслитерация Latin→RU для релизов вида `ChernoeZerkalo`; кэш `v6` с коротким TTL 6 ч для записей без постера.
- **Локальный прокси-кэш и UI (`poster_proxy.rs`, `lan_bridge.rs`, `posterFallback.ts`, `TableCellRenderer.tsx`, `RightInspector.tsx`, `App.tsx`):** добавлен `GET /api/poster-proxy` (`AWG → Tor → Direct`, портативный кэш `UserData/cache/posters/thumbs/`, `14` дней), `referrerPolicy="no-referrer"`, логирование ошибок загрузки в «Реальный монитор», фоллбэки `film_iphone ↔ film_big ↔ metahub.space`, кнопка «Переискать постер» и автоповтор строк без постера при включении VPN/Tor.
- **Версия (`1.5.55 → 1.5.56`):** синхронно повышена на `+0.01`.

## [1.5.55] - 2026-12-26
- **Единый мини-плеер (`LeftSidebar.tsx`, `App.tsx`):** выводит активный трек из любого из 3 источников (**`Волна`**, **`Hum`**, **`LG`**) с коротким бейджем источника, переключением по последнему активному владельцу (`lastAudioOwner`) и рассылкой `asrx:audio-exclusive` при возобновлении прямо из мини-плеера.
- **Подборки в LibreGet (`LibreGetView.tsx`):** добавлена адаптивная полоса чипов («Топ русские», «Топ иностранные», «Новинки РФ», «Русский рок», «Ремикс / Спорт», «Чилл / Lo-Fi», «Саундтреки», «Подкасты»).
- **Версия (`1.5.54 → 1.5.55`):** синхронно повышена на `+0.01`.

## [1.5.54] - 2026-12-26
- **Панель встроенного браузера (`browser_bar.rs`):** подключена ко всем окнам `WebviewWindow` (`open_rutracker_auth_window` и `open_in_app_browser`), добавлена защита от `iframe`, `paddingTop: 40px` (не перекрывает шапки сайтов) и автосинхронизация адресной строки/звезды закладок при SPA-переходах.
- **Визуал «Настройки → VPN / Tor» (`VpnTorSettingsPanel.tsx`):** строка с 7 кнопками разделена на аккуратные **«Управление процессом Tor»** и **«Мосты Tor»**, увеличено поле ввода мостов (`minHeight: 74`), убран дубль `15 мин` и `0 шт.` → `Не заданы`, выровнены контролы профилей по правому краю.
- **Версия (`1.5.53 → 1.5.54`):** синхронно повышена на `+0.01`.

## [1.5.53] - 2026-12-26
- **Tor на путях с кириллицей (`tor_config.rs`):** `format_torrc_path` на Windows переводит путь в короткий ASCII 8.3 через `kernel32::GetShortPathNameW` (без новых крейтов) — устраняет падение `tor.exe` с кодом 1 из-за `мои разработки`.
- **Панель браузера и закладки (`commands.rs`):** `browser_bar::build_browser_toolbar_script` подключён и к окну «Браузер (AWG/Tor)» (`open_rutracker_auth_window`).
- **Взаимная блокировка аудиоплееров (`useHumPlayer.ts`, `useMusicDeck.ts`, `App.tsx`):** единое событие `asrx:audio-exclusive` (`hum` / `music` / `libreget`) — запуск любого плеера автоматически ставит на паузу/стоп два других.
- **«Моя волна» и Hum (`commands_music.rs`, `HumView.tsx`):** `fetch_charts_with_fallback` параллельно смешивает русские треки (`search_all_music_sources("русские хиты")`) и чарты вместо одного `Deezer Chart`; в `HumView` добавлена кнопка **«Русская»** подборка.
- **Загрузки (Офлайн) (`App.tsx`):** `selectedRow` возвращает `null` для пустого списка — устранён чужой фильм (`Рокки — это я`) в правом инспекторе.
- **Версия (`1.5.52 → 1.5.53`):** синхронно повышена на `+0.01`.

## [1.5.52] - 2026-12-26
- **Память окна (`window_state.rs`, `commands_playback.rs`, `lib.rs`):** портативное сохранение размера, позиции и развёрнутого состояния (`maximized`) главного окна в `UserData/window_state.json` (без новых крейтов) при закрытии/скрытии в трей и выходе, с проверкой границ подключённых мониторов при запуске (если монитор отключён — центрирование).
- **UI (`SettingsView.tsx`, `parityBridge.ts`):** в «Настройки → Система» добавлен переключатель **«Запоминать размер и положение окна»** (по умолчанию `Вкл`).
- **Версия (`1.5.51 → 1.5.52`):** синхронно повышена на `+0.01`.

## [1.5.51] - 2026-12-25
- **Сообщество P2P — реальный протокол `asrx-p2p` (`process_mgr.rs`, `p2p_client.rs`, `commands_extra.rs`, `lib.rs`):** заменены неверные `--daemon` / `/status` / `/messages` на фактические аргументы запуска (`--data-dir <UserData>/p2p --bind 127.0.0.1:17890 --enabled true --relay-only`) и API демона (`GET /api/status` с `connected_peers`/`endpoint_id_full`/`chat_db_bytes`/`blobs_bytes`, `GET /api/events?after=`, `POST /api/command`).
- **UI Сообщества и P2P (`CommunityView.tsx`, `P2pSettingsPanel.tsx`, `parityBridge.ts`):** подключены опрос входящих P2P-событий, `create_file_ticket` / `download_by_ticket`, обновление контактов (`list_peer_prefs`), реальные размеры `chat.db`/`blobs`, загрузка `bootstrap.json` из GitHub и `run_maintenance_now` для сжатия БД.
- **Версия (`1.5.50 → 1.5.51`):** синхронно повышена на `+0.01`.

## [1.5.50] - 2026-12-25
- **Музыка — сохранение и пауза (`music.rs`, `useMusicDeck.ts`, `App.tsx`, `MusicSettingsPanel.tsx`):** `save_music_track_offline` теперь учитывает заданную `music_dir` из `music_settings.json` (с безопасным откатом на `UserData/Downloads/Music`); добавлен идемпотентный `deck.pause()`; `auto_pause_on_video` теперь срабатывает и при отправке видео на ТВ через DLNA (`handleCastToTv`).
- **Версия (`1.5.49 → 1.5.50`):** синхронно повышена на `+0.01`.

## [1.5.49] - 2026-12-25
- **Подсказки переключателей (`UiControl.tsx`, `MusicSettingsPanel.tsx`):** в `UiSwitch` добавлен проп `title`; у **«Автораздача»** (`auto_seed_saved_tracks`) явно указано **«Скоро»** в `title`, у остальных работающих флагов («На видео», «Наушники», «ReplayGain», «Crossfade», «Качать лайки», «yt-dlp») добавлены поясняющие подсказки.
- **Версия (`1.5.48 → 1.5.49`):** синхронно повышена на `+0.01`.

## [1.5.48] - 2026-12-25
- **Настройки → Движок MatriX (`MatrixPlayersPanel.tsx`):** кнопка «Выбрать .exe» переименована в **«Папка .exe»** (с пояснением), убраны дублирующиеся бейджи (`128 МБ`, `50%`, `95%`, `25`, `60 с`, `:8090`), добавлена подсказка к «Копир. Lampa» и выравнивание кнопок по правому краю.
- **Версия (`1.5.47 → 1.5.48`):** синхронно повышена на `+0.01`.

## [1.5.47] - 2026-12-25
- **Настройки → Музыка (`MusicSettingsPanel.tsx`):** заменена заглушка «Выбрать» на реальный диалог `libreget_pick_folder`, кнопка «Обновить yt-dlp» подключена к `libreget_install_tool`, убран дубль кнопок очистки («Сбросить вкусы и историю»), убраны сырой код `prefer_mp3`, `RG Вкл` и дублирующиеся бейджи (`85%`, `MP3`, `75%`, `yt-dlp`).
- **Поведение аудио (`useMusicDeck.ts`, `App.tsx`):** реализованы `auto_pause_on_video` (пауза музыки при запуске видео), `pause_on_headphone_unplug` (подписка на `navigator.mediaDevices.devicechange` для паузы при отключении наушников/аудиовыхода) и `auto_download_liked` (автосохранение лайкнутых треков через `saveMusicTrackOffline`).
- **Версия (`1.5.46 → 1.5.47`):** синхронно повышена на `+0.01`.

## [1.5.46] - 2026-12-25
- **Portable SecretStore (`smart_prefs.rs`, `WebDavSyncPanel.tsx`):** убран `userdata_dir` из `local_machine_key` (перенос папки на том же ПК больше не ломает `secrets.enc`); добавлена явная подсказка, что для переноса **на другой ПК** нужен «Мастер-пароль».
- **Portable пути LibreGet (`db_libreget.rs`, `boot.rs`):** при старте автоматически перепривязываются устаревшие абсолютные пути `.../UserData/Downloads/...` в `asrx_libreget_tasks` и `asrx_libreget_archive` на актуальный `UserData/Downloads` (с логом в «Реальный монитор»).
- **Версия (`1.5.45 → 1.5.46`):** синхронно повышена на `+0.01`.

## [1.5.45] - 2026-12-25
- **Полная портативность Windows (`src-tauri/src/main.rs`, `process_mgr.rs`):** при запуске задаётся `WEBVIEW2_USER_DATA_FOLDER = <exe_dir>\UserData\WebView2` (если папка доступна на запись) — теперь `localStorage`, cookies и кеш WebView2 переносятся вместе с папкой программы; в `resolve_downloads_dir` убран слепой возврат несуществующего абсолютного пути (безопасный откат на `UserData/Downloads`).
- **Хранилище и бэкапы (`StorageBackupPanel.tsx`):** вместо заглушек реализованы настоящий «Экспорт JSON» (`asrx_profile_*.json`) и «Импорт» / «Восстановить из JSON» через выбор файла (`save_design_config` / `save_layout_config` / `save_settings_split` / `save_table_tabs` / `save_header_config`); переведены подписи (`Ежедневно`, `Раз в неделю`, `При закрытии`, «Профиль AsrX»).
- **Версия (`1.5.44 → 1.5.45`):** синхронно повышена на `+0.01`.

## [1.5.44] - 2026-12-25
- **Умные плейлисты и LAN-мост (`smart_prefs.rs`, `lan_bridge.rs`, `lan_bridge_playback.rs`, `commands_playback.rs`, `WebDavSyncPanel.tsx`):** сохранение `default_playlist`, `hide_foreign`, `publish_lampa`, `publish_tv_sync` в `UserData/smart_playlists_prefs.json` + событие `asrx:smart-playlists-changed`; выключение `publish_lampa` блокирует `/lampa-sync.js` и `/torrents` (`403`), выключение `publish_tv_sync` блокирует `POST /api/playback-position` (`403`).
- **SecretStore (`smart_prefs.rs`, `commands_playback.rs`, `WebDavSyncPanel.tsx`):** вместо заглушки реализовано реальное атомарное перешифрование `UserData/secrets.enc` (локальный ключ ОС или мастер-пароль SHA-256, без новых крейтов) с логом в «Реальный монитор» и честными подписями (`Ключ ОС` / `SHA-256`).
- **WebDAV (`WebDavSyncPanel.tsx`):** автосохранение в Rust (`webdavSavePrefs`) при изменении `Включить` / `Провайдер` / `Расписание`, подпись расписания `15 мин`, убран дубль `Мой` / `Мой`, кнопки выровнены по правому краю.
- **Версия (`1.5.43 → 1.5.44`):** синхронно повышена на `+0.01`.

## [1.5.43] - 2026-12-25
- **Метаданные и рейтинги (`metadata_ratings.rs`, `metadata_cache.rs`, `commands_metadata.rs`):** подключены все 4 провайдерных флага (`enable_tracker_html`, `enable_ruwiki`, `enable_kp_xml_rating`, `enable_imdb`) с записью `skipped(disabled)` в «Реальный монитор» и маской флагов в ключе кеша; реализованы `skip_frames` (очистка кадров в `UserData/cache/posters` при сохранении) и `compact_posters_only` (автоматическое сжатие URL постеров Kinopoisk / iTunes / IMDb).
- **Версия (`1.5.42 → 1.5.43`):** синхронно повышена на `+0.01`.

## [1.5.42] - 2026-12-25
- **Фикс компиляции Rust (`lan_bridge.rs`):** устранены 2 ошибки `E0277` при вызове `handle_playback_position_route` и `handle_browser_api_route` (добавлено `.map_err(std::io::Error::other)?`).
- **Версия (`1.5.41 → 1.5.42`):** синхронно повышена на `+0.01`.

## [1.5.41] - 2026-12-25
- **Настройки → Язык и внешний вид (`SettingsView.tsx`):** честная пометка языка (`Только RU` / `EN (скоро)` + уведомление при выборе EN), убраны внутренние/технические подписи (`Режим B · Argus`, `settings.json`), убрано дублирование значений (`13 px` / `Argus Graphite`), русифицированы заголовки и единые подписи свитчей `Вкл` в блоке «Декораторы таблиц».
- **Версия (`1.5.40 → 1.5.41`):** синхронно повышена на `+0.01`.

## [1.5.40] - 2026-12-25
- **Сетка настроек (`src/styles/argus-layout.css`):** `.set-row.set-row-wide` переведена на общую колонку статусных бейджей `var(--set-col2-w)` вместо фиксированных `96px` — устранён сдвиг бейджей и обрезка `sing-box + AWG`.
- **Панель VPN / Tor (`VpnTorSettingsPanel.tsx`):** сокращены подписи `UiSelect` (без обрезки), русифицированы бейджи (`Авто`, `Весь трафик`, `DoH`, `Список`, `Мульти`, `Без LAN`), увеличены и сделаны адаптивными (`auto-fit`) поля `Split Rules` (`minHeight: 84`), убран дубль `Всего: 0 КБ` (вынесен в `title`), кнопки диагностики выровнены по правому краю с `flex-wrap`.
- **Системный прокси ОС (`VpnTorSettingsPanel.tsx`):** честный статус (`Выкл` / `Вкл :10808` / `Вкл :10809`) и автоматическая перепривязка порта Windows при переключении `amnezia-box ↔ Tor` на включённом прокси.
- **Версия (`1.5.39 → 1.5.40`):** синхронно повышена на `+0.01`.

## [1.5.39] - 2026-12-25
- **Восстановление движков (`engine_restore.rs`, `boot.rs`, `commands_playback.rs`, `lib.rs`):** при выходе из AsrX (до `stop_all()`) сохраняется полный снимок всех активных сайдкаров (`matrix`, `rqbit`, `aria2c`, `tor`, `asrx_p2p`, `amnezia_box`, `lyrebird`) и мостов (`lan_bridge`, `libreget_bridge`) в `UserData/engines_last_session.json`. При старте в режиме `restore_last` (по умолчанию) восстанавливается ровно тот же набор движков с записью в «Реальный монитор».
- **UI (`SettingsView.tsx`, `parityBridge.ts`):** в «Настройки → Система» рядом с автозапуском Windows добавлен выбор **«Запуск движков при открытии»** (`Восстанавливать перед закрытием` / `По умолчанию`).
- **Версия (`1.5.38 → 1.5.39`):** синхронно повышена на `+0.01`.

## [1.5.38] - 2026-12-25
- **Единая «Позиция / Серия» (`db_media_pos.rs`, `commands_playback.rs`, `App.tsx`, `DlnaRemoteBar.tsx`):** SQLite-поля `position_secs`, `duration_secs`, `episode_idx`, `episode_label`, `resume_text`, `last_source` в `asrx_media_state`; отображение `row.resume` во всех таблицах; автоматическая отметка `watched = 1` при достижении `≥ 90%` длительности (позиция и время сохраняются всегда).
- **DLNA → «История» (`App.tsx`):** запуск фильма через DLNA (`handleCastToTv`) теперь сразу записывается в «Историю», даже без добавления в плейлист; `DlnaRemoteBar` дублирует позицию в SQLite по `infohash`.
- **`mpv` трекинг (`App.tsx`):** при запуске видео сохраняется номер серии (`episode_idx`) и каждые 6 с опрашивается `mpvGetStatus` с записью позиции в SQLite.
- **Lampa синхронизация (`lan_bridge_playback.rs`, `lan_bridge.rs`):** в `/lampa-sync.js` добавлена подписка на события `start`/`timeupdate`/`destroy` плеера Lampa с отправкой на `POST /api/playback-position` (CORS) и резервной фиксацией `episode_idx`/`История` при обращении к `/stream`/`/play/`.
- **Встроенный браузер (`browser_bar.rs`, `commands.rs`):** Shadow DOM-панель внутри `asrx-browser` — кнопки `←`/`→`/`↻`, редактируемая адресная строка, закладки в SQLite (`asrx_browser_bookmarks`) с выпадающим списком, компактный бейдж сети (`Прямое` / `VPN` / `Tor`), кнопка `⬇ LibreGet` и сворачивание.
- **Честный движок в таблицах (`tableCellValue.ts`):** убран хардкод `aria2c` для активных загрузок (`rqbit` для `rq-`/офлайн, `aria2c` только для задач aria2, остальное — `MatriX`).
- **Версия (`1.5.37 → 1.5.38`):** синхронно повышена на `+0.01`.

## [1.5.37] - 2026-12-25
- **TypeScript CI (`src/api/parityBridge.ts`):** добавлено опциональное поле `subtitles` в возвращаемый тип `tvProbeAudioTracks` (устранены ошибки `TS2339` и `TS7006` в `DlnaRemoteBar.tsx`).
- **Каскад рейтингов КП/IMDb (`commands_metadata.rs`):** пропуск музыкальных и не-видео раздач (`is_likely_non_video_release` + аудио-маркеры `FLAC`/`MP3`/`VA-`/`альбом`/сборники) до обращения к Wikidata/IMDb/Cinemeta с компактным логированием в «Реальный монитор» (`skipped=non_video`).
- **Защита от ложного года `2025` (`commands_metadata.rs`):** синтетический fallback `year_hint = Some(2025)` сбрасывается в `None`, если в исходном названии раздачи нет года.
- **Очистка названий (`metadata_match.rs`):** в `NOISE_TAIL_WORDS` добавлены `web-dl`, `web-dlrip`, `webdlrip`, `webrip`, `rip`, `bd`, `brrip`, `dvd`, `hdtv`, `hdtvrip`, `camrip`, `mkv`, `avi`, `mp4`, `ac3`, `aac`, `dts`, `ts`.
- **Дедупликация `imdb_tsv`/`imdb_pg` (`metadata_ratings.rs`):** повторная проверка локального TSV и страницы IMDb после `cin_srch` выполняется только для нового `tt...` ID.
- **Версия (`1.5.36 → 1.5.37`):** синхронно повышена на `+0.01`.

## [1.5.36] - 2026-12-25
- **LibreGet: прослушивание «только аудио» + единые мини-плееры (`commands_libreget.rs`, `libregetBridge.ts`, `LibreGetView.tsx`, `UnifiedMiniAudioBar.tsx`, `LeftSidebar.tsx`, `App.tsx`):**
  - Добавлена IPC-команда `libreget_resolve_audio` (извлечение прямой аудиоссылки через `yt-dlp -g` с прокси AWG/Tor и логированием в «Реальный монитор»).
  - В карточках поиска LibreGet добавлена кнопка **«Аудио»** для воспроизведения без открытия видеоплеера.
  - Реализованы два компактных общих мини-плеера (для LibreGet и Музыки): нижняя полоса `UnifiedMiniAudioBar` (Play/Pause, Стоп, перемотка, время, закрыть `×`) и минимальный блок в левом сайдбаре (`LeftSidebar`).
- **DLNA-пульт управления ТВ (`dlna_remote.rs`, `tv_remux.rs`, `lan_bridge.rs`, `commands_tv.rs`, `DlnaRemoteBar.tsx`, `DownloadsLampaPanel.tsx`):**
  - В «Настройки → Загрузки и Lampa» добавлен переключатель **«Пульт управления DLNA при отправке на ТВ»** (по умолчанию **включён**).
  - Добавлены команды `dlna_get_position`, `dlna_seek`, `dlna_get_volume`, `dlna_set_volume`, `dlna_set_mute`, `dlna_recast_remux`; расширен `tv_remux.rs` (парсинг субтитров, `sub_idx` и режимы размера экрана `fit`/`16:9`/`crop_16_9`/`4:3`).
  - Реализован компактный пульт `DlnaRemoteBar` без картинки: пауза/старт/стоп, перемотка ±30 с и слайдер, память позиции просмотра (в `localStorage`), громкость/Mute (если ТВ поддерживает), выбор аудиодорожки, субтитров и размера экрана.
- **Поиск и минимализм (`SearchPresetBar.tsx`, `UnifiedHeader.tsx`, `AGENTS.md`):**
  - Переделана строка пресетов поиска в минималистичный вид: слева — тумблер **«Топ»** + выбор периода (`24 часа` / `Месяц` / `Год`, скрыт для `Торренты · Всё`), справа — три компактных сегмента **`Видео` · `Музыка` · `Торренты · Всё`**.
  - Убран дублирующий переключатель `Поиск | Топ` из `UnifiedHeader.tsx`.
  - В `AGENTS.md` добавлено **Правило 12** (минималистичный интуитивный дизайн и табличная структура UI).
- **Версия (`1.5.35 → 1.5.36`):** синхронно повышена на `+0.01`.

## [1.5.35] - 2026-12-25
- **Фильтрация пресета «Кино и Сериалы» (`search_presets.rs`, `App.tsx`):**
  - Подключён фильтр `is_likely_non_video_release` в пресете `movies`: запросы ОС (Windows 11), игр, софта, кряков и дискографий отсекаются из выдачи кино/сериалов, оставаясь доступными в пресете «Все торренты».
  - Разделено состояние поисковой строки и локальных фильтров вкладок (`searchTabQuery` vs `searchQuery`): при переходе в «Поиск» из «Раздач», «Загрузок» или «Моей волны» локальный фильтр вкладки сбрасывается, исключая скрытие раздач при возврате.
- **Плеер музыки и 30-секундные превью чартов (`useMusicDeck.ts`, `music_stream_proxy.rs`):**
  - В `MusicDeck` добавлено состояние `activeTrack`: клик Play на любом треке из «Поиска», «Истории» или «Избранного» воспроизводит именно выбранный трек, а не сбрасывает на первый трек «Моей волны».
  - В `resolve_music_track_with_fallback` добавлено обнаружение 30-секундных превью Deezer/iTunes (`cdnt-preview.dzcdn.net`, `audio-ssl.itunes.apple.com`): плеер автоматически находит полную версию песни через настроенных провайдеров (Hitmotop, Sefon, SoundCloud, YTM, yt-dlp), используя 30с превью только как последний резерв.
  - В `deck.stop()` добавлен синхронный вызов `audio.pause()` для предотвращения фоновых утечек звука.
- **Hum: устранение обрыва на 1 МБ и циклического переклацывания (`hum_stream.rs`, `useHumPlayer.ts`):**
  - В `probe_googlevideo_past_1mib` отсекаются потоки `c=IOS` с потолком 1,048,576 байт на десктопе в пользу устойчивого `yt-dlp` (`tv,android_sdkless,web`), а при отсутствии `yt-dlp` `IOS` сохраняется как мягкий fallback с явным предупреждением в лог.
  - В цикле опроса mpv (`useHumPlayer.ts`) добавлен guard преждевременного EOF (`pos < 25s` при `dur > 40s`), предотвращающий бесконечный перебор треков по кругу при внезапном обрыве CDN.
- **Отказоустойчивость и мониторинг (`metadata_wikidata.rs`, `tor_config.rs`):**
  - Добавлен 60-секундный cooldown при получении `HTTP 429` от Wikidata, предотвращающий повторный спам запросами из фоновых воркеров.
  - В `run_tor_verify_probe` увеличен лимит захвата вывода проверки до 480 символов с приоритетом строк `[err]` и `[warn]`.
- **Версия (`1.5.34 → 1.5.35`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.34] - 2026-12-25
- **Исправление сборки Rust для Windows и Android (`metadata_match.rs`, `search_presets.rs`, `amnezia_box_config.rs`, `screenshot.rs`):**
  - Исправлен путь импорта `torrserver_core::title_clean::extract_release_year` (`E0432`), устранён конфликт заимствования `row` (`E0502`) и частичное перемещение `parsers_res` (`E0382`) в `search_presets.rs`.
  - Убраны неиспользуемые импорты (`load_section` в `amnezia_box_config.rs`, а `tauri::Manager` в `screenshot.rs` перенесён внутрь `#[cfg(target_os = "windows")]`).
- **Регламент (`AGENTS.md`, Правило 11):**
  - Зафиксировано требование обязательной кроссплатформенной адаптивности при любых будущих доработках визуального функционала — сразу для больших экранов Windows и маленьких экранов Android.
- **Версия (`1.5.33 → 1.5.34`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.33] - 2026-12-25
- **Единый «Поиск» с 3 пресетами и разделители меню (`search_presets.rs`, `SearchPresetBar.tsx`, `UnifiedHeader.tsx`, `App.tsx`, `LeftSidebar.tsx`):**
  - Вкладка «Поиск и Топ» переименована в **«Поиск»** (названия **«Hum»** и **«LibreGet»** сохранены); боковое и верхнее меню визуально разделены на логические группы: `Поиск` | `Раздачи · Загрузки · Моя волна` | `Hum` | `LibreGet` | `Сообщество` | `История · Корзина · Настройки`.
  - В «Поиске» добавлена панель пресетов (сохраняется в `localStorage`): **«Кино и Сериалы»**, **«Все торренты · Без ограничений»** (игры, софт, файлы без отсева видео-фильтром) и **«Музыка и Аудио»** (параллельно онлайн-парсеры для мгновенного воспроизведения и торрент-трекеры `FLAC`/`MP3`).
  - Строка поиска в «Раздачах (Lampa ТВ)», «Загрузках (Офлайн)» и «Моей волне» при вводе текстового запроса автоматически переносит в «Поиск» с соответствующим пресетом, а magnet/infohash по-прежнему добавляются напрямую.
- **Внутренний поиск в LibreGet и фикс поповера Журнала (`LibreGetView.tsx`, `ActivityTracePopover.tsx`, `argus-layout.css`):**
  - В `LibreGetView` добавлен переключатель **«Поиск по названию | Ссылка URL»** и быстрые категории (`Все / Клипы / Музыка / Фильмы`) для поиска внутри вкладки через `yt-dlp`.
  - Расширен поповер **«Журнал активности»** (`min(740px, 100vw - 20px)` × `360px`) с переносом кнопок и без обрезания справа.
- **Исправление обрыва Hum (>1 МБ) и старта Tor (`hum_stream.rs`, `hum_audio_chunk.rs`, `tor_config.rs`):**
  - В `hum_stream.rs` добавлена проба `Range: bytes=1048576-1064959` (`probe_googlevideo_past_1mib`) и изменён порядок `yt-dlp` клиентов (`tv,android_sdkless,web` перед default), устраняя HTTP 403 / срыв воспроизведения после первых ~30–60 сек трека; все чанковые сбои пишутся в Монитор.
  - В `tor_config.rs` убрано дублирующееся правило `Log notice` (одновременно `file` и `stdout`), вызывавшее сбой старта Tor с `exit code 1`.
- **Точность и фоновая догрузка рейтингов/постеров (`metadata_match.rs`, `metadata_wikidata.rs`, `metadata_open_ratings.rs`, `metadata_ratings.rs`, `metadata_cascade.rs`, `App.tsx`):**
  - Вынесен прокси-осведомлённый модуль `metadata_wikidata.rs` (вкл. fallback EN-названия через RuWikipedia `langlinks`), добавлены `split_camel_case`, зачистка скобочных и лишних медиа-тегов (`фильм`, `сериал`), `strict_year` только при реальном годе релиза и дедупликация запросов `INFLIGHT_RATINGS` (`v5`).
  - В `App.tsx` переписан `posterBackfill`: запросы больше не отменяются при переключении вкладок/обновлении кэша, догружаются прогрессивно с приоритетом видимых строк и пропуском не-видео категорий.
- **Версия (`1.5.32 → 1.5.33`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent`, fallback-значениях UI, `SPEC.md`, `ATLAS.md` и справочных разделах (`AboutUpdatesPanel.tsx`).

## [1.5.32] - 2026-12-25
- **Мульти-профили VPN, приоритет, автоперебор и безопасный откат (`vpn_state.rs`, `vpn_failover.rs`, `telemetry.rs`, `VpnTorSettingsPanel.tsx`, `LeftSidebar.tsx`):**
  - В «Настройки → VPN / Tor» добавлены переключатели **«Вкл / Выкл»** для каждого профиля без удаления и кнопки приоритета **`↑ / ↓`** (`#1 → #2 → ...`), плюс переключатель **«Автоперебор профилей при отказе»**.
  - Реализован фоновый watchdog (раз в 5 сек) и запоминание последнего рабочего профиля (`last_working_config_id`) и состояния `sys_proxy_enabled` между запусками. При отказе профиля #1 автоматически поднимается следующий включённый профиль; при отказе единственного или всех профилей `amnezia-box` переводится на прямой выход (`direct`), системный `Win Прокси` отключается, а событие фиксируется в «Уведомлениях».
- **Исправление и трассировка VLESS (`vpn_xray.rs`, `vpn_parsers.rs`, `amnezia_box_config.rs`, `boot.rs`):**
  - Нормализован `flow` (вкл. `-udp443`), поддержаны `?alpn=`, полный разбор Xray JSON `streamSettings` с поиском реального proxy `outbound`, DoH IPv4 pre-resolve сервера с сохранением TLS `server_name` / WS `Host`, `packet_encoding: "xudp"`, транспорт `type=tcp&headerType=http`, явная диагностика неподдерживаемых `xhttp`/`splithttp` и пошаговый лог в Монитор.
- **Скриншоты окна по `F9`, защита от чёрного кадра и склейка сессии (`screenshot.rs`, `screenshot_png.rs`, `BottomStatusBar.tsx`, `ActivityTracePopover.tsx`, `DiagnosticsPanel.tsx`, `App.tsx`):**
  - Клавиша **`F9`** (и кнопка «Снимок (F9)» в Диагностике) захватывает текущее окно (`PrintWindow(PW_RENDERFULLCONTENT)` → проверка яркости/разброса пикселей → `BitBlt` Screen DC fallback), сохраняет PNG в `UserData/Logs/screenshots/` и привязывает `screenshot_path` ко времени в «Реальном мониторе» с предпросмотром кадра по клику.
  - Рядом с «Копировать сессию» добавлена вторая кнопка (в нижней панели, поповере и Диагностике) — копирует скриншот сессии в буфер обмена ОС (при 2+ кадрах автоматически склеивает их вертикально по Варианту А).
- **Центр уведомлений и стек карточек (`NotificationsPanel.tsx`, `notificationStore.ts`, `SettingsView.tsx`, `argus-layout.css`, `App.tsx`):**
  - Добавлена вкладка **Настройки → Уведомления** с историей важных событий (включая VPN failover/прямой откат), фильтрами по модулям, счётчиком непрочитанных и настройкой показа/длительности/лимита карточек.
  - Всплывающие уведомления в правом нижнем углу складываются вертикальным стеком одно над другим без перекрытия.
- **Версия (`1.5.31 → 1.5.32`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent`, fallback-значениях UI и справочных разделах (`AboutUpdatesPanel.tsx`).

## [1.5.31] - 2026-12-25
- **Изолированное восстановление метаданных SQLite-плейлистов (`torrent_bencode.rs`, `db_playlist_meta.rs`, `playlist_restore.rs`, `commands_playlists.rs`, `App.tsx`):**
  - Добавлен чистый Rust-парсер `.torrent`-файлов `torrent_bencode.rs` и таблица SQLite `asrx_playlist_meta` (`db_playlist_meta.rs`) — обновление отсутствующих записей (`restore_missing_playlist_torrents` / кнопка **«Обновить инфо SQLite (N)»**) скачивает `.torrent` из `iTorrents`/`Torrage` (напрямую и через `AWG`/`Tor`), сохраняет названия, год, размер, качество, файлы, постеры и оценки КП/IMDb строго в SQLite **без добавления в MatriX**, без изменения исходных дат `playlist_torrents.added_at` и без попадания в «Загрузки (Офлайн)».
  - Исправлен фильтр вкладки «Загрузки (Офлайн)» и статус MatriX (`matrix.rs` — `"В сети"` для сетевых раздач без локального кэша): в офлайн-загрузки теперь попадают только реальные скачиваемые/кэшируемые раздачи (`Офлайн`, `Кэш`, `Загрузка`, `Пауза`, `Раздача (Кэш)`).
- **Корзина («Корзина» под «Историей» — `db_trash.rs`, `commands_trash.rs`, `LeftSidebar.tsx`, `UnifiedHeader.tsx`, `UnifiedTableV2.tsx`, `TableContextMenu.tsx`, `App.tsx`):**
  - Добавлена SQLite-таблица `asrx_trash` и полный набор IPC-команд (`list_trash_items`, `move_to_trash`, `restore_trash_items`, `delete_trash_items`, `empty_trash`) с логированием в «Реальный монитор».
  - Все ручные удаления строк (одиночные, массовые, очистка отсутствующих в SQLite и истории) перемещаются в «Корзину» с восстановлением в 1 клик, кнопками **«Восстановить всё»** / **«Очистить корзину»** и исключением случайного попадания при автообновлении метаданных.
- **Локальная база рейтингов IMDb и диагностика WAF (`imdb_dataset.rs`, `metadata_open_ratings.rs`, `metadata_ratings.rs`):**
  - Добавлен потоковый загрузчик официального архива `title.ratings.tsv.gz` в компактный 5-байтный бинарный индекс `UserData/cache/imdb_ratings_v1.bin` (`imdb_dataset.rs`, TTL 3 дня, cooldown 15 мин), работающий без API-ключей и обходящий WAF IMDb; в `metadata_open_ratings.rs` добавлено явное логирование `waf_202`.
- **Потоковое чтение аудио Google CDN (`hum_audio_chunk.rs`, `hum_audio_proxy.rs`) и инструкция/QA (`AboutUpdatesPanel.tsx`):**
  - Добавлена чанковая отдача `googlevideo.com` блоками по 512 КБ (`stream_googlevideo_chunked`) с устранением `HTTP 403` на открытом `Range: bytes=0-`, обновлены «Инструкция» и «Чек-лист (QA)».
- **Версия (`1.5.30 → 1.5.31`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.30] - 2026-12-25
- **Исправление компиляции Rust (`playlist_restore.rs`):**
  - Устранены 2 ошибки `E0308`: исправлен порядок аргументов при вызове `resolve_hum_clients(&backend.userdata_dir, &backend.process_mgr, &backend.http)` и обновлён тип клиентов в `fetch_itorrents_bytes` под возвращаемый кортеж `(Vec<(String, Client, Option<String>)>, HumProxyInfo)` (с учётом метки `"Прямое"`).
- **Версия (`1.5.29 → 1.5.30`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.29] - 2026-12-25
- **Автоматическое восстановление недостающих раздач плейлистов (`playlist_restore.rs`, `matrix.rs`, `db.rs`, `commands_playlists.rs`, `App.tsx`):**
  - Добавлен пакетный резолвер `restore_playlist_hashes_batch` / IPC `restore_missing_playlist_torrents`: для всех связей `infohash` из SQLite, отсутствующих в MatriX, скачивает `.torrent` с `iTorrents` (напрямую и через `AWG`/`Tor`) и загружает в MatriX (`upload_torrent_bytes`), либо добавляет magnet, обогащённый публичными трекерами, чтобы подтягивались реальные названия, размеры, файлы, постеры и оценки КП/IMDb.
  - В «Настройки → Метаданные» (`TauriMetadataSettings` в `metadata.rs`, `MetadataSettingsPanel.tsx`) добавлен переключатель **«Автоматически восстанавливать недостающие раздачи плейлистов (infohash → MatriX)»** (включён по умолчанию) и кнопка **«Восстановить infohash плейлистов»**; в панель «Раздачи» (`ReleasesControlBar.tsx`) добавлена кнопка **«Подгрузить в MatriX (N)»** с живым прогрессом `X/Y`.
  - В `App.tsx` устранена перезапись имени торрента hex-заглушкой (`4d8a12bc9910…`) при открытии строки и расширен лимит автоподгрузки постеров/рейтингов (`250 → 800`); все пакетные восстановления пишутся в «Реальный монитор» (модуль `Плейлисты`).
- **Версия (`1.5.28 → 1.5.29`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.28] - 2026-12-25
- **Исправление компиляции Rust (`amnezia_box_config.rs`, `boot.rs`):**
  - Устранена ошибка `E0609` (`no field protocol_tag on &AmneziaConfigEntry`) — тип `outbound` в `amnezia-box-check.log` берётся из сгенерированного JSON (`obs.first()["type"]`).
  - Устранена ошибка `E0308` (`match arms have incompatible types`) в автозапуске `tor` в `boot.rs` — ветка `Ok(info)` обёрнута в `{ ...; }`.
- **Версия (`1.5.27 → 1.5.28`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.27] - 2026-12-25
- **Открытые оценки КП / IMDb без API-ключей (`metadata_match.rs`, `metadata_open_ratings.rs`, `metadata_ratings.rs`):**
  - Полностью переписан парсер страниц **RuTor**: перед поиском оценок удаляются `<script>`, `<style>` и HTML-теги (чтобы атрибуты вроде `width="80"` и `font-size: 12px` не сбивали парсер), добавлена поддержка ссылок `/series/`, `/level/1/film/`, `kp.ru`, `<img alt=...>`, зеркал `rutor.info`/`rutor.is` и автоматического проксирования через `AWG`/`Tor`.
  - Добавлен новый модуль `metadata_open_ratings.rs` с прямым разбором JSON-LD со страниц **IMDb** (`https://www.imdb.com/title/{tt}/`) для свежих релизов, отсутствующих в Cinemeta; улучшен разбор `rating.kinopoisk.ru/{kp_id}.xml`.
  - Ключ кэша постеров и рейтингов поднят до `v4|`; очистка кеша постеров теперь также очищает `UserData/cache/ratings`.
- **Удалены API-провайдеры метаданных (`metadata_cascade.rs`, `metadata.rs`, `MetadataSettingsPanel.tsx`):**
  - Убраны Кинопоиск Unofficial API (`X-API-KEY`), TMDB API (`api_key`), локальное хранилище ключей и блок ввода API-ключей в настройках. Приложение собирает метаданные и оценки исключительно из открытых источников.
- **Проброс `topic_url` и наблюдаемость в «Реальном мониторе» (`search_rutor.rs`, `commands_metadata.rs`, `src/types/argus.ts`, `App.tsx`, `RightInspector.tsx`):**
  - Ссылка на тему RuTor (`topic_url`) теперь сохраняется отдельным полем строки таблицы; `posterAttemptedRef` учитывает связку `title|topic_url`.
  - В раздел «Рейтинги» Монитора добавлена полная пошаговая трассировка (`topic`, `rutor`, `wd`, `kp_xml`, `imdb_sg`, `cin`, `imdb_pg`) с HTTP-кодами, размерами HTML и найденными ID (первые 40 промахов, 15 попаданий и все ручные проверки).
- **Версия (`1.5.26 → 1.5.27`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.26] - 2026-12-25
- **Регламент (`AGENTS.md`, правила 9 и 10):**
  - Правило 9: обязательное повышение patch-версии на `+0.01` при **любом** новом коммите / push (независимо от размера и типа правок).
  - Правило 10: обязательное саморасширяющееся логирование — если по присланному логу не хватает данных для диагностики, разработчик сразу добавляет недостающие события/поля в «Реальный монитор».
- **VPN (`amnezia-box`) и Tor (`amnezia_box_builder.rs`, `amnezia_box_config.rs`, `commands_rest.rs`, `boot.rs`):**
  - Исправлен сбой `outbound/awg[vpn-out]: dial: lookup api.ipify.org: cannot marshal DNS message`: добавлен pre-dial `action: "resolve"` (`ipv4_only`) и `dns-bootstrap` (`1.1.1.1:53` UDP) с автооткатом совместимости при `amnezia-box check -c`.
  - В `details` проверки IP блок `check:` вынесен перед компактным хвостом `amnezia-box.log` (чтобы не обрезался), а при сбое автозапуска Tor добавлен хвост `tor.log`.
- **Выбор файла VPN-конфига (`commands_modules_ext.rs`, `lib.rs`, `modulesExtBridge.ts`, `VpnTorSettingsPanel.tsx`):**
  - Добавлена IPC-команда `pick_and_import_vpn_config` и кнопка **«Выбрать файл»** для импорта `.conf`, `.json`, `.vpn`, `.txt` из любой папки.
- **Hum и «Моя волна» (`hum_audio_proxy.rs`, `hum_stream.rs`, `commands_hum.rs`, `useHumPlayer.ts`, `useMusicDeck.ts`):**
  - В `hum_audio_proxy.rs` добавлены `Accept-Encoding: identity`, расширения URL (`.m4a`/`.webm`), подробный `probe_audio_stream_detailed` и прямое логирование 404/502/HTTP-отказов/обрывов CDN в «Реальный монитор».
  - В `hum_stream.rs` отфильтрованы несовместимые с WebView2 кодеки (`ac-3`, `ec-3`, `alac`, `flac`), повышен приоритет `opus`/`mp4a.40.2`, расширена выборка кандидатов (2 → 5), добавлен вывод `codec`/`itag`, исправлена единица `bps → kbps`.
  - В `useHumPlayer.ts` и `useMusicDeck.ts` расширена диагностика ошибок `<audio>` (`message`, `readyState`, `networkState`, `mime`, `client`, `proxy`, `path`) и добавлен автоматический откат `WebAudio code=4 → mpv.exe`.
- **Версия (`1.5.25 → 1.5.26`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.25] - 2026-12-25
- **Регламент наблюдаемости (`AGENTS.md`, правило 10):**
  - Зафиксировано обязательное логирование всех новых и изменённых функций, IPC-команд, сетевых каскадов и ошибок в «Реальный монитор» (с полной цепочкой `source()`, HTTP-кодами, `duration_ms` и хвостами логов в `details`, без скрытых фильтров `trace_id`).
  - Зафиксирована схема «текущая сессия по умолчанию + копирование последнего запуска в 1 клик» при сохранении старой истории в `activity-ring.jsonl` и `torrserver-ui.log` (шаг таблицы обновлён на `500` строк).
- **Быстрое копирование сессии в нижней панели (`BottomStatusBar.tsx`, `ActivityTracePopover.tsx`, `DiagnosticsPanel.tsx`, `src/utils/activityFormat.ts`):**
  - Рядом с индикатором активности в нижней панели добавлена кнопка копирования всех логов с последнего запуска в 1 клик (`copy → check` + уведомление с количеством строк).
  - Кнопка «Копировать сессию» в поповере журнала и Мониторе переведена на единый модуль `src/utils/activityFormat.ts`.
- **Версия (`1.5.24 → 1.5.25`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.24] - 2026-12-25
- **Фиксация выбранного плейлиста в `UserData/table_tabs.json` (`tableV2.ts`, `tablePresets.ts`, `App.tsx`):**
  - Активный плейлист вкладки «Раздачи» теперь записывается на диск в `UserData/table_tabs.json` (`activeReleasePlaylist`), а не только в `localStorage` WebView2 — выбор гарантированно сохраняется после закрытия и обновления portable-сборки.
- **Монитор текущей сессии (`ActivityTracePopover.tsx`, `SettingsView.tsx`, `DiagnosticsPanel.tsx`, `App.tsx`):**
  - Кнопка «Монитор ↗» больше не фильтрует весь монитор по одному последнему клику (`latestTraceId`).
  - При активном фильтре по `trace_id` отображается плашка с кнопкой «Показать всю сессию».
  - Добавлена кнопка «Копировать сессию» (все события с последнего `=== Старт AsrX ===`) и «Копировать» прямо в поповере журнала.
- **Диагностика VPN и Tor (`vpn_check.rs`, `commands_rest.rs`):**
  - Проверка внешнего IP теперь выводит полную цепочку ошибок `std::error::Error::source()`, пробует резервные режимы `http://127.0.0.1:<port>` (`mixed` inbound) и `http://api.ipify.org`, и прикрепляет хвост `amnezia-box.log` / `amnezia-box-check.log` / `tor.log` в `details` события в Мониторе.
- **Рейтинги КП / IMDb (`metadata_match.rs`, `metadata_ratings.rs`, `metadata_cascade.rs`, `commands_metadata.rs`):**
  - Добавлены корректные `User-Agent` (`WIKIDATA_UA` для Wikidata/RuWikipedia и `BROWSER_UA` для RuTor / rating.kinopoisk.ru / IMDb / Cinemeta).
  - Ключ кэша поднят до `v3|`, TTL пустых ответов сокращён с `6 ч` до `20 мин`, добавлен компактный вывод результатов/причин промахов в Монитор (модуль «Рейтинги»).
- **Hum (`useHumPlayer.ts`):**
  - Добавлена очистка старого `src`, фильтрация `code=1` / устаревших событий ошибок и защита от повторного запуска того же трека во время загрузки.
- **Версия (`1.5.23 → 1.5.24`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.23] - 2026-12-25
- **Исправление сборки Rust (`E0277`) на Windows, Android, macOS и Linux (`search_rutor.rs`):**
  - В `extract_release_group` вызов `title_raw.split(" | ").skip(1).rev()` заменён на сбор в `Vec<&str>` перед `.into_iter().rev()`, так как `std::str::Split<'_, &str>` не реализует `DoubleEndedIterator` / `ExactSizeIterator`.
- **Версия (`1.5.22 → 1.5.23`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.22] - 2026-12-25
- **Оценки КП / IMDb и постеры (`metadata_match.rs`, `metadata_ratings.rs`, `metadata_cascade.rs`, `commands_metadata.rs`, `metadataBridge.ts`, `App.tsx`, `RightInspector.tsx`):**
  - Вынесен новый модуль `metadata_match.rs`: разбиение двуязычных названий (`RU / EN`) через `split_media_title_variants` с удалением мусорных хвостов (`Proxies`, `SDR`, `HDR`, кодеки), строгий скоринг совпадений (`title_match_score` + `year_matches ±1`), усиленный фильтр фейковых постеров/брендированных карточек IMDb (`m.media-amazon.com/images/G/01/imdb/`).
  - В `metadata_ratings.rs` добавлен **прямой fallback со страницы топика RuTor** (извлечение `kp_id`, `imdb_id`, оценок КП/IMDb и постера прямо из HTML раздачи), многовариантный поиск в Wikidata (`ru` и `en`), проверенный IMDb Suggest и Cinemeta; ключ кэша поднят до `v2|` (мгновенно переспрашивает старые `null` и неверные постеры).
  - `App.tsx` и `RightInspector.tsx` теперь передают в `resolve_media_metadata` исходный `raw_name` и URL топика RuTor вместо обрезанного `title`.
- **Исправления таблицы и инспектора (`search_rutor.rs`, `RightInspector.tsx`, `TableCellRenderer.tsx`):**
  - В `extract_release_group` добавлен фильтр технических тегов (`SDR`, `HDR`, `DV`, `HEVC`, `1080p`, `2160p`, `Proxies` и др.), чтобы `SDR` не попадал в «Релиз / Студия».
  - В правом инспекторе заголовок `Описание (...)` теперь указывает реальный источник текста (если описание от провайдера пустое — показывается трекер, например `(RuTor)`, а не `(IMDb)`).
  - Уточнена подсказка кнопки-закладки в таблице (`в плейлисте · не «Библ.»`).
- **Версия (`1.5.21 → 1.5.22`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.21] - 2026-12-25
- **Музыка («Моя волна» и Hum) — устранение `HTML5 Audio error code=4` и гонки треков (`tauri.conf.json`, `tauri.android.conf.json`, `useHumPlayer.ts`):**
  - В `security.csp` добавлена директива `media-src 'self' data: blob: http://127.0.0.1:* http://localhost:* https: http:;` — WebView2 и Android WebView ранее блокировали локальный аудиопрокси и прямые потоки.
  - В `useHumPlayer.ts` добавлена проверка `polledTrackId` / `cancelled` при опросе `mpvStatus`, сброс `mpvLoadAtRef` при смене трека и увеличен таймаут `idle_active` с `1.5` с до `4.5` с.
- **VPN (`amnezia-box`) — поддержка `preshared_key` и чистый лог проверки (`amnezia_box_config.rs`):**
  - Для `endpoint:awg` используется нативное поле `preshared_key` с автоматическим откатом на `pre_shared_key` при ошибке `unknown field` (PSK никогда не отбрасывается).
  - Добавлена очистка ANSI-последовательностей (`strip_ansi`) из вывода `amnezia-box check`.
- **Реальный монитор (`tauriBridge.ts`, `lib.rs`, `DiagnosticsPanel.tsx`):**
  - Пакетная гидратация `get_activity_log` (`hydrateTauriActivityEvents`) с одним обновлением UI вместо пошагового рендера.
  - При запуске бэкенда записывается маркер `=== Старт AsrX ===`.
  - В `DiagnosticsPanel.tsx` добавлен переключатель **«Текущая сессия» / «Вся история»**, шаг увеличен до `+500` (+ «Показать все»), а «Копировать лог» теперь включает полную дату с миллисекундами и `details`.
- **Таблица раздач и плейлисты (`releaseHelpers.ts`, `ReleasesControlBar.tsx`, `App.tsx`):**
  - Выбранный плейлист сохраняется в `localStorage` (`asrx_release_playlist_v1`) и восстанавливается после перезапуска (с откатом на «Все» при удалении плейлиста).
  - **Вариант А:** записи SQLite, которых нет в MatriX, скрыты по умолчанию (`showMissingPlaylistRows = false`); при раскрытии через `Только SQLite (N)` доступна кнопка «Очистить».
  - **Вариант Б:** добавлен локальный кэш метаданных (`asrx_playlist_meta_cache_v1`) из живых строк `mediaRows`/`searchRows`, чтобы отсутствующие в MatriX записи показывали реальные названия, постеры, размеры и качество.
- **Версия (`1.5.20 → 1.5.21`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.20] - 2026-12-25
- **Исправление `gallery-dl` HTTP 404 на Windows, Linux и в приложении (миграция на Codeberg):**
  - `mikf/gallery-dl` переехал с GitHub на Codeberg (`https://codeberg.org/mikf/gallery-dl`), из-за чего старые ссылки возвращали `404` и блокировали сборку Windows (`Required Windows core sidecar missing: gallery-dl.exe`) и Linux (`Missing required Linux sidecar: gallery-dl`).
  - В `.github/workflows/build-tauri.yml`, `.github/scripts/bundle_sidecars_win.ps1` и `.github/scripts/bundle_sidecars_linux.sh` скачивание переведено на Codeberg API (`codeberg.org/api/v1/repos/mikf/gallery-dl/releases/latest`) с автооткатом на `github.com/gdl-org/builds/releases/latest`, а на Linux — дополнительным откатом на сборку pure-Python zipapp из PyPI.
  - В приложении (`sidecars_update.rs`, `libreget_probe.rs`, `updater.rs`, `tauriBridge.ts`) добавлен общий резолвер `resolve_gallerydl_download`, проверка обновлений через Codeberg API (+ `gdl-org/builds`) и обновлён URL в разделе «О программе».
- **Версия (`1.5.19 → 1.5.20`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.19] - 2026-12-25
- **Исправление сборки Rust (`E0308`) на Windows, Android, macOS и Linux:**
  - Добавлены точки с запятой `;` после всех 21 выражений `match &res { ... }` с вызовами `emit_activity` / `emit_activity_detailed` (возвращающих `TauriActivityEvent`, а не `()`), в файлах `commands_hum.rs` (5), `commands_libreget.rs` (10), `commands_modules_ext.rs` (2), `commands_music.rs` (3) и `commands_rest.rs` (1); в `libreget_export_extension` и `music_resolve_stream_url` ветка `Err` обёрнута в `{ ...; }` для единого типа веток `()`.
- **Устранение предупреждений компилятора (`unused_imports`):**
  - В `src-tauri/src/backend/webdav_db.rs` удалён неиспользуемый импорт `Connection`.
  - В `src-tauri/src/backend/sidecars_update.rs` импорты `serde_json::Value` и `find_binary_on_disk` закрыты условием `#[cfg(not(target_os = "android"))]`.
- **Версия (`1.5.18 → 1.5.19`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.18] - 2026-12-25
- **Исправление кроссплатформенных сборок (`build_amnezia_box.sh`, `bundle_sidecars_macos.py`, `bundle_sidecars_linux.sh`, `build-tauri.yml`, `sidecars.rs`):**
  - **macOS:** в `build_amnezia_box.sh` добавлены таргеты `darwin-arm64` и `darwin-amd64` (устранён гарантированный сбой сборки `Unknown target: darwin-arm64`); убран устаревший `wireproxy` из скриптов и сводки; добавлена ad-hoc подпись `codesign --force --sign -` для Mach-O сайдкаров и `bundle.macOS.signingIdentity = "-"` для `.app`/`.dmg`.
  - **Android:** добавлена строгая проверка наличия `libamneziabox.so` и `libtorrserver.so`, предупреждение о `INSTALL_FAILED_UPDATE_INCOMPATIBLE` при отсутствии `ANDROID_KEYSTORE_BASE64`, а из `sidecars.rs` для Android убраны десктопные `mpv`/`ffmpeg`/`ytdlp`/`gallerydl`.
  - **Linux:** убрано копирование непереносимого системного `/usr/bin/mpv`, добавлена обязательная проверка `TorrServer-linux-amd64`.
  - **Кэш сайдкаров:** на всех 4 платформах введена автоматическая еженедельная ротация ключа (`YYYY-Www`) и ручной флаг `refresh_sidecars`.
- **Чистка и полировка таблиц (`src/types/argus.ts`, `tableCellValue.ts`, `UnifiedTableV2.tsx`, `TableCellRenderer.tsx`, `RightInspector.tsx`, `App.tsx`):**
  - Убраны выдуманные значения необязательных столбцов (`duration`, `country`, `genre`, `age_rating`, `season_episodes`, `audio_tracks`, `subtitles`, `video_codec`, `video_bitrate`, `bpm`, `music_key`, `mood`, `curator`, `completed_count`, `ram`, `devices`, `has_cover`, `finished_at`) и жёстко зашитый IP `192.168.1.24` (для `lan_url` теперь подставляется живой `lanBaseUrl`).
  - Типизированы `seeds_updated_at` и `finished_at` в `MediaRow` (убраны приведения типов); автоширина `title` учитывает размер постера и ручку перетаскивания; сохранён исходный индекс при сортировке по `track_no`; добавлена кнопка «Сбросить фильтры» в пустом состоянии таблицы.
- **Быстрый CI pre-check (`.github/workflows/ci-check.yml`):**
  - Добавлен лёгкий workflow на push/PR: `tsc --noEmit`, `npm run build`, `bash -n`, `python3 -m py_compile` и `cargo check`.
- **Версия (`1.5.17 → 1.5.18`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.17] - 2026-12-25
- **Хот-апдейт CLI-движков `yt-dlp` и `gallery-dl` (вариант A — `sidecars_update.rs`, `commands_libreget.rs`, `libregetBridge.ts`, `LibreGetView.tsx`):**
  - Добавлена проверка локальной версии (`--version`) против последнего релиза GitHub (`libreget_check_tool_update`) и атомарное обновление бинарников в `UserData/Bin/` (временный файл `.tmp` → `chmod +x` → `rename`) прямо из верхней панели LibreGet.
  - В `libreget_probe.rs` исправлена загрузка Linux `gallery-dl.bin` на macOS (теперь скачивается pure-Python zipapp `gallery-dl`), а для Linux выбран автономный `yt-dlp_linux`.
- **Отказоустойчивый Hum (`hum_ytm.rs`):**
  - При ошибке поиска через InnerTube `hum_search` автоматически переключается на обновляемый бинарник `yt-dlp` (`proxy_used: "yt-dlp (резерв)"`).
- **Строгие проверки сайдкаров в CI (`build-tauri.yml`, `.github/scripts/bundle_sidecars_linux.sh`):**
  - Windows Full/Lite теперь гарантированно падают, если отсутствует любой из 7 базовых бинарников (`TorrServer-windows-amd64.exe`, `mpv.exe`, `rqbit.exe`, `amnezia-box.exe`, `gallery-dl.exe`, `yt-dlp.exe`, `ffmpeg.exe`).
  - macOS и Linux требуют обязательного наличия `amnezia-box`, `gallery-dl` и `yt-dlp`; для Android добавлено явное уведомление о том, что `yt-dlp`/`gallery-dl` требуют Python-рантайм.
- **Полировка таблицы и инспектора (`TableCellRenderer.tsx`, `RightInspector.tsx`):**
  - Непроверенные `0/0` пиры отображаются как `—` (единообразно с `Сиды`); вкладка `Файлы` не показывает ложные `(0)` для раздач, чей список файлов ещё не подгружен из MatriX.
- **Версия (`1.5.16 → 1.5.17`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.16] - 2026-12-25
- **«Моя волна» — индикация загрузки, autoplay и быстрый резолв (`useMusicDeck.ts`, `MusicDeckBar.tsx`, `music_stream_proxy.rs`, `App.tsx`):**
  - Добавлен статус `isResolving` («Загрузка…» и индикатор на кнопке Play), синхронная разблокировка HTML5 `<audio>` внутри клика пользователя (устраняет блокировку `NotAllowedError` в WebView2/WKWebView/Android), явное логирование `togglePlay`/`stop` и автозапуск подбора волны при нажатии Play на пустом списке.
  - В `music_stream_proxy.rs` расширен `prefer_direct_first` (`dzcdn.net`, `audius.co`, `sndcdn`, `soundcloud`, `archive.org`), чтобы неработающий AWG-прокси не тормозил старт трека DNS-таймаутами по 10 с.
- **Таблица «Раздачи», инспектор и точность метаданных (`App.tsx`, `ReleasesControlBar.tsx`, `TableCellRenderer.tsx`, `RightInspector.tsx`, `UnifiedHeader.tsx`, `metadata_cascade.rs`):**
  - Живые строки MatriX теперь автоматически получают реальное название плейлиста(ов) из `playlistsState.links` вместо `—`.
  - Добавлена кнопка-переключатель **`Только SQLite (N)` / `Скрыты SQLite (N)`**, чтобы расхождение счётчиков `MatriX` и плейлиста SQLite было наглядным и управляемым.
  - Для заглушек `PL` вместо `0 · —` отображается `Нет в MatriX · SQLite`; в инспекторе `GB`/`MB` приведены к `ГБ`/`МБ`; убрана техническая подпись `Ряд 3`.
  - В `metadata_cascade.rs` добавлен фильтр RuWikipedia по кино-ключевым словам (исключает статьи вроде астрономической «Девятой планеты» и `disambiguation`) и фильтр IMDb Suggest (только `tt*` тайтлы без логотипов/заглушек вроде IMDb Logo на «Best Of»).
- **Кроссплатформенная упаковка бинарников (`build-tauri.yml`, `.github/scripts/bundle_sidecars_linux.sh`):**
  - На **macOS** исправлен баг со скачиванием Linux `gallery-dl.bin`; подключён готовый `.github/scripts/bundle_sidecars_macos.py` (`TorrServer`, `rqbit`, `wireproxy`, `tor`, `lyrebird`, `yt-dlp`, `asrx-p2p`, `ffmpeg` и pure-Python `gallery-dl` zipapp).
  - На **Linux** добавлен `.github/scripts/bundle_sidecars_linux.sh` (все бинарники: `amnezia-box`, `TorrServer`, `rqbit`, `aria2c`, `ffmpeg`, `yt-dlp`, `gallery-dl`, `tor`, `lyrebird`, `asrx-p2p`, `mpv`).
  - Для всех 4 платформ добавлены таблицы `[OK]/[MISSING]` в `GITHUB_STEP_SUMMARY`; обновлены ключи кэшей (`v2`); на Windows добавлена строгая проверка наличия `amnezia-box.exe` и `TorrServer-windows-amd64.exe`.
- **Версия (`1.5.15 → 1.5.16`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.15] - 2026-12-25
- **Единый «Реальный монитор» до 10 000 событий с сохранением на диск (`activity_store.rs`, `activity.rs`, `commands_activity.rs`, `mockBackend.ts`, `tauriBridge.ts`):**
  - Буфер увеличен с `300` до **`10 000` событий** с персистентным журналом `UserData/Logs/activity-ring.jsonl` (загрузка при старте, автоуплотнение > 12 МБ), ротацией `torrserver-ui.log` (> 8 МБ → `torrserver-ui.prev.log`) и монотонными уникальными ID (устранена перезапись событий внутри одной миллисекунды).
  - Добавлена автоматическая санитизация секретов (`PrivateKey`, `PreSharedKey`, пароли, cookies, токены, `Authorization`, длинные `vpn://`/`vless://`/`vmess://`/`trojan://`/`ss://`/`hy2://` URI).
- **Сквозное логирование всех модулей и действий пользователя (`commands_modules_ext.rs`, `commands_rest.rs`, `commands_libreget.rs`, `commands_hum.rs`, `commands_music.rs`, `src/utils/activityLogger.ts`, `useMusicDeck.ts`, `useHumPlayer.ts`):**
  - Подключены все ранее молчавшие команды VPN/Tor (вкл. зеркалирование хвостов `amnezia-box-check.log` и `tor.log`, `NEWNYM`, импорт/удаление профилей, проверку внешнего IP), LibreGet (анализ, поиск, загрузка, пауза, повтор, удаление, cookies без значений, мост браузера), Hum (подборка, поиск, радио, резолв, `mpv`), Музыки (чарты, поиск, резолв) и `mpv_launch_ipc`.
  - На фронтенде добавлен глобальный перехват кликов по кнопкам/элементам UI, `window.onerror`, `unhandledrejection`, ошибок `<audio>`/`<video>`, а также трассировка `Play`/паузы/ошибок/откатов `mpv → WebAudio`.
- **«Диагностика» и выгрузка одного файла (`DiagnosticsPanel.tsx`, `ActivityTracePopover.tsx`, `AGENTS.md`):**
  - Добавлена кнопка **«Единый лог (.txt)»** (`export_unified_log_bundle`): один файл включает метрики CPU/RAM, автопроверку, все до 10 000 событий монитора и хвосты `amnezia-box-check.log`, `amnezia-box.log`, `tor.log`, `crash.log`, `torrserver-ui.log`.
  - Добавлены вкладки просмотра всех лог-источников прямо в «Диагностике» и порционный DOM-рендер (по 250 строк с кнопками «Показать ещё / Все») для мгновенной работы даже при 10 000 событий.
  - В `AGENTS.md` зафиксировано **Правило 10** — обязательное логирование всех существующих и будущих функций/кнопок.
- **Версия (`1.5.14 → 1.5.15`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.14] - 2026-12-25
- **Исправление молчаливого отката `amnezia-box` на обычный WireGuard (`amnezia_box_config.rs`, `commands_modules_ext.rs`):**
  - **Запрет сброса обфускации AWG:** профили с параметрами AmneziaWG (`jc`/`jmin`/`jmax`/`s1..s4`/`h1..h4`/`i1..i5`) больше **не откатываются** молча к голому `endpoint/wireguard` (который приводил к 10-секундным таймаутам DNS `1.1.1.1:443`).
  - **Прогрессивная проверка AWG-схем и лог `stderr`:** `validate_with_binary` перехватывает `stdout`/`stderr` команды `amnezia-box check -c` и пишет отчёт в `UserData/vpn/amnezia-box-check.log` (отображается в «Показать лог» вместе с `amnezia-box.log`). Добавлены кандидаты `full`, `full (h=str)`, `v1`, `v1 (h=str)`, `wireguard+awg` и `outbound:awg`.
- **Полноценный запуск, логирование и управление Tor (`tor_config.rs`, `process_mgr.rs`, `boot.rs`, `vpn_check.rs`, `commands_modules_ext.rs`, `VpnTorSettingsPanel.tsx`):**
  - **Безопасный `torrc`:** пути `DataDirectory` и `ClientTransportPlugin ... exec` нормализуются (`/` вместо `\`) и заключаются в кавычки (защита от пробелов в путях Windows), добавлен `CookieAuthentication 1` и проверка наличия `lyrebird` для мостов.
  - **Лог `UserData/tor/tor.log` и проверка старта:** `stdout`/`stderr` больше не выбрасываются в `Stdio::null()`; `verify_tor_child` возвращает реальную ошибку запуска, а `boot.rs` пишет результат в журнал событий.
  - **IPC и UI:** добавлены `vpn_start_tor`, `vpn_stop_tor`, `vpn_tor_newnym` (настоящий `SIGNAL NEWNYM` через ControlPort) и `read_tor_log_tail`; в `VpnTorSettingsPanel.tsx` появились кнопки «Запустить Tor», «Стоп», «Новая цепочка» и просмотр `tor.log`.
  - **Исправление `vpn_check.rs`:** проверка Tor использует таймаут 22 с и корректное имя сервиса (`Tor`, а не `amnezia-box`).
- **Отказоустойчивое автообновление GitHub (`updater_net.rs`, `updater.rs`, `commands_system.rs`, `AboutUpdatesPanel.tsx`):**
  - **Автоповтор через локальный прокси и `releases.atom`:** при сбое прямого запроса к `api.github.com` (таймаут, блокировка, HTTP 403/429/5xx) выполняется повтор через активный `amnezia-box`/`Tor`, а затем — резервный разбор `releases.atom` с прямой ссылкой на архив релиза.
  - **Явные ошибки вместо скрытого бейджа:** в карточке обновлений отображается точный текст ошибки (`HTTP 403`, `404`, некорректный JSON, сеть) вместо общего «Ошибка сети», добавлена поддержка `tauri-windows-x64-lite.zip`.
- **Версия (`1.5.13 → 1.5.14`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.13] - 2026-12-25
- **Встроенный `gallery-dl` (и `yt-dlp`) во все платформы CI и поиск медиа в LibreGet (`build-tauri.yml`, `libreget_search.rs`, `LibreGetView.tsx`).**

## [1.5.12] - 2026-12-24
- **Исправление автозапуска `amnezia-box`, добавление кнопки запуска и диагностика статуса (ADR-129, `commands_modules_ext.rs`, `vpn_check.rs`, `VpnTorSettingsPanel.tsx`, `modulesExtBridge.ts`, `lib.rs`):**
  - **Автозапуск при переключении режима и импорте (`commands_modules_ext.rs`):** в `save_vpn_config` исправлена ветка запуска — при переключении режима с «Выкл» на «Авто» или «Всегда» процесс `amnezia_box` теперь гарантированно стартует (ранее выполнялся только перезапуск, если процесс уже работал). При импорте профиля в `import_vpn_profile_text` также происходит автоматический старт туннеля, если режим работы активен.
  - **Кнопка ручного запуска и команды IPC (`vpn_start_amnezia_box`, `vpn_stop_amnezia_box`):** в панель «Настройки → VPN / Tor» добавлена кнопка «Запустить / Перезапустить» для ручного поднятия туннеля с выводом PID и текста ошибки при сбое.
  - **Информативная диагностика («Проверить IP»):** вместо непонятной ошибки о закрытом порте интерфейс теперь сообщает точную причину — отсутствие импортированных профилей, выключенный тумблер или ошибку прав доступа для TUN-режима.
- **Версия (`1.5.11 → 1.5.12`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.11] - 2026-12-24
- **Полноценная облачная синхронизация WebDAV между платформами (Windows x64 / Android / Linux / macOS) (ADR-128, `webdav_db.rs`, `webdav_sync.rs`, `webdav_worker.rs`, `commands_rest.rs`, `boot.rs`, `lib.rs`, `WebDavSyncPanel.tsx`, `parityBridge.ts`, `stage3.ts`):**
  - **Транзакционный экспорт и слияние SQLite WAL (`webdav_db.rs`, `webdav_sync.rs`):** перед выгрузкой в WebDAV состояние базы данных (`playlists`, `playlist_torrents`, `music_custom_playlists`, `music_custom_playlist_tracks`, `asrx_media_state`, `asrx_hum_likes`) сериализуется в переносимый JSON-пакет `playlists_sync.json`; при загрузке данные безопасно объединяются через транзакционный `ON CONFLICT` по метке времени `updated_at` и ревизии без повреждения WAL и блокировок SQLite.
  - **Изоляция и защита системных путей (`sanitize_device_settings`):** при синхронизации `settings.json` и `downloads_settings.json` локальные системные пути (`downloads_dir`, `custom_downloads_dir` и `device_local`) сохраняются изолированными, исключая порчу путей файловой системы между разными ОС (например, Windows `D:\Downloads` против Android `/storage/emulated/0/Download` или Linux `/home/...`).
  - **Монотонные ревизии и фоновый планировщик (`webdav_sync.rs`, `webdav_worker.rs`):** манифест `sync_manifest.json` хранит целочисленную ревизию, ОС платформы и временную метку; фоновый воркер опрашивает сервер по расписанию (`5m`, `15m`, `30m`, `1h`, `startup`), автоматически загружает новые изменения при `remote_rev > local_rev` и отправляет событие `asrx://webdav-synced` в UI.
  - **Обновление интерфейса (`WebDavSyncPanel.tsx`):** добавлены кнопка «Сверить ревизию» с немедленной обратной связью по серверной и локальной версии, сохранение расписания в бэкенд, детальные счётчики слияния (плейлисты, связи, заметки) и живое обновление статуса.
- **Версия (`1.5.10 → 1.5.11`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.10] - 2026-12-24
- **Исправление вызова `std::process::Command` в `commands_libreget.rs` на десктопных платформах (ADR-127):**
  - **Устранение ошибки `E0433 (undeclared type Command)`:** в функции открытия папок `open_path_in_os` тип `Command` явно квалифицирован как `std::process::Command` внутри ветки `#[cfg(not(target_os = "android"))]`, что восстанавливает компиляцию на Windows, macOS и Linux без вызова предупреждений об неиспользуемом импорте на Android.
- **Версия (`1.5.9 → 1.5.10`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.9] - 2026-12-24
- **Исправление компиляции фонового автозапуска `amnezia-box` и очистка предупреждений компилятора (`boot.rs`, `commands_hum.rs`, `commands_libreget.rs`, `lib.rs`, `commands.rs`):**
  - **Устранение ошибки `E0308 (mismatched types)`:** в `boot.rs` результат `match worker_backend.process_mgr.start(...)` присвоен в `let _ = ...;` (ранее неблокирующий `match` без точки с запятой возвращал `TauriActivityEvent` в теле `if`, блокируя компиляцию в GitHub Actions CI).
  - **Устранение предупреждений неиспользуемых импортов/переменных:** удалены `std::time::Duration` в `commands_hum.rs` и `std::process::Command` в `commands_libreget.rs`, импорт `tauri::Emitter` в `lib.rs` ограничен `#[cfg(desktop)]` (устраняя предупреждение на Android), а в `commands.rs` добавлен `let _ = title;` для не-десктопных платформ.
- **Версия (`1.5.8 → 1.5.9`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.8] - 2026-12-24
- **Переход на встроенный мультипротокольный VPN-движок `amnezia-box` (`sing-box + with_awg`, полная замена `wireproxy`) на всех платформах (ADR-125, `vpn_types.rs`, `vpn.rs`, `vpn_parsers.rs`, `amnezia_box_config.rs`, `awg_config.rs`, `sidecars.rs`, `process_mgr.rs`, `boot.rs`, `os_utils.rs`, `commands_modules_ext.rs`, `lib.rs`, `VpnTorSettingsPanel.tsx`, `build_amnezia_box.sh`, `build-tauri.yml`):**
  - **Универсальный парсер профилей (`vpn_parsers.rs`, `awg_config.rs`):** единый импорт конфигов из **AWG / WireGuard `.conf`**, **`vpn://`** (включая `AmneziaWG` / `WireGuard`, `Xray / VLESS` и готовый `sing-box` JSON), прямых URI **`vless://`** (Reality/TLS/WS/gRPC/HTTPUpgrade), **`vmess://`**, **`trojan://`**, **`ss://`**, **`hy2://` / `hysteria2://`** и готового **`sing-box` JSON** с нормализацией заголовков (`VLESS`, `VMESS`, `TROJAN`, `HY2`, `SS`, `WG`, `AWG`, `JSON`).
  - **Полная маршрутизация и Split-Tunneling (`amnezia_box_config.rs`, `os_utils.rs`, `process_mgr.rs`, `lib.rs`, `VpnTorSettingsPanel.tsx`):**
    - По умолчанию работает локальный **`mixed` (SOCKS5h + HTTP CONNECT)** на `127.0.0.1:10808` без прав администратора.
    - Опциональные режимы: **Системный прокси ОС** (WinINET / macOS `networksetup` / GNOME `gsettings` с обходом LAN и автоматической очисткой при остановке VPN и выходе из приложения) и **TUN-интерфейс** (`mixed`/`system`/`gvisor`, `strict_route`).
    - Правила трафика: **Весь трафик**, **Обход РФ и LAN** (встроенные списки `ru`/`.рф`/`geoip-ru` + RFC1918), **Только по списку** (`proxy_domains`), ручные списки `proxy_domains` и `direct_domains`, выбор DNS (**DoH 1.1.1.1 / 8.8.8.8**, **UDP** или **Системный**), DoH-резолв `Endpoint` и автоподбор схемы AWG при проверке конфига `amnezia-box check -c`.
  - **Сборка и упаковка для всех 4 платформ (`build_amnezia_box.sh`, `bundle_sidecars_android.sh`, `build-tauri.yml`):** на каждом push `amnezia-box` компилируется с Go `1.25` и тегами `with_gvisor,with_quic,with_dhcp,with_wireguard,with_utls,with_clash_api,with_tailscale,with_awg` для Windows x64 (`portable.zip` + `lite.zip`), Android `arm64-v8a` (`libamneziabox.so`), macOS Universal (`lipo` в `.dmg`) и Linux x64 (`.AppImage`).
- **Версия (`1.5.7 → 1.5.8`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent`, благодарностях Open Source и fallback-значениях UI.

## [1.5.7] - 2026-12-24
- **Тихий автозапуск Windows в трей, рабочий AmneziaWG при старте и проксирование потоков «Моей волны» (ADR-124, `awg_config.rs`, `boot.rs`, `music_stream_proxy.rs`, `hum_audio_proxy.rs`, `music_resolve.rs`, `process_mgr.rs`, `lib.rs`, `commands.rs`, `commands_music.rs`, `commands_modules_ext.rs`, `tauri.conf.json`, `useMusicDeck.ts`, `modulesExtBridge.ts`, `App.tsx`):**
  - **Автозапуск в трей без всплытия окна (`--minimized` / `-m` / `--tray`):** в `tauri.conf.json` главное окно создаётся скрытым (`"visible": false`) и показывается в `lib.rs` только при обычном запуске; при старте с `--minimized` (из `HKCU\...\Run`) окно остаётся в трее, заставка `SplashScreen` пропускается, а `finish_splash_transition` не выводит окно на экран.
  - **Полноценный AmneziaWG `wireproxy` и автостарт служб (`awg_config.rs`, `boot.rs`, `process_mgr.rs`, `commands_modules_ext.rs`):** перенесены декодирование `vpn://...` (Qt qCompress + zlib + JSON) и DoH-резолв `Endpoint` (`1.1.1.1`/`1.0.0.1`/`dns.google`), генерация `UserData/vpn/active_awg.conf` с `[Socks5] BindAddress = 127.0.0.1:<порт>`, запись `awg-proxy.log` и проверка быстрого старта; при запуске приложения в фоне автоматически поднимаются **MatriX**, **Lampa LAN Bridge + DLNA**, **AmneziaWG (`wireproxy`)** (если режим ≠ `Выкл` и есть конфиги) и **Tor** (если включён), а смена профиля/режима в настройках мгновенно перезапускает или останавливает туннель.
  - **«Моя волна» Play через локальный аудиопрокси и автоподбор (`music_stream_proxy.rs`, `hum_audio_proxy.rs`, `music_resolve.rs`, `commands_music.rs`, `useMusicDeck.ts`, `modulesExtBridge.ts`):** все внешние `http(s)://` потоки (`Hitmotop`, `Sefon`, `Drivemusic`, `SoundCloud`, `Archive`, `Audius`, `Deezer`, `iTunes`, `yt-dlp`) теперь проверяются пробой `Range: bytes=0-2047` (с нужными `Referer`/`User-Agent`, маршрутизацией через Прямое/AWG/Tor и отсечением HTML/`.m3u8`/403) и отдаются через локальный релей `127.0.0.1:<port>/hum/<token>`; если исходная ссылка трека пустая (Apple RSS) или мертва, `resolve_music_track_with_fallback` автоматически находит рабочий поток через YouTube Music / 9 провайдеров / iTunes RU как при клике по строке, так и с кнопки Play в нижней панели `MusicDeckBar`.
- **Версия (`1.5.6 → 1.5.7`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.6] - 2026-12-24
- **Исправление воспроизведения Hum / «Моя волна» и дизайна вкладок Hum / LibreGet (ADR-123, `hum_audio_proxy.rs`, `hum_stream.rs`, `hum_types.rs`, `hum_ytm.rs`, `hum_ytm_parse.rs`, `mpv_ipc.rs`, `music_resolve.rs`, `commands_hum.rs`, `commands_music.rs`, `useHumPlayer.ts`, `useMusicDeck.ts`, `HumView.tsx`, `HumLyricsPanel.tsx`, `LibreGetView.tsx`):**
  - **Локальный HTTP Range-прокси и проверка потоков (`hum_audio_proxy.rs`, `hum_stream.rs`, `music_resolve.rs`):** поднят ленивый loopback HTTP-сервер `127.0.0.1:<port>/hum/<token>` с поддержкой `206 Partial Content`, `Accept-Ranges: bytes` и маршрутизацией через активный **AmneziaWG / Tor** `Client` с точным `User-Agent`. Перед выдачей URL выполняется проба `Range: bytes=0-2047` (отсекает YouTube `403` / HTML-заглушки и запускает fallback `ANDROID_VR` → `TVHTML5_SIMPLY_EMBEDDED_PLAYER` → `IOS` → `yt-dlp --proxy`), а `duration_sec` прокидывается в плеер и очередь.
  - **Надёжность `mpv.exe` IPC и автооткат на `WebAudio` (`mpv_ipc.rs`, `useHumPlayer.ts`):** для headless `mpv` добавлены `--ytdl=no`, `--cache=yes`, `--demuxer-max-bytes=24M`, `--network-timeout=15` и ожидание готовности named pipe/socket; `hum_mpv_status` учитывает `idle-active` и `buffering`. Если `mpv` не найден, завис в `idle-active` или не начал играть за `4.5 с`, `useHumPlayer` автоматически переключается на `WebAudio`.
  - **Парсер InnerTube (`hum_ytm_parse.rs`):** исправлено чтение обложек альбомов (`thumbnailRenderer.musicThumbnailRenderer` и `croppedSquareThumbnailRenderer`), склейка со-исполнителей через `, `, фильтрация счётчиков просмотров/прослушиваний (`"1,4 млн просмотров"`) и мусорных разделителей (`"и"`) из колонки альбома и запросов LRCLIB.
  - **Дизайн Argus для `HumView.tsx` и `LibreGetView.tsx`:** заменены неработающие `.btn`/`.btn-xs`/`.inp` на `.argus-btn`/`.argus-btn xs`/`.argus-inp` (исправлена вертикальная «лесенка» иконки над текстом кнопок и невидимая рамка поиска), выровнена иконка лупы в `.search-box`, добавлены обложки альбомов с заглушкой `disc`, заголовок колонок таблицы, живое отображение длительности активного трека и статус подключения потока.
- **Версия (`1.5.5 → 1.5.6`):** синхронно повышена на `+0.01` во всех манифестах Tauri v2, `User-Agent` и fallback-значениях UI.

## [1.5.5] - 2026-12-24
- **Встроенный универсальный загрузчик LibreGet выше «Сообщество» (ADR-122, `libreget_types.rs`, `db_libreget.rs`, `libreget_probe.rs`, `libreget_runner.rs`, `libreget_runner_args.rs`, `libreget_bridge.rs`, `commands_libreget.rs`, `LibreGetView.tsx`, `libregetBridge.ts`, `libreget.ts`, `App.tsx`):**
  - **Навигация и единый UI Argus:** вкладка **«LibreGet»** размещена непосредственно над «Сообщество» (`NAV_ITEMS`, `TabId = 'libreget'`); интерфейс выполнен на палитре Argus Graphite с ленивой загрузкой (`React.lazy`), проверкой инструментов (`yt-dlp`, `gallery-dl`, `ffmpeg`) и установкой недостающих модулей в 1 клик.
  - **Анализ форматов, галереи и прокси AWG/Tor:** бесключевой анализ (`yt-dlp --dump-single-json` и `gallery-dl --dump-json`) с выбором точного `format_id` (4K/1080p/720p/MP3/M4A/Opus/Галерея), вшиванием субтитров/обложек, маршрутизацией через активные SOCKS5-прокси AmneziaWG/Tor и сохранением очереди + архива дедупликации в SQLite (`asrx_libreget_tasks`, `asrx_libreget_archive`).
  - **Полная браузерная интеграция и Cookies:** локальный HTTP loopback-мост `127.0.0.1:18765` (CORS + Private Network Access, перехват URL и `.m3u8`/`.mpd`/`.mp4` потоков), экспорт готового Manifest V3 расширения в `UserData/modules/libreget-extension/` (Chrome/Edge/Яндекс/Firefox), инъекция плавающей кнопки **`⬇ В LibreGet`** во встроенный WebView-браузер (`asrx-browser` в `commands.rs`) и импорт Netscape / Cookie-заголовков по доменам (`UserData/libreget/cookies/`).
  - **Упаковка `gallery-dl` в CI и интеграция с Lampa ТВ / DLNA / `mpv`:** `gallery-dl` включён в `sidecars.rs`, `build-tauri.yml`, `bundle_sidecars_win.ps1` и `bundle_sidecars_macos.py`; готовые загрузки из `UserData/Downloads/LibreGet/` автоматически индексируются в `/all.m3u`, `/offline.m3u`, `/msx/offline.json` и UPnP/DLNA MediaServer (`lan_bridge_http.rs`), запускаются во встроенном `mpv` и транслируются кнопкой **«На ТВ»** (включая ремукс для старых Samsung и Philips).
- **Версия (`1.5.4 → 1.5.5`):** синхронно обновлена во всех файлах Tauri v2, `User-Agent`, логах и UI-фоллбеках; добавлены благодарности `LibreGet (OpenSelena)` и `gallery-dl (mikf)` в «О программе → Open Source».

## [1.5.4] - 2026-12-24
- **Полноценный DLNA / UPnP для 10-летних ТВ Samsung (Orsay/Tizen) и Philips (NetTV/Saphi/Android) на Windows и macOS (ADR-121, `net_lan.rs`, `dlna_server.rs`, `dlna_cast.rs`, `lan_bridge_http.rs`, `lan_bridge.rs`, `tv_remux.rs`, `sidecars.rs`, `Info.plist`, `commands_tv.rs`, `commands_modules.rs`, `commands_system.rs`, `lib.rs`, `DownloadsLampaPanel.tsx`, `DownloadsInspectorTabs.tsx`, `App.tsx`):**
  - **UPnP MediaServer (`DMS-1.50`) и SSDP `:1900`:** поднят полноценный UPnP/DLNA MediaServer (`/dlna/device.xml`, `/dlna/cds.xml`, `/dlna/cms.xml`, `ContentDirectory:1`, `ConnectionManager:1`) с ответчиком `M-SEARCH`, периодическими `NOTIFY ssdp:alive` и `ssdp:byebye`, отдачей «На диске (Офлайн)», «Библиотека MatriX» и сериалов по LAN HTTP (вместо битых `file://` и `127.0.0.1`), а также автозапуском моста при старте приложения.
  - **Мульти-NIC SSDP и macOS совместимость (`socket2 = "0.5"`, `Info.plist`, `sidecars.rs`):** физические LAN IPv4 (`192.168.*`/`10.*`) отделяются от VPN-туннелей (`utun`/`wintun`/`vEthernet`), SSDP-сокет с `SO_REUSEADDR`/`SO_REUSEPORT` рассылает и принимает multicast по всем физическим интерфейсам; добавлен `src-tauri/Info.plist` (`NSLocalNetworkUsageDescription` + `_upnp._tcp`/`_dlna._tcp`/`_http._tcp`) и поиск `ffmpeg`/`TorrServer-darwin-amd64` в `/opt/homebrew/bin`, `/usr/local/bin` и `.app/Contents/Resources`.
  - **Прямое проксирование `206 Partial Content` без `302` и фолбэк MPEG-TS:** удалён `HTTP 302` на `127.0.0.1` — мост напрямую проксирует поток MatriX с передачей `Range` и заголовков `contentFeatures.dlna.org`/`transferMode.dlna.org`; добавлен `DIDL-Lite` с `protocolInfo`, сброс `Stop` для Philips `:49153`, автооткат на `/tv-remux/stream.ts` (MPEG-TS + AAC) при кодеках `714`/`716`/`704` и настройка **«Совместимость старых ТВ (Samsung / Philips)»** + сохранение выбранного ТВ.
- **Глобальный поиск по всем 15 разделам настроек (`settingsSearchIndex.ts`, `SettingsView.tsx`, `argus-layout.css`):** поиск в «Настройки» (`Ctrl+F`) теперь ищет сразу по всем 15 вкладкам, показывает количество совпадений на каждой вкладке, группирует результаты и по клику переходит в нужный раздел с плавной прокруткой и подсветкой строки.
- **Версия (`1.5.3 → 1.5.4`):** синхронно обновлена во всех файлах Tauri v2, `User-Agent`, логах и UI-фоллбеках.

## [1.5.3] - 2026-12-24
- **Встроенный YouTube Music плеер Hum (ниже «Моя волна», ADR-120, `hum_ytm.rs`, `hum_lyrics.rs`, `db_hum.rs`, `commands_hum.rs`, `mpv_ipc.rs`, `useHumPlayer.ts`, `HumView.tsx`, `HumLyricsPanel.tsx`):**
  - **Навигация и дизайн Argus:** добавлена вкладка **«Hum»** сразу под «Моя волна» (`NAV_ITEMS`, `TabId = 'hum'`); интерфейс выполнен в стиле Argus Graphite с раздельными видами (*Подборка*, *Поиск*, *Обзор альбомов/артистов/плейлистов*, *Очередь*, *Медиатека*), док-баром воспроизведения и боковой панелью синхронизированных текстов.
  - **InnerTube + прокси AWG/Tor + Prefetching:** нативный поиск `WEB_REMIX` (*Песни / Альбомы / Артисты / Плейлисты*), подборка дня (`FEmusic_explore`), просмотр альбомов/артистов/плейлистов, бесконечное радио (`next` `RDAMVM*` с автодозагрузкой в очередь), быстрый бесключевой резолв потока (`ANDROID_VR` / `IOS` + fallback на `yt-dlp.exe --proxy`) с маршрутизацией через активные AWG/Tor SOCKS5-прокси и фоновой предзагрузкой следующего трека.
  - **Тексты LRCLIB и двойной аудиотранспорт:** загрузка синхронизированных (`.lrc`) и обычных текстов с `lrclib.net` с кешированием в `UserData/cache/hum_lyrics/`, кликом по строке для перемотки, аппаратные медиа-клавиши `MediaSession`, ReplayGain-нормализация, таймер сна с затуханием, переключение движка между `WebAudio` и фоновым `mpv.exe` по отдельному IPC-каналу `asrx-hum-mpv`, сохранение лайков и истории в SQLite (`asrx_hum_likes`, `asrx_hum_history`) и офлайн-сохранение треков в `UserData/Downloads/Music/`.
  - **Лицензия и версия (`1.5.2 → 1.5.3`):** лицензия `src-tauri/Cargo.toml` переведена на `GPL-3.0-or-later`, добавлены благодарности `melihgurlek/hum` и `LRCLIB` в «О программе → Open Source».

## [1.5.2] - 2026-12-24
- **Обязательное повышение версии на `+0.01` при каждом push (ADR-119, `AGENTS.md` п. 9, `build-tauri.yml`):** правило синхронного повышения patch-версии (`1.5.1 → 1.5.2 → ...`) закреплено в регламенте `AGENTS.md` со списком всех файлов версии Tauri v2; `.github/workflows/build-tauri.yml` теперь динамически читает `version` из `src-tauri/tauri.conf.json` для формирования тега `v<version>-tauri.<run_number>`. Версия повышена с `1.5.1` до `1.5.2` во всех конфигах и fallback-значениях UI.

## [1.5.1] - 2026-12-24
- **Проверка и усиление автообновлений из каждого GitHub push (ADR-118, `build.rs`, `updater.rs`, `commands.rs`, `commands_system.rs`, `stage3.ts`, `argus.ts`, `AboutUpdatesPanel.tsx`, `App.tsx`):** подтверждена полная цепочка `push` → `build-tauri.yml` (`v1.5.1-tauri.<run_number>`, `checksums.txt`, `portable.zip`/`lite.zip`/`.exe`/`.apk`) → `updater.rs` (репозиторий `sasha89sp/TorrServerUI`, `User-Agent`, проверка SHA-256, бэкап профиля, сохранение `UserData/`, горячая замена `.exe`); добавлен `cargo:rerun-if-env-changed=ASRX_BUILD_NUMBER` в `build.rs` против устаревшего номера сборки из кеша CI, увеличена выборка релизов `per_page=20 → 50`, добавлен фильтр `.apk` для Android; номер сборки (`build_number`) теперь выводится в «О программе → Обзор и обновления», статус-баре (`v1.5.1 (#N)`) и журнале активности.
- **Фикс оценок Кинопоиска / IMDb и воспроизведения / поиска музыки (ADR-117, `metadata_ratings.rs`, `commands_metadata.rs`, `commands_music.rs`, `modulesExtBridge.ts`, `useMusicDeck.ts`, `RightInspector.tsx`, `App.tsx`):**
  - **Оценки КП и IMDb:** добавлен бесключевой резолвер `src-tauri/src/backend/metadata_ratings.rs` (`Wikidata P2603/P345` → `rating.kinopoisk.ru/{kp_id}.xml` → `v3.sg.media-imdb.com/suggestion` → Stremio Cinemeta `imdbRating`) с отдельным кешем `UserData/cache/ratings/` (14 дн. / 24 ч, не перекрывается пустыми постерами); подключён в `resolve_media_metadata` и `test_metadata_lookup`; фоновая догрузка в `App.tsx` теперь запрашивает рейтинги даже если `poster_url` уже есть; `RightInspector.tsx` пробрасывает полученные `poster_url`/`kp`/`imdb`/`year` во все списки таблиц и исправляет `<UiBadge tone="default">`.
  - **Музыка («Моя волна»):** добавлен отсутствовавший импорт `isTauriRuntime` в `modulesExtBridge.ts` (устранён `ReferenceError` в чартах, поиске, пересборке волны, резолве и офлайн-сохранении); из `useMusicDeck.ts` убрана CORS-ловушка `crossOrigin='anonymous'` + `createMediaElementSource` (переход на прямое HTML5 `<audio>` с ReplayGain и плавным JS Crossfade, защита от устаревшего `resolvedUrl` и тост при ошибке потока); `fetch_charts_with_fallback` откатывается на 9 провайдеров / iTunes RU, если в чарте нет играбельных `stream_url`; в `App.tsx` добавлены повтор автозагрузки при возврате на пустую вкладку и автопоиск потока в `handlePlayRow`.
- **Оптимизация ОЗУ, размера сборки, On-Demand `rqbit`, честный `Private Bytes` и code-splitting (ADR-116):** удалено ~60 МБ неиспользуемых ассетов (включая `public/assets/aistudio/` 57 МБ, 176 скриншотов чата) с защитой в `.gitignore`, `vite.config.ts` и `build-tauri.yml`; отдельное окно заставки `splash` WebView2 объединено с `main` (`visible: true`, оверлей `SplashScreen`); `rqbit` переведён в строгий On-Demand (без автостарта и пробуждения из `rqbit_list_torrents`, автостоп через 10 мин простоя); снижен дефолт `MatriX` `cache_size_mb` (`128 → 64 МБ`) и добавлен `GOMEMLIMIT` к `GOGC=50`; релизный профиль `src-tauri/Cargo.toml` переведён на `opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`; в «Диагностике» добавлено реальное измерение `Private Bytes` (Windows `PROCESS_MEMORY_COUNTERS_EX`) рядом с `WS МБ`; удалены неиспользуемые npm-зависимости (`@google/genai`, `express`, `dotenv`, `motion`, `@types/express`); в CI добавлен компактный архив `AsrX-tauri-windows-x64-lite.zip` рядом с полным portable ZIP; внедрён code-splitting (`React.lazy` + `Suspense`) для тяжёлых экранов/модалок в `App.tsx` и 13 подпанелей `SettingsView.tsx`.
- **Аудит таблиц V2 и горизонтальная прокрутка при переполнении (ADR-115, `tableV2.ts`, `tablePresets.ts`, `UnifiedTableV2.tsx`, `argus-table.css`, `argus.css`, `TableCellRenderer.tsx`, `TableV2Modal.tsx`, `tableCellValue.ts`, `App.tsx`):** режим ширины по умолчанию изменён с `auto` (скрытие столбцов 4→3→2) на `full` (горизонтальная прокрутка) с разовой миграцией старых `table_v2_tabs.json` (`schemaVersion < 3`) и дозаполнением новых столбцов каталога; добавлены `min-width: 0` на flex-обёртках, `overflow-x: auto`, скроллбар `8 px` и липкие ячейки `.vt-gear-td`; добавлены отсутствовавшие стили `.argus-badge` и исправлены CSS-переменные сетки (`--grid-alpha`/`--border-row`); устранено перекрытие закреплённых слева столбцов, добавлена фильтрация `pointerId` и живой сдвиг соседних pinned-столбцов при ресайзе, защита хитбокса `.last-col`, автоскролл/удержание края при DnD столбцов; исправлена виртуализация (`THEAD_H = 31`, `GROUP_ROW_H = 28`), `allChecked`, прокрутка клавиатурой (`ArrowUp`/`ArrowDown`), ввод ширины в `TableV2Modal`, fallback `poster_code` при сбое картинки и числовая сортировка `has_cover`/`has_lyrics`.
- **Фикс сохранения и импорта плейлистов после перезапуска (ADR-114, `db.rs`, `db_playlists.rs`, `commands_playlists.rs`, `commands.rs`, `lib.rs`, `argus.ts`, `App.tsx`, `PlaylistsManagerModal.tsx`):** `PRAGMA busy_timeout = 5000` перенесён перед `PRAGMA journal_mode = WAL` и добавлены 4 попытки открытия `app_data.db` при временной блокировке (исключает тихий откат SQLite в RAM); в `import_from_slint_db` и `import_playlists_json` убрано тихое проглатывание ошибок `.ok()` и пропуски строк через `iter.flatten()`, добавлены дедупликация после коммита и `PRAGMA wal_checkpoint(FULL)`; запрещён импорт открытой `app_data.db` самой в себя; добавлен `checkpoint_truncate()` при закрытии/сворачивании окна и пункте «Выход» в трее; в `RuntimeInfo` и окне «Плейлисты» отображается путь к активной `app_data.db` и явное предупреждение (плюс тост на старте), если SQLite работает в памяти.
- **Фикс краша инициализации UI (`Cannot access 'ca' before initialization`, `src/App.tsx`):** удалена лишняя дублирующая строка `assignRowToPlaylistByNameRef.current = assignRowToPlaylistByName;` до объявления `useCallback` (была на строке 892, вызывала `ReferenceError` TDZ / `TS2448` при запуске в минифицированной сборке); рабочее присваивание сохранено после объявления на строке 1057.
- **Снижение нагрузки CPU, исправление сортировки таблиц, диагностика SQLite, музыка, Android APK и группировка Windows (`6cc56c5` → `249adaf`):**
  - **Android APK (`eeba450`, `.github/workflows/build-tauri.yml`):** удалён устаревший `android:extractNativeLibs="true"` из `AndroidManifest.xml`, вместо него в `build.gradle.kts` добавлен `packaging { jniLibs { useLegacyPackaging = true } }` (совместимость с AGP 9 / Gradle 9.9).
  - **Дерево процессов Windows (`2a0a3ea`, `src-tauri/src/lib.rs`):** для `wireproxy` и `lyrebird` включён `restart_orphan = true`, чтобы все 7 фоновых сайдкаров группировались под `> AsrX` в Диспетчере задач Windows.
  - **Встроенный браузер по умолчанию (`commands.rs`, `lib.rs`, `tauriBridge.ts`, `SettingsView.tsx`):** добавлена команда `open_in_app_browser` (переиспользуемое окно `asrx-browser`), все ссылки и трейлеры по умолчанию открываются во встроенном браузере AsrX; в «Настройки → Система» добавлен переключатель **«Открытие ссылок и трейлеров»** (`Встроенный браузер (WebView)` / `Внешний браузер (Chrome / ОС)`).
  - **Live-профайлер дерева процессов (`diagnostics_procs.rs`, `diagnostics.rs`, `stage3.ts`, `DiagnosticsPanel.tsx`):** добавлен сбор всех процессов дерева `AsrX` (`AsrX.exe`, все `msedgewebview2.exe` и сайдкары) с `PID`/`PPID`/`Роль`/`CPU %`/`RAM МБ`/`Вирт. МБ`, суммарные показатели группы и памяти ОС, история 40 замеров со спарклайнами и пиками CPU/RAM (`localStorage`), сортировка `RAM`/`CPU`/`PID`, кнопка сброса пиков и включение таблицы процессов в экспорт Markdown/JSON/снимок для ИИ.
  - **Таблицы (`249adaf` + `3d04654` + `b11547c`, `UnifiedTableV2.tsx`, `argus-table.css`, `TableContextMenu.tsx`, `TableCellRenderer.tsx`):** сохранён исходный `origIdx` при сортировке по `#` (`position`/`queue_pos`), добавлен clamp `scrollTop` при уменьшении списка, ограничение `Math.max(8, ...)` для контекстного меню, русские единицы `МБ/с`; убран `width: max-content` и добавлен гибкий spacer-столбец перед `⚙` (`max-width: 34px`), живое обновление `tableRef.style.minWidth` при ресайзе + `minWidth: 0` на тексте заголовка — ширины столбцов больше не «прыгают» при переключении сортировки.
  - **CPU и телеметрия (`telemetry.rs`, `rqbit_client.rs`, `App.tsx`, `CommunityView.tsx`):** цикл телеметрии замедлен `3 с → 5 с`, кэш `rqbit` расширен `6/3 с → 15/5 с`, добавлен 15-секундный кэш ревизий плейлистов, N+1 опрос `rqbit` ограничен `20` раздачами; увеличены интервалы `refreshRunningSidecars` (`15 с`), буфера (`4 с`), `offline_downloads` (`8 с`), `CommunityView` (`12 с`) и батчи догрузки постеров (`8 / 900 мс`).
  - **Сортировка таблиц (`App.tsx`, `UnifiedTableV2.tsx`, `tableCellValue.ts`):** `handleChangeReleasePlaylist` теперь сохраняет `tableStore` в `table_v2_tabs.json`; при выходе из `manual` кликом по неподдерживаемому Lampa столбцу `sort_mode` больше не перезаписывается на `'new'`; `onExitManualSort` вызывается до обновления `config`; для незавершённых раздач `finished_at` возвращает `0`.
  - **SQLite-плейлисты (`db_playlists.rs`, `lib.rs`):** добавлен `PRAGMA wal_checkpoint(PASSIVE)` в `reorder_playlists`, `set_playlist_sort_mode` и `reorder_playlist_torrents`; при откате SQLite в память в `stderr` и ленту активности пишется точный путь к `app_data.db` и предупреждение о потере данных.
  - **Музыка «Моя волна» (`commands_music.rs`, `music_providers.rs`, `tauriBridge.ts`, `App.tsx`):** добавлен `fetch_charts_with_fallback` (автооткат с Deezer/Apple RSS на 9 настраиваемых провайдеров при блокировках/офлайне), браузерный `User-Agent` для `Hitmotop`/`Sefon`/`Drivemusic`, убрано тихое проглатывание ошибок в `getMusicRows()` и добавлена автозагрузка треков при открытии пустой вкладки «Моя волна» с тостом при сбое.
  - **Аудит Зоны 2 и статус-бара (`LeftSidebar.tsx`, `BottomStatusBar.tsx`, `App.tsx`):** `Питание / ОЗУ` свёрнут по умолчанию (`3/6 вкл ▸`), фиксированный правый слот иконок (`38 px`), убрана лишняя `refresh` у `MatriX Web` (переименовано с `MatriX.xxx`), индикатор копирования `copy → check`, компактный `<select>` цели `Win Прокси` (`AWG :10810` / `Tor :10809`), честные `amber`-статусы loopback `localhost`, серый статус `WebDAV` (`лок. rev. N`), явный `пинг <N> мс` (скрыт при `0 мс`) и динамическая версия `appVersion` из `getRuntimeInfo()`.
- **Полный перенос функционала и исправления Tauri v2 (2026-12-24, коммиты `16092c6` → `8d33775`):**
  - **Поиск → `rqbit` (офлайн):** в выдачу RuTor, RuTor MatriX и JacRed добавлено поле `magnet`; `rqbit_add_torrent` автоматически запускает `rqbit.exe`, ждёт готовности `:3030` до 7 с и обновляет список офлайн-загрузок; ошибка `fetchTop24` на старте больше не проглатывается, а при открытии Поиска/Топа с пустым списком Топ RuTor перезагружается автоматически.
  - **Плейлисты в «Раздачи»:** вынесен чистый хелпер `src/utils/releaseHelpers.ts` (`mergePlaylistRowsWithMissing`), чтобы все привязанные хеши из SQLite отображались в таблице даже если раздача ещё не добавлена в MatriX (строки со статусом **«Не в MatriX»** и `magnet:`-ссылкой).
  - **Таблицы («Раздачи» и «Поиск»):** исправлен баг `formatDateV2` (ранее умножал Unix ms на 1000), нормализован `timestamp` в `matrix.rs`, добавлен fallback сидов (`connected_seeders → total_peers → seeders → seeds`) и отображение `0` вместо `—`, добавлен проброс `poster_url` из MatriX и фоновая подгрузка постеров/рейтингов для видимых строк (`TableCellRenderer.tsx` с `loading="lazy"` и `onError`).
  - **Каскад метаданных и постеров (`metadata_cascade.rs`, `metadata_cache.rs`):** реальный кеш `UserData/cache/posters/` (14 дней), Кинопоиск API / TMDB API (по ключам) + бесключевые Apple iTunes RU / TVMaze / IMDb / RuWikipedia, отправка найденных постеров в MatriX (`sync_posters_to_matrix`), рабочие кнопки **«Догрузить отсутствующие»** и **«Сжать кеш (убрать кадры)»**, живой учёт `auto_fetch`, `search_preview_scope`, `show_ratings_overview` и `show_trailer_button`; вынесен `metadata_cache.rs` для соблюдения лимита `<= 500` строк; синхронизирован `SPEC.md` (раздел 36).
  - **Музыка, LAN-мост, Smart TV, Хранилище, P2P, WebDAV, VPN, `aria2c`, `mpv` IPC (ADR-108):**
    - `music.rs` + `commands_music.rs` + HTML5 `<audio>` в `useMusicDeck.ts` (чарты Deezer / Apple Music RSS, поиск Deezer / iTunes RU, пересборка волны, сохранение в `UserData/Downloads/Music/`).
    - `lan_bridge.rs` (`:8091`: `/echo`, `/all.m3u`, `/msx/start.json`, `/lampa-sync.js`, живой `ffmpeg`-поток `/tv-remux/stream.ts`), `dlna_cast.rs` (SSDP + UPnP `AVTransport:1`), `tv_remux.rs` и `commands_tv.rs`.
    - `storage_mgr.rs` (5 категорий диска, очистка, снимок `app_data.db`), `p2p_client.rs` (HTTP-клиент `asrx-p2p.exe`), `os_utils.rs` (WinINET прокси и автозапуск `HKCU\...\Run` без UAC) и `commands_extra.rs`.
    - `aria2_client.rs` (JSON-RPC), `webdav_sync.rs` (`MKCOL`/`PUT`/`GET` + `.sync.lock` + `sync_manifest.json`), `vpn_check.rs` (SOCKS5h и внешний IP), `search_rutracker.rs` (`windows-1251`, cookie, SOCKS5 failover, интегрирован в `search.rs`), `mpv_ipc.rs` (`\\.\pipe\asrx-mpv`) и `commands_rest.rs`.
    - Единый типизированный мост `src/api/parityBridge.ts` и привязка всех кнопок в `StorageBackupPanel.tsx`, `DownloadsLampaPanel.tsx`, `VpnTorSettingsPanel.tsx`, `P2pSettingsPanel.tsx`, `WebDavSyncPanel.tsx`, `SettingsView.tsx` и `App.tsx`.
  - **Выход из трея и автообновления Windows Tauri:** крестик сворачивает в трей, а **«Выход»** в трее останавливает всё дерево дочерних сайдкаров (`taskkill /F /T /PID` + зачистка `UserData/pids/`); `updater.rs` строго фильтрует Windows-релизы с Tauri-ассетом по `ASRX_BUILD_NUMBER`.
  - **CI (`build-tauri.yml`):** добавлена фича `tokio/io-util`, `#![recursion_limit = "256"]`, автопубликация prerelease `v1.5.1-tauri.<run_number>` + `checksums.txt` на push и упаковка 10 Windows-сайдкаров (`TorrServer`, `mpv`, `rqbit`, `aria2c`, `yt-dlp`, `ffmpeg`, `wireproxy`, `tor`, `lyrebird`, `asrx-p2p`).
  - **Настройки «Язык и вид» и сайдбар (`SettingsView.tsx`, `RightInspector.tsx`, `UnifiedTableV2.tsx`, `LeftSidebar.tsx`, `App.tsx`):** подключены живой поиск параметров (`Ctrl+F` по всем 14 подвкладкам), декораторы `Ambient Poster Tint` и `Active Row Pulse`, системный прокси `Win Прокси` в левом сайдбаре (`parityBridge.setWindowsSystemProxy`) и кнопка питания `Lampa` (`parityBridge.startLanBridge` / `stopLanBridge`).
  - **Настройки «Анимации» и статус-бар (`SettingsView.tsx`, `IconStudioSection.tsx`, `BottomStatusBar.tsx`, `argus.ts`):** 4 тумблера видимости элементов нижнего статус-бара переведены с локального `useState` на `layout.bottom_status_widgets` / `show_lite_in_statusbar` (сохраняются в `layout.json`); пресеты иконки автоматически вызывают `tauriBridge.applyOsIcon(...)`.
  - **Настройки «Движок MatriX» (`matrix_sync.rs`, `process_mgr.rs`, `mpv_ipc.rs`, `commands_modules.rs`, `modulesBridge.ts`, `MatrixPlayersPanel.tsx`):** убран захардкоженный IP `192.168.1.82` (берётся реальный LAN IP) и версия `MatriX.152` (автоопрос `probeMatrix`); подключены `Считать с сервера` (`POST /settings { action: "get" }`), `Проверить обновления` (`YouROK/TorrServer`), `GOGC=50` при запуске `matrix`, чтение `render_mode`/`extra_args` из `player_settings.json` в `mpv_ipc.rs` и реальные ссылки/папка для обновления `TorrServer.exe`.
  - **Настройки «Поиск и трекер» (`SearchSettingsPanel.tsx`, `RightInspector.tsx`, `App.tsx`):** подключён тумблер `show_search_inspector` (скрытие правого инспектора в «Поиске» в реальном времени), реальная кнопка **«Проверить сейчас»** трекера новых серий по сохранённым сериалам через `tauriBridge.searchTorrents` и исправлен плейсхолдер порта Tor (`9050` → `10809`).
  - **Настройки «Загрузки и Lampa» (`lan_bridge.rs`, `DownloadsLampaPanel.tsx`):** добавлен эндпоинт `/offline.m3u`, убран захардкоженный IP `192.168.1.82` из памятки (берётся живой `lanStatus`), подключена live-передача `speed_limit_mbps` в `aria2c` (`aria2SetSpeedLimit`) и реальные действия для `Скачать aria2c` / `Указать`.
  - **Настройки «VPN / Tor» (`search_smart.rs`, `process_mgr.rs`, `VpnTorSettingsPanel.tsx`):** исправлен баг чтения `vpn_settings.json` / `tor_cfg` вместо `amnezia_settings.json` / `tor`; добавлена автогенерация `UserData/tor/torrc` (с `SocksPort`, `ControlPort`, `lyrebird` и мостами) при запуске `tor`; подключены `Из буфера`, `Вставить и проверить`, `Проверить Tor` (`vpnCheckExternalIp`) и реальные действия для `wireproxy`.
  - **Настройки «WebDAV» (`WebDavSyncPanel.tsx`):** передача `username`/`password` в `probeWebDav` (`PROPFIND`), загрузка реального списка плейлистов из SQLite (`listPlaylistsState`), реальный запуск LAN-моста по кнопке `Синхронизировать`, стартовая ревизия `rev. 0` вместо фейковой `rev. 1589` и честные подписи по `secrets.enc`.
  - **Настройки «Хранилище» (`StorageBackupPanel.tsx`):** реальные `pruneCacheFrames()` и `clearCache()`, реальный список снимков `listProfileSnapshotsMeta()` (вместо моков), откат через `load_profile_snapshot`, реальный `Создать бэкап сейчас` (`createDbBackup` + `exportProfileArchiveZip`) с автообновлением размеров и сохранение `backupSchedule`/`includeSecrets`.
  - **Настройки «Музыка» и «Сообщество P2P» (`MusicSettingsPanel.tsx`, `useMusicDeck.ts`, `P2pSettingsPanel.tsx`):** подключены `Открыть`/`Выбрать` (папка загрузок), `Обновить yt-dlp` (ссылка релизов), `Очистить историю` (`resetMusicTasteCache`), загрузка стартовой громкости/повтора/ReplayGain/Crossfade из `music_settings.json`; в P2P — реальный `daemonStatus.node_id`, автозапуск/остановка `asrx_p2p` по тумблеру, `Бэкап ключей и ЛС` (`createDbBackup`) и удалена фейковая BIP39 мнемоника.
  - **Настройки «Система» и `Sidecar Hub` (`SidecarHubPanel.tsx`, `SettingsView.tsx`):** `Sidecar Hub` переведён с таблицы на единый 3-колоночный стиль Argus (`UiSettingsRow`), кнопки `Обн.` открывают реальные страницы релизов каждого бинарника, `📁` открывает папку для отката/замены; сохранены 4 переключателя «Система и ОС» (`localStorage`) и исправлена подпись автозапуска (`HKCU\...\Run`).
  - **Экран «Раздачи», метаданные и дизайн (`App.tsx`, `RightInspector.tsx`, `ReleasesControlBar.tsx`, `matrix.rs`, `metadata_cascade.rs`, `argusCatalog.ts`, `mockBackend.ts`):** исправлен фильтр `4K HDR` (исключён `SDR`), выводится реальное `resolvedMeta.description` в правом инспекторе, исправлен ложный постер IMDb для кириллицы (приоритет `RuWikipedia` + отсечение чисто кириллических запросов в IMDb suggestion), `in_lib: false` по умолчанию в `matrix.rs`, убрана дублирующая мини-телеметрия в `ReleasesControlBar` и сброшена фейковая ревизия `rev. 1042` → `rev. 0`.
  - **Экран «Поиск и Топ», инспектор и живые службы сайдбара (`App.tsx`, `UnifiedHeader.tsx`, `HeaderStatusBar.tsx`, `LeftSidebar.tsx`, `RightInspector.tsx`, `tablePresets.ts`, `search_rutor.rs`, `search.rs`):** заменены моки служб `Z2` на живые данные (LAN IP, `rqbit`, MatriX, AWG, WebDAV, реальные порты `Win Прокси`) с рабочими кликами и обновлением; исправлены синхронизация `searchSort` ↔ `sortStack`, подмешивание SQLite `dbStates` в `searchRows`, сохранение заметок в поиске (`handleSaveNote`), цепочка фоновой загрузки постеров и рейтингов (не обрывается на 6 строках), парсинг группы релиза в `studio` вместо дубля `RuTor`, действия `act_tv` (с автодобавлением в MatriX), `act_versions` и `act_share`, пункты меню «Ещё ▾», заголовок `Поиск: «…»` vs `RuTor Top24`, вкладки «Файлы» и «Кадры» без заглушек, резерв ширины под `.vt-gear-th` (исправлено обрезание `Размер`) и убран дубль скорости в `UnifiedHeader`.
  - **Экран «Загрузки (Офлайн)» и инспектор (`rqbit_client.rs`, `matrix.rs`, `DownloadsInspectorTabs.tsx`, `RightInspector.tsx`, `UnifiedHeader.tsx`, `TableCellRenderer.tsx`, `App.tsx`):** унифицирован масштаб `progress` (`0..100` в `rqbit_client.rs`, `matrix.rs`, `RightInspector`, `App.tsx` — исправлены `0.0516` → `5%`, `1%` → `100%` и `Частично` → `На диске`), добавлены автоопределение `Альбом`/`Трек`/`FLAC` и статус `Офлайн` для завершённых `rqbit` на паузе; `Активные` больше не включают 100% готовые; починена кнопка **«Раздавать все»** (запускает `rqbit` вместо перехода в поиск), добавлены `act_pause`, `act_seed`, `act_lan`, `act_reveal`, мёрж `dbStates` и сохранение постеров в `rqbitRows`, фильтр `FLAC` и убраны бесполезные поисковые фильтры/дубли места в `UnifiedHeader`; все 4 вкладки `DownloadsInspectorTabs.tsx` (`Файл`, `ТВ/LAN`, `Движок`, `Место`) переведены с моков и `192.168.1.82` на реальные Tauri-команды (`verifyRqbitFiles`, `revealDownloadsFolder`, `discoverTvs`, `startLanBridge`/`stopLanBridge`, `loadDownloads`/`saveDownloads`, `aria2Probe`, `scanStorageCategories`/`cleanStorageCategory`).
  - **Экран «Моя волна» (`music.rs`, `commands_music.rs`, `tauriBridge.ts`, `modulesExtBridge.ts`, `MusicDeckBar.tsx`, `MusicWaveFilterBar.tsx`, `useMusicDeck.ts`, `UnifiedHeader.tsx`, `RightInspector.tsx`, `ArgusIcon.tsx`, `App.tsx`):** `getMusicRows()` в Tauri v2 переведён с моков на `music_fetch_charts` с мёржем SQLite `dbStates`; 6 полос над таблицей сжаты в 3 компактных блока (`MusicDeckBar` в 2 ряда с обложками, бейджем `30с превью`, иконками `skip-back`/`skip-forward`/`volume` и dropdown `Плеер ▾`; `UnifiedHeader` в 1 ряд с 4 реальными подвкладками без вылета в RuTor и dropdown `Действия ▾`; `MusicWaveFilterBar` в 1 строку dropdown + аккордеон `Поджанры`, скрыт лишний `TelemetryStripBar`); добавлена передача `subgenre` в `music_build_wave`, реальный таймер сна, реальная длительность `<audio>`, автосохранение громкости/повтора/RG/Crossfade в `music_settings.json`, честные ссылки «Поделиться», скрыты пустые вкладки `Файлы`/`Пиры`/`Кадры` для онлайн-треков, поиск в шапке вызывает `searchMusicTracks`, `act_download` сохраняет трек офлайн вместо `rqbit`, добавлены `act_dislike`/`act_queue_add`/`act_play_next`/`act_add_playlist`/`act_lyrics` и папка `Downloads/Music`.
  - **9 музыкальных провайдеров, Web Audio и DLNA-аудио (`music_providers.rs`, `music_resolve.rs`, `commands_music.rs`, `dlna_cast.rs`, `lib.rs`, `modulesExtBridge.ts`, `useMusicDeck.ts`, `App.tsx`):** подключены все 9 источников из `music_settings.json` (`Hitmotop`, `Sefon`, `Audius`, `SoundCloud`, `YouTube Music`, `Drivemusic`, `Internet Archive`, `Свой источник`, `yt-dlp`) с учётом тумблеров и `priority_order` (fallback на Deezer / iTunes RU); добавлен ленивый резолв `ytm://`, `sc-resolve://`, `archive-resolve://` (`music_resolve_stream_url`) для стриминга и офлайн-сохранения; в `useMusicDeck.ts` реализован Web Audio граф (`AudioContext` + `GainNode`) для `ReplayGain` и плавных `Crossfade` fade-in / fade-out (с безопасным откатом при CORS); в `dlna_cast.rs` добавлен `audioItem.musicTrack` и реальная отправка аудио на Smart TV по кнопке «На ТВ».
  - **Сжатие панелей, единые единицы и исправление оставшихся пробелов в «Поиск и Топ», «Раздачи» и «Загрузки» (`UnifiedHeader.tsx`, `ReleasesControlBar.tsx`, `DownloadsControlBar.tsx`, `DownloadsInspectorTabs.tsx`, `RightInspector.tsx`, `summaryRegistry.ts`, `App.tsx`):** в «Поиск и Топ» второстепенные фильтры свернуты в dropdown `Фильтры ▾`, скрыт лишний `TelemetryStripBar`, добавлена кнопка «Загрузить файлы (в MatriX)» (`act_add_matrix`) во вкладке `Файлы (0)`; в «Раздачи» скрыт `UnifiedHeader` Row 2, `ReleasesControlBar` сжат в 1 строку (селект плейлистов, фильтры, `Сорт.`, dropdown `Добавить ▾` с раскрываемой строкой `magnet:` и `Ещё ▾`), починены массовые `onBulkFavorite` (SQLite), `onBulkDelete` (MatriX) и `mergeDbStates` в ручном `onRefresh`; в «Загрузки» скрыт `UnifiedHeader` Row 2, `DownloadsControlBar` сжат в 1 строку с dropdown `Очередь ▾`, подключён опрос активных задач `aria2c` (`aria2ListActive` / `aria2Control`) в общий пул, передаётся выбранный `tvControlUrl` из инспектора `ТВ/LAN`, добавлено подтверждение `window.confirm` перед удалением с диска (без ложного Undo) и унифицированы русские единицы (`ГБ`, `ТБ`, `МБ`, `МБ/с`).
  - **Экран «Сообщество» P2P (`CommunityView.tsx`, `ArgusIcon.tsx`, `App.tsx`):** убраны захардкоженные `Sasha #2dc261f9`, `152 KB`/`78 KB`, `42/19/11/7`, опечатка `Еко` → `Эко` и эмодзи `🎤` (добавлены иконки `mic`/`send`); подключены живые `loadP2pConfig`, `getP2pDaemonStatus` (опрос 6 с), `sendP2pDaemonMessage`, старт/стоп сайдкара `asrx_p2p` и реальные размеры из `scanStorageCategories`; добавлены шапка комнаты, пустые состояния, блокировка ввода/кнопки в `community-ru`, создание пользовательских/гео-комнат, рабочие реакции и закладки (`localStorage`), компактное меню `⋯` под сообщениями, переход в настройки P2P и адаптивная перестройка колонок при `< 820 px`.
  - **Экран «История и Избранное» (`db.rs`, `commands_media.rs`, `lib.rs`, `tauriBridge.ts`, `UnifiedHeader.tsx`, `App.tsx`):** подключена реальная таблица SQLite `asrx_history` (`list_history_rows`, `record_history_play` с дедупликацией по `infohash`, `remove_history_row`, `clear_history_rows` с `window.confirm` и сбросом `opens`); объединённый `favoritesPool` включает избранные строки из «Раздач», «Поиска» и «Истории»; добавлены `act_readd` и `act_open_web`, честный `act_remove_list` (удаление из SQLite-истории или снятие звезды в «Избранном»), локальный поиск без ухода в RuTor, рабочие фильтры Row 2 (`Сорт.: Дата / Размер / Рейтинг КП / По названию`, `Фильтры ▾`, плейсхолдер «Фильтр по истории и избранному…»), кнопка «Очистить историю» только на вкладке «История» с `disabled` при пустом списке, фоновая догрузка постеров и скрытие лишнего `TelemetryStripBar` / скорости.
  - **Перенос «Конструктора» в «Настройки → Раскладка» (`LayoutConstructorPanel.tsx`, `SettingsView.tsx`, `LeftSidebar.tsx`, `argusCatalog.ts`, `argus.ts`, `sidecars.rs`, `commands_extra.rs`, `lib.rs`, `tauriBridge.ts`, `App.tsx`):** удалён отдельный пункт `Конструктор` из левого меню (остались 7 разделов, legacy-перенаправление `constructor` → `settings/layout`); экран переведён на единый 3-колоночный стиль `UiSettingsRow` без сироты Зоны 7, англицизмов `inherit` и ошибок склонения (`пресет/пресета/пресетов`); верхние кнопки сжаты в `Сохранить снимок` + `Действия ▾` (с `confirm` на сброс и ссылкой на «Хранилище»), вторичные блоки свернуты в аккордеоны; подключены реальные пресеты раскладки (`1/3 Focus`, `2/3 Split`, `3/3 Full Studio` + свои в `layout.json`), реальный порядок и видимость пунктов `LeftSidebar` и `top-nav-bar` (`nav_order`, без фейкового «Открепить окно» и с защитой `Настройки`), реальное сканирование `UserData/modules/` (`scan_user_modules` вместо хардкода `asrx-sample-plugin.exe`) и реальные автоснимки `list_profile_snapshots` / `save_profile_snapshot` / `load_profile_snapshot` / `delete_profile_snapshot` (единые с `StorageBackupPanel` и `DesignDrawer`). Удалён устаревший `ConstructorView.tsx`.
  - **Windows Job Object, прозрачная заставка Тетрис и полная Android APK-сборка Tauri v2 (ADR-109):** добавлен `src-tauri/src/platform/process_guard.rs` (`windows-sys = "0.59"`: `GROUP_JOB` + `KILL_JOB` `KILL_ON_JOB_CLOSE` + `adopt_existing_by_exe`), подключённый ко всем запускам (`process_mgr.rs`, `sidecars.rs`, `mpv_ipc.rs`, `lan_bridge.rs`, `music_resolve.rs`) с фиксацией `mpv_player.pid`/`mpv_ipc.pid` для единого списка `> AsrX (N)` в Диспетчере задач и гарантированного закрытия всех бинарников; убрана синяя подложка и тёмный прямоугольный фон заставки Тетрис (`backgroundColor: "#00000000"`, `html:not(.splash-win)`, прозрачный `.splash-overlay`, `nobg_white_x` — белый X с синим Play); добавлены `tauri.android.conf.json`, `#[cfg(desktop)]` для трея/`os_icon.rs`/`open_rutracker_auth_window`, поиск `lib*.so` через `ASRX_NATIVE_LIB_DIR`, подбор `.apk` в `updater.rs`, job `build-android` (с `bundle_sidecars_android.sh`, `libtorrserver.so`, патчем `AndroidManifest.xml`/`MainActivity.kt`, `zipalign`+`apksigner`) и объединённый `publish-tauri-prerelease` в `build-tauri.yml`.
  - **Постеры во всех таблицах, трейлер/URL, дедупликация плейлистов, «Раздачи (Lampa ТВ)» и живые сиды (ADR-110, 4 правки сборки + 18 файлов):**
    - **Правки компиляции Rust/кроссплатформенности:** добавлена фича `Win32_Security` в `src-tauri/Cargo.toml` (`windows-sys`), `#[cfg(desktop)]` над `main_win.unminimize()` в `commands.rs`, `#[cfg(target_os = "windows")]` над неиспользуемыми на других ОС импортами в `mpv_ipc.rs` и `os_utils.rs`.
    - **Трейлер и внешние ссылки (ошибка «Приложение не найдено» и чёрное окно `cmd.exe`):** `open_external_url` (`commands_system.rs`) переведён на `tauri_plugin_opener::OpenerExt::open_url` (нативный `ShellExecuteW` на Windows); в `launch_external_player` (`sidecars.rs`) `cmd /C start` заменён на `rundll32 url.dll,FileProtocolHandler` с `CREATE_NO_WINDOW`.
    - **Постеры во всех таблицах и слайдер размера (`argus-table.css`, `normalizeConfig.ts`, `DesignDrawer.tsx`):** добавлены отсутствовавшие глобальные стили `.poster-badge` и `.poster-badge img` (`var(--poster-size, 28px)`, `object-fit: cover`) — исправлено во всех таблицах («Раздачи», «Поиск и Топ», «Загрузки», «История и Избранное», «Моя волна»); расширен лимит `poster_px` (`18–72 px`) и `table_row_px` (`до 84 px`), добавлен ползунок **«Размер постера в таблице»**.
    - **Дедупликация плейлистов (`db_playlists.rs`, `RightInspector.tsx`, `ReleasesControlBar.tsx`):** добавлена `deduplicate_playlists(conn)` при инициализации БД (слияние дублей по `LOWER(TRIM(name))` с сохранением `playlist_torrents` и приоритетом `is_system = 1`) и регистронезависимая проверка при создании; клиентская дедупликация чипов/списка; подпись `Все плейлисты` → `Все в MatriX`.
    - **«Раздачи (Lampa ТВ)» и фильтр плейлиста LAN-моста (`argusCatalog.ts`, `commands_tv.rs`, `lan_bridge.rs`, `DownloadsLampaPanel.tsx`):** раздел переименован в `Раздачи (Lampa ТВ)`; добавлен `UserData/lampa_tv_prefs.json` (`lampa_playlist_id`, по умолчанию все раздачи; `seeds_refresh_minutes`, по умолчанию `60` мин) и команды `load_lampa_tv_prefs`/`save_lampa_tv_prefs`; `lan_bridge.rs` открывает `app_data.db` в режиме `SQLITE_OPEN_READ_ONLY` для фильтрации `/all.m3u`, аннотации `/lampa-sync.js` и проксирования/фильтрации `POST /torrents` (`action: "list"`).
    - **Живые сиды и пиры (`db.rs`, `commands_media.rs`, `commands_tv.rs`, `lib.rs`, `parityBridge.ts`, `ReleasesControlBar.tsx`, `TableCellRenderer.tsx`, `App.tsx`):** добавлена таблица SQLite `asrx_seeds_cache`, команда `refresh_torrent_seeds` (до 40 элементов: MatriX `get_torrent_info` → fallback `search::run_search`), подмешивание кеша в `list_matrix_torrents`, кнопка **«Обновить сиды»**, селектор **«Автообновление сидов в фоне»** (`Выкл` / `30 мин` / `1 час` / `6 ч`), обновление при выборе строки и вывод `—` вместо ложного `0` для необновлённых сидов. Веб-сборка `vite build` проверена; сборка Rust/Cargo требует проверки в `build-tauri.yml`. Примечание: `about_guide_tab.slint` и `qa_checklist.rs` в замороженной ветке `crates/` (ADR-104) не изменялись.
  - **Поиск → Плейлисты (MatriX + SQLite), один активный плейлист Lampa ТВ, односторонняя синхронизация сортировки и ручное перетаскивание строк (ADR-112):**
    - В пресеты `basic_search_top` и `releases` (`tablePresets.ts`) добавлен столбец `act_add_playlist`, в `TableContextMenu.tsx` — пункт «В плейлист…». Новый `PlaylistPickerPopover.tsx` открывается у кнопки, автоматически добавляет раздачу **и в MatriX, и в SQLite** (`ensureRowInMatrix` + `toggleTorrentPlaylist`), позволяет создать новый плейлист и сразу отметить плейлист активным для Lampa ТВ; иконка закладки подсвечивается для уже добавленных раздач.
    - Быстрые переключатели и бейдж активного плейлиста **Lampa ТВ** добавлены в `ReleasesControlBar.tsx` (`В Lampa ТВ` / `На Lampa ТВ` + метка `· TV` в списке), `PlaylistsManagerModal.tsx` и `PlaylistPickerPopover.tsx`, синхронно с `DownloadsLampaPanel.tsx` через `asrx:lampa-prefs-changed`.
    - Новый модуль `src-tauri/src/backend/lan_bridge_sort.rs` (`mod.rs`, `lan_bridge.rs`, `commands_tv.rs`, `parityBridge.ts`): `LampaTvPrefs` расширен полями `lampa_sort_col`, `lampa_sort_desc` и `playlist_sort_dirs` (без правки схемы `db_playlists.rs`, совместимо со Slint); `POST /torrents` (`action: "list"`) и `/all.m3u` фильтруются и сортируются на сервере (`manual` по `playlist_torrents.position`, `seeds` по `asrx_seeds_cache`, `size`, `name`, `new` с учётом направления); `/lampa-sync.js` публикует `window.ASRX_LAN_BRIDGE`.
    - В `UnifiedTableV2.tsx` + `TableCellRenderer.tsx` + `argus-table.css` добавлен Pointer Events drag-and-drop строк (ручка `.vt-row-grip`, мышь + палец/тач, автопрокрутка, индикаторы вставки, вызов `reorderPlaylistTorrents`) в режиме `manual` для выбранного плейлиста. Веб-сборка `vite build` проверена, `tsc` — 0 новых ошибок; сборка Rust/Cargo требует проверки в `build-tauri.yml`.
  - **Сборка Android APK и группировка процессов в Диспетчере задач Windows (ADR-113):**
    - В `package.json` добавлен скрипт `"tauri": "npx --yes --package=@tauri-apps/cli@^2 tauri"`, устраняющий падение `:app:rustBuildArm64Release` (`npm error Missing script: "tauri"`).
    - В `process_guard.rs` (`Win32_System_Diagnostics_ToolHelp` на уже подключённом `windows-sys`) добавлена проверка реального дерева `ParentProcessId` (`find_existing_by_exe`) и `is_local_url`.
    - В `process_mgr.rs` (`reparent_or_adopt`), `lib.rs` (`spawn_blocking`) и `tv_remux.rs` реализован автоматический перехват и перезапуск сиротских локальных сайдкаров (`matrix` при локальном URL, `rqbit`, `aria2c`, `tor`, `asrx_p2p`) прямыми дочерними процессами `AsrX.exe`, а `wireproxy`/`lyrebird` и короткий запуск `ffmpeg` привязываются к Job Object.
  - **Таблицы (Pointer DnD, живой ресайз, единая сортировка, независимые плейлисты) и запуск трейлеров на Windows (ADR-111):**
    - **Запуск трейлеров/URL без «Приложение не найдено» (`src-tauri/src/backend/os_url.rs`, `mod.rs`, `commands_system.rs`, `sidecars.rs`, `App.tsx`):** на Windows URL теперь открывается прямым запуском реального `.exe` браузера (`UserChoice` → `HKCR\https` → список установленных браузеров с проверкой `is_file()`) без `cmd.exe` и модального окна Windows `ShellExecuteW`; добавлены `case 'act_trailer'` и вывод ошибок тостом при сбое `openExternalUrl`.
    - **Перетаскивание и живой ресайз столбцов (`UnifiedTableV2.tsx`, `TableV2Modal.tsx`, `argus-table.css`):** HTML5 `draggable` заменён на Pointer Events DnD (мышь + палец/тач, `touch-action: none`, порог клик/перетаскивание, плавающий ghost, индикаторы краёв, автопрокрутка); ресайз стартует от фактической ширины `<th>`, двигает `<col>` в реальном времени и имеет хитбокс `12 px` (режим ширины `Auto` сохранён по умолчанию).
    - **Единая сортировка и независимые виды (`tableCellValue.ts`, `tablePresets.ts`, `App.tsx`):** устранена двойная сортировка (`sortStack` — единый источник, синхронизация с выпадашками и фикс `name`→`title` / `new`→`added_at`), сохраняется `manual` порядок плейлиста (выход при клике по заголовку), текст сортируется А → Я по первому клику, исправлена числовая сортировка `duration`/`peers`/`files_count`/`availability`/`completed_count`/`bpm`/`my_rating`/`video_bitrate`; каждая вкладка и каждый плейлист (`releases::pl:<id>`) имеют собственный независимый порядок и ширины столбцов; добавлен отсутствовавший импорт `NAV_ITEMS` в `App.tsx`.
- **Исправление вёрстки и адаптивности (Tauri v2 + React):**
  - Устранено вертикальное обрезание карточек в **«Конструкторе»** (`.set-group` получил `flex-shrink: 0`, защищена сетка 7 зон и верхние панели рабочих вкладок).
  - Исправлен режим **Android (480px)** и **Лайт**, а также заставка сборки **Тетрис** по реальному прогрессу загрузки.
  - Унифицированы все подвкладки «Настроек» по 3-колоночному стандарту Argus; убран дубликат «Плейлист: Все» в левом меню и увеличен логотип AsrX.
- **Drag-and-Drop вместо стрелок `↑`/`↓`:**
  - Во всех списках изменения порядка (`Конструктор`, `Настройки → Музыка`, `Настройка таблицы V2`, `Настройка Единой шапки`) стрелки `↑`/`↓` заменены на перетаскивание строк мышью с ручкой захвата и подсветкой места вставки.
- **Доводка связей основных разделов («Поиск и Топ», «Раздачи», «Загрузки (Офлайн)», «Моя волна»):**
  - В «Загрузках (Офлайн)» выбор движка (`Гибрид / librqbit / aria2c / MatriX`) синхронизирован с `DownloadSettingsConfig` и подписью активного движка.
  - В «Раздачах» фильтр плейлиста в шапке и кнопка «Из буфера» (чтение `magnet:`/`infohash` из буфера обмена) подключены к реальному состоянию.
  - В «Поиске и Топ» подключены фильтры периода, жанра, переключатель «— Мой», кнопка `JacRed` (переход к настройкам источников) и быстрые команды Ряда 3.
  - В «Моей волне» подключены динамические счётчики вкладок, кнопка «Папка музыки», «↑ Раздавать все», очистка очереди/истории с Undo и фильтр «Раздаются».
  - Обновлена версия Tauri-приложения (`tauri.conf.json`, `src-tauri/Cargo.toml`, UI) до **1.5.1**.

## [1.5.0] - 2026-12-22
- **Полный отказ от старого вида таблиц, единая кнопка настроек в правом углу заголовка и 1-колоночные действия (ADR-103):**
  - **Только `UnifiedTableV2` во всех 5 разделах:** «Поиск и Топ», «Раздачи», «Загрузки (Офлайн)», «Моя волна / Музыка» и «История и Избранное» работают исключительно через единый движок `UnifiedTableV2`; удалены старые списки/карточки, V1-файлы (`unified_table.slint`, `unified_table_row.slint`, `table_overlays.slint`, `table_config_panel.slint`), fallback-ветки и все переключатели «Классика / Классический вид / Движок: UnifiedTable V2». Устранён циановый артефакт ресайза из старого V1-оверлея (`TableOverlays`).
  - **Единственная кнопка настройки в правом углу полосы заголовков (`unified_table_v2.slint`):** кнопка шестерёнки зафиксирована в правом верхнем углу одной полосы с заголовками столбцов во всех вкладках (`32×32 px` с корректным отступом для правых колонок и пересчётом ширины при открытии); убраны дублирующие кнопки «Столбцы», «Таблица», «Классика» и настройка Зоны 5 в `ZoneConfigModal`.
  - **Объединённая 3-вкладочная модалка и независимость по вкладкам (`table_v2_modal.slint`, `table_v2_modal_tabs.slint`, `table_v2_registry.rs`, `unified_shell_callbacks.rs`):** все настройки старого и нового вида объединены в одной модалке активной вкладки (*Колонки (138)* с перестановкой порядка `↑`/`↓` и закреплением `L / • / R`, *Вид и пресеты* со всеми 12 стартовыми и своими пресетами, областью `Своя / Общая`, шириной, чекбоксами, плотностью/высотой строк, сеткой, форматом дат, декораторами и копированием на другие вкладки, *Сводка (26)*). Для каждой вкладки отдельно сохраняются пресет, порядок/ширина столбцов и сортировка; исправлена логика `reorder_column` и сброса к дефолтному пресету вкладки.
  - **Строго 1 функция = 1 столбец (`table_v2_presets.rs`, `table_catalog_actions.rs`, `unified_shell_actions.rs`, `tab_table_rows.rs`, `unified_table_v2_{header,row}.slint`):** объединённый `act_more` убран из всех стартовых пресетов; каждая функция (`act_favorite`, `act_versions`, `act_export_m3u`, `act_open_web`, `act_lan`, `act_queue_add`, `act_add_playlist`, `act_play_next`, `act_open_topic`, `act_delete`, `act_drop`, `act_pause`, `act_seed`, `act_watched`) выведена отдельным столбцом со своей SVG-иконкой и обработчиком.
- **Исправление таблиц V2, выравнивание статус-баров по таблице и ресайз панелей (`PanelSplitter`):**
  - **Выбор строк ЛКМ и колонка `Название` (`ui_table_row.slint`, `unified_table_v2_row.slint`):** убраны перехватывающие внутренние `TouchArea`, восстановлены клик/выделение и наведение по всей строке во всех табличных вкладках (`Поиск и Топ`, `Раздачи`, `Загрузки`, `Музыка`, `История`, `Плейлисты`), а текст `Название` стабильно отображается без пустых ячеек.
  - **Действия «1 функция = 1 столбец» (`table_catalog_actions.rs`, `table_v2_config.rs`, `unified_table_v2_header.slint`):** снята принудительная блокировка справа (`ColumnPin::Right`), каждое действие — отдельный равноправный столбец с SVG-иконкой, перетаскиванием порядка, изменением ширины и автоподгоном (миграция `TABLE_V2_SCHEMA_VERSION = 3`).
  - **Локализация направляющей `#22d3ee` и замена квадратов `□` (`unified_table_v2.slint`, `unified_table_v2_overlays.slint`):** вертикальная линия ресайза столбца ограничена границами таблицы, а недостающие глифы в кнопках/модалках заменены монохромными SVG и поддерживаемыми символами.
  - **Два настраиваемых статус-бара строго по ширине таблицы (`header_status_bar.slint`, `statusbar.slint`, `statusbar_widgets.slint`, `zone_layout_state.rs`, `zones_bridge.rs`):** верхняя (Зона 4) и нижняя (Зона 7) панели выровнены ровно по границам активной таблицы, поддерживают включение/скрытие, изменение порядка, перенос виджетов З4↔З7, прогрессивное автоскрытие при сужении окна и не содержат дублирующей строки контекста.
  - **Живое изменение ширины панелей мышью (`panel_splitter.slint`, `sidebar.slint`, `search_view.slint`, `torrents_view.slint`, `downloads_view.slint`, `main.slint`, `design_config.rs`):** добавлен перетаскиваемый разделитель `PanelSplitter` для левого меню (`160–380 px`) и правого инспектора (`240–560 px`) с сохранением в `design.json`.
- **Золотой стандарт оптимизации Slint и отчёт по размерам сборки (ADR-102):**
  - Последний локальный `PopupWindow` в чате сообщества (`community_message_bubble.slint`) перенесён на общий оверлей `SharedPopupsOverlay` через `BubbleMenuState` (`0` локальных `PopupWindow` во всём проекте).
  - В `AGENTS.md` и `DESIGN_SYSTEM.md` зафиксированы 5 жёстких правил оптимизации Slint (0 локальных `PopupWindow`, баланс `if`/`visible`, единый `types.slint`, ховер/теплокарты на уровне `UiTableRow`, профиль `torrserver-ui` + `renderer-software`).
  - В релизный CI (`build-windows.yml`, `release.yml`) и QA-чеклист добавлен явный отчёт по размерам: объём/время `slint-build`, размер `AsrX.exe`, суммарный объём внешних сайдкаров и портативного ZIP.
- **Кроссплатформенная система иконки AsrX и 5 режимов анимации кубиков (ADR-100):**
  - Добавлен чистый Rust RGBA-рендерер монолитного `X + Play` из микрокубиков (`asrx_icon_geom.rs`, `asrx_icon_render.rs`, `icon_config.rs`) с точными 4 стилями (`classic_blue`, `argus_dark`, `nobg_white_x`, `nobg_blue_x`), плотностью `14/18/24`, швами `0–100%`, 5 режимами (`swarm`, `tetris`, `vortex`, `live`, `scatter_hover`) + `random`/`off`, секцией `design.json -> icon_system` и кешем статических кадров (`0.0% CPU` в покое, в трее и в Режиме Лайт).
  - Внедрено обновление иконок ОС на лету (`os_icon.rs`, `tray.rs`, `LauncherIconHelper.kt`, 4 Android `<activity-alias>`) для Windows (`WM_SETICON` + трей), macOS (`libobjc` Dock), Linux (no-op) и Android; перегенерированы `AsrX.ico`, `tray.ico`, `.rgba`, `app_icon.png`, `public/asrx-icon.png` и mipmap-наборы `mdpi`..`xxxhdpi`.
  - В «Настройки → Анимации» добавлена секция `SettingsIconSection` (Режим B, живое превью `88×88` + `32×32`, «Проверить», «Тест заставки», 5 пресетов настроения, без цветных эмодзи) и подключены все 4 точки: заставка запуска (`AsrXSplashOverlay`), логотип Зоны 1 (`sidebar`, `top_nav_bar`, `mobile_header`), индикатор загрузки музыки (`music_player_deck`) и «О программе» (`96×96 px`).
- **Единые «Настройки» (Режим B), монитор активности, архив профиля (.zip) и полировка (Argus Studio Standard, Шаг 5 из 5, ADR-099):**
  - Все 14 подвкладок «Настроек» переведены на строгий 3-колоночный Режим B (`UiSettingsRow` + обновлённый `SettingRowCard`: монохромная SVG-иконка `16×16` в боксе `28×28` без цветных эмодзи, единая высота строк, вертикальные разделители в режиме «Полная», кнопка `⚙ Вид настроек` и фокус поиска по `Ctrl+F` внутри Настроек). В «Язык и вид» добавлена карточка `SettingsArgusStudioCard` со всеми 6 темами Argus, сеткой, капсулами, непрерывными ползунками, декоративными слотами (`Ambient Poster Tint`, `Active Row Pulse`, `Cell Sparklines`, `2px Progress Underline`, `Heatmaps`) и режимом чистого экрана `Скрыть кнопки «⚙»`.
  - Добавлены переносимый экспорт профиля (`.zip`: `design.json`, `layout.json`, `settings_portable.json`, `table_v2_tabs.json`, `zones_state.json`, `library_manifest.json`), экспорт/импорт только `design.json` + `layout.json` и автобэкап до 5 снимков (`UserData/Backups/argus_snapshots/`) с откатом в «Настройки → Хранилище» и «Конструкторе». Новые зависимости не добавлялись.
  - В «Диагностика → Реальный монитор» добавлена тепловая подсветка ячеек времени (`#d97706` >500 мс, `#fb7185` >2000 мс); закреплённый поповер активности теперь не закрывается по `Esc`; в веб-превью AI Studio подключён симулятор `Argus Studio (asrx.simulator.html)`.
- **Музыка, «Моя волна», «Мои треки», «Очередь» и «Плейлисты» (Argus Studio Standard, Шаг 4 из 5, ADR-098):**
  - Все музыкальные экраны переведены на единую табличную архитектуру (`MusicArgusShell`: закреплённый компактный мини-плеер над Рядом 1 Единой Шапки, субвкладки + переключатель `Чарт | Трекеры` с сохранением правок по каждому пресету, единое поле поиска, чипы фильтров `Все / Офлайн / Раздаются / FLAC / Понравившиеся` и период `День / Неделя / Месяц / ↻`). Классический вид и все модалки сохранены (переключатель в меню `Ещё ▾`).
  - В «Моих треках» разделены статусы (`Офлайн`, `В кэше (временно)`, `Раздаётся ↑`, `Только онлайн`), контекстно скрываются `■ Стоп` / `🔗` на автономных офлайн-треках без P2P, разделены `⤴ Убрать из списка` (сохраняет файл на диске) и `🗑 Удалить файл с диска`, добавлены очистка названия / `edition` / `raw_filename`, сворачиваемые дубликаты форматов (`FLAC` / `MP3 320` / `MP3 128`), бирюзовый heatmap для `FLAC` и приглушённый серый для `MP3 128`, левая полоса `active_row_pulse` на играющем треке и перестановка в «Очереди» (`↑↓` и вертикальный drag на `act_move_queue`).
  - Поиск музыки, «Моя волна» и запуск треков записывают пошаговые цепочки в **Activity Trace Store** (подбор, перебор источников, буфер/поток, анализ качества/ReplayGain, передача в плеер).
- **Видео/торрент/офлайн вкладки, 7 модульных зон и «Конструктор» (Argus Studio Standard, Шаг 3 из 5, ADR-097):**
  - Все видео-, торрент-, офлайн- и исторические вкладки (`search_and_top`/`search`/`top`, `releases`, `offline_downloads`/`offline_downloads_search`, `history`/`favorites`, `all_playlists`) подключены к `TabArgusShell` (`UnifiedHeader` + `HeaderStatusBar` + `UnifiedTableV2`) с независимым сохранением столбцов, ширин, порядка, сортировки, фильтров, пресета и сводок по `tab_id` (`UserData/table_v2_tabs.json`), универсальными пресетами `Минимализм`/`Расширенный`, областью `Общая ↔ Своя`, копированием вида на выбранные вкладки, дубликат-подстроками (`1080p`/`2160p`) и 2 px полосой прогресса в «Загрузках (Офлайн)». Вся существующая логика сохранена (доступно мгновенное переключение `V2 / Классический`).
  - На всех 7 зонах (`З1..З7`) добавлена компактная кнопка `⚙` (уважает режим «Скрыть кнопки ⚙» и `Ctrl+Shift+R`), открывающая `ZoneConfigModal` (сетка, капсулы, высота/ширина, видимость/порядок элементов, число рядов шапки `1–3`, перенос виджетов `З4 ↔ З7`, сброс). В «Конструкторе» появилась визуальная карта 7 зон с режимом раскладки (`🔓 Редактировать раскладку` ↔ `🔒 Зафиксировать`) и копированием JSON (`zones_state.json`).
  - Реализованы адаптивные брейкпоинты: `>= 1200 px` полный режим, `900–1199 px` правый инспектор З6 как оверлей-шторка, `< 900 px` З1 сворачивается до `52 px` иконок и З2 открывается поповером, `< 640 px` опциональный 2-строчный компактный режим.
- **Ядро единой таблицы (138 позиций) и единой шапки (Argus Studio Standard, Шаг 2 из 5, ADR-096):**
  - Добавлен декларативный мастер-каталог `138` колонок (`24` общие + `23` видео + `18` аудио + `36` торренты/P2P + `37` отдельных столбцов действий `34–40 px`), строгое однострочное правило для закреплённой слева колонки `Название`, `Auto` (скрытие приоритетов `4→3` с минимумом `Название >= 180 px`) vs `Full` (горизонтальный скролл + fade), мульти-сортировка `Shift+Click` (`1, 2, 3`), фильтры `▽`, `Group By`, древовидные подстроки, инлайн-редактирование и рейтинг `1–5★`, массовые действия (`>= 2`), панель Undo (`6 с`), направляющая `#22d3ee`, скелетоны и ПКМ-меню с показом всех скрытых действий.
  - Созданы переиспользуемые компоненты `UnifiedHeader` (Зона 3: 3-зонная геометрия с реестром `header_widgets`, фиксированной осью умного поиска `min 180 px`, переполнением `Ещё ▾`, автоскрываемым рядом 2 и опциональным рядом 3), `HeaderStatusBar` (Зона 4: строго первые слева `⚙ Шапка` и `▦ Таблица` с учётом `hide_gear_buttons`, полоса из `26` настраиваемых сводок включая предупреждение о месте на диске и правый живой индикатор с мини-логом), модалки `TableV2Modal` и `HeaderConfigModal`, оверлей `UnifiedTableV2Overlays` и атомарное хранение `table_v2_config.json` / `header_config.json`.
  - Существующие `TableConfig` (20 колонок) и `UnifiedTable` сохранены без изменений до миграции вкладок в Шагах 3–5.
- **Фундамент дизайн-системы AsrX (Argus Studio Standard, Шаг 1 из 5, ADR-095):**
  - Добавлены 6 встроенных тем Argus (`argus_graphite` по умолчанию, `midnight_slate`, `warm_obsidian`, `deep_nord`, `pure_dark`, `light_mica`), модель `design.json` v2 (18 непрерывных px-ползунков с границами, `GridMode`, единые капсулы выравнивания, декоративные слоты, `hide_gear_buttons`) и 6 атомарных Slint-примитивов (`UiSurface`, `UiControl`, `UiBadge`, `UiStatusWidget`, `UiTableRow`/`UiTableCell`, `UiSettingsRow`) вместе с глобальным состоянием `ArgusDesignState` без перерисовки текущих вкладок.
  - Внедрён 4-блочный профиль (`design.json`, `layout.json` с 5 профилями устройств / 7 зонами / 3-уровневым каскадом / diff-переопределениями вкладок / флагом `is_new`, разделённый `settings.json` `portable` + `device_local` с полной обратной совместимостью плоского формата и ссылка на SQLite `app_data.db`), атомарная запись и аварийное восстановление интерфейса по `Ctrl+Shift+R` и из меню системного трея (*«Восстановить интерфейс (Ctrl+Shift+R)»*).
  - Единый кольцевой буфер `ActivityStore` расширен метками времени `timestamp_ms`, янтарным статусом `ActivityStatus::Warn` (`! Предупр.` в статус-баре и «Реальном мониторе») и покрыт модульными тестами.
- **Единая система отслеживания действий в реальном времени: статус-бар + поп-овер и «Диагностика → Реальный монитор» (ADR-094):**
  - Внедрено единое потокобезопасное кольцевое хранилище `ActivityStore` (`activity_log.rs`, `activity_types.rs`, `activity_query.rs`: 1000 событий / 200 цепочек `#trace_id`, upsert прогресса по `update_key`) и RAII-трекер шагов `ActivityTrace` (`activity_trace.rs`, `activity_traces.rs`) — без дублирующих логгеров, с захватом стартовых `INFO`/`WARN`/`ERROR` логов `AppLogger`, переходов вкладок/хоткеев, циклов `MatriX` и пошагового перебора в Музыке, Поиске, Загрузках, Плеере, Smart TV, WebDAV и VPN/Tor.
  - В нижнем статус-баре добавлена компактная кликабельная пилюля живого состояния (`130–290 px`, шаг/таймер/`+N`) и всплывающее окно `470×326 px` в стиле Argus (`activity_popup.slint`: *Текущее | Недавнее*, «Закрепить», «Очистить», «Открыть в Диагностике ↗», раскрытие деталей шага); добавлен независимый переключатель видимости индикатора в **Конструкторе** и **Настройки → Анимации и графики**.
  - Старый логгер в **Настройки → Диагностика → Реальный монитор** заменён на живую 7-колоночную таблицу Argus (`activity_monitor.slint`, `activity_monitor_row.slint`, `activity_bridge.rs`, `activity_rows.rs`, `120 мс` dirty-троттлинг) с изменением ширины столбцов, сворачиванием цепочек `#trace_id`, фильтрами по статусу/модулю/поиску, Паузой/Автопрокруткой, записью `session_monitor.log`, скриншотами `F9` и копированием выбранной строки или всей цепочки.
- **Исправление сборки таблицы, единая иконка `AsrX` и группировка в Диспетчере задач Windows (ADR-093):**
  - Исправлены ошибки сборки Rust (`clean_media_title` в `table_config.rs`) и Slint 1.19 (`col-meta`/`row-data` в `unified_table_row.slint` и `unified_table.slint`).
  - В системном трее (`tray.rs`, `tray_32.rgba`, `tray.ico`), заголовке/классе окна (`win_icon.rs`: `WM_SETICON` + `SetClassLongPtrW` + `SetCurrentProcessExplicitAppUserModelID`) и PE-ресурсах (`build.rs` с встроенным Win32 `.res`-генератором и `app.manifest` `1.5.0.0`) везде используется единая синяя иконка `AsrX`.
  - Все дочерние модули (`TorrServer`, `rqbit`, `aria2c`, `tor`/`lyrebird`, `wireproxy`, `asrx-p2p`, `ffmpeg`, `yt-dlp`, плеер) объединены в общий Windows `GROUP_JOB` (`process_guard.rs`); опция `keep_alive_on_exit` по умолчанию отключена с однократным переподключением осиротевшего `TorrServer` под процесс `AsrX` (`manager.rs`, `bootstrap.rs`), чтобы модули группировались в `> AsrX (N)`.
- **Единая переиспользуемая таблица Argus в «Поиск и Топ» и «Раздачи» (ADR-092):**
  - Оба главных списка переведены на общий компонент `UnifiedTable` (`unified_table.slint`, `unified_table_row.slint`, `table_overlays.slint`, `table_config_panel.slint`, `table_config_state.slint`) с единой моделью `TableConfig` (`table_config.rs`, `table_types.rs`, сохранение в `AppSettings`) и мостом `table_bridge.rs` / `table_rows.rs` / `table_actions.rs`.
  - Единый каталог из 20 столбцов (`Название` закреплён слева с чистым однострочным заголовком без тегов, `Релиз / Студия`, `Трекер`, `Плейлист`, `Библ.`, `Просмотр`, `Реком.`, `КП`, `IMDb`, `Качество`, `↓ / ↑`, `Размер`, `RAM`, `Сиды`, `Личи / Пиры`, `%`, `Дата`, `Infohash`, `Заметка`, `Действия`) и 10 кнопок действий (`▶ Смотреть` + таймкод/серия, `ТВ`, `↓ Скачать`, `☆ Избранное`, `⋮`, `Все ▾`, `↗ Поделиться`, `Отметка «Просмотрено»`, `m3u`, `Удалить`); для отсутствующих полей отображается `«—»`.
  - Поддержаны клик по заголовку для сортировки `↓`/`↑`, перетягивание границы ширины с вертикальной линией `#38bdf8`, двойной клик автоширины по содержимому, перетаскивание заголовков для изменения порядка, ПКМ-меню шапки и строк, 3 пресета (*Минимализм* / *Базовый* / *Расширенный*), 2 режима ширины (*Автоматическая* / *Во всю ширину*), 3 плотности (`30 / 38 / 46 px`), отключаемая строка сводки и тепловая подсветка (`Сиды`, `Размер >= 8 ГБ`). Единая панель `TableConfigPanel` открывается кнопкой **«Столбцы»** в обеих вкладках, из ПКМ-меню шапки и в разделе **«Конструктор»**.
- **Полный Windows-бандл, портативный ZIP-апдейтер, кнопка «Отменить» в Sidecar Hub и радикальное исправление чартов/потоков музыки (ADR-091):**
  - **Сборка и автообновление всех сайдкаров (`build-windows.yml`, `bundle_sidecars_win.ps1`, `updates.rs`, `app_updater.rs`):** кэш поднят до `win-x64-bundle-v5-*`, для `rqbit.exe` добавлен резервный `cargo install rqbit --version 9.1.0 --locked`, для `ffmpeg.exe` в приоритет поставлен компактный `gyan.dev` `ffmpeg-release-essentials.zip` (~85 МБ), а шаг упаковки строго требует все 12 бинарников (`AsrX.exe`, `TorrServer-windows-amd64.exe`, `mpv.exe`, `libmpv-2.dll`, `aria2c.exe`, `rqbit.exe`, `wireproxy.exe`, `tor.exe`, `lyrebird.exe`, `yt-dlp.exe`, `ffmpeg.exe`, `asrx-p2p.exe`). Windows-апдейтер теперь выбирает `AsrX-windows-x64-portable.zip` (с проверкой `SHA-256`) и атомарно обновляет не только `AsrX.exe`, но и все встроенные бинарники без затрагивания `UserData/`.
  - **Sidecar Hub без зависаний и с отменой (`ffmpeg_tool.rs`, `sidecar_hub_extra.rs`, `sidecar_hub_state.slint`, `sidecar_hub_card.slint`, `sidecar_hub_bridge.rs`):** жёсткий таймаут заменен на `read_timeout(35s)` по застою, добавлена кнопка **«Отменить»** с мгновенной остановкой загрузки по `AbortHandle` и защитой поколений задач.
  - **Устойчивый поиск и воспроизведение чартов «Топ» в Музыке (`music_match.rs`, `music_search_yt_mirrors.rs`, `music_search_{youtube,soundcloud,web,direct}.rs`, `music_ytdlp.rs`, `music_download.rs`, `music_media.rs`, `music_wave.rs`, `music_explore.rs`, `music_fallback.rs`, `vpn_failover.rs`):** очистка имён треков от шума (`feat.`, `Remix`, `Live`, скобок) и улучшенный матчинг YouTube-заголовков; одновременная гонка `InnerTube WEB_REMIX` + `YouTube WEB` + `Piped`/`Invidious` (поддержка `MP4` и `WebM/Opus`); защита от зависания `yt-dlp` с принудительным `kill()` по wall-clock таймауту; обновление протухшего `client_id` SoundCloud на `401/403` и воспроизведение `HLS (.m3u8)` напрямую через `libmpv`; зеркала `Hitmotop`/`Sefon` с гибким парсингом кавычек; маршрутизация RU-площадок напрямую с резервом через прокси; автопробуждение AmneziaWG/Tor в режиме `Auto` и проксируемая буферизация `googlevideo.com`/`sndcdn.com`/`audius.co`/`archive.org`.

### Добавлено и обновлено (Волна 15 — Кроссплатформенный дизайн Argus: графитовая тёмная тема по умолчанию, двухколоночные настройки с поиском, верхняя/боковая навигация, 5 отключаемых спарклайнов и полная опциональность UI)
- **Исправление вылета при «Запускать сразу в трее» и сворачивании в трей (Win32 SW_HIDE vs Slint event loop lifecycle):**
  - Устранено немедленное завершение процесса `AsrX.exe` при включённом параметре «Запускать свёрнутым в трей» (`minimize_to_tray_on_start = true`) или сворачивании по крестику окна. В Slint 1.9 вызов `ui.hide()` на единственном окне приложения приводил к тому, что внутренний winit-бэкенд считал все окна закрытыми и немедленно завершал `run_event_loop_until_quit()`, вызывая преждевременный shutdown и выход из программы.
  - Добавлена функция `hide_native_window` (`torrserver_platform`), использующая прямой вызов Win32 `ShowWindow(hwnd, SW_HIDE)`. Окно скрывается из проводника, панели задач и Alt-Tab на уровне ОС Windows, в то время как winit-контекст Slint остаётся активным, а цикл обработки событий продолжает работать в фоне. При клике по иконке в трее или повторном запуске через ярлык окно мгновенно восстанавливается и фокусируется через `restore_and_focus_window(hwnd)`.
  - В обработчике `ui.window().on_close_requested()` при включённом сворачивании в трей теперь возвращается `CloseRequestResponse::KeepWindowShown` вместе с нативным `hide_native_window(hwnd)`, гарантируя, что программа не закрывается при клике на крестик.
- **Палитра, типографика и анимации (`ui_appearance.rs`, `theme.slint`, `appearance_state.slint`, `fluent_controls.slint`, `ui_controls.slint`, 8 монолинейных SVG-иконок):**
  - Установлена нейтральная графитовая тёмная тема по умолчанию (`#191919` / `#202020` / `#2B2B2B`, акцент `#4CC2FF`, светлая тема `#F3F3F3` / `#0067C0`), кроссплатформенные токены плотности (`Стандарт` / `Компакт`), базовый размер шрифта `11–20 px`, пресеты UI/моноширинного шрифтов и 3 режима анимаций (`Полные` / `Минимум` / `Выкл` — `0 мс`).
  - Добавлены Fluent-компоненты `SettingRowCard`, `SegmentedControl`, `FluentToggleSwitch`, `NumericUnitControl`, `ResetActionBtn` и `SparklineStripCard` (24-точечные анимированные столбцы, одинаково работающие на `femtovg` и `software`-рендерерах Windows/macOS/Linux/Android).
- **Двухколоночные «Параметры» с поиском (`settings_view.slint`, `settings_appearance_tab.slint`, `settings_motion_tab.slint`):**
  - Левая колонка категорий с живым поиском по русским/английским ключевым словам и вертикальным акцентным индикатором `3px`; добавлены разделы **«Система и автозапуск»** (вкладка `10`) и **«Анимации и графики»** (вкладка `11`).
  - Все новые элементы интерфейса можно включить или выключить независимо (положение навигации `Сверху`/`Сбоку`, строка поиска в шапке, графики в «Диагностике» и «Раздачах», тепловая подсветка показателей, бейджи вкладок, статус-бар, телеметрия и переключатель режимов в статус-баре) с сохранением в `settings.json`.
- **Верхняя навигация, спарклайны и мост телеметрии (`top_nav_bar.slint`, `sparkline_strip.slint`, `main.slint`, `sidebar.slint`, `statusbar.slint`, `torrent_card.slint`, `diagnostics_view.slint`, `torrents_view.slint`, `appearance_bridge.rs`):**
  - Реализована двухстрочная верхняя панель `TopNavBar` с центрируемым полем поиска (`Ctrl+F`), быстрыми кнопками (Браузер AWG/Tor, смена навигации, тема, отдельное окно, параметры) и вкладками с `2px` подчёркиванием.
  - Внедрена полоса из 5 живых графиков `SparklineStrip` (`CPU`, `Память UI`, `Кэш / Диск`, `Сеть`, `MatriX`) с мгновенным скрытием кнопкой `×` и нулевыми накладными расходами при отключении.
- **Исправления синтаксиса Slint 1.9, компиляции платформы и оптимизация памяти LLVM (`Cargo.toml`, `build-windows.yml`, `build-macos.yml`, `clipboard_line_edit.slint`, `embedded_tor.rs`, `embedded_player_ffi.rs`):**
  - Устранены объявления `let` в Slint-колбэках вставки (`clip-cache` свойство), удалены висячие запятые в списках импортов, устранены повторные импорты в `embedded_player.rs`, предупреждения Android и перемещение `state_srv` в цикле Tor SOCKS5.
  - Устранён сбой `rustc-LLVM ERROR: out of memory / Allocation failed`: для Slint UI `torrserver-ui` зафиксирован `codegen-units = 1` и `opt-level = 0` (исключает многогигабайтные проходы оптимизации LLVM по монолитному сгенерированному коду Slint без замедления рендера — `slint`/`femtovg`/`i-slint-*` остаются на `opt-level = 1`), для сторонних пакетов сохранён `codegen-units = 16`.
  - **Быстрая отправка фильма на Smart TV из Поиска (`search_result_card.slint`, `search_inspector.slint`, `search_view.slint`, `search_add.rs`, `search_bridge.rs`, `tv_cast_app.rs`):** на каждую карточку результатов поиска (кнопка «ТВ» / «На ТВ» / значок ТВ в компактном режиме) и в нижнюю панель правого обзора `SearchInspector` добавлена 1-кликовая отправка на Smart TV (DLNA) с автоматическим добавлением раздачи в MatriX. Улучшена диагностика DLNA (`ensure_tv_and_lan_bridge` теперь возвращает понятное сообщение и показывает тост, если телевизор не найден в сети), а в `qa_checklist.rs` исправлена пропущенная закрывающая скобка структуры и добавлен сценарий проверки.
  - **Встроенный пульт Smart TV, перемотка, смена аудиодорожек и режим «Старый ТВ (~10 лет)» (`dlna_cast_ctrl.rs`, `ffmpeg_probe.rs`, `tv_remux.rs`, `tv_remote_app.rs`, `tv_remote_state.slint`, `tv_remote_bar.slint`):** при отправке любого фильма/офлайн-файла на Smart TV над статус-баром появляется пульт управления: Пауза/Пуск, Стоп, перемотка по шкале времени и кнопками `-1м / -15с / +30с / +1м`, громкость и `Mute` по UPnP `RenderingControl:1`. С помощью `ffmpeg` (с 1-кликовой установкой прямо из пульта) определяются все аудиодорожки; при выборе дорожки, включении режима **«Старый ТВ (TS/AAC)»** или отказе ТВ от прямой DLNA-перемотки поток автоматически переупаковывается на лету через `/tv-remux/` в MPEG-TS со стерео AAC 192 kbps (убирает проблемы DTS/TrueHD/MKV на старых Samsung/LG/Sony ~2013–2016 гг.) и перематывается с нужной секунды без разрыва таймлайна.
  - **Ускорение и разделение GitHub Actions (`release.yml`, `build-*.yml`, ADR-078, ADR-082):** в `Cargo.toml` по умолчанию выставлен профиль Fast Release (`lto = "off"`, `opt-level = 1`, `codegen-units = 16` для `infra`/`app`/зависимостей; для `torrserver-ui` — `opt-level = 0`, `codegen-units = 16`), в `build-windows.yml` добавлены предварительная изолированная сборка `torrserver-ui` (без конфликта по ОЗУ с `torrserver-infra` и без двойной пересборки зависимостей), `CARGO_INCREMENTAL: "0"`, встроенный `rust-lld.exe` и кэш `dist-win-x64`. В `release.yml` убран автозапуск на каждый `push` в `main` и добавлены флаги `build_windows`, `build_macos`, `build_android`, `macos_universal` (по умолчанию быстрый `arm64`), `skip_bundle` (без упаковки `mpv`/сайдкаров) и `run_tests`.
  - **Надёжность DLNA/LAN-моста для Philips (`dlna_cast.rs`, `tv_cast_app.rs`, `tv_remote_app.rs`, `lan_bridge_*.rs`, ADR-082):** отключён keep-alive пул UPnP (`Connection: close`), добавлены пауза `150 мс` после `Stop`, повтор `SetAVTransportURI`/`Play` и автоматический SSDP-перепоиск при смене порта ТВ (например, `49153`). Ошибки чтения upstream-потока теперь фиксируются в телеметрии LAN-моста, а `WakeLock` поддерживается глобально во время любой активной трансляции (не только на вкладке «Загрузки»).
  - **Радикальное ускорение сборки `torrserver-ui` (`shared_popups_*.slint`, `ui_controls.slint`, `clipboard_line_edit.slint`, `split_pane.slint`, `main.slint`, ADR-083):** после замера `slint-build` (`8.7s`, но **`136.4 МБ`** сгенерированного Rust-кода) ~109 встроенных `PopupWindow` из `SelectDropdown` (78×) и `ClipboardLineEdit` (31×) вынесены в единый `SharedPopupsOverlay` на уровне `MainWindow`; из `SplitPane` убрано дублирование 5 тяжёлых экранов (`SearchView`/`DownloadsView`/`HistoryView`/`DiagnosticsView`/`AboutView`) — заменено на лёгкую сводку с кнопкой «Открыть в основном окне». Версия Slint оставлена на `1.9` из-за конфликта `typed-index-collections` (`i-slint-compiler 1.19` требует `^3.2`, а `arti-client 0.26` фиксирует `~3.1.0`).
  - **Замена Fluent `LineEdit`/`ScrollView` и удаление `drop-shadow-*` (`lite_widgets.slint`, 62 `.slint`-файла, ADR-084):** после снижения генерации до `87.1 МБ` (`6.8s`) все **81** `LineEdit` и **56** `ScrollView` переведены на лёгкие `LiteLineEdit` (`TextInput`) и `LiteScrollView` (`Flickable` с оверлей-ползунками `4px` без петель привязок), а 45 строк `drop-shadow-*` удалены (оставлены чёткие рамки). Импорт `std-widgets.slint` остался только в 7 файлах (`ListView`, `Slider`, `Palette`).
  - **Переход на Slint `1.19`, удаление `arti-client 0.26`, устранение 5 двойных вставок и `FlexboxLayout` (ADR-085):** после замера `81.8 МБ` (`6.5s`) удалена неиспользуемая по умолчанию фича `embedded-tor` / `arti-client 0.26` (везде работает внешний `tor` sidecar), что разблокировало `slint`/`slint-build = "1.19"` с более компактным кодогеном `1.18+` и встроенным `FlexboxLayout`. Убраны 5 двойных вставок тяжёлых компонентов (`SearchSettingsCard` из `SearchView`, второй `SearchInspector`, второй `CommunityDrawer`, `SidebarConsole` из `MobileDrawer`, второй `StatusBar` в `main.slint`). В 10 карточках и секциях настроек (`search_settings_card`, `tor_settings_section`, `p2p_settings_card`, `engine_settings_card`, `vpn_settings_card`, `sync_security_card`, `storage_downloads_card`, `metadata_settings_card`, `storage_manager_card`, `engine_tuning_section`) дубли `if compact / if !compact` схлопнуты в 35 адаптивных `FlexboxLayout` (`if compact/narrow-pane`: `212` → `137`).
  - **Пакет исправлений UI, Музыки, отдельного окна плеера, Онлайн-монитора `F9` и полного Windows-бандла (ADR-086):**
    - На десктопе встроенный видеоплеер переведён в отдельное окно ОС (`osc=yes`, родные хоткеи) без зависания главного окна.
    - В «Диагностике» возвращён и встроен **Онлайн-монитор** с записью действий/клавиш в `UserData/Logs/session_monitor.log` и скриншотами окна по **`F9`** (`UserData/Screenshots/*.png`, без новых крейтов).
    - Исправлены: пустая левая колонка категорий в «Настройках», сжатый поиск / клик выбора / кнопки действий / путь `aria2c` в «Загрузках», выход длинных тостов за край окна, подпись ротации лога (`10 МБ × 5`), сброс вкладки «Мои треки» на «Мою волну», сырые URL в ошибках Музыки, подсказка при отсутствии `rqbit.exe` и ошибки сборки `tv_cast_app.rs` / `music_fallback.rs` под Slint `1.19`.
    - В CI (`release.yml`, `build-windows.yml`) включена упаковка `mpv.exe`, `libmpv-2.dll`, `tor.exe`, `lyrebird.exe`, `rqbit.exe` (решает откат `librqbit` на `MatriX`), `aria2c.exe`, `asrx-p2p.exe` (с автосборкой при отсутствии ассета), `TorrServer-windows-amd64.exe`, `wireproxy.exe` и `yt-dlp.exe` на `push` в `main` с кэшем `win-x64-bundle-v2-*`.
  - **Глубокий лог Онлайн-монитора, закрытие окна `libmpv`, верхнее меню Настроек, автопереход «Моих треков» и CI `asrx-p2p.exe` (ADR-087):**
    - Онлайн-монитор теперь зеркалирует **все** события `AppLogger` (`INFO`/`WARN`/`ERROR` с миллисекундами, буфер 500 строк, троттлинг UI, шапка-снимок состояния при копировании).
    - Отдельное окно встроенного видеоплеера (`libmpv`) корректно закрывается по крестику/`q` (`keep-open=no` + опрос `mpv_wait_event` / `MPV_EVENT_SHUTDOWN`).
    - Блок категорий Настроек перенесён наверх (`FlexboxLayout`), убран дубль карточки обновлений из «Язык и внешний вид», добавлены разделы **«Диагностика»** (`12`) и **«О программе»** (`13`) прямо внутри Настроек.
    - В «Моих треках» при запуске любого трека остаток списка ставится в очередь (автоматический переход #1 → #2 → … → #N); провайдеры Hitmotop, Sefon, SoundCloud и YouTube Music больше не скрывают сетевые/HTTP ошибки, а fallback повторяет запрос с перевёрнутым порядком и пишет подробную трассировку в Онлайн-монитор.
    - `build-asrx-p2p.yml` публикует `asrx-p2p-latest` для успешно собранных платформ без блокировки Windows; резервная сборка `asrx-p2p.exe` в `build-windows.yml` явно падает при ошибке вместо тихого пропуска.
  - **Встраивание `ffmpeg` и исправление упаковки `rqbit` в сборках (ADR-088):**
    - В Windows-сборку (`bundle_sidecars_win.ps1`, `build-windows.yml`) встроен статический `ffmpeg.exe` (`BtbN/FFmpeg-Builds` с резервами `latest` и `gyan.dev`), исправлена загрузка `rqbit.exe` по прямому URL `ikatson/rqbit/releases/latest/download/rqbit.exe`, ключ кэша поднят до `win-x64-bundle-v3-*`, `ffmpeg.exe` добавлен в проверку архива.
    - В macOS-сборку (`bundle_sidecars_macos.py`) добавлена загрузка статического `ffmpeg` (`eugeneware/ffmpeg-static`) с включением в `merge_universal` и исправлена загрузка `rqbit-osx-universal`.
  - **Устранение пропущенных сайдкаров (`rqbit`, `Tor + lyrebird`, `ffmpeg`, `asrx-p2p`), починка кнопки «Установить» и удаление дублей из меню (ADR-089):**
    - В `build-windows.yml` ключ кэша поднят до `win-x64-bundle-v4-*`; шаги упаковки `libmpv`/`mpv.exe` и `bundle_sidecars_win.ps1` теперь проверяют наличие каждого файла даже при cache hit и докачивают только недостающие бинарники (устранён эффект «отравленного кэша»).
    - В `bundle_sidecars_win.ps1` исправлен подбор `rqbit` (учёт Rust-трипла `x86_64-pc-windows-msvc`, сканирование последних 10 релизов, пропуск `.msi`) и добавлен многоступенчатый поиск версии Tor Expert Bundle (`aus1.torproject.org` → листинг `dist.torproject.org` → резерв `16.0.4`, с `archive.torproject.org`).
    - Во встроенных установщиках (`sidecar_hub.rs`, `sidecar_hub_extra.rs`, `tor_pt_installer.rs`, `ffmpeg_tool.rs`): кнопка «Установить» для Tor теперь скачивает и распаковывает **весь** Tor Expert Bundle (`tor.exe` + `lyrebird.exe` + `geoip`/`geoip6`), для `rqbit` добавлены сканирование релизов и распаковка `.zip`/`.tar.gz`, для `ffmpeg` — проверка HTTP-статуса и резервы BtbN direct / `gyan.dev` (с `.sha256`), для `asrx-p2p` — прямой fallback при лимите GitHub API (HTTP 403/429).
    - Из главного левого меню (`sidebar.slint`), верхней панели вкладок (`top_nav_bar.slint`) и мобильного меню (`mobile_drawer.slint`) убраны дублирующие пункты «Диагностика» и «О программе» (доступны внутри «Настроек»).




  - **Отвязка `asrx-p2p` от `torrserver-core` (`crates/asrx-p2p/Cargo.toml`, `storage/mod.rs`, `p2p_bridge.rs`):** удалена единственная зависимость 15k-строчного P2P-крейта от `torrserver-core` (`StorageStatsProvider` перенесён в адаптер `torrserver-app::p2p_bridge` поверх `sqlite_family_size`/`dir_size_and_count`), чтобы правки в `core` больше не пересобирали `asrx-p2p`.
  - **Лёгкая оболочка Rust + Slint и предустановленные sidecar-бинарники (ADR-072):** тяжёлые встроенные движки (`librqbit`, `arti-client`, `boringtun`/`smoltcp`, `rodio`/`symphonia-all`) вынесены из сборок по умолчанию в opt-in фичи. По умолчанию работают готовые внешние бинарники: `rqbit` (`sidecar.rs`/`sidecar_http.rs`), `tor` + `lyrebird` (`external_tor.rs`), `awg-proxy`/`wireproxy` (`external_awg.rs`), `aria2c`, `MatriX` и аудио на `libmpv` (`audio_player_mpv.rs`, `vid=no`). Скрипты CI (`.github/scripts/bundle_sidecars_{win.ps1,macos.py,android.sh}`) сразу встраивают доступные бинарники во все платформы (включая Android W^X `jniLibs/arm64-v8a/lib*.so`); обновления из «Настроек» (`UserData/`) имеют приоритет над встроенными копиями.
  - **Sidecar Hub, автосон 10–15 мин, защита от зомби-процессов, SHA-256 и опциональный `ffmpeg` (ADR-073):**
    - При старте запускается только `MatriX`; `rqbit` просыпается при открытии «Загрузок» или постановке торрента (автосон 10 мин), `aria2c` засыпает через 10 мин, `Tor` — через 15 мин, `yt-dlp` и `ffmpeg` работают разово.
    - На Windows все дочерние сайдкары (кроме `MatriX` при «Оставлять в памяти») привязаны к единому Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`); на macOS/Android/Linux ведутся PID-файлы `UserData/pids/` с безопасной очисткой зависших процессов при старте (по маркеру командной строки).
    - В **Параметры → Система и автозапуск** добавлена сводная карточка **Sidecar Hub** для 8 модулей (`MatriX`, `rqbit`, `Tor`, `AmneziaWG`, `aria2c`, `yt-dlp`, `libmpv`, опциональный `ffmpeg`): статус и порт, источник (`Встроенный`/`UserData/`/`Системный`), версия, прогресс, кнопка **«Обновить»** (HTTPS + SHA-256 до записи на диск) и **«Откатить к встроенному»** (строго внутри `UserData/`).
    - Добавлена поддержка опционального статического `ffmpeg` (кадры превью, `--ffmpeg-location` для `yt-dlp`, транскодирование звука для ТВ).
  - **Ускорение компиляции `asrx-p2p` в CI (ADR-074):** для крейта `asrx-p2p` в `Cargo.toml` задана параллельная кодогенерация `codegen-units = 16` и `opt-level = 1`, устраняющая затяжное бутылочное горлышко компиляции монолитного P2P-модуля на 2-ядерных Windows-раннерах GitHub Actions.
  - **Готовые встроенные плееры из коробки (ADR-075):** на Windows и macOS в сборку дополнительно включён портативный исполняемый файл `mpv.exe` / `mpv` (рядом с `libmpv`, с перепривязкой dylib на macOS), а на Android встроен официальный **AndroidX Media3 (ExoPlayer 1.4.1)** (`ExoPlayerActivity.kt`) с готовым OSD, выбором дорожек/субтитров, жестами яркости/громкости, двойным тапом `±10 с` и кнопкой «Внешний ↗». По умолчанию воспроизведение запускается сразу во встроенном готовом плеере с сохранением позиции; переключение на внешний плеер доступно в Настройках.
  - **Вынос `asrx-p2p` в отдельный sidecar-бинарник (ADR-076):** P2P-модуль переведён в самостоятельный процесс (`asrx-p2p.exe` / `asrx-p2p` / Android `libasrx_p2p.so`) с loopback HTTP/1.1 JSON API (`127.0.0.1` + одноразовый Bearer-токен) и убран из default-фич `crates/app`, чтобы обычные сборки `AsrX` больше не перекомпилировали `asrx-p2p` каждый раз. Отдельный workflow `.github/workflows/build-asrx-p2p.yml` запускает `test-p2p` (`cargo test -p asrx-p2p --lib`), следит также за `Cargo.toml`/`Cargo.lock` и публикует `asrx-p2p-latest` только при правках в `crates/asrx-p2p/**`, тогда как основные CI (`build-windows.yml`, `build-macos.yml`, `build-android.yml`) исключают `asrx-p2p` из тестовых прогонов. В режиме sidecar подключены все семейные/исторические колбэки (`p2p_sidecar_family.rs`: «печатает…», голосовые, фото, реакции, поиск, догрузка истории, синхронизация `settings.p2p` при старте и события `search_results`/`message_edited`/`message_deleted`/`typing_changed`/`reaction_received`/`voice_note_received`), исправлен флаг `read_only` для `community-ru`, добавлен реальный опрос `asrx-p2p --version` в **Sidecar Hub** (`sidecar_hub.rs`) и отображение статуса `bootstrap_cache.json` в `p2p_updater_host.rs`. Исправлены импорт `QuorumKeySet` (`crate::crypto::QuorumKeySet`) в `daemon/mod.rs` и опечатка `startsWith("magnet:")` в Android `WebViewActivity.kt`. Опция `p2p-community` оставлена как opt-in резерв.
  - **Закрытие критических пробелов релиза (Sidecar-паритет, Eco-индекс, macOS `x64`/`universal` MPV и Android ExoPlayer Auth + позиция):**
    - Полный паритет UI/событий в режиме sidecar (`p2p_sidecar_cache.rs`, `p2p_sidecar_prefs.rs`, `p2p_sidecar_events_extra.rs`, `p2p_sidecar_events.rs`, `p2p_sidecar_ui.rs`): локальный кэш реакций и `peer_prefs`/WoT-доверия, фильтры и поиск комнат, карточка пира, личный чат `1-на-1`, глобальный FTS5-поиск, сортировка каталога, ручное раскрытие malware-предупреждений, ОС-уведомления на входящие сообщения и загрузка файлов.
    - **Eco-режим и реальный bootstrap (`p2p_index_ro.rs`, `p2p_updater_host.rs`, `p2p_sidecar.rs`):** при выключенном `asrx-p2p` поиск FTS5 по `torrents_index.db` и подсчёт записей в экране «Хранилище» работают через лёгкий read-only (`?mode=ro`) SQLite-ридер; `check_cold_start_bootstrap_async` загружает `bootstrap.json` (GitHub Releases → DoH TXT через `HybridVpnManager`), атомарно сохраняет `bootstrap_cache.json` и передаёт `update_relays` работающему `asrx-p2p`.
    - **macOS `x64` и `universal.dmg` (`bundle_macos_mpv.py`, `build-macos.yml`):** добавлена загрузка бутылок Homebrew `mpv`/`libmpv` для `Intel x64` (GHCR) и слияние толстых бинарников (`lipo -create`) для `arm64`, `x64` и `universal.dmg` без конфликтов с общими `.dylib` от `aria2c`.
    - **Android ExoPlayer Basic Auth и синхронизация «Продолжить» (`ExoPlayerActivity.kt`, `MainActivity.kt`, `android_video.rs`, `player_ipc.rs`, `playback_ipc.rs`):** проброс `Authorization: Basic ...` из `user:pass@` в `DefaultHttpDataSource.Factory` (с очищенным URI для Media3) и периодическая JNI-синхронизация позиции/длительности (плюс фиксация финальной позиции при закрытии) в SQLite `playback_positions`, карточки раздач и Smart LAN Bridge.

### Добавлено и обновлено (Волна 14 — Исправление буфера обмена и шторки «Сообщества», UI-поток GPU-плеера `libmpv`, фильтр музыки, цепочка 9 музыкальных источников + свой URL, диагностика P2P/Tor)
- **Буфер обмена и правая шторка «Сообщества» (`clipboard_line_edit.slint`, `community_drawer.slint`, `community_chat_view.slint`, `community_message_bubble.slint`, `community_modals.slint`, `community_top_bar.slint`, `community_catalog_view.slint`, `p2p_ui_community.rs`):**
  - Внедрён компонент `ClipboardLineEdit` с поддержкой `Ctrl+V / C / X` (включая русскую раскладку `М / С / Ч`), кнопкой вставки из буфера и меню `⋮`; на пузырьках сообщений добавлены контекстное меню ПКМ и быстрые кнопки копирования текста, `magnet:` и P2P-билета.
  - Исправлены большие вертикальные разрывы в правой шторке (`Файлы / Комната / Закладки / P2P`) и добавлена подсказка про работу `Relay-only` vs LAN mDNS.
- **Встроенный GPU-плеер `libmpv` без зависаний и обрезки (`embedded_player_gpu.rs`, `embedded_player_ffi.rs`, `embedded_player.rs`, `embedded_player_bridge.rs`, `embedded_player_wire*.rs`, `embedded_player_overlay.slint`):**
  - Создание, масштабирование (`GetClientRect` + кэш координат) и удаление дочернего Win32 `HWND` (`SS_BLACKRECT`, `keepaspect=yes`) перенесены строго на UI-поток Slint — устранены зависание приложения, обрезка `960×540` в левом верхнем углу и просвечивание списка раздач (`#05070B`).
- **Цепочка музыкальных площадок, 3 новых источника и свой парсер (`music_providers.rs`, `music_search_extra.rs`, `music_search_direct.rs`, `music_fallback.rs`, `music_wave.rs`, `music_explore.rs`, `music_settings_card.slint`):**
  - При ошибке воспроизведения трека из Топ-чарта или поиска выполняется автоматический перебор включённых площадок строго по совпадению трека (`match_score > 0`) без молчаливого переключения на случайную песню; если трек не найден — выводится понятная ошибка со списком проверенных источников.
  - Добавлены 3 бесключевых источника (**Audius API**, **Internet Archive**, **Drivemusic**), настраиваемый пользовательский шаблон URL `{query}` (JSON / HTML `.mp3`), переключатели и приоритет `↑`/`↓` в **Настройки → Музыка**.
- **Фильтрация музыки из фильмов и диагностика P2P/Tor (`genres.rs`, `music_state.rs`, `cold_start.rs`, `p2p_updater_host.rs`, `embedded_tor.rs`):**
  - Устранено ложное попадание музыки в «Раздачи» (исправлен маркер `"ts "`, расширены RU/EN маркеры, персистируется `music_radio_hashes.json`).
  - Убрана сырая ошибка `os error 2` при отсутствии `bootstrap_cache.json` и добавлено сохранение/логирование реальной причины сбоя `arti_client` при `.onion`-запросах.

### Добавлено и обновлено (Волна 13 — Вкладки «Инструкция» и интерактивный «Чек-лист (QA)» в «О программе», фиксы P2P-каталогов/live-обновлений и регламент актуализации при каждом релизе)
- **«О программе» — «Инструкция» и «Чек-лист (QA)» (`about_guide_tab.slint`, `about_qa_tab.slint`, `secondary_views.slint`, `qa_checklist.rs`, `diagnostics_bridge.rs`):**
  - Вкладка **«Инструкция»**: понятное руководство для новичков и памятка по правильной работе модулей (Первый старт / Eco-режим, MatriX vs Офлайн-загрузки и `libmpv`, «Моя волна»/Топ-чарты/офлайн-музыка, личный E2EE-чат/группы/каталоги/10k-шардинг, Браузер/Tor/`.onion`/перехват `.torrent`, бэкапы и автообновления).
  - Вкладка **«Чек-лист (QA)»**: 11 пошаговых сценариев проверки работы с сохранением отметок (`Работает / Баг / Пропуск`) и кнопкой **«Копировать отчёт (для чата)»** для мгновенного разбора найденных багов.
  - Зафиксировано в `AGENTS.md` (Правило 7) и `.github/workflows/release.yml`, что при каждом новом релизе «Инструкция» и «Чек-лист (QA)» обязательно обновляются вместе с `CHANGELOG.md`.
- **Исправления P2P-сообщества и пользовательских каталогов (`worker_state.rs`, `worker_rooms.rs`, `worker_ops.rs`, `worker_ops_extra.rs`, `worker_security.rs`, `p2p_ui_community.rs`, `community_modals.slint`):**
  - Общая комната «Русскоязычное сообщество» (`community-ru`) открыта для отправки сообщений всеми участниками (с автомиграцией существующих БД).
  - Личные/клубные комнаты типа **«Каталог»** теперь строго изолированы по `room_id`, синхронизируются по P2P (`SyncRequest` + `SyncStore`), открываются сразу после создания и поддерживают описание раздачи в форме публикации.
  - Удалённые правки сообщений, удаления и голосования доверия (`+1 / Спам / Вирус`) обновляют открытую комнату и каталог в реальном времени без перезахода.

### Добавлено и обновлено (Волна 12 — Tor/`.onion` и `.torrent` во внутреннем браузере macOS/Android, Basic Auth в `libmpv`, P2P 10k-автошардинг и бэкап `chat.db`, предбуферизация музыки на Android, статус парсеров и E2EE фото/реакции в чате)
- **Внутренний браузер и `libmpv` (`webview_macos.rs`, `MainActivity.kt`, `WebViewActivity.kt`, `embedded_player.rs`, `embedded_player_bridge.rs`):**
  - На macOS подпроцесс `--internal-webview` маршрутизируется через `wry::ProxyConfig` (`ASRX_WEBVIEW_PROXY` для `.onion`/Tor/AWG) и перехватывает `.torrent`, `dl.php?t=` и `download.php` + `passkey=`.
  - На Android передаётся прокси `EXTRA_PROXY` в `WebViewActivity` (c применением `ProxyController` через reflection и подсказкой включить Tor для `.onion`); для защищённого Basic Auth потока MatriX заголовок `Authorization` передаётся в `libmpv` через `http-header-fields`.
- **P2P на 10 000 участников, автодогонка и единые бэкапы (`worker_rooms.rs`, `worker_security.rs`, `worker_ops.rs`, `local_backup.rs`, `webdav_sync.rs`):**
  - Подключён автоматический гео-шардинг (`ShardPolicy`) для комнат до 10 000 участников и автоматический запрос недостающих сообщений `SyncRequestPacket` при открытии комнаты.
  - База чатов и контактов `p2p_chat.db` добавлена в полный локальный бэкап, откат перед обновлением и синхронизацию WebDAV.
- **Музыка на Android, плейлисты и диагностика парсеров (`music_media.rs`, `music_wave.rs`, `db_music_sync.rs`, `music_search_direct.rs`, `music_search_tab.slint`):**
  - Включена фоновая предбуферизация следующего трека «Моей волны» на Android (с ограничением `25 МБ` для торрентов), добавлено слияние пользовательских плейлистов `custom_playlists` в `music_sync.json` и отображение живого статуса парсеров (`Hitmotop`, `Sefon`, `SoundCloud`, `YouTube`, `yt-dlp`) под поиском.
- **Семейный чат P2P и фоновая служба Android (`worker_media.rs`, `community_message_bubble.slint`, `community_chat_view.slint`, `p2p_ui_family.rs`, `p2p_ui_sink.rs`):**
  - Добавлены E2EE-фотографии до `160 КБ` (кнопка `🖼`, миниатюра и лайтбокс по клику), быстрые реакции `👍 ❤️ 😂 🔥` на сообщения и удержание `ForegroundService` на Android при активном P2P.

### Добавлено и обновлено (Волна 11 — Упаковка `libmpv` на macOS/Android и фикс `exit 143`, безопасность и синхронизация P2P, запись голосовых с микрофона, автоскрытие курсора и Android watchdog)
- **Сборка и бандлинг `libmpv` (`bundle_macos_mpv.py`, `build-macos.yml`, `build-android.yml`):**
  - **macOS:** рекурсивная упаковка `libmpv.2.dylib` и всех зависимых Homebrew `.dylib` в `Contents/Frameworks/` с переписыванием путей через `install_name_tool` и обязательной проверкой `otool -L`.
  - **Android:** увеличен swap до `6 ГБ`, задан `timeout-minutes: 60`, отключён `CARGO_PROFILE_RELEASE_DEBUG` против сбоя `exit code 143`, добавлена проверка `NEEDED`-зависимостей `libmpv.so` через `llvm-readelf -d`.
- **Безопасность и синхронизация P2P (`worker_security.rs`, `worker_ops_extra.rs`, `worker_rooms.rs`):**
  - Реализована обработка входящих `BanEvent`, `KeyRotation`, `KeyRequest`, `KeyGrant`, `AdminUpdate`, `RoomPin`, `SyncRequest` и `SyncResponse` с проверкой подписей и сохранением в SQLite; `kick_peer` сразу сохраняет бан и ротацию ключа локально.
- **Живая запись голосовых заметок (`voice_recorder.rs`, `VoiceRecorderHelper.kt`, `p2p_ui_family.rs`, `community_chat_view.slint`):**
  - Кнопка `🎤` записывает голос прямо с микрофона до 60 с (Windows WinMM WAV, Android `MediaRecorder` AAC, macOS/Linux CLI-рекордеры) с таймером `■ 0:00` и автоматическим fallback на выбор файла.
- **Плеер `libmpv`, фоновая музыка и предупреждения (`embedded_player.rs`, `embedded_player_overlay.slint`, `embedded_player_bridge.rs`, `music_wave.rs`, `sync_security_card.slint`, `engine_settings_card.slint`):**
  - Добавлено автоскрытие курсора при простое (Slint + `libmpv` `cursor-autohide`), Android-таймаут первого кадра (`10 с`) с переходом к внешнему плееру, удержание `ForegroundService` между треками, предупреждение о привязке Windows DPAPI для флешек и подсказка про `librqbit`/удалённый MatriX при ограничениях W^X.

### Добавлено и обновлено (Волна 10 — Исправление поиска «Загрузок» и тегов музыки, семейный P2P-чат с E2EE/голосом/«печатает»/уведомлениями ОС, стабилизация `libmpv` и ускорение музыки)
- **Поиск в «Загрузках» и теги музыки (`downloads_search_panel.slint`, `downloads_filterbar.slint`, `downloads_inspector_tabs.slint`, `music_filter.rs`):**
  - Исправлен схлопнутый список результатов (`ScrollView`), убраны дублирующиеся элементы, починена кнопка `← Офлайн загрузки`, расширены обрезанные списки, уточнён бейдж RuTracker и русифицирован инспектор загрузок.
  - Исправлен ложный разбор названий папок как исполнителя треков (например, `Йети / Адрес`).
- **Семейный P2P-чат через интернет (`e2ee_envelope.rs`, `worker_family.rs`, `p2p_ui_family.rs`, `p2p_ui_sink.rs`, `community_*.slint`):**
  - Реальное сквозное шифрование `XChaCha20Poly1305` (`asrx-e2ee:v1:...`), обновлённые приглашения `InviteTicketV2` (`asrx-invite://v2/...` + поддержка `v1`) и 1-кликовая карточка контакта `ContactTicket` (`asrx-contact://v1/...`).
  - Статус «печатает» (автосброс 5 с) и голосовые заметки (до `28 КБ` напрямую или до `12 МБ` по `FileTicket`, встроенное прослушивание) — работают **только в небольших личных/приватных чатах (≤ 12 участников)** и отключаются в **Сообщество → Сеть**.
  - Отметки прочтения `✓✓ Прочит.` и нативные системные уведомления ОС при новых сообщениях (с учётом отключения звука комнаты и опции в настройках).
- **Стабилизация встроенного плеера `libmpv` (`embedded_player_bridge.rs`, `embedded_player_overlay.slint`, `embedded_player_wire.rs`):**
  - Исправлено DPI-масштабирование видеоокна Windows и заполнение экрана при скрытии панели управления, защищён фокус поля ввода таймкода, добавлено автоскрытие панели, исправлен `shuffle` и добавлен экран ошибки обрыва потока с кнопками «Открыть во внешнем плеере» и «Закрыть».
- **Ускорение и устойчивость «Моей волны» (`music_wave.rs`):**
  - Предзагрузка следующего трека стартует через 6 с проигрывания или за 20 с до конца (даже при неизвестной длительности), защищена от очистки кэша и автоматически повторяет временный сбой прямого HTTP-потока (1 повтор через 450 мс).

### Добавлено и обновлено (Волна 9 — Полнофункциональный встроенный плеер `libmpv`: вариант Б `vo=gpu` + адаптивный SW RGBA, аудио/EQ, субтитры, видеофильтры, главы, закладки, плейлисты и HUD статистики)
- **Вариант Б рендера (`embedded_player_ffi.rs`, `embedded_player.rs`, `embedded_player_bridge.rs`, `players_settings_card.slint`):**
  - Добавлен переключатель режима рендера **`Авто / GPU (vo=gpu) / SW (RGBA)`** и **`Память поз.: ВКЛ/ВЫКЛ`** в **Настройки → Плееры**.
  - На Windows реализован аппаратный `vo=gpu` в дочернем Win32 `HWND` без копирования кадров через CPU; на macOS/Linux — нативное `vo=gpu` окно под управлением Slint-панелей; на Android и в резервном режиме — адаптивный программный `MPV_RENDER_API_TYPE_SW` с dirty-флагом (обновление только при новом кадре).
- **Полный набор функций Волны 1 и Волны 2 (`player_models.rs`, `db_player.rs`, `embedded_player_{filters,queries,cmds,wire,wire_media}.rs`, `embedded_player_{stats_hud,audio_panel,sub_video,panels,overlay}.slint`):**
  - *Навигация и окно:* транспорт `⏮ -1м -10с -5с Пуск E +5с +10с +1м ⏭`, покадровый шаг, переход по точному таймкоду, скорость `0.25×–4×`, горячие клавиши (`Space`, `←/→`, `Shift+←/→`, `↑/↓`, `M`, `F`, `E`, `I`, `J/K`, `G/H`, `[/]`, `Backspace`, `Esc`), двойной клик fullscreen, «Поверх», «Рамка» (borderless), PiP и SQLite-закладки по таймкодам.
  - *Звук:* выбор дорожек + внешний аудиофайл, усиление громкости до 200%, `mute`, задержка `J/K`, 10-полосный эквалайзер с пресетами, нормализация (`dynaudnorm`), стерео-режимы и выбор устройства вывода.
  - *Субтитры и видео:* встроенные и внешние субтитры, двойные субтитры (`secondary-sid`), задержка `G/H`, масштаб/позиция/фон, главы MKV/MP4, аспект (`Auto/16:9/4:3/21:9`), зум/кроп, поворот `90°`, отражение, яркость/контраст/насыщенность/гамма, деинтерлейсинг, шумоподавление, резкость, переключение HW/SW декодера и скриншот кадра в `UserData/Downloads/Screenshots/`.
  - *Плейлисты, MatriX и статистика:* боковая панель `Серии / Звук / Субт. / Видео / Главы / Метки`, фильтр очереди и сохранение `.m3u`, повтор (`Выкл/1/Все`), случайный порядок, «Стоп после текущей», буферизация MatriX (`128MiB/64MiB`, `reconnect=1`) со шкалой кэша на таймлайне и оверлей статистики (`I` / `ℹ Инфо`).

### Добавлено и обновлено (Волна 8 — Встроенный плеер `libmpv`, перехват `.torrent`/`magnet:`, фиксы Tor `.onion` 502 и YouTube Music, P2P-инвайты, быстрые папки Windows)
- **Встроенный кроссплатформенный видеоплеер `libmpv` (`embedded_player_ffi.rs`, `embedded_player.rs`, `embedded_player_bridge.rs`, `embedded_player_state.slint`, `embedded_player_overlay.slint`, `players_settings_card.slint`):**
  - Добавлена интеграция `libmpv` через динамическую загрузку (`LoadLibraryW`/`dlopen`) с программным RGBA-рендером прямо внутри окна Slint и оверлеем управления (пауза, перемотка, громкость, `±10 с`, переход во внешний плеер с текущего таймкода).
  - В **Настройки → Плееры** добавлен переключатель **«Встроенный плеер MPV (рекомендуется) / Внешний плеер»** со статусом найденной библиотеки и автоматическим fallback на внешний плеер при отсутствии `libmpv`.
  - Автоматическая синхронизация позиции просмотра с SQLite `playback_positions`, карточками и Lampa timeline.
  - Обновлены GitHub Actions (`build-windows.yml`, `build-macos.yml`, `build-android.yml`) для автоматического бандлинга `libmpv-2.dll`, `libmpv.2.dylib` и `libmpv.so` (`arm64-v8a`) с безопасным предупреждением при недоступности внешнего зеркала.
- **Перехват `.torrent` и `magnet:` во встроенном браузере (`browser_choice_modal.slint`, `browser_bridge.rs`, `search_webview.rs`, `webview_win.rs`, `webview_macos.rs`, `WebViewActivity.kt`):**
  - Перехваченные `.torrent` сохраняются в `UserData/Downloads/torrents_tmp/`; для `.torrent` и `magnet:` открывается общее окно выбора («В MatriX» / «Скачать офлайн» / «В оба» / «Сохранить файл»).
- **Исправления Tor `.onion` HTTP 502 (`embedded_tor.rs`, `http_proxy.rs`, `webview_win.rs`):**
  - Увеличен таймаут `.onion` до 60 с + повторная попытка, добавлена проброска тел POST-запросов (до 16 МБ), русскоязычная HTML-страница диагностики 502 и изолированный профиль WebView2 при работе через прокси.
- **YouTube Music (`music_search_youtube.rs`, `music_download.rs`, `music_actions.rs`, `music_media.rs`):**
  - Обновлены клиенты InnerTube (`ANDROID_VR`, `ANDROID_MUSIC`, `IOS`, `VISIONOS`), резервные `Piped`/`Invidious` и вынесена проксируемая загрузка потоков с браузерными заголовками (`Referer`/`Origin`) против HTTP 403.
- **P2P-приглашения, быстрые папки Windows и читаемый `CHANGELOG.md`:**
  - В панели «Комната» добавлена генерация и копирование `asrx-invite://v1/...`, кнопка `+` подписана как «Новая».
  - В Windows открытие/показ файлов переведены на нативный Win32 Shell API (`SHOpenFolderAndSelectItems` / `ShellExecuteW`).
  - Добавлено форматирование `CHANGELOG.md` без сырой Markdown-разметки для экрана «О программе».

### Добавлено и обновлено (Волна 7 — Единое 4-зонное рабочее пространство «Загрузки (Офлайн)», инспектор файлов, карантин безопасности, BLAKE3-верификация и интеграция поиска)
- **Единое 4-зонное пространство «Загрузки (Офлайн)» (`downloads_{topbar,filterbar,view,inspector,inspector_tabs,inspector_engine_tabs,modals}.slint`):**
  - **Зона 1 (~44px TopBar):** чип активного движка и живой скорости, индикатор свободного места `Free`, Эко-чип питания/батареи, умная строка ввода `magnet:`, `infohash` или `.torrent` URL (кнопка `+`) и переключатели выдвижного инспектора.
  - **Зона 2 (FilterBar + Alerts):** баннеры состояний (предупреждения о нехватке свободного места на диске, предупреждения карантина), быстрые фильтры очереди (`Все`, `Активные`, `Раздаются`, `Готовые`, `Просмотренные`), панель массовых операций (Пауза, Возобновить, Удалить) и переключатель режимов «Очередь ↔ Поиск торрентов».
  - **Зона 3 (Центральная рабочая зона):** очередь загрузок с расширенными карточками (`DownloadItemCard`: чекбокс мультивыбора, ранг приоритета `#`, метка источника трекера, статус `BLAKE3 ✓`, бейдж `Карантин ⚠`, готовность к стримингу `Ready to stream` и кнопка открытия инспектора `more.svg`) либо встроенный универсальный поиск по всем категориям.
  - **Зона 4 (Выдвижной инспектор справа, 340px):** правая панель (док на ПК / оверлей-шторка на мобильных) с 4 вкладками:
    - `ℹ Файл`: управление выбранной задачей, запуск фоновой проверки целостности BLAKE3, переключение последовательного режима (`Sequential`), приоритет очереди `#1`, список файлов с чекбоксами выборочной загрузки `only_files`.
    - `📺 ТВ/LAN`: статус трансляции, автопоиск DLNA-устройств в сети и отправка видеопотока в 1 клик.
    - `⚙ Движок`: горячее переключение движка (`librqbit`/`aria2c`/`Гибрид`/`MatriX`), единое сидирование и лимиты скорости отдачи.
    - `📊 Место`: детальная статистика дискового пространства и очистка категорий в 1 клик.
- **Очистка навигации сайдбара (`sidebar.slint`, `mobile_drawer.slint`):**
  - Удалён вложенный подпункт `└ Поиск торрентов` из левого сайдбара и мобильного меню; поиск торрентов полностью встроен во 2-ю и 3-ю зоны раздела «Загрузки», исключив визуальное дублирование.
- **Безопасность, карантин и pre-flight проверка диска (`downloads_security.rs`, `security.rs`, `downloads_intake.rs`, `downloads_modals.slint`):**
  - Превентивный замер свободного места перед стартом скачивания с выводом предупреждающей модалки `DiskWarnModal` при нехватке дискового пространства.
  - Фоновый расчёт и проверка контрольной суммы BLAKE3 для завершённых файлов с установкой отметки `blake3_ok`.
  - Эвристический карантин потенциально опасных исполняемых файлов/скриптов с диалогом снятия карантина `QuarantineModal`.

### Добавлено и обновлено (Волна 6 — Пакет улучшений Tor, уведомления ОС, «Починить в 1 клик» и глубокий D-Pad для Android TV)
- **Большое обновление встроенного Tor (`tor_pt_installer.rs`, `tor_bridges.rs`, `tor_diag.rs`, `embedded_tor.rs`, `tor_bridge.rs`, `tor_settings_section.slint`, `browser_modal.slint`, `statusbar.slint`, `sidebar.slint`):**
  - **Автоустановка `lyrebird` в 1 клик:** автоматическое скачивание и распаковка транспорта `lyrebird` (`obfs4` / `Snowflake` / `WebTunnel`) из Tor Expert Bundle в `UserData/tor/` (при необходимости через активный AmneziaWG).
  - **Мастер мостов:** кнопка «Вставить и проверить мосты» очищает вставленные строки из буфера и отсеивает нерабочие мосты параллельной TCP-проверкой.
  - **«Новая цепочка», прогресс `0–100%` и диагностика:** добавлены смена выходного IP, живая шкала этапов подключения и понятные причины ошибок; настроен **автосон Tor при простое** (Выкл / 10 / 15 / 30 мин).
  - **Fail-Closed индикация и статус Tor:** в статус-баре, сайдбаре и встроенном браузере отображается актуальный статус `Tor ON` / `Tor X%` и гарантия блокировки утечек при выборе режима Tor или `.onion`.
- **Нативные системные уведомления ОС (`notify.rs`, `NotificationHelper.kt`, `diagnostics_autofix.rs`, `os_system_settings_card.slint`):**
  - Добавлены уведомления Windows, macOS, Linux и Android при завершении офлайн-загрузок, появлении новых серий и за 60 секунд до таймера сна (с выключателем в **Настройки → Основные**).
- **Кнопка «Починить в 1 клик» (`diagnostics_autofix.rs`, `diagnostics_view.slint`):**
  - В «Диагностике» появилась кнопка комплексного восстановления: сбрасывает кэш сбоев VPN/Tor, перезапускает упавший MatriX, перепроверяет AWG и трекеры, сжимает кэш и обновляет отчёт автопроверки.
- **Углублённый режим Android TV / D-Pad (`overlays.slint`, `tv_home_grid.slint`, `main.slint`, `search_view.slint`, `music_view.slint`, `settings_view.slint`):**
  - При переходе с ТВ-экрана в *Поиск*, *Музыку* или *Настройки* управление пультом сохраняется (стрелки, OK), а кнопка `Назад`/`Esc` возвращает обратно в главное меню `AsrX TV`.

### Добавлено и обновлено (Волна 5 — Таймер сна и автовыключение ПК, пользовательские плейлисты музыки с `.m3u` и режим Android TV / Пульт D-Pad)
- **Таймер сна и автовыключение ПК (`power.rs`, `power_bridge.rs`, `power_state.slint`, `power_modal.slint`, `statusbar.slint`, `downloads_view.slint`):**
  - Добавлена кнопка **«Сон»** в статус-баре и быстрый переключатель **«После загрузок»** в разделе «Загрузки»: выбор действия (`Остановить и пауза` / `Сон` / `Выключить ПК`) и условия (`По таймеру` / `После загрузок` / `После фильма или музыки`).
  - Перед уходом в сон или выключением появляется безопасное окно обратного отсчёта на 60 секунд («Отменить» / «Сейчас»), выполняется пауза загрузок, остановка медиа и сброс базы SQLite. На Android доступно только мягкое завершение (стоп/пауза).
- **Пользовательские плейлисты музыки и импорт `.m3u` / ссылок (`music_playlists.rs`, `db_music_custom.rs`, `music_playlists_bridge.rs`, `music_playlists_tab.slint`, `music_playlist_modals.slint`):**
  - В разделе музыки появилась вкладка **«📁 Плейлисты»**: создание/переименование/удаление своих папок («В дорогу», «Тренировка», «Вечер»), добавление треков из текущего плеера или контекстного меню `⋯`, перестановка порядка `↑`/`↓` и запуск всего списка.
  - Поддерживается импорт локальных файлов `.m3u`/`.m3u8` и публичных HTTP(S) ссылок с автоподбором потока при воспроизведении записей без прямой ссылки.
- **Режим Android TV / Пульт D-Pad (`MainActivity.kt`, `android_bridge.rs`, `tv_home_grid.slint`, `overlays.slint`, `statusbar.slint`, `device_preview_bar.slint`):**
  - Автоматическое определение Android TV / Google TV (`UI_MODE_TYPE_TELEVISION`) и ручная кнопка **`ТВ`** в статус-баре и панели предпросмотра.
  - Крупные 10-foot плитки разделов и карточек медиатеки с заметной акцентной рамкой фокуса и полным управлением с обычного пульта (стрелки `↑ ↓ ← →`, `OK/Enter`, `Назад/Esc`) без режима аэромыши.
- **Исправления сборки CI:** устранены ошибка `parent.width` в `community_sidebar.slint`, обращение к приватному `self.conn` в `db_browser.rs` и предупреждения неиспользуемых импортов Android в `music_ytdlp.rs`.

### Добавлено и обновлено (Волна 4 — Единое 4-зонное «Сообщество», встроенный браузер AWG/Tor, видео-фильтр «Раздач» и исправления CI)
- **Единое рабочее пространство «Сообщество» (`community_*.slint`, `db_prefs.rs`, `worker_prefs.rs`, `p2p_ui_mappers.rs`, `p2p_ui_prefs.rs`):**
  - Убраны 4 верхние вкладки (`Чаты | Гео-комнаты | Вечные каталоги | Файлы по билету`) — всё объединено в одно окно с 4 зонами (верхняя статус-панель с `Ник #xxxx`, глобальным FTS5-поиском и кнопкой `Eco`, левый список комнат с фильтрами и бейджами непрочитанных, центральный чат/каталог и правая выдвижная панель `Файлы / Комната / Закладки / P2P`) строго на существующих цветах AsrX (`#60CDFF` / `#0067C0`).
  - Добавлены мини-карточка пира (`Petname`, `WoT 1.0`, `Игнор`, `Написать 1-на-1`), баннер первого входа для выбора никнейма с рассылкой `ProfileUpdatePacket` (wire v1), свёрнутые предупреждения malware в каталоге с ручным раскрытием и общий бейдж непрочитанных на пункте «Сообщество» в главном меню (без заглушённых комнат).
- **Встроенный браузер через AmneziaWG и Tor (`db_browser.rs`, `browser_bridge.rs`, `browser_state.slint`, `browser_modal.slint`):**
  - Внизу левого меню добавлена кнопка запуска встроенного браузера с выбором маршрута (`Авто`, `AmneziaWG`, `Tor (.onion)`, `Напрямую`), SQLite-закладками и автоматической маршрутизацией `.onion`-сайтов через встроенный Tor без утечек DNS.
- **Строгий фильтр «Раздачи» и раздельные счётчики сидирования (`torrents_ui.rs`, `engine_bridge.rs`, `downloads_ui.rs`, `downloads_header.slint`):**
  - Раздел «Раздачи» теперь показывает только фильмы и сериалы (исключены музыкальные радио-/библиотечные и не-видео раздачи), а в шапке «Загрузок» отображается раздельное число раздач `видео: X • муз.: Y`.
- **Исправления CI:** устранены ошибки сборки в `music_search_youtube.rs:149` (`extract_runs_text`), `music_wave_tab.slint:8` (импорт `MusicWaveTrackRow`) и `p2p_updater_host.rs:117` (передача `c.vpn.snapshot_configs()` в апдейтер).

### Добавлено и обновлено (Волна 3 — Единый Fluent-интерфейс «Моей волны», «Пересобрать волну», перемотка FLAC / Crossfade, бесключевые парсеры музыки и LAN P2P на одном ПК)
- **Единый Fluent/macOS-интерфейс «Моя волна (музыка)» (`music_player_deck.slint`, `music_playlist_tabs.slint`, `music_wave_tab.slint`, `music_sound_modal.slint`, `music_ctx_modal.slint`):**
  - Единый верхний плеер (без дублирующего мини-плеера внутри раздела музыки) с живым градиентом из доминирующего цвета обложки, транспортом `🔀 ⏮ ▶/❚❚ ⏹ ⏭ 🔁`, громкостью, ползунком перемотки и быстрыми действиями (`♥ 👎 ✓/⬇ 📁 📺 На ТВ ↗`).
  - Горизонтальная полоса вкладок-плейлистов (`🌊 Моя волна`, `🔥 Топ`, `🔍 Поиск`, `💾 Мои треки (N)`, `☰ Очередь (N)`, закрепляемые в SQLite `★` плейлисты и `⚙`) + сворачиваемая матрица фильтров и кнопка **`↻ Пересобрать волну`** с немедленным переключением на первый трек обновлённой подборки.
  - Модальное окно настроек звука (`ReplayGain`, двухпоточный плавный `Crossfade ~3 сек`, `Shuffle`, `Repeat` и таймер сна `Выкл / 15 / 30 / 60 мин`).
- **Перемотка FLAC/VBR и двухпоточный Crossfade (`audio_seek_fallback.rs`, `audio_player_desktop.rs`):** устранена нерабочая перемотка на проблемных FLAC/VBR-файлах за счёт прозрачного fallback на `Decoder::skip_duration` с точным учётом смещения времени; реализован плавный переход между треками на `rodio`.
- **Бесключевые парсеры музыки без API-ключей и входа (`music_search_direct.rs`, `music_search_web.rs`, `music_search_soundcloud.rs`, `music_search_youtube.rs`, `music_ytdlp.rs`):** добавлен параллельный поиск и воспроизведение отдельных треков через `Hitmotop`, `Sefon`, `SoundCloud`, `YouTube Music` и опциональный локальный `yt-dlp` — работает без ключей, без авторизации и даже при выключенном MatriX.
- **Обнаружение двух копий AsrX P2P на одном ПК (`crates/asrx-p2p/src/network/discovery.rs`):** добавлен ответный UDP unicast-маяк для эфемерных портов, позволяющий двум копиям из разных папок на одном компьютере находить друг друга по LAN.

### Добавлено и обновлено (Волна 2 — Системный прокси Windows, Яндекс Музыка, «Моя волна», гибридный `librqbit`, дерево Поиска и тумблеры ОЗУ)
- **Раздача AmneziaWG / Tor на весь Windows без прав администратора (`win_proxy.rs`, `http_proxy.rs`, `vpn_sysproxy.rs`):** в **Настройки → AmneziaWG** и в нижний мини-пульт добавлен переключатель системного прокси Windows (`HKCU WinINET` + локальный HTTP-CONNECT мост) с выбором туннеля (`AmneziaWG` или `Tor`) и автоочисткой при выходе.
- **Проверка встроенного Tor и Прямые сообщения P2P (`vpn_warp.rs`, `p2p_ui_community.rs`):** тест выхода Tor переведён на `check.torproject.org/api/ip` (+ fallback Cloudflare trace); исправлена отправка личных сообщений `dm:<peer_id>` в P2P-сообществе.
- **Топ Яндекс Музыки, точный поиск и 5–10× ускорение «Моей волны» (`music_charts.rs`, `music_discovery_fast.rs`, `music_query.rs`, `music_search_helper.rs`):** главный чарт во вкладке «Топ» теперь подтягивается напрямую без ключей из Яндекс Музыки (с 45-мин кешем и fallback на Apple Music / Deezer); «Моя волна» стартует в 5–10 раз быстрее и строже проверяет совпадение артиста и названия трека (устранена подмена песен).
- **Гибридный движок `librqbit`-first по умолчанию (`downloads.rs`, `downloads_worker.rs`, `downloads_rqbit.rs`, `downloads_aria2*.rs`):** режим «Гибрид» стал стандартным на ПК и Android — сначала работает встроенный Rust `librqbit`, с автооткатом на `aria2c` (ПК) и `MatriX`.
- **Древовидное меню Загрузок, сортировка и тумблеры экономии ОЗУ (`sidebar.slint`, `downloads_search_panel.slint`, `sidebar_console_toggles.slint`, `sidebar_power.rs`):** под «Загрузки (Офлайн)» появился раскрываемый подпункт `└ Поиск торрентов` с полноэкранным поиском и сортировкой (*Сиды / Размер / Дата / Пиры*); внизу левого меню добавлены кнопки быстрого включения/выключения для `MatriX`, `Загрузок`, `Tor`, `P2P`, `Lampa LAN`, `AWG` и `Win Прокси`.
- **Разделение CI-сборок на быстрые тестовые и финальные ThinLTO (`.github/workflows/*.yml`):** на тестовых `-rc-*` прогонах ветки `main` LTO отключён (`codegen-units = 16`, раздельный кеш `fast`) для максимальной скорости, а при публикации релиза по тегу `v*` автоматически включается `lto = "thin"` (`codegen-units = 1`).

### Добавлено и обновлено (Часть 6 из 6 — Единый апдейтер с `bootstrap.json`, мост к Slint «Сообщество», политика очистки `retention.rs` и финализация Фазы 2)
- **Единый апдейтер и холодный старт (`updater/`, `p2p_updater_host.rs`):**
  - Добавлена точка холодного старта `bootstrap.json` с цепочкой `редактируемый GitHub Releases / зеркала → DNS TXT (DoH) → локальный проверенный кэш bootstrap_cache.json` через `VpnBackend` fallback (`AmneziaWG`/`Embedded Tor`).
  - Реализованы топик обновлений `system_updates_topic()`, защита от отката версий (`config_version`, `index_version`, `rotation_epoch`), анти-форковая проверка `RotationEpochConsensus`, ротация пула хранителей `MaintainerRotation`, приоритетная загрузка по P2P-волне `ALPN_FILES` и строгая проверка `BLAKE3` + размера в 2-шаговом безопасном апдейтере (применение только по явному клику пользователя).
- **Мост `ui_bridge/` и единственный раздел «Сообщество» в Slint UI:**
  - Запущен изолированный поток `p2p-worker` с асинхронным обменом командами и событиями через `slint::invoke_from_event_loop` (без блокировки UI-потока).
  - В боковом меню добавлен 1 пункт **«Сообщество»** с 4 вкладками (*Чаты*, *Гео-комнаты*, *Вечные каталоги*, *Файлы по билету*), виртуализированным списком сообщений и прямым запуском `magnet:` в `librqbit`/`aria2c` и `TorrServer MatriX`.
  - В **Настройки → P2P / Сообщество** вынесены Эко-режим (по умолчанию выключен = 0 RAM/CPU/сокетов), режим скрытия IP (`relay-only`), редактируемые relay/bootstrap-адреса и экспорт/импорт ключей (`24 слова BIP39` и зашифрованный `.axid`).
- **Политика хранения `retention.rs`, благодарности и надёжность:**
  - Внедрена автоматическая очистка старых сообщений в приватных группах (90 дней по умолчанию, вечное хранение для личек/гео/каталогов), защита закреплённых сообщений, каталогов, офлайн-индекса, последнего `AppRelease` и сообщений с `magnet:`/`FileTicket`, LRU-ограничение кэша вложений (от 1 ГБ, 5 ГБ по умолчанию), безопасная ручная очистка в «Хранилище и очистка» и ежесуточный `VACUUM`.
  - Раздел «О программе → Благодарности и Open Source» дополнен проектами Фазы 2 (`iroh`, `iroh-gossip`, `rusqlite`, `zstd`, `argon2`, `chacha20poly1305`, `blake3`, `ed25519-dalek`), подтверждена ротация логов **10 МБ × 5 файлов** и добавлена чистая остановка `asrx-p2p` перед выходом и установкой обновлений.
  - Зависимости P2P-стека обновлены до `iroh >= 1.0.3` и `iroh-gossip 0.103` (исправление CI-сборки из-за пререлизного `ed25519-dalek v3.0.0-pre.1` и переход на стабильные релеи `iroh 1.x`).

### Добавлено и обновлено (Разделение поиска, «Поделиться», счётчик VPN-трафика, бэкап исходников и полировка «Моей волны»)
- **Универсальное «Поделиться» (`ShareModal` + Android `ACTION_SEND`):** добавлена кнопка шеринга на карточках фильмов/сериалов, в «Обзоре», в результатах поиска Загрузок, в офлайн-загрузках, в «Моих треках» и в плеере «Моей волны»; на Android открывается системная шторка, на ПК — модальное окно (Telegram, копирование карточки, Magnet, LAN HTTP URL).
- **Разделение поиска по вкладкам:** основной раздел **«Поиск и Топ»** теперь показывает строго фильмы и сериалы (`Все / Фильмы / Сериалы`), а в разделе **«Загрузки (Офлайн)»** появился встроенный универсальный поиск по всем категориям (Программы, Игры, Фильмы, Сериалы, Музыка, Книги) с прямым скачиванием раздачи целиком (`librqbit` / `aria2c` / `MatriX`) и `+ MatriX`.
- **Счётчик VPN-трафика поиска и скрытый бэкап исходников:** в **Настройки → VPN** добавлен отдельный учёт расхода трафика только на поисковые запросы и метаданные через AmneziaWG/Tor (за сессию и месяц), а 5 нажатий на версию в «О программе» дополнительно открывают опцию сохранения архива исходников с GitHub (`asrx_source.zip`) в локальные и облачные бэкапы WebDAV (по умолчанию выключена).
- **Полировка «Моей волны», апдейтера и CI:** в мини-плеерах появился бейдж формата аудио с выделением Hi-Res, добавлена опция автосидирования сохранённых треков и кнопка «Раздавать все сохранённые», улучшена работа браузера/трейлеров и независимая публикация сборок Windows/macOS/Android в GitHub Releases.
- **Исправления «Моей волны», музыкального поиска, встроенного Tor и P2P-сообщества:**
  - **«Моя волна» и «Поиск» музыки (`music_query.rs`, `music_discovery.rs`, `music_search_helper.rs`, `music_charts.rs`):** упрощены поисковые запросы к трекерам (убраны лишние ограничивающие суффиксы и принудительный `mp3`/`flac` в строке запроса), добавлена явная диагностика состояния `MatriX` (`/echo`), расширен опрос метаданных (14×600 мс), а поиск треков по названию теперь автоматически определяет исполнителя и альбом (`iTunes`/`Deezer`) с оффлайн-фолбэком.
  - **Встроенный Tor (`embedded_tor.rs`, `embedded_tor_pt.rs`):** устранено «бесконечное» подключение за счёт 90-секундного cooldown при фоновом сбое, сокращённых таймаутов (`22с`/`28с`), кнопки мгновенной отмены («Отменить Tor»), проверки модулей мостов (`lyrebird`/`obfs4proxy`) и независимого выключения Tor без отключения AmneziaWG.
  - **P2P-сообщество (`asrx-p2p`):** автоматически создаются комнаты `community-ru` и `catalog:official` с историей даже в Эко-режиме, исправлен время сообщений (вместо `--:--`), добавлены понятные статусы доставки (`В очереди (Eco)` / `Ожидает пиров` / `Отпр.`), LAN-обнаружение на альтернативном UDP-порту, фоновый сброс очереди + Group Anti-Entropy, кнопка «Мой ID» и быстрый вход по `asrx-invite://` / `EndpointId`.
  - **Сборка и полная адаптация Slint UI для Android / узких экранов (`music.rs`, `components/*.slint`):** добавлен `MusicVibeFilter::label_ru` (исправлена ошибка сборки `E0599`); устранена блокировка вертикальной прокрутки в `ScrollView` (`horizontal-scrollbar-policy: always-off` + нижние отступы), починена карточка плеера «Моей волны» (`music_hero_card.slint`), адаптированы все поля ввода (`34px`), кнопки, дропдауны и вкладки на экранах Настроек, Раздач, Загрузок, Поиска, Истории, Диагностики, Рабочего пространства, Сообщества, О программе и инспекторов деталей.

### Добавлено и обновлено (Часть 5 из 6 — Полный изолированный P2P сетевой слой `asrx-p2p/src/network/`)
- **Транспорт `iroh` + `iroh-gossip` и 3-уровневое обнаружение пиров (`endpoint.rs`, `gossip.rs`, `discovery.rs`):**
  - Подключены `iroh >= 1.0.3` (`presets::N0`, постоянный `device_secret_key`, кастомные relay URL сообщества из `DynamicConfig`, режим `relay-only` с отключением прямых IP-транспортов для скрытия IP в публичных комнатах, ручной `IP:port` через `MemoryLookup` и прямые сообщения с `AckKind::Delivered`) и `iroh-gossip 0.103` (лимит `64 KiB`, иерархия топиков, разреженный меш `D = 6..=8`).
  - Реализован 3-уровневый каскад обнаружения пиров: известные контакты → офлайн LAN UDP-мультикаст (`239.255.77.77:41955`, автоматически отключается в `relay-only`) → `iroh` DHT/Pkarr и relay.
- **Портативная идентичность, гео-комнаты, E2EE, антиспам и Web of Trust (`identity.rs`, `geo*.rs`, `protocol*.rs`, `security.rs`, `antispam.rs`, `voting.rs`):**
  - Добавлено портативное шифрование ключей мастер-паролем (`Argon2id` + `XChaCha20Poly1305` без DPAPI/реестра), резервное копирование через BIP39 seed-фразу (12/24 слова) или зашифрованный бэкап с контролем конфликтов `session_nonce` и `MultiDeviceEndpointConflict`.
  - Внедрены детерминированные гео-комнаты (`BLAKE3`, Tier 1/2 при `< 5` пирах, предупреждение приватности, авто-шардинг `#Город-1`/`#Город-2`), версионированный протокол из 18 пакетов, E2EE `XChaCha20Poly1305` с `key_epoch` AAD, отброс HLC из будущего `> +5 мин`, мульти-админная ротация ключей, `RoomAntiSpamGuard` (включая BLAKE3 micro-PoW для новичков `< 24ч`) и `VoteGuard`/`WebOfTrust` (обязательный PoW, веса `1.0/0.5/0.3/0.1`, повышенный порог `4.0` + `content_blake3_hash` для `Software` и мгновенная блокировка `EmergencyBlockedMalware`).
- **Синхронизация, прямой файлообмен и тесты (`sync.rs`, `files*.rs`, `tests/network_*.rs`):**
  - Реализованы Group Anti-Entropy (`ALPN_SYNC`), `CatalogSnapshotVerifier` (M-of-N кворум или консенсус `>= 3..=5` независимых пиров + дельта `since_hlc`) и прямой QUIC-обмен файлами (`ALPN_FILES`, вне gossip: `BLAKE3`-чанки, докачка `ChunkBitmap`, превью `<= 5 KB`, `ChunkChallenge`/`ChunkProof`, `TitForTatScheduler` с ограничением `32 KiB/s` для фрирайдеров и соблюдением Android `P2pRuntimePolicy`).
  - Добавлены юнит-тесты сетевых модулей и живые 2-узловые интеграционные тесты `iroh`.

### Добавлено и обновлено (Часть 4 из 6 — Крейт `asrx-p2p`, локальное хранилище `chat.db`, изолированный офлайн-индекс `torrents_index.db`, карантин, `index_builder` и кворумная криптография)
- **Изолированный 7-й крейт `asrx-p2p` (фича `p2p-community`, 0% DPAPI/реестра/Slint):**
  - Введена строгая 4-слойная архитектура (`storage`, `network`, `updater`, `ui_bridge`) в портативном каталоге `UserData/p2p/` с выключенным по умолчанию Эко-режимом (0 RAM/CPU в простое), Android Wi-Fi/battery политикой и портативным `LocalDeviceIdentity` (с детектором конфликта `session_nonce`).
  - Реализована строгая проверка кворума `M-of-N Ed25519` (`QuorumVerifier`) с защитой от отката `epoch` для `bootstrap.json`, `DynamicConfig` и манифестов индекса.
- **Хранилище чатов `chat.db` (SQLite 3 WAL + FTS5):**
  - Реализованы все 7 таблиц (`messages` + `messages_fts`, `catalog_items` + `catalog_fts`, `bookmarks` с автоизвлечением `magnet:?`/`iroh://`/`https://`, `outgoing_queue`, `peers`, `rooms` с pure-Rust шифрованием ключей комнат `Argon2id + XChaCha20Poly1305`, `attachments`), HLC-сортировка, store-and-forward backoff (`5с/30с/5м/1ч/24ч`, TTL 30 дней), JSONL-экспорт (с сохранением закреплённых сообщений при prune) и компактный зашифрованный авто-бэкап.
- **Строго изолированный офлайн-индекс `torrents_index.db`, карантин и CLI `index_builder`:**
  - Хранит только текстовые метаданные и `magnet_uri` (без картинок), поддерживает `zstd`-снапшоты с проверкой `BLAKE3`, опциональные паки трекеров, инкрементальные дельты, карантин свежих P2P-раздач (`pending_torrents` — 3+ независимых пира + Web of Trust, метка «Непроверено») и сборщик `index_builder` для дампов JacRed `FileDB`, CSV/TSV и XML.
- **Автоматический офлайн-резерв поиска и единый экран «Хранилище и очистка»:**
  - Общий Поиск и «Моя волна (музыка)» автоматически переключаются на локальный FTS5-поиск по `torrents_index.db`, когда онлайн-трекеры недоступны или офлайн.
  - В единый экран «Хранилище и очистка» добавлены провайдеры `chat.db`, `torrents_index.db` и очищаемый кэш `p2p_blobs`.
  - Добавлены юнит-тесты и бенчмарки (`10 000` сообщений → последние 100 `< 10 мс`; `300 000` записей → FTS5 `< 50 мс`).

### Добавлено и обновлено (Часть 3 из 6 — Гибридный обход блокировок `VpnBackend` + встроенный Tor, редактируемые зеркала, безопасный 2-шаговый апдейтер и «Благодарности и Open Source»)
- **Гибридный обход блокировок (`VpnBackend`: AmneziaWG + встроенный On-Demand Tor `arti-client`):**
  - Внедрён единый интерфейс `VpnBackend` с тремя реализациями: внешний Go-прокси **`ExternalAwgBackend`** (остаётся по умолчанию на Windows/macOS с полной поддержкой свежих протоколов AWG 2.0+), встроенный pure-Rust **`EmbeddedRustAwgBackend`** (`boringtun` + `smoltcp`, локальный `socks5h://` без root/TUN и внешних бинарников, автодефолт на Android, автофолбэк на `ExternalAwgBackend` при обнаружении параметров AWG 2.0+) и опциональный On-Demand **`EmbeddedTorBackend`** на `arti-client` (выключен по умолчанию, хранит состояние в `UserData/tor/`, поддерживает `.onion` v3 и пользовательские мосты `obfs4`/`snowflake`/`webtunnel`).
  - Сохранён жёсткий инвариант маршрутизации: AmneziaWG и Tor используются только для поиска по трекерам, `.torrent`-файлов, метаданных/постеров и встроенного браузера, тогда как `TorrServer MatriX` и `librqbit`/`aria2c` всегда работают напрямую. Все запущенные прокси-движки гарантированно останавливаются при выходе и перед применением обновления.
- **Редактируемые списки зеркал трекеров и 1-клик `.onion`:**
  - В **Настройки → Поиск** домены **RuTor**, **RuTracker** и **JacRed** теперь принимают список зеркал через запятую или перенос строки с автоматическим перебором при сбое и резервной цепочкой по умолчанию.
  - Добавлена кнопка **`+ .onion (Tor)`** для добавления официального Tor v3 зеркала RuTracker в 1 клик.
- **Безопасный 2-шаговый GitHub-апдейтер с обязательной проверкой `SHA-256`:**
  - Криптографическая проверка `SHA-256` по `checksums.txt` релиза стала строго обязательной (при отсутствии `checksums.txt` или несовпадении контрольной суммы файл немедленно удаляется и установка отменяется).
  - **Шаг 1** скачивает и проверяет файл в `UserData/Updates/` без фоновой подмены исполняемого файла (исключает ложные срабатывания Windows Defender); **Шаг 2** выполняется только по явному нажатию **«Обновление готово — применить»** (рядом доступна кнопка **«Открыть папку»**) с полным локальным бэкапом, остановкой всех движков, `wal_checkpoint(TRUNCATE)` и прямым переименованием `AsrX.exe` → `AsrX.old.exe` без `.bat`-скриптов на Windows (`ditto`/`xattr`/`codesign` на macOS, системный установщик APK на Android).
- **«О программе» — «Благодарности и Open Source»:**
  - Добавлена карточка с 9 ключевыми Open Source проектами (`TorrServer`, `librqbit`, `Slint`, `AmneziaWG`, `boringtun`, `Arti / Tor`, `Rodio + Symphonia`, `Lofty`, `Rust`), авторами, лицензиями, ролями в AsrX и кликабельными ссылками.

### Добавлено и обновлено (Часть 2 из 6 — Единый движок загрузок `librqbit`, единое сидирование, `LAN HTTP` и «Хранилище и очистка»)
- **Встроенный BitTorrent-движок `librqbit` по умолчанию (Windows, macOS и Android):**
  - Добавлен изолированный 6-й крейт `crates/rqbit` (`torrserver-rqbit`) на `librqbit = "=9.1.0"` с минимальными фичами (`default-features = false, features = ["rust-tls"]`, без встроенного Web UI и HTTP-сервера).
  - Работает в режиме *On-Demand*: сессия запускается только при активной загрузке или сидировании и автоматически выгружается через 45 секунд простоя; поддерживает выборочную загрузку файлов (`only_files`), DHT, PEX, UPnP, `fastresume` (`UserData/rqbit_state/`), выделенный порт (`51513`), живые лимиты скорости, автопаузу при видеостриминге и прямое подключение к пирам без туннелирования через AmneziaWG.
  - Реализована одноразовая миграция существующих пользователей v1.4.x на `librqbit` по умолчанию с полным сохранением опционального `aria2c`, режима «Гибрид» и `MatriX` на ПК, а также переключения `librqbit ↔ MatriX` на Android.
- **Единое сидирование для фильмов, сериалов и сохранённой музыки:**
  - Кэширование `.torrent`-метаданных в `UserData/torrserver/torrents_meta/` и хэш-совместимое сохранение треков `UserData/Downloads/Music/<subdir>/<original_file>` (в интерфейсе по-прежнему чистое `Artist — Title`) позволяют раздавать скачанные треки без перекачивания.
  - Глобальный переключатель **«Помогать раздаче (сидировать)»** (выключен по умолчанию, с честной подсказкой про On-Demand), на Android — дополнительный фильтр **«Только по Wi-Fi»** (`ConnectivityManager`), защита от вручную удалённых файлов с диска, точечные кнопки **`↑ Раздавать` / `⏹ Стоп`** в «Загрузках (Офлайн)» и «Моих треках», лимит отдачи, 5 режимов автостопа (`Выкл` / `Ratio 1.0` / `Ratio 2.0` / `2 часа` / `Пока открыта`), автопауза при стриминге и UPnP + DHT/PEX.
- **Мини-пульт на всех платформах и безопасная раздача `🔗 Magnet` / `📡 LAN HTTP`:**
  - Строка статуса движка загрузок и кнопка переключения `⇄` в мини-пульте сайдбара теперь доступны на всех платформах, включая Android.
  - В «Загрузках (Офлайн)» и «Моих треках» доступны кнопки **`🔗 Magnet`** и **`📡 LAN HTTP`** (`/offline/<id>/...` и `/music/<id>/...`) со строгим белым списком ID записей из SQLite и полной поддержкой `HTTP Range` (`206 Partial Content`).
- **Единый расширяемый экран «Хранилище и очистка»:**
  - Внедрён расширяемый реестр провайдеров `StorageStatsProvider` (`StorageStatsRegistry`), отображающий занятое место и 1-кликовую очистку по категориям (*Скачанные фильмы и сериалы*, *Сохранённая музыка («Мои треки»)* и *Временный кэш и бэкапы*) с готовностью к категориям будущих частей без переделки интерфейса.

## [1.4.0] - 2026-12-13
### Добавлено и обновлено (Ребрендинг AsrX, Режим Лайт, фильтр жанров, встроенное открытие ссылок, самообновление GitHub и macOS `aria2c` из коробки)
- **Ребрендинг в `AsrX` с полным сохранением совместимости данных:**
  - Новая фирменная иконка и брендинг **AsrX** во всех интерфейсах, системном трее Windows, бандле `AsrX.app`, бинарнике `AsrX.exe`, Android APK (`AsrX`, `versionCode = 140`, `versionName = "1.4.0"`), Smart TV LAN/DLNA-мосте и артефактах GitHub Releases.
  - Технические идентификаторы совместимости (`com.torrserverui.app`, `UserData/`, Android Keystore alias `TorrServerUI_SecretKey_v1`, WebDAV-папка `TorrServerUI`, репозиторий обновлений по умолчанию `sasha89sp/TorrServerUI`) сохранены без изменений — обновление поверх v1.3.1 не теряет настройки, историю, базу данных и секреты.
  - В **Настройки → Внешний вид** добавлена скрытая пасхалка: 5 нажатий на версию приложения в разделе «О программе» разблокируют селектор заголовка (`AsrX` / `Special for Elena Vasilievna Е.` / `Special for Masha`) с отображением сердечка.
- **«Режим Лайт» (вместо «Режима Дом»), сиды и сортировка по умолчанию:**
  - Все переключатели, статус-бар и подсказки переименованы в **«Режим Лайт»** / **«Лайт»** (`Ctrl/Cmd+D`).
  - В карточках Поиска в «Режиме Лайт» теперь отображаются живые счётчики сидов/пиров (`▲ N / M`), а сортировка в этом режиме по умолчанию ставит наверх раздачи с максимальным количеством сидов (с учётом умного отбора качества).
- **Фильтр по жанрам в Поиске:**
  - Добавлена полоса быстрых фильтров жанров (`Все жанры`, `Боевик`, `Комедия`, `Триллер`, `Драма`, `Фантастика`, `Ужасы`, `Мультфильм`, `Детектив`, `Документальный`), использующая автоматическое фоновое обогащение и локальный дисковый кеш метаданных (`genres.rs` + `load_cached_genres_map`) и отображающая в статус-строке живой счётчик обогащённых раздач (`жанры загружены для N/M`).
- **Кликабельные ссылки в Обзоре и выбор способа открытия:**
  - Бейджи рейтинга **КП** и **IMDb**, кнопка **Трейлер** и бейдж **источника** (RuTor / RuTracker / JacRed) в «Обзоре» Раздач и Поиска теперь открываются по клику.
  - В **Настройки → Основные** добавлен переключатель способа открытия внешних ссылок (`Системный браузер` / `Встроенное окно`): реализовано встроенное окно для **Windows** (Edge WebView2), **macOS** (WKWebView в изолированном подпроцессе `--internal-webview`) и **Android** (`WebViewActivity` с поддержкой полноэкранного видео).
- **Кроссплатформенное самообновление из GitHub Releases:**
  - В «О программе» добавлены настройка репозитория (пустая строка отключает автопроверку), переключатель канала тестовых сборок **«Тестовые (RC)»** с учётом номеров `-rc-N`, кнопка сброса, тихая проверка обновлений при запуске, шкала прогресса скачивания, проверка `SHA-256` по `checksums.txt`, автоматическая полная резервная копия `UserData` перед установкой и прямая установка: замена `AsrX.exe` с синхронизированным перезапуском (`--after-update --wait-pid`) и очисткой `.exe.old` на Windows, распаковка `AsrX.app` через `ditto -x -k` со снятием карантина `com.apple.quarantine` и обновлением ad-hoc подписи на macOS, а также системный установщик APK через `FileProvider` на Android с понятной подсказкой при первом запросе разрешения.
- **macOS `aria2c` из коробки, Gatekeeper-инструкция, кнопка «На ТВ» и вёрстка 412px:**
  - GitHub Actions macOS теперь автоматически упаковывает нативный `aria2c` вместе со всеми транзитными `.dylib`-библиотеками внутрь `AsrX.app/Contents/MacOS/` и `Contents/Frameworks/` (для Apple Silicon `arm64`, Intel `x64` и Universal `.dmg`), проверяет через `otool -L` отсутствие внешних ссылок на Homebrew и вкладывает русскую памятку `Прочитай меня — Запуск на macOS.txt`.
  - Кнопка **«На ТВ»** (отправка офлайн-файла на Smart TV по DLNA) в Загрузках теперь доступна и в «Режиме Лайт».
  - Исправлено обрезание панели фильтров Поиска на узких экранах смартфонов (`412×860`).
- **Поиск всех файлов, чип «Только видео», кликабельные жанры и крупный логотип AsrX:**
  - По умолчанию включена фоновая подгрузка метаданных **«Весь поисковый запрос (автофон)»** (`SearchPreviewScope::EntireQuery`).
  - В Поиске разрешён поиск любых файлов (фильмы, сериалы, игры, музыка, софт и др.), а рядом с фильтрами качества добавлен чип **«Только видео»** для мгновенного скрытия не-видео релизов.
  - В панели «Обзор» (в Поиске и в Раздачах) жанры оформлены кликабельными бейджами `GenreBadgeStrip` — нажатие сразу фильтрует Поиск по выбранному жанру (включая нестандартные жанры с кнопкой сброса).
  - Увеличен фирменный логотип `AsrX` (`30×30px` в сайдбаре и шторке, `24×24px` в мобильной шапке, `36×36px` в «О программе»), убран лишний бейдж платформы (`Win x64`) из сайдбара.
- **Android 15/16 Edge-to-Edge, тёмные поля ввода, встроенный MatriX (обход W^X) и мобильные настройки:**
  - Реализована передача реальных системных отступов `WindowInsets` (`safe-top-inset` / `safe-bottom-inset`) и тёмных системных баров из `MainActivity.kt` в Slint UI — шапка и нижняя навигация больше не перекрываются часами, вырезом камеры и кнопками навигации Android 15/16.
  - Синхронизирована системная палитра Slint Fluent (`Palette.color-scheme`) с тёмной темой приложения — все `LineEdit` на Android, Windows и macOS теперь имеют тёмный фон в Dark Mode.
  - В Android APK (`jniLibs/arm64-v8a/libtorrserver_matrix.so`) встраивается локальный бинарник **TorrServer MatriX (arm64)** для запуска из `nativeLibraryDir` в обход ограничения W^X (`Permission denied, os error 13`) на Android 10–16; в «Настройки → Движок» скрыта десктопная кнопка «Выбрать .exe».
  - Полностью адаптированы «Настройки → Метаданные» (корректный перенос чекбоксов `CheckRow`, 1 колонка провайдеров, стек полей API и кнопок кеша) и компактный статус-бар без обрезания справа на узких смартфонах.
- **«Моя волна (музыка)» — личное онлайн-радио внутри AsrX (Windows, macOS, Android):**
  - Добавлена вкладка **«Моя волна (музыка)»** сразу под «Загрузки (Офлайн)» (в обычном режиме, в «Режиме Лайт» и в мобильной навигации), а также компактный закреплённый мини-плеер поверх статус-бара при переходе в другие разделы.
  - Встроенное воспроизведение без внешних плееров: pure-Rust `rodio` (`symphonia-all`) с фоновой предзагрузкой следующего трека на Windows и macOS, и нативный `android.media.MediaPlayer` с поддержкой фоновой службы на Android.
  - Стартовые чипы настроений/жанров (`Все`, `Рок`, `Поп`, `Электроника`, `Русская`, `80–90-е`, `Chill`, `Саундтреки`), умная фильтрация аудиокниг/подкастов/видео, локальный SQLite-движок вкусов (`♥ Понравилось`, `👎 Не моё`, мягкий штраф при быстром пропуске `< 10 с`), раздельное 1-кликовое офлайн-сохранение треков (`⬇ Сохранить` в `UserData/Downloads/Music/`), подвкладка **«Мои треки»** для переслушивания и передача музыки на колонки **Smart TV / DLNA** (`📺 На ТВ`) с автопереключением следующего трека.
  - Временные радио-раздачи скрыты из списка «Раздачи» и плейлистов фильмов и автоматически выгружаются из MatriX; при запуске любого фильма музыка автоматически ставится на паузу.
  - Добавлена отдельная вкладка **Настройки → Музыка**: автоскачивание понравившихся треков, автопауза при запуске видео, выбор качества (`Авто MP3` / `Только MP3` / `FLAC`), баланс разнообразия волны (`85/15`, `75/25`, `50/50`), выбор/открытие папки музыки, сброс вкусов и очистка истории.
  - Ускорена буферизация и доработан интерфейс плеера: быстрый отказ на «мёртвых» раздачах (12 с ответ / 8 с застой / автосброс зависшей раздачи и переход к свежей), приоритет компактных раздач с сидами `≥ 3`, живой прогресс буферизации (`% • МБ • скорость`), векторные SVG-иконки вместо системных квадратиков, исправленный ползунок громкости с бегунком и `−`/`+`, перемотка кликом по полосе прогресса (ПК и Android), очистка тегов при поиске обложек iTunes, карточка **«Далее в очереди»** и исправление дубликата `onDestroy()` в Android `MainActivity.kt`.
  - **Часть 1 из 6 — Развитие «Моей волны (музыка)», качество аудио и отключаемые мини-плееры:**
    - Верхняя панель раздела обновлена до 4 вкладок в одну строку (`Моя волна` | `Топ` | `Поиск` | `Мои треки (N)`) с кнопкой `⚙ Настройки` справа; добавлены гибкие фильтры поджанров, языка, эпохи и баланса открытий, умный алгоритм вкусов с полураспадом давности, бонусом дослушивания `>80%`, подбором похожих исполнителей (Deezer / MusicBrainz), антиповтором 30 треков и защитой от повторов одного артиста подряд.
    - Добавлены вкладки **«Топ»** (бесключевые чарты Deezer / Apple Music RSS с 1-клик запуском с торрентов и сохранением) и **«Поиск»** (прямой поиск музыкальных раздач с фильтром `Любой`/`MP3`/`FLAC`, раскрытием треклиста альбома, запуском, добавлением `+` в очередь и сохранением), а в **«Мои треки (N)»** появились фильтры (`Все`/`Понравились`/`На диске`), поиск, полностью автономное офлайн-воспроизведение без интернета и MatriX, раскрытие файла в папке, копирование Magnet/LAN и удаление файла с диска.
    - Повышена надёжность и качество аудио: чтение тегов, встроенных обложек, точной длительности/битрейта и `ReplayGain` через `lofty` с автоисправлением кодировки `Windows-1251 → UTF-8`, бесключевой каскад обложек `Deezer → iTunes → MusicBrainz`, фоновая предзагрузка следующего трека за 15–20 с до конца, строгий лимит 1–2 временных радио-торрентов в памяти MatriX, автопропуск зависшего трека (`>10 с`) и горячее переподключение при смене аудиовыхода (`rodio::cpal`).
    - Добавлены системные мультимедийные клавиши и шторка ОС (`souvlaki`: Windows SMTC, macOS Now Playing, Linux MPRIS), на Android — `AudioFocus` (пауза при звонке / ducking при уведомлениях), пауза при отключении наушников (`BECOMING_NOISY`) и системная `MediaSession` с кнопками `⏮ / ⏯ / ⏭` в уведомлении, а также кросс-устройственная WebDAV-синхронизация вкусов и избранного (`music_sync.json`) без затирания локальных путей на диске.
    - В **Настройки → Музыка** добавлены независимые переключатели двух мини-плееров: компактного плеера в боковом меню над мини-пультом (на ПК включён по умолчанию) и нижней полосы плеера над статус-баром (по умолчанию выключена; на мобильных активна только нижняя полоса).

## [1.3.1] - 2026-12-12
### Исправлено и добавлено (запуск Android APK, AmneziaWG DoH/WARP IP/`vpn://`, ховер-подсказки, гид по роутеру, кураторство «Дом» и экспорт настроек JSON)
- **Исправление запуска и сборки Android APK:**
  - Устранена причина тихого незапуска APK на смартфоне: тяжёлый `bootstrap` подсистем перенесён в поток со стеком `8 МБ`, а `android_main` (на родном `ALooper`-потоке `android-activity`) обёрнут в `catch_unwind` и передаёт любые ошибки `slint::android::init`, `MainWindow::new()`, `ui.run()` или паники на экран диагностики.
  - Включена явная линковка `c++_shared` в `crates/app/build.rs` и обязательная упаковка `libc++_shared.so` в `jniLibs/arm64-v8a` (устраняет `dlopen failed: cannot locate symbol "_ZNSt6ndk113hash_memoryEPKvm"` на Android 15/16).
  - Включено 16 КБ выравнивание ELF (`-Wl,-z,max-page-size=16384`) для совместимости с Android 15/16, в `AndroidManifest.xml` явно заданы `extractNativeLibs="true"` и `hasCode="true"`, добавлен JNI-fallback каталога `getFilesDir()`, а при любом сбое загрузки `.so` или старта Rust вместо молчаливого закрытия открывается диагностический экран `StartupErrorActivity` с кнопкой копирования отчёта.
  - Устранены ошибки компиляции Android (`E0382` в `bootstrap.rs`, `E0505` в `android_bridge.rs`).
- **AmneziaWG — исправление `no such host`, декодер `vpn://` и 1-клик подбор «WARP IP»:**
  - Перед запуском `awg-proxy` доменный `Endpoint` автоматически разрешается через DNS-over-HTTPS (`1.1.1.1`, `1.0.0.1`, `dns.google`) с подстановкой прямого IPv4 (обходит заблокированный DNS провайдера, например `tel.pl.tribukvy.ltd`).
  - Добавлен встроенный декодер нативных ссылок `vpn://...` AmneziaVPN (base64 + Qt `qCompress`/zlib + JSON → `[Interface]/[Peer]`).
  - На карточке профиля AmneziaWG добавлена кнопка **«WARP IP»** для 1-кликового перебора и сохранения рабочего прямого IPv4-адреса Cloudflare WARP (`162.159.192.x` / `188.114.96.x`), а сырые логи `awg-proxy` заменены на понятные русские подсказки с выводом статуса при наведении на `AWG` в статус-баре.
- **Глобальные всплывающие подсказки и полировка интерфейса Поиска и Статус-бара:**
  - Добавлены русские всплывающие описания при наведении для всех сложных кнопок: `Все`/`Версии`, `Найти 4K`, `← Мой`, `Обзор`, `JacRed`, `Встроенный браузер`, `Авто` VPN, сортировок, `Сбросить кэш`, `all.m3u`, `Экспорт`/`Импорт`, `Найти ТВ`, `Wake Lock`, `Экономия RAM`, режимов `ПК`/`Планш.`/`Android` и карточек Настроек.
  - Вкладка `Поиск и Топ 24ч` / `Топ 24ч` переименована в `Поиск и Топ` / `Топ`; рядом со строкой поиска добавлена кнопка быстрой очистки `×`; скрыто сбивающее `JacRed: 0 (x/12)` в пустом топе; скрыто неинформативное `DHT 0` в статус-баре; добавлен 9-секундный таймаут загрузки метаданных в панели «Обзор» Поиска (больше не зависает на «Загрузка метаданных…»).
- **Интерактивный гид «Как закрепить IP?» в Настройках → Движок:** добавлена раскрывающаяся пошаговая памятка по DHCP Reservation с кнопкой **«Открыть роутер»** (`http://a.b.c.1`).
- **Умный отбор в режиме «Дом» и явные подписи серий:**
  - В «Простом режиме» из выдачи скрываются экранки (`CAM`/`TS`/`HDTS`/`Telesync`) и мёртвые раздачи, чистые быстрые релизы 1080p/4K поднимаются наверх, а 3 лучших варианта помечаются бейджем **«★ Лучший выбор»**.
  - Карточки сериалов теперь всегда показывают понятную кнопку **«▶ Серия N»** / **«▶ Продолжить S01E04»** даже без `SxxExx` в именах файлов, а фоновая предзагрузка расширена до 6 последних сериалов за цикл.
- **Умное скачивание обновлений по ОС, перенос настроек `.json` и горячие клавиши:**
  - Встроенная проверка обновлений на GitHub Releases сразу выбирает прямой файл под текущую ОС (`.zip` для Windows, универсальный `.dmg` для macOS, `.apk` для Android).
  - В «Менеджере хранилища» добавлены кнопки **«Экспорт настроек (.json)»** и **«Импорт настроек (.json)»** (настройки + Избранное/История без секретов) для быстрого переноса на другой ПК или MacBook.
  - Добавлены горячие клавиши переключения вкладок `Ctrl/Cmd+1..5` и переключения простого режима «Дом» по `Ctrl/Cmd+D`.

## [1.3.0] - 2026-12-12
### Добавлено и исправлено (Universal macOS `.dmg`, GitHub Releases, исправление Android APK, Топы за периоды, «Анализатор узких мест» и LAN IP)
- **Единый Universal `.dmg` для macOS и автопубликация GitHub Releases:**
  - Исправлена сборка macOS в GitHub Actions: раннер переведён с выведенного из эксплуатации `macos-14` на `macos-latest`; оба бинарника (`arm64` Apple Silicon + `x64` Intel) склеиваются через `lipo` в единый универсальный образ `TorrServerUI-macos-universal.dmg` (и `.zip`), подходящий для любого Mac.
  - Добавлен единый релизный workflow `.github/workflows/release.yml`: при пуше тега `v*` автоматически собираются и публикуются в GitHub Releases все три сборки (Windows `.zip`, macOS Universal `.dmg`/`.zip`, Android `.apk`) с прямыми ссылками для скачивания и мгновенным обнаружением встроенной проверкой обновлений.
- **Исправление мгновенного вылета Android APK при запуске:**
  - Отключён несовместимый с `backend-android-activity-06` OpenGL-рендерер `renderer-femtovg` на Android (используется стабильный `renderer-software`); тяжёлый старт `bootstrap_app_on_large_stack` вынесен в поток со стеком `4 МБ` (защита от переполнения 1 МБ стека `android_main`); поднят `minSdk = 26` и `cargo-ndk --platform 26`; фоновые сервисы на Android отложены на `1.2 с` после инициализации окна.
- **Переключатель простого режима «Дом» в 1 клик и стабильный «Гибрид» (`aria2c`):**
  - В нижнем статус-баре (рядом с `ПК | Планш. | Android`) и в панели предпросмотра добавлена кнопка **«Дом»** для мгновенного включения/выключения «Простого режима» на Windows/macOS; в простом режиме статус-бар остаётся чистым без технической телеметрии (`AWG`, `WebDAV`, `CPU`, `RAM`, `DHT`, `Ping`).
  - Увеличен таймаут ожидания старта пиров `aria2c` в режиме «Гибрид» (`25/40 с` → `45/65 с`), чтобы `aria2c` успевал получить метаданные и не переключался преждевременно на MatriX.
- **Расширенный Поиск: Топы за периоды, «Все версии / Найти 4K» и сортировка по рейтингу `КП` / `IMDb`:**
  - Во вкладке «Топ» добавлен выбор периода: **«24ч | Месяц | 3 мес | 6 мес | Год»** с кешированием на 20 минут.
  - Добавлена кнопка **«Все» / «Версии»** на карточках результатов и кнопки **«Все версии»** / **«Найти 4K»** в правой панели «Обзор» — мгновенный поиск всех релизов и 4K-версий выбранного фильма.
  - Добавлена сортировка выдачи по рейтингу **«КП»** и **«IMDb»** (работает как в полном, так и в простом режиме с учётом подгруженных оценок).
- **Диагностика — «Анализатор узких мест», разделение `UI RAM` / `MatriX RAM` и экономия CPU/RAM:**
  - В Live-профайлере память разделена на **UI RAM** (оболочка) и **MatriX RAM** (отдельный процесс локального TorrServer; добавлен замер RSS на macOS/Linux).
  - Добавлен **«Анализатор узких мест (CPU / RAM / Handles / >100 мс)»** с цветовой оценкой, отслеживанием пиков и медленных операций (`>100 мс`), конкретными советами, кнопкой **«Экономия RAM (64 МБ)»** в 1 клик (с автоматическим снижением кэша до 64 МБ + `GOGC=50`) и экспортом в AI Markdown-снимок.
  - Watchdog переведён на адаптивный интервал опроса (`1.6 с` при активном стриминге → `4.2 с` в простое → `5.5 с` в фоне) для снижения фоновой нагрузки CPU.
- **Предупреждение о смене LAN IP и подсказка для Smart TV / Lampa:** при смене локального IPv4 после перезагрузки роутера приложение автоматически показывает уведомление со старым и новым адресом, а в **Настройки → Движок** добавлена подсказка по закреплению статического IP в роутере (DHCP Reservation).

## [1.2.0] - 2026-12-11
### Добавлено (Простой режим «Для дома», нативный macOS `.dmg` и умный Поиск)
- **Простой режим («Для дома / для мамы»):** добавлен переключатель в **Настройки → Основные** (на macOS включён по умолчанию при первом запуске). В простом режиме интерфейс очищается от технических элементов: остаются только *«Мои фильмы»*, *«Поиск фильмов»*, *«Скачанные»*, *«Настройки»* и *«О программе»*; скрываются нижний статус-бар, мини-пульт сайдбара, телеметрия скорости/кэша и панель LAN/DLNA; в Поиске скрываются мёртвые раздачи без сидов, а кнопки заменяются на понятные **«▶ Смотреть»** и **«⬇ Скачать»**.
- **Автозагрузка «Топ 24ч» и подсказки качества в Поиске:** при первом открытии экрана «Поиск» автоматически загружается лента «Топ 24ч» вместо пустого экрана (плюс кнопка загрузки на пустом состоянии). На карточках раздач появились наглядные подсказки: **«Оптимально»** (1080p до 12 ГБ с живыми сидами), **«Большой файл»** (>25 ГБ) и приглушённая пометка **«Нет источников»** (0 сидов).
- **Полная поддержка macOS и автосборка `.app` / `.dmg` (Apple Silicon arm64 и Intel x64):**
  - Добавлен workflow `.github/workflows/build-macos.yml` для сборки `.app` с иконкой `AppIcon.icns`, `.dmg`-образа (drag-and-drop в «Программы») и `.zip`.
  - Исправлено закрытие окна на macOS (без скрытия в несуществующий трей), добавлено автоскачивание движка `TorrServer MatriX` при первом запуске со снятием карантина `com.apple.quarantine` (`xattr`), автопоиск плееров `IINA`/`VLC`/`mpv` (включая `~/Applications`) с автовыбором IINA, нативный буфер обмена (`pbcopy`/`pbpaste`) и дружелюбное окно-мастер установки **IINA** при отсутствии MKV-плеера.
- **Раздельные проверки обновлений (`TorrServerUI` и `MatriX`), выделяемые текстовые блоки, предпросмотр Android/Планшета на Windows и полировка UI:** в «О программе» проверка релизов переведена на сам `TorrServerUI` (`sasha89sp/TorrServerUI`), а проверка релизов `MatriX` перенесена в самый низ **Настройки → Движок** с кнопкой копирования описания; «О программе» (`CHANGELOG` и релиз), «Автопроверка системы» и «Журнал событий» переведены на единые многострочные выделяемые блоки с копированием диапазонов (`Ctrl+C`) и кнопками «Копировать»; в нижнем статус-баре Windows добавлен переключатель **«ПК | Планш. | Android»** (`Ctrl+Shift+M`) с эмуляцией профиля возможностей Android (`412×860` / `768×980`); исправлены рассинхрон LAN IP между «Загрузками» и мини-пультом, выравнивание кнопок «ТВ (DLNA)» / «Папка» / «Раздавать», дублирующаяся иконка «Раздачи» в нижней мобильной навигации, горизонтальная прокрутка вкладок Настроек на телефонах, приглушён стиль `AWG: Выкл` и сделаны кликабельными плашки `AWG`, `Wake Lock`, `Плейлист` и строка обновления `MatriX`.
- **Безопасное удаление и фильтры в «Загрузках», «Просмотрено», быстрый поиск по раздачам, тултипы и мобильные Настройки:**
  - В «Загрузках (Офлайн)» нажатие `×` на скачанных файлах открывает выбор (**«Убрать только из списка»** / **«Удалить файл с диска»** / **«Отмена»**); добавлены быстрые фильтры (*Все / Активные / Раздаются / Готовые / Просмотренные*), ручной тумблер `Просм. / ✓ Просм.` на карточке и кнопка **«Очистить просмотренные»** с показом освобождаемого объёма.
  - В «Раздачах» добавлен мгновенный поиск по названию, трекеру и `infohash` со сбросом `×`, горизонтальная прокрутка чипов плейлистов (исправлена обрезка чипов при узком скролле), кнопка экспорта `Плейлист ↓`, отметка **«✓ Просмотрено»** и приглушение неактивных кнопок «Сохранить / На ТВ / .m3u» в «Обзоре», когда раздача не выбрана.
  - Добавлены всплывающие ховер-подсказки для компактных кнопок (`Lampa`, `Все M3U`, `MSX`, `На ТВ`, `LAN`, `×`, `Просм.`, иконок мини-пульта, `Плейлист:`, статус-бара), кликабельный переход из статус-бара в Web UI MatriX и «О программе», а все карточки Настроек и Хранилища адаптированы под узкие экраны (`412px` / Android).

## [1.1.0] - 2026-11-30
### Добавлено (Этап 8 — Мини-пульт, AmneziaWG, Умные плейлисты, Офлайн-загрузки и macOS/Android)
- **Мини-пульт сайдбара и мобильная шапка:** добавлена внутренняя прокрутка навигации сайдбара для окон `640×480` и закреплённый 5-строчный мини-пульт внизу (плашка движка загрузок `aria2c`/`MatriX` с переключателем `⇄`, LAN IP для Lampa в 1 клик с тостом, статус MatriX с пошаговым перезапуском `↻` и кнопкой `🌐`, индикатор/переключатель AmneziaWG и кнопка мгновенной синхронизации WebDAV `rev. N`). Для Android/Mobile добавлена компактная верхняя шапка (`MobileHeader`).
- **Быстрое сохранение (`⬇` / `✓ На диске`):** добавлены кнопки офлайн-сохранения в списке раздач, внизу правой панели деталей и напротив каждого файла во вкладке «Файлы» (для сериалов автоматически выбирается следующая непросмотренная серия; скачанные файлы открываются локально без интернета).
- **Встроенный AmneziaWG:** локальный непривилегированный SOCKS5-прокси (`socks5h://`, DNS через VPN) исключительно для поиска, метаданных и «Встроенного браузера» (`wry` с `--proxy-server`), без влияния на стриминг и загрузки; режимы *Выкл / Авто / Всегда*, кеш недоступности трекеров (20 мин), до 3 профилей (импорт `.conf`, буфер обмена, `vpn://...`) в `SecretStore` и чистая остановка при выходе.
- **Умные плейлисты (SQLite v2), «Продолжить» и расширенный WebDAV:** виртуальный *Все* + *Мой*, *Общее* и пользовательские плейлисты (M:N), выбор целевого плейлиста при добавлении, безопасное «Убрать из плейлиста» (удаление из TorrServer только при 0 оставшихся связей), «Удалить везде», экспорт JSON/M3U, умная кнопка `▶ Продолжить S01E05`, автодобавление облачных раздач и синхронизация `vpn_secrets.enc` только в режиме «Мастер-пароль».
- **Офлайн-загрузки (`MatriX` + On-Demand `aria2c`), Wake Lock и Менеджер хранилища:** встроенный последовательный HTTP Range загрузчик с `.part`, pre-flight проверкой места и атомарным переименованием; опциональный `aria2c` On-Demand (`127.0.0.1` JSON-RPC + случайный токен, 45 с автовыключение, автопауза при стриминге, `--seed-time=0`, `DHT+PEX`, live-лимит скорости и параллельность `1–3`, fallback на MatriX); системный Wake Lock, Менеджер хранилища (очистка постеров и просмотренных загрузок), детектор Wake-from-Sleep и переключатель проверки релизов MatriX.
- **Кроссплатформенная готовность (Windows / macOS / Android) и горячие клавиши:** матрица `PlatformCapabilities`, нативная поддержка macOS (`~/Library/Application Support/TorrServerUI`, `LaunchAgent`, Keychain, `IINA`/`MPV`/`VLC`, Finder `open -R`, `chmod +x`, плавные скругления), Android Foreground Service hook, Windows-only PE `MZ`-проверка и горячие клавиши `Ctrl/Cmd+V`, `Ctrl/Cmd+F`, `Ctrl/Cmd+,`, `Esc`.
### Исправлено и улучшено
- **Иконка приложения Windows:** добавлена фирменная векторная иконка (`app_icon.svg` в Slint, `WM_SETICON` для панели задач/заголовка и встроенный PE-ресурс `.ico` + `VERSIONINFO` в `TorrServerUI.exe`).
- **Загрузка самой свежей версии MatriX с прогрессом и скоростью:** переход `reqwest` на `rustls-tls-native-roots` + `system-proxy` + `http2`, автоматический fallback через AmneziaWG SOCKS5 и HTTP/1.1, кнопка «Обновить список», автовыбор последнего релиза (`releases/latest/download/...`) и живой прогресс-бар со скоростью скачивания (`МБ/с`).
- **UI, Диагностика и импорт раздач:** исправлена ширина сайдбара и векторные иконки мини-пульта, добавлены быстрые кнопки `Перезапустить MatriX` и `Веб-панель` в Live-профайлере, исправлен парсер `/torrents` (`"file_stats": null` в `MatriX.152`, из-за которого список раздач и импортированные плейлисты сбрасывались в 0), защищён Watchdog и бэкап от обнуления при ошибке списка, а также заменены символы кнопок в панели плейлистов на читаемые подписи.
- **Исправление воспроизведения в VLC:** валидация `.m3u` перед передачей плееру (с приоритетом прямого stream URL для однофайловых раздач), санитизация имени файла в `/stream/{filename}`, автопроверка/регистрация раздачи в MatriX и предзагрузка `/stream?...&preload`, автоматический `--network-caching=3000` для VLC и логирование точного URL в Диагностике.
- **Настройка и диагностика JacRed / Jackett:** добавлена карточка «Поиск, JacRed и трекеры» в экранах Поиска и Настроек (URL, пресеты `jacred.xyz` / `jac.red` / `127.0.0.1:9117`, шифрованный API-ключ в `SecretStore`, кнопка «Проверить»), поддержка форматов JacRed v1 и Jackett v2 (`Results` + `infoHash` fallback), увеличенные таймауты (8–10 с) и строка счётчиков по каждому провайдеру.
- **Визуальное соответствие симулятору Fluent Dark:** дефолтный яркий акцент `#60CDFF` (с адаптивным осветлением системного акцента в Dark Mode), единые скругления `6px`/`8px`, карточки раздач с мини-постером `36×48`, цветными бейджами, 3 компактными кнопками (`▶`, `download.svg`/`✓`, `more.svg`) и цветной телеметрией, вкладки с подчёркиванием и постером `78×108` в панели деталей, а также полная замена проблемных шрифтовых глифов Windows на векторные SVG-иконки.
- **Сортировка, сериальный `.m3u` и `/viewed`:** детерминированная сортировка (тай-брейк по `hash` устраняет «скачки»), сохранение точного порядка при импорте JSON, запуск сериалов полным `.m3u`-плейлистом с автоматическим стартом с текущей непросмотренной серии (`▶ ` / `[✓] `) и двусторонняя синхронизация просмотренных серий с MatriX `/viewed`.
- **Гибридные постеры, карточки раздач и Lampa LAN:** расширенный бесключевой каскад (TVMaze, Apple/iTunes, IMDb, RuWiki, Kinopoisk + декодер `data:image;base64` и фильтр `no-poster.jpg`), отображение реальных постеров прямо в карточках раздач, фоновый загрузчик и публикация найденных HTTP-постеров и метаданных в MatriX для Lampa по LAN.
- **Загрузки, поиск, `aria2c` и JacRed:** кнопка «Открыть папку» в Офлайн-загрузках и Настройках, прямая кнопка «Скачать локально» в результатах Поиска, `.no_proxy()` и автоустановщик `aria2c` (Win64) с GitHub Releases в 1 клик, а также автопереключение публичных зеркал JacRed (`jacred.xyz`, `jac.red`, `jr.maxvol.pro`).
- **Полная портативность и локальный автобэкап:** хранение пользовательских путей (`Downloads`, `aria2c`, плеер) в относительном портативном виде (`./...`) с автоперепривязкой устаревших путей при переносе папки программы; полный локальный бэкап (SQLite + `settings.json` + плейлисты + история + опционально `secrets.enc`, 5 копий, расписание `Выкл / Ежедневно / Раз в 3 дня / Еженедельно`, восстановление из папки и открытие `UserData/Backups/`).
- **Кастомный акцент, Конструктор Split View и счётчик ошибок Диагностики:** выбор произвольного акцентного цвета (7 пресетов + ручной HEX), живой Конструктор (переупорядочивание и скрытие пунктов сайдбара + реальные боковые панели `2/3 Split` и `3/3 Full Studio`), кликабельная карточка `ОШИБКИ / ПРЕДУПР.` в Диагностике и красный бейдж ошибок на вкладке в сайдбаре.
- **Оптимизация ОЗУ (с ~1.4 ГБ до ~60–140 МБ):** компактные JPEG-миниатюры `84×116` (`image` 0.25) для карточек раздач, ограниченное декодирование постеров/кадров в Обзоре и Лайтбоксе, структурный fingerprint-диффинг `VecModel` (без холостых перерисовок каждые 1.6 с) и мгновенное освобождение RAM при очистке кеша постеров.
- **Точные постеры для русских сериалов и фильмов:** очистка диапазонов сезонов/серий (`0-3 сезоны: 1-56 серии`), RU-first каскад (RuWikipedia Smart Media Search → Apple/iTunes RU → строгий IMDb/TVMaze) и жёсткая проверка совпадения названия/транслитерации, года и типа (устраняет подмену зарубежными постерами).
- **Параллельный поиск JacRed по всем зеркалам:** одновременный опрос всех настроенных и публичных зеркал (`jacred.xyz`, `jac.red`, `jr.maxvol.pro`) через `JoinSet` с дедупликацией по `infohash` и отображением числа ответивших зеркал `JacRed: N (ok/total)`.
- **Гибридный режим офлайн-загрузок (`MatriX` | `aria2c` | `Гибрид`):** одновременное распределение очереди между `aria2c` (до `1–3` потоков) и `MatriX` на разных задачах с двунаправленным fallback при сбое.
- **Исправление наложения в Split View (`2/3` и `3/3`) и автопроверки плееров:** жёсткое пропорциональное деление ширины панелей с `clip: true`, автопереключение панели деталей в выдвижную шторку на узких панелях, двухстрочная адаптация тулбаров Поиска/Раздач/Загрузок и повторная автопроверка после завершения сканирования плееров.
- **Расширенный блок «Обзор» и рейтинги на карточках раздач:** постер `86×122` с годом поверх обложки, подзаголовок `Оригинал • Страна`, отдельные цветные плашки оценок `КП` и `IMDb` (в правой панели и на карточках списка раздач), кнопка «Трейлер» (прямой трейлер КП/TMDB/IMDb или поиск YouTube) и бейдж источника (`RuTracker`/`RuTor`/`JacRed`, некликабельный при отсутствии ссылки).
- **TMDB API, бесключевой рейтинг Кинопоиска и вкладка «Метаданные»:** добавлена поддержка бесплатного TMDB API (v3/v4, хранение в `SecretStore`, работа через AmneziaWG), бесключевой рейтинг `rating.kinopoisk.ru/<kp_id>.xml` через HTML трекера и Wikidata `P2603`, а также отдельная вкладка «Метаданные» в Настройках с управлением всеми 8 источниками, отображением оценок/трейлера и кешем постеров.
- **Правая панель «Обзор» в Поиске и кешированные мини-постеры (Вариант Б):** добавлена отключаемая боковая панель обзора (постер `86×122`, оценки `КП`/`IMDb`, «Трейлер», источник, сводка раздачи, кадры с лайтбоксом и быстрые действия) с адаптацией в шторку на узких экранах; в списке результатов отображаются мини-постеры `36×50` и оценки из локального кеша без лишних сетевых запросов, а клик по любой раздаче подгружает постер и рейтинг сразу для всех её вариантов в выдаче.
- **Исправление исчезновения оценок при навигации:** привязка выделения `TorrentsView` переведена напрямую на глобальный `DetailsState` (выбранная раздача и её оценки больше не сбрасываются при переключении вкладок), добавлена фоновая догрузка оценок для ранее кешированных постеров и защита от потери оценок при временном сбое сети, а бейджи `КП`/`IMDb` перенесены в приоритетную позицию на карточке.
- **Пул из 12 публичных зеркал JacRed в параллели:** добавлены `jac.red`, `ru.jac.black`, `jac.black`, `ru.jacred.stream` (`pp`), `jacred.stream` (`pp`), `jac-red.ru`, `jacred.su`, `jacblack.ru:9117`, `jr.maxvol.pro`, `jacred.viewbox.dev` (`viewbox`), `jac.stull.xyz` и `nmjc.duckdns.org` с одновременным опросом в режиме `auto` и детальным отчётом ответивших хостов по кнопке «Проверить».
- **Честная раздача `aria2c` (1:1), статистика трафика и Умный LAN-мост для Lampa / Smart TV:** добавлена раздача скачанных файлов через `aria2c` (по умолчанию до рейтинга `1.0`, с выбором `Выкл / 1:1 / 2:1 / Безлимит`, лимитом отдачи `1–10 МБ/с`, автовозобновлением при запуске и ручной кнопкой «Раздавать / Стоп»), верхняя панель пожизненного трафика `aria2c` (*Скачано / Отдано / Рейтинг*) в SQLite и встроенный Умный LAN-мост (`http://<LAN_IP>:8091` + `/offline.m3u`), отдающий скачанные файлы в Lampa и на Smart TV напрямую с диска по HTTP Range с переключаемой публикацией удалённых из TorrServer офлайн-файлов (`[На диске]`).
- **Исправление `aria2c`/`Гибрид`, кросс-ТВ `/viewed` Lampa, 3 режима превью Поиска, точные сиды и автосинхронизация кэша MatriX:** исправлен простой `aria2c` и «Гибрида» на 0% (публичные RU+глобальные трекеры, `"pause": "false"`, отслеживание `followedBy` метаданных, fast-fail `aria2c.log` и переключение на MatriX + всплывающее описание «Гибрида» при наведении); добавлена межкастовая синхронизация просмотренных серий `/viewed` между ТВ в Lampa через Умный LAN-мост; добавлены 3 режима подгрузки постеров в Поиске (*Все совпадения / Только выделенная / Весь поисковый запрос*), отображение постеров/оценок из JacRed, перенос точного постера и автодогрузка информации сразу при добавлении раздачи; сохранение реального числа сидов роя с пользовательским интервалом UDP-скрейпа (`0 = выкл`) и автоматическая отправка `/settings` (включая `CacheSize` и пресет `32 МБ`) в MatriX при старте и изменении в Настройках.
- **Умный каскад постеров и поддержка старых Samsung / Smart TV без Lampa (все 4 способа):** разделён TTL кеша постеров (14 дней для найденных и 2 часа для повторной попытки при отсутствии обложки), добавлено мгновенное переиспользование постера/рейтингов по нормализованному названию (`ё→е`, фильтрация токенов озвучки и fallback без года), прямое извлечение обложки с HTML тем RuTor/RuTracker; а на базе Умного LAN-моста реализованы универсальный плейлист `/all.m3u` (OTTPlayer/SS IPTV/ForkPlayer), каталог Media Station X (`/msx/start.json`), встроенный DLNA/UPnP MediaServer (отображается в «Источники» на ТВ) и кнопка **«На ТВ»** (поиск телевизора в сети и отправка в 1 клик с диска или через MatriX).
- **Усиленная бесключевая загрузка постеров (0 API-ключей):** добавлен прямой русский HD-постер Кинопоиска по `kp_id` (с валидацией заглушек), мост `RU → ID + EN` через Wikidata (`wbsearchentities` → `kp_id`/`imdb_id`/оригинальное название), открытый каталог Stremio Cinemeta, быстрый JacRed fallback по `infohash`/названию для «голых» magnet-раздач, повторный проход с допуском года `±2` и обрезкой подзаголовков, а также автовосстановление постера при сбое «мёртвого» хостинга картинок трекера.
- **Синхронизация сортировки Lampa / ТВ, защита от даунгрейда БД, облачные бэкапы и мобильный UI:** Умный LAN-мост (`:8091`) теперь всегда сортирует список раздач для Lampa, MSX, DLNA и `/all.m3u` в точном соответствии с сортировкой внутри программы (новые сверху); добавлен автоматический бэкап `pre_upgrade_*` при замене `.exe` на более новую версию, полная защита `app_data.db` (`PRAGMA user_version`) от отката на старую версию с безопасным Read-Only режимом, автозагрузка плановых и ручных полных бэкапов в WebDAV-облако (ротация 5 копий), 100% относительные `./...` пути для `save_path` и `TorrServer.exe`, выдвижное боковое мобильное меню со свайпом (`MobileDrawer`), настройки скрытия нижней панели и позиции статус-бара (`Сверху` / `Снизу` / `Скрыт`), а также чёткая иконка `256×256` PNG-in-ICO для Windows 11.
- **Точный порядок новых раздач в Lampa и сквозное запоминание серий (Android TV + Tizen):** Умный LAN-мост (`:8091`) теперь передаёт авторитетные `added_at` и строго убывающие `timestamp` в ответы `POST /torrents`, а восстановление/импорт в MatriX загружает раздачи хронологически — раздел «Торренты» в Lampa всегда повторяет сортировку `TorrServerUI`; добавлена двусторонняя синхронизация просмотренных серий (`MatriX /viewed` ↔ SQLite ↔ карточки сериалов с динамической кнопкой `▶ Продолжить S01E04` и отметкой при запуске серии); реализован встроенный кросс-ТВ ES5-плагин `http://<LAN_IP>:8091/lampa-sync.js` (Android TV + Samsung Tizen без аккаунта CUB, кнопка копирования «Плагин Lampa» в настройках LAN-моста), синхронизирующий `file_view`, `online_watched_last` и `torrents_view` через SQLite.
- **Автоустановщик прокси AmneziaWG в 1 клик:** в настройках VPN добавлена кнопка автоматического скачивания и распаковки `wireproxy-awg`/`wireproxy` в `UserData/vpn/`, а также ручной выбор файла и пересканирование.
- **Единая точная позиция просмотра (ПК ↔ ТВ, Варианты А + Б):** Умный LAN-мост (`:8091`) автоматически отмечает просмотренные серии при реальном стриминге (отсеивая короткие `<4 КБ` метаданные), а на ПК добавлен IPC-мониторинг позиции MPV/VLC с сохранением секунд в SQLite `playback_positions`, автовозобновлением (`--start` / `--start-time` / `/start`), отображением таймкода на карточке (`▶ Продолжить S01E04 (24:15)`) и публикацией прогресса в Lampa LAN-мост.
- **Опциональный трекер новых серий:** в Настройках («Поиск») добавлен отключаемый трекер обновлений сериалов (по умолчанию выключен, интервал `3/6/12/24 ч`, ручная проверка и исключение отдельных раздач); при выходе новых серий на карточке появляется зелёный бейдж `+N серии` и кнопка **«↻ Обновить»**, автоматически заменяющая старую раздачу в MatriX с переносом просмотренных серий (по `SxxExx`), позиций, заметок, плейлистов и постера.
- **Нативная сборка Android и Android TV (`.apk`):** добавлен нативный Android-бэкенд Slint (`android_main` в `torrserver_app`), JNI-мост (`MainActivity.kt` + `TorrServerForegroundService.kt`) для внешних плееров (Vimu/MX/VLC/Nova/Just Player) прямым HTTP-потоком, Foreground Service + WakeLock, буфера обмена, браузера, Android Keystore AES-256-GCM, загрузки `TorrServer-android-arm64`, Gradle-проект `android/` и автосборка `.github/workflows/build-android.yml`.
- **Исправление автономного AmneziaWG (`bropines/awg-wireproxy`):** приоритетная загрузка `bropines/awg-wireproxy` с полной поддержкой AmneziaWG 1.0/1.5/2.0 (`Jc`/`Jmin`/`Jmax`/`S1..S4`/`H1..H4` и WARP), чистая Rust-распаковка `.zip`/`.tar.gz` в памяти (`flate2`/`tar`/`zip`, без проблем кириллических путей и без коллизии `darwin`/`win`), диагностика запуска через `UserData/vpn/awg-proxy.log` со сквозной проверкой туннеля и замена символа `↻` на векторную иконку `refresh.svg`.
- **Экономия ОЗУ и кеша постеров (включена по умолчанию):** по умолчанию включены опции *«Не загружать кадры из фильмов»* (с ручной кнопкой **«Загрузить кадры»** во вкладке «Кадры» в Раздачах и Поиске) и *«Экономные постеры»* (сразу сжимает обложку в компактный `180×260` JPEG ~15 КБ и удаляет тяжёлый оригинал), а также добавлена кнопка **«Сжать кеш»** в «Метаданных» и «Менеджере хранилища» для очистки ранее накопленных кадров и тяжёлых оригиналов.
- **Улучшение журнала Диагностики:** новые события теперь всегда отображаются сверху вниз, текст строк журнала и `crash.log` можно свободно выделять мышью и копировать (`Ctrl+C`), добавлены кнопка копирования отдельной строки и кнопка **«Копировать»** для всего отфильтрованного журнала.
- **Выбор скачивания сериалов (Вариант B) и массовая очередь:** при нажатии «Скачать» на сериале теперь открывается окно выбора — **«Весь сериал (N сер., X ГБ)»** (все серии по порядку `SxxExx` с 1-й серии), **«Только SxxExx»** (следующая непросмотренная) или **«Отмена»**; добавлена кнопка **«Скачать все»** во вкладке «Файлы» и кнопки **«Пауза все» / «Старт все»** в «Загрузках».
- **3-уровневый умный поиск:** RuTor переведён с точной фразы на поиск «все слова» + нормализация `ё→е`/знаков препинания; добавлены автоматический второй проход JacRed по значимым словам с локальным нечётким фильтром по Левенштейну (исправляет пропуск предлогов вроде `«и»`) и бесключевое автоисправление опечаток через `iTunes` / `RuWikipedia` / `Wikidata` с уведомлением *«Показаны результаты для «…»»*.
- **Оптимизация ОЗУ движка TorrServer MatriX:** встроенная база RuTor внутри MatriX (`EnableRutorSearch`, занимавшая ~450–650 МБ ОЗУ в простое) отключена по умолчанию с предупреждением в Настройках; добавлен включённый по умолчанию режим **«Экономия ОЗУ MatriX»** (`GOGC=50`, авторасчёт `GOMEMLIMIT` под выбранный размер кэша и `GODEBUG=madvdontneed=1`), а также быстрая кнопка **«Сбросить кэш»** в панели Раздач и Настройках движка.
- **Выравнивание карточек Поиска и усиленный парсинг оценок/постеров трекеров:** в списке Поиска и «Топ 24ч» исправлено смещение строк к центру, добавлен постоянный слот постера `36×50` с градиентной заглушкой и годом релиза (как в Раздачах), убрано залипание старого заголовка и кнопки `...` в правой панели «Обзор» при переключении раздач, добавлен разделитель `•` в строке статуса, а парсер HTML тем RuTor/RuTracker научился извлекать `kp_id` из информеров `rating.kinopoisk.ru/<id>.gif`, `imdb_id` из ссылок `imdb.com/title/tt...` и текстовые оценки `Кинопоиск` / `IMDb`.
- **Сортировка и автоплейлист `[LAMPA]`-раздач, надёжная кросс-ТВ синхронизация серий (с плагином и без), инструкция в Настройках и подсветка плейлистов:** добавленные через Lampa раздачи теперь сразу получают актуальный `timestamp` в LAN-мосте (`:8091`) и отображаются в самом верху списка на ТВ, а Watchdog автоматически привязывает их к целевому плейлисту (`Мой`); усилена синхронизация серий между Android TV (включая встроенный VLC) и Samsung Tizen — без плагина (`GET`/`POST /viewed` + перехват `/stream`/`/play/` с `?hash=`) и с плагином `lampa-sync.js` (`epoch` после перезапуска ПК, монотонная защита от отката серии/времени при пробуждении спящего ТВ, pull-first и живое обновление `Lampa.Timeline`); во вкладке **Настройки → Загрузки** добавлена подробная карточка-инструкция с описанием работы моста и пошаговой установкой плагина на Android TV и Samsung Tizen; в правой панели «Обзор» активные плейлисты раздачи теперь подсвечиваются (`✓ Мой`) и переключаются кликом; исправлена сборка Android APK в GitHub Actions (`setup-java@v5` + безопасная установка Google `commandlinetools`).
- **Телеметрия LAN-моста + Wake Lock для ТВ, массовая отметка серий, автопоиск TorrServer в сети и исправление Android JNI:** исправлена компиляция JNI-моста `android_bridge.rs` для `aarch64-linux-android`; добавлена живая телеметрия подключённых клиентов Умного LAN-моста (`:8091`) с удержанием системного Wake Lock и Android Foreground Service на время стриминга на Smart TV (с 90-секундным grace-окном); во вкладке «Файлы» добавлены кнопки массовой отметки **«До этой ✓»** и **«Сбросить ✓»** с синхронизацией в SQLite, карточки и MatriX `/viewed`; в настройках удалённого движка добавлена кнопка **«Найти в сети»**, автоматически находящая запущенные в локальной сети Умные LAN-мосты (`:8091`) и TorrServer MatriX (`:8090`).
- **Исправление мгновенного вылета Android APK при запуске:** сохранены динамические точки входа `ANativeActivity_onCreate` и `android_main` (`strip = "debuginfo"`, `-Wl,-u,...`, `keepDebugSymbols` и CI-проверка `llvm-nm`/`libc++_shared.so`); на Android включён нативный жизненный цикл Slint `ui.run()` без преждевременного вызова `window_handle()` и десктопного трея; `reqwest` на Android переведён строго на `rustls-tls-webpki-roots`; `ANDROID_CTX` защищён от пересоздания `MainActivity`; добавлена прямая трассировка старта и паник в Android Logcat (`TorrServerUI`); запрос `POST_NOTIFICATIONS` отложен из `NativeActivity.onCreate()`, а уведомление `TorrServerForegroundService` переведено на монохромную иконку `ic_stat_torrserver.xml` с защитой от ограничений Android 14+.

## [1.0.0] - 2026-11-29
### Добавлено (Этап 7 — Диагностика, Live-профайлер и О программе)
- Реализован полноценный экран **«Диагностика и Профайлер»** (`DiagnosticsView` + `DiagnosticsState`): автоматическая проверка 7 подсистем (портативное хранилище `UserData/`, SQLite, движок TorrServer, видеоплееры, `SecretStore`, WebDAV, `crash.log`).
- Реализован фоновый **Live-профайлер** с обновлением каждые 2 секунды через Win32 API (`GetProcessTimes`, `K32GetProcessMemoryInfo`, `GetProcessHandleCount`, `GetGuiResources`): нагрузка CPU, Working Set, Private Bytes, число дескрипторов Handles, объектов GDI и USER, с экспортом снимка в JSON (`UserData/Exports/`).
- Реализован генератор **Markdown-снимка для ИИ** (`build_ai_markdown_snapshot`) без утечки секретов, паролей и cookies: копирование в буфер обмена и атомарный экспорт в `UserData/Exports/`.
- Добавлены инспекция и очистка `UserData/crash.log`, а также фильтрация журнала 300 событий по уровню (`ALL`/`INFO`/`WARN`/`ERROR`) и текстовому поиску.
- Обновлён экран **«О программе»**: добавлена проверка новых релизов на GitHub Releases API со сравнением SemVer и кнопкой открытия релиза рядом со встроенным `CHANGELOG.md`.

## [0.6.0] - 2026-11-29
### Добавлено (Этап 6 — SecretStore, WebDAV-синхронизация и Workspace)
- Реализовано шифрованное хранилище **SecretStore** (`UserData/secrets.enc`): режим **Windows DPAPI** (`CryptProtectData`/`CryptUnprotectData` с `CRYPTPROTECT_UI_FORBIDDEN`) и опциональный кроссплатформенный **Мастер-пароль** (`Argon2id` + `ChaCha20-Poly1305` AEAD, очистка памяти `zeroize`). Пароль Basic Auth движка, ключ Kinopoisk API, cookies RuTracker и пароль WebDAV хранятся только в `secrets.enc` и никогда не попадают в открытый `settings.json`.
- Реализована **WebDAV-синхронизация** (`Яндекс.Диск`, `Облако Mail.ru`, `Custom URL`) с проверкой подключения (`PROPFIND`), блокировкой `.sync.lock` (TTL 120 с), слиянием `settings.json` строго по монотонному `revision`, консистентными снапшотами SQLite (`VACUUM INTO`) и модальным окном разрешения конфликтов БД (`DbConflictModal`: *Оставить локальную*, *Взять облачную*, *Бэкап + облачная*, *Отмена*).
- Добавлен фоновый планировщик локальных `VACUUM INTO` бэкапов SQLite (`Выкл` / `Ежедневно` / `Еженедельно`, ротация до 3 копий).
- Реализован экран **«Рабочее пространство»** (`WorkspaceView` + `WorkspaceState`): переключение сеток `1/3`, `2/3`, `3/3`, сохранение/применение/удаление пресетов в SQLite (`workspace_presets`), изменение порядка модулей, открепление любой вкладки в нативное окно Slint **`DetachedWindow`** и безопасный запуск внешних `.exe`-модулей из `UserData/modules/`.

## [0.5.0] - 2026-11-29
### Добавлено (Этап 5 — Поиск, RuTracker HTTP + Edge WebView2 и История)
- Реализован параллельный агрегатор поиска (`RuTor`, `RuTracker`, `JacRed`) и вкладка **«Топ 24ч»** (`RuTor + JacRed`) с дедупликацией по `infohash` и нормализованному названию + размеру (приоритет по числу сидов).
- Реализован HTTP-провайдер **RuTracker** с кодировкой `Windows-1251` (`encoding_rs`), поддержкой HTTP/HTTPS/SOCKS5-прокси (`reqwest` `socks`), передачей сессионных cookies в памяти, детектом Cloudflare/логина и автоматическим извлечением `magnet:` со страницы темы.
- Реализовано изолированное опциональное окно системного **Windows Edge WebView2** (`wry` на выделенном STA COM-потоке с профилем в `UserData/torrserver/webview2/`): ручная авторизация и обход Cloudflare на RuTracker, прямой перехват кликов по `magnet:` в TorrServer и автоматический сбор cookies (`cookies_for_url`) при закрытии окна.
- Реализован экран **«Поиск и Топ 24ч»** (`SearchView` + глобальный `SearchState`): фильтры качества (4K/1080p/HDR), фильтр провайдера, сортировка (сиды, размер, дата), панель настройки провайдеров/прокси/cookie и действия (`▶` добавить и смотреть, `+` добавить, `★` избранное, `↗` тема).
- Реализован экран **«История и Избранное»** (`HistoryView` + `HistoryState`) с атомарным хранилищем `UserData/torrserver/history.json` (лимит 200 записей с сохранением избранного), автоматической записью просмотров при запуске плеера и автодобавлением удалённой раздачи обратно в TorrServer при повторном запуске.

## [0.4.0] - 2026-11-29
### Добавлено (Этап 4 — Правая панель деталей и каскад метаданных)
- Реализована полная правая панель деталей (`DetailsInspector` + глобальный `DetailsState`) с 4 вкладками: **Обзор**, **Файлы**, **Кадры** и **Пиры**.
- Реализован 5-уровневый каскад метаданных с 7-дневным локальным кешем (`UserData/torrserver/posters/<hash>.json`) и проверкой магических байт изображений (`JPEG`/`PNG`/`WEBP`, до 6 МБ):
  1. Поля TorrServer / Lampa (`poster`, `data`);
  2. Лёгкий HTML-парсинг тем RuTracker / RuTor (`og:image`, `og:description`, `postImg`);
  3. Kinopoisk Unofficial API v2.1/v2.2 (постер, рейтинги, жанры, описание, кадры `STILL` при наличии опционального ключа);
  4. IMDb Suggestion API + JSON-LD (`application/ld+json`) + кадры трейлера;
  5. Wikidata (`P345` IMDb ID) → RuWikipedia REST summary.
- Вкладка «Обзор»: постер, рейтинги KP/IMDb, жанры, год/длительность, синопсис, кнопки «Обновить инфо» и «Тема на трекере», а также сохранение личных заметок в SQLite (`torrents_notes`).
- Вкладка «Файлы»: загрузка `file_stats` с TorrServer (`POST /torrents`, `action: get`), фильтр «Только видео», автоопределение кодеков, отметки просмотренных серий с сохранением в SQLite и прямой запуск воспроизведения конкретного `file_id`.
- Вкладка «Кадры» + полноэкранный модальный лайтбокс (`FrameLightbox`) с навигацией `←`/`→`.
- Вкладка «Пиры»: таблица пиров/роя и 16-точечный live-график скорости загрузки выбранной раздачи, обновляемый по тикам Watchdog.

## [0.3.0] - 2026-11-29
### Добавлено (Этап 3 — Движок TorrServer и управление раздачами)
- Реализован HTTP-клиент TorrServer (`TorrServerClient`): локальный и удалённый режимы, HTTP Basic Auth, измерение пинга `/echo`, детект несовместимой ветки Silo (YAML / 404), управление раздачами (`/torrents`, `/torrent/upload`), плейлисты (`/playlist`, `/playlistall/all.m3u`) и двусторонняя синхронизация `/settings`.
- Реализован менеджер версий GitHub `YouROK/TorrServer` MatriX: получение списка релизов (с встроенным резервным списком), загрузка до 3 попыток с live-прогрессом, проверкой PE-заголовка `MZ` и минимального размера, а также выбор локального `.exe`.
- Реализован менеджер локального процесса (`LocalEngineManager`): скрытый запуск (`CREATE_NO_WINDOW`), переподключение к запущенному движку, управление приоритетом процесса, опция `keep_alive_on_exit` и Watchdog (1.6 с при открытом окне / 5 с в трее, автоперезапуск после 3 сбоев).
- Реализовано определение сетевых адресов (`127.0.0.1` + LAN IPv4 через UDP-пробу) с копированием и открытием веб-панели для Smart TV.
- Реализовано управление раздачами: добавление по Magnet/infohash, вставка из буфера, системный диалог и `WM_DROPFILES` для `.torrent`, монитор буфера обмена (1.2 с), локальный бэкап и автовосстановление (`torrents_saved.json`, `torrents_links.json`, `torrents_meta.json`), экспорт/импорт JSON, фильтры с живыми счётчиками, 5 режимов сортировки и действия над строками (Смотреть, Сброс кэша, Magnet с трекерами, `.m3u`, Удалить).
- Реализован модуль `player.rs` (автопоиск 13+ видеоплееров Windows через файловую систему, пакетные менеджеры, реестр и ассоциации, свой `.exe`, CLI-аргументы и системный `.m3u` fallback).

## [0.2.0] - 2026-11-29
### Добавлено (Этап 2 — Интеграция с Windows OS)
- Реализован Single Instance (`CreateMutexW` по SHA-256 пути `UserData/` + локальный IPC-сокет `interprocess` с командой `SHOW`).
- Реализован системный трей Windows (`tray-icon` в выделенном Win32 message-loop потоке): ЛКМ скрыть/показать, двойной клик на передний план, меню (*Открыть окно*, *Перезапустить TorrServer*, *Открыть веб-панель*, *Выход*), опции сворачивания при запуске (`--minimized`) и при закрытии (`X`).
- Реализован 3-режимный автозапуск (*Выкл* / ярлык `.lnk` через `WScript.Shell` / реестр `HKCU\...\Run`), автодобавление `--minimized`, детектор переноса `.exe` (`needs_repair`) и кнопка «Исправить» в настройках.
- Реализовано сохранение/восстановление геометрии окна с проверкой видимости мониторов (`MonitorFromRect` + fallback на основной экран), переключение тёмного заголовка окна (`DWMWA_USE_IMMERSIVE_DARK_MODE`), перехват `WM_DROPFILES` для `.torrent` и режим «Удержание в памяти» (`NORMAL` / `ABOVE_NORMAL`).

## [0.1.0] - 2026-11-29
### Добавлено (Этап 0 и Этап 1)
- Создана корневая документация проекта (`AGENTS.md`, `SPEC.md`, `ARCHITECTURE.md`, `DESIGN_SYSTEM.md`, `ATLAS.md`, `DECISIONS.md`, `HANDOFF.yaml`, `BUGS.md`, `CHANGELOG.md`).
- Настроен Cargo workspace из 5 изолированных слоёв: `core`, `infra`, `platform`, `ui`, `app`.
- Настроен GitHub Actions workflow для портативной сборки Windows x64 (`+crt-static`, стек 8 МБ, Per-Monitor V2 DPI manifest, архив `TorrServerUI-win-x64-portable.zip`).
- Реализовано портативное хранилище `UserData/`, автомиграция из устаревших `data/` и `config.json`, режим Read-Only Fallback (`?immutable=1`).
- Реализован `settings.json` (`schema_version = 2`, монотонный `revision`, `#[serde(flatten)] extra`, атомарная запись `.tmp` + `rename`, защита от даунгрейда схемы).
- Реализован слой SQLite (`app_data.db`: WAL, `busy_timeout = 5000`, `user_version = 1`, `kv_meta`, `workspace_presets`, `torrents_notes`, бэкапы `VACUUM INTO` с ротацией до 3 копий, `wal_checkpoint(TRUNCATE)` при выходе).
- Реализованы ротируемый журнал `UserData/Logs/torrserver-ui.log` (1 МБ, буфер 300 событий) и паник-хук `UserData/crash.log`.
- Собран базовый Slint UI в стиле Windows 11 Fluent: `Theme` (Dark / Light / Auto + системный акцент Windows), 3 режима сайдбара, адаптивность Desktop / Compact (640×480) / Mobile, нижний статус-бар, локализация `ru`/`en`, экран «О программе» со встроенным `CHANGELOG.md`.

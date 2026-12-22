//! Built-in step-by-step QA verification scenarios rendered in About -> «Чек-лист (QA)».
//! Rules in `AGENTS.md` require keeping these items synchronized on every feature/release update.

use std::collections::HashMap;
use std::sync::Arc;

use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{DiagnosticsState, MainWindow, QaChecklistRow};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::{AppController, APP_VERSION};

const QA_SETTINGS_KEY: &str = "qa_checklist_statuses_v1";

struct QaSpec {
    id: &'static str,
    module: &'static str,
    title: &'static str,
    steps: &'static str,
    expected: &'static str,
}

const QA_SCENARIOS: &[QaSpec] = &[
    QaSpec {
        id: "p2p_community_write",
        module: "P2P и Каталог",
        title: "Общая комната «Русскоязычное сообщество» открыта для всех",
        steps: "Включите P2P → откройте комнату «Русскоязычное сообщество» → напишите текст и нажмите Отправить.",
        expected: "Поле ввода активно (не Read-Only), сообщение появляется сразу, без Internet-пиров висит в очереди, при появлении пира доставляется.",
    },
    QaSpec {
        id: "p2p_family_dm",
        module: "P2P и Каталог",
        title: "Семейный чат 1-на-1 (ContactTicket, E2EE, фото и голосовые)",
        steps: "«+ Новая» → «1-на-1» → скопируйте «Моя карточка» (asrx-contact://v1/...) и передайте второму устройству → отправьте текст, фото 🖼, голосовое 🎤 и реакцию 👍.",
        expected: "Чат шифруется E2EE, отображается статус ✓ Доставл. / ✓✓ Прочит., «печатает…», открывается превью фото и проигрывается голосовое.",
    },
    QaSpec {
        id: "p2p_custom_catalog",
        module: "P2P и Каталог",
        title: "Создание личного/клубного Каталога и изоляция раздач",
        steps: "«+ Новая» → «Группа» → тип «Каталог» → добавьте раздачу (+ Предложить) с описанием → переключитесь на «Вечный каталог сообщества» и обратно.",
        expected: "Новая запись остаётся только в своём каталоге и не смешивается с «Вечным каталогом сообщества». Шторка → «Комната» → выдает инвайт asrx-invite:// для друзей.",
    },
    QaSpec {
        id: "p2p_catalog_votes_edit",
        module: "P2P и Каталог",
        title: "Живое обновление правок, удалений и оценок в каталоге",
        steps: "Отредактируйте или удалите сообщение на первом устройстве; проголосуйте «+1 / Спам» в каталоге.",
        expected: "У второго участника в открытой комнате правка/удаление и пересчёт рейтинга отображаются сразу без перезахода в комнату.",
    },
    QaSpec {
        id: "p2p_file_ticket",
        module: "P2P и Каталог",
        title: "Передача файла по одноразовому билету (FileTicket / iroh)",
        steps: "Откройте шторку → «Файлы» → «Создать билет» → выберите файл → отправьте полученный билет в чат и скачайте с другого устройства.",
        expected: "Прогресс чанков и контрольная сумма BLAKE3 сходятся, файл сохраняется в UserData/downloads или blobs.",
    },
    QaSpec {
        id: "movies_dual_engine",
        module: "Фильмы и Плеер",
        title: "MatriX-стриминг vs Офлайн-загрузки (librqbit/aria2c)",
        steps: "Добавьте раздачу из Поиска или magnet: выберите «Смотреть (MatriX)» для онлайн-потока и «Скачать (Офлайн)» для сохранения на диск.",
        expected: "MatriX отдаёт поток по 127.0.0.1:8090 / LAN; вкладка «Загрузки (Офлайн)» качает на диск с паузой, проверкой и очередью.",
    },
    QaSpec {
        id: "movies_embedded_player",
        module: "Фильмы и Плеер",
        title: "Встроенный плеер (libmpv): дорожки, субтитры и авторизация",
        steps: "Откройте фильм во встроенном плеере (в т.ч. при включённом Basic Auth на MatriX) → переключите аудиодорожку, субтитры и перемотку.",
        expected: "Видео стартует без ошибки авторизации, переключаются звук/субтитры, сохраняется позиция просмотра серии.",
    },
    QaSpec {
        id: "music_wave_charts",
        module: "Музыка",
        title: "«Моя волна», Топ-чарты и живой статус парсеров",
        steps: "Откройте «Моя волна (музыка)» → проверьте вкладки «Моя волна», «Топ-чарты» и «Поиск» (введите артиста).",
        expected: "Над поиском видна строка здоровья источников (N/M ок), треки запускаются с предзагрузкой следующего трека (включая Android).",
    },
    QaSpec {
        id: "music_playlists_offline",
        module: "Музыка",
        title: "Пользовательские плейлисты и офлайн-кэш",
        steps: "Создайте свой плейлист, добавьте 2 трека и нажмите сохранение трека офлайн.",
        expected: "Плейлист сохраняется после перезапуска, синхронизируется в бэкапах, а закреплённый трек играет при отключённом интернете.",
    },
    QaSpec {
        id: "browser_onion_intercept",
        module: "Браузер и Tor",
        title: "Внутренний браузер: произвольный URL, .onion, закладки и перехват",
        steps: "Откройте «Браузер» → введите сайт или .onion-ссылку (при включённом Tor) → сохраните в закладки → нажмите на magnet: или .torrent-ссылку.",
        expected: "Страница открывается во внутреннем окне, .onion идёт через прокси Tor/AWG, а magnet/.torrent перехватываются сразу в AsrX.",
    },
    QaSpec {
        id: "backup_update_sync",
        module: "Бэкапы",
        title: "Полный бэкап (настройки + БД + p2p_chat.db) и самообновление",
        steps: "«Настройки» → «Синхронизация и Бэкапы» → «Создать бэкап сейчас»; «О программе» → «Проверить обновления».",
        expected: "Архив включает settings, db.sqlite и p2p_chat.db без ошибок; проверка GitHub Releases находит актуальную сборку и контрольные суммы.",
    },
    QaSpec {
        id: "p2p_clipboard_drawer",
        module: "P2P и Каталог",
        title: "Копирование/вставка (Ctrl+V RU/EN, ⋮, ПКМ) и вёрстка шторки P2P",
        steps: "В «Сообществе» проверьте вставку magnet-ссылки через Ctrl+V (в русской и английской раскладке), кнопку вставки и меню ⋮, ПКМ по сообщению; откройте правую шторку Файлы / Комната / Закладки / P2P.",
        expected: "Вставка/копирование работают во всех полях и пузырьках сообщений, а поля внутри правой шторки идут плотно без гигантских вертикальных разрывов.",
    },
    QaSpec {
        id: "movies_gpu_player_resize",
        module: "Фильмы и Плеер",
        title: "Встроенный GPU-плеер (Windows HWND): полный размер, без зависаний и фильтрация музыки",
        steps: "Запустите фильм в режиме GPU (vo=gpu) → измените размер окна и скройте/покажите панель; проверьте список «Раздачи» после запуска музыки.",
        expected: "Видео заполняет всю область плеера на непрозрачном фоне #05070B без просвечивания списка, программа не зависает, идёт таймкод; музыкальные раздачи не попадают в фильмы.",
    },
    QaSpec {
        id: "music_fallback_custom_source",
        module: "Музыка",
        title: "Цепочка площадок, 3 новых источника и свой парсер {query}",
        steps: "Откройте «Топ-чарты» и нажмите Play на треке; в «Настройки → Музыка» отключите/переставьте источники (↑/↓) и задайте свой шаблон URL с {query}.",
        expected: "AsrX перебирает включённые площадки (включая Audius, Internet Archive, Drivemusic и свой источник), не переключает молча на случайную песню и при полном отсутствии выводит понятную ошибку со списком проверенных источников.",
    },
    QaSpec {
        id: "p2p_bootstrap_tor_diag",
        module: "Браузер и Tor",
        title: "Чистое сообщение P2P bootstrap и причина ошибки Tor .onion",
        steps: "Включите P2P без файла bootstrap_cache.json; откройте .onion-сайт (например RuTracker) при проблемах с сетью/мостами.",
        expected: "В шторке P2P нет сырого `os error 2` (показывается русское пояснение и подсказка про Relay-only); в логе/статусе Tor видна точная причина ошибки подключения arti или таймаута.",
    },
    QaSpec {
        id: "ui_argus_settings_nav",
        module: "Оформление",
        title: "Тёмная графитовая тема Argus, верхняя/боковая навигация и поиск настроек",
        steps: "Запустите программу (проверьте тёмный графитовый фон и верхнюю панель вкладок); откройте «Параметры», введите в поиске «графики» и «шрифт», переключите навигацию «Сбоку» ↔ «Сверху» и измените размер шрифта (11–20 px).",
        expected: "По умолчанию активна тёмная графитовая тема (#191919/#2B2B2B, акцент #4CC2FF) и верхние вкладки с подчёркиванием. Поиск фильтрует категории слева, переход между верхней и боковой навигацией работает мгновенно без пустых отступов, все настройки сохраняются после перезапуска.",
    },
    QaSpec {
        id: "ui_argus_optional_toggles",
        module: "Оформление",
        title: "Отключаемые графики-спарклайны, статус-бар, бейджи и анимации (Выкл)",
        steps: "В «Параметры → Анимации и графики» выключите графики в «Раздачах» и «Диагностике» (или нажмите × на полосе), скройте статус-бар, бейджи и тепловую подсветку, переведите анимации в «Выкл».",
        expected: "Каждый элемент исчезает сразу без перезапуска; полоса из 5 графиков не тратит ресурсы при выключении; при анимациях «Выкл» все переходы происходят мгновенно (0 мс).",
    },
    QaSpec {
        id: "sidecars_bundled_out_of_box",
        module: "Фильмы и Плеер",
        title: "Готовые бинарники из коробки (MatriX, libmpv, aria2c, rqbit, tor, wireproxy)",
        steps: "Распакуйте чистую сборку без папки UserData → запустите AsrX → проверьте онлайн-просмотр (MatriX + libmpv), аудио в «Моей волне» (libmpv vid=no), офлайн-загрузку (rqbit/aria2c) и запуск Tor/AmneziaWG; при необходимости обновите модуль в Настройках.",
        expected: "Все модули находятся сразу рядом с программой (на Android — в nativeLibraryDir) без обязательной докачки при первом запуске; обновлённые в UserData бинарники имеют приоритет над встроенными.",
    },
    QaSpec {
        id: "sidecar_hub_ondemand_sha256",
        module: "Оформление",
        title: "Sidecar Hub (9 модулей): автосон 10–15 мин, SHA-256 обновление, откат и защита от зомби",
        steps: "Откройте «Параметры → Система и автозапуск» → пролистайте до «Модули и бинарники (Sidecar Hub)» → проверьте точки статусов всех 9 модулей (вкл. asrx-p2p), откройте вкладку «Загрузки» (пробуждение rqbit), нажмите «Обновить» (или «Установить» для ffmpeg) и при желании «Откатить к встроенному»; закройте AsrX.",
        expected: "На старте активен только MatriX; asrx-p2p отображается как «Спит (Eco)» до включения P2P и обновляется из asrx-p2p-latest с проверкой SHA-256; rqbit просыпается при входе в «Загрузки» и засыпает через 10 мин простоя; откат удаляет только копию в UserData/; после выхода из AsrX дочерние процессы закрываются.",
    },
    QaSpec {
        id: "bundled_ready_players",
        module: "Фильмы и Плеер",
        title: "Готовые встроенные плееры: MPV (Windows/macOS x64+arm64) и ExoPlayer Media3 (Android)",
        steps: "На чистой системе (включая macOS Intel x64/Universal и Android с включённым Basic Auth на MatriX) нажмите «Смотреть» на фильме. Перемотайте на середину, переключите дорожку/субтитры, закройте плеер и откройте карточку раздачи снова.",
        expected: "На Windows/macOS открывается встроенный портативный MPV с родным OSD и сохранением позиции через IPC; на Android ExoPlayerActivity открывает поток даже с Basic Auth (user:pass), поддерживает жесты ±10с/яркость/громкость и сохраняет позицию для кнопки «▶ Продолжить».",
    },
    QaSpec {
        id: "asrx_p2p_standalone_sidecar",
        module: "P2P и Каталог",
        title: "Отдельный процесс asrx-p2p: Eco-поиск, реальный bootstrap и паритет событий",
        steps: "При выключенном P2P проверьте офлайн-поиск в Загрузках и вкладку «Хранилище»; затем включите P2P, нажмите «Проверить bootstrap сейчас», откройте глобальный поиск FTS5, фильтры комнат, карточку пира, реакции и голосовые/фото в личном чате.",
        expected: "До включения P2P процесса asrx-p2p нет в памяти (0 МБ), но офлайн-поиск FTS5 и счётчик индекса работают; при включении стартует sidecar, bootstrap обновляет bootstrap_cache.json (GitHub / DoH TXT) и релеи, фильтры/карчка пира/сортировка/уведомления работают идентично встроенной сборке.",
    },
    QaSpec {
        id: "tray_minimized_lifecycle",
        module: "Оформление",
        title: "Запуск свёрнутым в трей и закрытие в трей (нативное Win32 SW_HIDE)",
        steps: "В «Параметры → Система и автозапуск» включите «Запускать свёрнутым в трей» и «Сворачивать в трей при закрытии (×)». Закройте AsrX, запустите AsrX.exe через ярлык. Проверьте иконку в трее, кликните по ней; затем закройте окно на крестик и запустите ярлык AsrX.exe повторно.",
        expected: "Программа не вылетает при запуске: окно скрывается в трей, процесс остаётся активным в диспетчере задач. Клик по трею мгновенно восстанавливает окно; нажатие крестика прячет окно без завершения процесса; повторный запуск ярлыка активирует Single Instance IPC и выводит окно на передний план.",
    },
    QaSpec {
        id: "search_cast_to_tv",
        module: "Фильмы и Плеер",
        title: "Быстрая отправка фильма на Smart TV прямо из Поиска",
        steps: "Откройте «Поиск и Топ», найдите фильм и нажмите кнопку «ТВ» / «На ТВ» на карточке результата или иконку ТВ внизу правой панели обзора (при включённом Smart TV в одной Wi-Fi/LAN сети и при выключенном ТВ).",
        expected: "При наличии DLNA Smart TV раздача автоматически добавляется в MatriX и сразу отправляется на ТВ с тостом «Отправлено на «…»». Если ТВ не найден в сети, появляется понятное уведомление вместо молчаливого сбоя.",
    },
    QaSpec {
        id: "dlna_tv_remote_seek_audio",
        module: "Фильмы и Плеер",
        title: "Встроенный пульт ТВ: перемотка, громкость, выбор дорожки и режим «Старый ТВ (TS/AAC)»",
        steps: "Отправьте фильм/офлайн-файл на Smart TV → проверьте нижний пульт ТВ (Пауза/Пуск, ±15с/+30с/±1м, клик по шкале времени, громкость/Mute) → откройте «Дорожки / ТВ ▾» (установите FFmpeg при отсутствии), переключите аудиодорожку и режим «Старый ТВ».",
        expected: "Отображается актуальное время и статус ТВ; при смене порта ТВ выполняется авто-повтор через SSDP; Wake Lock удерживает устройство от сна во время потока; перемотка работает напрямую или автоматически переключается на серверный поток FFmpeg (/tv-remux/); смена дорожки и режим «Старый ТВ (TS/AAC)» продолжают воспроизведение с текущего таймкода без DTS-ошибок на ТВ ~2013–2016 гг.",
    },
    QaSpec {
        id: "sidecar_bundle_and_nav_dedup",
        module: "Система",
        title: "Встроенные бинарники, автоапдейт ZIP, кнопка «Отменить» и меню без дублей",
        steps: "Проверьте левое меню/шапку (без дублей), затем в «Настройки → Система и автозапуск» проверьте наличие rqbit, Tor (+ lyrebird), ffmpeg и asrx-p2p, а также кнопку «Отменить» во время установки/обновления модуля.",
        expected: "Все бинарники упакованы в переносимый ZIP и сохраняются при автообновлении; «Установить» скачивает без зависания, кнопка «Отменить» сразу прерывает загрузку, а «Диагностика» и «О программе» находятся внутри «Настроек».",
    },
    QaSpec {
        id: "music_chart_playback_resilience",
        module: "Музыка",
        title: "Запуск любых треков из «Топ-чартов» (очистка названий, YT/Piped/SoundCloud HLS и прокси)",
        steps: "Откройте «Моя волна (музыка) → Топ», нажмите Play на нескольких треках (включая треки с feat./ремиксами и при включённом AmneziaWG/Tor в режиме «Авто»).",
        expected: "Трек находится и запускается через YouTube Music / YouTube WEB / Piped / Invidious / SoundCloud (MP3 и HLS .m3u8) / Hitmotop / Sefon / Audius без зависаний yt-dlp и без ручного переключения прокси.",
    },
    QaSpec {
        id: "unified_argus_table",
        module: "Фильмы и Плеер",
        title: "Единая таблица Argus: 20 столбцов, ширина, порядок, ПКМ-меню и «Конструктор»",
        steps: "Откройте «Поиск и Топ» и «Раздачи» → кликните заголовки для сортировки → потяните и дважды кликните правую границу столбца → перетащите заголовок для перестановки → откройте ПКМ по шапке/строке и «Столбцы» / «Конструктор» → перезапустите AsrX.",
        expected: "Оба списка отображают единую однострочную таблицу с «—» для пустых полей и тепловой подсветкой сидов/размера; ширина, автоширина, порядок, пресеты, плотность, кнопки действий и сортировка общие и сохраняются в settings.json.",
    },
    QaSpec {
        id: "win_tray_taskmgr_grouping",
        module: "Система",
        title: "Единая иконка AsrX в трее/окне и группировка всех модулей в Диспетчере задач Windows",
        steps: "Запустите AsrX.exe на Windows, откройте системный трей и Диспетчер задач → Приложения; при работе TorrServer/rqbit/Tor/aria2c сверните и разверните группу `> AsrX` → затем полностью выйдите через меню трея.",
        expected: "В трее, заголовке окна, панели задач и Диспетчере задач везде видна синяя иконка AsrX; все запущенные модули свёрнуты внутри `> AsrX (N)` с общим подсчётом ОЗУ, а после выхода локальный TorrServer завершается без висящего остатка.",
    },
    QaSpec {
        id: "activity_statusbar_popover",
        module: "Система",
        title: "Живой индикатор и всплывающее окно действий в статус-баре (перебор источников)",
        steps: "Выполните поиск, запустите трек в «Моей волне» или отправку на ТВ → проследите за пилюлей в статус-баре → кликните по ней → проверьте «Текущее | Недавнее», «Закрепить», раскрытие деталей шага и «Открыть в Диагностике ↗» → проверьте переключение опции в «Конструкторе» и «Анимациях и графиках».",
        expected: "Статус-бар не прыгает по ширине, показывает текущий шаг, счётчик и время; поп-овер 470×326 закрывается кликом снаружи или Esc (если не закреплён), хранит пошаговый перебор источников, а переключатель скрывает/возвращает индикатор без перезапуска.",
    },
    QaSpec {
        id: "activity_real_monitor_argus",
        module: "Система",
        title: "«Диагностика → Реальный монитор»: 7-колоночная таблица Argus, группировка и F9",
        steps: "Откройте «Настройки → Диагностика → Реальный монитор» → сверните/разверните цепочку `#id`, проверьте фильтры по статусу/модулю/поиску, потяните границу столбца (и ПКМ сброс ширины), включите «Пауза» и «Лог на диск», нажмите `F9` и «Копировать цепочку».",
        expected: "Единая лента с статус-баром без дублей логгера: видны стартовые события и цепочки `#id`, столбцы меняют ширину, в нижней панели отображаются детали шага, копирование отдаёт полный трассировочный лог, а `F9` сохраняет PNG-скриншот без ошибок.",
    },
    QaSpec {
        id: "argus_step1_foundation",
        module: "Оформление",
        title: "Фундамент Argus: 4-блочный профиль, совместимость settings.json и Ctrl+Shift+R",
        steps: "Запустите AsrX поверх старого плоского settings.json → проверьте появление UserData/design.json и layout.json после изменения профиля/темы → нажмите Ctrl+Shift+R или «Восстановить интерфейс (Ctrl+Shift+R)» в трее → проверьте «Реальный монитор» на предупреждения Warn (`!`).",
        expected: "Старый settings.json загружается без потери настроек и атомарно сохраняется в формате portable/device_local; design.json и layout.json создаются без ошибок; Ctrl+Shift+R и пункт трея возвращают скрытые зоны/шестерёнки и открывают «Конструктор»; предупреждения отображаются янтарным статусом `! Предупр.`.",
    },
    QaSpec {
        id: "argus_step2_table_header_core",
        module: "Оформление",
        title: "Ядро Argus (Шаг 2): UnifiedTableV2 (138 колонок), UnifiedHeader и HeaderStatusBar (26 сводок)",
        steps: "Проверьте в сборке/юнит-тестах: каталог 138 колонок (24+23+18+36+37), невозможность скрыть/открепить «Название», Auto-режим на узком окне (4→3), Shift+Click мульти-сортировку (до 3), 26 сводных метрик (предупреждение #9 о свободном месте), overflow «Ещё ▾» в узкой шапке, кнопки «⚙ Шапка» / «▦ Таблица» и сохранение table_v2_config.json / header_config.json.",
        expected: "Все 138 уникальных колонок доступны в модалке «▦ Таблица», «Название» остаётся однострочным слева, в HeaderStatusBar показаны первые слева кнопки конфигурации (при выключенном hide_gear_buttons), правый статус открывает мини-лог, а изменения атомарно сохраняются и поддерживают Undo.",
    },
    QaSpec {
        id: "argus_step3_tabs_zones_constructor",
        module: "Оформление",
        title: "Argus (Шаг 3): независимые вкладки, 7 зон «⚙», брейкпоинты 1200/900/640 и «Конструктор»",
        steps: "Отсортируйте «Поиск и Топ» по сидам, а «Раздачи» по дате и перезапустите приложение; нажмите «⚙» на любой из 7 зон, включите «🔓 Редактировать раскладку», перенесите виджет между З4 и З7, проверьте дубликат-подстроки и 2 px прогресс в «Загрузках (Офлайн)», проверьте ширины окна 1280 / 960 / 720 px и «Конструктор → JSON раскладки».",
        expected: "Сортировка, столбцы и сводки сохраняются отдельно для каждой вкладки (`table_v2_tabs.json`); все 7 зон имеют рабочие `⚙` (скрываются через clean-screen); при 960 px инспектор З6 становится оверлей-шторкой; при 720 px З1 сворачивается в 52 px иконки и З2 открывается поповером без обрезания интерфейса.",
    },
];


pub fn sync_qa_checklist_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let statuses = load_qa_statuses(ctrl);
    let ds = ui.global::<DiagnosticsState>();
    let filter = ds.get_qa_filter_module().to_string();
    let (rows, total, pass, bugs) = build_rows_and_counts(&statuses, &filter);
    ds.set_qa_items(ModelRc::new(VecModel::from(rows)));
    ds.set_qa_total_count(total);
    ds.set_qa_pass_count(pass);
    ds.set_qa_bug_count(bugs);
}

pub fn wire_qa_checklist_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ds = ui.global::<DiagnosticsState>();
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_qa_filter(move |module_name| {
            if let Some(win) = w.upgrade() {
                win.global::<DiagnosticsState>()
                    .set_qa_filter_module(module_name);
                sync_qa_checklist_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_set_qa_status(move |id, status| {
            let id_str = id.to_string();
            let clamped = status.clamp(0, 3);
            c.mutate_settings(|s| {
                let mut map = read_map_from_settings(s);
                if clamped == 0 {
                    map.remove(&id_str);
                } else {
                    map.insert(id_str, clamped);
                }
                if let Ok(val) = serde_json::to_value(map) {
                    s.extra.insert(QA_SETTINGS_KEY.to_string(), val);
                }
            });
            if let Some(win) = w.upgrade() {
                sync_qa_checklist_to_ui(&c, &win);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_reset_qa_checklist(move || {
            c.mutate_settings(|s| {
                s.extra.remove(QA_SETTINGS_KEY);
            });
            if let Some(win) = w.upgrade() {
                sync_qa_checklist_to_ui(&c, &win);
            }
            show_toast(&c.runtime, &w, "Отметки чек-листа сброшены.");
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ds.on_copy_qa_report(move || {
            let report = format_qa_report(&c);
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match set_clipboard_text(&report) {
                    Ok(()) => "Отчёт проверки (QA) скопирован — вставьте его в чат.".to_string(),
                    Err(e) => format!("Не удалось скопировать отчёт: {e}"),
                };
                show_toast(&c_bg.runtime, &w_bg, note);
            });
        });
    }
}

fn load_qa_statuses(ctrl: &Arc<AppController>) -> HashMap<String, i32> {
    ctrl.settings
        .lock()
        .map(|s| read_map_from_settings(&s))
        .unwrap_or_default()
}

fn read_map_from_settings(s: &torrserver_core::AppSettings) -> HashMap<String, i32> {
    s.extra
        .get(QA_SETTINGS_KEY)
        .and_then(|v| serde_json::from_value::<HashMap<String, i32>>(v.clone()).ok())
        .unwrap_or_default()
}

fn build_rows_and_counts(
    statuses: &HashMap<String, i32>,
    filter_module: &str,
) -> (Vec<QaChecklistRow>, i32, i32, i32) {
    let mut rows = Vec::new();
    let total = QA_SCENARIOS.len() as i32;
    let mut pass = 0i32;
    let mut bugs = 0i32;
    let filter_all = filter_module.is_empty() || filter_module == "Все";

    for spec in QA_SCENARIOS {
        let st = *statuses.get(spec.id).unwrap_or(&0);
        if st == 1 {
            pass += 1;
        } else if st == 2 {
            bugs += 1;
        }
        if filter_all || spec.module == filter_module {
            rows.push(QaChecklistRow {
                id: SharedString::from(spec.id),
                module: SharedString::from(spec.module),
                title: SharedString::from(spec.title),
                steps: SharedString::from(spec.steps),
                expected: SharedString::from(spec.expected),
                status: st,
            });
        }
    }
    (rows, total, pass, bugs)
}

fn format_qa_report(ctrl: &Arc<AppController>) -> String {
    let statuses = load_qa_statuses(ctrl);
    let mut out = format!(
        "### Отчёт проверки AsrX v{} ({})\n",
        APP_VERSION,
        std::env::consts::OS
    );
    let mut bugs = Vec::new();
    let mut ok = Vec::new();
    let mut pending = Vec::new();

    for spec in QA_SCENARIOS {
        match *statuses.get(spec.id).unwrap_or(&0) {
            2 => bugs.push(spec),
            1 => ok.push(spec),
            0 => pending.push(spec),
            _ => {}
        }
    }

    out.push_str(&format!(
        "- Работает: {}/{}\n- Найдено багов: {}\n- Не проверено: {}\n",
        ok.len(),
        QA_SCENARIOS.len(),
        bugs.len(),
        pending.len()
    ));

    if !bugs.is_empty() {
        out.push_str("\n#### Найденные баги:\n");
        for b in bugs {
            out.push_str(&format!(
                "- **[{} · {}]** {}\n  - Шаги: {}\n  - Ожидалось: {}\n",
                b.module, b.id, b.title, b.steps, b.expected
            ));
        }
    }
    if !ok.is_empty() {
        out.push_str("\n#### Проверено и работает:\n");
        for o in ok {
            out.push_str(&format!("- [{}] {}\n", o.module, o.title));
        }
    }
    out
}

import { SETTINGS_TABS } from './argusCatalog';
import type { SettingsTabId } from '../types/argus';

export interface SettingsSearchItem {
  id: string;
  tabId: SettingsTabId;
  group: string;
  title: string;
  subtitle: string;
  keywords?: string;
}

export interface SettingsSearchHit extends SettingsSearchItem {
  tabLabel: string;
  tabIcon: string;
  score: number;
}

const TAB_META = new Map(SETTINGS_TABS.map((t) => [t.id, t]));

export const SETTINGS_SEARCH_INDEX: SettingsSearchItem[] = [
  // 0. Лайт-режим (lite)
  {
    id: 'lite-toggle',
    tabId: 'lite',
    group: 'Лайт-режим',
    title: 'Включить / выключить Лайт-режим',
    subtitle: 'Упрощённый вид поверх основного конструктора (5 разделов и расширенные таблицы)',
    keywords: 'lite лайт простой режим конструктор меню',
  },
  {
    id: 'lite-reset',
    tabId: 'lite',
    group: 'Лайт-режим',
    title: 'Сбросить Лайт к стандарту',
    subtitle: 'Вернуть стандартный набор разделов, панелей и расширенного вида строк',
    keywords: 'lite сброс reset стандарт пресет',
  },
  {
    id: 'lite-protect-exit',
    tabId: 'lite',
    group: 'Лайт-режим',
    title: 'Подтверждение выхода из Лайт-режима',
    subtitle: 'Защита от случайного переключения обратно в основной режим',
    keywords: 'lite подтверждение выход защита protect exit',
  },
  {
    id: 'lite-player',
    tabId: 'lite',
    group: 'Лайт-режим',
    title: 'Быстрый выбор плеера (встроенный / VLC / IINA)',
    subtitle: 'Чем открывать фильмы: встроенный плеер, Авто (VLC/IINA) или свой файл .app/.exe',
    keywords: 'lite плеер vlc iina mpv app exe внешний встроенный',
  },
  {
    id: 'lite-constructor',
    tabId: 'lite',
    group: 'Лайт-режим',
    title: 'Быстрый конструктор разделов и панелей',
    subtitle: 'Показ разделов меню, мини-плеера, правого меню и панелей вкладок',
    keywords: 'lite конструктор разделы панели слоты поиск альбомы загрузки',
  },
  // 1. Язык и вид (appearance)
  {
    id: 'app-language',
    tabId: 'appearance',
    group: 'Язык и внешний вид',
    title: 'Язык интерфейса',
    subtitle: 'Переносимая секция portable в settings.json (Русский / English)',
    keywords: 'language locale ru en перевод язык',
  },
  {
    id: 'app-theme',
    tabId: 'appearance',
    group: 'Язык и внешний вид',
    title: 'Тема оформления',
    subtitle: '6 встроенных палитр Argus (темная, светлая, графит, неон)',
    keywords: 'theme dark light color palette цвет темная светлая палитра',
  },
  {
    id: 'app-lite',
    tabId: 'appearance',
    group: 'Язык и внешний вид',
    title: 'Режим Лайт (минимум ОЗУ и эффектов)',
    subtitle: 'Отключает тяжелые фоны, свечения и анимации для слабых ПК/ТВ',
    keywords: 'lite low ram озу память слабый тормоза производительность',
  },
  {
    id: 'app-nav-pos',
    tabId: 'appearance',
    group: 'Язык и внешний вид',
    title: 'Положение навигации',
    subtitle: 'Боковое меню (Зона 1) или верхняя полоса',
    keywords: 'sidebar top nav menu меню навигация',
  },
  {
    id: 'app-font',
    tabId: 'appearance',
    group: 'Язык и внешний вид',
    title: 'Размер шрифта',
    subtitle: 'Глобальный масштаб интерфейса (10–22 px)',
    keywords: 'font size px scale шрифт масштаб текст',
  },
  {
    id: 'app-dev-toolbar',
    tabId: 'appearance',
    group: 'Язык и внешний вид',
    title: 'Панель разработчика (Argus Studio)',
    subtitle: 'Верхняя полоса конструктора, ширины окна и стресс-теста (Ctrl+Shift+D)',
    keywords: 'studio dev toolbar стресс тест конструктор',
  },
  {
    id: 'app-dec-tint',
    tabId: 'appearance',
    group: 'Декораторы таблиц Argus',
    title: 'Ambient Poster Tint',
    subtitle: 'Мягкий оттенок инспектора по палитре постера',
    keywords: 'poster tint color подсветка обложка',
  },
  {
    id: 'app-dec-pulse',
    tabId: 'appearance',
    group: 'Декораторы таблиц Argus',
    title: 'Active Row Pulse',
    subtitle: 'Плавная подсветка активных загрузок и стримов',
    keywords: 'pulse animation строка подсветка',
  },
  {
    id: 'app-dec-spark',
    tabId: 'appearance',
    group: 'Декораторы таблиц Argus',
    title: 'Cell Sparklines',
    subtitle: 'Мини-графики скорости внутри ячеек таблицы',
    keywords: 'sparklines график скорость таблица',
  },
  {
    id: 'app-hide-gear',
    tabId: 'appearance',
    group: 'Декораторы таблиц Argus',
    title: 'Скрыть кнопки «⚙» в зонах',
    subtitle: 'Режим чистого экрана без шестерёнок конструктора',
    keywords: 'gear шестеренки чистый экран',
  },
  {
    id: 'app-dec-heat',
    tabId: 'appearance',
    group: 'Декораторы таблиц Argus',
    title: 'Тепловая подсветка (Heatmaps)',
    subtitle: 'Цветовой градиент сидов, пиров и задержек в мс',
    keywords: 'heatmap seeds peers ping сиды пиры',
  },
  {
    id: 'app-dec-prog',
    tabId: 'appearance',
    group: 'Декораторы таблиц Argus',
    title: 'Линия прогресса 2 px',
    subtitle: 'Тонкая полоса загрузки внизу строки таблицы',
    keywords: 'progress underline загрузка линия',
  },
  {
    id: 'app-design-sizes',
    tabId: 'appearance',
    group: 'Размеры и подсветка интерфейса',
    title: 'Акцент, высота строк, размер постеров и ширина панелей',
    subtitle: 'Палитра акцентов, сетка, блик Mica, ширина поиска и боковых колонок',
    keywords: 'accent mica glow poster row height sidebar width размеры постер акцент',
  },

  // 2. Раскладка (layout)
  {
    id: 'layout-presets',
    tabId: 'layout',
    group: 'Пресеты и профили',
    title: 'Пресеты компоновки (layout.json)',
    subtitle: 'Профили ПК, Планшет, Android, ТВ, Лайт и управление зонами',
    keywords: 'layout desktop tablet android tv preset раскладка зоны',
  },
  {
    id: 'layout-columns-slots',
    tabId: 'layout',
    group: '3 колонки и слоты центра',
    title: 'Левое меню (Разделы, Аудиоплеер, Быстрая панель), Правое меню и слоты вкладок',
    subtitle: 'Скрытие и возврат боковых колонок, глобальных блоков слева и панелей по вкладкам',
    keywords: 'левое меню правое меню аудиоплеер быстрая панель виджеты поиск плейлисты альбомы скрыть',
  },
  {
    id: 'layout-zones',
    tabId: 'layout',
    group: 'Зоны интерфейса',
    title: 'Видимость, сетка и капсулы 7 зон Argus',
    subtitle: 'Встроенная настройка области, сетки и капсул каждой зоны без всплывающих окон',
    keywords: 'zones inspector sidebar header statusbar конструктор сетка капсулы',
  },

  // 2.5 Таблицы и панели (tables_panels)
  {
    id: 'tp-tables',
    tabId: 'tables_panels',
    group: 'Таблицы и панели',
    title: 'Настройка таблиц: компактный и расширенный вид с постером, 138 столбцов, сводка',
    subtitle: 'Управление столбцами, размерами строк и постеров, пресетами и итогами для всех вкладок включая Hum и LibreGet',
    keywords: 'table columns expanded poster compact row height hum libreget таблица столбцы постер расширенный компактный',
  },
  {
    id: 'tp-top-widgets',
    tabId: 'tables_panels',
    group: 'Таблицы и панели',
    title: 'Верхняя полоса виджетов (Слот 1)',
    subtitle: 'Выбор карточек и графиков над поиском для каждого раздела',
    keywords: 'widgets top status bar карточки графики виджеты',
  },
  {
    id: 'tp-header',
    tabId: 'tables_panels',
    group: 'Таблицы и панели',
    title: 'Поиск и командные панели шапки',
    subtitle: 'Ширина поиска, ось, строки команд и порядок виджетов шапки',
    keywords: 'header search width row preset поиск шапка команды',
  },
  {
    id: 'tp-bottom',
    tabId: 'tables_panels',
    group: 'Таблицы и панели',
    title: 'Нижний статус-бар и полоса телеметрии',
    subtitle: 'Порядок виджетов снизу, кнопка Лайт, формат дат и положение спарклайна скорости',
    keywords: 'bottom status bar telemetry date format статус-бар телеметрия дата',
  },

  // 3. Система (system)
  {
    id: 'sys-sidecars',
    tabId: 'system',
    group: 'Сайдкары (исполняемые модули)',
    title: 'Управление сайдкарами (TorrServer, rqbit, aria2c, mpv, ffmpeg, amnezia-box, lyrebird)',
    subtitle: 'Статус, проверка, установка и обновление внешних бинарников',
    keywords: 'sidecar binary ffmpeg mpv aria2 rqbit burr torrserver awg amnezia-box sing-box lyrebird macos homebrew',
  },
  {
    id: 'sys-autostart',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Автозапуск Windows (HKCU\\...\\Run)',
    subtitle: 'Запись в реестре текущего пользователя (обычный или свёрнуто в трей)',
    keywords: 'autostart startup windows registry автозапуск старт',
  },
  {
    id: 'sys-priority',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Приоритет процесса ABOVE_NORMAL',
    subtitle: 'Снижает заикания видеопотока при нагрузке на CPU',
    keywords: 'priority cpu stutter фризы приоритет',
  },
  {
    id: 'sys-wake-lan',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Обновлять LAN IP после пробуждения',
    subtitle: 'Перепривязывает адреса Lampa и MatriX после сна',
    keywords: 'lan ip sleep wake сон сеть',
  },
  {
    id: 'sys-wakelock',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Wake Lock (не усыплять ПК)',
    subtitle: 'Удерживает систему во время загрузок и стримов',
    keywords: 'sleep screen lock экран сон питание',
  },
  {
    id: 'sys-notif',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Системные уведомления ОС',
    subtitle: 'Уведомления о завершении загрузок и новых ЛС P2P',
    keywords: 'notifications toast оповещения',
  },
  {
    id: 'sys-tray',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Сворачивать в трей при закрытии',
    subtitle: 'Оставляет раздачи и службы активными',
    keywords: 'tray close minimize трей закрытие фон',
  },
  {
    id: 'sys-player-mode',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Режим видеоплеера',
    subtitle: 'Встроенный libmpv, внешний .exe или системный плеер',
    keywords: 'player mpv vlc external video видеоплеер',
  },
  {
    id: 'sys-browser-mode',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Открытие ссылок и трейлеров',
    subtitle: 'Встроенный браузер (WebView) или внешний браузер (Chrome / ОС)',
    keywords: 'browser webview chrome trailer link браузер трейлер ссылки',
  },
  {
    id: 'sys-eco',
    tabId: 'system',
    group: 'Система и ОС',
    title: 'Режим Эко',
    subtitle: 'Снижение фоновой активности CPU и сети',
    keywords: 'eco battery energy cpu озу экономия',
  },

  // 4. Анимации (animations)
  {
    id: 'anim-icon-studio',
    tabId: 'animations',
    group: 'Студия иконки AsrX',
    title: 'Анимации кубиков, Заставка запуска (Splash) и иконка в трее',
    subtitle: 'Тумблер Вкл/Выкл заставки при старте, плотность сетки, стиль иконки',
    keywords: 'icon splash dock taskbar seam cubes иконка заставка кубики отключить заставку выключить splash',
  },
  {
    id: 'anim-presets',
    tabId: 'animations',
    group: 'Пресеты иконки и анимации интерфейса',
    title: '5 пресетов иконки AsrX',
    subtitle: 'Классика Argus, Без подложки, Россыпь, Тетрис-старт, Статика',
    keywords: 'presets tetris swarm scatter статика тетрис',
  },
  {
    id: 'anim-motion',
    tabId: 'animations',
    group: 'Пресеты иконки и анимации интерфейса',
    title: 'Уровень движения',
    subtitle: 'Плавность переходов и эффектов (Выключено / Сдержанный / Fluent)',
    keywords: 'motion reduced transitions анимация плавность',
  },
  {
    id: 'anim-replay',
    tabId: 'animations',
    group: 'Пресеты иконки и анимации интерфейса',
    title: 'Повторить заставку запуска',
    subtitle: 'Проверка Splash-экрана и сборки кубиков',
    keywords: 'splash replay заставка',
  },
  {
    id: 'anim-sb',
    tabId: 'animations',
    group: 'Видимость элементов статус-бара',
    title: 'Видимость элементов статус-бара',
    subtitle: 'Индикатор действий, телеметрия CPU/RAM/Ping, режимы ПК/ТВ, кнопка Лайт',
    keywords: 'statusbar telemetry cpu ram ping статус бар виджеты',
  },

  // 5. Движок MatriX (matrix)
  {
    id: 'mtx-sync',
    tabId: 'matrix',
    group: 'Подключение и управление TorrServer',
    title: 'Синхронизация и обновления MatriX',
    subtitle: 'Чтение актуальной конфигурации с сервера и проверка релизов YouROK/TorrServer',
    keywords: 'matrix torrserver yourok update sync сервер',
  },
  {
    id: 'mtx-bin',
    tabId: 'matrix',
    group: 'Подключение и управление TorrServer',
    title: 'Версия бинарника MatriX',
    subtitle: 'Управление локальным TorrServer (Windows / macOS / Linux)',
    keywords: 'torrserver exe binary darwin macos версия',
  },
  {
    id: 'mtx-urls',
    tabId: 'matrix',
    group: 'Подключение и управление TorrServer',
    title: 'Быстрое копирование адресов',
    subtitle: 'Local, LAN и URL для приложения Lampa на Smart TV',
    keywords: 'lan url lampa ip 8090 копировать адрес',
  },
  {
    id: 'mtx-mode',
    tabId: 'matrix',
    group: 'Подключение и управление TorrServer',
    title: 'Режим работы движка',
    subtitle: 'Локальный процесс рядом с программой или удалённый сервер',
    keywords: 'local remote server удаленный локальный',
  },
  {
    id: 'mtx-port',
    tabId: 'matrix',
    group: 'Подключение и управление TorrServer',
    title: 'Локальный порт MatriX',
    subtitle: 'Порт HTTP/стриминга TorrServer (по умолчанию 8090)',
    keywords: 'port 8090 порт',
  },
  {
    id: 'mtx-remote-url',
    tabId: 'matrix',
    group: 'Подключение и управление TorrServer',
    title: 'URL удалённого сервера',
    subtitle: 'Адрес внешнего TorrServer (например http://192.168.1.50:8090)',
    keywords: 'remote url nas router сервер',
  },
  {
    id: 'mtx-auth',
    tabId: 'matrix',
    group: 'Подключение и управление TorrServer',
    title: 'Basic Auth логин',
    subtitle: 'Авторизация на сервере MatriX (логин / пароль / accs.db)',
    keywords: 'login password auth accs логин пароль',
  },
  {
    id: 'mtx-ram-cache',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Кеш RAM (МБ)',
    subtitle: 'Объём кольцевого буфера потока',
    keywords: 'cache buffer ram memory кеш буфер память озу',
  },
  {
    id: 'mtx-preload',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Предзагрузка (Preload)',
    subtitle: 'Доля буфера перед стартом видео',
    keywords: 'preload буфер старт',
  },
  {
    id: 'mtx-readahead',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Опережение (Read-ahead)',
    subtitle: 'Сколько буфера держать впереди позиции',
    keywords: 'readahead опережение буфер',
  },
  {
    id: 'mtx-peers',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Лимит соединений (пиров)',
    subtitle: 'Максимальное число активных подключений торрент-движка',
    keywords: 'peers connections limit пиры соединения',
  },
  {
    id: 'mtx-disk-cache',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Кешировать на диск вместо RAM',
    subtitle: 'Полезно на ПК с малым объёмом ОЗУ',
    keywords: 'disk cache ssd озу диск',
  },
  {
    id: 'mtx-dlna',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Встроенный DLNA сервер MatriX',
    subtitle: 'Встроенный DLNA внутри бинарника TorrServer (дополняет DLNA-мост AsrX)',
    keywords: 'dlna upnp matrix tv телевизор samsung philips',
  },
  {
    id: 'mtx-gogc',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Экономия ОЗУ Go (GOGC=50 + GOMEMLIMIT)',
    subtitle: 'Ограничивает кучу Go и ускоряет возврат памяти ОС локальным MatriX',
    keywords: 'gogc gomemlimit ram озу память экономия',
  },
  {
    id: 'mtx-rutor-db',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Встроенная база RuTor внутри MatriX',
    subtitle: 'Внимание: занимает ~450–650 МБ ОЗУ при включении',
    keywords: 'rutor ram озу память рутор',
  },
  {
    id: 'mtx-ipv6',
    tabId: 'matrix',
    group: 'Буфер и движок MatriX',
    title: 'Поддержка IPv6',
    subtitle: 'Включать только при полноценном IPv6 у провайдера',
    keywords: 'ipv6 network сеть',
  },
  {
    id: 'mtx-mpv',
    tabId: 'matrix',
    group: 'Плеер и воспроизведение',
    title: 'Использовать встроенный плеер MPV',
    subtitle: 'Рекомендуется: память позиции и переключение аудио/субтитров',
    keywords: 'mpv libmpv встроенный плеер видео',
  },
  {
    id: 'mtx-render',
    tabId: 'matrix',
    group: 'Плеер и воспроизведение',
    title: 'Режим рендера видео',
    subtitle: 'Авто, GPU (vo=gpu) или программный SW (RGBA)',
    keywords: 'gpu render hardware ускорение видео',
  },
  {
    id: 'mtx-resume',
    tabId: 'matrix',
    group: 'Плеер и воспроизведение',
    title: 'Запоминать позицию воспроизведения',
    subtitle: 'Автоматическое продолжение с места остановки',
    keywords: 'resume timecode позиция время',
  },
  {
    id: 'mtx-args',
    tabId: 'matrix',
    group: 'Плеер и воспроизведение',
    title: 'Доп. аргументы командной строки плеера',
    subtitle: 'Передаются при запуске mpv / VLC / внешнего плеера',
    keywords: 'cli args mpv vlc аргументы',
  },

  // 6. Поиск и трекер (search_cfg)
  {
    id: 'src-rutor',
    tabId: 'search_cfg',
    group: 'Источники поиска',
    title: 'RuTor',
    subtitle: 'Включить поиск по зеркалам RuTor',
    keywords: 'rutor рутор торренты поиск',
  },
  {
    id: 'src-rutracker',
    tabId: 'search_cfg',
    group: 'Источники поиска',
    title: 'RuTracker (cp1251)',
    subtitle: 'Прямой парсинг раздач (с учётом Cookie и прокси)',
    keywords: 'rutracker рутрекер auth cookie cloudflare авторизация',
  },
  {
    id: 'src-jacred',
    tabId: 'search_cfg',
    group: 'Источники поиска',
    title: 'JacRed (агрегатор)',
    subtitle: 'Одновременный опрос публичных зеркал (auto)',
    keywords: 'jacred jackett aggregator торрент поиск',
  },
  {
    id: 'src-inspector',
    tabId: 'search_cfg',
    group: 'Источники поиска',
    title: 'Панель инспектора справа в «Поиске»',
    subtitle: 'Предпросмотр описания, рейтинга и файлов',
    keywords: 'inspector обзор справа поиск',
  },
  {
    id: 'src-jacred-preset',
    tabId: 'search_cfg',
    group: 'Настройки JacRed / Jackett',
    title: 'Выбор пресета зеркала',
    subtitle: 'В режиме «auto» опрашиваются все 12 публичных зеркал',
    keywords: 'jacred mirrors зеркала',
  },
  {
    id: 'src-jacred-url',
    tabId: 'search_cfg',
    group: 'Настройки JacRed / Jackett',
    title: 'Свой URL JacRed / Jackett',
    subtitle: 'Несколько адресов можно указать через запятую',
    keywords: 'custom url jackett torznab',
  },
  {
    id: 'src-jacred-key',
    tabId: 'search_cfg',
    group: 'Настройки JacRed / Jackett',
    title: 'API-ключ (для своего Jackett / JacRed)',
    subtitle: 'Хранится локально в search_keys.local.json',
    keywords: 'api key ключ jackett',
  },
  {
    id: 'src-rutor-mirrors',
    tabId: 'search_cfg',
    group: 'Зеркала и авторизация трекеров',
    title: 'Зеркала RuTor',
    subtitle: 'Опрашиваются по порядку (через запятую)',
    keywords: 'rutor mirrors domain домены зеркала',
  },
  {
    id: 'src-rutracker-mirrors',
    tabId: 'search_cfg',
    group: 'Зеркала и авторизация трекеров',
    title: 'Зеркала RuTracker',
    subtitle: 'Адреса .onion автоматически идут через Tor',
    keywords: 'rutracker mirrors onion tor зеркала',
  },
  {
    id: 'src-rutracker-proxy',
    tabId: 'search_cfg',
    group: 'Зеркала и авторизация трекеров',
    title: 'Прокси для RuTracker',
    subtitle: 'socks5:// или http:// (необязательно при AmneziaWG)',
    keywords: 'proxy socks5 http rutracker',
  },
  {
    id: 'src-rutracker-cookie',
    tabId: 'search_cfg',
    group: 'Зеркала и авторизация трекеров',
    title: 'Cookie авторизации RuTracker',
    subtitle: 'bb_session=... и кнопка входа через встроенное окно авторизации',
    keywords: 'cookie bb_session login вход рутрекер',
  },
  {
    id: 'src-series-tracker',
    tabId: 'search_cfg',
    group: 'Зеркала и авторизация трекеров',
    title: 'Трекер новых серий сериалов',
    subtitle: 'Фоновая проверка выхода новых эпизодов по сохранённым раздачам',
    keywords: 'series episodes tracker сериалы новые серии',
  },

  // 7. Метаданные (metadata)
  {
    id: 'meta-auto',
    tabId: 'metadata',
    group: 'Постеры, описания и оценки',
    title: 'Автоматически подгружать постеры, описания и оценки в фоне',
    subtitle: 'Заполнение карточек без блокировки интерфейса',
    keywords: 'posters metadata rating kinopoisk imdb постеры рейтинги оценки',
  },
  {
    id: 'meta-push-matrix',
    tabId: 'metadata',
    group: 'Постеры, описания и оценки',
    title: 'Отправлять найденные постеры в MatriX',
    subtitle: 'Чтобы Lampa и Smart TV видели их по LAN и DLNA',
    keywords: 'matrix poster lampa tv dlna обложки',
  },
  {
    id: 'meta-ru-prio',
    tabId: 'metadata',
    group: 'Постеры, описания и оценки',
    title: 'Русский приоритет для кириллических названий',
    subtitle: 'Защита от чужих зарубежных постеров IMDb',
    keywords: 'russian kinopoisk кириллица постер',
  },
  {
    id: 'meta-no-frames',
    tabId: 'metadata',
    group: 'Постеры, описания и оценки',
    title: 'Не загружать кадры из фильмов автоматически',
    subtitle: 'Экономит RAM и диск; кадры можно загрузить вручную',
    keywords: 'frames screenshots backdrop экономия',
  },
  {
    id: 'meta-compact-jpeg',
    tabId: 'metadata',
    group: 'Постеры, описания и оценки',
    title: 'Экономные постеры (180×260 JPEG ~15 КБ)',
    subtitle: 'Сразу сжимать и удалять тяжёлые оригиналы',
    keywords: 'jpeg compress cache сжатие постеры диск',
  },
  {
    id: 'meta-ui-ratings',
    tabId: 'metadata',
    group: 'Отображение в интерфейсе',
    title: 'Показывать оценки КП и IMDb в правой панели «Обзор»',
    subtitle: 'Отображение бейджей рейтинга и кнопки «Трейлер» в списке и инспекторе',
    keywords: 'кп кинопоиск imdb rating оценки рейтинг трейлер',
  },
  {
    id: 'meta-kp-key',
    tabId: 'metadata',
    group: 'Ключи API и кэш',
    title: 'Кинопоиск API (X-API-KEY)',
    subtitle: 'kinopoiskapiunofficial.tech (опционально, есть бесключевой каскад)',
    keywords: 'kinopoisk api key ключ кинопоиск',
  },
  {
    id: 'meta-tmdb-key',
    tabId: 'metadata',
    group: 'Ключи API и кэш',
    title: 'TMDB API (v3 Key или v4 Bearer)',
    subtitle: 'Опциональный ключ для HD-постеров и RU синопсиса',
    keywords: 'tmdb api key ключ постеры',
  },
  {
    id: 'meta-test-cache',
    tabId: 'metadata',
    group: 'Тест и кэш',
    title: 'Живой тест бесключевого поиска (iTunes RU / TVMaze) и кэш постеров',
    subtitle: 'Проверка ответа каскада и очистка UserData/cache/posters',
    keywords: 'test itunes tvmaze cache clean тест кэш очистка',
  },

  // 8. Загрузки и Lampa (downloads)
  {
    id: 'dl-engine',
    tabId: 'downloads',
    group: 'Движок загрузок и расписание',
    title: 'Основной движок загрузок',
    subtitle: 'Hybrid сочетает rqbit для торрентов и aria2c для HTTP',
    keywords: 'download rqbit aria2 hybrid matrix скачивание',
  },
  {
    id: 'dl-limits',
    tabId: 'downloads',
    group: 'Движок загрузок и расписание',
    title: 'Лимит скорости загрузки (МБ/с) и параллельных загрузок',
    subtitle: 'Подпапки категорий, автопауза при стриме, тихое дневное расписание',
    keywords: 'speed limit queue quiet schedule пауза расписание скорость',
  },
  {
    id: 'dl-seed',
    tabId: 'downloads',
    group: 'Раздача, DHT и порты',
    title: 'Помогать с раздачей скачанных файлов',
    subtitle: 'Политика остановки раздачи, лимит отдачи, DHT/PEX/UPnP и порты rqbit/aria2',
    keywords: 'seed upload dht pex upnp ports отдача сидирование порты',
  },
  {
    id: 'dl-lan-bridge',
    tabId: 'downloads',
    group: 'Lampa ТВ, Smart LAN Bridge и DLNA',
    title: 'Включить Smart LAN Bridge',
    subtitle: 'Отдаёт /offline.m3u, /all.m3u, поток и DLNA по локальной сети (порт 8091)',
    keywords: 'lan bridge 8091 lampa tv m3u smart tv локальная сеть мост',
  },
  {
    id: 'dl-lampa-playlist',
    tabId: 'downloads',
    group: 'Lampa ТВ, Smart LAN Bridge и DLNA',
    title: 'Плейлист для Lampa ТВ',
    subtitle: 'Какие раздачи отдаются в /all.m3u и Lampa, офлайн файлы с диска',
    keywords: 'lampa playlist m3u msx offline лампа плейлист',
  },
  {
    id: 'dl-upnp-server',
    tabId: 'downloads',
    group: 'Lampa ТВ, Smart LAN Bridge и DLNA',
    title: 'UPnP / DLNA MediaServer',
    subtitle: 'Для старых телевизоров Samsung Orsay / Tizen / Philips (SSDP :1900)',
    keywords: 'dlna upnp mediaserver samsung philips orsay tizen saphi nettv 1900 ssdp телевизор macos windows',
  },
  {
    id: 'dl-legacy-remux',
    tabId: 'downloads',
    group: 'Lampa ТВ, Smart LAN Bridge и DLNA',
    title: 'Совместимость старых ТВ (Samsung / Philips)',
    subtitle: 'Перепаковка MPEG-TS + AAC (через ffmpeg), если ТВ не читает MKV или AC3/DTS',
    keywords: 'samsung philips legacy remux ffmpeg mpeg ts aac ac3 dts mkv старый тв звук видео',
  },
  {
    id: 'dl-tv-picker',
    tabId: 'downloads',
    group: 'Lampa ТВ, Smart LAN Bridge и DLNA',
    title: 'Телевизор для «На ТВ» (DLNA / UPnP)',
    subtitle: 'Обнаружение Samsung / Philips / Android TV в локальной сети (Windows и macOS)',
    keywords: 'cast tv dlna samsung philips lg android discover поиск телевизор на тв',
  },
  {
    id: 'dl-tv-links',
    tabId: 'downloads',
    group: 'Lampa ТВ, Smart LAN Bridge и DLNA',
    title: 'Ссылки для Lampa, M3U и MSX (и DLNA XML)',
    subtitle: 'Скопировать готовые локальные адреса моста :8091',
    keywords: 'links m3u msx dlna xml all.m3u offline.m3u ссылки',
  },
  {
    id: 'dl-libreget',
    tabId: 'downloads',
    group: 'LibreGet (YouTube / 1800+ сайтов / Галереи)',
    title: 'Универсальный загрузчик LibreGet и сайдкар gallery-dl',
    subtitle: 'Скачивание видео/аудио/галерей, мост браузера :18765, расширение, Cookies, Lampa/DLNA экспорт',
    keywords: 'libreget yt-dlp gallery-dl youtube vk rutube twitch cookies extension bridge браузер расширение галереи',
  },

  // 9. VPN / Tor (vpn)
  {
    id: 'vpn-mode',
    tabId: 'vpn',
    group: 'amnezia-box — единое VPN-ядро',
    title: 'Режим работы amnezia-box (AWG / VLESS / Reality / Hy2 / Trojan)',
    subtitle: 'По умолчанию потоки MatriX и торренты идут напрямую (Авто / Всегда / Выкл)',
    keywords: 'vpn amnezia-box amneziawg sing-box awg tunnel bypass обход блокировок',
  },
  {
    id: 'vpn-engine',
    tabId: 'vpn',
    group: 'amnezia-box — единое VPN-ядро',
    title: 'Входной порт Mixed (10808), DoH DNS и диагностика IP',
    subtitle: 'SOCKS5h + HTTP CONNECT на одном порту, проверка внешнего IP и просмотр лога VPN',
    keywords: 'amnezia-box socks5 http mixed proxy 10808 10809 doh dns прокси лог',
  },
  {
    id: 'vpn-routing',
    tabId: 'vpn',
    group: 'Маршрутизация и режим трафика',
    title: 'Режим маршрутизации (Прокси / Системный прокси / TUN) и Split-Tunneling',
    subtitle: 'Работа без прав администратора, обход РФ (.ru/.рф/.su) и LAN/Smart TV, списки доменов',
    keywords: 'routing split tunnel tun strict_route system proxy bypass lan smart tv ru маршрутизация без прав',
  },
  {
    id: 'vpn-profiles',
    tabId: 'vpn',
    group: 'Универсальные профили VPN',
    title: 'Импорт .conf, vpn://, vless://, hy2://, trojan://, ss://, vmess://, JSON и Вкл/Выкл профилей',
    subtitle: 'Приоритет профилей (#1 -> #2), отключение без удаления и автоперебор при отказе',
    keywords: 'conf vless reality vmess trojan shadowsocks ss hy2 hysteria2 warp wireguard json profile failover приоритет вкл выкл автоперебор',
  },
  {
    id: 'vpn-tor',
    tabId: 'vpn',
    group: 'Tor и обфускация (lyrebird)',
    title: 'Включить резервный Tor-клиент и мосты (obfs4 / snowflake)',
    subtitle: 'Используется как 2-й уровень в режиме «Авто», для .onion зеркал и с автозасыпанием',
    keywords: 'tor onion obfs4 snowflake webtunnel lyrebird bridges тор мосты',
  },

  // 10. WebDAV (webdav)
  {
    id: 'wd-playlists',
    tabId: 'webdav',
    group: 'Плейлисты и Smart TV синхронизация',
    title: 'Плейлист по умолчанию и публикация синхронизации Smart TV',
    subtitle: 'Прогресс просмотра, закладки и публикация плейлистов в Lampa',
    keywords: 'playlist lampa smart tv progress sync плейлист',
  },
  {
    id: 'wd-secrets',
    tabId: 'webdav',
    group: 'Защита секретов',
    title: 'Способ шифрования секретов (secrets.enc)',
    subtitle: 'Защита паролей WebDAV, токенов трекеров и API-ключей',
    keywords: 'secrets encrypt password шифрование',
  },
  {
    id: 'wd-cloud',
    tabId: 'webdav',
    group: 'Облачная синхронизация WebDAV',
    title: 'Включить облачную синхронизацию (Яндекс.Диск / Mail / Nextcloud / Свой WebDAV)',
    subtitle: 'URL сервера, логин, пароль приложения и обмен базой раздач между устройствами',
    keywords: 'webdav yandex nextcloud cloud sync облако синхронизация',
  },

  // 11. Хранилище (storage)
  {
    id: 'st-userdata',
    tabId: 'storage',
    group: 'Портативное хранилище UserData',
    title: 'Портативная папка данных (UserData) и оптимизация кэша',
    subtitle: 'Размеры SQLite WAL, кэша постеров, кадров, логов и быстрая очистка',
    keywords: 'userdata folder disk size cache sqlite logs папка диск очистка',
  },
  {
    id: 'st-export',
    tabId: 'storage',
    group: 'Профили и снимки конфигурации',
    title: 'Экспорт и импорт профиля (.zip / JSON Bundle)',
    subtitle: 'Снимки настроек, таблиц и раскладки (design.json, layout.json, settings.json)',
    keywords: 'export import zip snapshot backup профиль снимок',
  },
  {
    id: 'st-backup',
    tabId: 'storage',
    group: 'Автобэкап базы данных',
    title: 'Расписание автобэкапа и secrets.enc',
    subtitle: 'Резервное копирование app_data.db, истории и избранного',
    keywords: 'backup schedule restore бэкап резервная копия',
  },

  // 12. Музыка (music)
  {
    id: 'mus-player',
    tabId: 'music',
    group: 'Воспроизведение и Hum',
    title: 'Нижний плеер, качество аудио и рекомендации «Моя волна»',
    subtitle: 'Автопауза, ReplayGain, Crossfade, офлайн-сохранение лайков, yt-dlp и Hum (YouTube Music)',
    keywords: 'music wave hum youtube lyrics lrclib mpv webaudio ytdlp музыка волна хам тексты',
  },
  {
    id: 'mus-providers',
    tabId: 'music',
    group: 'Источники поиска музыки',
    title: 'Приоритет музыкальных провайдеров и свой URL',
    subtitle: 'iTunes RU, Deezer, Hitmotop, Sefon, Musify, Drivemusic, Zvuk и др.',
    keywords: 'music providers itunes deezer hitmotop sefon musify custom музыка источники',
  },

  // 13. Сообщество P2P (p2p)
  {
    id: 'p2p-enable',
    tabId: 'p2p',
    group: 'Сеть Iroh P2P',
    title: 'Включить P2P-сообщество',
    subtitle: 'Комнаты чата, каталоги раздач, только через relay, имя и GitHub bootstrap',
    keywords: 'p2p community iroh chat relay чаты сообщество',
  },
  {
    id: 'p2p-storage',
    tabId: 'p2p',
    group: 'Хранение и уведомления P2P',
    title: 'Срок хранения групп, лимит вложений, индикатор набора и голосовые',
    subtitle: 'TTL 7–3650 дней, сохранение magnet:? и очистка chat.db',
    keywords: 'ttl cache voice magnet chat p2p голосовые',
  },
  {
    id: 'p2p-keys',
    tabId: 'p2p',
    group: 'Криптография и восстановление ключей',
    title: 'Мастер-пароль шифрования и 24 слова (BIP39)',
    subtitle: 'Резервная копия и восстановление личности P2P по мнемонической фразе',
    keywords: 'bip39 mnemonic master password 24 слова ключи восстановление',
  },

  // 14. Уведомления (notifications)
  {
    id: 'notif-center',
    tabId: 'notifications',
    group: 'Центр уведомлений и всплывающие карточки',
    title: 'Журнал важных уведомлений (VPN, Скриншоты F9, Загрузки, Система)',
    subtitle: 'События автоперебора VPN, отключения Win Прокси, прямого выхода и снимков сессии',
    keywords: 'notifications toast alerts vpn failover winproxy f9 screenshot уведомления журнал оповещения',
  },
  {
    id: 'notif-prefs',
    tabId: 'notifications',
    group: 'Настройки уведомлений',
    title: 'Всплывающие уведомления в правом нижнем углу и длительность показа',
    subtitle: 'Вертикальный стек без перекрытия, фильтр важных событий и лимит карточек',
    keywords: 'popup stack duration right bottom corner всплывающие стек длительность',
  },

  // 15. Диагностика (diagnostics)
  {
    id: 'diag-profiler',
    tabId: 'diagnostics',
    group: 'Диагностика и Live-профайлер',
    title: 'Live-профайлер дерева процессов (CPU / RAM Private / MatriX / rqbit)',
    subtitle: 'Суммарная память всех процессов и сайдкаров, спарклайны, пики и снимок для ИИ',
    keywords: 'diagnostics cpu ram profiler private memory webview2 процессы память диагностика',
  },
  {
    id: 'diag-logs',
    tabId: 'diagnostics',
    group: 'Журнал и автопроверка',
    title: 'crash.log, torrserver-ui.log и «Починить в 1 клик»',
    subtitle: 'Просмотр логов, автопроверка всех служб, экспорт Markdown / JSON',
    keywords: 'log crash fix проверка лог починить экспорт',
  },

  // 15. О программе (about)
  {
    id: 'about-update',
    tabId: 'about',
    group: 'О программе AsrX',
    title: 'Автообновление AsrX (GitHub Releases)',
    subtitle: 'Проверка новых сборок из репозитория, канал stable/beta и установка одной кнопкой',
    keywords: 'update release github autoupdate обновление версия',
  },
  {
    id: 'about-guide',
    tabId: 'about',
    group: 'О программе AsrX',
    title: 'Инструкция, Чек-лист (QA), Open Source и История изменений',
    subtitle: 'Руководство пользователя, сценарии проверки и журнал версий CHANGELOG',
    keywords: 'about guide qa changelog open source лицензия инструкция чек-лист история',
  },
];

function normalizeSearch(s: string): string {
  return s.toLowerCase().replace(/ё/g, 'е').trim();
}

export function searchSettingsIndex(rawQuery: string): {
  hits: SettingsSearchHit[];
  countsByTab: Partial<Record<SettingsTabId, number>>;
} {
  const q = normalizeSearch(rawQuery);
  if (!q) return { hits: [], countsByTab: {} };
  const terms = q.split(/\s+/).filter(Boolean);

  const hits: SettingsSearchHit[] = [];
  const countsByTab: Partial<Record<SettingsTabId, number>> = {};

  for (const item of SETTINGS_SEARCH_INDEX) {
    const tab = TAB_META.get(item.tabId);
    const tabLabel = tab?.label ?? item.tabId;
    const tabIcon = tab?.icon ?? 'gear';

    const nTitle = normalizeSearch(item.title);
    const nSub = normalizeSearch(item.subtitle);
    const nGroup = normalizeSearch(item.group);
    const nTab = normalizeSearch(tabLabel);
    const nKeys = normalizeSearch(item.keywords ?? '');
    const haystack = `${nTitle} ${nSub} ${nGroup} ${nTab} ${nKeys}`;

    if (!terms.every((t) => haystack.includes(t))) continue;

    let score = 0;
    if (nTitle === q) score += 100;
    else if (nTitle.includes(q)) score += 60;
    if (nKeys.includes(q)) score += 35;
    if (nSub.includes(q)) score += 25;
    if (nGroup.includes(q)) score += 20;
    if (nTab.includes(q)) score += 15;
    for (const t of terms) {
      if (nTitle.includes(t)) score += 12;
      if (nKeys.includes(t)) score += 8;
    }

    countsByTab[item.tabId] = (countsByTab[item.tabId] ?? 0) + 1;
    hits.push({
      ...item,
      tabLabel,
      tabIcon,
      score,
    });
  }

  hits.sort((a, b) => b.score - a.score || a.title.localeCompare(b.title, 'ru'));
  return { hits, countsByTab };
}

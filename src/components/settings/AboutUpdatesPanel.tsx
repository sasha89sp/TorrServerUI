import React, { useEffect, useMemo, useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import type { DesignConfig } from '../../types/argus';
import type {
  AboutBundlePayload,
  AppUpdateCheckResult,
  UpdateProgressEvent,
} from '../../types/stage3';
import { AsrxIconCanvas } from '../AsrxIconCanvas';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface AboutUpdatesPanelProps {
  design: DesignConfig;
  onToast: (msg: string) => void;
}

type AboutSubTab = 'overview' | 'guide' | 'qa' | 'oss';
type QaStatus = 'idle' | 'pass' | 'bug' | 'skip';

interface QaScenario {
  id: string;
  module: string;
  title: string;
  steps: string;
  expected: string;
}

interface GuideTopic {
  id: number;
  label: string;
  steps: { title: string; body: string }[];
}

const DEFAULT_REPO = 'sasha89sp/TorrServerUI';
const QA_STORAGE_KEY = 'asrx.tauri_qa_statuses.v2';
const UPDATE_CFG_KEY = 'asrx.update_prefs.v1';

const GUIDE_TOPICS: GuideTopic[] = [
  {
    id: 0,
    label: '1. Первый старт',
    steps: [
      {
        title: 'Чистая портативность и UserData/',
        body: 'Все базы (app_data.db), настройки, кэш поиска и плейлисты лежат в папке UserData рядом с программой. На чистом запуске никаких тестовых или чужих раздач не добавляется.',
      },
      {
        title: 'Плавный запуск с иконкой Тетрис',
        body: 'При запуске появляется только логотип AsrX, собирающийся по мере реальной загрузки модулей и движков, а затем открывается основное окно. Верхнюю полосу разработчика можно скрывать/показывать через Настройки → Внешний вид или Ctrl+Shift+D.',
      },
      {
        title: 'Диагностика, скриншоты F9 и Центр уведомлений',
        body: 'В разделе Настройки → Диагностика видны реальные CPU, RAM UI/MatriX/rqbit, дерево процессов, автопроверка компонентов и Монитор. По клавише F9 снимается полный кадр окна (без чёрного экрана) и привязывается ко времени в Мониторе, а две кнопки в панели копируют лог и склеенный скриншот сессии. Важные события (включая VPN) сохраняются в Настройки → Уведомления.',
      },
      {
        title: 'Автообновление внутри программы (Windows / macOS / Android)',
        body: 'Во вкладке «О программе» можно проверить новые сборки (RC или Стабильные) и нажать «Обновить до ...» — на ПК программа сама скачает архив/DMG, проверит SHA-256, сделает бэкап и перезапустится, а на Android скачает .apk и откроет системный установщик.',
      },
      {
        title: 'Полный паритет Android (arm64)',
        body: 'Android-версия включает встроенный видеоплеер Media3 ExoPlayer (свайпы яркости/громкости, выбор дорожек/субтитров, резюм позиции), системный VPN TUN поверх amnezia-box, встроенный браузер WebView с прокси AWG/Tor и кнопкой «⬇ В LibreGet», встроенные yt-dlp + gallery-dl + ffmpeg, фоновый сервис и 9 сайдкаров (MatriX, rqbit, Tor, lyrebird, amnezia-box, ffmpeg, asrx-p2p, hev-socks5-tunnel).',
      },
    ],
  },
  {
    id: 1,
    label: '2. Фильмы и Плеер',
    steps: [
      {
        title: 'Единый «Поиск» с 3 пресетами + Top24 Рутора',
        body: 'Вкладка «Поиск» объединяет Top24 Рутора и 3 переключаемых пресета: «Кино и Сериалы» (RuTor + JacRed + RuTracker, рейтинги КП/IMDb и постеры), «Все торренты · Без ограничений» (игры, программы, образы) и «Музыка и Аудио» (одновременно онлайн-парсеры для мгновенного проигрывания и трекеры FLAC/MP3). Поиск, введённый в «Фильмах (Lampa TV Matrix)», «Торрентах (RQBit Matrix)» или «Музыке (Торренты...)», автоматически открывает «Поиск» с нужным пресетом.',
      },
      {
        title: 'Онлайн-просмотр (MatriX) и Офлайн-загрузки (rqbit)',
        body: 'Кнопка «Смотреть» запускает поток через встроенный MatriX (:8090) в libmpv без ожидания скачивания. «Скачать (Офлайн)» передаёт раздачу во встроенный rqbit с паузой, проверкой SHA-256 и очередью.',
      },
      {
        title: 'Личные плейлисты «★ Избранное», перемещение (1 или пачкой), История и Корзина',
        body: 'В каждой медиа-вкладке («Фильмы», «Офлайн загрузки», «Муз. плейлисты», «Hum», «LibreGet») закреплён приоритетный плейлист «★ Избранное» (первый в списке) и доступны свои пользовательские плейлисты + настройка стартового плейлиста. Кнопка ★/♡ добавляет запись строго в «★ Избранное» текущей вкладки. Для одиночных строк работает «⇄» в меню плейлистов и инспекторе, а для массового переноса отметьте галочкой нужные строки (или «Выбрать все» в шапке) и нажмите «Перенести…» / «В плейлист…» / «Убрать» (вкл. копирование и создание нового плейлиста). Общие «История» и «Корзина» в боковом меню объединяют архив и восстановление всех вкладок.',
      },
      {
        title: 'Smart TV, перемотка DLNA и запоминание позиции по сериям',
        body: 'Правый инспектор и «Загрузки и Lampa» выдают LAN-ссылку, плагин Lampa и пульт DLNA для ТВ. Перемотка работает с учётом состояния ТВ (`TRANSITION`/`701`) без ложного отката в remux, а позиция автоматически сохраняется и восстанавливается отдельно для каждой серии (включая перемотку назад с физического пульта ТВ) при включённом запоминании позиции.',
      },
    ],
  },
  {
    id: 2,
    label: '3. Музыка',
    steps: [
      {
        title: '«Моя волна», Чарты и Аудиодека',
        body: 'Встроенная музыкальная дека сверху позволяет переключать треки, управлять громкостью, перемешиванием, повтором, ReplayGain и таймером сна.',
      },
      {
        title: 'Офлайн-кэш и раздача треков',
        body: 'Сохраняйте треки в «Мои треки» для прослушивания без сети и запускайте локальную папку с музыкой из настроек.',
      },
    ],
  },
  {
    id: 3,
    label: '4. P2P и Каталог',
    steps: [
      {
        title: 'Сообщество (iroh P2P), комнаты и защита IP',
        body: 'По умолчанию P2P-узел спит (Eco-режим). При включении доступны комнаты «Русскоязычное сообщество», кино/музыка, E2EE 1-на-1 переписка и режим Relay-only.',
      },
      {
        title: 'Резервная копия ключей (BIP39)',
        body: 'Ключи шифруются и сохраняются с возможностью экспорта 24-словной фразы восстановления.',
      },
    ],
  },
  {
    id: 4,
    label: '5. Сеть / Tor / amnezia-box',
    steps: [
      {
        title: 'Движок amnezia-box: AWG, VLESS/Reality, VMess, Trojan, Hy2, SS',
        body: 'Единый встроенный бинарник amnezia-box (на всех платформах) поддерживает импорт нескольких профилей (.conf, vpn://, vless://, vmess://, trojan://, ss://, hy2:// и JSON). Профили можно включать/отключать без удаления и менять приоритет (#1 → #2). Для VLESS поддерживаются Reality, ALPN, flow с -udp443, xudp и DoH-резолв хоста.',
      },
      {
        title: 'Автоперебор, откат на прямой интернет и Win Прокси',
        body: 'При включённом «Автопереборе» отказ активного профиля переключает туннель на следующий включённый (#1 → #2 → ...). Если отказали все (или выбран один профиль) — amnezia-box переходит на прямой выход без VPN, отключает системный Win Прокси и отправляет карточку в «Уведомления». Последний рабочий профиль запоминается между запусками.',
      },
    ],
  },
  {
    id: 5,
    label: '6. Бэкапы и Откат',
    steps: [
      {
        title: 'Снимки профиля и .zip архивы',
        body: 'В «Настройки → Хранилище и Бэкапы» и перед каждым автообновлением программа сохраняет архив настроек и базы данных в UserData/Backups/.',
      },
    ],
  },
  {
    id: 6,
    label: '7. LibreGet',
    steps: [
      {
        title: 'Внутренний поиск, видео, музыка и галереи с 1800+ сайтов',
        body: 'Во вкладке «LibreGet» (отделённой между Hum и Сообществом) можно не только проверять прямые ссылки (4K/1080p/MP3/Opus/галереи), но и искать клипы, треки и трейлеры по названию (категории Все / Клипы / Музыка / Фильмы) прямо внутри LibreGet через yt-dlp с учётом прокси и Cookies.',
      },
      {
        title: 'Мост браузера, расширение и Lampa / DLNA',
        body: 'Локальный HTTP-мост (:18765) принимает ссылки из встроенного WebView-браузера (кнопка «⬇ В LibreGet») и распакованного расширения Chrome/Edge/Firefox; готовые файлы сразу проигрываются в mpv и видны в Lampa ТВ и по DLNA.',
      },
    ],
  },
];

const QA_SCENARIOS: QaScenario[] = [
  {
    id: 'splash_boot',
    module: 'Запуск и UI',
    title: 'Бесрамочный сплеш и плавный переход в основное окно',
    steps: 'Запустите AsrX → пронаблюдайте парящую сборку логотипа без тёмной рамки → дождитесь открытия главного окна (или выберите «Выкл» в Настройки → Анимации).',
    expected: 'Пока идёт сплеш, главное окно скрыто; после быстрой подготовки локального интерфейса главное окно открывается сразу без зависшей поверх заставки.',
  },
  {
    id: 'dev_bar_hide',
    module: 'Запуск и UI',
    title: 'Скрытие верхней панели разработчика (Argus Studio) по умолчанию',
    steps: 'Проверьте верх окна при запуске → нажмите Ctrl+Shift+D (или переключатель в Настройки → Внешний вид).',
    expected: 'В desktop-сборке панель Argus Studio скрыта по умолчанию и появляется/скрывается горячей клавишей Ctrl+Shift+D.',
  },
  {
    id: 'clean_start',
    module: 'Запуск и UI',
    title: 'Чистый старт в новой папке без чужих демо-данных',
    steps: 'Распакуйте сборку в новую пустую папку без UserData → откройте «Раздачи» и «Поиск».',
    expected: 'В «Раздачах» пусто до добавления своих торрентов; в «Поиске» сразу загружается свежий Top24 с Рутора.',
  },
  {
    id: 'search_top24',
    module: 'Фильмы и Плеер',
    title: 'Поиск по RuTor, JacRed, RuTracker и Top24',
    steps: 'Введите запрос (например, «Человек-паук») в строку поиска и нажмите Enter → проверьте смену фильтров трекера и сортировки.',
    expected: 'Список обновляется реальными раздачами с сидами/размером; при пустом поиске можно вернуться к Top24.',
  },
  {
    id: 'matrix_mpv_play',
    module: 'Фильмы и Плеер',
    title: 'Добавление раздачи, стриминг MatriX и запуск в libmpv',
    steps: 'Нажмите «Смотреть» на найденном фильме или добавьте magnet-ссылку в «Раздачи».',
    expected: 'MatriX (:8090) подхватывает раздачу и открывает поток во встроенном плеере libmpv; телеметрия ↓/↑/Кэш оживает в реальном времени.',
  },
  {
    id: 'rqbit_offline',
    module: 'Фильмы и Плеер',
    title: 'Офлайн-загрузки через встроенный rqbit',
    steps: 'Нажмите «Скачать (Офлайн)» на раздаче → перейдите в «Загрузки (Офлайн)» → проверьте паузу/старт/проверку файлов и открытие локального файла.',
    expected: 'Раздача появляется в rqbit (:3030), показывает реальный прогресс и скорость, сохраняется на диск.',
  },
  {
    id: 'playlists_import',
    module: 'Фильмы и Плеер',
    title: 'Личное «★ Избранное», перемещение между плейлистами и «Поделиться»',
    steps: 'Нажмите ★ на карточке в «Фильмах» и в «Офлайн загрузках» → откройте «★ Избранное» и перенесите запись через «⇄» в другой плейлист → нажмите «Поделиться», вставьте magnet в поиск и добавьте раздачу.',
    expected: '★ Избранное раздельно по вкладкам и открывается по умолчанию; «⇄» переносит запись без дубля; magnet содержит &dn=, а строка поиска очищается после добавления.',
  },
  {
    id: 'telemetry_live',
    module: 'Запуск и UI',
    title: 'Живой верхний статус-бар и полоса телеметрии',
    steps: 'Запустите поток в MatriX или загрузку в rqbit → сравните полосу скорости, кэш RAM, пинг, MatriX ON/OFF и место на диске.',
    expected: 'Все значения меняются по факту работы движков, при простое сбрасываются до 0 Б/с без зависших цифр.',
  },
  {
    id: 'diagnostics_real',
    module: 'Диагностика',
    title: 'Реальная диагностика, автопроверка, логи и «Починить в 1 клик»',
    steps: 'Откройте «Настройки → Диагностика» → посмотрите CPU/RAM/MatriX/rqbit → нажмите «Проверить сейчас», «Показать torrserver-ui.log» и «Починить в 1 клик».',
    expected: 'Метрики совпадают с реальными процессами, в журнале только реальные события текущей сессии, экспорт MD/JSON создаёт файл на диске.',
  },
  {
    id: 'in_app_updater',
    module: 'Обновление',
    title: 'Проверка релизов и установка обновления внутри программы',
    steps: 'Откройте «Настройки → О программе» → переключите RC/Стабильные → «Проверить обновления» → при наличии релиза нажмите «Обновить до ...».',
    expected: 'Показывается реальная версия и прогресс скачивания (МБ / %), автоматический бэкап, проверка SHA-256 (при наличии checksums.txt) и перезапуск новой версии.',
  },
  {
    id: 'tray_minimize',
    module: 'Запуск и UI',
    title: 'Сворачивание в системный трей и восстановление окна',
    steps: 'Нажмите крестик закрытия окна (при включённой опции трея) → кликните на иконку AsrX в трее.',
    expected: 'Окно сворачивается в трей (фоновые раздачи продолжаются) и корректно открывается обратно без белого экрана.',
  },
  {
    id: 'webview_sleep',
    module: 'Запуск и UI',
    title: 'Автоусыпление WebView2 при сворачивании в панель задач или трей',
    steps: 'Убедитесь, что включена опция «Настройки → Система → Усыплять интерфейс при сворачивании» → сверните окно в панель задач или трей на 25 с → проверьте в Диспетчере задач и Мониторе, затем повторите при играющем треке в Hum / Моей волне.',
    expected: 'Через 20 с в простое WebView2 усыпляется и сжимает RAM для AsrX и всех дочерних msedgewebview2.exe (в Мониторе события «Ожидание сна WebView2» и «Усыпление WebView2» с webview>0, asrx=..., webview=... и freed_mb, плюс повторное сжатие при росте ОЗУ); при возврате мгновенно просыпается; во время воспроизведения музыки DOM не усыпляется и звук не прерывается.',
  },
  {
    id: 'backup_zip',
    module: 'Бэкапы',
    title: 'Экспорт и восстановление архива профиля .zip',
    steps: 'Откройте «Настройки → Хранилище и Бэкапы» → создайте снимок и архив профиля .zip.',
    expected: 'Архив создаётся в UserData/Backups/ и содержит актуальные JSON-конфиги и базу данных.',
  },
  {
    id: 'libreget_flow',
    module: 'LibreGet',
    title: 'Анализ, загрузка, мост :18765 и отправка в mpv / ТВ',
    steps: 'Откройте «LibreGet» → вставьте ссылку и нажмите «Проверить» → запустите загрузку → проверьте «Смотреть» (mpv), «На ТВ» (DLNA) и экспорт расширения браузера.',
    expected: 'Метаданные и список форматов подгружаются с учётом AWG/Tor, прогресс обновляется в реальном времени, готовый файл открывается в mpv и отдаётся по DLNA / Lampa.',
  },
  {
    id: 'sqlite_meta_isolated',
    module: 'Фильмы и Плеер',
    title: 'Обновление инфо SQLite-плейлистов без MatriX и «Загрузок офлайн»',
    steps: 'Откройте «Раздачи» → включите «Только SQLite» → нажмите «Обновить инфо SQLite (N)» и проверьте порядок строк и «Загрузки (Офлайн)».',
    expected: 'Названия, размеры, постеры и оценки подтягиваются в таблицу и сохраняются в SQLite, порядок дат плейлиста не сбивается, а в «Загрузки (Офлайн)» попадают только реальные кэшируемые/скачиваемые раздачи.',
  },
  {
    id: 'trash_recycle_bin',
    module: 'Фильмы и Плеер',
    title: 'Корзина: мягкое удаление и восстановление в 1 клик',
    steps: 'Удалите раздачу из «Раздач» или «Истории» → перейдите в «Корзина» под «Историей» → нажмите «Восстановить» или «Очистить корзину».',
    expected: 'Удалённая строка появляется в «Корзине», восстанавливается обратно в свой плейлист/историю в 1 клик, а при массовой очистке удаляется без следа.',
  },
  {
    id: 'vless_failover_winproxy',
    module: 'Сеть и VPN',
    title: 'Мульти-VPN, переключатели профилей, VLESS и автоперебор с Win Прокси',
    steps: 'Добавьте 2 профиля (AWG и VLESS) в Настройки → VPN / Tor → отключите/включите один переключателем без удаления → включите «Автоперебор профилей при отказе» и проверьте отказ профилей.',
    expected: 'VLESS (Reality/WS/gRPC/ALPN) подключается через amnezia-box; при отказе #1 запускается #2; при отказе всех Win Прокси отключается, включается прямой выход и появляется уведомление в правом нижнем углу и в «Уведомлениях».',
  },
  {
    id: 'f9_screenshot_collage',
    module: 'Диагностика',
    title: 'Скриншот окна по F9, привязка к Монитору и склейка за сессию',
    steps: 'Нажмите F9 на любой вкладке 2 раза → откройте Настройки → Диагностика → нажмите на иконку камеры в строке Монитора и на кнопку «Копировать скриншот» (или иконку камеры внизу).',
    expected: 'Оба кадра захвачены без чёрного экрана, привязаны ко времени в Мониторе, открываются в предпросмотре, а кнопка копирования кладёт в буфер один вертикально склеенный PNG текущей сессии.',
  },
  {
    id: 'notifications_center',
    module: 'Запуск и UI',
    title: 'Центр уведомлений и стек карточек в правом нижнем углу',
    steps: 'Откройте Настройки → Уведомления → вызовите несколько событий (F9, VPN, переключение) → проверьте стек карточек справа снизу и журнал уведомлений.',
    expected: 'Карточки отображаются одна над другой без перекрытия и исчезают по настроенному таймауту; история сохраняется во вкладке «Уведомления» с фильтром по модулям.',
  },
  {
    id: 'unified_search_presets',
    module: 'Фильмы и Плеер',
    title: 'Единый «Поиск» с 3 пресетами и кросс-вкладочной маршрутизацией',
    steps: 'Проверьте разделители групп в меню и перейдите в «Поиск» → поочерёдно проверьте «Кино и Сериалы», «Все торренты · Без ограничений» и «Музыка и Аудио» → введите запрос находясь в «Раздачах», «Загрузках» и «Моей волне».',
    expected: 'Меню разделено аккуратными штрихами; в «Кино» ищутся фильмы/сериалы, во «Всех торрентах» доступны игры/софт/файлы, в «Музыке» — парсеры + трекеры (треки играют сразу, альбомы идут в MatriX); поиск из смежных вкладок сразу переводит в «Поиск» с нужным пресетом.',
  },
  {
    id: 'libreget_search',
    module: 'LibreGet',
    title: 'Внутренний поиск по названию в LibreGet',
    steps: 'Откройте «LibreGet» → выберите режим «Поиск по названию» → выберите категорию («Клипы», «Музыка» или «Фильмы») → введите название и нажмите «Найти».',
    expected: 'LibreGet находит реальные ролики/треки/трейлеры через yt-dlp без покидания вкладки; любую находку можно сразу «Скачать» или «Проверить».',
  },
  {
    id: 'hum_tor_metadata_v33',
    module: 'Сеть и VPN',
    title: 'Долгое проигрывание Hum (>1 МБ), запуск Tor и фоновые рейтинги КП/IMDb',
    steps: 'Включите любой трек в Hum и прослушайте >1 минуты; включите Tor в боковой панели; откройте «Раздачи»/«Поиск» со множеством фильмов.',
    expected: 'Трек Hum доигрывает до конца без раннего обрыва на 1 МБ; Tor запускается без ошибки exit code 1; постеры и оценки КП/IMDb постепенно догружаются на видимые строки без срывов при скролле.',
  },
  {
    id: 'android_full_parity',
    module: 'Android',
    title: 'Полный паритет Android: ExoPlayer, VPN TUN, браузер, LibreGet и автообновление APK',
    steps: 'На Android откройте Sidecar Hub и проверьте все встроенные модули; запустите фильм (проверьте Media3 ExoPlayer и свайп-жесты); включите VPN в режиме TUN; откройте авторизацию RuTracker во встроенном WebView; проверьте поиск/скачивание в LibreGet и автообновление APK.',
    expected: 'Все модули отмечены как найденные; видео играет в ExoPlayer с сохранением позиции; TUN работает через VpnService без root; WebView использует AWG/Tor; LibreGet и Hum резолвят потоки; обновление скачивает .apk и запускает системный установщик.',
  },
  {
    id: 'dlna_seek_position_v71',
    module: 'Фильмы и Плеер',
    title: 'Перемотка DLNA без ошибок 701, пульт ТВ и память позиции по сериям',
    steps: 'Отправьте сериал или фильм «На ТВ» с сохранённой позицией >15 с → сделайте несколько перематываний слайдером, стрелками клавиатуры и физическим пультом ТВ назад → переключите серию и вернитесь обратно → проверьте флаг remember_position.',
    expected: 'В remux-режиме старт сразу идёт со смещением ss=..., быстрые перемотки не вызывают 701/429 и не сбрасывают прямой поток в remux; откат времени с пульта ТВ обновляет таймер и SQLite; при смене серии подхватывается её собственная позиция.',
  },
  {
    id: 'bulk_playlist_move_v72',
    module: 'Фильмы и Плеер',
    title: 'Массовый выбор (чекбокс в шапке) и перенос между плейлистами во всех 5 вкладках',
    steps: 'Откройте «Фильмы», «Офлайн загрузки», «Муз. плейлисты», «Hum» и «LibreGet» → отметьте несколько строк или нажмите чекбокс «Выбрать все» в шапке → нажмите «Перенести…» / «В плейлист…» → перенесите, скопируйте («+») или создайте новый плейлист, а также проверьте «Убрать».',
    expected: 'При наведении или выборе строки слева отображаются чистые чекбоксы (на тач-экранах всегда видимы); массовый перенос перекладывает все отмеченные позиции в целевой плейлист без дублей и без удаления файлов с диска, очищает выделение при смене вкладки/плейлиста и пишет событие в «Реальный монитор».',
  },
  {
    id: 'dlna_hardening_v73',
    module: 'Фильмы и Плеер',
    title: 'Индивидуальный профиль на каждый ТВ, быстрый SSDP, реальная длительность и HDR tone-mapping в remux',
    steps: 'Откройте «Настройки → Загрузки и Lampa» → нажмите «Найти ТВ» → выберите ТВ и проверьте «Индивидуальный профиль выбранного ТВ» → отправьте 4K/HDR-фильм на современный и старый ТВ → проверьте шкалу времени в remux и автозакрытие пульта при выключении ТВ/смене источника.',
    expected: 'Современные 4K ТВ и устройства с «ue/un/ps» в названии не помечаются как старые ТВ; поиск SSDP отрабатывает быстро на нескольких сетевых адаптерах; в remux отображается реальная длительность (работает ≥90% и переход на следующую серию); при HDR10→SDR с поддержкой zscale/tonemap применяется tone-mapping с безопасным откатом; субтитры .srt пересчитываются без повторного ffmpeg; при NO_MEDIA_PRESENT пульт корректно закрывается.',
  },
  {
    id: 'playlists_firefox_v74',
    module: 'Плейлисты',
    title: 'Библиотека плейлистов в «Настройки → Плейлисты» (вложенные папки, перенос, чистые таблицы)',
    steps: 'Проверьте отсутствие чекбоксов и массовых баров в 5 основных таблицах (★ и «в плейлист» в строке сохранены) → нажмите «Плейлисты» (должен открыться раздел «Настройки → Плейлисты», не модалка) → создайте папку и подпапку, перетащите плейлист внутрь, отметьте несколько записей с Shift и перетащите/перенесите в другой плейлист, проверьте «При открытии» и импорт/экспорт Slint/JSON/M3U.',
    expected: 'Модального окна больше нет; вложенные папки, перенос/копирование (вкл. Ctrl+DnD), Lampa TV, политика запуска и нижняя карточка деталей работают во всех 5 коллекциях; кнопка «Скрыть» в верхнем статус-баре не обрезается; «Праздники» (RU) и «Праздники / Holi Day» больше не делят один кэш описаний.',
  },
  {
    id: 'playlist_preserve_date_v77',
    module: 'Плейлисты',
    title: 'Сохранение даты добавления при переносе и копировании между плейлистами',
    steps: 'В «Фильмах» или «Настройки → Плейлисты» перенесите или скопируйте (в т.ч. в «★ Избранное») фильм со старой датой в другой плейлист → затем добавьте новый фильм в «★ Избранное»/плейлист прямо из «Поиска» → проверьте колонку «Дата добавл.» и порядок сортировки.',
    expected: 'При переносе и копировании между плейлистами (включая «★ Избранное») исходная дата added_at сохраняется без сброса на «сегодня»; при добавлении из «Поиска» ставится текущая дата.',
  },
  {
    id: 'summary_single_source_v78',
    module: 'Интерфейс',
    title: 'Единая настройка сводки в «Виджеты (верх)», индикатор пустого Lampa TV и браузер через AWG',
    steps: '1) Откройте «Настройки → Таблицы и панели → Таблицы и столбцы» (вкладки «Сводка» больше нет, нажмите «Виджеты и сводка →» и включите «В библиотеке»). 2) Проверьте верхнюю плитку Lampa TV при пустом плейлисте «Мой». 3) Откройте трейлер фильма при включённом AWG и посмотрите «Реальный монитор».',
    expected: '«В библиотеке» отображается в верхней полосе виджетов; плитка Lampa TV подсвечивает «Мой · пусто (0)» янтарным цветом; встроенный браузер/трейлер создаётся на главном потоке с ASCII-резервным профилем %LOCALAPPDATA%\\AsrX без лишнего отката на Direct.',
  },
  {
    id: 'active_playlist_widget_v79',
    module: 'Плейлисты',
    title: 'Кликабельный виджет активного плейлиста в верхнем статус-баре',
    steps: 'В разделах «Фильмы», «Офлайн загрузки», «Муз. плейлисты», «Hum» и «LibreGet» посмотрите верхнюю полосу виджетов → нажмите на карточку/пилюлю «Плейлист» → выберите другой плейлист (или «Все») → нажмите «Настроить плейлисты…».',
    expected: 'В верхнем статус-баре виден текущий плейлист и число записей; меню открывается поверх таблицы без обрезки (через портал) и сразу переключает плейлист с записью события в «Реальный монитор».',
  },
  {
    id: 'lite_default_preset_v82',
    module: 'Интерфейс',
    title: 'Пресет «Лайт» по умолчанию, автоприменение v7 и выключение чекбоксов',
    steps: 'Запустите приложение после обновления (или сбросьте раскладку) → проверьте активный пресет снизу, таблицы «Торренты», «Мои треки», «LibreGet», «Фильмы», «Настройки» и «Реальный монитор».',
    expected: 'По умолчанию активен пресет «Лайт» (при ранее выбранном «Лайт» изменения v7 применились сразу); чекбоксы select_cb скрыты и checkboxMode=hover во всех вкладках; в «Фильмы» сортировка added_at:desc; виджет «Плейлист» есть во всех 5 разделах; в «Настройках» скрыта верхняя полоса виджетов.',
  },
  {
    id: 'top_bars_dnd_and_edge_handle_v83',
    module: 'Интерфейс',
    title: 'Перетаскивание всех верхних виджетов, выпадающие «Топы» (Фильмы и LibreGet) и язычок правой панели',
    steps: '1) В «Фильмах» и «LibreGet» потяните мышкой любые карточки верхнего статус-бара (вкл. Сеть, Тему, Контекст, Hum/LibreGet виджеты). 2) Откройте выпадающий виджет «Топы» / «Топ клипов» («Подборки») и проверьте, что старой полосы под поиском нет. 3) Потяните разделитель правой панели до самого края, сделайте двойной клик по разделителю и верните панель кликом или вытягиванием язычка посередине края.',
    expected: 'Все виджеты свободно меняются местами и порядок сохраняется после перезапуска; переключение плейлиста в «Фильмах» выходит из Топа; полосы MoviesTopBar/LibreGetTopBar удалены; правая панель тускнеет при rawW < 140 px, скрывается без потери inspector_px и возвращается через язычок кликом или перетаскиванием (вкл. Настройки и swapped-режим).',
  },
  {
    id: 'icon_scale_200_and_left_edge_v84',
    module: 'Интерфейс',
    title: 'Масштаб только значков до 200%, динамическая граница описания и закрытие левой панели до края',
    steps: '1) Откройте настройки таблицы в расширенном режиме (Фильмы/Торренты) и подвигайте новый ползунок «Размер значков действий» от 80% до 200%. 2) Потяните разделитель левой панели до края (< 110 px), сделайте двойной клик по разделителю и верните панель через язычок посередине края.',
    expected: 'Меняются только SVG-значки и размер кнопок действий (без искажения шрифта названия), ширина action-колонок растёт без обрезки, а горизонтальная граница между верхней строкой и описанием плавно опускается (оставляя место под описание). Левая панель скрывается без потери left_nav_px и возвращается кликом/вытягиванием язычка (вкл. swapped-режим).',
  },
  {
    id: 'metadata_v11_strict_match_v85',
    module: 'Фильмы и Плеер',
    title: 'Строгий парсинг года, кэш v11 с en_title и защита от «франкенштейна» в метаданных',
    steps: 'Нажмите «Обновить инфо» на спорных фильмах: «Праздники (2023)» и «Праздники / Holi Day (2023)», «1917 (2019)» / «2012 (2009)», свежих новинках 2026 года → откройте «Реальный монитор».',
    expected: 'В Мониторе видны теги orig=ru|foreign|unk и rejected(year:...) при конфликте; омонимы «Праздники» не перезаписывают друг друга в кэше; для «1917 (2019)» берётся год 2019; RuWiki/IMDb/Cinemeta не подставляют чужой год или статью без года; новинки без оценок перепроверяются через 12 ч.',
  },
  {
    id: 'dlna_stability_v86',
    module: 'Smart TV',
    title: 'Параллельный опрос DLNA, debounce перемотки, перевход в SSDP multicast, LG/Sony и пульт для музыки',
    steps: '1) Отправьте фильм на DLNA ТВ и быстро нажмите «+30с»/подвигайте ползунок. 2) Отправьте трек с панели музыки на ТВ. 3) Переключите Wi-Fi/выведите ПК из сна и проверьте, что ТВ снова видит AsrX.',
    expected: 'Запросы позиции и статуса идут параллельно (быстрее отклик пульта), серия перемоток схлопывается в один Seek без 701/429, при касте музыки открывается DlnaRemoteBar с паузой/перемоткой, старые LG/Sony распознаются корректно, SSDP multicast переподключается при смене LAN IP.',
  },
  {
    id: 'bottom_bar_dnd_power_services_miniplayer_v87',
    module: 'Интерфейс',
    title: 'Нижний статус-бар: DnD всех виджетов без распорки, «Службы», «Питание» и мини-аудиоплеер',
    steps: '1) Перетащите мышкой элементы нижнего статус-бара местами и перезапустите. 2) Откройте «Службы» и «Питание» снизу, переключите движок или Win Прокси и проверьте синхронность с левой панелью. 3) Проверьте мини-плеер снизу (пред./пауза/след., клик по названию → перемотка и лайк). 4) Сузьте окно до 360–480 px.',
    expected: 'Внутреннего отступа-распорки нет; порядок всех виджетов меняется мышкой и сохраняется; списки «Службы» и «Питание» дублируют левое меню с общим состоянием Win Прокси; мини-плеер работает в 1 клик с перемоткой и лайком; на узком экране кнопки остаются доступными.',
  },
  {
    id: 'metadata_translit_kp_retry_v88',
    module: 'Фильмы и Плеер',
    title: 'Транслит длинных названий, повтор kp_xml и без дублей isSeries IPC',
    steps: 'Нажмите «Обновить инфо» на «Garri.Potter.i.uznik.Azkabana.2004...», «Гарри Поттер (сериал)» и «Праздники» → проверьте «Реальный монитор».',
    expected: 'Для латинского транслита подтягивается тема RuTor/RuWiki (rutor_tr=...), при пустом ответе kp_xml HTTP 200 выполняется повтор через 300 мс (,r1), тег orig= не дублируется, нет пары одновременных IPC с разным isSeries на один infohash.',
  },
  {
    id: 'sqlite_topic_kp_imdb_persist_v89',
    module: 'Фильмы и Плеер',
    title: 'Сохранение topic_url, kp_id и imdb_id в SQLite между запусками',
    steps: 'Откройте раздачу и дождитесь загрузки метаданных (или нажмите «Обновить инфо») → перезапустите AsrX → снова откройте ту же раздачу и нажмите «Обновить инфо».',
    expected: 'В SQLite asrx_playlist_meta сохранены topic_url, kp_id и imdb_id; после перезапуска строка получает их мгновенно из кэша, а повторный запрос передаёт сохранённый topic_url без лишнего поиска по RuTor/RuWiki.',
  },
  {
    id: 'history_partial_row_fix_v91',
    module: 'История и Корзина',
    title: 'Открытие вкладки «История» без сбоя на записях DLNA/LAN',
    steps: 'Посмотрите часть фильма/сериала через DLNA/LAN (или откройте старую БД) → перейдите во вкладку «История» → выберите запись и откройте вкладку «Файлы» в инспекторе.',
    expected: 'Вкладка «История» открывается без ErrorBoundary (reading length); недостающие поля (files, raw_name, tracker, quality и др.) подставляются автоматически; если когда-либо случится сбой рендера — стек записывается в «Реальный монитор».',
  },
];

function loadQaStatuses(): Record<string, QaStatus> {
  try {
    const raw = localStorage.getItem(QA_STORAGE_KEY);
    if (raw) return JSON.parse(raw) as Record<string, QaStatus>;
  } catch {
    // Ignore storage errors
  }
  return {};
}

function loadUpdatePrefs(): { repo: string; channel: 'rc' | 'stable' } {
  try {
    const raw = localStorage.getItem(UPDATE_CFG_KEY);
    if (raw) {
      const p = JSON.parse(raw) as { repo?: string; channel?: 'rc' | 'stable' };
      return {
        repo: p.repo?.trim() || DEFAULT_REPO,
        channel: p.channel === 'stable' ? 'stable' : 'rc',
      };
    }
  } catch {
    // Ignore storage errors
  }
  return { repo: DEFAULT_REPO, channel: 'rc' };
}

export const AboutUpdatesPanel: React.FC<AboutUpdatesPanelProps> = ({ design, onToast }) => {
  const [subTab, setSubTab] = useState<AboutSubTab>('overview');
  const [guideTopic, setGuideTopic] = useState<number>(0);
  const [aboutReplay, setAboutReplay] = useState(0);

  const [bundle, setBundle] = useState<AboutBundlePayload>({
    version: '1.6.91',
    build_number: null,
    changelog: '',
    credits: [],
  });

  const initialPrefs = useMemo(loadUpdatePrefs, []);
  const [repo, setRepo] = useState(initialPrefs.repo);
  const [channel, setChannel] = useState<'rc' | 'stable'>(initialPrefs.channel);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<AppUpdateCheckResult | null>(null);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);

  const [qaStatuses, setQaStatuses] = useState<Record<string, QaStatus>>(loadQaStatuses);
  const [qaModuleFilter, setQaModuleFilter] = useState<string>('Все');
  const [ossSearch, setOssSearch] = useState('');

  useEffect(() => {
    void tauriBridge
      .getAboutBundle()
      .then((res) => setBundle(res))
      .catch(() => undefined);
    return tauriBridge.subscribeUpdateProgress((ev) => {
      setUpdateProgress(ev);
      if (ev.stage === 'error') {
        setInstalling(false);
        onToast(`Ошибка обновления: ${ev.message}`);
      } else if (ev.stage === 'cancelled') {
        setInstalling(false);
        setUpdateProgress(null);
        onToast('Загрузка обновления отменена пользователем');
      }
    });
  }, [onToast]);

  useEffect(() => {
    try {
      localStorage.setItem(UPDATE_CFG_KEY, JSON.stringify({ repo, channel }));
    } catch {
      // Ignore quota errors
    }
  }, [repo, channel]);

  const handleCancelUpdate = async () => {
    try {
      await tauriBridge.cancelAppUpdate();
      onToast('Запрос отмены обновления отправлен');
    } catch (err) {
      onToast(`Ошибка отмены: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const handleCheckUpdate = async () => {
    setChecking(true);
    try {
      const res = await tauriBridge.checkAppUpdate(repo, channel === 'rc');
      setUpdateInfo(res);
      if (res.error) {
        onToast(`Ошибка проверки обновлений: ${res.error}`);
      } else if (res.has_update) {
        onToast(`Доступна новая версия ${res.latest_version}`);
      } else {
        const curLabel = res.current_build_number
          ? `v${res.current_version} (сборка #${res.current_build_number})`
          : `v${res.current_version}`;
        onToast(
          `Установлена актуальная версия ${curLabel} (${
            channel === 'rc' ? 'RC' : 'Стабильные'
          })`
        );
      }
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    } finally {
      setChecking(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!updateInfo?.asset_url) {
      onToast('В релизе не найден подходящий файл для установки');
      return;
    }
    setInstalling(true);
    setUpdateProgress({
      stage: 'downloading',
      progress_pct: 5,
      downloaded_mb: 0,
      total_mb: updateInfo.asset_size_bytes
        ? updateInfo.asset_size_bytes / (1024 * 1024)
        : 0,
      message: `Подготовка загрузки ${updateInfo.asset_name}…`,
    });
    try {
      const msg = await tauriBridge.downloadAndInstallUpdate(
        updateInfo.asset_url,
        updateInfo.asset_name,
        updateInfo.checksums_url
      );
      onToast(msg);
    } catch (err) {
      onToast(`Не удалось установить обновление: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setInstalling(false);
    }
  };

  const handleOpenReleases = async () => {
    const url = updateInfo?.release_url || `https://github.com/${repo}/releases`;
    await tauriBridge.openExternalUrl(url);
    onToast('Страница релизов отправлена браузеру');
  };

  const setQaStatus = (id: string, status: QaStatus) => {
    const next = { ...qaStatuses, [id]: status };
    setQaStatuses(next);
    try {
      localStorage.setItem(QA_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // Ignore quota errors
    }
  };

  const qaModules = useMemo(
    () => ['Все', ...Array.from(new Set(QA_SCENARIOS.map((q) => q.module)))],
    []
  );

  const visibleQa = useMemo(
    () =>
      qaModuleFilter === 'Все'
        ? QA_SCENARIOS
        : QA_SCENARIOS.filter((q) => q.module === qaModuleFilter),
    [qaModuleFilter]
  );

  const passCount = QA_SCENARIOS.filter((q) => qaStatuses[q.id] === 'pass').length;
  const bugCount = QA_SCENARIOS.filter((q) => qaStatuses[q.id] === 'bug').length;
  const skipCount = QA_SCENARIOS.filter((q) => qaStatuses[q.id] === 'skip').length;

  const copyQaReport = () => {
    const lines = [
      `# QA-отчёт AsrX v${bundle.version}`,
      `Итого: Работает ${passCount} · Багов ${bugCount} · Пропуск ${skipCount} / Всего ${QA_SCENARIOS.length}`,
      '',
    ];
    for (const q of QA_SCENARIOS) {
      const st = qaStatuses[q.id] || 'idle';
      const icon = st === 'pass' ? '[OK]' : st === 'bug' ? '[BUG]' : st === 'skip' ? '[SKIP]' : '[TODO]';
      lines.push(`${icon} (${q.module}) ${q.title}`);
    }
    navigator.clipboard?.writeText(lines.join('\n')).catch(() => undefined);
    onToast('Отчёт QA скопирован в буфер (готов для вставки в чат)');
  };

  const filteredChangelog = useMemo(() => {
    if (!bundle.changelog) return '';
    if (!ossSearch.trim()) return bundle.changelog;
    const q = ossSearch.toLowerCase();
    return bundle.changelog
      .split('\n')
      .filter((line) => line.toLowerCase().includes(q) || line.startsWith('## '))
      .join('\n');
  }, [bundle.changelog, ossSearch]);

  const currentGuide = GUIDE_TOPICS.find((t) => t.id === guideTopic) || GUIDE_TOPICS[0];

  return (
    <section className="set-group">
      <div className="set-group-head">
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <span>О программе AsrX</span>
          <UiBadge tone="accent">
            v{bundle.version}
            {bundle.build_number ? ` · #${bundle.build_number}` : ''}
          </UiBadge>
        </div>
        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
          {([
            ['overview', 'Обзор и обновления'],
            ['guide', 'Инструкция'],
            ['qa', `Чек-лист (QA) ${passCount}/${QA_SCENARIOS.length}`],
            ['oss', 'Open Source и История'],
          ] as const).map(([id, label]) => (
            <UiButton key={id} size="xs" variant={subTab === id ? 'primary' : 'default'} onClick={() => setSubTab(id)}>
              {label}
            </UiButton>
          ))}
        </div>
      </div>

      {subTab === 'overview' && (
        <div style={{ padding: 16, display: 'flex', flexDirection: 'column', gap: 14 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 18, flexWrap: 'wrap' }}>
            <div onClick={() => setAboutReplay((n) => n + 1)} style={{ cursor: 'pointer' }} title="Нажмите для повторной сборки">
              <AsrxIconCanvas
                size={84}
                styleId={design.icon_system.header.style}
                mode="swarm"
                gridSize={design.icon_system.grid_size}
                seamOpacityPct={design.icon_system.seam_opacity_pct}
                enabled={design.icon_system.enabled}
                glow
                replayKey={aboutReplay}
              />
            </div>
            <div style={{ flex: 1, minWidth: 260, display: 'flex', flexDirection: 'column', gap: 6 }}>
              <div style={{ fontSize: 18, fontWeight: 700 }}>
                AsrX (TorrServerUI) · v{bundle.version}
                {bundle.build_number ? ` (сборка #${bundle.build_number})` : ''}
              </div>
              <div style={{ fontSize: 11.8, color: 'var(--text-muted)' }}>
                Rust + Tauri v2 · MatriX · rqbit · libmpv · AmneziaWG / Tor · WebDAV · SQLite WAL · asrx-p2p.
              </div>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', marginTop: 4 }}>
                <UiButton size="xs" onClick={() => setSubTab('guide')}>Открыть инструкцию</UiButton>
                <UiButton size="xs" onClick={() => setSubTab('qa')}>Чек-лист проверки (QA)</UiButton>
                <UiButton size="xs" onClick={() => setSubTab('oss')}>История и Open Source</UiButton>
              </div>
            </div>
          </div>

          <div style={{ border: '1px solid var(--border)', borderRadius: 'var(--radius)', padding: 12, display: 'flex', flexDirection: 'column', gap: 10 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
              <span style={{ fontSize: 12.2, fontWeight: 600 }}>Автообновление AsrX (GitHub Releases)</span>
              <UiBadge tone="default">
                Установлено: v{bundle.version}
                {bundle.build_number ? ` (сборка #${bundle.build_number})` : ' (локальная)'}
              </UiBadge>
            </div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <input
                type="text"
                className="argus-inp mono"
                style={{ flex: 1, minWidth: 220, fontSize: 11 }}
                value={repo}
                onChange={(e) => setRepo(e.target.value)}
                placeholder="owner/repo"
              />
              <UiButton size="xs" onClick={() => setRepo(DEFAULT_REPO)}>Сбросить</UiButton>
              <UiButton size="xs" variant="primary" disabled={checking || installing} onClick={() => void handleCheckUpdate()}>
                {checking ? 'Проверка…' : 'Проверить обновления'}
              </UiButton>
            </div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiButton
                size="xs"
                variant={channel === 'rc' ? 'accent' : 'default'}
                onClick={() => setChannel(channel === 'rc' ? 'stable' : 'rc')}
              >
                {channel === 'rc' ? '✓ Канал: Тестовые (RC)' : 'Канал: Стабильные'}
              </UiButton>
              <UiButton size="xs" onClick={() => void handleOpenReleases()}>Открыть релиз</UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  const dir = await tauriBridge.openUpdatesFolder();
                  onToast(`Папка обновлений: ${dir}`);
                }}
              >
                Папка обновлений
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => {
                  navigator.clipboard?.writeText(updateInfo?.release_url || `https://github.com/${repo}/releases`).catch(() => undefined);
                  onToast('Ссылка на релиз скопирована');
                }}
              >
                Копировать ссылку
              </UiButton>
              {updateInfo && (
                <UiBadge tone={updateInfo.error ? 'rose' : updateInfo.has_update ? 'accent' : 'emerald'}>
                  {updateInfo.error
                    ? 'Ошибка проверки'
                    : updateInfo.has_update
                      ? `Доступно: ${updateInfo.latest_version}`
                      : `Актуально (${updateInfo.latest_version})`}
                </UiBadge>
              )}
            </div>
            <div style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>
              Каждый push в GitHub публикует пре-релиз <span className="mono">v{bundle.version}-tauri.&lt;номер&gt;</span> с <span className="mono">checksums.txt</span>. При недоступности <span className="mono">api.github.com</span> автоматически используются активный прокси (amnezia-box/Tor) и <span className="mono">releases.atom</span>.
            </div>

            {updateInfo?.error && (
              <div
                style={{
                  padding: '10px 12px',
                  borderRadius: 'var(--radius-sm)',
                  background: 'rgba(251, 113, 133, 0.08)',
                  border: '1px solid rgba(251, 113, 133, 0.35)',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 6,
                  fontSize: 11.4,
                }}
              >
                <div style={{ fontWeight: 600, color: 'var(--rose)' }}>
                  Не удалось получить список обновлений с GitHub
                </div>
                <div className="mono" style={{ fontSize: 10.8, color: 'var(--text)', wordBreak: 'break-word' }}>
                  {updateInfo.error}
                </div>
                <div style={{ fontSize: 10.6, color: 'var(--text-muted)' }}>
                  Если GitHub ограничен провайдером или сработал лимит запросов (HTTP 403), включите amnezia-box или Tor и нажмите «Проверить обновления» снова, либо откройте страницу релизов вручную.
                </div>
              </div>
            )}

            {updateInfo && !updateInfo.error && (
              <div style={{ padding: '10px 12px', borderRadius: 'var(--radius-sm)', background: 'var(--bg-input)', border: '1px solid var(--border-soft)', display: 'flex', flexDirection: 'column', gap: 8 }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
                  <div style={{ fontSize: 11.4 }}>
                    Пакет: <span className="mono">{updateInfo.asset_name || 'архив релиза'}</span>
                    {updateInfo.asset_size_bytes ? (
                      <span className="mono" style={{ color: 'var(--text-muted)' }}>
                        {' '}({(updateInfo.asset_size_bytes / (1024 * 1024)).toFixed(1)} МБ)
                      </span>
                    ) : null}
                  </div>
                  {updateInfo.asset_url && (
                    <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                      <UiButton
                        size="xs"
                        variant="primary"
                        disabled={installing}
                        onClick={() => void handleInstallUpdate()}
                      >
                        {installing
                          ? 'Установка…'
                          : updateInfo.has_update
                            ? `Обновить до ${updateInfo.latest_version}`
                            : `Переустановить ${updateInfo.latest_version}`}
                      </UiButton>
                      {installing && (
                        <UiButton
                          size="xs"
                          variant="rose"
                          onClick={() => void handleCancelUpdate()}
                          title="Отменить скачивание обновления"
                        >
                          ✕ Отменить
                        </UiButton>
                      )}
                    </div>
                  )}
                </div>
                {updateInfo.notes_preview && (
                  <pre className="json-box mono" style={{ maxHeight: 110, fontSize: 10.6, margin: 0 }}>
                    {updateInfo.notes_preview}
                  </pre>
                )}
              </div>
            )}

            {updateProgress && (
              <div style={{ padding: '8px 12px', borderRadius: 'var(--radius-sm)', background: 'var(--bg-surface)', border: '1px solid var(--accent)', display: 'flex', flexDirection: 'column', gap: 6 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.2, flexWrap: 'wrap', gap: 6 }}>
                  <span>{updateProgress.message}</span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <span className="mono tnum">
                      {updateProgress.total_mb > 0
                        ? `${updateProgress.downloaded_mb.toFixed(1)} / ${updateProgress.total_mb.toFixed(1)} МБ (${updateProgress.progress_pct}%)`
                        : `${updateProgress.progress_pct}%`}
                    </span>
                    {(installing || updateProgress.stage === 'downloading' || updateProgress.stage === 'verifying') && (
                      <UiButton
                        size="xs"
                        variant="rose"
                        onClick={() => void handleCancelUpdate()}
                        title="Отменить скачивание обновления"
                      >
                        ✕ Отменить
                      </UiButton>
                    )}
                  </div>
                </div>
                <div style={{ height: 5, borderRadius: 3, background: 'var(--bg-input)', overflow: 'hidden' }}>
                  <div
                    style={{
                      height: '100%',
                      width: `${Math.max(4, Math.min(100, updateProgress.progress_pct))}%`,
                      background: updateProgress.stage === 'error' ? 'var(--rose)' : 'var(--accent)',
                      transition: 'width 0.16s ease',
                    }}
                  />
                </div>
              </div>
            )}
          </div>

          <pre className="json-box mono" style={{ maxHeight: 180, fontSize: 10.8 }}>
            {bundle.changelog || 'Загрузка истории изменений…'}
          </pre>
        </div>
      )}

      {subTab === 'guide' && (
        <div style={{ padding: 14, display: 'flex', flexDirection: 'column', gap: 12 }}>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            {GUIDE_TOPICS.map((t) => (
              <UiButton
                key={t.id}
                size="xs"
                variant={guideTopic === t.id ? 'accent' : 'default'}
                onClick={() => setGuideTopic(t.id)}
              >
                {t.label}
              </UiButton>
            ))}
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {currentGuide.steps.map((s, idx) => (
              <div
                key={s.title}
                style={{
                  display: 'flex',
                  gap: 12,
                  padding: '10px 14px',
                  border: '1px solid var(--border)',
                  borderRadius: 'var(--radius)',
                  background: 'var(--bg-input)',
                }}
              >
                <div
                  className="mono"
                  style={{
                    width: 24,
                    height: 24,
                    borderRadius: 6,
                    flexShrink: 0,
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    background: 'rgba(var(--accent-rgb), 0.15)',
                    color: 'var(--accent)',
                    fontWeight: 700,
                    fontSize: 11.4,
                  }}
                >
                  {idx + 1}
                </div>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <div style={{ fontSize: 12.2, fontWeight: 600 }}>{s.title}</div>
                  <div style={{ fontSize: 11.4, color: 'var(--text-muted)', lineHeight: 1.45 }}>{s.body}</div>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {subTab === 'qa' && (
        <div style={{ display: 'flex', flexDirection: 'column' }}>
          <div style={{ padding: '10px 14px', borderBottom: '1px solid var(--border)', display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                <UiBadge tone="emerald">Работает: {passCount}</UiBadge>
                <UiBadge tone={bugCount > 0 ? 'rose' : 'default'}>Багов: {bugCount}</UiBadge>
                <UiBadge tone="amber">Пропуск: {skipCount}</UiBadge>
                <UiBadge>Всего: {QA_SCENARIOS.length}</UiBadge>
              </div>
              <div style={{ display: 'flex', gap: 6 }}>
                <UiButton size="xs" variant="primary" onClick={copyQaReport}>
                  Копировать отчёт (для чата)
                </UiButton>
                <UiButton
                  size="xs"
                  onClick={() => {
                    setQaStatuses({});
                    try {
                      localStorage.removeItem(QA_STORAGE_KEY);
                    } catch {
                      // Ignore storage error
                    }
                    onToast('Статусы QA сброшены');
                  }}
                >
                  Сбросить все
                </UiButton>
              </div>
            </div>
            <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
              {qaModules.map((m) => (
                <UiButton
                  key={m}
                  size="xs"
                  variant={qaModuleFilter === m ? 'accent' : 'default'}
                  onClick={() => setQaModuleFilter(m)}
                >
                  {m}
                </UiButton>
              ))}
            </div>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column' }}>
            {visibleQa.map((item) => {
              const st: QaStatus = qaStatuses[item.id] || 'idle';
              const tone = st === 'pass' ? 'emerald' : st === 'bug' ? 'rose' : st === 'skip' ? 'amber' : 'default';
              const stLabel = st === 'pass' ? 'Работает' : st === 'bug' ? 'Баг' : st === 'skip' ? 'Пропуск' : 'Ожидает';
              return (
                <div
                  key={item.id}
                  style={{
                    padding: '10px 14px',
                    borderBottom: '1px solid var(--border)',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 6,
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                      <UiBadge tone="default">{item.module}</UiBadge>
                      <UiBadge tone={tone}>{stLabel}</UiBadge>
                      <strong style={{ fontSize: 12.2 }}>{item.title}</strong>
                    </div>
                    <div style={{ display: 'flex', gap: 4 }}>
                      <UiButton size="xs" variant={st === 'idle' ? 'accent' : 'default'} onClick={() => setQaStatus(item.id, 'idle')}>Сброс</UiButton>
                      <UiButton size="xs" variant={st === 'pass' ? 'primary' : 'default'} onClick={() => setQaStatus(item.id, 'pass')}>Работает</UiButton>
                      <UiButton size="xs" variant={st === 'bug' ? 'rose' : 'default'} onClick={() => setQaStatus(item.id, 'bug')}>Баг</UiButton>
                      <UiButton size="xs" variant={st === 'skip' ? 'accent' : 'default'} onClick={() => setQaStatus(item.id, 'skip')}>Пропуск</UiButton>
                    </div>
                  </div>
                  <div style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>
                    <strong>Шаги:</strong> {item.steps}
                  </div>
                  <div style={{ fontSize: 11.2, color: 'var(--text-dim)' }}>
                    <strong>Ожидается:</strong> {item.expected}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {subTab === 'oss' && (
        <div style={{ padding: 14, display: 'flex', flexDirection: 'column', gap: 12 }}>
          <div style={{ fontSize: 12, fontWeight: 600 }}>Используемые Open Source компоненты</div>
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(230px, 1fr))', gap: 8 }}>
            {bundle.credits.map((c) => (
              <div
                key={c.name}
                style={{
                  padding: '10px 12px',
                  border: '1px solid var(--border)',
                  borderRadius: 'var(--radius)',
                  background: 'var(--bg-input)',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                }}
              >
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6 }}>
                  <strong style={{ fontSize: 12 }}>{c.name}</strong>
                  <UiBadge tone="accent">{c.license}</UiBadge>
                </div>
                <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>{c.role}</div>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: 4 }}>
                  <span style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>{c.author}</span>
                  <UiButton size="xs" onClick={() => void tauriBridge.openExternalUrl(c.url)}>
                    Сайт
                  </UiButton>
                </div>
              </div>
            ))}
          </div>

          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap', marginTop: 4 }}>
            <strong style={{ fontSize: 12 }}>История версий (CHANGELOG.md)</strong>
            <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
              <input
                type="text"
                className="argus-inp"
                style={{ width: 200, height: 24, fontSize: 11 }}
                value={ossSearch}
                onChange={(e) => setOssSearch(e.target.value)}
                placeholder="Фильтр по версии/слову…"
              />
              <UiButton
                size="xs"
                onClick={() => {
                  navigator.clipboard?.writeText(bundle.changelog).catch(() => undefined);
                  onToast('CHANGELOG скопирован');
                }}
              >
                Копировать
              </UiButton>
            </div>
          </div>
          <pre className="json-box mono" style={{ maxHeight: 280, fontSize: 10.8 }}>
            {filteredChangelog || 'История версий загружается…'}
          </pre>
        </div>
      )}
    </section>
  );
};

import { useState } from 'react';
import {
  CheckCircle2,
  Circle,
  Download,
  ExternalLink,
  FolderTree,
  Heart,
  Layers,
  Monitor,
  Palette,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
  Workflow,
} from 'lucide-react';

type PreviewTab = 'mockup' | 'simulator' | 'release' | 'workspace';

interface StageItem {
  id: number;
  name: string;
  done: boolean;
  summary: string;
}

const STAGES: StageItem[] = [
  {
    id: 0,
    name: 'Каркас, документация и CI',
    done: true,
    summary:
      'Корневые документы, Cargo Workspace (5 слоёв) и GitHub Actions (Windows x64 portable, macOS .app/.dmg, Android arm64 APK).',
  },
  {
    id: 1,
    name: 'Хранилище, портативность и базовый Fluent UI',
    done: true,
    summary:
      'UserData/, автомиграция, RO-fallback (?immutable=1), settings.json v2, SQLite WAL + VACUUM INTO, crash.log и Slint Fluent UI (ru/en).',
  },
  {
    id: 2,
    name: 'Интеграция с Windows OS',
    done: true,
    summary:
      'Single Instance (CreateMutexW + interprocess SHOW), tray-icon, автозапуск (3 режима + needs_repair), мультимонитор, WM_DROPFILES, DWM dark titlebar, приоритет.',
  },
  {
    id: 3,
    name: 'Движок TorrServer и управление раздачами',
    done: true,
    summary:
      'Локальный/удалённый MatriX, Basic Auth, Silo-детект, Watchdog, /settings sync, UDP LAN IP, буфер 1.2s, player.rs (13+ плееров).',
  },
  {
    id: 4,
    name: 'Правая панель деталей и каскад метаданных',
    done: true,
    summary:
      'Обзор (постер, кликабельные КП/IMDb, трейлер, источник, заметка SQLite), Файлы (кодеки, просмотр), Кадры (лайтбокс), Пиры и 5-уровневый бесключевой каскад.',
  },
  {
    id: 5,
    name: 'Поиск, RuTracker (HTTP + WebView) и История',
    done: true,
    summary:
      'RuTor, RuTracker (cp1251 + SOCKS5 + wry WebView2/WKWebView), 12 зеркал JacRed, Топы 24ч–Год, фильтр жанров и history.json до 200 записей.',
  },
  {
    id: 6,
    name: 'SecretStore, WebDAV и Workspace',
    done: true,
    summary:
      'DPAPI/Keychain/Keystore + Argon2/ChaCha20-Poly1305 (secrets.enc), WebDAV (Яндекс/Mail.ru/Custom, .sync.lock, revision merge, бэкапы), Split View 1–3, DetachedWindow.',
  },
  {
    id: 7,
    name: 'Диагностика, Live-профайлер и О программе',
    done: true,
    summary:
      'Автопроверка подсистем, анализатор узких мест, фильтр логов, Markdown-снимок без секретов, Live-профайлер, встроенный CHANGELOG.md и самообновление GitHub.',
  },
  {
    id: 8,
    name: 'Мини-пульт, AmneziaWG, Лайт-режим, Лан-мост, Самообновление и macOS aria2c',
    done: true,
    summary:
      'Ребрендинг AsrX v1.4.0: Режим Лайт с сидами и сортировкой, жанры, встроенный просмотр ссылок, самообновление Windows/macOS/Android, встроенный aria2c для macOS и «На ТВ» в обоих режимах.',
  },
];

const CRATES = [
  {
    name: 'torrserver-core',
    path: 'crates/core',
    os: '0% ОС',
    files: [
      'settings.rs',
      'genres.rs',
      'updates.rs',
      'search.rs',
      'metadata.rs',
      'downloads.rs',
      'vpn.rs',
      'playlists.rs',
      'sync.rs',
      'diagnostics.rs',
    ],
    role: 'Чистые модели, AppSettings v2 (LinkOpenMode, custom_title_mode), фильтр жанров, парсер SHA-256 и SemVer обновлений, логика Режима Лайт, AmneziaWG и умные плейлисты.',
  },
  {
    name: 'torrserver-platform',
    path: 'crates/platform',
    os: '100% ОС',
    files: [
      'capabilities.rs',
      'webview_win.rs',
      'webview_macos.rs',
      'android_bridge.rs',
      'tray.rs',
      'player.rs',
      'player_ipc.rs',
      'dpapi.rs',
      'paths.rs',
      'window_win.rs',
    ],
    role: 'Edge WebView2 (Windows), WKWebView через tao+wry (macOS), Android WebViewActivity + FileProvider APK-установщик, Win32 Tray/DPAPI, Keychain, IINA/MPV/VLC и Wake Lock.',
  },
  {
    name: 'torrserver-infra',
    path: 'crates/infra',
    os: '0% ОС',
    files: [
      'app_updater.rs',
      'updates.rs',
      'db.rs',
      'db_stage8.rs',
      'db_lampa.rs',
      'vpn_proxy.rs',
      'downloads/aria2.rs',
      'downloads/lan_bridge.rs',
      'metadata/cache.rs',
      'search/jacred.rs',
    ],
    role: 'Кроссплатформенный скачиватель и установщик релизов GitHub (SHA-256 + резервная копия), SQLite WAL, локальный SOCKS5h AmneziaWG, aria2c/MatriX, Умный LAN-мост :8091 и кеш жанров.',
  },
  {
    name: 'torrserver-ui',
    path: 'crates/ui',
    os: '0% ОС',
    files: [
      'main.slint',
      'stage67_state.slint',
      'search_filter_bar.slint',
      'search_view.slint',
      'downloads_view.slint',
      'download_item_card.slint',
      'about_update_card.slint',
      'appearance_card.slint',
      'details_overview_tab.slint',
      'search_inspector.slint',
    ],
    role: 'Декларативный Slint UI с новой иконкой AsrX, адаптивной вёрсткой 412px без обрезания, фильтром жанров, прогрессом OTA-обновления и скрытым селектором заголовка.',
  },
  {
    name: 'torrserver-app',
    path: 'crates/app',
    os: 'Bootstrap',
    files: [
      'main.rs',
      'lib.rs',
      'app_updater_bridge.rs',
      'link_opener.rs',
      'search_bridge.rs',
      'search_preview_bridge.rs',
      'details_bridge.rs',
      'simple_mode_bridge.rs',
      'viewmodel.rs',
    ],
    role: 'Точка входа AsrX v1.4.0 (AsrX.exe / AsrX.app / libtorrserver_app.so): подпроцесс --internal-webview на macOS, оркестрация самообновления, сидов Режима Лайт, жанров и кликабельных ссылок.',
  },
];

const V140_HIGHLIGHTS = [
  {
    title: 'Ребрендинг AsrX v1.4.0 и иконка',
    summary:
      'Единая айдентика AsrX (иконка, AsrX.exe, AsrX.app, AsrX-android.apk) с полным сохранением совместимости UserData/, com.torrserverui.app, Android Keystore и WebDAV-путей.',
    icon: Sparkles,
  },
  {
    title: 'Режим Лайт с сидами и сортировкой',
    summary:
      'Переименованный «Режим Лайт» по умолчанию поднимает вверх раздачи с максимальным числом сидов и отображает живой счётчик сидов/пиров на каждой карточке.',
    icon: SlidersHorizontal,
  },
  {
    title: 'Фильтр жанров и кликабельные ссылки',
    summary:
      'Быстрый фильтр по 10 жанрам в Поиске и кликабельные оценки КП, IMDb, Трейлер и источник трекера с выбором открытия: системный браузер или встроенное окно приложения.',
    icon: ExternalLink,
  },
  {
    title: 'Кроссплатформенное самообновление',
    summary:
      'Проверка релизов GitHub с проверкой SHA-256 (checksums.txt), превентивным полным бэкапом перед заменой, прогресс-баром, заменой бинарника/бандла и установкой APK через FileProvider.',
    icon: RefreshCw,
  },
  {
    title: 'macOS aria2c из коробки + инструкция',
    summary:
      'Сборка macOS автоматически упаковывает нативный aria2c со всеми dylib-зависимостями в AsrX.app и прикладывает понятную памятку снятия карантина Gatekeeper.',
    icon: Download,
  },
  {
    title: 'Отправка «На ТВ» в обоих режимах и фикс 412px',
    summary:
      'Кнопка отправки на Smart TV (DLNA/SSDP) доступна в Загрузках даже в Режиме Лайт, а фильтры мобильного Поиска 412×860 перенесены в аккуратный горизонтальный скролл без обрезания.',
import { useState } from 'react';
import {
  ArrowUpDown,
  CheckCircle2,
  ChevronDown,
  Circle,
  Clock,
  Download,
  ExternalLink,
  Eye,
  FileText,
  Filter,
  FolderTree,
  Heart,
  Layers,
  Maximize2,
  Monitor,
  MoreHorizontal,
  Palette,
  Play,
  RefreshCw,
  Search,
  SlidersHorizontal,
  Sparkles,
  Tv,
  Volume2,
  Workflow,
  X,
} from 'lucide-react';
import argusRefinedImg from './assets/images/argus_refined_list_ui_1797860400385.jpg';
import argusGridImg from './assets/images/argus_ui_mockup_1797860270811.jpg';

type PreviewTab = 'mockup' | 'simulator' | 'release' | 'workspace';
type MockupSubTab = 'render' | 'live' | 'before' | 'compare';

interface StageItem {
  id: number;
  name: string;
  done: boolean;
  summary: string;
}

const STAGES: StageItem[] = [
  {
    id: 0,
    name: 'Каркас, документация и CI',
    done: true,
    summary:
      'Корневые документы, Cargo Workspace (5 слоёв) и GitHub Actions (Windows x64 portable, macOS .app/.dmg, Android arm64 APK).',
  },
  {
    id: 1,
    name: 'Хранилище, портативность и базовый Fluent UI',
    done: true,
    summary:
      'UserData/, автомиграция, RO-fallback (?immutable=1), settings.json v2, SQLite WAL + VACUUM INTO, crash.log и Slint Fluent UI (ru/en).',
  },
  {
    id: 2,
    name: 'Интеграция с Windows OS',
    done: true,
    summary:
      'Single Instance (CreateMutexW + interprocess SHOW), tray-icon, автозапуск (3 режима + needs_repair), мультимонитор, WM_DROPFILES, DWM dark titlebar, приоритет.',
  },
  {
    id: 3,
    name: 'Движок TorrServer и управление раздачами',
    done: true,
    summary:
      'Локальный/удалённый MatriX, Basic Auth, Silo-детект, Watchdog, /settings sync, UDP LAN IP, буфер 1.2s, player.rs (13+ плееров).',
  },
  {
    id: 4,
    name: 'Правая панель деталей и каскад метаданных',
    done: true,
    summary:
      'Обзор (постер, кликабельные КП/IMDb, трейлер, источник, заметка SQLite), Файлы (кодеки, просмотр), Кадры (лайтбокс), Пиры и 5-уровневый бесключевой каскад.',
  },
  {
    id: 5,
    name: 'Поиск, RuTracker (HTTP + WebView) и История',
    done: true,
    summary:
      'RuTor, RuTracker (cp1251 + SOCKS5 + wry WebView2/WKWebView), 12 зеркал JacRed, Топы 24ч–Год, фильтр жанров и history.json до 200 записей.',
  },
  {
    id: 6,
    name: 'SecretStore, WebDAV и Workspace',
    done: true,
    summary:
      'DPAPI/Keychain/Keystore + Argon2/ChaCha20-Poly1305 (secrets.enc), WebDAV (Яндекс/Mail.ru/Custom, .sync.lock, revision merge, бэкапы), Split View 1–3, DetachedWindow.',
  },
  {
    id: 7,
    name: 'Диагностика, Live-профайлер и О программе',
    done: true,
    summary:
      'Автопроверка подсистем, анализатор узких мест, фильтр логов, Markdown-снимок без секретов, Live-профайлер, встроенный CHANGELOG.md и самообновление GitHub.',
  },
  {
    id: 8,
    name: 'Мини-пульт, AmneziaWG, Лайт-режим, Лан-мост, Самообновление и macOS aria2c',
    done: true,
    summary:
      'Ребрендинг AsrX v1.4.0: Режим Лайт с сидами и сортировкой, жанры, встроенный просмотр ссылок, самообновление Windows/macOS/Android, встроенный aria2c для macOS и «На ТВ» в обоих режимах.',
  },
];

const CRATES = [
  {
    name: 'torrserver-core',
    path: 'crates/core',
    os: '0% ОС',
    files: [
      'settings.rs',
      'genres.rs',
      'updates.rs',
      'search.rs',
      'metadata.rs',
      'downloads.rs',
      'vpn.rs',
      'playlists.rs',
      'sync.rs',
      'diagnostics.rs',
    ],
    role: 'Чистые модели, AppSettings v2 (LinkOpenMode, custom_title_mode), фильтр жанров, парсер SHA-256 и SemVer обновлений, логика Режима Лайт, AmneziaWG и умные плейлисты.',
  },
  {
    name: 'torrserver-platform',
    path: 'crates/platform',
    os: '100% ОС',
    files: [
      'capabilities.rs',
      'webview_win.rs',
      'webview_macos.rs',
      'android_bridge.rs',
      'tray.rs',
      'player.rs',
      'player_ipc.rs',
      'dpapi.rs',
      'paths.rs',
      'window_win.rs',
    ],
    role: 'Edge WebView2 (Windows), WKWebView через tao+wry (macOS), Android WebViewActivity + FileProvider APK-установщик, Win32 Tray/DPAPI, Keychain, IINA/MPV/VLC и Wake Lock.',
  },
  {
    name: 'torrserver-infra',
    path: 'crates/infra',
    os: '0% ОС',
    files: [
      'app_updater.rs',
      'updates.rs',
      'db.rs',
      'db_stage8.rs',
      'db_lampa.rs',
      'vpn_proxy.rs',
      'downloads/aria2.rs',
      'downloads/lan_bridge.rs',
      'metadata/cache.rs',
      'search/jacred.rs',
    ],
    role: 'Кроссплатформенный скачиватель и установщик релизов GitHub (SHA-256 + резервная копия), SQLite WAL, локальный SOCKS5h AmneziaWG, aria2c/MatriX, Умный LAN-мост :8091 и кеш жанров.',
  },
  {
    name: 'torrserver-ui',
    path: 'crates/ui',
    os: '0% ОС',
    files: [
      'main.slint',
      'stage67_state.slint',
      'search_filter_bar.slint',
      'search_view.slint',
      'downloads_view.slint',
      'download_item_card.slint',
      'about_update_card.slint',
      'appearance_card.slint',
      'details_overview_tab.slint',
      'search_inspector.slint',
    ],
    role: 'Декларативный Slint UI с новой иконкой AsrX, адаптивной вёрсткой 412px без обрезания, фильтром жанров, прогрессом OTA-обновления и скрытым селектором заголовка.',
  },
  {
    name: 'torrserver-app',
    path: 'crates/app',
    os: 'Bootstrap',
    files: [
      'main.rs',
      'lib.rs',
      'app_updater_bridge.rs',
      'link_opener.rs',
      'search_bridge.rs',
      'search_preview_bridge.rs',
      'details_bridge.rs',
      'simple_mode_bridge.rs',
      'viewmodel.rs',
    ],
    role: 'Точка входа AsrX v1.4.0 (AsrX.exe / AsrX.app / libtorrserver_app.so): подпроцесс --internal-webview на macOS, оркестрация самообновления, сидов Режима Лайт, жанров и кликабельных ссылок.',
  },
];

const V140_HIGHLIGHTS = [
  {
    title: 'Ребрендинг AsrX v1.4.0 и иконка',
    summary:
      'Единая айдентика AsrX (иконка, AsrX.exe, AsrX.app, AsrX-android.apk) с полным сохранением совместимости UserData/, com.torrserverui.app, Android Keystore и WebDAV-путей.',
    icon: Sparkles,
  },
  {
    title: 'Режим Лайт с сидами и сортировкой',
    summary:
      'Переименованный «Режим Лайт» по умолчанию поднимает вверх раздачи с максимальным числом сидов и отображает живой счётчик сидов/пиров на каждой карточке.',
    icon: SlidersHorizontal,
  },
  {
    title: 'Фильтр жанров и кликабельные ссылки',
    summary:
      'Быстрый фильтр по 10 жанрам в Поиске и кликабельные оценки КП, IMDb, Трейлер и источник трекера с выбором открытия: системный браузер или встроенное окно приложения.',
    icon: ExternalLink,
  },
  {
    title: 'Кроссплатформенное самообновление',
    summary:
      'Проверка релизов GitHub с проверкой SHA-256 (checksums.txt), превентивным полным бэкапом перед заменой, прогресс-баром, заменой бинарника/бандла и установкой APK через FileProvider.',
    icon: RefreshCw,
  },
  {
    title: 'macOS aria2c из коробки + инструкция',
    summary:
      'Сборка macOS автоматически упаковывает нативный aria2c со всеми dylib-зависимостями в AsrX.app и прикладывает понятную памятку снятия карантина Gatekeeper.',
    icon: Download,
  },
  {
    title: 'Отправка «На ТВ» в обоих режимах и фикс 412px',
    summary:
      'Кнопка отправки на Smart TV (DLNA/SSDP) доступна в Загрузках даже в Режиме Лайт, а фильтры мобильного Поиска 412×860 перенесены в аккуратный горизонтальный скролл без обрезания.',
    icon: Monitor,
  },
];

interface ReleaseItem {
  id: string;
  title: string;
  year: number;
  quality: string;
  source: string;
  size: string;
  kp: number;
  imdb: number;
  seeds: number;
  peers: number;
  date: string;
  posterBg: string;
  synopsis: string;
  audio: string[];
}

const SAMPLE_RELEASES: ReleaseItem[] = [
  {
    id: '1',
    title: 'Битва моторов (2026) WEB-DL 1080p от ExKinoRay',
    year: 2026,
    quality: '1080p',
    source: 'RuTor',
    size: '4.91 GB',
    kp: 8.2,
    imdb: 7.2,
    seeds: 1203,
    peers: 74,
    date: '11 Дек 26',
    posterBg: 'linear-gradient(135deg, #1E3A8A, #0F172A)',
    synopsis: 'Захватывающая история легендарного противостояния автомобильных гигантов на гоночном треке и в конструкторских бюро. Новейшие технологии и бескомпромиссная борьба пилотов.',
    audio: ['Русский (DDP 5.1, Дубляж)', 'Английский (Dolby Atmos, Original)'],
  },
  {
    id: '2',
    title: 'Сталин [S01] (2026) WEBRip 1080p от ExKinoRay',
    year: 2026,
    quality: '1080p',
    source: 'RuTor',
    size: '10.31 GB',
    kp: 6.4,
    imdb: 6.8,
    seeds: 1113,
    peers: 127,
    date: '05 Дек 26',
    posterBg: 'linear-gradient(135deg, #7F1D1D, #18181B)',
    synopsis: 'Масштабная историческая драма, раскрывающая малоизвестные страницы ключевых политических решений эпохи и личные дневники участников событий.',
    audio: ['Русский (Stereo, Лицензия)'],
  },
  {
    id: '3',
    title: 'Рокки — это я / I Play Rocky (2026) WEB-DL 1080p',
    year: 2026,
    quality: 'HDR 1080p',
    source: 'RuTracker',
    size: '10.22 GB',
    kp: 7.9,
    imdb: 8.2,
    seeds: 1010,
    peers: 297,
    date: '16 Дек 26',
    posterBg: 'linear-gradient(135deg, #78350F, #18181B)',
    synopsis: 'Биографическая драма о создании культового спортивного фильма и невероятном упорстве начинающего актера, отказавшегося продать сценарий без своего участия.',
    audio: ['Русский (DDP 5.1)', 'Английский (DTS-HD MA 5.1)'],
  },
  {
    id: '4',
    title: 'Девятая планета (2026) WEB-DL 1080p от ExKinoRay',
    year: 2026,
    quality: '1080p',
    source: 'RuTor',
    size: '5.51 GB',
    kp: 7.1,
    imdb: 7.4,
    seeds: 983,
    peers: 26,
    date: '19 Ноя 26',
    posterBg: 'linear-gradient(135deg, #065F46, #022C22)',
    synopsis: 'Научно-фантастическая экспедиция к дальним рубежам Солнечной системы обнаруживает гравитационную аномалию искусственного происхождения.',
    audio: ['Русский (Дубляж)', 'Английский (5.1)'],
  },
];

export default function App() {
  const [tab, setTab] = useState<PreviewTab>('mockup');
  const [mockupSubTab, setMockupSubTab] = useState<MockupSubTab>('render');
  const [selectedRelease, setSelectedRelease] = useState<ReleaseItem>(SAMPLE_RELEASES[0]);
  const [isInspectorOpen, setIsInspectorOpen] = useState(true);
  const [period, setPeriod] = useState<'24h' | 'week' | 'month' | 'year'>('24h');
  const [useAltGrid, setUseAltGrid] = useState(false);
  const [simTitleMode, setSimTitleMode] = useState<0 | 1 | 2>(0);
  const [versionClicks, setVersionClicks] = useState(0);

  const effectiveTitle =
    simTitleMode === 1
      ? 'Special for Elena Vasilievna Е.'
      : simTitleMode === 2
        ? 'Special for Masha'
        : 'AsrX';

  const handleVersionTap = () => {
    const next = versionClicks + 1;
    setVersionClicks(next);
    if (next >= 5) {
      setSimTitleMode((prev) => ((prev + 1) % 3) as 0 | 1 | 2);
      setVersionClicks(0);
    }
  };

  return (
    <div className="h-screen w-screen flex flex-col bg-[#121316] text-[#E5E7EB] overflow-hidden font-sans">
      {/* Global Top App Header */}
      <header className="h-12 px-4 flex items-center justify-between gap-4 bg-[#18191E] border-b border-[#282A32] shrink-0">
        <div className="flex items-center gap-3 min-w-0">
          <img
            src="/asrx-icon.png"
            alt="AsrX"
            className="w-7 h-7 rounded-md object-cover shrink-0 shadow-sm"
          />
          <span className="text-base font-semibold tracking-tight text-[#F3F4F6] whitespace-nowrap shrink-0 flex items-center gap-1.5">
            {effectiveTitle}
            {simTitleMode > 0 && <Heart className="w-3.5 h-3.5 text-[#FB7185] fill-[#FB7185]" />}
          </span>
          <button
            type="button"
            onClick={handleVersionTap}
            title="Нажмите 5 раз для переключения скрытого заголовка"
            className="text-xs font-mono tabular-nums text-[#8E95A5] hover:text-[#4CC2FF] transition-colors whitespace-nowrap shrink-0 cursor-pointer hidden sm:inline"
          >
            v1.5.0 · Argus Graphite
          </button>
        </div>

        <nav className="flex items-center gap-1 bg-[#121316] p-1 rounded-lg border border-[#282A32]">
          <button
            type="button"
            onClick={() => setTab('mockup')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              tab === 'mockup'
                ? 'bg-[#4CC2FF] text-[#0B0E14] font-semibold shadow-sm'
                : 'text-[#8E95A5] hover:text-[#F3F4F6]'
            }`}
          >
            <Palette className="w-3.5 h-3.5" />
            <span>✨ Макет Argus</span>
          </button>
          <button
            type="button"
            onClick={() => setTab('simulator')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              tab === 'simulator'
                ? 'bg-[#4CC2FF] text-[#0B0E14] font-semibold shadow-sm'
                : 'text-[#8E95A5] hover:text-[#F3F4F6]'
            }`}
          >
            <Monitor className="w-3.5 h-3.5" />
            <span>Компьютер / ТВ</span>
          </button>
          <button
            type="button"
            onClick={() => setTab('release')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              tab === 'release'
                ? 'bg-[#4CC2FF] text-[#0B0E14] font-semibold shadow-sm'
                : 'text-[#8E95A5] hover:text-[#F3F4F6]'
            }`}
          >
            <Sparkles className="w-3.5 h-3.5" />
            <span>Релиз v1.5.0</span>
          </button>
          <button
            type="button"
            onClick={() => setTab('workspace')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              tab === 'workspace'
                ? 'bg-[#4CC2FF] text-[#0B0E14] font-semibold shadow-sm'
                : 'text-[#8E95A5] hover:text-[#F3F4F6]'
            }`}
          >
            <Layers className="w-3.5 h-3.5" />
            <span>Архитектура</span>
          </button>
        </nav>

        <div className="hidden lg:flex items-center gap-2.5 text-xs text-[#8E95A5] whitespace-nowrap shrink-0">
          <span className="w-2 h-2 rounded-full bg-[#10B981] animate-pulse" />
          <span className="text-[#4CC2FF] font-medium">Argus Fluent 2</span>
          <span>· Win64 Portable</span>
        </div>
      </header>

      {tab === 'mockup' ? (
        <main className="flex-1 flex flex-col overflow-hidden bg-[#0D0E11]">
          {/* Mockup Mode Switcher Bar */}
          <div className="px-4 py-2.5 bg-[#16171D] border-b border-[#242630] flex flex-wrap items-center justify-between gap-3 shrink-0">
            <div className="flex items-center gap-2">
              <span className="text-xs font-semibold uppercase tracking-wider text-[#8E95A5]">Режим просмотра:</span>
              <div className="flex items-center gap-1 bg-[#0D0E11] p-1 rounded-lg border border-[#242630]">
                <button
                  type="button"
                  onClick={() => setMockupSubTab('render')}
                  className={`px-3 py-1 rounded text-xs font-medium transition-colors cursor-pointer flex items-center gap-1.5 ${
                    mockupSubTab === 'render'
                      ? 'bg-[#4CC2FF] text-black font-semibold shadow-sm'
                      : 'text-[#8E95A5] hover:text-white'
                  }`}
                >
                  <Eye className="w-3.5 h-3.5" />
                  <span>✨ 4K Рендер-макет</span>
                </button>
                <button
                  type="button"
                  onClick={() => setMockupSubTab('live')}
                  className={`px-3 py-1 rounded text-xs font-medium transition-colors cursor-pointer flex items-center gap-1.5 ${
                    mockupSubTab === 'live'
                      ? 'bg-[#4CC2FF] text-black font-semibold shadow-sm'
                      : 'text-[#8E95A5] hover:text-white'
                  }`}
                >
                  <Monitor className="w-3.5 h-3.5" />
                  <span>⚡ Живой интерфейс Argus</span>
                </button>
                <button
                  type="button"
                  onClick={() => setMockupSubTab('before')}
                  className={`px-3 py-1 rounded text-xs font-medium transition-colors cursor-pointer flex items-center gap-1.5 ${
                    mockupSubTab === 'before'
                      ? 'bg-[#4CC2FF] text-black font-semibold shadow-sm'
                      : 'text-[#8E95A5] hover:text-white'
                  }`}
                >
                  <span>📷 Скриншот (Как сейчас)</span>
                </button>
                <button
                  type="button"
                  onClick={() => setMockupSubTab('compare')}
                  className={`px-3 py-1 rounded text-xs font-medium transition-colors cursor-pointer flex items-center gap-1.5 ${
                    mockupSubTab === 'compare'
                      ? 'bg-[#4CC2FF] text-black font-semibold shadow-sm'
                      : 'text-[#8E95A5] hover:text-white'
                  }`}
                >
                  <span>⚖️ Сравнить рядом</span>
                </button>
              </div>
            </div>

            {mockupSubTab === 'render' && (
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setUseAltGrid(!useAltGrid)}
                  className="px-2.5 py-1 text-xs rounded border border-[#343845] bg-[#1E2028] hover:bg-[#282B36] text-[#D1D5DB] transition-colors cursor-pointer flex items-center gap-1"
                >
                  <span>{useAltGrid ? 'Показать список раздач' : 'Показать сетку постеров'}</span>
                </button>
                <a
                  href={useAltGrid ? argusGridImg : argusRefinedImg}
                  target="_blank"
                  rel="noreferrer"
                  className="px-2.5 py-1 text-xs rounded border border-[#343845] bg-[#1E2028] hover:bg-[#282B36] text-[#4CC2FF] transition-colors flex items-center gap-1"
                >
                  <Maximize2 className="w-3.5 h-3.5" />
                  <span>Открыть оригинал</span>
                </a>
              </div>
            )}
          </div>

          {/* Render Mode: High-Res 4K Image Mockup */}
          {mockupSubTab === 'render' && (
            <div className="flex-1 overflow-y-auto p-4 md:p-6">
              <div className="max-w-6xl mx-auto space-y-4">
                <div className="rounded-xl overflow-hidden border border-[#2E323D] bg-[#16171D] shadow-2xl">
                  <div className="px-4 py-2.5 bg-[#1C1E26] border-b border-[#2E323D] flex items-center justify-between text-xs text-[#8E95A5]">
                    <div className="flex items-center gap-2">
                      <span className="w-2.5 h-2.5 rounded-full bg-[#4CC2FF]" />
                      <span className="font-medium text-[#F3F4F6]">
                        {useAltGrid
                          ? 'Концепт Argus: Карточная сетка постеров'
                          : 'Концепт Argus: Компактный список релизов (Рекомендуемый для экрана «Поиск и Топ»)'}
                      </span>
                    </div>
                    <span className="font-mono text-[#4CC2FF]">Ultra-HD Visual Asset</span>
                  </div>
                  <div className="relative bg-[#0F1014] flex justify-center p-2">
                    <img
                      src={useAltGrid ? argusGridImg : argusRefinedImg}
                      alt="Argus Visual Mockup"
                      className="w-full h-auto max-h-[78vh] object-contain rounded-lg shadow-lg"
                    />
                  </div>
                </div>

                {/* Key Benefits Grid */}
                <div className="grid grid-cols-1 md:grid-cols-3 gap-3.5">
                  <div className="bg-[#181920] p-4 rounded-xl border border-[#282A34] space-y-1.5">
                    <div className="text-xs font-semibold text-[#4CC2FF] flex items-center gap-1.5">
                      <Filter className="w-3.5 h-3.5" />
                      <span>1. Единый тулбар фильтров</span>
                    </div>
                    <p className="text-xs text-[#9CA3AF] leading-relaxed">
                      Вместо 4 этажей из 30 разномастных кнопок — одна компактная строка (поиск + селекторы качества/трекеров/сортировки + сегмент периода). Освобождает 120 px полезного пространства.
                    </p>
                  </div>

                  <div className="bg-[#181920] p-4 rounded-xl border border-[#282A34] space-y-1.5">
                    <div className="text-xs font-semibold text-[#4CC2FF] flex items-center gap-1.5">
                      <Play className="w-3.5 h-3.5" />
                      <span>2. Фокус на действиях в строке</span>
                    </div>
                    <p className="text-xs text-[#9CA3AF] leading-relaxed">
                      Вместо 8 отдельных кнопок в каждой строке — блок из 4: большая кнопка «▶ Смотреть», кнопка «📺 ТВ», кнопка «⬇ Скачать» и меню «···» для остальных опций.
                    </p>
                  </div>

                  <div className="bg-[#181920] p-4 rounded-xl border border-[#282A34] space-y-1.5">
                    <div className="text-xs font-semibold text-[#4CC2FF] flex items-center gap-1.5">
                      <FileText className="w-3.5 h-3.5" />
                      <span>3. Чистый инспектор и верхний бар</span>
                    </div>
                    <p className="text-xs text-[#9CA3AF] leading-relaxed">
                      Верхние вкладки с акцентным 2px подчёркиванием вместо широкого левого меню, а правый инспектор показывает красивый арт, дорожки и файлы выбранного релиза.
                    </p>
                  </div>
                </div>
              </div>
            </div>
          )}

          {/* Live Interactive Argus Prototype */}
          {mockupSubTab === 'live' && (
            <div className="flex-1 flex flex-col overflow-hidden bg-[#121316]">
              {/* Argus Desktop Window Chrome */}
              <div className="h-10 px-4 bg-[#18191E] border-b border-[#262832] flex items-center justify-between shrink-0">
                {/* Brand & Tabs */}
                <div className="flex items-center gap-6">
                  <div className="flex items-center gap-2">
                    <div className="w-5 h-5 rounded bg-gradient-to-br from-[#4CC2FF] to-[#0284C7] flex items-center justify-center text-black font-black text-xs">
                      A
                    </div>
                    <span className="text-sm font-bold tracking-tight text-white">AsrX</span>
                  </div>

                  {/* Top Navigation Tabs in Argus Style */}
                  <div className="flex items-center gap-1">
                    {[
                      { id: 'search', label: 'Поиск и Топ', badge: null, active: true },
                      { id: 'torrents', label: 'Раздачи', badge: '153', active: false },
                      { id: 'downloads', label: 'Загрузки', badge: '5', active: false },
                      { id: 'music', label: 'Моя волна', badge: null, active: false },
                      { id: 'history', label: 'История', badge: null, active: false },
                      { id: 'diag', label: 'Диагностика', badge: null, active: false },
                      { id: 'settings', label: 'Настройки', badge: null, active: false },
                    ].map((tabItem) => (
                      <button
                        key={tabItem.id}
                        type="button"
                        className={`relative px-3 py-2 text-xs font-medium transition-colors cursor-pointer flex items-center gap-1.5 ${
                          tabItem.active
                            ? 'text-[#4CC2FF]'
                            : 'text-[#8E95A5] hover:text-[#D1D5DB]'
                        }`}
                      >
                        <span>{tabItem.label}</span>
                        {tabItem.badge && (
                          <span className="px-1.5 py-0.2 text-[10px] rounded-full bg-[#242630] text-[#9CA3AF] font-mono">
                            {tabItem.badge}
                          </span>
                        )}
                        {tabItem.active && (
                          <span className="absolute bottom-0 left-2 right-2 h-0.5 bg-[#4CC2FF] rounded-full shadow-[0_0_8px_#4CC2FF]" />
                        )}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Window System Buttons */}
                <div className="flex items-center gap-2 text-[#8E95A5]">
                  <span className="text-xs font-mono text-[#10B981] bg-[#10B981]/10 px-2 py-0.5 rounded">TorrServer :8090</span>
                  <div className="flex items-center gap-1 pl-2 border-l border-[#262832]">
                    <span className="w-3 h-3 rounded-full bg-[#242630] flex items-center justify-center text-[9px]">_</span>
                    <span className="w-3 h-3 rounded-full bg-[#242630] flex items-center justify-center text-[9px]">□</span>
                    <span className="w-3 h-3 rounded-full bg-[#242630] hover:bg-[#EF4444] hover:text-white flex items-center justify-center text-[9px]">✕</span>
                  </div>
                </div>
              </div>

              {/* Single Compact Argus Filter Toolbar (40px) */}
              <div className="h-12 px-4 bg-[#14151A] border-b border-[#242630] flex items-center justify-between gap-3 shrink-0">
                <div className="flex items-center gap-2 flex-1 max-w-xl">
                  {/* Search Bar */}
                  <div className="relative flex-1">
                    <Search className="w-4 h-4 absolute left-3 top-1/2 -translate-y-1/2 text-[#6B7280]" />
                    <input
                      type="text"
                      defaultValue=""
                      placeholder="Поиск фильмов, сериалов, музыки..."
                      className="w-full h-8 pl-9 pr-8 bg-[#1B1D24] border border-[#2D303B] rounded-md text-xs text-white placeholder-[#6B7280] focus:outline-none focus:border-[#4CC2FF]"
                    />
                  </div>

                  {/* Period Switcher in Argus segmented style */}
                  <div className="flex items-center bg-[#1B1D24] p-0.5 rounded-md border border-[#2D303B] shrink-0 text-xs">
                    {(['24h', 'week', 'month', 'year'] as const).map((p) => (
                      <button
                        key={p}
                        type="button"
                        onClick={() => setPeriod(p)}
                        className={`px-2.5 py-1 rounded text-[11px] font-medium transition-colors cursor-pointer ${
                          period === p
                            ? 'bg-[#4CC2FF] text-black font-semibold'
                            : 'text-[#8E95A5] hover:text-white'
                        }`}
                      >
                        {p === '24h' ? '24ч' : p === 'week' ? 'Неделя' : p === 'month' ? 'Месяц' : 'Год'}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Dropdown Filters (Replaces the 30+ button cloud) */}
                <div className="flex items-center gap-2 text-xs">
                  <button type="button" className="h-8 px-2.5 rounded-md bg-[#1B1D24] border border-[#2D303B] hover:border-[#3E4250] text-[#D1D5DB] flex items-center gap-1.5 transition-colors cursor-pointer">
                    <Filter className="w-3 h-3 text-[#4CC2FF]" />
                    <span>Качество: 1080p</span>
                    <ChevronDown className="w-3 h-3 text-[#6B7280]" />
                  </button>

                  <button type="button" className="h-8 px-2.5 rounded-md bg-[#1B1D24] border border-[#2D303B] hover:border-[#3E4250] text-[#D1D5DB] flex items-center gap-1.5 transition-colors cursor-pointer">
                    <span>Трекеры: Все</span>
                    <ChevronDown className="w-3 h-3 text-[#6B7280]" />
                  </button>

                  <button type="button" className="h-8 px-2.5 rounded-md bg-[#1B1D24] border border-[#2D303B] hover:border-[#3E4250] text-[#D1D5DB] flex items-center gap-1.5 transition-colors cursor-pointer">
                    <ArrowUpDown className="w-3 h-3 text-[#4CC2FF]" />
                    <span>По сидам</span>
                    <ChevronDown className="w-3 h-3 text-[#6B7280]" />
                  </button>

                  <button
                    type="button"
                    onClick={() => setIsInspectorOpen(!isInspectorOpen)}
                    title="Скрыть/показать инспектор деталей справа"
                    className={`h-8 px-2.5 rounded-md border text-xs flex items-center gap-1.5 transition-colors cursor-pointer ${
                      isInspectorOpen
                        ? 'bg-[#4CC2FF]/15 border-[#4CC2FF]/30 text-[#4CC2FF]'
                        : 'bg-[#1B1D24] border-[#2D303B] text-[#8E95A5]'
                    }`}
                  >
                    <FileText className="w-3.5 h-3.5" />
                    <span>Инспектор</span>
                  </button>
                </div>
              </div>

              {/* Main Content Area: Release Cards + Inspector */}
              <div className="flex-1 flex overflow-hidden">
                {/* Release List */}
                <div className="flex-1 overflow-y-auto p-4 space-y-2.5 bg-[#121316]">
                  <div className="text-[11px] font-mono text-[#8E95A5] pb-1 flex items-center justify-between">
                    <span>ТОП РАЗДАЧ ЗА 24 ЧАСА (96 РЕЛИЗОВ)</span>
                    <span className="text-[#4CC2FF]">Автосинхронизация включена</span>
                  </div>

                  {SAMPLE_RELEASES.map((item) => {
                    const isSelected = selectedRelease.id === item.id;
                    return (
                      <div
                        key={item.id}
                        onClick={() => setSelectedRelease(item)}
                        className={`p-3 rounded-lg border transition-all cursor-pointer flex flex-col sm:flex-row sm:items-center justify-between gap-3 ${
                          isSelected
                            ? 'bg-[#1C1E26] border-[#4CC2FF]/60 shadow-md ring-1 ring-[#4CC2FF]/20'
                            : 'bg-[#16171D] border-[#262832] hover:bg-[#1A1C23] hover:border-[#343845]'
                        }`}
                      >
                        {/* Left: Poster + Title + Meta */}
                        <div className="flex items-center gap-3 min-w-0">
                          <div
                            style={{ background: item.posterBg }}
                            className="w-12 h-16 rounded-md shrink-0 flex items-center justify-center text-[10px] font-bold text-white shadow"
                          >
                            {item.quality}
                          </div>

                          <div className="min-w-0 space-y-1">
                            <h3 className="text-sm font-semibold text-white truncate hover:text-[#4CC2FF] transition-colors">
                              {item.title}
                            </h3>
                            <div className="flex flex-wrap items-center gap-2 text-xs text-[#8E95A5]">
                              <span className="px-1.5 py-0.2 rounded bg-[#242630] text-[#93C5FD] font-mono text-[10px]">
                                {item.source}
                              </span>
                              <span className="text-[#FBBF24] font-semibold">КП {item.kp}</span>
                              <span className="text-[#60A5FA]">IMDb {item.imdb}</span>
                              <span>·</span>
                              <span className="font-mono">{item.size}</span>
                              <span>·</span>
                              <span className="text-[#10B981] font-mono">Сиды: {item.seeds}</span>
                              <span className="text-[#6B7280] font-mono">/ {item.peers}</span>
                            </div>
                          </div>
                        </div>

                        {/* Right: Argus 4-Action Strip */}
                        <div className="flex items-center gap-1.5 shrink-0 self-end sm:self-center">
                          <button
                            type="button"
                            title="Смотреть фильм локально в плеере"
                            className="h-8 px-3 rounded-md bg-[#4CC2FF] hover:bg-[#38BDF8] text-black font-semibold text-xs flex items-center gap-1.5 transition-colors shadow-sm cursor-pointer"
                          >
                            <Play className="w-3.5 h-3.5 fill-black" />
                            <span>Смотреть</span>
                          </button>
                          <button
                            type="button"
                            title="Транслировать на Smart TV"
                            className="h-8 px-2.5 rounded-md bg-[#242630] hover:bg-[#2F3240] text-[#D1D5DB] hover:text-white text-xs flex items-center gap-1 transition-colors cursor-pointer"
                          >
                            <Tv className="w-3.5 h-3.5 text-[#38BDF8]" />
                            <span className="hidden md:inline">На ТВ</span>
                          </button>
                          <button
                            type="button"
                            title="Скачать в офлайн"
                            className="h-8 px-2.5 rounded-md bg-[#242630] hover:bg-[#2F3240] text-[#D1D5DB] hover:text-white text-xs flex items-center gap-1 transition-colors cursor-pointer"
                          >
                            <Download className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            title="Дополнительные действия (Magnet, инфо, копировать)"
                            className="h-8 w-8 rounded-md bg-[#242630] hover:bg-[#2F3240] text-[#8E95A5] hover:text-white flex items-center justify-center transition-colors cursor-pointer"
                          >
                            <MoreHorizontal className="w-4 h-4" />
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>

                {/* Right Inspector Panel */}
                {isInspectorOpen && (
                  <aside className="w-80 md:w-96 bg-[#16171D] border-l border-[#242630] flex flex-col overflow-hidden shrink-0">
                    <div className="p-3 bg-[#1C1E26] border-b border-[#242630] flex items-center justify-between">
                      <span className="text-xs font-semibold uppercase tracking-wider text-[#8E95A5]">
                        Инспектор раздачи
                      </span>
                      <button
                        type="button"
                        onClick={() => setIsInspectorOpen(false)}
                        className="text-[#8E95A5] hover:text-white text-xs cursor-pointer"
                      >
                        <X className="w-4 h-4" />
                      </button>
                    </div>

                    <div className="flex-1 overflow-y-auto p-4 space-y-4">
                      {/* Backdrop header */}
                      <div
                        style={{ background: selectedRelease.posterBg }}
                        className="h-32 rounded-lg p-3 flex flex-col justify-end text-white shadow-inner relative overflow-hidden"
                      >
                        <div className="absolute top-2 right-2 bg-black/60 backdrop-blur-md px-2 py-0.5 rounded text-[10px] font-mono text-[#4CC2FF]">
                          {selectedRelease.quality}
                        </div>
                        <h4 className="font-bold text-sm leading-tight drop-shadow">
                          {selectedRelease.title}
                        </h4>
                        <div className="text-[11px] opacity-90 font-mono mt-0.5">
                          {selectedRelease.year} · {selectedRelease.source} · {selectedRelease.size}
                        </div>
                      </div>

                      {/* Ratings */}
                      <div className="grid grid-cols-2 gap-2">
                        <div className="bg-[#1C1E26] p-2.5 rounded-lg border border-[#282A34] text-center">
                          <div className="text-xs text-[#8E95A5]">Кинопоиск</div>
                          <div className="text-base font-bold text-[#FBBF24]">★ {selectedRelease.kp}</div>
                        </div>
                        <div className="bg-[#1C1E26] p-2.5 rounded-lg border border-[#282A34] text-center">
                          <div className="text-xs text-[#8E95A5]">IMDb</div>
                          <div className="text-base font-bold text-[#60A5FA]">★ {selectedRelease.imdb}</div>
                        </div>
                      </div>

                      {/* Synopsis */}
                      <div className="space-y-1.5">
                        <div className="text-xs font-semibold text-[#D1D5DB]">Описание:</div>
                        <p className="text-xs text-[#9CA3AF] leading-relaxed">
                          {selectedRelease.synopsis}
                        </p>
                      </div>

                      {/* Audio Tracks */}
                      <div className="space-y-1.5">
                        <div className="text-xs font-semibold text-[#D1D5DB] flex items-center gap-1.5">
                          <Volume2 className="w-3.5 h-3.5 text-[#4CC2FF]" />
                          <span>Аудиодорожки:</span>
                        </div>
                        <div className="space-y-1">
                          {selectedRelease.audio.map((track) => (
                            <div key={track} className="px-2 py-1 bg-[#1C1E26] rounded text-[11px] text-[#CBD5E1] border border-[#282A34] font-mono">
                              {track}
                            </div>
                          ))}
                        </div>
                      </div>

                      {/* Fast Action */}
                      <div className="pt-2">
                        <button
                          type="button"
                          className="w-full py-2 bg-[#4CC2FF] hover:bg-[#38BDF8] text-black font-semibold text-xs rounded-lg transition-colors flex items-center justify-center gap-2 cursor-pointer shadow"
                        >
                          <Play className="w-3.5 h-3.5 fill-black" />
                          <span>Запустить в TorrServer (1.2s)</span>
                        </button>
                      </div>
                    </div>
                  </aside>
                )}
              </div>

              {/* Minimal Argus Bottom Status Bar */}
              <div className="h-7 px-4 bg-[#14151A] border-t border-[#242630] flex items-center justify-between text-[11px] font-mono text-[#8E95A5] shrink-0">
                <div className="flex items-center gap-3">
                  <span className="flex items-center gap-1.5 text-[#10B981]">
                    <span className="w-2 h-2 rounded-full bg-[#10B981]" />
                    <span>TorrServer Online</span>
                  </span>
                  <span>·</span>
                  <span>librqbit v5.8 (Встроенный)</span>
                  <span>·</span>
                  <span className="text-[#4CC2FF]">↓ 18.4 MB/s</span>
                  <span>↑ 1.2 MB/s</span>
                </div>

                <div className="flex items-center gap-3">
                  <span>RAM 204 MB</span>
                  <span>·</span>
                  <span>CPU 0.2%</span>
                  <span>·</span>
                  <span>Ping 6 ms</span>
                  <span>·</span>
                  <span className="text-white font-semibold">ПК (Windows x64)</span>
                </div>
              </div>
            </div>
          )}

          {/* Before: Current Screenshot */}
          {mockupSubTab === 'before' && (
            <div className="flex-1 overflow-y-auto p-4 md:p-6">
              <div className="max-w-6xl mx-auto space-y-4">
                <div className="rounded-xl overflow-hidden border border-[#2E323D] bg-[#16171D] shadow-2xl">
                  <div className="px-4 py-2.5 bg-[#1C1E26] border-b border-[#2E323D] flex items-center justify-between text-xs text-[#8E95A5]">
                    <div className="flex items-center gap-2">
                      <span className="w-2.5 h-2.5 rounded-full bg-[#FB7185]" />
                      <span className="font-medium text-[#F3F4F6]">Текущий экран приложения (из вашего скриншота)</span>
                    </div>
                    <span className="font-mono text-[#FB7185]">Текущая версия</span>
                  </div>
                  <div className="relative bg-[#0F1014] flex justify-center p-2">
                    <img
                      src="/assets/aistudio/____________c2cfda39.png"
                      alt="Current UI Screenshot"
                      className="w-full h-auto max-h-[78vh] object-contain rounded-lg"
                    />
                  </div>
                </div>
              </div>
            </div>
          )}

          {/* Compare: Side-by-Side */}
          {mockupSubTab === 'compare' && (
            <div className="flex-1 overflow-y-auto p-4 md:p-6">
              <div className="max-w-7xl mx-auto space-y-4">
                <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
                  <div className="rounded-xl overflow-hidden border border-[#2E323D] bg-[#16171D]">
                    <div className="px-3 py-2 bg-[#1C1E26] border-b border-[#2E323D] text-xs font-semibold text-[#FB7185]">
                      Было: 4 ряда разнородных кнопок, 8 действий в карточке, громоздкий сайдбар
                    </div>
                    <img
                      src="/assets/aistudio/____________c2cfda39.png"
                      alt="Current UI"
                      className="w-full h-auto object-contain block"
                    />
                  </div>
                  <div className="rounded-xl overflow-hidden border border-[#2E323D] bg-[#16171D]">
                    <div className="px-3 py-2 bg-[#1C1E26] border-b border-[#2E323D] text-xs font-semibold text-[#4CC2FF]">
                      Стало (Argus): Единый 40px тулбар, 4 кнопки в карточке, стильный инспектор
                    </div>
                    <img
                      src={argusRefinedImg}
                      alt="New Argus UI"
                      className="w-full h-auto object-contain block"
                    />
                  </div>
                </div>
              </div>
            </div>
          )}
        </main>
      ) : tab === 'simulator' ? (
        <main className="flex-1 min-h-0 w-full">
          <iframe
            src="/assets/aistudio/torrserverui_full_interactive_simulator_windows_macos_android_18b641dc.html"
            title="AsrX — Interactive Windows / macOS / Android Simulator"
            className="w-full h-full border-0 block"
          />
        </main>
      ) : tab === 'release' ? (
        <main className="flex-1 overflow-y-auto p-6 bg-[#0D0E11]">
          <div className="max-w-5xl mx-auto space-y-6">
            <section className="rounded-lg bg-[#18191E] border border-[#282A32] p-5 flex flex-col md:flex-row md:items-center justify-between gap-4">
              <div className="space-y-1.5">
                <div className="text-xs font-mono tabular-nums text-[#4CC2FF]">
                  AsrX v1.5.0 · Argus Graphite Design
                </div>
                <h1 className="text-xl font-semibold text-[#F3F4F6]">
                  Ключевые изменения релиза v1.5.0
                </h1>
                <p className="text-sm text-[#8E95A5] max-w-2xl">
                  Портативный клиент TorrServer с нативным интерфейсом Slint, кроссплатформенным
                  самообновлением GitHub Releases, встроенным просмотром ссылок и готовым aria2c для
                  macOS Apple Silicon и Intel.
                </p>
              </div>
              <div className="text-xs font-mono tabular-nums text-[#8E95A5] space-y-1 shrink-0">
                <div>Windows: AsrX-windows-x64.exe</div>
                <div>macOS: AsrX-macos-arm64.zip / .dmg</div>
                <div>Android: AsrX-android.apk (150)</div>
              </div>
            </section>

            <section className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
              {V140_HIGHLIGHTS.map((item) => {
                const Icon = item.icon;
                return (
                  <div
                    key={item.title}
                    className="rounded-lg bg-[#18191E] border border-[#282A32] p-4 space-y-2"
                  >
                    <div className="flex items-center gap-2 text-[#4CC2FF]">
                      <Icon className="w-4 h-4 shrink-0" />
                      <h2 className="text-sm font-semibold text-[#F3F4F6]">{item.title}</h2>
                    </div>
                    <p className="text-xs text-[#8E95A5] leading-relaxed">{item.summary}</p>
                  </div>
                );
              })}
            </section>
          </div>
        </main>
      ) : (
        <main className="flex-1 overflow-y-auto p-6 bg-[#0D0E11]">
          <div className="max-w-5xl mx-auto space-y-6">
            <section className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <div className="rounded-lg bg-[#18191E] border border-[#282A32] p-4">
                <div className="flex items-center gap-2 text-xs text-[#8E95A5] mb-1">
                  <FolderTree className="w-4 h-4 text-[#4CC2FF]" />
                  <span>Cargo Workspace</span>
                </div>
                <div className="text-lg font-semibold tabular-nums">5 изолированных крейтов</div>
                <p className="text-xs text-[#8E95A5] mt-1 font-mono">
                  ui ← app → core, infra, platform
                </p>
              </div>

              <div className="rounded-lg bg-[#18191E] border border-[#282A32] p-4">
                <div className="flex items-center gap-2 text-xs text-[#8E95A5] mb-1">
                  <Workflow className="w-4 h-4 text-[#34D399]" />
                  <span>GitHub Actions CI/CD</span>
                </div>
                <div className="text-lg font-semibold">Win64 · macOS · Android</div>
                <p className="text-xs text-[#8E95A5] mt-1 font-mono">
                  SHA-256 checksums.txt · OTA Ready
                </p>
              </div>

              <div className="rounded-lg bg-[#18191E] border border-[#282A32] p-4">
                <div className="flex items-center gap-2 text-xs text-[#8E95A5] mb-1">
                  <CheckCircle2 className="w-4 h-4 text-[#34D399]" />
                  <span>Статус (HANDOFF.yaml)</span>
                </div>
                <div className="text-lg font-semibold tabular-nums">AsrX v1.5.0 готов</div>
                <p className="text-xs text-[#8E95A5] mt-1">
                  Все файлы .rs и .slint строго ≤ 500 строк, без заглушек.
                </p>
              </div>
            </section>

            <section className="space-y-3">
              <h2 className="text-sm font-semibold text-[#F3F4F6]">Слои Cargo Workspace</h2>
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                {CRATES.map((crate) => (
                  <div
                    key={crate.name}
                    className="rounded-lg bg-[#18191E] border border-[#282A32] p-4 space-y-2"
                  >
                    <div className="flex items-center justify-between text-xs font-mono">
                      <span className="text-sm font-semibold text-[#4CC2FF]">{crate.name}</span>
                      <span className="text-[#8E95A5]">
                        {crate.path} · {crate.os}
                      </span>
                    </div>
                    <p className="text-xs text-[#8E95A5] leading-relaxed">{crate.role}</p>
                    <div className="text-[11px] font-mono text-[#CBD5E1] pt-1 leading-relaxed">
                      {crate.files.join(' · ')}
                    </div>
                  </div>
                ))}
              </div>
            </section>

            <section className="space-y-3">
              <h2 className="text-sm font-semibold text-[#F3F4F6]">Этапы реализации</h2>
              <div className="rounded-lg bg-[#18191E] border border-[#282A32] divide-y divide-[#282A32]">
                {STAGES.map((stage) => (
                  <div key={stage.id} className="p-3.5 flex items-start gap-3">
                    {stage.done ? (
                      <CheckCircle2 className="w-4 h-4 text-[#34D399] shrink-0 mt-0.5" />
                    ) : (
                      <Circle className="w-4 h-4 text-[#6B7280] shrink-0 mt-0.5" />
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2 text-xs">
                        <span className="font-mono tabular-nums text-[#8E95A5]">
                          Этап {stage.id}
                        </span>
                        <span aria-hidden="true" className="text-[#4B5563]">
                          ·
                        </span>
                        <span className="font-semibold text-[#F3F4F6]">{stage.name}</span>
                      </div>
                      <p className="text-xs text-[#8E95A5] mt-0.5">{stage.summary}</p>
                    </div>
                  </div>
                ))}
              </div>
            </section>
          </div>
        </main>
      )}
    </div>
  );
}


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
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
  Workflow,
} from 'lucide-react';

type PreviewTab = 'simulator' | 'release' | 'workspace';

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

export default function App() {
  const [tab, setTab] = useState<PreviewTab>('simulator');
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
    <div className="h-screen w-screen flex flex-col bg-[#14171D] text-[#E5E7EB] overflow-hidden">
      <header className="h-12 px-5 flex items-center justify-between gap-8 bg-[#1A1F27] border-b border-[#2A313D] shrink-0">
        <div className="flex items-center gap-3 min-w-0">
          <img
            src="/asrx-icon.png"
            alt="AsrX"
            className="w-7 h-7 rounded-md object-cover shrink-0"
          />
          <span className="text-base font-semibold tracking-tight text-[#F3F4F6] whitespace-nowrap shrink-0 flex items-center gap-1.5">
            {effectiveTitle}
            {simTitleMode > 0 && <Heart className="w-3.5 h-3.5 text-[#FB7185] fill-[#FB7185]" />}
          </span>
          <button
            type="button"
            onClick={handleVersionTap}
            title="Нажмите 5 раз для переключения скрытого заголовка"
            className="text-xs font-mono tabular-nums text-[#9CA3AF] hover:text-[#60CDFF] transition-colors whitespace-nowrap shrink-0 cursor-pointer hidden sm:inline"
          >
            v1.4.0 · Rust + Slint
          </button>
        </div>

        <nav className="flex items-center gap-1 bg-[#14171D] p-1 rounded-lg border border-[#2A313D]">
          <button
            type="button"
            onClick={() => setTab('simulator')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              tab === 'simulator'
                ? 'bg-[#60CDFF] text-[#0B0E14]'
                : 'text-[#9CA3AF] hover:text-[#F3F4F6]'
            }`}
          >
            <Monitor className="w-3.5 h-3.5" />
            <span>Интерактивный UI</span>
          </button>
          <button
            type="button"
            onClick={() => setTab('release')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              tab === 'release'
                ? 'bg-[#60CDFF] text-[#0B0E14]'
                : 'text-[#9CA3AF] hover:text-[#F3F4F6]'
            }`}
          >
            <Sparkles className="w-3.5 h-3.5" />
            <span>Релиз v1.4.0</span>
          </button>
          <button
            type="button"
            onClick={() => setTab('workspace')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              tab === 'workspace'
                ? 'bg-[#60CDFF] text-[#0B0E14]'
                : 'text-[#9CA3AF] hover:text-[#F3F4F6]'
            }`}
          >
            <Layers className="w-3.5 h-3.5" />
            <span>Cargo Workspace</span>
          </button>
        </nav>

        <div className="hidden md:flex items-center gap-3 text-xs text-[#9CA3AF] whitespace-nowrap shrink-0">
          <span>Windows x64</span>
          <span aria-hidden="true">·</span>
          <span>macOS Universal</span>
          <span aria-hidden="true">·</span>
          <span>Android arm64</span>
        </div>
      </header>

      {tab === 'simulator' ? (
        <main className="flex-1 min-h-0 w-full">
          <iframe
            src="/assets/aistudio/torrserverui_full_interactive_simulator_windows_macos_android_18b641dc.html"
            title="AsrX — Interactive Windows / macOS / Android Simulator"
            className="w-full h-full border-0 block"
          />
        </main>
      ) : tab === 'release' ? (
        <main className="flex-1 overflow-y-auto p-6">
          <div className="max-w-5xl mx-auto space-y-6">
            <section className="rounded-lg bg-[#1A1F27] border border-[#2A313D] p-5 flex flex-col md:flex-row md:items-center justify-between gap-4">
              <div className="space-y-1.5">
                <div className="text-xs font-mono tabular-nums text-[#60CDFF]">
                  AsrX v1.4.0 · Совместимость данных v1.3.1 сохранена
                </div>
                <h1 className="text-xl font-semibold text-[#F3F4F6]">
                  Ключевые изменения релиза v1.4.0
                </h1>
                <p className="text-sm text-[#9CA3AF] max-w-2xl">
                  Портативный клиент TorrServer с нативным интерфейсом Slint, кроссплатформенным
                  самообновлением GitHub Releases, встроенным просмотром ссылок и готовым aria2c для
                  macOS Apple Silicon и Intel.
                </p>
              </div>
              <div className="text-xs font-mono tabular-nums text-[#9CA3AF] space-y-1 shrink-0">
                <div>Windows: AsrX-windows-x64.exe</div>
                <div>macOS: AsrX-macos-arm64.zip / .dmg</div>
                <div>Android: AsrX-android.apk (140)</div>
              </div>
            </section>

            <section className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
              {V140_HIGHLIGHTS.map((item) => {
                const Icon = item.icon;
                return (
                  <div
                    key={item.title}
                    className="rounded-lg bg-[#1A1F27] border border-[#2A313D] p-4 space-y-2"
                  >
                    <div className="flex items-center gap-2 text-[#60CDFF]">
                      <Icon className="w-4 h-4 shrink-0" />
                      <h2 className="text-sm font-semibold text-[#F3F4F6]">{item.title}</h2>
                    </div>
                    <p className="text-xs text-[#9CA3AF] leading-relaxed">{item.summary}</p>
                  </div>
                );
              })}
            </section>
          </div>
        </main>
      ) : (
        <main className="flex-1 overflow-y-auto p-6">
          <div className="max-w-5xl mx-auto space-y-6">
            <section className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <div className="rounded-lg bg-[#1A1F27] border border-[#2A313D] p-4">
                <div className="flex items-center gap-2 text-xs text-[#9CA3AF] mb-1">
                  <FolderTree className="w-4 h-4 text-[#60CDFF]" />
                  <span>Cargo Workspace</span>
                </div>
                <div className="text-lg font-semibold tabular-nums">5 изолированных крейтов</div>
                <p className="text-xs text-[#9CA3AF] mt-1 font-mono">
                  ui ← app → core, infra, platform
                </p>
              </div>

              <div className="rounded-lg bg-[#1A1F27] border border-[#2A313D] p-4">
                <div className="flex items-center gap-2 text-xs text-[#9CA3AF] mb-1">
                  <Workflow className="w-4 h-4 text-[#34D399]" />
                  <span>GitHub Actions CI/CD</span>
                </div>
                <div className="text-lg font-semibold">Win64 · macOS · Android</div>
                <p className="text-xs text-[#9CA3AF] mt-1 font-mono">
                  SHA-256 checksums.txt · OTA Ready
                </p>
              </div>

              <div className="rounded-lg bg-[#1A1F27] border border-[#2A313D] p-4">
                <div className="flex items-center gap-2 text-xs text-[#9CA3AF] mb-1">
                  <CheckCircle2 className="w-4 h-4 text-[#34D399]" />
                  <span>Статус (HANDOFF.yaml)</span>
                </div>
                <div className="text-lg font-semibold tabular-nums">AsrX v1.4.0 готов</div>
                <p className="text-xs text-[#9CA3AF] mt-1">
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
                    className="rounded-lg bg-[#1A1F27] border border-[#2A313D] p-4 space-y-2"
                  >
                    <div className="flex items-center justify-between text-xs font-mono">
                      <span className="text-sm font-semibold text-[#60CDFF]">{crate.name}</span>
                      <span className="text-[#9CA3AF]">
                        {crate.path} · {crate.os}
                      </span>
                    </div>
                    <p className="text-xs text-[#9CA3AF] leading-relaxed">{crate.role}</p>
                    <div className="text-[11px] font-mono text-[#CBD5E1] pt-1 leading-relaxed">
                      {crate.files.join(' · ')}
                    </div>
                  </div>
                ))}
              </div>
            </section>

            <section className="space-y-3">
              <h2 className="text-sm font-semibold text-[#F3F4F6]">Этапы реализации</h2>
              <div className="rounded-lg bg-[#1A1F27] border border-[#2A313D] divide-y divide-[#2A313D]">
                {STAGES.map((stage) => (
                  <div key={stage.id} className="p-3.5 flex items-start gap-3">
                    {stage.done ? (
                      <CheckCircle2 className="w-4 h-4 text-[#34D399] shrink-0 mt-0.5" />
                    ) : (
                      <Circle className="w-4 h-4 text-[#6B7280] shrink-0 mt-0.5" />
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2 text-xs">
                        <span className="font-mono tabular-nums text-[#9CA3AF]">
                          Этап {stage.id}
                        </span>
                        <span aria-hidden="true" className="text-[#4B5563]">
                          ·
                        </span>
                        <span className="font-semibold text-[#F3F4F6]">{stage.name}</span>
                      </div>
                      <p className="text-xs text-[#9CA3AF] mt-0.5">{stage.summary}</p>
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

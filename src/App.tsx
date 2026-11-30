import { useState } from 'react';
import { CheckCircle2, Circle, Layers, Monitor, FolderTree, Workflow } from 'lucide-react';

type PreviewTab = 'simulator' | 'workspace';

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
    summary: '9 корневых документов, Cargo Workspace (5 слоёв) и GitHub Actions (Windows x64 portable, +crt-static, 8MB stack).',
  },
  {
    id: 1,
    name: 'Хранилище, портативность и базовый Fluent UI',
    done: true,
    summary: 'UserData/, автомиграция, RO-fallback (?immutable=1), settings.json v2, SQLite WAL + VACUUM INTO, crash.log и Slint Fluent UI (ru/en).',
  },
  {
    id: 2,
    name: 'Интеграция с Windows OS',
    done: true,
    summary: 'Single Instance (CreateMutexW + interprocess SHOW), tray-icon, автозапуск (3 режима + needs_repair), мультимонитор, WM_DROPFILES, DWM dark titlebar, приоритет.',
  },
  {
    id: 3,
    name: 'Движок TorrServer и управление раздачами',
    done: true,
    summary: 'Локальный/удалённый MatriX, Basic Auth, Silo-детект, Watchdog 1.6s, /settings sync, UDP LAN IP, буфер 1.2s, player.rs (13+ плееров).',
  },
  {
    id: 4,
    name: 'Правая панель деталей и каскад метаданных',
    done: true,
    summary: 'Обзор (постер, KP/IMDb, заметка SQLite), Файлы (кодеки, просмотр, запуск file_id), Кадры (лайтбокс), Пиры (16-точечный live-график) и 5-уровневый каскад метаданных (TTL 7 дней).',
  },
  {
    id: 5,
    name: 'Поиск, RuTracker (HTTP + WebView2) и История',
    done: true,
    summary: 'RuTor, RuTracker (cp1251 + SOCKS5 + изолированное окно wry WebView2 с перехватом magnet и сбором cookies), JacRed, Топ 24ч с дедупликацией и history.json до 200 записей.',
  },
  {
    id: 6,
    name: 'SecretStore, WebDAV и Workspace',
    done: true,
    summary: 'DPAPI + Argon2/ChaCha20-Poly1305 (secrets.enc), WebDAV (Яндекс/Mail.ru/Custom, .sync.lock 120s, revision merge, конфликт БД, расписание бэкапов), пресеты Workspace, DetachedWindow и внешние модули.',
  },
  {
    id: 7,
    name: 'Диагностика, Live-профайлер и О программе',
    done: true,
    summary: 'Автопроверка 7 подсистем, фильтр логов, Markdown-снимок для ИИ без секретов, Live-профайлер (2s Win32 CPU/WS/Private/Handles/GDI/USER), crash.log, встроенный CHANGELOG.md и проверка обновлений GitHub.',
  },
  {
    id: 8,
    name: 'Мини-пульт, AmneziaWG, Плейлисты, Офлайн-загрузки и macOS/Android',
    done: true,
    summary: '5-строчный мини-пульт сайдбара + MobileHeader, быстрые кнопки ⬇/✓, встроенный AmneziaWG (socks5h:// + failover), умные плейлисты SQLite v2 + расширенный WebDAV + «Продолжить», офлайн-загрузки (MatriX Range/.part + On-Demand aria2c), Wake Lock, Менеджер хранилища, Wake-from-Sleep, PlatformCapabilities, macOS и горячие клавиши.',
  },
];

const CRATES = [
  {
    name: 'torrserver-core',
    path: 'crates/core',
    os: '0% ОС',
    files: ['settings.rs', 'models.rs', 'torrents_logic.rs', 'metadata.rs', 'search.rs', 'history.rs', 'sync.rs', 'vpn.rs', 'playlists.rs', 'diagnostics.rs', 'events.rs', 'modules.rs', 'i18n/{mod,ru,en}.rs'],
    role: 'Чистые модели, AppSettings v2 + revision merge, AmneziaWG (.conf/vpn:// + fail cache), умные плейлисты (JSON/M3U + следующая серия), офлайн-загрузки, метаданные, дедупликация поиска, история (200), AI Markdown и словарь ru/en.',
  },
  {
    name: 'torrserver-platform',
    path: 'crates/platform',
    os: '100% ОС',
    files: ['capabilities.rs', 'paths.rs', 'theme.rs', 'single_instance.rs', 'tray.rs', 'autostart.rs', 'window_win.rs', 'priority.rs', 'clipboard.rs', 'dialogs.rs', 'player.rs', 'webview_win.rs', 'dpapi.rs', 'profiler.rs'],
    role: 'PlatformCapabilities, Windows (DPAPI, трей, Wake Lock, Edge WebView2 --proxy-server, Win32 профайлер) + нативный macOS (Application Support, LaunchAgent, Keychain, IINA/MPV/VLC, Finder, caffeinate, chmod +x) + Android FG Service.',
  },
  {
    name: 'torrserver-infra',
    path: 'crates/infra',
    os: '0% ОС',
    files: ['storage.rs', 'settings_store.rs', 'db.rs', 'db_stage8.rs', 'vpn_proxy.rs', 'downloads/{mod,matrix_dl,aria2}.rs', 'secrets.rs', 'webdav.rs', 'updates.rs', 'torrserver/*.rs', 'metadata/*.rs', 'search/*.rs'],
    role: 'SQLite v2 (WAL + VACUUM INTO), AmneziaWG локальный SOCKS5h прокси, MatriX Range/.part + On-Demand aria2c (127.0.0.1 JSON-RPC + токен + 45с автосон), Менеджер хранилища, secrets.enc, WebDAV и TorrServer API.',
  },
  {
    name: 'torrserver-ui',
    path: 'crates/ui',
    os: '0% ОС',
    files: ['main.slint', 'stage8_state.slint', 'sidebar.slint', 'sidebar_console.slint', 'mobile_header.slint', 'playlists_bar.slint', 'downloads_view.slint', 'vpn_settings_card.slint', 'storage_downloads_card.slint', 'torrents_view.slint', 'details_inspector.slint'],
    role: '100% декларативный Slint UI: Fluent + адаптивные радиусы macOS, прокручиваемый сайдбар + 5-строчный мини-пульт, MobileHeader, умные плейлисты, Загрузки (Офлайн), AmneziaWG, Менеджер хранилища и горячие клавиши.',
  },
  {
    name: 'torrserver-app',
    path: 'crates/app',
    os: 'Bootstrap',
    files: ['main.rs', 'stage8_helpers.rs', 'vpn_{bridge,failover}.rs', 'playlists_{bridge,export}.rs', 'downloads_{state,ui,bridge,worker,aria2}.rs', 'engine_*.rs', 'torrent_actions.rs', 'details_*.rs', 'search_*.rs', 'webdav_sync.rs', 'viewmodel.rs'],
    role: 'Точка входа TorrServerUI.exe v1.1.0: Per-Monitor V2 manifest, стек 8 МБ, Watchdog + Wake-from-Sleep, AmneziaWG failover, умные плейлисты, офлайн-очередь MatriX/aria2c, расширенный WebDAV, 2s Live-профайлер и Slint ViewModel.',
  },
];

export default function App() {
  const [tab, setTab] = useState<PreviewTab>('simulator');

  return (
    <div className="h-screen w-screen flex flex-col bg-[#1C1C1C] text-[#F5F5F5] overflow-hidden">
      <header className="h-11 px-4 flex items-center justify-between bg-[#242424] border-b border-[#3A3A3A] shrink-0">
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="w-6 h-6 rounded bg-[#60CDFF] text-[#0B0E14] font-bold text-xs flex items-center justify-center shrink-0">
            TS
          </div>
          <span className="text-sm font-semibold tracking-tight truncate">TorrServerUI</span>
          <span className="text-[11px] font-mono text-[#A6A6A6] hidden sm:inline">
            Rust + Slint • v1.1.0 • Все этапы 0–8 завершены
          </span>
        </div>

        <nav className="flex items-center gap-1 bg-[#1C1C1C] p-0.5 rounded border border-[#3A3A3A]">
          <button
            type="button"
            onClick={() => setTab('simulator')}
            className={`px-3 py-1 rounded text-xs font-medium flex items-center gap-1.5 transition cursor-pointer ${
              tab === 'simulator'
                ? 'bg-[#60CDFF] text-[#0B0E14]'
                : 'text-[#A6A6A6] hover:text-[#F5F5F5]'
            }`}
          >
            <Monitor className="w-3.5 h-3.5" />
            <span>Интерактивный UI</span>
          </button>
          <button
            type="button"
            onClick={() => setTab('workspace')}
            className={`px-3 py-1 rounded text-xs font-medium flex items-center gap-1.5 transition cursor-pointer ${
              tab === 'workspace'
                ? 'bg-[#60CDFF] text-[#0B0E14]'
                : 'text-[#A6A6A6] hover:text-[#F5F5F5]'
            }`}
          >
            <Layers className="w-3.5 h-3.5" />
            <span>Cargo Workspace & План</span>
          </button>
        </nav>
      </header>

      {tab === 'simulator' ? (
        <main className="flex-1 min-h-0 w-full">
          <iframe
            src="/assets/aistudio/torrserverui_full_interactive_simulator_windows_macos_android_18b641dc.html"
            title="TorrServerUI — Interactive Windows / macOS / Android Simulator"
            className="w-full h-full border-0 block"
          />
        </main>
      ) : (
        <main className="flex-1 overflow-y-auto p-6">
          <div className="max-w-5xl mx-auto space-y-6">
            <section className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <div className="rounded-md bg-[#242424] border border-[#3A3A3A] p-4">
                <div className="flex items-center gap-2 text-xs text-[#A6A6A6] mb-1">
                  <FolderTree className="w-4 h-4 text-[#60CDFF]" />
                  <span>Cargo Workspace</span>
                </div>
                <div className="text-lg font-semibold">5 изолированных крейтов</div>
                <p className="text-xs text-[#A6A6A6] mt-1 font-mono">
                  ui ← app → core, infra, platform
                </p>
              </div>

              <div className="rounded-md bg-[#242424] border border-[#3A3A3A] p-4">
                <div className="flex items-center gap-2 text-xs text-[#A6A6A6] mb-1">
                  <Workflow className="w-4 h-4 text-[#6CCB5F]" />
                  <span>GitHub Actions CI/CD</span>
                </div>
                <div className="text-lg font-semibold">Windows x64 Portable</div>
                <p className="text-xs text-[#A6A6A6] mt-1 font-mono">
                  +crt-static • /STACK:8388608 • PerMonitorV2
                </p>
              </div>

              <div className="rounded-md bg-[#242424] border border-[#3A3A3A] p-4">
                <div className="flex items-center gap-2 text-xs text-[#A6A6A6] mb-1">
                  <CheckCircle2 className="w-4 h-4 text-[#6CCB5F]" />
                  <span>Текущий статус (HANDOFF.yaml)</span>
                </div>
                <div className="text-lg font-semibold">Релиз v1.1.0 готов</div>
                <p className="text-xs text-[#A6A6A6] mt-1">
                  Все этапы 0–8 выполнены; все файлы .rs и .slint строго до 500 строк.
                </p>
              </div>
            </section>

            <section className="space-y-3">
              <h2 className="text-sm font-semibold text-[#F5F5F5]">Слои Cargo Workspace</h2>
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                {CRATES.map((crate) => (
                  <div
                    key={crate.name}
                    className="rounded-md bg-[#242424] border border-[#3A3A3A] p-4 space-y-2"
                  >
                    <div className="flex items-center justify-between">
                      <span className="font-mono text-sm font-semibold text-[#60CDFF]">
                        {crate.name}
                      </span>
                      <span className="text-[11px] font-mono px-2 py-0.5 rounded bg-[#333333] text-[#A6A6A6]">
                        {crate.os}
                      </span>
                    </div>
                    <p className="text-xs text-[#A6A6A6] leading-relaxed">{crate.role}</p>
                    <div className="flex flex-wrap gap-1.5 pt-1">
                      {crate.files.map((file) => (
                        <span
                          key={file}
                          className="text-[11px] font-mono px-1.5 py-0.5 rounded bg-[#1C1C1C] border border-[#3A3A3A] text-[#F5F5F5]"
                        >
                          {file}
                        </span>
                      ))}
                    </div>
                  </div>
                ))}
              </div>
            </section>

            <section className="space-y-3">
              <h2 className="text-sm font-semibold text-[#F5F5F5]">План сборки (HANDOFF.yaml)</h2>
              <div className="rounded-md bg-[#242424] border border-[#3A3A3A] divide-y divide-[#3A3A3A]">
                {STAGES.map((stage) => (
                  <div key={stage.id} className="p-3.5 flex items-start gap-3">
                    {stage.done ? (
                      <CheckCircle2 className="w-4 h-4 text-[#6CCB5F] shrink-0 mt-0.5" />
                    ) : (
                      <Circle className="w-4 h-4 text-[#767676] shrink-0 mt-0.5" />
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="text-xs font-mono text-[#A6A6A6]">Этап {stage.id}</span>
                        <span className="text-xs font-semibold text-[#F5F5F5]">{stage.name}</span>
                        {stage.done && (
                          <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-[#6CCB5F]/15 text-[#6CCB5F]">
                            DONE
                          </span>
                        )}
                      </div>
                      <p className="text-xs text-[#A6A6A6] mt-0.5">{stage.summary}</p>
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

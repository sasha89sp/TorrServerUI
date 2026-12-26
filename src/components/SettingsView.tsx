import React, { Suspense, lazy, useEffect, useMemo, useRef, useState } from 'react';
import { parityBridge } from '../api/parityBridge';
import { getBrowserOpenMode, setBrowserOpenMode, tauriBridge, type BrowserOpenMode } from '../api/tauriBridge';
import { ARGUS_THEMES, SETTINGS_TABS } from '../data/argusCatalog';
import { searchSettingsIndex, type SettingsSearchHit } from '../data/settingsSearchIndex';
import { DEFAULT_BOTTOM_WIDGETS } from './BottomStatusBar';
import type {
  ActivityEvent,
  AppSettingsSplit,
  BottomStatusWidgetId,
  DesignConfig,
  DeviceProfileId,
  LayoutConfig,
  LiveTelemetry,
  SettingsTabId,
  ThemeId,
  ZoneId,
} from '../types/argus';
import type { ProfileSnapshotMeta } from '../types/stage3';
import { ArgusIcon } from './ArgusIcon';
import { IconStudioSection } from './IconStudioSection';
import { SettingsRightNav } from './settings/SettingsRightNav';
import { GaugeTile, MetricTile } from './workspace/TopStatusWidgets';
import { loadNotifications, subscribeNotifications } from '../utils/notificationStore';
import { UiBadge } from './primitives/UiBadge';
import { UiButton, UiSelect, UiSlider, UiSwitch } from './primitives/UiControl';
import { UiSettingsRow } from './primitives/UiSettingsRow';
import { UiSurface } from './primitives/UiSurface';

const AboutUpdatesPanel = lazy(() => import('./settings/AboutUpdatesPanel').then((m) => ({ default: m.AboutUpdatesPanel })));
const DiagnosticsPanel = lazy(() => import('./settings/DiagnosticsPanel').then((m) => ({ default: m.DiagnosticsPanel })));
const DownloadsLampaPanel = lazy(() => import('./settings/DownloadsLampaPanel').then((m) => ({ default: m.DownloadsLampaPanel })));
const LayoutConstructorPanel = lazy(() => import('./settings/LayoutConstructorPanel').then((m) => ({ default: m.LayoutConstructorPanel })));
const MatrixPlayersPanel = lazy(() => import('./settings/MatrixPlayersPanel').then((m) => ({ default: m.MatrixPlayersPanel })));
const MetadataSettingsPanel = lazy(() => import('./settings/MetadataSettingsPanel').then((m) => ({ default: m.MetadataSettingsPanel })));
const MusicSettingsPanel = lazy(() => import('./settings/MusicSettingsPanel').then((m) => ({ default: m.MusicSettingsPanel })));
const NotificationsPanel = lazy(() => import('./settings/NotificationsPanel').then((m) => ({ default: m.NotificationsPanel })));
const P2pSettingsPanel = lazy(() => import('./settings/P2pSettingsPanel').then((m) => ({ default: m.P2pSettingsPanel })));
const SearchSettingsPanel = lazy(() => import('./settings/SearchSettingsPanel').then((m) => ({ default: m.SearchSettingsPanel })));
const SidecarHubPanel = lazy(() => import('./settings/SidecarHubPanel').then((m) => ({ default: m.SidecarHubPanel })));
const StorageBackupPanel = lazy(() => import('./settings/StorageBackupPanel').then((m) => ({ default: m.StorageBackupPanel })));
const VpnTorSettingsPanel = lazy(() => import('./settings/VpnTorSettingsPanel').then((m) => ({ default: m.VpnTorSettingsPanel })));
const WebDavSyncPanel = lazy(() => import('./settings/WebDavSyncPanel').then((m) => ({ default: m.WebDavSyncPanel })));

interface SettingsViewProps {
  isTauri?: boolean;
  activeSubTab: SettingsTabId;
  onSelectSubTab: (id: SettingsTabId) => void;
  design: DesignConfig;
  layout: LayoutConfig;
  settings: AppSettingsSplit;
  events: ActivityEvent[];
  highlightTraceId?: string;
  onClearHighlightTraceId?: () => void;
  onUpdateDesign: (next: DesignConfig) => void;
  onUpdateLayout: (next: LayoutConfig) => void;
  onUpdateSettings: (next: AppSettingsSplit) => void;
  onSelectProfile?: (profile: DeviceProfileId) => void;
  onReplaySplash: () => void;
  onToast: (msg: string) => void;
  snapshotsMeta?: ProfileSnapshotMeta[];
  onOpenZoneModal?: (zone: ZoneId) => void;
  onSaveSnapshot?: () => Promise<void> | void;
  onRestoreSnapshotById?: (id: string, label: string) => Promise<void> | void;
  onDeleteSnapshotById?: (id: string, label: string) => Promise<void> | void;
  onRefreshSnapshots?: () => Promise<void> | void;
  onExportZip?: () => Promise<void> | void;
  onRevealUserData?: () => Promise<void> | void;
  onRescueReset?: () => void;
  onSetSidebarCollapsed?: (collapsed: boolean) => void;
  sessionShotCount?: number;
  onCopySessionScreenshot?: () => void;
  onCaptureScreenshot?: () => void;
  appVersion?: string;
  telemetry?: LiveTelemetry;
  runningSidecarsCount?: number;
}

const ICON_PRESETS = [
  { id: 'classic', label: 'Классика Argus', style: 'classic_blue' as const, mode: 'swarm' as const },
  { id: 'nobg', label: 'Без подложки', style: 'nobg_blue_x' as const, mode: 'swarm' as const },
  { id: 'scatter', label: 'Интерактивная россыпь', style: 'classic_blue' as const, mode: 'scatter_hover' as const },
  { id: 'tetris', label: 'Тетрис-старт', style: 'argus_dark' as const, mode: 'tetris' as const },
  { id: 'static', label: 'Строгая статика', style: 'nobg_white_x' as const, mode: 'off' as const },
];

export const SettingsView: React.FC<SettingsViewProps> = ({
  isTauri = false,
  activeSubTab,
  onSelectSubTab,
  design,
  layout,
  settings,
  events,
  highlightTraceId,
  onClearHighlightTraceId,
  onUpdateDesign,
  onUpdateLayout,
  onUpdateSettings,
  onSelectProfile,
  onReplaySplash,
  onToast,
  snapshotsMeta = [],
  onOpenZoneModal,
  onSaveSnapshot,
  onRestoreSnapshotById,
  onDeleteSnapshotById,
  onRefreshSnapshots,
  onExportZip,
  onRevealUserData,
  onRescueReset,
  onSetSidebarCollapsed,
  sessionShotCount = 0,
  onCopySessionScreenshot,
  onCaptureScreenshot,
  appVersion = '1.5.65',
  telemetry,
  runningSidecarsCount = 0,
}) => {
  const [query, setQuery] = useState('');
  const [searchMode, setSearchMode] = useState<'global' | 'tab'>('global');
  const [mobileNavOpen, setMobileNavOpen] = useState(false);
  const [pendingJump, setPendingJump] = useState<{
    tabId: SettingsTabId;
    title: string;
    group: string;
    query: string;
    nonce: number;
  } | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const scrollWrapRef = useRef<HTMLDivElement | null>(null);
  const OS_PREFS_KEY = 'asrx.os_prefs.v1';
  const loadOsPrefs = () => {
    try {
      const raw = localStorage.getItem(OS_PREFS_KEY);
      if (raw) return JSON.parse(raw) as Partial<{ aboveNormal: boolean; wakeLock: boolean; osNotif: boolean; lanRefreshWake: boolean }>;
    } catch { /* ignore */ }
    return {};
  };
  const [aboveNormal, setAboveNormal] = useState(() => loadOsPrefs().aboveNormal ?? true);
  const [wakeLock, setWakeLock] = useState(() => loadOsPrefs().wakeLock ?? false);
  const [osNotif, setOsNotif] = useState(() => loadOsPrefs().osNotif ?? true);
  const [lanRefreshWake, setLanRefreshWake] = useState(() => loadOsPrefs().lanRefreshWake ?? true);
  const [browserMode, setBrowserMode] = useState<BrowserOpenMode>(() => getBrowserOpenMode());
  const [unreadNotifications, setUnreadNotifications] = useState<number>(() =>
    loadNotifications().filter((n) => !n.read).length
  );

  useEffect(() => {
    return subscribeNotifications(() => {
      setUnreadNotifications(loadNotifications().filter((n) => !n.read).length);
    });
  }, []);

  const [engineRestoreMode, setEngineRestoreMode] = useState<'restore_last' | 'defaults'>('restore_last');
  const [rememberWindowState, setRememberWindowState] = useState(true);
  useEffect(() => {
    void parityBridge
      .getEngineRestoreMode()
      .then((m) => setEngineRestoreMode(m))
      .catch(() => undefined);
    void parityBridge
      .getWindowStateRemember()
      .then((r) => setRememberWindowState(r))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    try {
      localStorage.setItem(OS_PREFS_KEY, JSON.stringify({ aboveNormal, wakeLock, osNotif, lanRefreshWake }));
    } catch { /* ignore */ }
  }, [aboveNormal, wakeLock, osNotif, lanRefreshWake]);

  const bottomWidgets: BottomStatusWidgetId[] =
    layout.bottom_status_widgets && layout.bottom_status_widgets.length > 0
      ? layout.bottom_status_widgets
      : DEFAULT_BOTTOM_WIDGETS;
  const sbActivity = bottomWidgets.includes('activity');
  const sbTelemetry = bottomWidgets.includes('cpu_ram');
  const sbModes = bottomWidgets.includes('profile');
  const sbLite = layout.show_lite_in_statusbar !== false;
  const toggleBottomWidget = (id: BottomStatusWidgetId, enabled: boolean) => {
    const next = enabled
      ? bottomWidgets.includes(id)
        ? bottomWidgets
        : [...bottomWidgets, id]
      : bottomWidgets.filter((w) => w !== id);
    onUpdateLayout({ ...layout, bottom_status_widgets: next });
  };
  const setSbActivity = (v: boolean) => toggleBottomWidget('activity', v);
  const setSbTelemetry = (v: boolean) => toggleBottomWidget('cpu_ram', v);
  const setSbModes = (v: boolean) => toggleBottomWidget('profile', v);
  const setSbLite = (v: boolean) => onUpdateLayout({ ...layout, show_lite_in_statusbar: v });

  const capClass = design.capsules.enabled ? `set-cap-${design.capsules.style}` : 'set-cap-off';
  const patchPortable = <K extends keyof AppSettingsSplit['portable']>(key: K, val: AppSettingsSplit['portable'][K]) => {
    onUpdateSettings({ ...settings, portable: { ...settings.portable, [key]: val } });
  };
  const patchDec = <K extends keyof DesignConfig['decorators']>(key: K, val: DesignConfig['decorators'][K]) => {
    onUpdateDesign({ ...design, decorators: { ...design.decorators, [key]: val } });
  };

  const trimmedQuery = query.trim();
  const { hits: globalHits, countsByTab } = useMemo(() => searchSettingsIndex(trimmedQuery), [trimmedQuery]);
  const groupedHits = useMemo(() => {
    const groups = new Map<SettingsTabId, { tabLabel: string; tabIcon: string; items: SettingsSearchHit[] }>();
    for (const h of globalHits) {
      let bucket = groups.get(h.tabId);
      if (!bucket) {
        bucket = { tabLabel: h.tabLabel, tabIcon: h.tabIcon, items: [] };
        groups.set(h.tabId, bucket);
      }
      bucket.items.push(h);
    }
    return Array.from(groups.entries()).map(([tabId, data]) => ({ tabId, ...data }));
  }, [globalHits]);

  const showGlobalResults = Boolean(trimmedQuery) && searchMode === 'global';

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
      } else if (e.key === 'Escape' && document.activeElement === searchInputRef.current) {
        setQuery('');
        setSearchMode('global');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    const root = scrollWrapRef.current;
    if (!root) return;
    const rows = root.querySelectorAll<HTMLElement>('.set-row, .ui-set-row');
    if (showGlobalResults) {
      rows.forEach((el) => { el.style.display = ''; });
      return;
    }
    // When jumping from global search, keep all rows visible in the destination tab so the target is easy to inspect.
    const filterQ = pendingJump ? '' : trimmedQuery.toLowerCase().replace(/ё/g, 'е');
    rows.forEach((el) => {
      if (!filterQ) {
        el.style.display = '';
      } else {
        const text = (el.textContent || '').toLowerCase().replace(/ё/g, 'е');
        const terms = filterQ.split(/\s+/).filter(Boolean);
        el.style.display = terms.every((t) => text.includes(t)) ? '' : 'none';
      }
    });
  }, [trimmedQuery, activeSubTab, showGlobalResults, pendingJump]);

  useEffect(() => {
    if (!pendingJump || activeSubTab !== pendingJump.tabId || showGlobalResults) return;
    let cancelled = false;
    let attempts = 0;
    let flashTimer: number | undefined;
    let retryTimer: number | undefined;
    const norm = (s: string) => s.toLowerCase().replace(/ё/g, 'е').trim();
    const wantTitle = norm(pendingJump.title);
    const wantGroup = norm(pendingJump.group);
    const wantTerms = norm(`${pendingJump.query} ${pendingJump.title}`)
      .split(/\s+/)
      .filter((t) => t.length >= 2);

    const tryLocate = () => {
      if (cancelled) return;
      const root = scrollWrapRef.current;
      if (!root) return;
      const rows = Array.from(root.querySelectorAll<HTMLElement>('.set-row, .ui-set-row'));
      let bestEl: HTMLElement | null = null;
      let bestScore = 0;

      for (const el of rows) {
        const titleEl = el.querySelector<HTMLElement>('.set-title');
        const rTitle = norm(titleEl?.textContent || '');
        const rFull = norm(el.textContent || '');
        let sc = 0;
        if (rTitle && wantTitle && (rTitle.includes(wantTitle) || (rTitle.length >= 6 && wantTitle.includes(rTitle)))) {
          sc += 100;
        }
        for (const t of wantTerms) {
          if (rTitle.includes(t)) sc += 8;
          else if (rFull.includes(t)) sc += 3;
        }
        if (sc > bestScore) {
          bestScore = sc;
          bestEl = el;
        }
      }

      if (!bestEl || bestScore < 6) {
        const heads = Array.from(root.querySelectorAll<HTMLElement>('.set-group-head'));
        for (const hd of heads) {
          const hText = norm(hd.textContent || '');
          if (wantGroup && (hText.includes(wantGroup) || wantTerms.some((t) => hText.includes(t)))) {
            bestEl = hd.closest('section') ?? hd;
            break;
          }
        }
      }

      if (bestEl) {
        bestEl.scrollIntoView({ behavior: 'smooth', block: 'center' });
        bestEl.classList.remove('set-row-flash');
        void bestEl.offsetWidth;
        bestEl.classList.add('set-row-flash');
        const flashed = bestEl;
        flashTimer = window.setTimeout(() => flashed.classList.remove('set-row-flash'), 2300);
        return;
      }

      if (attempts < 10) {
        attempts += 1;
        retryTimer = window.setTimeout(tryLocate, 90);
      }
    };

    retryTimer = window.setTimeout(tryLocate, 60);
    return () => {
      cancelled = true;
      if (retryTimer !== undefined) window.clearTimeout(retryTimer);
      if (flashTimer !== undefined) window.clearTimeout(flashTimer);
    };
  }, [pendingJump, activeSubTab, showGlobalResults]);

  const handleJumpToHit = (hit: SettingsSearchHit) => {
    setSearchMode('tab');
    setPendingJump({
      tabId: hit.tabId,
      title: hit.title,
      group: hit.group,
      query: trimmedQuery,
      nonce: Date.now(),
    });
    onSelectSubTab(hit.tabId);
  };

  const activeTabMeta = SETTINGS_TABS.find((t) => t.id === activeSubTab);
  const netLabel = telemetry
    ? telemetry.awg_mode === 'on'
      ? 'AWG · Вкл'
      : telemetry.tor_on
        ? 'Tor · Вкл'
        : telemetry.awg_mode === 'auto'
          ? 'Авто'
          : 'Прямое'
    : 'Авто';
  const netTone = telemetry?.awg_mode === 'on' || telemetry?.tor_on ? 'emerald' : 'default';
  const tileBtnStyle: React.CSSProperties = {
    background: 'transparent',
    border: 'none',
    padding: 0,
    cursor: 'pointer',
    textAlign: 'left',
    flexShrink: 0,
  };

  return (
    <div className="settings-shell">
      {/* CENTER COLUMN: Thin info strip -> 62px status bar -> settings content */}
      <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
        {/* 1. Thin top info line */}
        <div
          style={{
            minHeight: 30,
            padding: '4px 12px',
            background: 'var(--bg-chrome)',
            borderBottom: '1px solid var(--border-soft)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
            flexShrink: 0,
            fontSize: 11.4,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
            <strong style={{ color: 'var(--text)', fontSize: 12 }}>Настройки</strong>
            <span style={{ color: 'var(--text-dim)' }}>→</span>
            <span style={{ color: 'var(--accent)', fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {activeTabMeta?.label ?? activeSubTab}
            </span>
            <span style={{ color: 'var(--text-dim)', fontSize: 10.8, whiteSpace: 'nowrap' }}>
              · Единый табличный стандарт
            </span>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexShrink: 0 }}>
            {trimmedQuery && (
              <span className="tnum" style={{ color: 'var(--accent)', fontWeight: 600, fontSize: 11 }}>
                Найдено: {globalHits.length}
              </span>
            )}
            <span className="mono tnum" style={{ color: 'var(--text-dim)', fontSize: 10.8 }}>
              Portable · v{appVersion}
            </span>
            <button
              type="button"
              className="argus-btn xs settings-mobile-nav-btn"
              onClick={() => setMobileNavOpen((v) => !v)}
            >
              Разделы ▾
            </button>
          </div>
        </div>

        {/* 2. Unified 62px Status Bar (.z4-bar) */}
        <div
          className="z4-bar"
          style={{
            height: 62,
            minHeight: 62,
            padding: '5px 10px',
            gap: 6,
            alignItems: 'center',
            overflowX: 'auto',
            overflowY: 'hidden',
          }}
        >
          <button
            type="button"
            style={tileBtnStyle}
            onClick={() => {
              setPendingJump(null);
              onSelectSubTab('system');
            }}
            title="Перейти к Sidecar Hub (Система)"
          >
            <GaugeTile
              label="Сайдкары"
              value={`${runningSidecarsCount} / 11`}
              pct={(runningSidecarsCount / 11) * 100}
              color="var(--emerald)"
            />
          </button>
          <button
            type="button"
            style={tileBtnStyle}
            onClick={() => {
              setPendingJump(null);
              onSelectSubTab('vpn');
            }}
            title="Перейти к VPN / Tor"
          >
            <MetricTile label="Сеть" value={netLabel} tone={netTone} />
          </button>
          <button
            type="button"
            style={tileBtnStyle}
            onClick={() => {
              setPendingJump(null);
              onSelectSubTab('webdav');
            }}
            title="Перейти к WebDAV синхронизации"
          >
            <MetricTile label="WebDAV" value={`rev. ${telemetry?.webdav_rev ?? 0}`} />
          </button>
          <button
            type="button"
            style={tileBtnStyle}
            onClick={() => {
              setPendingJump(null);
              onSelectSubTab('notifications');
            }}
            title="Открыть журнал уведомлений"
          >
            <MetricTile
              label="Уведомления"
              value={unreadNotifications > 0 ? `${unreadNotifications} новых` : 'Нет новых'}
              tone={unreadNotifications > 0 ? 'amber' : 'default'}
            />
          </button>
          <button
            type="button"
            style={tileBtnStyle}
            onClick={() => {
              setPendingJump(null);
              onSelectSubTab('diagnostics');
            }}
            title="Открыть Диагностику и Реальный монитор"
          >
            <MetricTile
              label="CPU / RAM"
              value={`${Math.round(telemetry?.cpu_pct ?? 0)}% · ${Math.round(telemetry?.ram_mb ?? 0)} МБ`}
            />
          </button>
          <MetricTile label="Раздел" value={activeTabMeta?.label ?? '—'} tone="accent" />
          <div style={{ flex: 1, minWidth: 8 }} />
          <button
            type="button"
            onClick={() => {
              setPendingJump(null);
              onSelectSubTab('diagnostics');
            }}
            style={{
              background: 'none',
              border: 'none',
              color: 'var(--text-dim)',
              fontSize: 10.8,
              cursor: 'pointer',
              whiteSpace: 'nowrap',
              fontFamily: 'inherit',
            }}
          >
            ● Диагностика ↗
          </button>
        </div>

        {/* 3. Main Settings Content */}
        <div ref={scrollWrapRef} style={{ flex: 1, display: 'flex', flexDirection: 'column', minHeight: 0 }}>
          <UiSurface className={`settings-scroll ${capClass}`} gridMode={design.grid.mode}>
      {trimmedQuery && !showGlobalResults && (
        <div className="set-search-banner">
          <span>
            Поиск «<strong>{trimmedQuery}</strong>»: найдено <strong>{globalHits.length}</strong> в{' '}
            {groupedHits.length} {groupedHits.length === 1 ? 'разделе' : 'разделах'}
          </span>
          <div style={{ display: 'flex', gap: 6 }}>
            <UiButton size="xs" variant="accent" onClick={() => setSearchMode('global')}>
              ← Все результаты ({globalHits.length})
            </UiButton>
            <UiButton
              size="xs"
              onClick={() => {
                setQuery('');
                setPendingJump(null);
                setSearchMode('global');
              }}
            >
              Сбросить
            </UiButton>
          </div>
        </div>
      )}

      {showGlobalResults ? (
        <div className="set-search-results">
          <div className="set-search-banner">
            <span>
              Глобальный поиск по всем {SETTINGS_TABS.length} разделам: «<strong>{trimmedQuery}</strong>» ·{' '}
              <strong>{globalHits.length}</strong> совпад.
            </span>
            <div style={{ display: 'flex', gap: 6 }}>
              <UiButton size="xs" onClick={() => setSearchMode('tab')}>
                Фильтр только в «{SETTINGS_TABS.find((t) => t.id === activeSubTab)?.label ?? 'разделе'}»
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => {
                  setQuery('');
                  setPendingJump(null);
                }}
              >
                Очистить
              </UiButton>
            </div>
          </div>

          {groupedHits.length === 0 ? (
            <section className="set-group">
              <div style={{ padding: '20px 16px', fontSize: 12.2, color: 'var(--text-muted)', textAlign: 'center' }}>
                По запросу «{trimmedQuery}» параметры не найдены. Попробуйте другие слова (например: DLNA, Samsung, Philips, VPN, Tor, WebDAV, ОЗУ, плеер).
              </div>
            </section>
          ) : (
            groupedHits.map((grp) => (
              <section key={grp.tabId} className="set-group">
                <div className="set-group-head">
                  <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
                    <ArgusIcon name={grp.tabIcon} size={13} />
                    <span>{grp.tabLabel}</span>
                    <UiBadge tone="accent">{grp.items.length}</UiBadge>
                  </div>
                  <UiButton
                    size="xs"
                    onClick={() => {
                      setPendingJump(null);
                      setSearchMode('tab');
                      onSelectSubTab(grp.tabId);
                    }}
                  >
                    Открыть раздел →
                  </UiButton>
                </div>
                {grp.items.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className="set-search-item"
                    onClick={() => handleJumpToHit(item)}
                  >
                    <div className="set-search-item-main">
                      <span className="set-search-item-title">{item.title}</span>
                      <span className="set-search-item-sub">
                        {item.group} · {item.subtitle}
                      </span>
                    </div>
                    <div className="set-search-item-meta">
                      <UiBadge>{item.tabLabel}</UiBadge>
                      <span className="set-search-jump">Перейти →</span>
                    </div>
                  </button>
                ))}
              </section>
            ))
          )}
        </div>
      ) : (
      <Suspense fallback={<div style={{ padding: 18, color: 'var(--text-muted)', fontSize: 12 }}>Загрузка раздела…</div>}>
        {activeSubTab === 'appearance' && (
          <>
            <section className="set-group">
              <div className="set-group-head">
                <span>Язык и внешний вид</span>
              </div>
              <UiSettingsRow
                icon="globe"
                title="Язык интерфейса"
                subtitle="Основной язык интерфейса (полный перевод EN в разработке)"
                statusNode={
                  <UiBadge tone={settings.portable.language === 'en' ? 'amber' : 'default'}>
                    {settings.portable.language === 'ru' ? 'Только RU' : 'EN (скоро)'}
                  </UiBadge>
                }
                controlNode={
                  <UiSelect
                    value={settings.portable.language}
                    options={[{ value: 'ru', label: 'Русский (RU)' }, { value: 'en', label: 'English (скоро)' }]}
                    onChange={(v) => {
                      patchPortable('language', v as 'ru' | 'en');
                      if (v === 'en') {
                        onToast('Английский перевод интерфейса ещё в разработке — пока отображается RU');
                      }
                    }}
                  />
                }
              />
              <UiSettingsRow
                icon="sparkles"
                title="Тема оформления"
                subtitle="6 встроенных цветовых палитр"
                statusNode={<UiBadge tone="accent">Палитра</UiBadge>}
                controlNode={
                  <UiSelect
                    value={design.theme}
                    options={Object.values(ARGUS_THEMES).map((t) => ({ value: t.id, label: t.name }))}
                    onChange={(v) => onUpdateDesign({ ...design, theme: v as ThemeId })}
                  />
                }
              />
              <UiSettingsRow
                icon="bolt"
                title="Режим Лайт (минимум ОЗУ и эффектов)"
                subtitle="Отключает тяжёлые фоны, свечения и анимации для слабых ПК/ТВ"
                statusNode={<UiBadge tone={layout.active_device_profile === 'lite' ? 'amber' : 'default'}>{layout.active_device_profile === 'lite' ? 'Лайт' : 'Стандарт'}</UiBadge>}
                controlNode={
                  <UiSwitch
                    checked={layout.active_device_profile === 'lite'}
                    onChange={(v) => {
                      if (onSelectProfile) {
                        onSelectProfile(v ? 'lite' : 'desktop');
                      } else {
                        onUpdateLayout({ ...layout, active_device_profile: v ? 'lite' : 'desktop' });
                      }
                    }}
                    label="Лайт"
                  />
                }
              />
              <UiSettingsRow
                icon="layout"
                title="Положение навигации"
                subtitle="Боковое меню слева или верхняя полоса"
                statusNode={<UiBadge>{layout.nav_position === 'left' ? 'Слева' : 'Сверху'}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={layout.nav_position}
                    options={[{ value: 'left', label: 'Сбоку (Зона 1)' }, { value: 'top', label: 'Сверху' }]}
                    onChange={(v) => onUpdateLayout({ ...layout, nav_position: v as 'left' | 'top' })}
                  />
                }
              />
              <UiSettingsRow
                icon="sliders"
                title="Размер шрифта"
                subtitle="Глобальный масштаб интерфейса (10–22 px)"
                statusNode={<UiBadge tone="default">Масштаб</UiBadge>}
                controlNode={
                  <UiSlider value={design.sizes.font_px} min={10} max={22} unit="px" onChange={(v) => onUpdateDesign({ ...design, sizes: { ...design.sizes, font_px: v } })} />
                }
              />
              <UiSettingsRow
                icon="wrench"
                title="Панель разработчика"
                subtitle="Верхняя полоса конструктора, ширины окна и стресс-теста (Ctrl+Shift+D)"
                statusNode={
                  <UiBadge tone={(layout.show_dev_toolbar ?? !isTauri) ? 'accent' : 'default'}>
                    {(layout.show_dev_toolbar ?? !isTauri) ? 'Видна' : 'Скрыта'}
                  </UiBadge>
                }
                controlNode={
                  <UiSwitch
                    checked={layout.show_dev_toolbar ?? !isTauri}
                    onChange={(v) => {
                      onUpdateLayout({ ...layout, show_dev_toolbar: v });
                      onToast(v ? 'Панель разработчика показана' : 'Панель разработчика скрыта');
                    }}
                    label="Вкл"
                  />
                }
              />
            </section>

            <section className="set-group">
              <div className="set-group-head"><span>Декораторы таблиц</span></div>
              <UiSettingsRow
                icon="sparkles"
                title="Оттенок по постеру"
                subtitle="Мягкая подсветка инспектора в цвет обложки (Ambient Poster Tint)"
                statusNode={<UiBadge tone={design.decorators.ambient_poster_tint ? 'emerald' : 'default'}>{design.decorators.ambient_poster_tint ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.ambient_poster_tint} onChange={(v) => patchDec('ambient_poster_tint', v)} label="Вкл" />}
              />
              <UiSettingsRow
                icon="activity"
                title="Пульсация активной строки"
                subtitle="Плавная подсветка активных загрузок и стримов (Active Row Pulse)"
                statusNode={<UiBadge tone={design.decorators.active_row_pulse ? 'emerald' : 'default'}>{design.decorators.active_row_pulse ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.active_row_pulse} onChange={(v) => patchDec('active_row_pulse', v)} label="Вкл" />}
              />
              <UiSettingsRow
                icon="bolt"
                title="Мини-графики скорости"
                subtitle="Компактные спарклайны скорости внутри ячеек таблицы (Cell Sparklines)"
                statusNode={<UiBadge tone={design.decorators.cell_sparklines ? 'emerald' : 'default'}>{design.decorators.cell_sparklines ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.cell_sparklines} onChange={(v) => patchDec('cell_sparklines', v)} label="Вкл" />}
              />
              <UiSettingsRow
                icon="gear"
                title="Скрыть кнопки «⚙» в зонах"
                subtitle="Режим чистого экрана без шестерёнок конструктора"
                statusNode={<UiBadge tone={design.hide_gear_buttons ? 'amber' : 'default'}>{design.hide_gear_buttons ? 'Скрыты' : 'Видны'}</UiBadge>}
                controlNode={<UiSwitch checked={design.hide_gear_buttons} onChange={(v) => onUpdateDesign({ ...design, hide_gear_buttons: v })} label="Вкл" />}
              />
              <UiSettingsRow
                icon="zap"
                title="Тепловая подсветка"
                subtitle="Цветовой градиент сидов, пиров и задержек в мс (Heatmaps)"
                statusNode={<UiBadge tone={design.decorators.heatmaps ? 'emerald' : 'default'}>{design.decorators.heatmaps ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.heatmaps} onChange={(v) => patchDec('heatmaps', v)} label="Вкл" />}
              />
              <UiSettingsRow
                icon="minus"
                title="Линия прогресса 2 px"
                subtitle="Тонкая полоса загрузки внизу строки таблицы"
                statusNode={<UiBadge tone={design.decorators.progress_underline ? 'emerald' : 'default'}>{design.decorators.progress_underline ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.progress_underline} onChange={(v) => patchDec('progress_underline', v)} label="Вкл" />}
              />
            </section>
          </>
        )}

        {activeSubTab === 'animations' && (
          <>
            <IconStudioSection design={design} onChangeIcon={(icon_system) => onUpdateDesign({ ...design, icon_system })} onToast={onToast} />
            <section className="set-group">
              <div className="set-group-head"><span>Пресеты иконки и анимации интерфейса</span></div>
              <UiSettingsRow
                icon="layers"
                title="5 пресетов иконки AsrX"
                subtitle="Быстрое переключение стиля и поведения монолитной иконки"
                statusNode={<UiBadge tone="accent">5 пресетов</UiBadge>}
                wide
                controlNode={
                  <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
                    {ICON_PRESETS.map((p) => (
                      <UiButton
                        key={p.id}
                        size="xs"
                        onClick={() => {
                          onUpdateDesign({
                            ...design,
                            icon_system: {
                              ...design.icon_system,
                              header: {
                                ...design.icon_system.header,
                                style: p.style,
                                idle_mode: p.mode === 'scatter_hover' ? 'scatter_hover' : 'static',
                              },
                              splash: {
                                ...design.icon_system.splash,
                                style: p.style,
                                mode: p.mode === 'scatter_hover' ? 'swarm' : p.mode,
                              },
                              os_icon: {
                                ...design.icon_system.os_icon,
                                taskbar_style: p.style,
                                tray_style: p.style,
                              },
                            },
                          });
                          void tauriBridge.applyOsIcon(
                            p.style,
                            p.style,
                            design.icon_system.grid_size,
                            design.icon_system.seam_opacity_pct
                          );
                          onToast(`Применён пресет иконки: ${p.label}`);
                        }}
                      >
                        {p.label}
                      </UiButton>
                    ))}
                  </div>
                }
              />
              <UiSettingsRow
                icon="sparkles"
                title="Уровень движения"
                subtitle="Плавность переходов и эффектов"
                statusNode={<UiBadge>{design.decorators.motion_level}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={design.decorators.motion_level}
                    options={[{ value: 'off', label: 'Выключено' }, { value: 'subtle', label: 'Сдержанный' }, { value: 'fluent', label: 'Fluent' }]}
                    onChange={(v) => patchDec('motion_level', v as DesignConfig['decorators']['motion_level'])}
                  />
                }
              />
              <UiSettingsRow
                icon="play"
                title="Повторить заставку запуска"
                subtitle="Проверка Splash-экрана и сборки кубиков"
                statusNode={<UiBadge tone="accent">Splash</UiBadge>}
                controlNode={<UiButton variant="primary" onClick={onReplaySplash}>▶ Показать заставку</UiButton>}
              />
            </section>
            <section className="set-group">
              <div className="set-group-head"><span>Видимость элементов статус-бара</span></div>
              <UiSettingsRow icon="activity" title="Индикатор действий" subtitle="Активные фоновые задачи в нижней полосе" statusNode={<UiBadge tone={sbActivity ? 'emerald' : 'default'}>{sbActivity ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbActivity} onChange={setSbActivity} label="Вкл" />} />
              <UiSettingsRow icon="monitor" title="Телеметрия CPU / RAM / Ping" subtitle="Живые метрики процесса и движка MatriX" statusNode={<UiBadge tone={sbTelemetry ? 'emerald' : 'default'}>{sbTelemetry ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbTelemetry} onChange={setSbTelemetry} label="Вкл" />} />
              <UiSettingsRow icon="layout" title="Переключатель режимов (ПК / Планш. / ТВ)" subtitle="Быстрая смена профиля раскладки" statusNode={<UiBadge tone={sbModes ? 'emerald' : 'default'}>{sbModes ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbModes} onChange={setSbModes} label="Вкл" />} />
              <UiSettingsRow icon="bolt" title="Кнопка «Простой (Лайт) режим»" subtitle="Переключение облегчённого режима в статус-баре" statusNode={<UiBadge tone={sbLite ? 'emerald' : 'default'}>{sbLite ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbLite} onChange={setSbLite} label="Вкл" />} />
            </section>
          </>
        )}

        {activeSubTab === 'notifications' && <NotificationsPanel onToast={onToast} />}

        {activeSubTab === 'diagnostics' && (
          <DiagnosticsPanel
            events={events}
            highlightTraceId={highlightTraceId}
            onClearHighlightTraceId={onClearHighlightTraceId}
            sessionShotCount={sessionShotCount}
            onCopySessionScreenshot={onCopySessionScreenshot}
            onCaptureScreenshot={onCaptureScreenshot}
            onToast={onToast}
          />
        )}
        {activeSubTab === 'about' && <AboutUpdatesPanel design={design} onToast={onToast} />}

        {activeSubTab === 'system' && (
          <>
            <SidecarHubPanel onToast={onToast} />
            <section className="set-group">
              <div className="set-group-head"><span>Система и ОС</span></div>
              <UiSettingsRow
                icon="bolt"
                title="Автозапуск Windows (HKCU\...\Run)"
                subtitle="Запись в реестре текущего пользователя (без прав администратора)"
                statusNode={<UiBadge tone={settings.portable.autostart === 'off' ? 'default' : 'emerald'}>{settings.portable.autostart}</UiBadge>}
                controlNode={
                  <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                    <UiSelect
                      value={settings.portable.autostart}
                      options={[
                        { value: 'off', label: 'Выключен' },
                        { value: 'normal', label: 'Обычный запуск' },
                        { value: 'minimized', label: 'Свёрнуто в трей' },
                      ]}
                      onChange={(v) => {
                        const mode = v as AppSettingsSplit['portable']['autostart'];
                        patchPortable('autostart', mode);
                        if (tauriBridge.isTauri()) {
                          void parityBridge
                            .setWindowsAutostart(mode)
                            .then(() => onToast(`Автозапуск Windows обновлён: ${mode}`))
                            .catch((err) =>
                              onToast(`Ошибка автозапуска: ${err instanceof Error ? err.message : String(err)}`)
                            );
                        }
                      }}
                    />
                    <UiButton
                      size="xs"
                      onClick={() => {
                        if (tauriBridge.isTauri()) {
                          void parityBridge
                            .setWindowsAutostart(settings.portable.autostart)
                            .then(() => onToast('Автозапуск Windows проверен и обновлён'))
                            .catch((err) =>
                              onToast(`Ошибка автозапуска: ${err instanceof Error ? err.message : String(err)}`)
                            );
                          return;
                        }
                        onToast('Ярлык автозапуска .lnk проверен и обновлён');
                      }}
                    >
                      Исправить
                    </UiButton>
                  </div>
                }
              />
              <UiSettingsRow
                icon="refresh"
                title="Запуск движков при открытии"
                subtitle="Восстанавливать все движки и мосты, работавшие перед закрытием, или использовать флаги по умолчанию"
                statusNode={
                  <UiBadge tone={engineRestoreMode === 'restore_last' ? 'emerald' : 'default'}>
                    {engineRestoreMode === 'restore_last' ? 'Как до закрытия' : 'По умолчанию'}
                  </UiBadge>
                }
                controlNode={
                  <UiSelect
                    value={engineRestoreMode}
                    options={[
                      { value: 'restore_last', label: 'Восстанавливать перед закрытием' },
                      { value: 'defaults', label: 'По умолчанию' },
                    ]}
                    onChange={(v) => {
                      const next = v === 'defaults' ? 'defaults' : 'restore_last';
                      setEngineRestoreMode(next);
                      void parityBridge
                        .setEngineRestoreMode(next)
                        .then(() =>
                          onToast(
                            next === 'restore_last'
                              ? 'Движки будут восстанавливаться как перед закрытием'
                              : 'Движки будут запускаться по умолчанию'
                          )
                        )
                        .catch((err) =>
                          onToast(`Ошибка сохранения режима: ${err instanceof Error ? err.message : String(err)}`)
                        );
                    }}
                  />
                }
              />
              <UiSettingsRow
                icon="layout"
                title="Запоминать размер и положение окна"
                subtitle="Сохраняет размер, позицию и развёрнутый вид окна в UserData/window_state.json"
                statusNode={
                  <UiBadge tone={rememberWindowState ? 'emerald' : 'default'}>
                    {rememberWindowState ? 'Вкл' : '1280×800'}
                  </UiBadge>
                }
                controlNode={
                  <UiSwitch
                    checked={rememberWindowState}
                    label="Вкл"
                    onChange={(v) => {
                      setRememberWindowState(v);
                      void parityBridge
                        .setWindowStateRemember(v)
                        .then(() =>
                          onToast(
                            v
                              ? 'Размер и положение окна будут запоминаться'
                              : 'При запуске окно всегда будет открываться 1280×800 по центру'
                          )
                        )
                        .catch((err) =>
                          onToast(`Ошибка сохранения: ${err instanceof Error ? err.message : String(err)}`)
                        );
                    }}
                  />
                }
              />
              <UiSettingsRow icon="zap" title="Приоритет процесса ABOVE_NORMAL" subtitle="Снижает заикания видеопотока при нагрузке на CPU" statusNode={<UiBadge tone={aboveNormal ? 'emerald' : 'default'}>{aboveNormal ? 'ABOVE_NORMAL' : 'NORMAL'}</UiBadge>} controlNode={<UiSwitch checked={aboveNormal} onChange={setAboveNormal} label="Вкл" />} />
              <UiSettingsRow icon="refresh" title="Обновлять LAN IP после пробуждения" subtitle="Перепривязывает адреса Lampa и MatriX после сна" statusNode={<UiBadge tone={lanRefreshWake ? 'emerald' : 'default'}>{lanRefreshWake ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={lanRefreshWake} onChange={setLanRefreshWake} label="Вкл" />} />
              <UiSettingsRow icon="shield" title="Wake Lock (не усыплять ПК)" subtitle="Удерживает систему во время загрузок и стримов" statusNode={<UiBadge tone={wakeLock ? 'amber' : 'default'}>{wakeLock ? 'Активен' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={wakeLock} onChange={setWakeLock} label="Вкл" />} />
              <UiSettingsRow icon="info" title="Системные уведомления ОС" subtitle="Уведомления о завершении загрузок и новых ЛС P2P" statusNode={<UiBadge tone={osNotif ? 'emerald' : 'default'}>{osNotif ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={osNotif} onChange={setOsNotif} label="Вкл" />} />
              <UiSettingsRow icon="monitor" title="Сворачивать в трей при закрытии" subtitle="Оставляет раздачи и службы активными" statusNode={<UiBadge tone={settings.portable.minimize_to_tray ? 'emerald' : 'default'}>{settings.portable.minimize_to_tray ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={settings.portable.minimize_to_tray} onChange={(v) => patchPortable('minimize_to_tray', v)} label="Вкл" />} />
              <UiSettingsRow
                icon="play"
                title="Режим видеоплеера"
                subtitle="Встроенный libmpv или внешний .exe"
                statusNode={<UiBadge tone="accent">{settings.portable.player_mode}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={settings.portable.player_mode}
                    options={[
                      { value: 'embedded_mpv', label: 'Встроенный libmpv' },
                      { value: 'external_exe', label: 'Внешний (.exe)' },
                      { value: 'system_default', label: 'Системный' },
                    ]}
                    onChange={(v) => patchPortable('player_mode', v as AppSettingsSplit['portable']['player_mode'])}
                  />
                }
              />
              <UiSettingsRow
                icon="globe"
                title="Открытие ссылок и трейлеров"
                subtitle="Где открывать трейлеры, MatriX Web и веб-страницы"
                statusNode={<UiBadge tone={browserMode === 'internal' ? 'emerald' : 'default'}>{browserMode === 'internal' ? 'Встроенный' : 'Внешний'}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={browserMode}
                    options={[
                      { value: 'internal', label: 'Встроенный браузер (WebView)' },
                      { value: 'external', label: 'Внешний браузер (Chrome / ОС)' },
                    ]}
                    onChange={(v) => {
                      const next = v === 'external' ? 'external' : 'internal';
                      setBrowserMode(next);
                      setBrowserOpenMode(next);
                      onToast(
                        next === 'internal'
                          ? 'Ссылки и трейлеры теперь открываются во встроенном браузере AsrX'
                          : 'Ссылки и трейлеры теперь открываются во внешнем браузере'
                      );
                    }}
                  />
                }
              />
              <UiSettingsRow icon="bolt" title="Режим Эко" subtitle="Снижение фоновой активности CPU и сети" statusNode={<UiBadge tone={settings.portable.eco_mode ? 'amber' : 'default'}>{settings.portable.eco_mode ? 'Эко' : 'Стандарт'}</UiBadge>} controlNode={<UiSwitch checked={settings.portable.eco_mode} onChange={(v) => patchPortable('eco_mode', v)} label="Эко" />} />
            </section>
          </>
        )}

        {activeSubTab === 'layout' && (
          <LayoutConstructorPanel
            design={design}
            layout={layout}
            snapshotsMeta={snapshotsMeta}
            onUpdateLayout={onUpdateLayout}
            onOpenZoneModal={onOpenZoneModal ?? (() => undefined)}
            onOpenSettingsSubTab={onSelectSubTab}
            onSaveSnapshot={onSaveSnapshot ?? (() => undefined)}
            onRestoreSnapshotById={onRestoreSnapshotById ?? (() => undefined)}
            onDeleteSnapshotById={onDeleteSnapshotById ?? (() => undefined)}
            onRefreshSnapshots={onRefreshSnapshots ?? (() => undefined)}
            onExportZip={onExportZip ?? (() => undefined)}
            onRevealUserData={onRevealUserData ?? (() => undefined)}
            onRescueReset={onRescueReset ?? (() => undefined)}
            onSetSidebarCollapsed={onSetSidebarCollapsed}
            onToast={onToast}
          />
        )}

        {activeSubTab === 'matrix' && (
          <MatrixPlayersPanel
            onUrlChange={(url) => onUpdateSettings({ ...settings, device_local: { ...settings.device_local, torrserver_url: url } })}
            onToast={onToast}
          />
        )}
        {activeSubTab === 'webdav' && <WebDavSyncPanel onToast={onToast} />}
        {activeSubTab === 'storage' && <StorageBackupPanel userdataPath={settings.device_local.userdata_path} onToast={onToast} />}
        {activeSubTab === 'search_cfg' && <SearchSettingsPanel onToast={onToast} />}
        {activeSubTab === 'metadata' && <MetadataSettingsPanel onToast={onToast} />}
        {activeSubTab === 'downloads' && <DownloadsLampaPanel onToast={onToast} />}
        {activeSubTab === 'vpn' && <VpnTorSettingsPanel onToast={onToast} />}
        {activeSubTab === 'music' && <MusicSettingsPanel onToast={onToast} />}
        {activeSubTab === 'p2p' && <P2pSettingsPanel onToast={onToast} />}
      </Suspense>
      )}
      </UiSurface>
      </div>
      </div>

      {/* RIGHT FULL-HEIGHT MENU: Search + Capsules at top -> all 16 sections below */}
      <SettingsRightNav
        activeSubTab={activeSubTab}
        showGlobalResults={showGlobalResults}
        query={query}
        trimmedQuery={trimmedQuery}
        totalHits={globalHits.length}
        countsByTab={countsByTab}
        unreadNotifications={unreadNotifications}
        capsulesEnabled={design.capsules.enabled}
        searchInputRef={searchInputRef}
        mobileOpen={mobileNavOpen}
        onCloseMobile={() => setMobileNavOpen(false)}
        onChangeQuery={(val) => {
          setQuery(val);
          setPendingJump(null);
          setSearchMode('global');
        }}
        onClearQuery={() => {
          setQuery('');
          setPendingJump(null);
          setSearchMode('global');
          searchInputRef.current?.focus();
        }}
        onToggleCapsules={() =>
          onUpdateDesign({ ...design, capsules: { ...design.capsules, enabled: !design.capsules.enabled } })
        }
        onSelectSubTab={(id) => {
          setPendingJump(null);
          if (trimmedQuery) setSearchMode('tab');
          onSelectSubTab(id);
        }}
      />
    </div>
  );
};

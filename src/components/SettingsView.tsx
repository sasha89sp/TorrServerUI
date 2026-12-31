import React, { Suspense, lazy, useEffect, useRef, useState } from 'react';
import { modulesBridge } from '../api/modulesBridge';
import { parityBridge } from '../api/parityBridge';
import { getBrowserOpenMode, setBrowserOpenMode, tauriBridge, type BrowserOpenMode } from '../api/tauriBridge';
import { DEFAULT_PLAYER_SETTINGS, type PlayerSettingsConfig } from '../types/modules234';
import { logUiAction } from '../utils/activityLogger';
import { ARGUS_ACCENTS, ARGUS_THEMES, SETTINGS_TABS } from '../data/argusCatalog';
import type { TopStatusConfig } from '../data/topStatusRegistry';
import type { SettingsSearchController } from '../hooks/useSettingsSearch';
import type {
  ActivityEvent,
  AppSettingsSplit,
  BottomStatusWidgetId,
  DesignConfig,
  DeviceProfileId,
  GridMode,
  LayoutConfig,
  SettingsTabId,
  TabId,
  ThemeId,
  WorkspacePreset,
  ZoneId,
} from '../types/argus';
import type { MediaRow } from '../types/argus';
import type { MusicPlaylistRecord, PlaylistRecord, ProfileSnapshotMeta } from '../types/stage3';
import type { HeaderConfig, PerTabTableStore, TableV2Config } from '../types/tableV2';
import { ArgusIcon } from './ArgusIcon';
import { DEFAULT_BOTTOM_WIDGETS } from './BottomStatusBar';
import { IconStudioSection } from './IconStudioSection';
import { UiBadge } from './primitives/UiBadge';
import { UiButton, UiSelect, UiSlider, UiSwitch } from './primitives/UiControl';
import { UiSettingsRow } from './primitives/UiSettingsRow';
import { UiSurface } from './primitives/UiSurface';
import type { TablesPanelsFocusRequest } from './settings/TablesPanelsSettingsPanel';

const AboutUpdatesPanel = lazy(() => import('./settings/AboutUpdatesPanel').then((m) => ({ default: m.AboutUpdatesPanel })));
const DiagnosticsPanel = lazy(() => import('./settings/DiagnosticsPanel').then((m) => ({ default: m.DiagnosticsPanel })));
const DownloadsLampaPanel = lazy(() => import('./settings/DownloadsLampaPanel').then((m) => ({ default: m.DownloadsLampaPanel })));
const LayoutConstructorPanel = lazy(() => import('./settings/LayoutConstructorPanel').then((m) => ({ default: m.LayoutConstructorPanel })));
const MatrixPlayersPanel = lazy(() => import('./settings/MatrixPlayersPanel').then((m) => ({ default: m.MatrixPlayersPanel })));
const MetadataSettingsPanel = lazy(() => import('./settings/MetadataSettingsPanel').then((m) => ({ default: m.MetadataSettingsPanel })));
const MusicSettingsPanel = lazy(() => import('./settings/MusicSettingsPanel').then((m) => ({ default: m.MusicSettingsPanel })));
const NotificationsPanel = lazy(() => import('./settings/NotificationsPanel').then((m) => ({ default: m.NotificationsPanel })));
const P2pSettingsPanel = lazy(() => import('./settings/P2pSettingsPanel').then((m) => ({ default: m.P2pSettingsPanel })));
const PlaylistsSettingsPanel = lazy(() => import('./settings/PlaylistsSettingsPanel').then((m) => ({ default: m.PlaylistsSettingsPanel })));
const SearchSettingsPanel = lazy(() => import('./settings/SearchSettingsPanel').then((m) => ({ default: m.SearchSettingsPanel })));
const SidecarHubPanel = lazy(() => import('./settings/SidecarHubPanel').then((m) => ({ default: m.SidecarHubPanel })));
const StorageBackupPanel = lazy(() => import('./settings/StorageBackupPanel').then((m) => ({ default: m.StorageBackupPanel })));
const TablesPanelsSettingsPanel = lazy(() => import('./settings/TablesPanelsSettingsPanel').then((m) => ({ default: m.TablesPanelsSettingsPanel })));
const VpnTorSettingsPanel = lazy(() => import('./settings/VpnTorSettingsPanel').then((m) => ({ default: m.VpnTorSettingsPanel })));
const WebDavSyncPanel = lazy(() => import('./settings/WebDavSyncPanel').then((m) => ({ default: m.WebDavSyncPanel })));

interface SettingsViewProps {
  isTauri?: boolean;
  activeSubTab: SettingsTabId;
  activeWorkspaceTab?: TabId;
  onSelectSubTab: (id: SettingsTabId) => void;
  searchController: SettingsSearchController;
  tablesPanelsFocus?: TablesPanelsFocusRequest | null;
  focusZone?: ZoneId | null;
  showSearchSlot?: boolean;
  onHideSearchSlot?: () => void;
  onOpenRightMobile?: () => void;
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
  onApplyPreset?: (
    preset: WorkspacePreset,
    extra?: { workspace_presets?: WorkspacePreset[] }
  ) => void;
  navCollapsed?: boolean;
  onReplaySplash: () => void;
  onToast: (msg: string) => void;
  snapshotsMeta?: ProfileSnapshotMeta[];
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
  tableStore?: PerTabTableStore;
  perTabScopeMap?: Record<string, boolean>;
  headerConfig?: HeaderConfig;
  topStatusConfig?: TopStatusConfig;
  onUpdateTableConfig?: (tabId: string, next: TableV2Config) => void;
  onToggleTableScope?: (tabId: string, perTab: boolean) => void;
  onApplyTableToTabs?: (sourceTabId: string, targetTabIds: string[]) => void;
  onUpdateHeaderConfig?: (next: HeaderConfig) => void;
  onUpdateTopStatusConfig?: (next: TopStatusConfig) => void;
  playlistsPanelProps?: {
    playlists: PlaylistRecord[];
    playlistLinks: Record<string, string[]>;
    musicPlaylists: MusicPlaylistRecord[];
    musicPlaylistLinks: Record<string, string[]>;
    mediaRows: MediaRow[];
    downloadRows: MediaRow[];
    musicRows: MediaRow[];
    lampaPlaylistId: string;
    dbStatus?: { inMemory: boolean; error: string | null; path: string };
    onCreateReleasePlaylist: (name: string) => Promise<PlaylistRecord | void>;
    onRenameReleasePlaylist: (id: string, name: string) => Promise<void>;
    onDeleteReleasePlaylist: (id: string) => Promise<void>;
    onReorderReleasePlaylists: (ids: string[]) => Promise<void>;
    onSetReleaseSortMode: (id: string, sortMode: string) => Promise<void>;
    onSetLampaPlaylist: (id: string) => Promise<void> | void;
    onRefreshPlaylists: () => Promise<void>;
    onImportSlintDb: () => Promise<void>;
    onExportJson: () => Promise<void>;
    onImportJson: () => Promise<void>;
    onExportM3uAll: () => Promise<void>;
  };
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
  activeWorkspaceTab = 'releases',
  onSelectSubTab,
  searchController,
  tablesPanelsFocus,
  focusZone,
  showSearchSlot = true,
  onHideSearchSlot,
  onOpenRightMobile,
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
  onApplyPreset,
  navCollapsed = false,
  onReplaySplash,
  onToast,
  snapshotsMeta = [],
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
  tableStore,
  perTabScopeMap = {},
  headerConfig,
  topStatusConfig,
  onUpdateTableConfig,
  onToggleTableScope,
  onApplyTableToTabs,
  onUpdateHeaderConfig,
  onUpdateTopStatusConfig,
  playlistsPanelProps,
}) => {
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

  const [engineRestoreMode, setEngineRestoreMode] = useState<'restore_last' | 'defaults'>('restore_last');
  const [rememberWindowState, setRememberWindowState] = useState(true);
  const [playerCfg, setPlayerCfg] = useState<PlayerSettingsConfig>(DEFAULT_PLAYER_SETTINGS);
  const [detectedPlayers, setDetectedPlayers] = useState<{ name: string; path: string; kind: string }[]>([]);
  const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform || navigator.userAgent);

  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const onUpdateSettingsRef = useRef(onUpdateSettings);
  onUpdateSettingsRef.current = onUpdateSettings;

  useEffect(() => {
    let alive = true;
    void parityBridge
      .getEngineRestoreMode()
      .then((m) => { if (alive) setEngineRestoreMode(m); })
      .catch(() => undefined);
    void parityBridge
      .getWindowStateRemember()
      .then((r) => { if (alive) setRememberWindowState(r); })
      .catch(() => undefined);
    void modulesBridge
      .loadPlayer()
      .then((p) => { if (alive) setPlayerCfg(p); })
      .catch(() => undefined);
    void tauriBridge
      .detectExternalPlayers()
      .then((list) => { if (alive) setDetectedPlayers(list); })
      .catch(() => undefined);

    const onPlayerChanged = (e: Event) => {
      const detail = (e as CustomEvent<{
        playerMode?: AppSettingsSplit['portable']['player_mode'];
        customPath?: string;
        cfg?: PlayerSettingsConfig;
      }>).detail;
      if (!detail) return;
      if (detail.cfg) setPlayerCfg(detail.cfg);
      if (detail.playerMode || detail.customPath !== undefined) {
        const cur = settingsRef.current;
        onUpdateSettingsRef.current({
          ...cur,
          portable: {
            ...cur.portable,
            ...(detail.playerMode ? { player_mode: detail.playerMode } : {}),
          },
          device_local: {
            ...cur.device_local,
            ...(detail.customPath !== undefined ? { external_player_path: detail.customPath } : {}),
          },
        });
      }
    };
    window.addEventListener('asrx:player-settings-changed', onPlayerChanged);
    return () => {
      alive = false;
      window.removeEventListener('asrx:player-settings-changed', onPlayerChanged);
    };
  }, []);

  const applyPlayerMode = (mode: AppSettingsSplit['portable']['player_mode']) => {
    const nextPortable = { ...settings.portable, player_mode: mode };
    const nextCfg: PlayerSettingsConfig = {
      ...playerCfg,
      use_embedded_player: mode === 'embedded_mpv',
    };
    setPlayerCfg(nextCfg);
    onUpdateSettings({ ...settings, portable: nextPortable });
    void modulesBridge.savePlayer(nextCfg);
    window.dispatchEvent(new CustomEvent('asrx:player-settings-changed', { detail: { cfg: nextCfg } }));
    logUiAction(
      'Плеер',
      'ok',
      'Изменён режим видеоплеера',
      mode === 'embedded_mpv'
        ? 'Встроенный mpv'
        : mode === 'system_default'
          ? 'Системный ОС'
          : `Внешний (${nextCfg.custom_exe_path.trim() || 'автовыбор'})`
    );
    onToast(
      mode === 'embedded_mpv'
        ? 'Режим плеера: встроенный mpv (с отслеживанием позиции)'
        : mode === 'system_default'
          ? 'Режим плеера: системный плеер ОС'
          : nextCfg.custom_exe_path.trim()
            ? `Режим плеера: внешний (${nextCfg.custom_exe_path.trim()})`
            : 'Режим плеера: внешний (автовыбор VLC / IINA — нажмите «Выбрать…» для указания файла)'
    );
  };

  const applyExternalPlayerPath = (rawPath: string) => {
    const nextPath = rawPath.trim();
    const nextCfg: PlayerSettingsConfig = {
      ...playerCfg,
      use_embedded_player: false,
      custom_exe_path: nextPath,
    };
    setPlayerCfg(nextCfg);
    onUpdateSettings({
      ...settings,
      portable: { ...settings.portable, player_mode: 'external_exe' },
      device_local: { ...settings.device_local, external_player_path: nextPath },
    });
    void modulesBridge.savePlayer(nextCfg);
    window.dispatchEvent(new CustomEvent('asrx:player-settings-changed', { detail: { cfg: nextCfg } }));
    logUiAction('Плеер', 'ok', 'Изменён путь внешнего плеера', nextPath || 'Автовыбор');
  };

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

  const capClass = design.capsules.enabled ? `set-cap-${design.capsules.style}` : 'set-cap-off';
  const patchPortable = <K extends keyof AppSettingsSplit['portable']>(key: K, val: AppSettingsSplit['portable'][K]) => {
    onUpdateSettings({ ...settings, portable: { ...settings.portable, [key]: val } });
  };
  const patchDec = <K extends keyof DesignConfig['decorators']>(key: K, val: DesignConfig['decorators'][K]) => {
    onUpdateDesign({ ...design, decorators: { ...design.decorators, [key]: val } });
    if (
      key === 'panel_depth_contrast' ||
      key === 'accent_thead_tint' ||
      key === 'expanded_card_accent' ||
      key === 'soft_metric_pills'
    ) {
      logUiAction('Дизайн', 'ok', 'Переключён стиль интерфейса', `${key} → ${val ? 'вкл' : 'выкл'}`);
    }
  };

  const {
    query,
    setQuery,
    setSearchMode,
    setMobileNavOpen,
    pendingJump,
    setPendingJump,
    searchInputRef,
    trimmedQuery,
    globalHits,
    groupedHits,
    showGlobalResults,
    jumpToHit,
  } = searchController;

  useEffect(() => {
    const root = scrollWrapRef.current;
    if (!root) return;
    const rows = root.querySelectorAll<HTMLElement>('.set-row, .ui-set-row');
    if (showGlobalResults) {
      rows.forEach((el) => { el.style.display = ''; });
      return;
    }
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
    if (pendingJump || showGlobalResults) return;
    const scroller = scrollWrapRef.current?.querySelector<HTMLElement>('.settings-scroll');
    if (scroller) scroller.scrollTop = 0;
  }, [activeSubTab, pendingJump, showGlobalResults]);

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

  const activeTabMeta = SETTINGS_TABS.find((t) => t.id === activeSubTab);

  return (
    <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
      {/* Slot 2: Панель поиска настроек + быстрый переход по разделам */}
      {showSearchSlot && (
        <div
          className="center-slot-bar"
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            padding: '5px 10px',
            background: 'var(--bg-surface)',
            borderBottom: '1px solid var(--border)',
            flexShrink: 0,
            flexWrap: 'wrap',
          }}
        >
          <div style={{ position: 'relative', flex: '1 1 240px', minWidth: 160, display: 'flex', alignItems: 'center' }}>
            <input
              ref={searchInputRef}
              type="text"
              className="argus-inp"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setPendingJump(null);
                setSearchMode('global');
              }}
              placeholder="Поиск по настройкам (Ctrl+F)…"
              style={{ width: '100%', height: 27, paddingRight: trimmedQuery ? 56 : 10, fontSize: 12 }}
            />
            {trimmedQuery && (
              <div style={{ position: 'absolute', right: 8, display: 'flex', alignItems: 'center', gap: 5 }}>
                <span className="tnum" style={{ fontSize: 10.6, color: 'var(--accent)', fontWeight: 600 }}>
                  {globalHits.length}
                </span>
                <button
                  type="button"
                  aria-label="Очистить поиск"
                  onClick={() => {
                    setQuery('');
                    setPendingJump(null);
                    setSearchMode('global');
                  }}
                  style={{ border: 'none', background: 'transparent', color: 'var(--text-muted)', cursor: 'pointer', fontSize: 14, lineHeight: 1 }}
                >
                  ×
                </button>
              </div>
            )}
          </div>
          <UiBadge tone="accent">{activeTabMeta?.label ?? 'Настройки'}</UiBadge>
          <button
            type="button"
            className="argus-btn xs"
            onClick={() => {
              setPendingJump(null);
              onSelectSubTab('diagnostics');
            }}
          >
            ● Диагностика ↗
          </button>
          <button
            type="button"
            className="argus-btn xs settings-mobile-nav-btn"
            style={{ flexShrink: 0 }}
            onClick={() => (onOpenRightMobile ? onOpenRightMobile() : setMobileNavOpen((v) => !v))}
          >
            Разделы ▾
          </button>
          {onHideSearchSlot && (
            <button
              type="button"
              className="argus-btn xs slot-hide-btn"
              onClick={onHideSearchSlot}
              title="Скрыть панель поиска на этой вкладке"
            >
              Скрыть
            </button>
          )}
        </div>
      )}

      {/* Main Settings Content */}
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
                    onClick={() => jumpToHit(item)}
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
                icon="layout"
                title="Профиль экрана"
                subtitle="Адаптивная плотность интерфейса под устройство (ПК / Планшет / Android / ТВ)"
                statusNode={
                  <UiBadge>
                    {layout.active_device_profile === 'tablet'
                      ? 'Планшет'
                      : layout.active_device_profile === 'android'
                        ? 'Android'
                        : layout.active_device_profile === 'tv'
                          ? 'ТВ'
                          : 'ПК'}
                  </UiBadge>
                }
                controlNode={
                  <UiSelect
                    value={layout.active_device_profile}
                    options={[
                      { value: 'desktop', label: 'ПК (100%)' },
                      { value: 'tablet', label: 'Планшет (960px)' },
                      { value: 'android', label: 'Android (480px)' },
                      { value: 'tv', label: 'ТВ (1280px)' },
                    ]}
                    onChange={(v) => {
                      const nextProf = v as DeviceProfileId;
                      if (onSelectProfile) onSelectProfile(nextProf);
                      else onUpdateLayout({ ...layout, active_device_profile: nextProf });
                    }}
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
              <UiSettingsRow
                icon="layers"
                title="Контраст таблицы и боковых зон"
                subtitle="Боковые панели и шапка чуть темнее, тонкая рамка рабочей зоны таблицы"
                statusNode={<UiBadge tone={design.decorators.panel_depth_contrast ? 'emerald' : 'default'}>{design.decorators.panel_depth_contrast ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={Boolean(design.decorators.panel_depth_contrast)} onChange={(v) => patchDec('panel_depth_contrast', v)} label="Вкл" />}
              />
              <UiSettingsRow
                icon="table"
                title="Акцентный тинт заголовка таблицы"
                subtitle="Лёгкий тонированный оттенок шапки колонок и линии разделителя"
                statusNode={<UiBadge tone={design.decorators.accent_thead_tint ? 'emerald' : 'default'}>{design.decorators.accent_thead_tint ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={Boolean(design.decorators.accent_thead_tint)} onChange={(v) => patchDec('accent_thead_tint', v)} label="Вкл" />}
              />
              <UiSettingsRow
                icon="film"
                title="Акцентная подсветка карточек"
                subtitle="Мягкое выделение верхней части, описания и постера при наведении в развёрнутом режиме"
                statusNode={<UiBadge tone={design.decorators.expanded_card_accent ? 'emerald' : 'default'}>{design.decorators.expanded_card_accent ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={Boolean(design.decorators.expanded_card_accent)} onChange={(v) => patchDec('expanded_card_accent', v)} label="Вкл" />}
              />
              <UiSettingsRow
                icon="sparkles"
                title="Матовые микро-пилюли рейтингов и качества"
                subtitle="Спокойные подложки для высоких КП/IMDb (≥ 7.5), сидов (≥ 100), 4K/1080p и HDR"
                statusNode={<UiBadge tone={design.decorators.soft_metric_pills ? 'emerald' : 'default'}>{design.decorators.soft_metric_pills ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={Boolean(design.decorators.soft_metric_pills)} onChange={(v) => patchDec('soft_metric_pills', v)} label="Вкл" />}
              />
            </section>

            <section className="set-group">
              <div className="set-group-head"><span>Размеры и подсветка интерфейса</span></div>
              <UiSettingsRow
                icon="sparkles"
                title="Акцентный цвет"
                subtitle="Основной цвет выделения, кнопок и индикаторов"
                statusNode={<UiBadge tone="accent">{design.accent}</UiBadge>}
                controlNode={
                  <div style={{ display: 'flex', gap: 7, alignItems: 'center', flexWrap: 'wrap' }}>
                    {ARGUS_ACCENTS.map((a) => (
                      <button
                        key={a.id}
                        type="button"
                        title={a.label}
                        onClick={() => onUpdateDesign({ ...design, accent: a.hex })}
                        style={{
                          width: 20,
                          height: 20,
                          borderRadius: 999,
                          background: a.hex,
                          border: design.accent === a.hex ? '2px solid var(--text)' : '2px solid transparent',
                          cursor: 'pointer',
                        }}
                      />
                    ))}
                  </div>
                }
              />
              <UiSettingsRow
                icon="layout"
                title="Режим сетки и прозрачность"
                subtitle="Разделители строк и столбцов в таблицах и настройках"
                statusNode={<UiBadge>{design.grid.mode} · {design.grid.opacity_pct}%</UiBadge>}
                controlNode={
                  <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                    <UiSelect
                      value={design.grid.mode}
                      options={[
                        { value: 'none', label: 'Без сетки' },
                        { value: 'rows_only', label: 'Только строки' },
                        { value: 'full', label: 'Полная сетка' },
                      ]}
                      onChange={(v) => onUpdateDesign({ ...design, grid: { ...design.grid, mode: v as GridMode } })}
                    />
                    <UiSlider
                      value={design.grid.opacity_pct}
                      min={0}
                      max={30}
                      unit="%"
                      onChange={(v) => onUpdateDesign({ ...design, grid: { ...design.grid, opacity_pct: v } })}
                    />
                  </div>
                }
              />
              <UiSettingsRow
                icon="sliders"
                title="Высота строк и постер по умолчанию"
                subtitle="Базовые размеры компактного режима таблиц"
                statusNode={<UiBadge>{design.sizes.table_row_px} px / {design.sizes.poster_px} px</UiBadge>}
                controlNode={
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    <UiSlider
                      value={design.sizes.table_row_px}
                      min={24}
                      max={84}
                      unit="px"
                      onChange={(v) => onUpdateDesign({ ...design, sizes: { ...design.sizes, table_row_px: v } })}
                    />
                    <UiSlider
                      value={design.sizes.poster_px}
                      min={18}
                      max={72}
                      unit="px"
                      onChange={(v) => onUpdateDesign({ ...design, sizes: { ...design.sizes, poster_px: v } })}
                    />
                  </div>
                }
              />
              <UiSettingsRow
                icon="sliders"
                title="Ширина левого меню и поля поиска"
                subtitle="Стандартная ширина левой панели (px) и поиска"
                statusNode={<UiBadge>{design.sizes.left_nav_px} px</UiBadge>}
                controlNode={
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    <UiSlider
                      value={design.sizes.left_nav_px}
                      min={160}
                      max={320}
                      unit="px"
                      onChange={(v) => onUpdateDesign({ ...design, sizes: { ...design.sizes, left_nav_px: v } })}
                    />
                    <UiSlider
                      value={design.sizes.search_px}
                      min={220}
                      max={640}
                      unit="px"
                      onChange={(v) => onUpdateDesign({ ...design, sizes: { ...design.sizes, search_px: v } })}
                    />
                  </div>
                }
              />
              <UiSettingsRow
                icon="sparkles"
                title="Верхний блик Mica"
                subtitle="Мягкое свечение верхней части окна (0–100%)"
                statusNode={<UiBadge>{design.decorators.mica_glow_pct}%</UiBadge>}
                controlNode={
                  <UiSlider
                    value={design.decorators.mica_glow_pct}
                    min={0}
                    max={100}
                    unit="%"
                    onChange={(v) => patchDec('mica_glow_pct', v)}
                  />
                }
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
              <UiSettingsRow icon="layout" title="Меню пресетов раскладки" subtitle="Быстрое переключение пресетов (Основной / Лайт / свои) в статус-баре" statusNode={<UiBadge tone={sbModes ? 'emerald' : 'default'}>{sbModes ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbModes} onChange={setSbModes} label="Вкл" />} />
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
                icon="bolt"
                title="Усыплять интерфейс при сворачивании"
                subtitle="Через 20 с в трее или панели задач освобождает ОЗУ WebView2 и приостанавливает анимации (музыка и загрузки продолжают работать)"
                statusNode={
                  <UiBadge tone={settings.portable.webview_sleep_on_minimize ? 'emerald' : 'default'}>
                    {settings.portable.webview_sleep_on_minimize ? 'Вкл (20 с)' : 'Выкл'}
                  </UiBadge>
                }
                controlNode={
                  <UiSwitch
                    checked={settings.portable.webview_sleep_on_minimize}
                    onChange={(v) => {
                      patchPortable('webview_sleep_on_minimize', v);
                      logUiAction(
                        'Система',
                        'ok',
                        'Усыпление интерфейса при сворачивании',
                        v ? 'Включено (через 20 с в трее или панели задач)' : 'Выключено'
                      );
                    }}
                    label="Вкл"
                  />
                }
              />
              <UiSettingsRow
                icon="play"
                title="Режим видеоплеера"
                subtitle="Встроенный mpv, внешний плеер (автовыбор или свой файл) или системный ОС"
                statusNode={
                  <UiBadge tone={settings.portable.player_mode === 'embedded_mpv' ? 'emerald' : 'accent'}>
                    {settings.portable.player_mode === 'embedded_mpv'
                      ? 'Встроенный'
                      : settings.portable.player_mode === 'system_default'
                        ? 'Системный'
                        : 'Внешний'}
                  </UiBadge>
                }
                controlNode={
                  <UiSelect
                    value={settings.portable.player_mode}
                    options={[
                      { value: 'embedded_mpv', label: 'Встроенный mpv' },
                      { value: 'external_exe', label: isMac ? 'Внешний (.app / файл)' : 'Внешний (.exe)' },
                      { value: 'system_default', label: 'Системный ОС' },
                    ]}
                    onChange={(v) => applyPlayerMode(v as AppSettingsSplit['portable']['player_mode'])}
                  />
                }
              />
              {settings.portable.player_mode === 'external_exe' && (
                <UiSettingsRow
                  icon="folder"
                  title="Файл внешнего плеера"
                  subtitle="Если пусто — используется автовыбор (VLC / IINA / системный). Нажмите «Выбрать…», чтобы указать файл."
                  statusNode={
                    <UiBadge tone={playerCfg.custom_exe_path.trim() ? 'accent' : 'default'}>
                      {playerCfg.custom_exe_path.trim() ? 'Свой файл' : 'Автовыбор'}
                    </UiBadge>
                  }
                  controlNode={
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 6, width: '100%' }}>
                      <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                        <input
                          type="text"
                          className="argus-inp mono"
                          value={playerCfg.custom_exe_path}
                          onChange={(e) => applyExternalPlayerPath(e.target.value)}
                          placeholder={isMac ? 'Пусто = автовыбор (VLC / IINA)' : 'Пусто = автовыбор (VLC / системный)'}
                          style={{ flex: 1, minWidth: 160, fontSize: 11 }}
                        />
                        <UiButton
                          size="xs"
                          onClick={() => {
                            void tauriBridge
                              .pickExternalPlayer(isMac)
                              .then((picked) => {
                                if (picked) {
                                  applyExternalPlayerPath(picked);
                                  onToast(`Выбран плеер: ${picked}`);
                                }
                              })
                              .catch((err) => onToast(`Ошибка выбора плеера: ${err instanceof Error ? err.message : String(err)}`));
                          }}
                        >
                          {isMac ? 'Выбрать .app…' : 'Выбрать…'}
                        </UiButton>
                        {isMac && (
                          <UiButton
                            size="xs"
                            onClick={() => {
                              void tauriBridge
                                .pickExternalPlayer(false)
                                .then((picked) => {
                                  if (picked) {
                                    applyExternalPlayerPath(picked);
                                    onToast(`Выбран файл плеера: ${picked}`);
                                  }
                                })
                                .catch((err) => onToast(`Ошибка выбора файла: ${err instanceof Error ? err.message : String(err)}`));
                            }}
                          >
                            Файл…
                          </UiButton>
                        )}
                        {playerCfg.custom_exe_path.trim() && (
                          <UiButton
                            size="xs"
                            onClick={() => {
                              applyExternalPlayerPath('');
                              onToast('Внешний плеер: включён автовыбор');
                            }}
                          >
                            Авто
                          </UiButton>
                        )}
                      </div>
                      {detectedPlayers.length > 0 && (
                        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap', alignItems: 'center' }}>
                          <span style={{ fontSize: 10.5, color: 'var(--text-dim)' }}>Найденные:</span>
                          {detectedPlayers.map((dp) => (
                            <UiButton
                              key={dp.path}
                              size="xs"
                              variant={playerCfg.custom_exe_path === dp.path ? 'accent' : 'default'}
                              title={dp.path}
                              onClick={() => {
                                applyExternalPlayerPath(dp.path);
                                onToast(`Установлен плеер: ${dp.name}`);
                              }}
                            >
                              {dp.name}
                            </UiButton>
                          ))}
                        </div>
                      )}
                    </div>
                  }
                />
              )}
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
            tableStore={tableStore}
            headerConfig={headerConfig}
            topStatusConfig={topStatusConfig}
            navCollapsed={navCollapsed}
            activeWorkspaceTab={activeWorkspaceTab}
            focusZone={focusZone}
            snapshotsMeta={snapshotsMeta}
            onUpdateLayout={onUpdateLayout}
            onApplyPreset={onApplyPreset}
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

        {activeSubTab === 'tables_panels' &&
          tableStore &&
          headerConfig &&
          topStatusConfig &&
          onUpdateTableConfig &&
          onToggleTableScope &&
          onApplyTableToTabs &&
          onUpdateHeaderConfig &&
          onUpdateTopStatusConfig && (
            <TablesPanelsSettingsPanel
              activeWorkspaceTab={activeWorkspaceTab}
              focusRequest={tablesPanelsFocus}
              layout={layout}
              defaultRowHeightPx={design.sizes.table_row_px}
              tableStore={tableStore}
              perTabScopeMap={perTabScopeMap}
              headerConfig={headerConfig}
              topStatusConfig={topStatusConfig}
              onUpdateLayout={onUpdateLayout}
              onUpdateTableConfig={onUpdateTableConfig}
              onToggleTableScope={onToggleTableScope}
              onApplyTableToTabs={onApplyTableToTabs}
              onUpdateHeaderConfig={onUpdateHeaderConfig}
              onUpdateTopStatusConfig={onUpdateTopStatusConfig}
              onToast={onToast}
            />
          )}

        {activeSubTab === 'playlists' && playlistsPanelProps && (
          <PlaylistsSettingsPanel {...playlistsPanelProps} onToast={onToast} />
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
  );
};

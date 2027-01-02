/**
 * Dual-mode IPC bridge for AsrX (Tauri v2 <-> Google AI Studio Live Preview).
 * Never imports @tauri-apps/api unconditionally so pure Vite browser previews
 * always load with zero errors.
 */
import type {
  ActivityEvent,
  AppNotificationItem,
  AppSettingsSplit,
  DesignConfig,
  IconStyleId,
  LayoutConfig,
  LiveTelemetry,
  MediaRow,
  ProfileSnapshot,
  RuntimeInfo,
  SearchPresetId,
  SearchQueryOptions,
  ServiceItem,
} from '../types/argus';
import {
  DEFAULT_SEARCH_QUERY_OPTIONS,
  isSearchQueryOptionsDefault,
  resolveEffectiveSearchOptions,
} from '../types/argus';
import type {
  AboutBundlePayload,
  AddTorrentPayload,
  AppUpdateCheckResult,
  DiagnosticsSnapshot,
  MatrixProbeResult,
  P2pMessageRecord,
  PlaylistExportResult,
  PlaylistImportReport,
  PlaylistRecord,
  PlaylistsStatePayload,
  ProfileArchiveResult,
  ProfileSnapshotMeta,
  RunningSidecarInfo,
  SelfCheckItem,
  SidecarInfo,
  UpdateProgressEvent,
  WebDavProbeResult,
} from '../types/stage3';
import {
  clearMockActivity,
  createMockSnapshot,
  getMockActivity,
  getMockMediaRows,
  getMockMusicRows,
  getMockServices,
  loadMockDesign,
  loadMockLayout,
  loadMockSettings,
  loadMockSnapshots,
  pushMockActivity,
  saveMockDesign,
  saveMockLayout,
  saveMockSettings,
  startMockTelemetry,
  subscribeMockActivity,
} from './mockBackend';
import {
  normalizeDesignConfig,
  normalizeLayoutConfig,
  normalizeSettingsSplit,
} from '../utils/normalizeConfig';
import {
  formatUiSnapshotSuffix,
  getActiveParentTrace,
  getDeepLogEnabled,
  summarizeInvokeArgs,
} from '../utils/uiTraceContext';
import type { CachedPlaylistMeta } from '../utils/releaseHelpers';

export interface TrashMoveItemInput {
  item_key: string;
  source_tab: string;
  playlist_id?: string;
  title: string;
  infohash?: string;
  row: MediaRow;
}

export interface RestoredTrashEntry {
  item_key: string;
  source_tab: string;
  playlist_id: string;
  row: MediaRow;
}

export interface ScreenshotContextPayload {
  active_tab?: string;
  settings_sub_tab?: string;
  active_playlist?: string;
  rows_total?: number;
  rows_visible?: number;
  search_query?: string;
  note?: string;
}

export interface SessionScreenshotMeta {
  id: string;
  path: string;
  file_name: string;
  timestamp_ms: number;
  width: number;
  height: number;
  capture_method: string;
  summary: string;
}

export interface ScreenshotCopyResult {
  count: number;
  width: number;
  height: number;
  stitched: boolean;
  message: string;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: {
      invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
      transformCallback?: (callback: (payload: unknown) => void, once?: boolean) => number;
    };
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__?.invoke === 'function';
}

const IPC_BLOCKING_CMDS = new Set([
  'pick_and_add_torrent_file',
  'pick_and_import_vpn_config',
  'libreget_pick_folder',
  'open_rutracker_auth_window',
  'open_in_app_browser',
  'capture_monitor_screenshot',
  'copy_session_screenshots_clipboard',
  'export_unified_log_bundle',
  'download_and_install_app_update',
  'export_diagnostics_report',
]);

const IPC_QUIET_POLL_CMDS = new Set([
  'record_ui_activity',
  'get_activity_log',
  'get_live_telemetry',
  'get_diagnostics_snapshot',
  'hum_mpv_status',
  'mpv_get_status',
  'tracked_player_status',
  'dlna_get_position',
  'save_ui_state',
  'get_session_passport',
  'read_clipboard_text',
  'set_webview_audio_active',
]);

function slowThresholdForCmd(cmd: string): number {
  if (cmd === 'dlna_discover_tvs' || cmd === 'cast_discover_tvs') {
    return 3600;
  }
  if (
    cmd === 'dlna_get_position' ||
    cmd === 'dlna_seek' ||
    cmd === 'dlna_play_pause' ||
    cmd === 'dlna_stop' ||
    cmd === 'dlna_set_volume'
  ) {
    return 1800;
  }
  if (
    cmd === 'dlna_cast_url' ||
    cmd === 'tv_remux_probe_tracks' ||
    cmd === 'resolve_media_metadata' ||
    cmd === 'fetch_top24' ||
    cmd === 'search_torrents' ||
    cmd === 'inspect_torrent_files' ||
    cmd === 'refresh_torrent_seeds' ||
    cmd === 'music_fetch_charts'
  ) {
    return 6000;
  }
  if (
    cmd === 'launch_tracked_player_cmd' ||
    cmd === 'libreget_play_file' ||
    cmd === 'hum_resolve_stream' ||
    cmd === 'libreget_resolve_audio'
  ) {
    return 9000;
  }
  return 400;
}

function reportIpcEvent(
  cmd: string,
  status: 'ok' | 'warn' | 'error' | 'retry',
  title: string,
  message: string,
  durationMs: number,
  details?: string
): void {
  const rawInvoke = window.__TAURI_INTERNALS__?.invoke;
  if (!rawInvoke || cmd === 'record_ui_activity') return;
  const parent = getActiveParentTrace();
  const safeMsg = message
    .replace(/\b(vpn|vless|vmess|trojan|hy2|hysteria2|ss):\/\/[^\s"'<>)]{12,}/gi, '$1://[redacted]')
    .replace(/\b(password|passwd|secret|token|api[_-]?key|authorization|cookie)\s*([:=])\s*[^\s&,;"']+/gi, '$1$2[redacted]');
  void rawInvoke('record_ui_activity', {
    payload: {
      module: 'IPC',
      status,
      action_title: title,
      message: safeMsg,
      source: cmd,
      duration_ms: durationMs,
      trace_id: parent?.traceId,
      details,
    },
  }).catch(() => undefined);
}

export async function invokeTauri<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime() || !window.__TAURI_INTERNALS__?.invoke) {
    throw new Error(`Tauri runtime unavailable for command: ${cmd}`);
  }
  const shouldMeasure = cmd !== 'record_ui_activity';
  const t0 = shouldMeasure && typeof performance !== 'undefined' ? performance.now() : 0;
  try {
    const result = (await window.__TAURI_INTERNALS__.invoke(cmd, args)) as T;
    if (shouldMeasure) {
      const dur = Math.max(0, Math.round(performance.now() - t0));
      if (!IPC_BLOCKING_CMDS.has(cmd) && dur >= slowThresholdForCmd(cmd)) {
        const argTxt = summarizeInvokeArgs(args);
        reportIpcEvent(
          cmd,
          'warn',
          `Медленный IPC: ${cmd}`,
          `${cmd} выполнялась ${dur} ms`,
          dur,
          [argTxt ? `args(${argTxt})` : '', formatUiSnapshotSuffix()].filter(Boolean).join(' | ') || undefined
        );
      } else if (getDeepLogEnabled() && !IPC_QUIET_POLL_CMDS.has(cmd)) {
        const argTxt = summarizeInvokeArgs(args);
        reportIpcEvent(
          cmd,
          'ok',
          `IPC: ${cmd}`,
          `${cmd} OK (${dur} ms)`,
          dur,
          argTxt ? `args(${argTxt})` : undefined
        );
      }
    }
    return result;
  } catch (err) {
    if (shouldMeasure) {
      const dur = Math.max(0, Math.round(performance.now() - t0));
      const msg = err instanceof Error ? err.message : String(err);
      const argTxt = summarizeInvokeArgs(args);
      reportIpcEvent(
        cmd,
        'error',
        `Ошибка IPC: ${cmd}`,
        msg,
        dur,
        [argTxt ? `args(${argTxt})` : '', formatUiSnapshotSuffix()].filter(Boolean).join(' | ') || undefined
      );
    }
    throw err;
  }
}

export function listenTauriEvent<T>(eventName: string, handler: (payload: T) => void): () => void {
  const internals = window.__TAURI_INTERNALS__;
  if (!internals?.invoke || !internals?.transformCallback) {
    return () => undefined;
  }
  let cancelled = false;
  let unlistenId: number | null = null;
  const cbId = internals.transformCallback((raw) => {
    if (cancelled) return;
    const evt = raw as { payload?: T };
    if (evt && 'payload' in evt && evt.payload !== undefined) {
      handler(evt.payload);
    }
  }, false);

  internals
    .invoke('plugin:event|listen', {
      event: eventName,
      target: { kind: 'Any' },
      handler: cbId,
    })
    .then((id) => {
      if (typeof id === 'number') {
        unlistenId = id;
        if (cancelled) {
          void internals.invoke?.('plugin:event|unlisten', { event: eventName, eventId: id });
        }
      }
    })
    .catch(() => undefined);

  return () => {
    cancelled = true;
    if (unlistenId !== null) {
      void internals.invoke?.('plugin:event|unlisten', { event: eventName, eventId: unlistenId });
    }
  };
}

const MOCK_SIDECARS: SidecarInfo[] = [
  { id: 'matrix', label: 'TorrServer MatriX', binary_name: 'TorrServer-windows-amd64.exe', found: true, source: 'Bundled', path: './TorrServer-windows-amd64.exe', size_mb: 58.4 },
  { id: 'mpv', label: 'Плеер libmpv / mpv', binary_name: 'mpv.exe', found: true, source: 'Bundled', path: './mpv.exe', size_mb: 44.2 },
  { id: 'rqbit', label: 'Офлайн-загрузчик rqbit', binary_name: 'rqbit.exe', found: true, source: 'Bundled', path: './rqbit.exe', size_mb: 19.8 },
  { id: 'tor', label: 'Сеть Tor', binary_name: 'tor.exe', found: true, source: 'UserData', path: './UserData/Bin/tor.exe', size_mb: 9.1 },
  { id: 'lyrebird', label: 'Tor obfs4 lyrebird', binary_name: 'lyrebird.exe', found: true, source: 'UserData', path: './UserData/Bin/lyrebird.exe', size_mb: 11.4 },
  { id: 'amnezia_box', label: 'VPN amnezia-box', binary_name: 'amnezia-box.exe', found: true, source: 'Bundled', path: './amnezia-box.exe', size_mb: 24.5 },
  { id: 'ffmpeg', label: 'Медиа-инструмент ffmpeg', binary_name: 'ffmpeg.exe', found: false, source: 'Не найден', path: '', size_mb: 0 },
  { id: 'ytdlp', label: 'Аудио yt-dlp', binary_name: 'yt-dlp.exe', found: true, source: 'Bundled', path: './yt-dlp.exe', size_mb: 14.3 },
  { id: 'asrx_p2p', label: 'Сообщество asrx-p2p', binary_name: 'asrx-p2p.exe', found: true, source: 'Bundled', path: './asrx-p2p.exe', size_mb: 12.1 },
];

const MOCK_P2P_STORAGE_KEY = 'asrx.p2p_messages.v1';

function readMockP2p(): P2pMessageRecord[] {
  try {
    const raw = localStorage.getItem(MOCK_P2P_STORAGE_KEY);
    if (raw) return JSON.parse(raw) as P2pMessageRecord[];
  } catch {
    // ignore corrupt preview cache
  }
  return [
    { id: 1, author: 'argus_node_07', room: 'ru', time: '10:14', text: 'Проверен ретранслятор asrx-p2p: задержка 38 мс, 42 активных пира в комнате.' },
    { id: 2, author: 'cinema_fan', room: 'kino', time: '10:22', text: 'Вышла раздача Разделение S02E03 в 1080p HDR10 — 620 сидов на RuTor.' },
    { id: 3, author: 'hi_res_lab', room: 'music', time: '10:30', text: 'Поделился подборкой FLAC 24-bit саундтреков (ReplayGain откалиброван).' },
  ];
}

const tauriActivityList: ActivityEvent[] = [];
const tauriActivityListeners = new Set<(events: ActivityEvent[]) => void>();
let tauriActivityHydrated = false;

function emitTauriActivity(): void {
  const snap = [...tauriActivityList];
  tauriActivityListeners.forEach((fn) => fn(snap));
}

const MAX_TAURI_ACTIVITY = 10_000;

function pushTauriActivityEvent(ev: ActivityEvent): void {
  if (ev.update_key) {
    const idx = tauriActivityList.findIndex(
      (x) => x.update_key === ev.update_key && x.trace_id === ev.trace_id
    );
    if (idx >= 0) {
      tauriActivityList[idx] = ev;
      emitTauriActivity();
      return;
    }
  }
  const existsIdx = tauriActivityList.findIndex((x) => x.id === ev.id);
  if (existsIdx >= 0) {
    tauriActivityList[existsIdx] = ev;
  } else {
    tauriActivityList.push(ev);
    if (tauriActivityList.length > MAX_TAURI_ACTIVITY) {
      tauriActivityList.splice(0, tauriActivityList.length - MAX_TAURI_ACTIVITY);
    }
  }
  emitTauriActivity();
}

function hydrateTauriActivityEvents(items: ActivityEvent[]): void {
  if (!Array.isArray(items) || items.length === 0) return;
  const byKey = new Map<string, number>();
  for (let i = 0; i < tauriActivityList.length; i += 1) {
    const x = tauriActivityList[i];
    byKey.set(`id:${x.id}`, i);
    if (x.update_key) byKey.set(`uk:${x.update_key}:${x.trace_id}`, i);
  }
  for (const ev of items) {
    const uk = ev.update_key ? `uk:${ev.update_key}:${ev.trace_id}` : '';
    const existing = (uk ? byKey.get(uk) : undefined) ?? byKey.get(`id:${ev.id}`);
    if (existing !== undefined) {
      tauriActivityList[existing] = ev;
    } else {
      const idx = tauriActivityList.push(ev) - 1;
      byKey.set(`id:${ev.id}`, idx);
      if (uk) byKey.set(uk, idx);
    }
  }
  tauriActivityList.sort((a, b) => a.timestamp_ms - b.timestamp_ms || a.id - b.id);
  if (tauriActivityList.length > MAX_TAURI_ACTIVITY) {
    tauriActivityList.splice(0, tauriActivityList.length - MAX_TAURI_ACTIVITY);
  }
  emitTauriActivity();
}

export type BrowserOpenMode = 'internal' | 'external';
const BROWSER_OPEN_MODE_KEY = 'asrx_browser_open_mode_v1';

export function getBrowserOpenMode(): BrowserOpenMode {
  try {
    return window.localStorage.getItem(BROWSER_OPEN_MODE_KEY) === 'external'
      ? 'external'
      : 'internal';
  } catch {
    return 'internal';
  }
}

export function setBrowserOpenMode(mode: BrowserOpenMode): void {
  try {
    window.localStorage.setItem(BROWSER_OPEN_MODE_KEY, mode);
  } catch {
    // ignore storage errors
  }
}

export const tauriBridge = {
  isTauri: isTauriRuntime,

  async getBootProgress(): Promise<number> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<number>('get_boot_progress');
      } catch {
        return 100;
      }
    }
    return 100;
  },

  async reportBootProgress(progress: number): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('report_boot_progress', { progress: Math.round(progress) }).catch(() => undefined);
    }
  },

  subscribeBootProgress(fn: (progress: number) => void): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent<number>('asrx://boot-progress', fn);
  },

  subscribeEnginesBooted(fn: () => void): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent<boolean>('asrx://engines-booted', () => fn());
  },

  subscribeBrowserProxyFallback(fn: (payload: { intended?: string; reason?: string; message?: string }) => void): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent<{ intended?: string; reason?: string; message?: string }>('asrx://browser-proxy-fallback', fn);
  },

  subscribeYoutubeBotAlert(
    fn: (payload: {
      module?: string;
      mode?: string;
      profile_id?: string;
      profile_name?: string;
      fell_back_direct?: boolean;
      title?: string;
      message?: string;
      snooze_key?: string;
    }) => void
  ): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent('asrx://youtube-bot-alert', fn);
  },

  subscribeMediaPositionUpdated(
    fn: (payload: {
      infohash: string;
      resume_text: string;
      auto_watched?: boolean;
      position_secs?: number;
      duration_secs?: number;
      episode_idx?: number;
      episode_label?: string;
      source?: string;
    }) => void
  ): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent('asrx://media-position-updated', fn);
  },

  subscribeModuleVpnAlert(
    fn: (payload: {
      module: string;
      module_label: string;
      mode: string;
      suggested_mode: string;
      title: string;
      message: string;
      snooze_key: string;
    }) => void
  ): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent('asrx://module-vpn-alert', fn);
  },

  async finishSplashTransition(): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('finish_splash_transition').catch(() => undefined);
    }
  },

  async getRuntimeInfo(): Promise<RuntimeInfo> {
    if (isTauriRuntime()) {
      return invokeTauri<RuntimeInfo>('get_runtime_info');
    }
    return {
      is_tauri: false,
      os: 'browser-preview',
      arch: 'web',
      version: '1.7.33-tauri-preview',
      userdata_path: 'localStorage (Preview)',
      portable_mode: true,
    };
  },

  async loadDesign(): Promise<DesignConfig> {
    if (isTauriRuntime()) {
      try {
        const raw = await invokeTauri<unknown>('load_design_config');
        return raw ? normalizeDesignConfig(raw) : loadMockDesign();
      } catch {
        return loadMockDesign();
      }
    }
    return normalizeDesignConfig(loadMockDesign());
  },

  async saveDesign(design: DesignConfig): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_design_config', { design });
      return;
    }
    saveMockDesign(design);
  },

  async loadLayout(): Promise<LayoutConfig> {
    if (isTauriRuntime()) {
      try {
        const raw = await invokeTauri<unknown>('load_layout_config');
        return raw ? normalizeLayoutConfig(raw) : loadMockLayout();
      } catch {
        return loadMockLayout();
      }
    }
    return normalizeLayoutConfig(loadMockLayout());
  },

  async saveLayout(layout: LayoutConfig): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_layout_config', { layout });
      return;
    }
    saveMockLayout(layout);
  },

  async loadSettings(): Promise<AppSettingsSplit> {
    if (isTauriRuntime()) {
      try {
        const raw = await invokeTauri<unknown>('load_settings_split');
        return raw ? normalizeSettingsSplit(raw) : loadMockSettings();
      } catch {
        return loadMockSettings();
      }
    }
    return normalizeSettingsSplit(loadMockSettings());
  },

  async saveSettings(settings: AppSettingsSplit): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_settings_split', { settings });
      return;
    }
    saveMockSettings(settings);
  },

  async applyOsIcon(
    taskbarStyle: IconStyleId,
    trayStyle: IconStyleId,
    gridSize: 14 | 18 | 24,
    seamOpacityPct: number
  ): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('apply_os_icon', {
        taskbarStyle,
        trayStyle,
        gridSize,
        seamOpacityPct,
      });
      return;
    }
    pushMockActivity({
      trace_id: `tr-icon-${Date.now()}`,
      action_title: 'Смена иконки ОС',
      module: 'Иконка',
      status: 'ok',
      message: `Предпросмотр: taskbar=${taskbarStyle}, tray=${trayStyle}, ${gridSize}×${gridSize}, швы ${seamOpacityPct}%`,
      source: 'Mock IPC',
      duration_ms: 4,
    });
  },

  async openRutrackerAuthWindow(): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('open_rutracker_auth_window');
      return;
    }
    pushMockActivity({
      trace_id: `tr-auth-${Date.now()}`,
      action_title: 'RuTracker WebView2',
      module: 'Сеть',
      status: 'warn',
      message: 'Окно авторизации WebViewWindow доступно только в собранном Tauri-приложении',
      source: 'Mock IPC',
      duration_ms: 1,
    });
  },

  async getMediaRows(): Promise<MediaRow[]> {
    return getMockMediaRows();
  },

  async getMusicRows(): Promise<MediaRow[]> {
    if (isTauriRuntime()) {
      return await invokeTauri<MediaRow[]>('music_fetch_charts', { limit: 35 });
    }
    return getMockMusicRows();
  },

  async getServices(): Promise<ServiceItem[]> {
    return getMockServices();
  },

  loadSnapshots(): ProfileSnapshot[] {
    return loadMockSnapshots();
  },

  createSnapshot(label: string, design: DesignConfig, layout: LayoutConfig): ProfileSnapshot[] {
    return createMockSnapshot(label, design, layout);
  },

  pushActivity(ev: Omit<ActivityEvent, 'id' | 'timestamp_ms'>): ActivityEvent[] {
    if (isTauriRuntime()) {
      pushTauriActivityEvent({
        ...ev,
        id: Date.now() + Math.floor(Math.random() * 1000),
        timestamp_ms: Date.now(),
      });
      return [...tauriActivityList];
    }
    return pushMockActivity(ev);
  },

  getActivity(): ActivityEvent[] {
    if (isTauriRuntime()) {
      return [...tauriActivityList];
    }
    return getMockActivity();
  },

  recordUiActivity(payload: {
    module: string;
    status: ActivityEvent['status'];
    action_title: string;
    message: string;
    source?: string;
    duration_ms?: number;
    trace_id?: string;
    details?: string;
    update_key?: string;
  }): void {
    const tid = payload.trace_id || `tr-ui-${Date.now()}-${Math.floor(Math.random() * 1000)}`;
    if (isTauriRuntime()) {
      void invokeTauri<ActivityEvent>('record_ui_activity', {
        payload: {
          module: payload.module,
          status: payload.status,
          action_title: payload.action_title,
          message: payload.message,
          source: payload.source || 'UI',
          duration_ms: payload.duration_ms ?? 0,
          trace_id: tid,
          details: payload.details,
          update_key: payload.update_key,
        },
      })
        .then((ev) => pushTauriActivityEvent(ev))
        .catch(() => {
          pushTauriActivityEvent({
            id: Date.now() * 1000 + Math.floor(Math.random() * 1000),
            trace_id: tid,
            action_title: payload.action_title,
            module: payload.module,
            status: payload.status,
            message: payload.message,
            source: payload.source || 'UI',
            timestamp_ms: Date.now(),
            duration_ms: payload.duration_ms ?? 0,
            details: payload.details,
            update_key: payload.update_key,
          });
        });
      return;
    }
    pushMockActivity({
      trace_id: tid,
      action_title: payload.action_title,
      module: payload.module,
      status: payload.status,
      message: payload.message,
      source: payload.source || 'UI',
      duration_ms: payload.duration_ms ?? 0,
      details: payload.details,
      update_key: payload.update_key,
    });
  },

  clearActivity(): void {
    if (isTauriRuntime()) {
      tauriActivityList.length = 0;
      emitTauriActivity();
      void invokeTauri('clear_activity_log').catch(() => undefined);
      return;
    }
    clearMockActivity();
  },

  subscribeActivity(fn: (events: ActivityEvent[]) => void): () => void {
    if (!isTauriRuntime()) {
      return subscribeMockActivity(fn);
    }
    tauriActivityListeners.add(fn);
    fn([...tauriActivityList]);
    if (!tauriActivityHydrated) {
      tauriActivityHydrated = true;
      void invokeTauri<ActivityEvent[]>('get_activity_log')
        .then((initial) => {
          hydrateTauriActivityEvents(initial);
        })
        .catch(() => undefined);
    }
    const unsubEvent = listenTauriEvent<ActivityEvent>('asrx://activity', (ev) => {
      pushTauriActivityEvent(ev);
    });
    return () => {
      unsubEvent();
      tauriActivityListeners.delete(fn);
    };
  },

  subscribeTelemetry(fn: (t: LiveTelemetry) => void): () => void {
    if (!isTauriRuntime()) {
      return startMockTelemetry(fn);
    }
    void invokeTauri<LiveTelemetry>('get_live_telemetry')
      .then((t) => fn(t))
      .catch(() => undefined);
    return listenTauriEvent<LiveTelemetry>('asrx://telemetry', fn);
  },

  async loadTableTabs<T>(fallback: T): Promise<T> {
    if (isTauriRuntime()) {
      try {
        const res = await invokeTauri<T | null>('load_table_tabs');
        return res ?? fallback;
      } catch {
        // Fallback to localStorage below
      }
    }
    try {
      const raw = localStorage.getItem('asrx.table_v2_tabs.v2');
      if (raw) return JSON.parse(raw) as T;
    } catch {
      // Ignore corrupt preview cache
    }
    return fallback;
  },

  async saveTableTabs<T>(store: T): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_table_tabs', { store });
      return;
    }
    try {
      localStorage.setItem('asrx.table_v2_tabs.v2', JSON.stringify(store));
    } catch {
      // Ignore storage quota errors in preview
    }
  },

  async loadHeaderConfig<T>(fallback: T): Promise<T> {
    if (isTauriRuntime()) {
      try {
        const res = await invokeTauri<T | null>('load_header_config');
        return res ?? fallback;
      } catch {
        // Fallback to localStorage below
      }
    }
    try {
      const raw = localStorage.getItem('asrx.header_config.v2');
      if (raw) return JSON.parse(raw) as T;
    } catch {
      // Ignore corrupt preview cache
    }
    return fallback;
  },

  async saveHeaderConfig<T>(config: T): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('save_header_config', { config });
      return;
    }
    try {
      localStorage.setItem('asrx.header_config.v2', JSON.stringify(config));
    } catch {
      // Ignore storage quota errors in preview
    }
  },

  // --- Stage 3 live backend commands ---

  async probeMatrix(url?: string): Promise<MatrixProbeResult> {
    if (isTauriRuntime()) {
      return invokeTauri<MatrixProbeResult>('probe_matrix_engine', { url });
    }
    pushMockActivity({
      trace_id: `tr-mtx-${Date.now()}`,
      action_title: 'Проверка движка MatriX',
      module: 'MatriX',
      status: 'ok',
      message: `Preview: ${url || 'http://127.0.0.1:8090'} (14 мс)`,
      source: 'Mock IPC',
      duration_ms: 14,
    });
    return {
      online: true,
      url: url || 'http://127.0.0.1:8090',
      version: 'MatriX.135 (preview)',
      ping_ms: 14,
      active_torrents: 2,
      error: null,
    };
  },

  async listMatrixTorrents(quietBootRetry = false): Promise<MediaRow[]> {
    if (isTauriRuntime()) {
      try {
        if (quietBootRetry && window.__TAURI_INTERNALS__?.invoke) {
          return (await window.__TAURI_INTERNALS__.invoke('list_matrix_torrents')) as MediaRow[];
        }
        return await invokeTauri<MediaRow[]>('list_matrix_torrents');
      } catch (err) {
        if (quietBootRetry) {
          const msg = err instanceof Error ? err.message : String(err);
          reportIpcEvent(
            'list_matrix_torrents',
            'retry',
            'Ожидание запуска MatriX',
            msg,
            0,
            'Стартовая синхронизация'
          );
        }
        return [];
      }
    }
    return getMockMediaRows();
  },

  async addMatrixTorrent(payload: AddTorrentPayload): Promise<MediaRow> {
    if (isTauriRuntime()) {
      return invokeTauri<MediaRow>('add_matrix_torrent', {
        link: payload.link,
        title: payload.title,
        category: payload.category,
      });
    }
    const cleanHash =
      payload.link.match(/btih:([0-9a-f]{32,40})/i)?.[1]?.toLowerCase() ||
      (/^[0-9a-f]{32,40}$/i.test(payload.link) ? payload.link.toLowerCase() : `preview${Date.now().toString(16)}`);
    const row: MediaRow = {
      id: `mtx-${cleanHash}`,
      title: payload.title || `Раздача ${cleanHash.slice(0, 8)}`,
      year: 2026,
      type: 'Фильм',
      raw_name: payload.link,
      studio: 'MatriX',
      tracker: 'Magnet',
      playlist: payload.category || 'Мой',
      quality: '1080p',
      hdr: 'SDR',
      kp: null,
      imdb: null,
      seeds: 24,
      leechers: 5,
      peers: 29,
      size_gb: 4.8,
      downloaded_gb: 0,
      speed_dl_mb: 0,
      speed_ul_mb: 0,
      progress: 0,
      ratio: 0,
      eta: 'Поток',
      status: 'Добавлено',
      date_ts: Date.now(),
      in_lib: true,
      watched: false,
      resume: '',
      opens: 0,
      poster_tint: '76, 194, 255',
      poster_code: (payload.title || 'MX').slice(0, 2).toUpperCase(),
      infohash: cleanHash,
      note: '',
      files: [],
      description: `Добавлено в предпросмотре: ${payload.link}`,
    };
    pushMockActivity({
      trace_id: `tr-add-${Date.now()}`,
      action_title: 'Добавлена раздача',
      module: 'MatriX',
      status: 'ok',
      message: `Добавлено: ${row.title}`,
      source: 'Mock IPC',
      duration_ms: 42,
    });
    return row;
  },

  async removeMatrixTorrent(infohash: string): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('remove_matrix_torrent', { infohash });
    }
  },

  async getMatrixStreamUrl(infohash: string, fileIndex = 1): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('get_matrix_stream_url', { infohash, fileIndex });
    }
    return `http://127.0.0.1:8090/stream?link=${encodeURIComponent(infohash)}&index=${fileIndex}&play`;
  },

  async searchTorrents(
    query: string,
    mirror?: string,
    preset?: SearchPresetId,
    options?: SearchQueryOptions
  ): Promise<MediaRow[]> {
    const effOpts = resolveEffectiveSearchOptions(query, options ?? DEFAULT_SEARCH_QUERY_OPTIONS);
    if (isTauriRuntime()) {
      return invokeTauri<MediaRow[]>('search_torrents', {
        query,
        mirror,
        preset,
        options: isSearchQueryOptionsDefault(effOpts) ? undefined : effOpts,
      });
    }
    const qClean = query.trim().replace(/^["«]+|["»]+$/g, '').trim().toLowerCase();
    const tokens = qClean.split(/\s+/).filter((w) => w.length >= 2);
    const base = preset === 'music' ? getMockMusicRows() : getMockMediaRows();
    const filtered = qClean
      ? base.filter((r) => {
          const hay = [
            r.title,
            r.raw_name,
            r.tracker,
            r.artist || '',
            r.album || '',
            effOpts.scope === 'all' ? r.description || '' : '',
          ]
            .join(' ')
            .toLowerCase();
          if (effOpts.match_mode === 'exact') return hay.includes(qClean);
          if (effOpts.match_mode === 'all') return tokens.every((t) => hay.includes(t));
          if (effOpts.match_mode === 'any') return tokens.some((t) => hay.includes(t));
          return hay.includes(qClean);
        })
      : [...base];
    const asc = effOpts.sort_dir === 'asc';
    filtered.sort((a, b) => {
      let ord = 0;
      if (effOpts.sort_by === 'date') ord = (b.date_ts || 0) - (a.date_ts || 0);
      else if (effOpts.sort_by === 'size') ord = (b.size_gb || 0) - (a.size_gb || 0);
      else if (effOpts.sort_by === 'name') ord = a.title.localeCompare(b.title, 'ru');
      else ord = (b.seeds || 0) - (a.seeds || 0);
      if (effOpts.sort_by === 'name') return asc ? ord : -ord;
      return asc ? -ord : ord;
    });
    const optsNote = isSearchQueryOptionsDefault(effOpts)
      ? ''
      : ` | ${effOpts.match_mode}/${effOpts.scope}/${effOpts.sort_by}:${effOpts.sort_dir}`;
    pushMockActivity({
      trace_id: `tr-srch-${Date.now()}`,
      action_title: 'Агрегированный поиск',
      module: 'Поиск',
      status: 'ok',
      message: `«${query}» (${preset || 'movies'}) — найдено ${filtered.length}${optsNote} (preview)`,
      source: preset === 'music' ? 'Парсеры + Трекеры (preview)' : 'RuTor + JacRed (preview)',
      duration_ms: 85,
    });
    return filtered;
  },

  async fetchTop24(period = '24h'): Promise<MediaRow[]> {
    if (isTauriRuntime()) {
      return invokeTauri<MediaRow[]>('fetch_top24', { period });
    }
    const base = getMockMediaRows().map((r, i) => ({
      ...r,
      id: `srch-top-${r.infohash || i}`,
      tracker: i % 2 === 0 ? 'RuTor' : r.tracker,
      studio: i % 2 === 0 ? 'RuTor' : r.studio,
      status: 'Найдено',
    }));
    pushMockActivity({
      trace_id: `tr-top24-${Date.now()}`,
      action_title: `RuTor Топ (${period})`,
      module: 'Топ',
      status: 'ok',
      message: `Загружено записей: ${base.length} (preview)`,
      source: `RuTor /top [${period}] (preview)`,
      duration_ms: 60,
    });
    return base;
  },

  async upsertMediaNote(infohash: string, note: string): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('upsert_media_note', { infohash, note });
    }
  },

  async toggleMediaFlag(infohash: string, field: 'in_lib' | 'watched' | 'liked', value: boolean): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('toggle_media_flag', { infohash, field, value });
    }
  },

  async getMediaStatesMap(): Promise<Record<string, { in_lib?: boolean; watched?: boolean; liked?: boolean; opens?: number; note?: string }>> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri('get_media_states_map');
      } catch {
        return {};
      }
    }
    return {};
  },

  async listHistoryRows(limit = 100): Promise<MediaRow[]> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<MediaRow[]>('list_history_rows', { limit });
      } catch {
        return [];
      }
    }
    return getMockMediaRows().slice(0, limit);
  },

  async clearHistoryRows(): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('clear_history_rows');
    }
  },

  async recordHistoryPlay(row: MediaRow): Promise<void> {
    if (isTauriRuntime() && row.infohash) {
      await invokeTauri('record_history_play', {
        infohash: row.infohash,
        title: row.title,
        payload: row,
      });
    }
  },

  async removeHistoryRow(infohash: string): Promise<void> {
    if (isTauriRuntime() && infohash) {
      await invokeTauri('remove_history_row', { infohash });
    }
  },

  async getP2pMessages(room?: string): Promise<P2pMessageRecord[]> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<P2pMessageRecord[]>('get_p2p_messages', { room });
      } catch {
        return readMockP2p();
      }
    }
    const all = readMockP2p();
    return room ? all.filter((m) => m.room === room) : all;
  },

  async postP2pMessage(room: string, author: string, text: string): Promise<P2pMessageRecord> {
    if (isTauriRuntime()) {
      return invokeTauri<P2pMessageRecord>('post_p2p_message', { room, author, text });
    }
    const list = readMockP2p();
    const rec: P2pMessageRecord = {
      id: Date.now(),
      room,
      author,
      time: new Date().toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' }),
      text,
    };
    try {
      localStorage.setItem(MOCK_P2P_STORAGE_KEY, JSON.stringify([...list, rec]));
    } catch {
      // ignore storage quota errors
    }
    return rec;
  },

  async inspectSidecars(): Promise<SidecarInfo[]> {
    if (isTauriRuntime()) {
      return invokeTauri<SidecarInfo[]>('inspect_sidecars');
    }
    return MOCK_SIDECARS;
  },

  async launchPlayerStream(url: string, customPath?: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('launch_player_stream', { url, customPath });
    }
    return `Preview libmpv: ${url}`;
  },

  async probeWebDav(url: string, username?: string, password?: string): Promise<WebDavProbeResult> {
    if (isTauriRuntime()) {
      return invokeTauri<WebDavProbeResult>('probe_webdav_endpoint', { url, username, password });
    }
    const ok = /^https?:\/\//i.test(url.trim());
    return {
      ok,
      status_code: ok ? 207 : 0,
      latency_ms: ok ? 62 : 0,
      message: ok ? `Preview: WebDAV доступен (HTTP 207, 62 мс)` : 'Укажите корректный URL WebDAV (http/https)',
    };
  },

  async listProfileSnapshotsMeta(): Promise<ProfileSnapshotMeta[]> {
    if (isTauriRuntime()) {
      return invokeTauri<ProfileSnapshotMeta[]>('list_profile_snapshots');
    }
    return loadMockSnapshots().map((s) => ({
      id: s.id,
      label: s.label,
      created_at: s.created_at,
      size_bytes: 2048,
    }));
  },

  async saveProfileSnapshotMeta(
    label: string,
    design: DesignConfig,
    layout: LayoutConfig
  ): Promise<ProfileSnapshotMeta[]> {
    if (isTauriRuntime()) {
      return invokeTauri<ProfileSnapshotMeta[]>('save_profile_snapshot', { label, design, layout });
    }
    return createMockSnapshot(label, design, layout).map((s) => ({
      id: s.id,
      label: s.label,
      created_at: s.created_at,
      size_bytes: 2048,
    }));
  },

  async loadProfileSnapshotPayload(
    id: string
  ): Promise<{ id: string; label: string; created_at: number; design?: DesignConfig; layout?: LayoutConfig }> {
    if (isTauriRuntime()) {
      return invokeTauri('load_profile_snapshot', { id });
    }
    const found = loadMockSnapshots().find((s) => s.id === id);
    if (!found) throw new Error('Снимок не найден');
    return found;
  },

  async deleteProfileSnapshotMeta(id: string): Promise<ProfileSnapshotMeta[]> {
    if (isTauriRuntime()) {
      return invokeTauri<ProfileSnapshotMeta[]>('delete_profile_snapshot', { id });
    }
    try {
      const next = loadMockSnapshots().filter((s) => s.id !== id);
      localStorage.setItem('asrx_argus_snapshots_v2', JSON.stringify(next));
      return next.map((s) => ({
        id: s.id,
        label: s.label,
        created_at: s.created_at,
        size_bytes: 2048,
      }));
    } catch {
      return [];
    }
  },

  async scanUserModules(): Promise<{ name: string; path: string; size_bytes: number }[]> {
    if (isTauriRuntime()) {
      return invokeTauri('scan_user_modules');
    }
    return [];
  },

  async exportProfileArchiveZip(): Promise<ProfileArchiveResult> {
    if (isTauriRuntime()) {
      return invokeTauri<ProfileArchiveResult>('export_profile_archive_zip');
    }
    pushMockActivity({
      trace_id: `tr-zip-${Date.now()}`,
      action_title: 'Архив профиля .zip',
      module: 'Бэкап',
      status: 'ok',
      message: 'Preview: архивация design+layout+settings+table+header доступна в Tauri-сборке',
      source: 'Mock IPC',
      duration_ms: 12,
    });
    return {
      path: 'UserData/Backups/AsrX_profile_preview.zip',
      files_count: 5,
      size_bytes: 18432,
    };
  },

  async revealUserDataFolder(): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('reveal_userdata_folder');
    }
    return 'Открытие папки UserData доступно в собранном Tauri-приложении';
  },

  // --- Stage 4 managed sidecars, updater, and safe external links ---

  async getRunningSidecars(): Promise<RunningSidecarInfo[]> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<RunningSidecarInfo[]>('get_running_sidecars');
      } catch {
        return [];
      }
    }
    return [...previewRunningSidecars.values()];
  },

  async startSidecar(id: string): Promise<RunningSidecarInfo> {
    if (isTauriRuntime()) {
      return invokeTauri<RunningSidecarInfo>('start_sidecar_process', { id });
    }
    const found = MOCK_SIDECARS.find((s) => s.id === id);
    if (!found || !found.found) {
      throw new Error(`Бинарник ${id} не найден рядом с AsrX.exe или в UserData/Bin/`);
    }
    const info: RunningSidecarInfo = {
      id,
      pid: 14000 + Math.floor(Math.random() * 9000),
      path: found.path,
    };
    previewRunningSidecars.set(id, info);
    pushMockActivity({
      trace_id: `tr-sc-start-${Date.now()}`,
      action_title: 'Запуск сайдкара',
      module: 'Sidecar',
      status: 'ok',
      message: `Preview: запущен ${id} (PID ${info.pid})`,
      source: 'Mock ProcessManager',
      duration_ms: 15,
    });
    return info;
  },

  async stopSidecar(id: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invokeTauri<boolean>('stop_sidecar_process', { id });
    }
    const had = previewRunningSidecars.delete(id);
    pushMockActivity({
      trace_id: `tr-sc-stop-${Date.now()}`,
      action_title: 'Остановка сайдкара',
      module: 'Sidecar',
      status: had ? 'ok' : 'warn',
      message: had ? `Preview: остановлен процесс ${id}` : `Preview: процесс ${id} не был запущен`,
      source: 'Mock ProcessManager',
      duration_ms: 10,
    });
    return had;
  },

  async checkAppUpdate(repo?: string, includePrereleases = true): Promise<AppUpdateCheckResult> {
    if (isTauriRuntime()) {
      return invokeTauri<AppUpdateCheckResult>('check_app_update', {
        repo,
        includePrereleases,
      });
    }
    pushMockActivity({
      trace_id: `tr-upd-${Date.now()}`,
      action_title: 'Проверка релизов GitHub',
      module: 'Обновление',
      status: 'ok',
      message: 'Preview: актуальная версия v1.6.96 (sasha89sp/TorrServerUI)',
      source: 'Mock GitHub Releases',
      duration_ms: 92,
    });
    return {
      current_version: '1.6.96',
      latest_version: 'v1.6.96',
      has_update: false,
      prerelease: includePrereleases,
      release_url: `https://github.com/${repo?.trim() || 'sasha89sp/TorrServerUI'}/releases`,
      asset_name: 'AsrX-tauri-windows-x64-portable.zip',
      asset_url: '',
      asset_size_bytes: 0,
      checksums_url: null,
      install_supported: false,
      notes_preview: 'Предпросмотр в браузере. Внутри Tauri-сборки доступна загрузка и горячая замена бинарника.',
      error: null,
    };
  },

  async downloadAndInstallUpdate(
    assetUrl: string,
    assetName: string,
    checksumsUrl?: string | null
  ): Promise<string> {
    if (!isTauriRuntime()) {
      throw new Error('Установка обновления доступна только в собранном приложении AsrX');
    }
    return invokeTauri<string>('download_and_install_app_update', {
      assetUrl,
      assetName,
      checksumsUrl: checksumsUrl || null,
    });
  },

  async cancelAppUpdate(): Promise<void> {
    if (!isTauriRuntime()) {
      return;
    }
    return invokeTauri<void>('cancel_app_update');
  },

  subscribeUpdateProgress(fn: (ev: UpdateProgressEvent) => void): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent<UpdateProgressEvent>('asrx://update-progress', fn);
  },

  async openUpdatesFolder(): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('open_updates_folder');
    }
    return 'Открытие папки UserData/Updates доступно в установленном приложении';
  },

  async getAboutBundle(): Promise<AboutBundlePayload> {
    if (isTauriRuntime()) {
      return invokeTauri<AboutBundlePayload>('get_about_bundle_cmd');
    }
    return {
      version: '1.6.96',
      changelog: '## [1.6.96]\n- **Фикс 2 ошибок компиляции Rust (`E0425`):**\n  - `hum_ytm.rs`: `module` → `module_key` в `log_module_event`.\n  - `libreget_bridge.rs`: добавлен импорт `ParsedHttpRequest` из `lan_bridge_http`.\n\n## [1.6.95]\n- **Пакет 4 — финальное закрытие остатков аудита:**\n  - `lan_bridge.rs`: поддержка `libffmpeg.so` на Android (`android_tools::tools_info().ffmpeg_path`).\n  - `mpv_ipc.rs`: проверка `child.try_wait()` в `hum_mpv_play` (нет ложного `Ok(pid)` при мгновенном падении).\n  - `music.rs`: потоковое сохранение треков с лимитом `200 МБ` и реальным расширением (`.flac`/`.m4a`/`.opus`/`.ogg`/`.wav`/`.mp3`).\n  - `rqbit_client.rs`: корректный перевод `speed_dl_mb`/`speed_ul_mb` из Мбит/с в МиБ/с.\n  - `metadata_open_ratings.rs`, `metadata_cascade.rs`: перебор следующих прокси-клиентов при пустом `HTTP 200`.\n  - `music_providers.rs`: единичный `404`/`timed out` больше не отправляет провайдера в 15-минутный cooldown.\n  - `commands.rs`: уникальный PID+counter `.tmp` в `atomic_write_json` без удаления целевого файла до `rename`.\n  - `commands_modules_ext.rs`: явное событие `error` в «Реальном мониторе» при сбое запуска VPN в `save_vpn_config`.\n  - `tabStateStore.ts`, `portableUiState.ts`, `tabPlaylistsStore.ts`, `argusCatalog.ts`, `modulesExtBridge.ts`, `BottomStatusBar.tsx`, `HeaderStatusBar.tsx`: сброс `memCache` после гидратации, дедуп `syncFavoritesItemKeys` и `setActiveLocalTabPlaylist`, `try/catch` вокруг `LITE_PRESET_RAW_JSON`, `isTauriRuntime()` preview-гарды и очистка `window` drag-листенеров при размонтировании.\n\n## [1.6.94]\n- **Пакет 3 — процессы, локальные мосты, аудиоплееры, инспектор и таблицы:**\n  - `process_mgr.rs`, `boot.rs`: проверка принадлежности PID бинарнику перед `kill_pid_tree`, `boot.rs` не перезапускает отключённые сайдкары.\n  - `hum_audio_proxy.rs`, `lan_bridge.rs`, `libreget_bridge.rs`: устойчивость цикла `accept()` к транзиентным ошибкам + `502 Bad Gateway` при отказе всех кодировщиков `ffmpeg remux`.\n  - `lan_bridge_sort.rs`, `matrix.rs`: точная граница слова `va ` (фильмы `Nova`/`Diva`/`Java`/`Lava` больше не скрываются как музыка).\n  - `hum_audio_chunk.rs`, `hum_lyrics.rs`, `torrent_bencode.rs`, `tv_remux.rs`, `updater_apply.rs`, `libreget_runner.rs`: честный `206` с `Content-Range`, нет 30-дневного кэша `not_found` LRCLIB при ошибке сети, `checked_add` в bencode, дренирование `stderr` `ffmpeg`, реальное ожидание `--wait-pid` на Windows, уникальный счётчик `lg_<ms>_<seq>`.\n  - `useMusicDeck.ts`, `useHumPlayer.ts`, `useLibreGetAudioPlayer.ts`: сброс `lastResolvedRawRef` и `currentTrack` в deps, сброс `resolvingTrackIdRef` в `stop()` и безопасный `removeFromQueue`, честный `isPlaying` и без двойного тоста.\n  - `RightInspector.tsx`, `UnifiedTableV2.tsx`, `ThemeQuickToggle.tsx`, `PlaylistItemsPane.tsx`, `PlaylistsSettingsPanel.tsx`, `tablePresets.ts`, `App.tsx`: фильтр «Только видео» для «Воспр.»/«Выбрать все», учёт `THEAD_H` при навигации стрелками, переворот меню тем вверх, сброс `checked` в плейлистах и запрет drop на тот же плейлист, различение подписей «Поиск», фильтрация `sortStack`, массовые действия `ReleasesControlBar` по `visibleRows`.\n\n## [1.6.93]\n- **Пакет 2 — сеть, VPN, Tor, WebDAV и безопасность:**\n  - `youtube_route.rs`: «Прямое» больше не считается не-Tor прокси — Hum/LibreGet корректно идут через Tor и не получают пустой список в `vpn_only`.\n  - `hum_ytm.rs`, `poster_proxy.rs`, `libreget_probe.rs`, `search.rs`: убраны утечки прямого трафика при строгом режиме `VPN`/`always` (плюс запрет кэширования fallback-коллекций Топа).\n  - `App.tsx`: `handleChangeWinProxyTarget` сразу перенаправляет системный прокси ОС при смене `AWG ↔ Tor`.\n  - `vpn_failover.rs`, `vpn_split.rs`, `vpn_parsers.rs`: watchdog уважает `auto_failover == false`, `is_lan_host` учитывает `172.16/12`, `169.254/16`, `[::1]`, сохраняется `user:pass` в `trojan://`/`hy2://`.\n  - `webdav_sync.rs`, `webdav_db.rs`: проверка чужого `.sync.lock`, ревизия не сдвигается при ошибках загрузки/слияния, учёт `updated_at` для плейлистов.\n  - `poster_proxy.rs`, `libreget_bridge.rs`, `lan_bridge_playback.rs`, `lan_security.rs`: SSRF-проверка каждого редиректа и потоковый лимит чтения, проверка `Origin` на `POST /api/download`, проверка `publish_tv_sync` на `/viewed` (`add`/`rem`/`delete`), декодирование `%2e`/`%2f`/`%5c` в `has_path_traversal`.\n\n## [1.6.92]\n- **Пакет 1 — исправление критичных крэшей, зависаний и потерь данных:**\n  - `metadata_cache.rs`, `metadata_ratings.rs`, `hum_stream_cache.rs`: устранён lost-wakeup deadlock (`Notify::notify_waiters()` заменён на `tokio::sync::watch::channel(false)`).\n  - `search_rutracker.rs`, `music_resolve.rs`: безопасные UTF-8 границы при срезах строк (исправлены паники на кириллице и JS SoundCloud).\n  - `db_trash.rs`, `commands_trash.rs`: безопасное восстановление из Корзины (`peek_trash_items` → удаление только успешно восстановленных ключей в транзакции; при оффлайн MatriX/ошибке запись остаётся в Корзине с предупреждением).\n  - `db_playlists_move.rs`: проверка существования целевого муз. плейлиста в `transfer_music_playlist_track`.\n  - `playlist_restore.rs`: добавлены `topic_url`, `kp_id`, `imdb_id` в `meta_record_to_missing_row`.\n  - `App.tsx`: устранён бесконечный цикл `resolve_media_metadata` при `selected_fetch_policy === \'always_refresh\'`, добавлена обработка ошибок в `act_favorite` и `executePendingDelete` (с откатом UI), нормализация `trashRows`.\n  - `DownloadsInspectorTabs.tsx`, `RightInspector.tsx`, `UnifiedTableV2.tsx`, `releaseHelpers.ts`, `tableCellValue.ts`, `useLibreGetWorkspace.ts`: защитные проверки `row.files`, `row.infohash`, `row.title`, `url`.\n\n## [1.6.91]\n- **Фикс сбоя при открытии вкладки «История» (`Cannot read properties of undefined (reading \'length\')`):**\n  - `db_media_pos.rs`: при автозаписи просмотра DLNA/LAN в `asrx_history` сохраняется полный объект `MediaRow` (включая `files: []`, `raw_name`, числовые и строковые поля).\n  - `db.rs`: `list_history` дополняет недостающие поля в уже существующих урезанных записях `asrx_history`.\n  - `App.tsx` (`mergeDbStates`), `RightInspector.tsx`, `tableCellValue.ts`: нормализация строк и защитные проверки `Array.isArray(row.files)` / `row.raw_name`.\n  - `ErrorBoundary.tsx`: запись стека и `componentStack` в «Реальный монитор» и показ в карточке ошибки.\n\n## [1.6.90]\n- **Фикс сборки CSS (`src/styles/argus-layout.css`):** исправлен разорванный блок `.z7-bar` (в `v1.6.87` внутрь него попал `.z7-bar.is-reordering-widgets`, из-за чего падал `@tailwindcss/vite` с `CssSyntaxError: Missing opening {`); убрано дублирование `overflow-x: auto`.\n\n## [1.6.89]\n- **Сохранение `topic_url`, `kp_id` и `imdb_id` в SQLite (`asrx_playlist_meta`):**\n  - `db_playlist_meta.rs`: добавлены колонки `topic_url`, `kp_id`, `imdb_id` (идемпотентные `ALTER TABLE`), сохранение без затирания непустых значений (`ON CONFLICT`), возврат в `get_playlist_meta_map` и `export_playlist_meta_for_ui`.\n  - `metadata_cascade.rs` + `metadata_ratings.rs`: поля `kp_id` и `topic_url` возвращаются в `ResolvedMetadata` (вкл. восстановленный `rec_url` и кэш `CachedRatings`).\n  - `metadata.ts`, `argus.ts`, `releaseHelpers.ts`, `sqliteMediaRows.ts`, `parityBridge.ts`, `tauriBridge.ts`, `App.tsx`: гидратация `topic_url`/`kp_id`/`imdb_id` при старте (включая мгновенный SQLite-кэш и `mergeDbStates`), запись при автосохранении и после очереди/клик-фетча/инспектора — повторные запросы сразу используют сохранённую тему RuTor без повторного поиска.\n\n## [1.6.88]\n- **Исправления по логу `v1.6.86` (транслит, `kp_xml`, дубли `isSeries` и `orig=`):**\n  - `metadata_translit.rs` + unit-тесты: лимит слов поднят `3 → 7` (`60` букв), добавлены русские предлоги/маркеры транслита (`" i "`, `" v "`, `" uznik"`, `" na "`, `" po "`, `" iz "`, `" ot "` и др.) — теперь `Garri Potter i uznik Azkabana` распознаётся и уходит в поиск.\n  - `metadata_ratings.rs`: автовосстановление RuTor `topic_url` разрешено и для распознанного транслита (`rutor_tr=...`), убран дубль `orig=unk | orig=unk`, исправлена подпись источника (`TVMaze` → `RuTor / KP` когда рейтинг пришёл из КП/RuTor).\n  - `metadata_open_ratings.rs`: повтор `kp_xml` через `300 мс` (тег `,r1`) при пустом ответе `-/-` с `HTTP 200`.\n  - `metadataBridge.ts` + `App.tsx`: `isLikelySeriesRow(target)` вместо `target.type === \'Сериал\'` и дедуп `inflightMetaRequests` по `ih:{infohash}` — устраняет парные IPC-вызовы `isSeries=true/false`.\n\n## [1.6.87]\n- **Нижний статус-бар: DnD всех виджетов без распорки, меню «Службы», «Питание» и мини-аудиоплеер:**\n  - `BottomStatusBar.tsx`, `argus-layout.css`: удалена внутренняя распорка (`flex: 1`) — все виджеты идут подряд и свободно перетаскиваются мышкой (`pointerType=mouse`, порог `6 px`, маркер вставки, сохранение в `layout.bottom_status_widgets`, лог в «Реальный монитор»); шестерёнка закреплена справа с горизонтальным скроллом на узких экранах.\n  - Новый `QuickStatusPopovers.tsx`: добавлены раскрывающиеся вверх портальные виджеты **`services`** («Браузер · Службы» с копированием и обновлением статуса), **`power`** («Питание / ОЗУ» `3×2` + `Win Прокси` с общим синхронным состоянием) и **`mini_player`** (управление `◀/▶/▶|`, название трека, поповер с обложкой, перемоткой, лайком, звуком, текстом и стопом).\n  - `argus.ts`, `BarsConfigSubPanel.tsx`, `LeftSidebar.tsx`, `App.tsx`, `litePresetSnapshot.ts`: общие `sharedPowerModes`/`sharedMiniAudio`/`handleSharedTogglePower`/`winProxyTarget`, миграция `asrx.bottom_status_extras_v1`.\n\n## [1.6.86]\n- **Улучшения стабильности DLNA и Smart TV:**\n  - `dlna_remote.rs`: `GetPositionInfo` и `GetTransportInfo` выполняются параллельно через `tokio::join!` (время худшего опроса снижено с `5.4 с` до `3.2 с`).\n  - `dlna_server.rs`: автоматический перевход в SSDP multicast при смене `lan_ip` (после сна, смены Wi-Fi или переключения VPN) и повторная попытка бинда, если старт прошёл без multicast.\n  - `dlna_ssdp.rs`: расширено определение старых ТВ (`LG LA/LB/LN/LM/LW/LS/LK/LD`, `Sony KDL-*`, `webOS 1/2`, `bravia internet`) с Rust unit-тестами.\n  - `DlnaRemoteBar.tsx`: полноценный `220 мс` debounce для `Seek` (вкл. кнопки `-30с` / `+30с` и ползунок), чтобы старые ТВ не получали серию конкурирующих запросов (`701`/`429`).\n  - `App.tsx`: при отправке музыки на DLNA ТВ из `MusicDeckBar` теперь открывается пульт `DlnaRemoteBar` (с логом в «Реальный монитор»).\n\n## [1.6.85]\n- **Строгий парсинг года, кэш `v11` и защита от «франкенштейна» в метаданных:**\n  - Новый модуль `metadata_parse.rs` (с Rust unit-тестами): приоритет года в скобках `(YYYY)` / `(2023-2026)` и `[YYYY]` (правильно парсит `1917 (2019)` и `2012 (2009)`), определение происхождения `OriginHint` (`ru`/`foreign`/`unk`), безопасная UTF-8 очистка релизных хвостов (`от ExKinoRay`, `| D, P | HDrezka Studio`), единый допуск года `max_year_diff_for_query` (`±1` для 1-словных), `is_recent_release_year` (`12 ч` TTL для новинок без оценок).\n  - Единый ключ кэша `v11|` с `disambig` (`en_title`) в **обоих** модулях (`metadata_ratings.rs` и `metadata_cascade.rs`) — устраняет коллизии омонимов вроде «Праздники (2023)» vs «Праздники / Holi Day (2023)».\n  - Запрет статей без года в `metadata_ruwiki.rs`, кандидатов без года в `metadata_open_ratings.rs` и `metadata_cascade.rs`, сверка года внутри `fetch_cinemeta_by_id` с логом `rejected(year:...)` и сбросом невалидного `imdb_id`, запрет смешивания несовместимых по году кандидатов в `merge_cascade_meta`.\n  - В «Реальный монитор» добавлен тег `orig=ru|foreign|unk`.\n\n## [1.6.84]\n- **Размер значков действий до 200%, динамическая граница описания и закрытие левой панели до края:**\n  - Добавлен отдельный параметр и ползунок `expandedIconScalePct` («Размер значков действий», `80%..200%`, шаг `5%`) в `tableV2.ts`, `mediaText.ts`, `tablePresets.ts`, `RowSizeSliders.tsx`, `TablesConfigSubPanel.tsx`, `TableV2Modal.tsx` — масштабирует **только** векторные SVG-иконки действий и кнопки (`TableCellRenderer.tsx`, `argus-table.css`), не меняя шрифт названия.\n  - В `UnifiedTableV2.tsx` ширина `action_btn`-колонок подстраивается под масштаб значков (без обрезки), а горизонтальная граница между верхней строкой и описанием плавно опускается по мере роста значков (всегда сохраняя `>= 40 px` под описание).\n  - В `LeftSidebar.tsx`, `App.tsx`, `EdgeRestoreHandle.tsx` и `argus-layout.css` добавлено закрытие левой панели перетаскиванием до края (`rawW < 110 px`, без потери `left_nav_px`), двойной клик по разделителю и язычок возврата посередине края (клик и вытягивание к центру, вкл. `swapped`-режим; скрыт при `nav_position=top` и `android`).\n\n## [1.6.83]\n- **Перетаскивание ВСЕХ верхних виджетов, выпадающие «Топы» (Фильмы и LibreGet) и закрытие правой панели до края:**\n  - **Drag & Drop всех виджетов (`HeaderStatusBar.tsx`, `topStatusRegistry.ts`):** `module_vpn`, `theme_toggle`, `context_status`, `hum_proxy`/`hum_engine`/`hum_buffer`, `lg_queue`/`lg_ytdlp`/`lg_bridge`, `movies_top`, `libreget_top` и все карточки/чипы переведены в единый перетаскиваемый список `perSection[section]` (pointer-drag с порогом `6 px`, вертикальная линия вставки, защита от случайного клика, сохранение в `localStorage` и лог в «Реальный монитор»).\n  - **Виджеты «Топы» вместо полос (`ActiveTopFeedWidget.tsx`, `topFeedsCatalog.ts`, `App.tsx`, `LibreGetView.tsx`):** старые полосы `MoviesTopBar` и `LibreGetTopBar` полностью удалены; весь выбор подборок (Фильмы: 8 топов + поиск + «Моя библиотека»; LibreGet: 12 видео- и 12 аудио-подборок + сброс) перенесён в компактные раскрывающиеся виджеты. Выбор плейлиста в «Фильмах» автоматически выходит из Топа; на карточке «Плейлист» при активном топе добавлено приглушение.\n  - **Закрытие правой панели перетаскиванием до края + язычок возврата (`EdgeRestoreHandle.tsx`, `PanelSplitter.tsx`, `App.tsx`, `argus-layout.css`):** при `rawW < 140 px` панель тускнеет и скрывается без потери сохранённой ширины `inspector_px`; двойной клик по разделителю сворачивает/возвращает панель; добавлен язычок посередине края (клик и вытягивание к центру, работает и на узких/touch экранах и в `swapped`-режиме); добавлена иконка `chevron-left` в `ArgusIcon.tsx`.\n  - Миграция `asrx.top_status_drag_all_v1` и обновление `litePresetSnapshot.ts`.\n\n## [1.6.82]\n- **Пресет «Лайт» по умолчанию, автоприменение v7 и очистка чекбоксов (`litePresetSnapshot.ts`, `argusCatalog.ts`, `tablePresets.ts`, `App.tsx`):**\n  - Перенесён обновлённый пользовательский пресет «Лайт» (вкл. `active_playlist` во всех 5 разделах, `tab_center_slots.settings.widgets=false`, `releases::pl:favorites`, закреплённый `season_episodes` и `act_pick_files` в `releases::pl:mine`, порядок кнопок в `history`, `offline_downloads.quick_1/2=false`).\n  - Выключены `select_cb` и сброшен `checkboxMode: "always" → "hover"` во всех 17 вкладках (`litePresetSnapshot.ts` + миграция `asrx.hide_table_cb_v3`), удалён неиспользуемый `doubleClickAction`, исправлены `releases.sortStack` (`added_at:desc`), `kp`/`imdb` (`>=62 px`) и узкие ширины в `releases::feed`/`releases::pl:favorites`/`offline_downloads`.\n  - Пресет `lite` («Лайт») установлен по умолчанию (`DEFAULT_LAYOUT.active_workspace_preset_id`), `buildBuiltinLitePreset()` читает снимок без искажений разовыми миграциями (`skipOneTimeMigrations=true`), миграция `asrx.lite_preset_sync_v7` сразу применяет новый «Лайт» у пользователей с активным `lite`.\n\n## [1.6.81]\n- **Исправления по логу `v1.6.80` и пресету `Лайт`:**\n  - Устранён тройной дубль `resolve_media_metadata` при «Обновить инфо» (`RightInspector.tsx`: ключ сессии строго по `infohash`, без повторного запуска при смене `year`/`title`).\n  - Добавлены `inflight`-дедуп и 30-секундный cooldown для `refresh_torrent_seeds` (`App.tsx`).\n  - Очередь метаданных останавливается при переходе в «Настройки» (`App.tsx`).\n  - Ограничен таймаут `matrix::get_torrent_info` внутри `inspect_torrent_files` до `1200 мс` (`commands_media.rs`).\n  - Добавлен сессионный негативный кэш `FAILED_POSTER_URLS` в `PosterThumb` (`TableCellRenderer.tsx`) — `404` постеры не перезапрашиваются при каждом переключении вкладок.\n  - 15-минутный cooldown недоступных муз. провайдеров (`Drivemusic`, `Sefon`, `Hitmotop`) теперь сохраняется на диск (`cache/music_provider_cooldowns.json`, `music_providers.rs`).\n  - В `DLNA::SSDP` добавлены счётчики диагностики `sockets / probes / udp / locs / xml` (`dlna_ssdp.rs`, `commands_tv.rs`).\n  - Выключен `select_cb` для `libreget` в `litePresetSnapshot.ts`, добавлен короткий `data-log-action="Виджеты и сводка →"` (`TablesConfigSubPanel.tsx`).\n\n## [1.6.80]\n- **Свежая дата при добавлении в `★ Избранное` / плейлист из встроенного поиска, `Топ 24ч` и «Истории» (`src/App.tsx`):** добавлен единый хелпер `isFreshAddSource()` с учётом `inlineTabFeed` (`releases`, `offline_downloads`, `music`), `search_and_top`/`search`/`top` и `history`. Теперь новинки из поиска и «Истории» получают текущую дату и появляются в самом верху списка, а перенос и копирование между плейлистами по-прежнему сохраняют исходную дату `added_at`.\n- **Непрозрачный фон меню виджета «Плейлист» (`ActivePlaylistWidget.tsx`):** несуществующие переменные `var(--bg-elev)` / `var(--border-strong)` заменены на `var(--bg-elevated)` / `var(--border-modal)`.\n\n## [1.6.79]\n- **Кликабельный виджет «Активный плейлист» в верхнем статус-баре (`ActivePlaylistWidget.tsx`, `topStatusRegistry.ts`, `HeaderStatusBar.tsx`, `App.tsx`):** показывает выбранный плейлист и счётчик записей во всех 5 медиа-разделах (`Фильмы`, `Торренты`, `Муз. плейлисты`, `Hum`, `LibreGet`), в режимах карточек 64 px и компактной полосы. По клику открывает выпадающее меню поверх экрана (портал `document.body`, без обрезки) для быстрого переключения плейлиста и перехода в «Настройки → Плейлисты». Включён по умолчанию (разовая миграция `asrx.top_status_add_active_pl_v1`), можно скрывать/передвигать в «Виджеты (верх)».\n\n## [1.6.78]\n- **Единая настройка сводки и виджетов (`TablesConfigSubPanel.tsx`, `TablesPanelsSettingsPanel.tsx`, `TableV2Modal.tsx`):** убрана неработающая дублирующая вкладка «Сводка» из настроек таблиц и добавлена кнопка перехода «Виджеты и сводка →» — единый источник истины теперь «Виджеты (верх)» (вкл. «В библиотеке»).\n- **Исправления по логам и скриншотам (`commands.rs`, `App.tsx`, `commands_media.rs`, `music_providers.rs`, `tableCatalog.ts`):** создание окна встроенного браузера/трейлера переведено на главный поток (`run_on_main_thread`) с ASCII-резервным профилем `%LOCALAPPDATA%\\AsrX` до отката на Direct (`HRESULT 0x8007139F`); плитка `Lampa TV` подсвечивает пустой плейлист (`Мой · пусто (0)`); таймаут автопоиска файлов без `topic_url` снижен с 5 с до 2.5 с; добавлен 15-минутный cooldown для недоступных муз. провайдеров (`403`/DNS/таймаут); увеличена ширина колонок `КП` / `IMDb` (`58 → 62 px`, `min 48 → 52`).\n\n## [1.6.77]\n- **Атомарный перенос и копирование в плейлистах с сохранением даты добавления (`db_playlists_move.rs`, `commands_playlists.rs`, `commands_music_ext.rs`, `App.tsx`, `PlaylistsSettingsPanel.tsx`):** добавлены транзакционные команды `transfer_torrent_playlist` и `transfer_music_playlist_track`. При переносе и копировании между плейлистами (включая `★ Избранное`) сохраняется исходная дата `added_at`; при добавлении из «Поиска» ставится текущее время. Локальные вкладки (`Офлайн`, `Hum`, `LibreGet`) не менялись.\n\n## [1.6.76]\n- **Фикс синтаксической ошибки JSX (`src/App.tsx`):** восстановлено открытие `{tracePopOpen && (` перед `<ActivityTracePopover />`, случайно удалённое при чистке `BulkPlaylistMovePopover` в `v1.6.74` (ошибка `TS1381` в CI).\n\n## [1.6.75]\n- **Фикс сборки TypeScript (`useDlnaRemote.ts`):** заменены 3 недопустимых вызова `logUiAction(..., "info")` на валидные `ActivityStatus` (`"ok"` / `"warn"`), устранены ошибки `TS2345` в CI.\n- **Защита от ложного закрытия пульта ТВ (`useDlnaRemote.ts`):** проверка смены `track_uri` теперь декодирует `&amp;`/`%20` и не закрывает пульт на собственных путях моста (`/tv-remux/`, `/offline/`, `/stream/`, `/play/`).\n\n## [1.6.74]\n- **Библиотека плейлистов в «Настройки → Плейлисты» (в стиле закладок Firefox):** удалено модальное окно `PlaylistsManagerModal.tsx`, добавлен полноценный 2-панельный раздел (`PlaylistsSettingsPanel.tsx`, `PlaylistTreeSidebar.tsx`, `PlaylistItemsPane.tsx`, `playlistFoldersStore.ts`) для всех 5 коллекций (`Фильмы`, `Офлайн загрузки`, `Муз. плейлисты`, `Hum`, `LibreGet`) с вложенными папками/подпапками, DnD плейлистов и записей (Ctrl/Alt — копирование), Shift-выбором, переносом/копированием/созданием/удалением из плейлиста, карточкой деталей, политикой старта, `Lampa TV` и импортом/экспортом Slint/JSON/M3U.\n- **Чистые таблицы без чекбоксов и массовых баров:** скрыта колонка `select_cb` (миграция `asrx.hide_table_cb_v2`), удалены `BulkPlaylistMovePopover.tsx` и полосы массового выбора над рабочими таблицами (`ReleasesControlBar`, `DownloadsControlBar`, `HumView`, `LibreGetView`), при этом сохранены `★ Избранное`, одиночная кнопка `в плейлист` и селект активного плейлиста в `compact`.\n- **Фиксы шапки, статус-бара и метаданных:** `row1_left` в `UnifiedHeader.tsx` теперь сортируется по `w.order`, в `BarsConfigSubPanel.tsx` добавлены бейджи вкладок и подсказка о скрытом «Команды 1», в `HeaderStatusBar.tsx` закреплена кнопка `Скрыть` справа (без обрезки), `+ Альбомы` в `Фильмах` переименованы в `+ Топы / подборки`, исправлен порядок хуков в `UnifiedTableV2.tsx`, а ключ кэша метаданных (`v10|`) разводит омонимы с разным латинским названием (например `Праздники` vs `Праздники / Holi Day`).\n\n## [1.6.73]\n- **Комплексная доработка DLNA / Smart TV (14 исправлений):** убраны ложные срабатывания `is_legacy_tv` (токены `ue`/`un`/`ps` и современные 4K ТВ), выделен неблокирующий мульти-NIC SSDP-поиск (`dlna_ssdp.rs`) с параллельной загрузкой XML, добавлены индивидуальные профили совместимости на каждый ТВ (`DownloadsLampaPanel.tsx`, `parityBridge.ts`), таймаут `12 с` и парсинг реальной `Duration` в `ffmpeg probe` (шкала/≥90%/следующая серия в remux), опциональный HDR10→SDR `zscale+tonemap` с откатом, TTL-кэш кодировщиков/фильтров `ffmpeg`, кэшированное извлечение `.srt` со сдвигом таймкодов в Rust (`tv_remux_srt.rs`), реальные `UpdateID` и `childCount` в `dlna_server.rs`, `spawn_blocking` для дискового скана, резервный порт `8091–8096`, нормализация absolute-form HTTP URI и честный `Accept-Ranges`, защита от `403` на внешних HTTPS-ссылках, автозакрытие пульта при `NO_MEDIA_PRESENT`/смене `track_uri`/недоступности ТВ и троттлинг лога `GetVolume`.\n\n## [1.6.72]\n- **Массовый выбор и перенос между плейлистами во всех 5 медиа-вкладках (`BulkPlaylistMovePopover.tsx`, `tablePresets.ts`, `argus-table.css`, `tabPlaylistsStore.ts`, `App.tsx`, `ReleasesControlBar.tsx`, `DownloadsControlBar.tsx`, `HumView.tsx`, `LibreGetView.tsx`):** включена колонка выбора с чекбоксами по наведению/выделению (`checkboxMode: "selection"`, тач-видимость и «Выбрать все» в шапке) в *Фильмах*, *Офлайн загрузках*, *Муз. плейлистах*, *Hum* и *LibreGet*; добавлены панель массовых действий и единый поповер `Перенести…` / `+ Копировать` / `Создать и перенести` / `Убрать` с автоочисткой выделения и трассировкой в «Реальный монитор».\n\n## [1.6.71]\n- **Исправление перемотки DLNA Smart TV и ошибок `701` (`dlna_cast.rs`, `dlna_remote.rs`, `commands_tv.rs`, `lan_bridge.rs`, `lan_security.rs`, `useDlnaRemote.ts`, `DlnaRemoteBar.tsx`):** `dlna_cast_url` принимает `start_secs` и при `remux` сразу передаёт `&ss=` без ошибочных вызовов `dlna_seek(701)`; `seek_tv` и `send_set_uri_and_play` проверяют `GetTransportInfo` и повторяют `701` только при `TRANSITION`, не переводя рабочий прямой поток в `remux` на быстрых перемотках; убрана гонка `poll()` с `seeking`, добавлен дедуп `onMouseUp`/`onTouchEnd`/`onKeyUp`, а семафор `remux` расширен до 3 слотов с ожиданием 2.5 с и пропуском `HEAD`-проб (убраны `429`).\n- **Надёжное запоминание позиции по сериям, пульт ТВ и `remember_position` (`db_episodes.rs`, `db_media_pos.rs`, `commands_playback.rs`, `useDlnaRemote.ts`, `App.tsx`):** добавлен `get_media_episode_position` и восстановление сохранённого времени конкретной серии из `asrx_episode_progress`; снят вечный блок отката позиции при перемотке назад с физического пульта ТВ; соблюдается флаг `remember_position`, сохранение сбрасывается при размонтировании пульта, прокинуты `file_name` и `total_episodes`, а `startTrackedPolling` стабилизирован на `2000 мс`.\n\n## [1.6.70]\n- **Общие «История» и «Корзина» + личное приоритетное «★ Избранное» во всех вкладках (`Фильмы`, `Офлайн загрузки`, `Муз. плейлисты`, `Hum`, `LibreGet`):** убран отдельный раздел «Избранное» из левого меню, «История и Избранное» переименовано в «История». В каждой медиа-вкладке закреплён защищённый системный плейлист «★ Избранное» первым в списке (без авто-миграции старых записей), клик по ★/♥ добавляет и убирает строго из «★ Избранного» текущей вкладки, Lampa TV и новые пользователи стартуют с «★ Избранного», добавлена память последнего открытого плейлиста и политика запуска (*Последний / Всегда ★ / Все / Конкретный*).\n- **Явное перемещение «Переместить в…» (`⇄`) и «Поделиться» + автоочистка поиска (`PlaylistPickerPopover.tsx`, `RightInspector.tsx`, `AddTorrentModal.tsx`, `App.tsx`):** добавлена кнопка перемещения между плейлистами (добавляет в целевой и убирает из текущего) при сохранении мульти-плейлист чекбоксов для Lampa TV; кнопка «Поделиться» дополняет magnet-ссылку параметром `&dn=`, `AddTorrentModal` подставляет имя из `&dn=`, а поиск автоматически очищается после успешного добавления magnet/`.torrent`.\n- **3 бесключевых фикса конвейера метаданных (`metadata_ratings.rs`, `metadata_ruwiki.rs`, `App.tsx`):** `kp_xml` имеет приоритет над рейтингом RuTor HTML, на чистых латинских названиях пропускается `wbsearchentities` (`wd:skip(latin)`), добавлен `lookup_ruwiki_meta_diag` (`rw:miss`/`rw:429`/`rw:cooldown_429`), и скрабятся устаревшие запечённые годы `year === 2025`.\n\n## [1.6.69]\n- **Бесключевой перезапуск конвейера метаданных (RuWikipedia → QID → cached `wbgetentities`):** добавлен единый модуль `metadata_ruwiki.rs` (один запрос `langlinks|pageprops|extracts|pageimages` с фильтром не-медиа и проверкой года), а `metadata_wikidata.rs` переведён на кэшированный `lookup_wikidata_by_qid` вместо массового `wbsearchentities` (убирает шторм `HTTP 429`).\n- **Автовосстановление `topic_url` на RuTor и чистые годы (`metadata_rutor_lookup.rs`, `search_*.rs`, `rqbit_client.rs`, `metadata_match.rs`):** убран синтетический год `2025` из парсеров (`unwrap_or(0)`), добавлены хвосты `web-rip`/`rip-hevc` в очистку названий, и добавлено автовосстановление `topic_url` с `rutor.info`/`rutor.is` по точному `infohash` или строгому совпадению названия и года.\n- **Гигиена кэшей `v9`/`v3`, защита от `429` и перезапись по кнопке «Обновить инфо» (`metadata_cascade.rs`, `metadata_ratings.rs`, `metaCheckedStore.ts`, `RightInspector.tsx`, `App.tsx`):** дисковые кэши подняты до `v9|`, кэши проверок фронта — до `v3`/`v2`, временные ошибки (`429`/таймаут/WAF) больше не пишутся как промах, очередь ограничена до `2` потоков (`18/24` элементов), а «Обновить инфо» запускает `forceRefresh=true` с полной перезаписью постера, оценок, года и описания.\n\n## [1.6.68]\n- **Портал «Недавние запросы» и слой шапки (`DualSearchBar.tsx`, `argus-layout.css`):** список истории поиска и фильтров вынесен в портал `document.body` (`position: fixed`, расчёт от поля ввода и клампинг по экрану), а `.z3-header` поднят до `z-index: 40` (выше липких колонок `32` и шестерёнки `34`).\n- **Точность метаданных по году, инспектор и старт `AWG` (`App.tsx`, `RightInspector.tsx`, `metadata_wikidata.rs`, `metadata_open_ratings.rs`, `metadata_ratings.rs`):** год включён в ключи и сопоставление метаданных (`Праздники 2023 ≠ 2026`), `resolvedMeta` в `RightInspector` привязан к `row.id` (без утечки чужого постера при смене строки), авто-запрос инспектора ждёт `enginesBooted`, фоновый `top24` на других вкладках стартует после подъёма движков/`AWG`, `lookup_ruwiki_en_title` проверяет медиа-статьи и год через `extracts` (отсекая `Праздники → Holiday` и старые экранизации), а для однословных запросов в IMDb Suggest и Cinemeta допуск года сужен до `±1`.\n- **Автоскрытие дублирующей колонки `peers` (`tablePresets.ts`):** разовая мягкая миграция `asrx.hide_dup_peers_v1` скрывает `peers` на `releases`, где уже видима `seeds` (колонка остаётся доступной в каталоге).',
      credits: [
        { name: 'TorrServer / MatriX', author: 'YouROK', role: 'Потоковый торрент-сервер', license: 'GPL-3.0', url: 'https://github.com/YouROK/TorrServer' },
        { name: 'Hum (YouTube Music Player)', author: 'melihgurlek', role: 'Лёгкий YouTube Music плеер, LRCLIB тексты, бесконечное радио и prefetching', license: 'GPL-3.0-or-later', url: 'https://github.com/melihgurlek/hum' },
        { name: 'LibreGet', author: 'OpenSelena', role: 'Универсальный загрузчик видео/аудио/галерей, мост браузера и cookies', license: 'GPL-3.0-or-later', url: 'https://github.com/OpenSelena/libreget' },
        { name: 'gallery-dl', author: 'mikf', role: 'Загрузка фото- и арт-галерей с 100+ площадок', license: 'GPL-2.0', url: 'https://codeberg.org/mikf/gallery-dl' },
        { name: 'amnezia-box (sing-box + AWG)', author: 'AmneziaVPN & SagerNet', role: 'Универсальный VPN-движок (AmneziaWG, VLESS/Reality, VMess, Trojan, Hy2, SS, маршрутизация)', license: 'GPL-3.0-or-later', url: 'https://github.com/amnezia-vpn/amnezia-box' },
        { name: 'LRCLIB', author: 'tranxuanthang', role: 'Каталог синхронизированных (LRC) и обычных текстов песен', license: 'MIT', url: 'https://lrclib.net' },
        { name: 'librqbit / rqbit', author: 'ikatson', role: 'Встроенный офлайн торрент-клиент', license: 'Apache-2.0', url: 'https://github.com/ikatson/rqbit' },
        { name: 'mpv / libmpv', author: 'mpv-player', role: 'Видео- и аудиоплеер с аппаратным ускорением и IPC', license: 'GPL-2.0 / LGPL-2.1', url: 'https://mpv.io/' },
        { name: 'Tauri v2', author: 'Tauri Programme', role: 'Кроссплатформенный desktop-каркас', license: 'MIT / Apache-2.0', url: 'https://tauri.app/' },
        { name: 'AmneziaWG', author: 'AmneziaVPN', role: 'Обфусцированный WireGuard-туннель', license: 'GPL-3.0', url: 'https://github.com/amnezia-vpn/amneziawg-go' },
        { name: 'Tor / lyrebird', author: 'The Tor Project', role: 'Анонимная маршрутизация и obfs4', license: 'BSD-3-Clause', url: 'https://www.torproject.org/' },
      ],
    };
  },

  async getDiagnosticsSnapshot(): Promise<DiagnosticsSnapshot> {
    if (isTauriRuntime()) {
      return invokeTauri<DiagnosticsSnapshot>('get_diagnostics_snapshot');
    }
    return {
      ui_cpu_pct: 0.4,
      ui_ram_mb: 112.5,
      matrix_online: true,
      matrix_ping_ms: 14,
      matrix_version: 'MatriX (preview)',
      matrix_ram_mb: 98.4,
      matrix_cache_mb: 184,
      rqbit_online: true,
      rqbit_ram_mb: 42.0,
      rqbit_count: 1,
      dl_bps: 0,
      ul_bps: 0,
      free_disk_gb: 142.8,
      running_sidecars_count: 1,
      crash_log_exists: false,
      crash_log_content: '',
      app_log_lines: [
        'INFO  AsrX (Browser Preview mode)',
        'INFO  Для реальных метрик PID, RAM, логов и дисков откройте настольное приложение AsrX.exe',
      ],
    };
  },

  async runSystemSelfCheck(): Promise<SelfCheckItem[]> {
    if (isTauriRuntime()) {
      return invokeTauri<SelfCheckItem[]>('run_system_self_check_cmd');
    }
    return [
      { id: 'db', label: 'SQLite app_data.db (WAL)', status: 'OK', detail: 'Preview режим (localStorage)' },
      { id: 'userdata', label: 'Запись в UserData', status: 'OK', detail: 'Доступно в браузере' },
      { id: 'matrix', label: 'Движок MatriX', status: 'OK', detail: 'Симулятор активен' },
      { id: 'rqbit', label: 'Офлайн-загрузчик rqbit', status: 'OK', detail: 'Симулятор активен' },
      { id: 'mpv', label: 'Видеоплеер mpv / libmpv', status: 'WARN', detail: 'Внешний .exe проверяется только в Windows-сборке' },
    ];
  },

  async runDiagnosticsOneClickFix(): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('run_diagnostics_one_click_fix');
    }
    return 'Preview: WAL синхронизирован, временные файлы проверены';
  },

  async clearCrashLog(): Promise<boolean> {
    if (isTauriRuntime()) {
      return invokeTauri<boolean>('clear_crash_log');
    }
    return true;
  },

  async exportDiagnosticsReport(format: 'md' | 'json', eventsCount: number): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('export_diagnostics_report', { format, eventsCount });
    }
    return `AsrX_diag_preview.${format}`;
  },

  async readLogSourceTail(
    source: 'app' | 'vpn' | 'vpn_check' | 'tor' | 'crash',
    maxLines = 250
  ): Promise<string[]> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<string[]>('read_log_source_tail', { source, maxLines });
      } catch {
        return [];
      }
    }
    return [`Preview режим: чтение файла "${source}" доступно только в собранном приложении AsrX.`];
  },

  async getSessionPassport(): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('get_session_passport');
    }
    return '';
  },

  async exportUnifiedLogBundle(): Promise<{ path: string; events_count: number; size_bytes: number }> {
    if (isTauriRuntime()) {
      return invokeTauri<{ path: string; events_count: number; size_bytes: number }>(
        'export_unified_log_bundle'
      );
    }
    const events = getMockActivity();
    const lines = [
      'AsrX Unified Log Bundle (Browser Preview)',
      `Events: ${events.length} / 10000`,
      '',
      ...events.map(
        (e) =>
          `[${new Date(e.timestamp_ms).toISOString()}] [${e.status.toUpperCase()}] [${e.module}] [${e.source}] ${e.action_title} — ${e.message} (${e.duration_ms} ms) | #${e.trace_id}`
      ),
    ];
    const blob = new Blob([lines.join('\n')], { type: 'text/plain;charset=utf-8' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = 'AsrX_full_log_preview.txt';
    a.click();
    return { path: 'AsrX_full_log_preview.txt (скачано)', events_count: events.length, size_bytes: blob.size };
  },

  async openExternalUrl(
    url: string,
    opts?: { forceExternal?: boolean; title?: string }
  ): Promise<void> {
    const trimmed = url.trim();
    if (!/^https?:\/\//i.test(trimmed)) {
      throw new Error('Разрешены только http:// и https:// ссылки');
    }
    if (isTauriRuntime()) {
      const mode = getBrowserOpenMode();
      if (!opts?.forceExternal && mode === 'internal') {
        try {
          await invokeTauri('open_in_app_browser', {
            url: trimmed,
            title: opts?.title ?? null,
          });
          return;
        } catch {
          // Fallback to system browser if built-in WebView window cannot open.
        }
      }
      await invokeTauri('open_external_url', { url: trimmed });
      return;
    }
    pushMockActivity({
      trace_id: `tr-url-${Date.now()}`,
      action_title: 'Внешняя ссылка',
      module: 'Система',
      status: 'ok',
      message: `Preview: ${trimmed}`,
      source: 'Mock Launcher',
      duration_ms: 4,
    });
  },

  // --- Slint-compatible SQLite Playlists & Import/Export ---

  async listPlaylistsState(): Promise<PlaylistsStatePayload> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<PlaylistsStatePayload>('list_playlists_state');
      } catch (firstErr) {
        await new Promise((resolve) => window.setTimeout(resolve, 120));
        return await invokeTauri<PlaylistsStatePayload>('list_playlists_state').catch(() => {
          throw firstErr instanceof Error ? firstErr : new Error(String(firstErr));
        });
      }
    }
    return readMockPlaylists();
  },

  async createPlaylist(name: string): Promise<PlaylistRecord> {
    if (isTauriRuntime()) {
      return invokeTauri<PlaylistRecord>('create_playlist', { name });
    }
    const state = readMockPlaylists();
    const rec: PlaylistRecord = {
      id: `pl_${Date.now()}`,
      name: name.trim(),
      is_system: false,
      revision: 1,
      updated_at: Math.floor(Date.now() / 1000),
      position: state.playlists.length,
      sort_mode: 'new',
      count: 0,
    };
    state.playlists.push(rec);
    state.links[rec.id] = [];
    saveMockPlaylists(state);
    return rec;
  },

  async renamePlaylist(id: string, name: string): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('rename_playlist', { id, name });
      return;
    }
    const state = readMockPlaylists();
    const target = state.playlists.find((p) => p.id === id);
    if (target) target.name = name.trim();
    saveMockPlaylists(state);
  },

  async deletePlaylist(id: string): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('delete_playlist', { id });
      return;
    }
    const state = readMockPlaylists();
    state.playlists = state.playlists.filter((p) => p.id !== id || p.is_system);
    delete state.links[id];
    saveMockPlaylists(state);
  },

  async reorderPlaylists(ids: string[]): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('reorder_playlists', { ids });
      return;
    }
    const state = readMockPlaylists();
    const map = new Map(state.playlists.map((p) => [p.id, p]));
    state.playlists = ids
      .map((id, idx) => {
        const item = map.get(id);
        return item ? { ...item, position: idx } : null;
      })
      .filter((x): x is PlaylistRecord => Boolean(x));
    saveMockPlaylists(state);
  },

  async setPlaylistSortMode(id: string, sortMode: string): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('set_playlist_sort_mode', { id, sortMode });
      return;
    }
    const state = readMockPlaylists();
    const target = state.playlists.find((p) => p.id === id);
    if (target) target.sort_mode = sortMode;
    saveMockPlaylists(state);
  },

  async toggleTorrentPlaylist(playlistId: string, torrentHash: string, assigned: boolean): Promise<void> {
    const h = torrentHash.trim().toLowerCase();
    if (isTauriRuntime()) {
      await invokeTauri('toggle_torrent_playlist', { playlistId, torrentHash: h, assigned });
      return;
    }
    const state = readMockPlaylists();
    const cur = new Set(state.links[playlistId] || []);
    if (assigned) cur.add(h);
    else cur.delete(h);
    state.links[playlistId] = [...cur];
    const target = state.playlists.find((p) => p.id === playlistId);
    if (target) target.count = cur.size;
    saveMockPlaylists(state);
  },

  async transferTorrentPlaylist(
    fromPlaylistId: string | null,
    toPlaylistId: string,
    torrentHash: string,
    removeSource: boolean,
    preserveDate = true
  ): Promise<number> {
    const h = torrentHash.trim().toLowerCase();
    if (isTauriRuntime()) {
      return invokeTauri<number>('transfer_torrent_playlist', {
        fromPlaylistId,
        toPlaylistId,
        torrentHash: h,
        removeSource,
        preserveDate,
      });
    }
    const state = readMockPlaylists();
    const now = Math.floor(Date.now() / 1000);
    const linkDates = { ...(state.link_dates || {}) };
    let effTs = now;
    if (preserveDate) {
      const fromTs = fromPlaylistId ? linkDates[fromPlaylistId]?.[h] : 0;
      if (fromTs && fromTs > 0) {
        effTs = fromTs;
      } else {
        let minTs = 0;
        for (const m of Object.values(linkDates)) {
          const ts = m?.[h] || 0;
          if (ts > 0 && (minTs === 0 || ts < minTs)) minTs = ts;
        }
        if (minTs > 0) effTs = minTs;
      }
    }
    const dstSet = new Set(state.links[toPlaylistId] || []);
    const alreadyInDst = dstSet.has(h);
    dstSet.add(h);
    state.links[toPlaylistId] = [...dstSet];
    if (!alreadyInDst) {
      linkDates[toPlaylistId] = { ...(linkDates[toPlaylistId] || {}), [h]: effTs };
    }
    const dstTarget = state.playlists.find((p) => p.id === toPlaylistId);
    if (dstTarget) dstTarget.count = dstSet.size;
    if (removeSource && fromPlaylistId && fromPlaylistId !== toPlaylistId) {
      const srcArr = (state.links[fromPlaylistId] || []).filter((x) => x !== h);
      state.links[fromPlaylistId] = srcArr;
      if (linkDates[fromPlaylistId]) {
        const copy = { ...linkDates[fromPlaylistId] };
        delete copy[h];
        linkDates[fromPlaylistId] = copy;
      }
      const srcTarget = state.playlists.find((p) => p.id === fromPlaylistId);
      if (srcTarget) srcTarget.count = srcArr.length;
    }
    state.link_dates = linkDates;
    saveMockPlaylists(state);
    return effTs;
  },

  async reorderPlaylistTorrents(playlistId: string, hashes: string[]): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('reorder_playlist_torrents', { playlistId, hashes });
      return;
    }
    const state = readMockPlaylists();
    state.links[playlistId] = hashes.map((h) => h.toLowerCase());
    const target = state.playlists.find((p) => p.id === playlistId);
    if (target) target.sort_mode = 'manual';
    saveMockPlaylists(state);
  },

  async importPlaylistsFromSlintDb(dbPath?: string): Promise<PlaylistImportReport | null> {
    if (isTauriRuntime()) {
      return invokeTauri<PlaylistImportReport | null>('import_playlists_from_slint_db', { dbPath });
    }
    throw new Error('Выбор и чтение файла app_data.db доступны в установленном Tauri-приложении.');
  },

  async exportPlaylistsJson(): Promise<PlaylistExportResult> {
    if (isTauriRuntime()) {
      return invokeTauri<PlaylistExportResult>('export_playlists_json');
    }
    const state = readMockPlaylists();
    const linksArr = Object.entries(state.links).flatMap(([playlist_id, hashes]) =>
      hashes.map((torrent_hash, position) => ({ playlist_id, torrent_hash, position, added_at: Math.floor(Date.now() / 1000) }))
    );
    const blob = new Blob([JSON.stringify({ format: 'asrx_playlists_v1', playlists: state.playlists, links: linksArr }, null, 2)], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = 'asrx_playlists.json';
    a.click();
    return { path: 'asrx_playlists.json (скачано)', playlists_count: state.playlists.length, items_count: linksArr.length };
  },

  async importPlaylistsJson(jsonPath?: string): Promise<PlaylistImportReport | null> {
    if (isTauriRuntime()) {
      return invokeTauri<PlaylistImportReport | null>('import_playlists_json', { jsonPath });
    }
    throw new Error('Импорт JSON с диска доступен в установленном Tauri-приложении.');
  },

  async exportPlaylistsM3u(playlistName: string, items: [string, string][]): Promise<PlaylistExportResult> {
    if (isTauriRuntime()) {
      return invokeTauri<PlaylistExportResult>('export_playlists_m3u', { playlistName, items });
    }
    const lines = ['#EXTM3U'];
    for (const [title, hash] of items) {
      lines.push(`#EXTINF:-1,${title}`);
      lines.push(`http://127.0.0.1:8090/stream?link=${encodeURIComponent(hash)}&index=1&play`);
    }
    const blob = new Blob([lines.join('\n')], { type: 'audio/x-mpegurl' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `${playlistName || 'asrx'}.m3u`;
    a.click();
    return { path: `${playlistName || 'asrx'}.m3u (скачано)`, playlists_count: 1, items_count: items.length };
  },

  async restoreMissingPlaylistTorrents(
    items: { infohash: string; playlist_name: string }[]
  ): Promise<{
    rows: MediaRow[];
    resolved: number;
    pending: number;
    failed: number;
    matrix_online: boolean;
  }> {
    if (isTauriRuntime()) {
      return invokeTauri('restore_missing_playlist_torrents', { items });
    }
    return {
      rows: [],
      resolved: 0,
      pending: 0,
      failed: 0,
      matrix_online: true,
    };
  },

  async loadPlaylistMetaCache(): Promise<Record<string, CachedPlaylistMeta>> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<Record<string, CachedPlaylistMeta>>('load_playlist_meta_cache');
      } catch {
        return {};
      }
    }
    return {};
  },

  async savePlaylistMetaEntry(record: {
    infohash: string;
    title: string;
    year?: number;
    type?: string;
    studio?: string;
    tracker?: string;
    quality?: string;
    hdr?: string;
    size_gb?: number;
    files?: string[];
    poster_url?: string | null;
    kp?: number | null;
    imdb?: number | null;
    description?: string | null;
    topic_url?: string | null;
    kp_id?: number | null;
    imdb_id?: string | null;
    source?: string;
  }): Promise<number> {
    if (isTauriRuntime()) {
      return invokeTauri<number>('save_playlist_meta_entry', { record }).catch(() => 0);
    }
    return 1;
  },

  // --- Recycle Bin («Корзина») ---

  async listTrashItems(): Promise<MediaRow[]> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<MediaRow[]>('list_trash_items');
      } catch {
        return [];
      }
    }
    return readMockTrash().map((x) => ({
      ...x.row,
      id: `trash-${x.item_key}`,
      trash_key: x.item_key,
      trash_source: x.source_tab,
      trash_playlist_id: x.playlist_id || '',
      status: 'В корзине',
    }));
  },

  async moveToTrash(items: TrashMoveItemInput[]): Promise<number> {
    if (items.length === 0) return 0;
    if (isTauriRuntime()) {
      return invokeTauri<number>('move_to_trash', { items });
    }
    const existing = readMockTrash();
    const map = new Map(existing.map((e) => [e.item_key, e]));
    for (const item of items) {
      map.set(item.item_key, { ...item, deleted_at: Date.now() });
    }
    const next = [...map.values()].slice(-500);
    saveMockTrash(next);
    return items.length;
  },

  async restoreTrashItems(itemKeys: string[]): Promise<RestoredTrashEntry[]> {
    const cleanKeys = itemKeys.map((k) => (k.startsWith('trash-') ? k.slice(6) : k));
    if (cleanKeys.length === 0) return [];
    if (isTauriRuntime()) {
      return invokeTauri<RestoredTrashEntry[]>('restore_trash_items', { itemKeys: cleanKeys });
    }
    const keySet = new Set(cleanKeys);
    const cur = readMockTrash();
    const restored: RestoredTrashEntry[] = [];
    const kept: MockTrashRecord[] = [];
    for (const entry of cur) {
      if (keySet.has(entry.item_key)) {
        restored.push({
          item_key: entry.item_key,
          source_tab: entry.source_tab,
          playlist_id: entry.playlist_id || '',
          row: entry.row,
        });
      } else {
        kept.push(entry);
      }
    }
    saveMockTrash(kept);
    return restored;
  },

  async deleteTrashItems(itemKeys: string[]): Promise<number> {
    const cleanKeys = itemKeys.map((k) => (k.startsWith('trash-') ? k.slice(6) : k));
    if (cleanKeys.length === 0) return 0;
    if (isTauriRuntime()) {
      return invokeTauri<number>('delete_trash_items', { itemKeys: cleanKeys });
    }
    const keySet = new Set(cleanKeys);
    const cur = readMockTrash();
    const kept = cur.filter((x) => !keySet.has(x.item_key));
    saveMockTrash(kept);
    return cur.length - kept.length;
  },

  async emptyTrash(): Promise<number> {
    if (isTauriRuntime()) {
      return invokeTauri<number>('empty_trash');
    }
    const cur = readMockTrash();
    saveMockTrash([]);
    return cur.length;
  },

  // --- Built-in rqbit REST commands ---

  async rqbitProbe(): Promise<boolean> {
    if (isTauriRuntime()) {
      return invokeTauri<boolean>('rqbit_probe');
    }
    return true;
  },

  async rqbitListTorrents(): Promise<MediaRow[]> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<MediaRow[]>('rqbit_list_torrents');
      } catch {
        return [];
      }
    }
    return [];
  },

  async rqbitAddTorrent(link: string): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('rqbit_add_torrent', { link });
    }
  },

  async rqbitControlTorrent(idOrHash: string, action: 'pause' | 'start' | 'delete' | 'forget'): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('rqbit_control_torrent', { idOrHash, action });
    }
  },

  async revealDownloadsFolder(subpath?: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('reveal_downloads_folder', { subpath });
    }
    return 'Открытие папки загрузок доступно в установленном Tauri-приложении';
  },

  async pickAndAddTorrentFile(target: 'matrix' | 'rqbit', category?: string): Promise<MediaRow | Record<string, unknown> | null> {
    if (isTauriRuntime()) {
      return invokeTauri<MediaRow | Record<string, unknown> | null>('pick_and_add_torrent_file', { target, category });
    }
    throw new Error('Выбор локального .torrent файла доступен в установленном Tauri-приложении.');
  },

  async readClipboardText(): Promise<string> {
    if (isTauriRuntime()) {
      try {
        return await invokeTauri<string>('read_clipboard_text');
      } catch {
        return '';
      }
    }
    if (typeof navigator !== 'undefined' && navigator.clipboard?.readText) {
      try {
        return await navigator.clipboard.readText();
      } catch {
        return '';
      }
    }
    return '';
  },

  async writeClipboardText(text: string): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('write_clipboard_text', { text });
      return;
    }
    if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return;
    }
    throw new Error('Буфер обмена недоступен');
  },

  async detectExternalPlayers(): Promise<{ name: string; path: string; kind: string }[]> {
    if (isTauriRuntime()) {
      return invokeTauri<{ name: string; path: string; kind: string }[]>('detect_external_players');
    }
    return [];
  },

  async pickExternalPlayer(pickApp?: boolean): Promise<string | null> {
    if (isTauriRuntime()) {
      return invokeTauri<string | null>('pick_external_player', { pickApp });
    }
    return null;
  },

  async openLocalRqbitFile(
    rqbitId: string,
    fileIndex = 0,
    customPlayerPath?: string,
    startSecs?: number,
    title?: string,
    playerMode?: 'embedded_mpv' | 'external_exe' | 'system_default'
  ): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('open_local_rqbit_file', {
        rqbitId,
        fileIndex,
        customPlayerPath,
        startSecs: startSecs && startSecs >= 5 ? Math.floor(startSecs) : null,
        title: title ?? null,
        playerMode: playerMode ?? null,
      });
    }
    return `Preview локального файла rqbit #${rqbitId}`;
  },

  async refreshMatrixTorrent(infohash: string): Promise<MediaRow | null> {
    if (isTauriRuntime()) {
      return invokeTauri<MediaRow>('get_matrix_torrent_info', { infohash });
    }
    return null;
  },

  async inspectTorrentFiles(
    infohash: string,
    allowCache = true,
    topicUrl?: string
  ): Promise<{ files: string[]; source: string; media_type?: string }> {
    if (isTauriRuntime()) {
      return invokeTauri<{ files: string[]; source: string; media_type?: string }>(
        'inspect_torrent_files',
        { infohash, allowCache, topicUrl: topicUrl?.trim() || null }
      );
    }
    return { files: [], source: 'preview' };
  },

  async getLanStreamUrl(infohash: string, fileIndex = 1, fileName?: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('get_lan_stream_url', { infohash, fileIndex, fileName: fileName ?? null });
    }
    return `http://127.0.0.1:8091/stream/${encodeURIComponent(fileName || 'video.mkv')}?link=${encodeURIComponent(infohash)}&index=${fileIndex}&play`;
  },

  async verifyRqbitFiles(rqbitId: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('verify_rqbit_files', { rqbitId });
    }
    return `Preview: проверка файлов rqbit #${rqbitId} завершена`;
  },

  async captureMonitorScreenshot(context?: ScreenshotContextPayload): Promise<SessionScreenshotMeta> {
    if (isTauriRuntime()) {
      return invokeTauri<SessionScreenshotMeta>('capture_monitor_screenshot', {
        context: context ?? {},
      });
    }
    const ts = Date.now();
    const meta: SessionScreenshotMeta = {
      id: `shot-preview-${ts}`,
      path: `preview://screenshot-${ts}.png`,
      file_name: `asrx_preview_${ts}.png`,
      timestamp_ms: ts,
      width: 1280,
      height: 720,
      capture_method: 'Preview Mock',
      summary: `Вкладка: ${context?.active_tab || 'app'} (preview)`,
    };
    pushMockActivity({
      trace_id: `tr-f9-${ts}`,
      action_title: 'Скриншот окна (F9)',
      module: 'Скриншот',
      status: 'ok',
      message: `Preview: ${meta.summary}`,
      source: 'Preview Mock',
      duration_ms: 15,
    });
    return meta;
  },

  async listSessionScreenshots(sinceMs?: number): Promise<SessionScreenshotMeta[]> {
    if (isTauriRuntime()) {
      return invokeTauri<SessionScreenshotMeta[]>('list_session_screenshots_cmd', {
        sinceMs: typeof sinceMs === 'number' && sinceMs > 0 ? sinceMs : null,
      });
    }
    return [];
  },

  async copySessionScreenshotsClipboard(sinceMs?: number): Promise<ScreenshotCopyResult> {
    if (isTauriRuntime()) {
      return invokeTauri<ScreenshotCopyResult>('copy_session_screenshots_clipboard', {
        sinceMs: typeof sinceMs === 'number' && sinceMs > 0 ? sinceMs : null,
      });
    }
    return {
      count: 0,
      width: 0,
      height: 0,
      stitched: false,
      message: 'Склейка и копирование скриншотов доступны в установленном Tauri-приложении (F9)',
    };
  },

  async readScreenshotDataUrl(filePath: string): Promise<string> {
    if (isTauriRuntime()) {
      return invokeTauri<string>('read_screenshot_data_url', { filePath });
    }
    return '';
  },

  subscribeNotifications(fn: (item: AppNotificationItem) => void): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent<AppNotificationItem>('asrx://notification', fn);
  },

  subscribeVpnStateChanged(fn: (changed: boolean) => void): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent<boolean>('asrx://vpn-state-changed', fn);
  },

  subscribeWebviewSleep(fn: (sleeping: boolean) => void): () => void {
    if (!isTauriRuntime()) return () => undefined;
    return listenTauriEvent<boolean>('asrx://webview-sleep', fn);
  },

  async setWebviewAudioActive(active: boolean): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri('set_webview_audio_active', { active }).catch(() => undefined);
    }
  },
};

const MOCK_PLAYLISTS_KEY = 'asrx.playlists.v1';

function readMockPlaylists(): PlaylistsStatePayload {
  const defaultFavorites = {
    id: 'favorites',
    name: '★ Избранное',
    is_system: true,
    revision: 1,
    updated_at: 1,
    position: -1,
    sort_mode: 'new',
    count: 0,
  };
  const defaultMusicFavorites = {
    id: 'mpl-favorites',
    name: '★ Избранное',
    source_url: '',
    created_at: 1,
    updated_at: 1,
    track_count: 0,
  };
  try {
    const raw = localStorage.getItem(MOCK_PLAYLISTS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as PlaylistsStatePayload;
      if (parsed && Array.isArray(parsed.playlists)) {
        const hasFav = parsed.playlists.some((p) => p.id === 'favorites');
        const playlists = hasFav ? parsed.playlists : [defaultFavorites, ...parsed.playlists];
        const links = { ...(parsed.links || {}) };
        if (!links.favorites) links.favorites = [];
        const musicList = Array.isArray(parsed.music_playlists) ? parsed.music_playlists : [];
        const hasMusicFav = musicList.some((m) => m.id === 'mpl-favorites');
        const music_playlists = hasMusicFav ? musicList : [defaultMusicFavorites, ...musicList];
        return { ...parsed, playlists, links, music_playlists };
      }
    }
  } catch {
    // ignore corrupt preview cache
  }
  return {
    playlists: [
      defaultFavorites,
      { id: 'mine', name: 'Мой', is_system: true, revision: 1, updated_at: 1, position: 0, sort_mode: 'new', count: 0 },
      { id: 'shared', name: 'Общее', is_system: true, revision: 1, updated_at: 1, position: 1, sort_mode: 'new', count: 0 },
    ],
    links: { favorites: [], mine: [], shared: [] },
    music_playlists: [defaultMusicFavorites],
  };
}

function saveMockPlaylists(state: PlaylistsStatePayload): void {
  try {
    localStorage.setItem(MOCK_PLAYLISTS_KEY, JSON.stringify(state));
  } catch {
    // ignore storage quota errors
  }
}

const MOCK_TRASH_KEY = 'asrx.trash.v1';

interface MockTrashRecord extends TrashMoveItemInput {
  deleted_at: number;
}

function readMockTrash(): MockTrashRecord[] {
  try {
    const raw = localStorage.getItem(MOCK_TRASH_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as MockTrashRecord[];
      if (Array.isArray(parsed)) return parsed;
    }
  } catch {
    // ignore corrupt preview cache
  }
  return [];
}

function saveMockTrash(items: MockTrashRecord[]): void {
  try {
    localStorage.setItem(MOCK_TRASH_KEY, JSON.stringify(items));
  } catch {
    // ignore storage quota errors
  }
}

const previewRunningSidecars = new Map<string, RunningSidecarInfo>([
  ['matrix', { id: 'matrix', pid: 18420, path: './TorrServer-windows-amd64.exe' }],
]);


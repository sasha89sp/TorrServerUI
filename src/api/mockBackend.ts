import {
  DEFAULT_DESIGN,
  DEFAULT_LAYOUT,
  DEFAULT_SETTINGS,
  DEMO_MEDIA_ROWS,
  DEMO_MUSIC_ROWS,
  DEMO_SERVICES,
} from '../data/argusCatalog';
import type {
  ActivityEvent,
  AppSettingsSplit,
  DesignConfig,
  LayoutConfig,
  LiveTelemetry,
  MediaRow,
  ProfileSnapshot,
  ServiceItem,
} from '../types/argus';

const KEYS = {
  design: 'asrx_argus_design_v2',
  layout: 'asrx_argus_layout_v2',
  settings: 'asrx_argus_settings_v2',
  snapshots: 'asrx_argus_snapshots_v2',
};

const MAX_EVENTS = 10_000;
const MAX_TRACES = 3_000;
const MAX_SNAPSHOTS = 5;

let nextEventId = 1;
const traceEvents: ActivityEvent[] = [];
const traceListeners = new Set<(events: ActivityEvent[]) => void>();

function safeParse<T>(raw: string | null, fallback: T): T {
  if (!raw) return structuredClone(fallback);
  try {
    return { ...structuredClone(fallback), ...JSON.parse(raw) };
  } catch {
    return structuredClone(fallback);
  }
}

export function loadMockDesign(): DesignConfig {
  const base = safeParse<DesignConfig>(localStorage.getItem(KEYS.design), DEFAULT_DESIGN);
  return {
    ...DEFAULT_DESIGN,
    ...base,
    grid: { ...DEFAULT_DESIGN.grid, ...(base.grid || {}) },
    capsules: { ...DEFAULT_DESIGN.capsules, ...(base.capsules || {}) },
    sizes: { ...DEFAULT_DESIGN.sizes, ...(base.sizes || {}) },
    decorators: { ...DEFAULT_DESIGN.decorators, ...(base.decorators || {}) },
    icon_system: {
      ...DEFAULT_DESIGN.icon_system,
      ...(base.icon_system || {}),
      splash: { ...DEFAULT_DESIGN.icon_system.splash, ...(base.icon_system?.splash || {}) },
      header: { ...DEFAULT_DESIGN.icon_system.header, ...(base.icon_system?.header || {}) },
      os_icon: { ...DEFAULT_DESIGN.icon_system.os_icon, ...(base.icon_system?.os_icon || {}) },
    },
  };
}

export function saveMockDesign(design: DesignConfig): void {
  localStorage.setItem(KEYS.design, JSON.stringify(design));
}

export function loadMockLayout(): LayoutConfig {
  const base = safeParse<LayoutConfig>(localStorage.getItem(KEYS.layout), DEFAULT_LAYOUT);
  return {
    ...DEFAULT_LAYOUT,
    ...base,
    zones: { ...DEFAULT_LAYOUT.zones, ...(base.zones || {}) },
  };
}

export function saveMockLayout(layout: LayoutConfig): void {
  localStorage.setItem(KEYS.layout, JSON.stringify(layout));
}

export function loadMockSettings(): AppSettingsSplit {
  const base = safeParse<AppSettingsSplit>(localStorage.getItem(KEYS.settings), DEFAULT_SETTINGS);
  return {
    schema_version: 2,
    portable: { ...DEFAULT_SETTINGS.portable, ...(base.portable || {}) },
    device_local: { ...DEFAULT_SETTINGS.device_local, ...(base.device_local || {}) },
  };
}

export function saveMockSettings(settings: AppSettingsSplit): void {
  localStorage.setItem(KEYS.settings, JSON.stringify(settings));
}

export function loadMockSnapshots(): ProfileSnapshot[] {
  try {
    const raw = localStorage.getItem(KEYS.snapshots);
    return raw ? (JSON.parse(raw) as ProfileSnapshot[]) : [];
  } catch {
    return [];
  }
}

export function createMockSnapshot(label: string, design: DesignConfig, layout: LayoutConfig): ProfileSnapshot[] {
  const list = loadMockSnapshots();
  list.unshift({
    id: `snap_${Date.now()}`,
    label,
    created_at: Date.now(),
    design: structuredClone(design),
    layout: structuredClone(layout),
  });
  const trimmed = list.slice(0, MAX_SNAPSHOTS);
  localStorage.setItem(KEYS.snapshots, JSON.stringify(trimmed));
  return trimmed;
}

export function pushMockActivity(ev: Omit<ActivityEvent, 'id' | 'timestamp_ms'>): ActivityEvent[] {
  const now = Date.now();
  if (ev.update_key) {
    const idx = traceEvents.findIndex((e) => e.update_key === ev.update_key && e.trace_id === ev.trace_id);
    if (idx >= 0) {
      traceEvents[idx] = { ...traceEvents[idx], ...ev, timestamp_ms: now };
      emitTraces();
      return [...traceEvents];
    }
  }
  traceEvents.push({ ...ev, id: nextEventId++, timestamp_ms: now });
  if (traceEvents.length > MAX_EVENTS) {
    traceEvents.splice(0, traceEvents.length - MAX_EVENTS);
  }
  const traceIds = new Set<string>();
  for (let i = traceEvents.length - 1; i >= 0; i--) {
    traceIds.add(traceEvents[i].trace_id);
    if (traceIds.size > MAX_TRACES) {
      traceEvents.splice(0, i);
      break;
    }
  }
  emitTraces();
  return [...traceEvents];
}

export function clearMockActivity(): void {
  traceEvents.length = 0;
  emitTraces();
}

export function getMockActivity(): ActivityEvent[] {
  return [...traceEvents];
}

function emitTraces(): void {
  const snapshot = [...traceEvents];
  traceListeners.forEach((fn) => fn(snapshot));
}

export function subscribeMockActivity(fn: (events: ActivityEvent[]) => void): () => void {
  traceListeners.add(fn);
  fn([...traceEvents]);
  return () => traceListeners.delete(fn);
}

// Seed initial activity traces so the trace popover & monitor feel alive immediately
function seedInitialTraces(): void {
  if (traceEvents.length > 0) return;
  const t1 = 'tr-boot-01';
  pushMockActivity({
    trace_id: t1,
    action_title: 'Запуск AsrX (Preview)',
    module: 'Система',
    status: 'ok',
    message: 'Профиль design.json v2 и layout.json v2 загружены из localStorage',
    source: 'Mock IPC',
    duration_ms: 14,
    details: 'Среда: браузерный Live Preview (window.__TAURI_INTERNALS__ отсутствует).',
  });
  pushMockActivity({
    trace_id: t1,
    action_title: 'Запуск AsrX (Preview)',
    module: 'Иконка',
    status: 'ok',
    message: 'Кэш микрокубиков 18×18 собран (0.0% CPU в простое)',
    source: 'AsrxIconCanvas',
    duration_ms: 6,
  });
  const t2 = 'tr-search-02';
  pushMockActivity({
    trace_id: t2,
    action_title: 'Топ 24ч · Поиск',
    module: 'Поиск',
    status: 'ok',
    message: 'RuTor: получено 100 раздач',
    source: 'rutor.info',
    duration_ms: 412,
  });
  pushMockActivity({
    trace_id: t2,
    action_title: 'Топ 24ч · Поиск',
    module: 'Поиск',
    status: 'warn',
    message: 'RuTracker: медленный ответ через зеркало, переход на JacRed',
    source: 'rutracker.org',
    duration_ms: 820,
    details: 'Задержка > 500 мс (янтарная тепловая подсветка в Реальном мониторе).',
  });
  pushMockActivity({
    trace_id: t2,
    action_title: 'Топ 24ч · Поиск',
    module: 'Сервер',
    status: 'ok',
    message: 'Готово: 6 демо-записей и 4 трека отображены',
    source: 'TorrServer :8090',
    duration_ms: 95,
  });
}

const isTauriEnv =
  typeof window !== 'undefined' &&
  typeof (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ !== 'undefined';

if (!isTauriEnv) {
  seedInitialTraces();
}

export function getMockMediaRows(): MediaRow[] {
  return structuredClone(DEMO_MEDIA_ROWS);
}

export function getMockMusicRows(): MediaRow[] {
  return structuredClone(DEMO_MUSIC_ROWS);
}

export function getMockServices(): ServiceItem[] {
  return structuredClone(DEMO_SERVICES);
}

export function startMockTelemetry(fn: (t: LiveTelemetry) => void): () => void {
  let awgMode: 'on' | 'auto' | 'off' = 'auto';
  const emit = () => {
    const jitter = (base: number, amp: number) => Math.max(0, base + (Math.random() - 0.5) * amp);
    fn({
      online: true,
      server_url: 'http://127.0.0.1:8090',
      dl_bps: Math.round(jitter(24_800_000, 6_000_000)),
      ul_bps: Math.round(jitter(3_100_000, 900_000)),
      cache_bytes: Math.round(jitter(192_000_000, 18_000_000)),
      ping_ms: Math.round(jitter(26, 14)),
      cpu_pct: Number(jitter(2.8, 1.8).toFixed(1)),
      ram_mb: Math.round(jitter(184, 14)),
      awg_mode: awgMode,
      tor_on: false,
      webdav_rev: 0,
      active_torrents: 2,
      offline_count: 3,
      free_disk_gb: 142.8,
      vpn_dl_bps: Math.round(jitter(1_150_000, 650_000)),
      vpn_ul_bps: Math.round(jitter(140_000, 80_000)),
      vpn_session_bytes: 47_300_000,
      vpn_active_conns: 3,
    });
  };
  emit();
  const timer = window.setInterval(emit, 1500);
  return () => window.clearInterval(timer);
}

/**
 * Lightweight runtime trace context shared by activityLogger, tauriBridge, and activityFormat.
 * Connects UI clicks to follow-up IPC calls, snapshots live screen state on errors/freezes,
 * and toggles session-scoped Deep Log mode without flooding normal sessions.
 */

export interface UiSnapshotData {
  tab?: string;
  subTab?: string;
  playlist?: string;
  rowsTotal?: number;
  rowsVisible?: number;
  query?: string;
  selected?: string;
  audio?: string;
  net?: string;
}

const DEEP_LOG_KEY = 'asrx.deep_log.v1';
const CLICK_WINDOW_MS = 2500;
const SENSITIVE_ARG_RE = /pass|secret|cookie|token|key|auth|private|preshared|uri|magnet/i;

let lastClickTraceId = '';
let lastClickLabel = '';
let lastClickAtMs = 0;
let uiProvider: (() => UiSnapshotData) | null = null;

export function recordClickTrace(traceId: string, label: string): void {
  lastClickTraceId = traceId;
  lastClickLabel = label.slice(0, 60);
  lastClickAtMs = Date.now();
}

export function getActiveParentTrace(): { traceId: string; label: string } | null {
  if (!lastClickTraceId || Date.now() - lastClickAtMs > CLICK_WINDOW_MS) {
    return null;
  }
  return { traceId: lastClickTraceId, label: lastClickLabel };
}

export function setUiContextProvider(provider: (() => UiSnapshotData) | null): void {
  uiProvider = provider;
}

export function getUiSnapshot(): UiSnapshotData {
  try {
    return uiProvider ? uiProvider() : {};
  } catch {
    return {};
  }
}

export function formatUiSnapshotSuffix(): string {
  const s = getUiSnapshot();
  const parts: string[] = [];
  if (s.tab) parts.push(`вкладка=${s.tab}${s.subTab ? `/${s.subTab}` : ''}`);
  if (typeof s.rowsVisible === 'number') {
    const pl = s.playlist ? `${s.playlist} ` : '';
    parts.push(`строк=${pl}${s.rowsVisible}/${s.rowsTotal ?? s.rowsVisible}`);
  }
  if (s.query) parts.push(`поиск="${s.query.slice(0, 32)}"`);
  if (s.selected) parts.push(`выбр="${s.selected.slice(0, 36)}"`);
  if (s.audio) parts.push(`аудио=${s.audio}`);
  if (s.net) parts.push(`сеть=${s.net}`);
  const click = getActiveParentTrace();
  if (click) parts.push(`после="${click.label}"`);
  return parts.join(' | ');
}

const SECRET_VALUE_RE = /\b(vpn|vless|vmess|trojan|hy2|hysteria2|ss):\/\/[^\s"'<>)]{12,}/gi;

export function summarizeInvokeArgs(args?: Record<string, unknown>): string {
  if (!args) return '';
  const keys = Object.keys(args);
  if (keys.length === 0) return '';
  const parts: string[] = [];
  for (const k of keys.slice(0, 6)) {
    if (SENSITIVE_ARG_RE.test(k)) {
      parts.push(`${k}=[redacted]`);
      continue;
    }
    const v = args[k];
    if (typeof v === 'string') {
      const safe = v.replace(SECRET_VALUE_RE, '$1://[redacted]').replace(/\/\/[^/\s:@]+:[^/\s@]+@/g, '//[redacted]@');
      const s = safe.length > 42 ? `${safe.slice(0, 42)}…` : safe;
      parts.push(`${k}="${s}"`);
    } else if (typeof v === 'number' || typeof v === 'boolean' || v === null) {
      parts.push(`${k}=${String(v)}`);
    } else if (Array.isArray(v)) {
      parts.push(`${k}=[${v.length}]`);
    } else if (v && typeof v === 'object') {
      parts.push(`${k}={${Object.keys(v as Record<string, unknown>).length}}`);
    }
  }
  if (keys.length > 6) parts.push(`+${keys.length - 6}`);
  return parts.join(', ');
}

export function getDeepLogEnabled(): boolean {
  try {
    return typeof sessionStorage !== 'undefined' && sessionStorage.getItem(DEEP_LOG_KEY) === '1';
  } catch {
    return false;
  }
}

export function setDeepLogEnabled(enabled: boolean): void {
  try {
    if (typeof sessionStorage !== 'undefined') {
      if (enabled) sessionStorage.setItem(DEEP_LOG_KEY, '1');
      else sessionStorage.removeItem(DEEP_LOG_KEY);
    }
  } catch {
    // ignore storage quota errors
  }
}

// Frontend Boot Waterfall accumulator (emits one compact summary once key startup phases complete).
const UI_BOOT_EXPECTED = ['sqliteCache', 'top24'] as const;
const uiBootPhases = new Map<string, number>();
let uiBootFlushed = false;
let uiBootTimer: number | null = null;
let uiBootFlushCb: ((summary: string, totalMs: number) => void) | null = null;
const uiBootStartedAt = typeof performance !== 'undefined' ? performance.now() : 0;

function tryFlushUiBoot(force = false): void {
  if (uiBootFlushed || !uiBootFlushCb || uiBootPhases.size === 0) return;
  const allReady = UI_BOOT_EXPECTED.every((k) => uiBootPhases.has(k));
  if (!allReady && !force) return;
  uiBootFlushed = true;
  if (uiBootTimer !== null && typeof window !== 'undefined') {
    window.clearTimeout(uiBootTimer);
    uiBootTimer = null;
  }
  const ordered = Array.from(uiBootPhases.entries())
    .map(([k, ms]) => `${k}=${ms}ms`)
    .join(' → ');
  const totalMs = Math.max(
    0,
    Math.round((typeof performance !== 'undefined' ? performance.now() : 0) - uiBootStartedAt)
  );
  uiBootFlushCb(ordered, totalMs);
}

export function initUiBootWaterfall(cb: (summary: string, totalMs: number) => void): void {
  uiBootFlushCb = cb;
  if (uiBootFlushed) return;
  if (uiBootTimer === null && typeof window !== 'undefined') {
    uiBootTimer = window.setTimeout(() => tryFlushUiBoot(true), 12000);
  }
  tryFlushUiBoot(false);
}

export function recordUiBootPhase(phase: string, durationMs: number): void {
  if (uiBootFlushed || uiBootPhases.has(phase)) return;
  uiBootPhases.set(phase, Math.max(0, Math.round(durationMs)));
  tryFlushUiBoot(false);
}

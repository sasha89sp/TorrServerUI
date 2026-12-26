/**
 * Lightweight cross-tab & cross-restart UI state store.
 * - Keeps an in-memory map for instant zero-parse switching between tabs.
 * - Persists compact snapshots to `localStorage` with debounced writes and safe quota fallback.
 */

const PREFIX = 'asrx.tab_state.v1.';
const memCache = new Map<string, unknown>();
const writeTimers = new Map<string, number>();

export function readTabState<T>(key: string, fallback: T): T {
  if (memCache.has(key)) {
    return memCache.get(key) as T;
  }
  try {
    const raw = window.localStorage.getItem(PREFIX + key);
    if (raw) {
      const parsed = JSON.parse(raw) as T;
      memCache.set(key, parsed);
      return parsed;
    }
  } catch {
    // ignore storage / parse errors
  }
  return fallback;
}

export function writeTabState<T>(key: string, value: T, debounceMs = 180): void {
  memCache.set(key, value);
  const existing = writeTimers.get(key);
  if (existing !== undefined) {
    window.clearTimeout(existing);
  }
  const timer = window.setTimeout(() => {
    writeTimers.delete(key);
    try {
      window.localStorage.setItem(PREFIX + key, JSON.stringify(value));
    } catch {
      // Ignore quota errors (memory cache stays intact)
    }
  }, debounceMs);
  writeTimers.set(key, timer);
}

export function writeTabStateImmediate<T>(key: string, value: T): void {
  memCache.set(key, value);
  const existing = writeTimers.get(key);
  if (existing !== undefined) {
    window.clearTimeout(existing);
    writeTimers.delete(key);
  }
  try {
    window.localStorage.setItem(PREFIX + key, JSON.stringify(value));
  } catch {
    // Ignore quota errors
  }
}

export const LAST_ACTIVE_TAB_KEY = 'asrx.last_active_tab.v1';

export function readLastActiveTab(validTabs: readonly string[], fallback: string): string {
  try {
    const raw = window.localStorage.getItem(LAST_ACTIVE_TAB_KEY);
    if (raw && validTabs.includes(raw)) {
      return raw;
    }
  } catch {
    // ignore
  }
  return fallback;
}

export function writeLastActiveTab(tab: string): void {
  if (tab === 'constructor') return;
  try {
    window.localStorage.setItem(LAST_ACTIVE_TAB_KEY, tab);
  } catch {
    // ignore
  }
}

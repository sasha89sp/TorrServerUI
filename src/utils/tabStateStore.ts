/**
 * Lightweight cross-tab & cross-restart UI state store.
 * - Keeps an in-memory map for instant zero-parse switching between tabs.
 * - Persists compact snapshots to `localStorage` with debounced writes and safe quota fallback.
 */

import { mirrorUiStateKey } from './portableUiState';

const PREFIX = 'asrx.tab_state.v1.';
const memCache = new Map<string, unknown>();
const writeTimers = new Map<string, number>();
const pendingValues = new Map<string, unknown>();
let flushInstalled = false;

function persistKeyNow(key: string, value: unknown): void {
  try {
    const raw = JSON.stringify(value);
    window.localStorage.setItem(PREFIX + key, raw);
    mirrorUiStateKey(PREFIX + key, raw);
  } catch {
    // Ignore quota errors (memory cache stays intact)
  }
}

export function flushAllTabStates(): void {
  for (const [, timer] of writeTimers.entries()) {
    window.clearTimeout(timer);
  }
  writeTimers.clear();
  for (const [k, v] of pendingValues.entries()) {
    persistKeyNow(k, v);
  }
  pendingValues.clear();
}

function ensureFlushListeners(): void {
  if (flushInstalled || typeof window === 'undefined') return;
  flushInstalled = true;
  window.addEventListener('beforeunload', flushAllTabStates);
  window.addEventListener('pagehide', flushAllTabStates);
}

export function invalidateTabStateMemCache(storageKey?: string): void {
  if (!storageKey) {
    memCache.clear();
    return;
  }
  if (storageKey.startsWith(PREFIX)) {
    memCache.delete(storageKey.slice(PREFIX.length));
  } else {
    memCache.delete(storageKey);
  }
}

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

export function writeTabState<T>(key: string, value: T, debounceMs = 350): void {
  ensureFlushListeners();
  memCache.set(key, value);
  pendingValues.set(key, value);
  const existing = writeTimers.get(key);
  if (existing !== undefined) {
    window.clearTimeout(existing);
  }
  const timer = window.setTimeout(() => {
    writeTimers.delete(key);
    pendingValues.delete(key);
    persistKeyNow(key, value);
  }, debounceMs);
  writeTimers.set(key, timer);
}

export function writeTabStateImmediate<T>(key: string, value: T): void {
  memCache.set(key, value);
  pendingValues.delete(key);
  const existing = writeTimers.get(key);
  if (existing !== undefined) {
    window.clearTimeout(existing);
    writeTimers.delete(key);
  }
  persistKeyNow(key, value);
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
    mirrorUiStateKey(LAST_ACTIVE_TAB_KEY, tab);
  } catch {
    // ignore
  }
}

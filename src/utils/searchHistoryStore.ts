import { mirrorUiStateKey } from './portableUiState';

const ENABLED_KEY = 'asrx.search_history.enabled.v1';
const DATA_KEY = 'asrx.search_history.tabs.v1';
const LIMIT_KEY = 'asrx.search_history.limit.v1';
export const DEFAULT_SEARCH_HISTORY_LIMIT = 20;

export const SEARCH_HISTORY_EVENT = 'asrx:search-history-changed';

type HistoryMap = Record<string, string[]>;

function notifyChanged(): void {
  try {
    window.dispatchEvent(new CustomEvent(SEARCH_HISTORY_EVENT));
  } catch {
    // ignore in non-browser context
  }
}

export function getSearchHistoryLimit(): number {
  try {
    const raw = window.localStorage.getItem(LIMIT_KEY);
    if (raw) {
      const n = Math.floor(Number(raw));
      if (Number.isFinite(n) && n >= 1) return Math.min(1000, n);
    }
  } catch {
    // ignore
  }
  return DEFAULT_SEARCH_HISTORY_LIMIT;
}

export function setSearchHistoryLimit(limit: number): void {
  const safe = Number.isFinite(limit) && limit >= 1 ? Math.min(1000, Math.floor(limit)) : DEFAULT_SEARCH_HISTORY_LIMIT;
  const val = String(safe);
  try {
    window.localStorage.setItem(LIMIT_KEY, val);
    mirrorUiStateKey(LIMIT_KEY, val);
  } catch {
    // ignore
  }
  notifyChanged();
}

export function isSearchHistoryEnabled(): boolean {
  try {
    const raw = window.localStorage.getItem(ENABLED_KEY);
    if (raw === '0' || raw === 'false') return false;
  } catch {
    // ignore
  }
  return true;
}

export function setSearchHistoryEnabled(enabled: boolean): void {
  const val = enabled ? '1' : '0';
  try {
    window.localStorage.setItem(ENABLED_KEY, val);
    mirrorUiStateKey(ENABLED_KEY, val);
  } catch {
    // ignore
  }
  notifyChanged();
}

function readAll(): HistoryMap {
  try {
    const raw = window.localStorage.getItem(DATA_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as unknown;
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        return parsed as HistoryMap;
      }
    }
  } catch {
    // ignore
  }
  return {};
}

function writeAll(map: HistoryMap): void {
  try {
    const raw = JSON.stringify(map);
    window.localStorage.setItem(DATA_KEY, raw);
    mirrorUiStateKey(DATA_KEY, raw);
  } catch {
    // ignore
  }
  notifyChanged();
}

export function getSearchHistory(scope: string): string[] {
  const list = readAll()[scope];
  const limit = getSearchHistoryLimit();
  return Array.isArray(list)
    ? list.filter((x) => typeof x === 'string' && x.trim().length > 0).slice(0, limit)
    : [];
}

export function getTotalSearchHistoryCount(): number {
  const all = readAll();
  return Object.values(all).reduce((acc, list) => acc + (Array.isArray(list) ? list.length : 0), 0);
}

export function addSearchHistory(scope: string, query: string): void {
  if (!isSearchHistoryEnabled()) return;
  const trimmed = query.trim();
  if (!trimmed || trimmed.length < 2) return;
  // Don't persist raw magnet links / hashes in human query history
  if (/^magnet:\?|^[0-9a-f]{32,40}$/i.test(trimmed)) return;
  const all = readAll();
  const prev = Array.isArray(all[scope]) ? all[scope] : [];
  const lower = trimmed.toLowerCase();
  const limit = Math.max(getSearchHistoryLimit(), DEFAULT_SEARCH_HISTORY_LIMIT);
  const next = [trimmed, ...prev.filter((item) => item.toLowerCase() !== lower)].slice(0, limit);
  all[scope] = next;
  writeAll(all);
}

export function removeSearchHistoryItem(scope: string, query: string): void {
  const all = readAll();
  const prev = Array.isArray(all[scope]) ? all[scope] : [];
  const lower = query.toLowerCase();
  all[scope] = prev.filter((item) => item.toLowerCase() !== lower);
  writeAll(all);
}

export function clearSearchHistory(scope?: string): void {
  if (!scope) {
    writeAll({});
    return;
  }
  const all = readAll();
  delete all[scope];
  writeAll(all);
}

/**
 * Persistent local timestamp store for metadata lookups (posters / KP / IMDb).
 * Prevents re-querying already-checked items (including recent movies with empty ratings)
 * on every app restart. Explicit refresh clears entries as requested.
 */

import { mirrorUiStateKey } from './portableUiState';

const STORAGE_KEY = 'asrx.meta_checked_at.v2';
export const META_RECHECK_TTL_MS = 7 * 24 * 60 * 60 * 1000; // 7 days
export const META_DESC_ONLY_TTL_MS = 6 * 60 * 60 * 1000; // 6 hours when only overview text is missing
export const META_MISS_RETRY_TTL_MS = 15 * 60 * 1000; // 15 minutes when neither poster nor description was found

let loaded = false;
let cache: Record<string, number> = {};
let saveTimer: number | null = null;

function ensureLoaded(): Record<string, number> {
  if (loaded) return cache;
  loaded = true;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Record<string, unknown>;
      const clean: Record<string, number> = {};
      for (const [k, v] of Object.entries(parsed)) {
        if (typeof v === 'number' && Number.isFinite(v)) {
          clean[k] = v;
        }
      }
      cache = clean;
    }
  } catch {
    cache = {};
  }
  return cache;
}

function scheduleSave(): void {
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    saveTimer = null;
    try {
      const entries = Object.entries(cache);
      if (entries.length > 2500) {
        entries.sort((a, b) => b[1] - a[1]);
        cache = Object.fromEntries(entries.slice(0, 2000));
      }
      const raw = JSON.stringify(cache);
      window.localStorage.setItem(STORAGE_KEY, raw);
      mirrorUiStateKey(STORAGE_KEY, raw);
    } catch {
      // Ignore quota errors
    }
  }, 300);
}

export function isMetaCheckedRecently(key: string, ttlMs = META_RECHECK_TTL_MS): boolean {
  const ts = ensureLoaded()[key];
  if (!ts) return false;
  return Date.now() - ts < ttlMs;
}

export function markMetaChecked(key: string): void {
  ensureLoaded()[key] = Date.now();
  scheduleSave();
}

export function clearMetaCheckedKeys(keys?: Iterable<string>): void {
  const store = ensureLoaded();
  if (!keys) {
    cache = {};
  } else {
    for (const k of keys) {
      delete store[k];
    }
  }
  scheduleSave();
}

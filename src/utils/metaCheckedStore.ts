/**
 * Persistent local timestamp store for metadata lookups (posters / KP / IMDb).
 * Prevents re-querying already-checked items (including recent movies with empty ratings)
 * on every app restart. Explicit refresh clears entries as requested.
 */

import { mirrorUiStateKey } from './portableUiState';

const STORAGE_KEY = 'asrx.meta_checked_at.v3';
const MISS_COUNT_KEY = 'asrx.meta_miss_count.v2';

export const META_RECHECK_TTL_MS = 30 * 24 * 60 * 60 * 1000; // 30 days for filled items
export const META_DESC_ONLY_TTL_MS = 7 * 24 * 60 * 60 * 1000; // 7 days for partial metadata (e.g. missing 2nd rating/desc)
export const META_MISS_RETRY_TTL_MS = 24 * 60 * 60 * 1000; // 1 day base backoff for empty misses
export const META_MISS_BACKOFF_MS: readonly number[] = [
  24 * 60 * 60 * 1000, // 1 day after 1st miss
  7 * 24 * 60 * 60 * 1000, // 7 days after 2nd miss
  30 * 24 * 60 * 60 * 1000, // 30 days after 3rd+ miss
];

export type MetaCheckOutcome = 'ok' | 'partial' | 'miss';

let loaded = false;
let cache: Record<string, number> = {};
let missCounts: Record<string, number> = {};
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
  try {
    const rawMiss = window.localStorage.getItem(MISS_COUNT_KEY);
    if (rawMiss) {
      const parsed = JSON.parse(rawMiss) as Record<string, unknown>;
      const clean: Record<string, number> = {};
      for (const [k, v] of Object.entries(parsed)) {
        if (typeof v === 'number' && Number.isFinite(v) && v > 0) {
          clean[k] = Math.min(10, Math.floor(v));
        }
      }
      missCounts = clean;
    }
  } catch {
    missCounts = {};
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
        const kept = entries.slice(0, 2000);
        const keptSet = new Set(kept.map(([k]) => k));
        cache = Object.fromEntries(kept);
        for (const k of Object.keys(missCounts)) {
          if (!keptSet.has(k)) delete missCounts[k];
        }
      }
      const raw = JSON.stringify(cache);
      window.localStorage.setItem(STORAGE_KEY, raw);
      mirrorUiStateKey(STORAGE_KEY, raw);
      const rawMiss = JSON.stringify(missCounts);
      window.localStorage.setItem(MISS_COUNT_KEY, rawMiss);
      mirrorUiStateKey(MISS_COUNT_KEY, rawMiss);
    } catch {
      // Ignore quota errors
    }
  }, 300);
}

export function getMetaMissRetryTtlMs(key: string): number {
  ensureLoaded();
  const count = missCounts[key] || 0;
  if (count <= 1) return META_MISS_BACKOFF_MS[0];
  if (count === 2) return META_MISS_BACKOFF_MS[1];
  return META_MISS_BACKOFF_MS[2];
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

export function markMetaCheckedResult(key: string, outcome: MetaCheckOutcome): void {
  ensureLoaded()[key] = Date.now();
  if (outcome === 'ok' || outcome === 'partial') {
    if (key in missCounts) delete missCounts[key];
  } else {
    missCounts[key] = Math.min(10, (missCounts[key] || 0) + 1);
  }
  scheduleSave();
}

export function clearMetaCheckedKeys(keys?: Iterable<string>): void {
  const store = ensureLoaded();
  if (!keys) {
    cache = {};
    missCounts = {};
  } else {
    for (const k of keys) {
      delete store[k];
      delete missCounts[k];
    }
  }
  scheduleSave();
}

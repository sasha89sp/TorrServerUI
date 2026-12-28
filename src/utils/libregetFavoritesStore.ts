import type { LibreGetSearchResult } from '../types/libreget';
import { mirrorUiStateKey } from './portableUiState';

const STORAGE_KEY = 'asrx.libreget.favorites.v1';
const LEGACY_LITE_FAVS_KEY = 'asrx.lite.favorites.v1';

export const LIBREGET_FAVORITES_EVENT = 'asrx:libreget-favorites-changed';

function notify(): void {
  try {
    window.dispatchEvent(new CustomEvent(LIBREGET_FAVORITES_EVENT));
  } catch {
    // ignore in non-browser context
  }
}

export function loadLibreGetFavorites(): LibreGetSearchResult[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as unknown;
      if (Array.isArray(parsed)) {
        return parsed.filter((x): x is LibreGetSearchResult => Boolean(x && typeof x.url === 'string'));
      }
    }
    // One-time migration from legacy lite-only favorites store
    const legacyRaw = window.localStorage.getItem(LEGACY_LITE_FAVS_KEY);
    if (legacyRaw) {
      const legacy = JSON.parse(legacyRaw) as { clipItems?: unknown };
      if (Array.isArray(legacy?.clipItems)) {
        const migrated = legacy.clipItems.filter(
          (x): x is LibreGetSearchResult => Boolean(x && typeof x.url === 'string')
        );
        if (migrated.length > 0) {
          saveLibreGetFavorites(migrated);
          return migrated;
        }
      }
    }
  } catch {
    // ignore
  }
  return [];
}

export function saveLibreGetFavorites(items: LibreGetSearchResult[]): void {
  try {
    const raw = JSON.stringify(items);
    window.localStorage.setItem(STORAGE_KEY, raw);
    mirrorUiStateKey(STORAGE_KEY, raw);
  } catch {
    // ignore
  }
  notify();
}

export function toggleLibreGetFavorite(clip: LibreGetSearchResult): LibreGetSearchResult[] {
  const prev = loadLibreGetFavorites();
  const exists = prev.some((c) => c.url === clip.url);
  const next = exists ? prev.filter((c) => c.url !== clip.url) : [clip, ...prev];
  saveLibreGetFavorites(next);
  return next;
}

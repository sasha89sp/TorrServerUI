import { readTabState, writeTabState } from '../../utils/tabStateStore';
import { mirrorUiStateKey } from '../../utils/portableUiState';
import type {
  LiteDownloadChip,
  LiteMovieChip,
  LiteSection,
  LiteTorrentSearchChip,
} from './litePresets';

export type LiteScaleId = 'normal' | 'large' | 'xlarge';

export const LITE_SCALE_KEY = 'asrx.lite.scale.v1';
export const LITE_POSTER_ZOOM_KEY = 'asrx.lite.poster_zoom.v1';
export const LITE_LOCK_COLS_KEY = 'asrx.lite.lock_cols.v1';
export const LITE_PROTECT_EXIT_KEY = 'asrx.lite.protect_exit.v1';
const LITE_UI_SNAPSHOT_KEY = 'lite_mode_shell';

export interface LiteSortState {
  key: string;
  dir: 'asc' | 'desc';
}

export interface LiteUiSnapshot {
  section: LiteSection;
  movieChip: LiteMovieChip;
  downloadChip: LiteDownloadChip;
  torrentChip: LiteTorrentSearchChip;
  musicPreset: string;
  clipPreset: string;
  queries: Record<Exclude<LiteSection, 'settings'>, string>;
  submittedSearch: { movies: string; downloads: string };
  sorts: Partial<Record<Exclude<LiteSection, 'settings'>, LiteSortState>>;
  scrollTops: Partial<Record<LiteSection, number>>;
}

export const DEFAULT_LITE_SNAPSHOT: LiteUiSnapshot = {
  section: 'movies',
  movieChip: 'all',
  downloadChip: 'all',
  torrentChip: 'all',
  musicPreset: 'ru_top',
  clipPreset: 'ru_clips',
  queries: { movies: '', music: '', clips: '', downloads: '' },
  submittedSearch: { movies: '', downloads: '' },
  sorts: {},
  scrollTops: {},
};

const VALID_SECTIONS: LiteSection[] = ['movies', 'music', 'clips', 'downloads', 'settings'];

export function readLiteUiSnapshot(): LiteUiSnapshot {
  const saved = readTabState<Partial<LiteUiSnapshot>>(LITE_UI_SNAPSHOT_KEY, {});
  const sec = saved.section && VALID_SECTIONS.includes(saved.section) ? saved.section : 'movies';
  return {
    section: sec,
    movieChip: saved.movieChip ?? 'all',
    downloadChip: saved.downloadChip ?? 'all',
    torrentChip: saved.torrentChip ?? 'all',
    musicPreset: saved.musicPreset ?? 'ru_top',
    clipPreset: saved.clipPreset ?? 'ru_clips',
    queries: {
      movies: saved.queries?.movies ?? '',
      music: saved.queries?.music ?? '',
      clips: saved.queries?.clips ?? '',
      downloads: saved.queries?.downloads ?? '',
    },
    submittedSearch: {
      movies: saved.submittedSearch?.movies ?? '',
      downloads: saved.submittedSearch?.downloads ?? '',
    },
    sorts: saved.sorts ?? {},
    scrollTops: saved.scrollTops ?? {},
  };
}

export function writeLiteUiSnapshot(snapshot: LiteUiSnapshot, debounceMs = 250): void {
  writeTabState(LITE_UI_SNAPSHOT_KEY, snapshot, debounceMs);
}

export function readLiteScale(): LiteScaleId {
  try {
    const v = window.localStorage.getItem(LITE_SCALE_KEY);
    if (v === 'normal' || v === 'large' || v === 'xlarge') return v;
  } catch { /* ignore */ }
  return 'large';
}

export function saveLiteScale(next: LiteScaleId): void {
  try {
    window.localStorage.setItem(LITE_SCALE_KEY, next);
    mirrorUiStateKey(LITE_SCALE_KEY, next);
  } catch { /* ignore */ }
}

export function readLitePosterZoom(): number {
  try {
    const n = Number(window.localStorage.getItem(LITE_POSTER_ZOOM_KEY));
    if (Number.isFinite(n) && n >= 70 && n <= 200) return n;
  } catch { /* ignore */ }
  return 110;
}

export function saveLitePosterZoom(next: number): void {
  try {
    window.localStorage.setItem(LITE_POSTER_ZOOM_KEY, String(next));
    mirrorUiStateKey(LITE_POSTER_ZOOM_KEY, String(next));
  } catch { /* ignore */ }
}

export function readLiteLockColumns(): boolean {
  try {
    return window.localStorage.getItem(LITE_LOCK_COLS_KEY) === '1';
  } catch {
    return false;
  }
}

export function saveLiteLockColumns(locked: boolean): void {
  const val = locked ? '1' : '0';
  try {
    window.localStorage.setItem(LITE_LOCK_COLS_KEY, val);
    mirrorUiStateKey(LITE_LOCK_COLS_KEY, val);
  } catch { /* ignore */ }
}

export function readLiteProtectExit(): boolean {
  try {
    return window.localStorage.getItem(LITE_PROTECT_EXIT_KEY) === '1';
  } catch {
    return false;
  }
}

export function saveLiteProtectExit(enabled: boolean): void {
  const val = enabled ? '1' : '0';
  try {
    window.localStorage.setItem(LITE_PROTECT_EXIT_KEY, val);
    mirrorUiStateKey(LITE_PROTECT_EXIT_KEY, val);
  } catch { /* ignore */ }
}

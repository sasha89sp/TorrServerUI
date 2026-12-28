import { mirrorUiStateKey } from '../../utils/portableUiState';
import type { MediaRow } from '../../types/argus';
import type { HumTrack } from '../../types/hum';
import type { LibreGetSearchResult } from '../../types/libreget';

const FAVORITES_KEY = 'asrx.lite.favorites.v1';

export interface LiteFavoritesState {
  movieIds: string[];
  movieItems: MediaRow[];
  musicTracks: HumTrack[];
  clipItems: LibreGetSearchResult[];
}

const EMPTY_FAVS: LiteFavoritesState = {
  movieIds: [],
  movieItems: [],
  musicTracks: [],
  clipItems: [],
};

export function loadLiteFavorites(): LiteFavoritesState {
  try {
    const raw = window.localStorage.getItem(FAVORITES_KEY);
    if (!raw) return { ...EMPTY_FAVS };
    const parsed = JSON.parse(raw) as Partial<LiteFavoritesState>;
    const movieIds = Array.isArray(parsed.movieIds)
      ? parsed.movieIds.filter((x) => typeof x === 'string')
      : [];
    const movieItems = Array.isArray(parsed.movieItems)
      ? parsed.movieItems.filter((x): x is MediaRow => Boolean(x && typeof x.id === 'string'))
      : [];
    return {
      movieIds,
      movieItems,
      musicTracks: Array.isArray(parsed.musicTracks) ? parsed.musicTracks : [],
      clipItems: Array.isArray(parsed.clipItems) ? parsed.clipItems : [],
    };
  } catch {
    return { ...EMPTY_FAVS };
  }
}

export function saveLiteFavorites(state: LiteFavoritesState): void {
  try {
    const raw = JSON.stringify(state);
    window.localStorage.setItem(FAVORITES_KEY, raw);
    mirrorUiStateKey(FAVORITES_KEY, raw);
  } catch {
    // ignore
  }
}

export function toggleFavoriteMovie(prev: LiteFavoritesState, row: MediaRow): LiteFavoritesState {
  const exists = prev.movieIds.includes(row.id) || prev.movieItems.some((m) => m.id === row.id);
  const next = {
    ...prev,
    movieIds: exists ? prev.movieIds.filter((x) => x !== row.id) : [row.id, ...prev.movieIds],
    movieItems: exists
      ? prev.movieItems.filter((m) => m.id !== row.id)
      : [row, ...prev.movieItems.filter((m) => m.id !== row.id)],
  };
  saveLiteFavorites(next);
  return next;
}

export function toggleFavoriteMusic(prev: LiteFavoritesState, track: HumTrack): LiteFavoritesState {
  const exists = prev.musicTracks.some((t) => t.video_id === track.video_id);
  const next = {
    ...prev,
    musicTracks: exists
      ? prev.musicTracks.filter((t) => t.video_id !== track.video_id)
      : [track, ...prev.musicTracks],
  };
  saveLiteFavorites(next);
  return next;
}

export function toggleFavoriteClip(prev: LiteFavoritesState, clip: LibreGetSearchResult): LiteFavoritesState {
  const exists = prev.clipItems.some((c) => c.url === clip.url);
  const next = {
    ...prev,
    clipItems: exists
      ? prev.clipItems.filter((c) => c.url !== clip.url)
      : [clip, ...prev.clipItems],
  };
  saveLiteFavorites(next);
  return next;
}

import { invokeTauri, isTauriRuntime } from './tauriBridge';
import type {
  HumBrowseResult,
  HumLibraryPayload,
  HumLyricsPayload,
  HumMpvStatus,
  HumProxyInfo,
  HumSearchFilter,
  HumSearchResult,
  HumStreamResult,
  HumTrack,
} from '../types/hum';

const PREVIEW_LIKES_KEY = 'asrx.hum_preview_likes.v1';
const PREVIEW_HISTORY_KEY = 'asrx.hum_preview_history.v1';
const humResolveInflight = new Map<string, Promise<HumStreamResult>>();

const PREVIEW_TRACKS: HumTrack[] = [
  {
    video_id: 'hum_d4x1',
    title: 'Resonance (Tauri Night)',
    artist: 'HOME',
    album: 'Odyssey',
    album_id: 'MPREb_odyssey',
    duration: '3:32',
    duration_sec: 212,
    cover_url: 'https://i.ytimg.com/vi/8GW6sLrK40k/hqdefault.jpg',
    source: 'YouTube Music',
    liked: true,
  },
  {
    video_id: 'hum_n9k2',
    title: 'Midnight City',
    artist: 'M83',
    album: "Hurry Up, We're Dreaming",
    album_id: 'MPREb_m83',
    duration: '4:03',
    duration_sec: 243,
    cover_url: 'https://i.ytimg.com/vi/dX3k_QDnzHE/hqdefault.jpg',
    source: 'YouTube Music',
    liked: false,
  },
  {
    video_id: 'hum_p7q3',
    title: 'Nightcall',
    artist: 'Kavinsky',
    album: 'OutRun',
    album_id: 'MPREb_outrun',
    duration: '4:18',
    duration_sec: 258,
    cover_url: 'https://i.ytimg.com/vi/MV_3Dpw-BRY/hqdefault.jpg',
    source: 'YouTube Music',
    liked: false,
  },
  {
    video_id: 'hum_z2m4',
    title: 'Veridis Quo',
    artist: 'Daft Punk',
    album: 'Discovery',
    album_id: 'MPREb_discovery',
    duration: '5:45',
    duration_sec: 345,
    cover_url: 'https://i.ytimg.com/vi/yca6UsllwYs/hqdefault.jpg',
    source: 'YouTube Music',
    liked: true,
  },
  {
    video_id: 'hum_k5r8',
    title: 'Группа крови',
    artist: 'Кино',
    album: 'Группа крови (Remastered)',
    album_id: 'MPREb_kino',
    duration: '4:45',
    duration_sec: 285,
    cover_url: 'https://i.ytimg.com/vi/9f06QZCVUHg/hqdefault.jpg',
    source: 'YouTube Music',
    liked: false,
  },
];

function loadPreviewLikes(): HumTrack[] {
  try {
    const raw = localStorage.getItem(PREVIEW_LIKES_KEY);
    if (raw) return JSON.parse(raw) as HumTrack[];
  } catch {
    // ignore
  }
  return PREVIEW_TRACKS.filter((t) => t.liked);
}

function loadPreviewHistory(): HumTrack[] {
  try {
    const raw = localStorage.getItem(PREVIEW_HISTORY_KEY);
    if (raw) return JSON.parse(raw) as HumTrack[];
  } catch {
    // ignore
  }
  return PREVIEW_TRACKS.slice(0, 3);
}

export const HUM_LIBRARY_EVENT = 'asrx:hum-library-changed';

let cachedHomePicks: HumSearchResult | null = null;

function notifyHumLibraryChanged(): void {
  try {
    window.dispatchEvent(new CustomEvent(HUM_LIBRARY_EVENT));
  } catch {
    // ignore
  }
}

export const humBridge = {
  async getProxyInfo(): Promise<HumProxyInfo> {
    if (isTauriRuntime()) {
      return invokeTauri<HumProxyInfo>('hum_proxy_info');
    }
    return { mode: 'auto', label: 'Preview', proxy_url: null };
  },

  async homePicks(force = false): Promise<HumSearchResult> {
    if (!force && cachedHomePicks && cachedHomePicks.tracks.length > 0) {
      return cachedHomePicks;
    }
    if (isTauriRuntime()) {
      const res = await invokeTauri<HumSearchResult>('hum_home_picks');
      if (res.tracks?.length > 0) cachedHomePicks = res;
      return res;
    }
    const likedSet = new Set(loadPreviewLikes().map((t) => t.video_id));
    const res: HumSearchResult = {
      query: 'Подборка дня',
      filter: 'explore',
      proxy_used: 'Preview',
      tracks: PREVIEW_TRACKS.map((t) => ({ ...t, liked: likedSet.has(t.video_id) })),
      albums: [
        { browse_id: 'MPREb_odyssey', title: 'Odyssey', artist: 'HOME · Synthwave', year: '2014', cover_url: PREVIEW_TRACKS[0].cover_url },
        { browse_id: 'MPREb_discovery', title: 'Discovery', artist: 'Daft Punk · Electronic', year: '2001', cover_url: PREVIEW_TRACKS[3].cover_url },
      ],
      artists: [
        { browse_id: 'UC_home', name: 'HOME', subscribers: 'Synthwave · Preview', cover_url: PREVIEW_TRACKS[0].cover_url },
      ],
      playlists: [
        { browse_id: 'VL_nightdrive', title: 'Night Drive Mix', author: 'Hum Curated', item_count: '24 трека', cover_url: PREVIEW_TRACKS[2].cover_url },
      ],
    };
    cachedHomePicks = res;
    return res;
  },

  async search(query: string, filter: HumSearchFilter = 'songs'): Promise<HumSearchResult> {
    if (isTauriRuntime()) {
      return invokeTauri<HumSearchResult>('hum_search', { query, filter });
    }
    const q = query.trim().toLowerCase();
    const likedSet = new Set(loadPreviewLikes().map((t) => t.video_id));
    const tracks = PREVIEW_TRACKS.filter(
      (t) =>
        !q ||
        t.title.toLowerCase().includes(q) ||
        t.artist.toLowerCase().includes(q) ||
        t.album.toLowerCase().includes(q)
    ).map((t) => ({ ...t, liked: likedSet.has(t.video_id) }));
    return {
      query,
      filter,
      proxy_used: 'Preview',
      tracks: tracks.length ? tracks : PREVIEW_TRACKS.slice(0, 3),
      albums: [
        { browse_id: 'MPREb_odyssey', title: 'Odyssey', artist: 'HOME', year: '2014', cover_url: PREVIEW_TRACKS[0].cover_url },
      ],
      artists: [],
      playlists: [],
    };
  },

  async browse(browseId: string): Promise<HumBrowseResult> {
    if (isTauriRuntime()) {
      return invokeTauri<HumBrowseResult>('hum_browse', { browseId });
    }
    return {
      browse_id: browseId,
      kind: browseId.startsWith('VL') ? 'playlist' : 'album',
      title: browseId === 'MPREb_discovery' ? 'Discovery' : 'Odyssey / Night Mix',
      subtitle: 'Preview Collection · YouTube Music',
      cover_url: PREVIEW_TRACKS[0].cover_url,
      tracks: PREVIEW_TRACKS,
      albums: [],
      playlists: [],
    };
  },

  async getRadio(videoId: string, playlistId?: string | null): Promise<HumTrack[]> {
    if (isTauriRuntime()) {
      return invokeTauri<HumTrack[]>('hum_get_radio', {
        videoId,
        playlistId: playlistId || null,
      });
    }
    return PREVIEW_TRACKS.filter((t) => t.video_id !== videoId);
  },

  async resolveStream(videoId: string): Promise<HumStreamResult> {
    if (isTauriRuntime()) {
      const key = videoId.trim();
      const existing = humResolveInflight.get(key);
      if (existing) return existing;
      const promise = invokeTauri<HumStreamResult>('hum_resolve_stream', { videoId: key }).finally(() => {
        humResolveInflight.delete(key);
      });
      humResolveInflight.set(key, promise);
      return promise;
    }
    return {
      video_id: videoId,
      url: '',
      mime_type: 'audio/mp4',
      bitrate: 192,
      duration_sec: 212,
      client_used: 'Preview Synth',
      proxy_used: 'Preview',
    };
  },

  async getLyrics(
    track: HumTrack,
    forceRefresh = false
  ): Promise<HumLyricsPayload> {
    const cleanArtist = (track.artist || '').split(/[•·]/)[0].trim() || track.artist;
    if (isTauriRuntime()) {
      return invokeTauri<HumLyricsPayload>('hum_get_lyrics', {
        trackId: track.video_id,
        artist: cleanArtist,
        title: track.title,
        album: track.album || null,
        durationSec: track.duration_sec || null,
        forceRefresh,
      });
    }
    return {
      track_id: track.video_id,
      track_name: track.title,
      artist_name: track.artist,
      synced: true,
      source: 'LRCLIB (Preview)',
      lines: [
        { time_ms: 0, text: `♪ ${track.artist} — ${track.title}` },
        { time_ms: 3500, text: 'Включён предпросмотр синхронизированных текстов (LRC)' },
        { time_ms: 8000, text: 'Нажмите на любую строку, чтобы перемотать трек' },
        { time_ms: 14000, text: 'В Tauri-сборке тексты загружаются напрямую с LRCLIB' },
        { time_ms: 21000, text: 'С локальным кешированием в UserData/cache/hum_lyrics/' },
      ],
      plain_lyrics: `${track.artist} — ${track.title}\nПредпросмотр текста песни LRCLIB.`,
    };
  },

  async getLibrary(): Promise<HumLibraryPayload> {
    if (isTauriRuntime()) {
      return invokeTauri<HumLibraryPayload>('hum_get_library');
    }
    return { liked: loadPreviewLikes(), history: loadPreviewHistory() };
  },

  async toggleLike(track: HumTrack): Promise<boolean> {
    if (isTauriRuntime()) {
      const nextLiked = await invokeTauri<boolean>('hum_toggle_like', { track });
      if (cachedHomePicks) {
        cachedHomePicks = {
          ...cachedHomePicks,
          tracks: cachedHomePicks.tracks.map((t) =>
            t.video_id === track.video_id ? { ...t, liked: nextLiked } : t
          ),
        };
      }
      notifyHumLibraryChanged();
      return nextLiked;
    }
    const list = loadPreviewLikes();
    const exists = list.some((t) => t.video_id === track.video_id);
    const next = exists
      ? list.filter((t) => t.video_id !== track.video_id)
      : [{ ...track, liked: true }, ...list];
    try {
      localStorage.setItem(PREVIEW_LIKES_KEY, JSON.stringify(next));
    } catch {
      // ignore
    }
    if (cachedHomePicks) {
      cachedHomePicks = {
        ...cachedHomePicks,
        tracks: cachedHomePicks.tracks.map((t) =>
          t.video_id === track.video_id ? { ...t, liked: !exists } : t
        ),
      };
    }
    notifyHumLibraryChanged();
    return !exists;
  },

  async recordPlay(track: HumTrack): Promise<void> {
    if (isTauriRuntime()) {
      return invokeTauri<void>('hum_record_play', { track });
    }
    const list = loadPreviewHistory().filter((t) => t.video_id !== track.video_id);
    try {
      localStorage.setItem(PREVIEW_HISTORY_KEY, JSON.stringify([track, ...list].slice(0, 40)));
    } catch {
      // ignore
    }
  },

  async clearHistory(): Promise<void> {
    if (isTauriRuntime()) {
      return invokeTauri<void>('hum_clear_history');
    }
    try {
      localStorage.removeItem(PREVIEW_HISTORY_KEY);
    } catch {
      // ignore
    }
  },

  async saveOffline(track: HumTrack): Promise<string> {
    if (!isTauriRuntime()) {
      return `UserData/Downloads/Music/${track.artist} - ${track.title}.m4a (Preview)`;
    }
    return invokeTauri<string>('hum_save_offline', {
      videoId: track.video_id,
      artist: track.artist,
      title: track.title,
    });
  },

  async mpvPlay(url: string, title: string, volumePct: number, replayGain: boolean): Promise<number> {
    return invokeTauri<number>('hum_mpv_play', { url, title, volumePct, replayGain });
  },

  async mpvCommand(args: unknown[]): Promise<unknown> {
    return invokeTauri<unknown>('hum_mpv_command', { args });
  },

  async mpvStatus(): Promise<HumMpvStatus> {
    return invokeTauri<HumMpvStatus>('hum_mpv_status');
  },
};

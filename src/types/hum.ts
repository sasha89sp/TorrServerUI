export type HumSearchFilter = 'songs' | 'albums' | 'artists' | 'playlists' | 'all';
export type HumSubView = 'explore' | 'search' | 'browse' | 'queue' | 'library';
export type HumEngineMode = 'webaudio' | 'mpv';
export type HumRepeatMode = 'off' | 'queue' | 'one';

export interface HumTrack {
  video_id: string;
  title: string;
  artist: string;
  artist_id?: string | null;
  album: string;
  album_id?: string | null;
  duration: string;
  duration_sec: number;
  cover_url: string;
  source: string;
  playlist_id?: string | null;
  liked: boolean;
}

export interface HumAlbum {
  browse_id: string;
  title: string;
  artist: string;
  year: string;
  cover_url: string;
}

export interface HumArtist {
  browse_id: string;
  name: string;
  subscribers: string;
  cover_url: string;
}

export interface HumPlaylist {
  browse_id: string;
  title: string;
  author: string;
  item_count: string;
  cover_url: string;
}

export interface HumSearchResult {
  query: string;
  filter: string;
  proxy_used: string;
  tracks: HumTrack[];
  albums: HumAlbum[];
  artists: HumArtist[];
  playlists: HumPlaylist[];
}

export interface HumBrowseResult {
  browse_id: string;
  kind: 'album' | 'playlist' | 'artist' | string;
  title: string;
  subtitle: string;
  cover_url: string;
  tracks: HumTrack[];
  albums: HumAlbum[];
  playlists: HumPlaylist[];
}

export interface HumStreamResult {
  video_id: string;
  url: string;
  mime_type: string;
  bitrate: number;
  duration_sec?: number;
  client_used: string;
  proxy_used: string;
}

export interface HumLyricLine {
  time_ms: number;
  text: string;
}

export interface HumLyricsPayload {
  track_id: string;
  track_name: string;
  artist_name: string;
  synced: boolean;
  lines: HumLyricLine[];
  plain_lyrics: string;
  source: string;
}

export interface HumLibraryPayload {
  liked: HumTrack[];
  history: HumTrack[];
}

export interface HumProxyInfo {
  mode: string;
  label: string;
  proxy_url?: string | null;
}

export interface HumMpvStatus {
  connected: boolean;
  position_secs: number;
  duration_secs: number;
  paused: boolean;
  eof_reached: boolean;
  volume: number;
  idle_active?: boolean;
  buffering?: boolean;
}

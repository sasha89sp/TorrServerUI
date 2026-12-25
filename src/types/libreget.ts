export type LibreGetQualityPreset =
  | 'best'
  | '2160p'
  | '1080p'
  | '720p'
  | '480p'
  | 'audio_mp3'
  | 'audio_m4a'
  | 'audio_opus'
  | 'gallery';

export type LibreGetToolChoice = 'auto' | 'ytdlp' | 'gallerydl';

export interface LibreGetConfig {
  save_dir: string;
  subfolders_by_type: boolean;
  default_quality: string;
  embed_subs: boolean;
  embed_thumbnail: boolean;
  prefer_proxy: boolean;
  dedup_archive: boolean;
  bridge_enabled: boolean;
  bridge_port: number;
  expose_to_lampa_dlna: boolean;
}

export interface LibreGetFormatOption {
  format_id: string;
  ext: string;
  resolution: string;
  vcodec: string;
  acodec: string;
  fps?: number | null;
  filesize_mb?: number | null;
  note: string;
  has_video: boolean;
  has_audio: boolean;
}

export interface LibreGetProbeResult {
  url: string;
  tool: string;
  title: string;
  uploader: string;
  extractor: string;
  duration_sec: number;
  duration_str: string;
  thumbnail: string;
  is_playlist: boolean;
  playlist_count: number;
  formats: LibreGetFormatOption[];
  subtitles: string[];
  already_downloaded_path?: string | null;
  proxy_used?: string | null;
}

export interface LibreGetTask {
  id: string;
  url: string;
  tool: string;
  title: string;
  extractor: string;
  quality: string;
  ext: string;
  status: 'queued' | 'downloading' | 'paused' | 'done' | 'error' | string;
  progress_pct: number;
  speed_text: string;
  eta_text: string;
  size_bytes: number;
  downloaded_bytes: number;
  file_path: string;
  output_dir: string;
  thumb_url: string;
  cookie_domain: string;
  error_msg: string;
  created_at: number;
  finished_at: number;
}

export interface LibreGetDownloadRequest {
  url: string;
  title?: string;
  tool?: string;
  quality?: string;
  format_id?: string;
  embed_subs?: boolean;
  cookies_header?: string;
  cookies_netscape?: string;
  referer?: string;
  user_agent?: string;
  thumb_url?: string;
  extractor?: string;
}

export interface LibreGetBridgeStatus {
  running: boolean;
  port: number;
  endpoint: string;
  extension_dir: string;
  received_count: number;
  last_received_url: string;
}

export interface LibreGetToolsStatus {
  ytdlp_found: boolean;
  ytdlp_path: string;
  gallerydl_found: boolean;
  gallerydl_path: string;
  ffmpeg_found: boolean;
  ffmpeg_path: string;
  save_dir: string;
}

export interface LibreGetToolUpdateInfo {
  tool_id: string;
  found: boolean;
  path: string;
  source: string;
  local_version: string;
  latest_version: string;
  update_available: boolean;
  note: string;
}

export interface LibreGetBridgeEvent {
  url: string;
  title?: string;
  domain?: string;
}

export interface LibreGetSearchResult {
  id: string;
  title: string;
  uploader: string;
  url: string;
  duration_sec: number;
  duration_str: string;
  thumbnail: string;
  view_count: number;
  provider: string;
}

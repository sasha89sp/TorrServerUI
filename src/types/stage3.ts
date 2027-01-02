export interface SidecarInfo {
  id: string;
  label: string;
  binary_name: string;
  found: boolean;
  source: string;
  path: string;
  size_mb: number;
}

export interface MatrixProbeResult {
  online: boolean;
  url: string;
  version: string;
  ping_ms: number;
  active_torrents: number;
  error: string | null;
}

export interface WebDavProbeResult {
  ok: boolean;
  status_code: number;
  latency_ms: number;
  message: string;
}

export interface WebDavSyncReport {
  files_synced: number;
  bytes_transferred: number;
  playlists_merged: number;
  links_merged: number;
  notes_merged: number;
  episode_progress_merged?: number;
  current_revision: number;
  errors: string[];
}

export interface WebDavRevisionCheck {
  remote_found: boolean;
  remote_rev: number;
  remote_updated_at: number;
  local_rev: number;
  needs_download: boolean;
  needs_upload: boolean;
}

export interface WebDavLiveStatus {
  enabled: boolean;
  schedule: string;
  last_sync_at: number;
  local_rev: number;
  remote_rev: number;
  in_flight: boolean;
  message: string;
}

export interface ProfileSnapshotMeta {
  id: string;
  label: string;
  created_at: number;
  size_bytes: number;
}

export interface ProfileArchiveResult {
  path: string;
  files_count: number;
  size_bytes: number;
}

export interface P2pMessageRecord {
  id: number;
  room: string;
  author: string;
  time: string;
  text: string;
}

export interface AddTorrentPayload {
  link: string;
  title?: string;
  category?: string;
}

export interface RunningSidecarInfo {
  id: string;
  pid: number;
  path: string;
}

export interface AppUpdateCheckResult {
  current_version: string;
  current_build_number?: number | null;
  latest_version: string;
  latest_build_number?: number | null;
  has_update: boolean;
  prerelease?: boolean;
  release_url: string;
  asset_name: string;
  asset_url: string;
  asset_size_bytes?: number;
  checksums_url?: string | null;
  install_supported?: boolean;
  notes_preview: string;
  error: string | null;
}

export interface UpdateProgressEvent {
  stage: 'checking' | 'downloading' | 'verifying' | 'backup' | 'applying' | 'done' | 'error' | 'cancelled';
  progress_pct: number;
  downloaded_mb: number;
  total_mb: number;
  message: string;
}

export interface OpenSourceCreditItem {
  name: string;
  author: string;
  role: string;
  license: string;
  url: string;
}

export interface AboutBundlePayload {
  version: string;
  build_number?: number | null;
  changelog: string;
  credits: OpenSourceCreditItem[];
}

export interface ProcessMetricItem {
  pid: number;
  parent_pid: number;
  name: string;
  role: string;
  cpu_pct: number;
  ram_mb: number;
  private_mb?: number | null;
  virtual_mb: number;
  status: string;
}

export interface DiagnosticsSnapshot {
  ui_cpu_pct: number;
  ui_ram_mb: number;
  total_cpu_pct?: number;
  total_ram_mb?: number;
  total_private_ram_mb?: number | null;
  system_ram_used_gb?: number;
  system_ram_total_gb?: number;
  matrix_online: boolean;
  matrix_ping_ms: number;
  matrix_version: string;
  matrix_ram_mb: number;
  matrix_cache_mb: number;
  rqbit_online: boolean;
  rqbit_ram_mb: number;
  rqbit_count: number;
  dl_bps: number;
  ul_bps: number;
  free_disk_gb: number;
  running_sidecars_count: number;
  processes?: ProcessMetricItem[];
  crash_log_exists: boolean;
  crash_log_content: string;
  app_log_lines: string[];
}

export interface SelfCheckItem {
  id: string;
  label: string;
  status: 'OK' | 'WARN' | 'ERROR';
  detail: string;
}

export interface PlaylistRecord {
  id: string;
  name: string;
  is_system: boolean;
  revision: number;
  updated_at: number;
  position: number;
  sort_mode: string;
  count: number;
}

export interface MusicPlaylistRecord {
  id: string;
  name: string;
  source_url: string;
  created_at: number;
  updated_at: number;
  track_count: number;
}

export interface PlaylistsStatePayload {
  playlists: PlaylistRecord[];
  links: Record<string, string[]>;
  link_dates?: Record<string, Record<string, number>>;
  music_playlists: MusicPlaylistRecord[];
}

export interface PlaylistImportReport {
  source_path: string;
  playlists_imported: number;
  links_imported: number;
  music_playlists_imported: number;
  music_tracks_imported: number;
}

export interface PlaylistExportResult {
  path: string;
  playlists_count: number;
  items_count: number;
}


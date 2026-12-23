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
  latest_version: string;
  has_update: boolean;
  release_url: string;
  asset_name: string;
  asset_url: string;
  notes_preview: string;
  error: string | null;
}


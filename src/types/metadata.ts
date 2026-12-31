export type SearchPreviewScope = 'all_matching' | 'selected_only' | 'entire_query';
export type SelectedFetchPolicy = 'cache_first' | 'always_refresh';

export interface MetadataSettingsConfig {
  auto_fetch: boolean;
  auto_restore_playlist_hashes: boolean;
  sync_posters_to_matrix: boolean;
  prefer_ru_for_cyrillic: boolean;
  search_preview_scope: SearchPreviewScope;
  follow_table_sort: boolean;
  selected_fetch_policy: SelectedFetchPolicy;
  meta_concurrency: number;

  enable_tracker_html: boolean;
  enable_kp_api: boolean;
  enable_tmdb_api: boolean;
  enable_kp_xml_rating: boolean;
  enable_ruwiki: boolean;
  enable_itunes: boolean;
  enable_imdb: boolean;
  enable_tvmaze: boolean;

  show_ratings_overview: boolean;
  show_ratings_cards: boolean;
  show_trailer_button: boolean;

  skip_frames: boolean;
  compact_posters_only: boolean;
}

export const DEFAULT_METADATA_SETTINGS: MetadataSettingsConfig = {
  auto_fetch: true,
  auto_restore_playlist_hashes: true,
  sync_posters_to_matrix: true,
  prefer_ru_for_cyrillic: true,
  search_preview_scope: 'entire_query',
  follow_table_sort: true,
  selected_fetch_policy: 'cache_first',
  meta_concurrency: 2,

  enable_tracker_html: true,
  enable_kp_api: true,
  enable_tmdb_api: true,
  enable_kp_xml_rating: true,
  enable_ruwiki: true,
  enable_itunes: true,
  enable_imdb: true,
  enable_tvmaze: true,

  show_ratings_overview: true,
  show_ratings_cards: true,
  show_trailer_button: true,

  skip_frames: true,
  compact_posters_only: true,
};

export interface MetadataCacheStats {
  files_count: number;
  size_bytes: number;
  size_text: string;
  path: string;
}

export interface MetadataKeysStatus {
  has_kp_key: boolean;
  has_tmdb_key: boolean;
  kp_masked: string;
  tmdb_masked: string;
}

export interface MetadataProbeResult {
  title: string;
  source: string;
  year: number | null;
  rating: string;
  description: string;
  latency_ms: number;
  error: string | null;
}

export interface ResolvedMetadata {
  title: string;
  year: number | null;
  poster_url: string | null;
  description: string;
  kp_rating: number | null;
  imdb_rating: number | null;
  source: string;
  cached: boolean;
  latency_ms: number;
  fetched_at: number;
  imdb_id?: string | null;
  kp_id?: number | null;
  topic_url?: string | null;
  diag?: string | null;
}

export type ColumnGroup = 'general' | 'video' | 'audio' | 'torrent_p2p' | 'action';

export type ColumnDataType =
  | 'checkbox'
  | 'poster'
  | 'integer'
  | 'float'
  | 'text'
  | 'title'
  | 'badge'
  | 'status'
  | 'date'
  | 'duration'
  | 'bytes'
  | 'speed'
  | 'percent'
  | 'ratio'
  | 'rating_stars'
  | 'bool_icon'
  | 'progress_bar'
  | 'sparkline_speed'
  | 'hash'
  | 'path'
  | 'action_btn';

export type ColumnPin = 'none' | 'left' | 'right';

export type HeatmapRule =
  | 'none'
  | 'seeds_amber'
  | 'size_violet_8gb'
  | 'rating_kp_amber'
  | 'rating_imdb_cyan'
  | 'audio_flac_teal'
  | 'progress_cyan'
  | 'ratio_health'
  | 'error_danger'
  | 'speed_green';

export type SummaryOp = 'none' | 'count' | 'sum' | 'avg' | 'max' | 'min' | 'ratio' | 'count_true';
export type DateFormatKindV2 = 'dd.mm.yy' | 'dd_mon_yy' | 'relative';
export type CheckboxShowMode = 'hover' | 'selection' | 'always';
export type TableWidthModeV2 = 'auto' | 'full';
export type RowViewMode = 'compact' | 'expanded_poster';
export type RowDoubleClickAction = 'play_pause' | 'open_inspector' | 'toggle_series' | 'cast_tv' | 'none';
export type SeriesPlayMode = 'picker' | 'drawer' | 'resume_auto';

export interface RowDisplaySettings {
  rowViewMode?: RowViewMode;
  expandedPosterPx?: number;
  expandedHeaderScalePct?: number;
  expandedShowDesc?: boolean;
}

export interface ColumnSpec {
  index: number;
  id: string;
  group: ColumnGroup;
  label: string;
  dataType: ColumnDataType;
  defaultWidth: number;
  minWidth: number;
  priority: 1 | 2 | 3 | 4;
  sortable: boolean;
  filterable: boolean;
  groupable: boolean;
  editable: boolean;
  heatmapRule: HeatmapRule;
  summaryOp: SummaryOp;
  pinDefault: ColumnPin;
  rightAlign: boolean;
  mono: boolean;
  actionGlyph?: string;
}

export interface SortKey {
  colId: string;
  desc: boolean;
}

export interface ColumnRuntimeState {
  id: string;
  visible: boolean;
  widthPx: number;
  pin: ColumnPin;
}

export interface CustomTablePresetSnapshot {
  name: string;
  columns: ColumnRuntimeState[];
  sortStack: SortKey[];
  enabledSummaries: string[];
  widthMode: TableWidthModeV2;
  groupBy: string | null;
  rowHeightPx?: number;
  widthScalePct?: number;
  rowViewMode?: RowViewMode;
  expandedPosterPx?: number;
  expandedHeaderScalePct?: number;
  expandedShowDesc?: boolean;
  doubleClickAction?: RowDoubleClickAction;
  seriesPlayMode?: SeriesPlayMode;
}

export interface TableV2Config {
  schemaVersion: 3;
  revision: number;
  columns: ColumnRuntimeState[];
  sortStack: SortKey[];
  columnFilters: Record<string, string>;
  groupBy: string | null;
  widthMode: TableWidthModeV2;
  rowHeightPx?: number;
  widthScalePct?: number;
  rowViewMode?: RowViewMode;
  expandedPosterPx?: number;
  expandedHeaderScalePct?: number;
  expandedShowDesc?: boolean;
  doubleClickAction?: RowDoubleClickAction;
  seriesPlayMode?: SeriesPlayMode;
  dateFormat: DateFormatKindV2;
  checkboxMode: CheckboxShowMode;
  showSummary: boolean;
  enabledSummaries: string[];
  heatTints: boolean;
  showProgressBar: boolean;
  showSparklines: boolean;
  hoverFreeze: boolean;
  activePreset: string;
  customPresets: Record<string, CustomTablePresetSnapshot>;
}

export interface PerTabTableStore {
  schemaVersion: 2 | 3;
  shared: TableV2Config;
  perTab: Record<string, TableV2Config>;
  activeReleasePlaylist?: string;
}

export interface SummaryMetricSpec {
  index: number;
  key: string;
  label: string;
  defaultEnabled: boolean;
}

export interface SummaryDisplayChip {
  key: string;
  label: string;
  value: string;
  /** 0=neutral, 1=ok, 2=running, 3=warn, 4=skip, 5=error */
  semantic: 0 | 1 | 2 | 3 | 4 | 5;
}

export type WidgetPlacement =
  | 'row1_left'
  | 'row1_center'
  | 'row1_right'
  | 'row2_left'
  | 'row2_right'
  | 'row3'
  | 'more_menu'
  | 'popover';

export type HeaderPresetKind = 'compact' | 'standard' | 'power';

export interface HeaderWidgetSpec {
  id: string;
  label: string;
  group: string;
  relevantTabs: string[];
  defaultVisible: boolean;
  defaultPlacement: WidgetPlacement;
  defaultOrder: number;
  primaryAccent: boolean;
  estWidthPx: number;
}

export interface HeaderWidgetState {
  id: string;
  visible: boolean;
  placement: WidgetPlacement;
  order: number;
}

export interface HeaderConfig {
  preset: HeaderPresetKind;
  searchWidthPx: number;
  syncSearchPosition: boolean;
  showRow3: boolean;
  showMiniPlayerSlot: boolean;
  widgets: HeaderWidgetState[];
}

export interface TableUndoAction {
  label: string;
  restore: () => void;
}

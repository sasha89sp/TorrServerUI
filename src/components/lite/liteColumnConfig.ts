export type LiteTableId = 'movies' | 'music' | 'clips' | 'downloads';

export interface LiteColumnDef {
  id: string;
  label: string;
  visible: boolean;
  sortable?: boolean;
  locked?: boolean;
  className: string;
  width?: number;
  defaultWidth?: number;
  minWidth?: number;
}

export type LiteColumnsState = Record<LiteTableId, LiteColumnDef[]>;

const STORAGE_KEY = 'asrx.lite.columns.v1';

export const LITE_TABLE_LABELS: Record<LiteTableId, string> = {
  movies: 'Фильмы',
  music: 'Музыка',
  clips: 'Видеоклипы',
  downloads: 'Загрузки',
};

export function createDefaultLiteColumns(): LiteColumnsState {
  return {
    movies: [
      { id: 'title', label: 'Название и описание', visible: true, sortable: true, locked: true, className: 'col-title', minWidth: 200 },
      { id: 'rating', label: 'Рейтинг', visible: true, sortable: true, className: 'col-rating', defaultWidth: 122, minWidth: 86 },
      { id: 'quality', label: 'Качество', visible: true, sortable: true, className: 'col-quality', defaultWidth: 84, minWidth: 68 },
      { id: 'size', label: 'Размер', visible: true, sortable: true, className: 'col-size', defaultWidth: 74, minWidth: 60 },
      { id: 'seeds', label: 'Сиды', visible: true, sortable: true, className: 'col-seeds', defaultWidth: 112, minWidth: 78 },
      { id: 'date', label: 'Дата', visible: true, sortable: true, className: 'col-date', defaultWidth: 88, minWidth: 74 },
      { id: 'actions', label: 'Действия', visible: true, sortable: false, locked: true, className: 'col-actions', defaultWidth: 344, minWidth: 280 },
    ],
    music: [
      { id: 'title', label: 'Трек', visible: true, sortable: true, locked: true, className: 'col-title', minWidth: 200 },
      { id: 'artist', label: 'Исполнитель', visible: true, sortable: true, className: 'col-artist', defaultWidth: 220, minWidth: 120 },
      { id: 'duration', label: 'Время', visible: true, sortable: true, className: 'col-size', defaultWidth: 78, minWidth: 60 },
      { id: 'actions', label: 'Действия', visible: true, sortable: false, locked: true, className: 'col-actions-compact', defaultWidth: 190, minWidth: 160 },
    ],
    clips: [
      { id: 'title', label: 'Клип', visible: true, sortable: true, locked: true, className: 'col-title', minWidth: 200 },
      { id: 'uploader', label: 'Канал', visible: true, sortable: true, className: 'col-artist', defaultWidth: 180, minWidth: 110 },
      { id: 'duration', label: 'Время', visible: true, sortable: true, className: 'col-size', defaultWidth: 78, minWidth: 60 },
      { id: 'actions', label: 'Действия', visible: true, sortable: false, locked: true, className: 'col-actions-3', defaultWidth: 356, minWidth: 290 },
    ],
    downloads: [
      { id: 'title', label: 'Название', visible: true, sortable: true, locked: true, className: 'col-title', minWidth: 200 },
      { id: 'size', label: 'Размер', visible: true, sortable: true, className: 'col-size', defaultWidth: 82, minWidth: 64 },
      { id: 'progress', label: 'Статус / Сиды', visible: true, sortable: true, className: 'col-progress', defaultWidth: 190, minWidth: 130 },
      { id: 'date', label: 'Дата', visible: true, sortable: true, className: 'col-date', defaultWidth: 88, minWidth: 74 },
      { id: 'actions', label: 'Действия', visible: true, sortable: false, locked: true, className: 'col-actions', defaultWidth: 344, minWidth: 280 },
    ],
  };
}

function clampWidth(col: LiteColumnDef, raw?: unknown): number | undefined {
  if (typeof raw !== 'number' || !Number.isFinite(raw)) return undefined;
  const minW = col.minWidth ?? 60;
  return Math.max(minW, Math.min(900, Math.round(raw)));
}

function mergeTableColumns(defaults: LiteColumnDef[], saved: unknown): LiteColumnDef[] {
  if (!Array.isArray(saved)) return defaults;
  const byId = new Map(defaults.map((c) => [c.id, c]));
  const result: LiteColumnDef[] = [];
  const seen = new Set<string>();

  for (const item of saved) {
    if (!item || typeof item !== 'object') continue;
    const raw = item as { id?: unknown; visible?: unknown; width?: unknown };
    if (typeof raw.id !== 'string') continue;
    const base = byId.get(raw.id);
    if (!base || seen.has(base.id)) continue;
    seen.add(base.id);
    result.push({
      ...base,
      visible: base.locked ? true : typeof raw.visible === 'boolean' ? raw.visible : base.visible,
      width: clampWidth(base, raw.width),
    });
  }

  for (const col of defaults) {
    if (!seen.has(col.id)) {
      const actIdx = result.findIndex((c) => c.id === 'actions');
      if (actIdx >= 0 && col.id !== 'actions') {
        result.splice(actIdx, 0, { ...col });
      } else {
        result.push({ ...col });
      }
    }
  }
  return result;
}

export function loadLiteColumnsState(): LiteColumnsState {
  const defaults = createDefaultLiteColumns();
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<Record<LiteTableId, unknown>>;
    return {
      movies: mergeTableColumns(defaults.movies, parsed.movies),
      music: mergeTableColumns(defaults.music, parsed.music),
      clips: mergeTableColumns(defaults.clips, parsed.clips),
      downloads: mergeTableColumns(defaults.downloads, parsed.downloads),
    };
  } catch {
    return defaults;
  }
}

export function saveLiteColumnsState(state: LiteColumnsState): void {
  try {
    const compact = {
      movies: state.movies.map((c) => ({ id: c.id, visible: c.visible, width: c.width })),
      music: state.music.map((c) => ({ id: c.id, visible: c.visible, width: c.width })),
      clips: state.clips.map((c) => ({ id: c.id, visible: c.visible, width: c.width })),
      downloads: state.downloads.map((c) => ({ id: c.id, visible: c.visible, width: c.width })),
    };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(compact));
  } catch {
    // ignore quota errors
  }
}

export function reorderLiteColumn(cols: LiteColumnDef[], fromId: string, toId: string): LiteColumnDef[] {
  if (fromId === toId) return cols;
  const fromIdx = cols.findIndex((c) => c.id === fromId);
  const toIdx = cols.findIndex((c) => c.id === toId);
  if (fromIdx < 0 || toIdx < 0) return cols;
  const copy = [...cols];
  const [moved] = copy.splice(fromIdx, 1);
  copy.splice(toIdx, 0, moved);
  return copy;
}

export function moveLiteColumnByStep(cols: LiteColumnDef[], colId: string, delta: -1 | 1): LiteColumnDef[] {
  const idx = cols.findIndex((c) => c.id === colId);
  const target = idx + delta;
  if (idx < 0 || target < 0 || target >= cols.length) return cols;
  const copy = [...cols];
  const [moved] = copy.splice(idx, 1);
  copy.splice(target, 0, moved);
  return copy;
}

export function toggleLiteColumnVisibility(cols: LiteColumnDef[], colId: string): LiteColumnDef[] {
  return cols.map((c) => (c.id === colId && !c.locked ? { ...c, visible: !c.visible } : c));
}

export function setLiteColumnWidth(cols: LiteColumnDef[], colId: string, width: number | undefined): LiteColumnDef[] {
  return cols.map((c) => {
    if (c.id !== colId) return c;
    return { ...c, width: width === undefined ? undefined : clampWidth(c, width) };
  });
}

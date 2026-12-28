export type LiteTableId = 'movies' | 'music' | 'clips' | 'downloads';

export interface LiteColumnDef {
  id: string;
  label: string;
  visible: boolean;
  sortable?: boolean;
  locked?: boolean;
  className: string;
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
      { id: 'title', label: 'Название и описание', visible: true, sortable: true, locked: true, className: 'col-title' },
      { id: 'rating', label: 'Рейтинг', visible: true, sortable: true, className: 'col-rating' },
      { id: 'quality', label: 'Качество', visible: true, sortable: true, className: 'col-quality' },
      { id: 'size', label: 'Размер', visible: true, sortable: true, className: 'col-size' },
      { id: 'seeds', label: 'Сиды', visible: true, sortable: true, className: 'col-seeds' },
      { id: 'actions', label: 'Действия', visible: true, sortable: false, locked: true, className: 'col-actions' },
    ],
    music: [
      { id: 'title', label: 'Трек', visible: true, sortable: true, locked: true, className: 'col-title' },
      { id: 'artist', label: 'Исполнитель', visible: true, sortable: true, className: 'col-artist' },
      { id: 'duration', label: 'Время', visible: true, sortable: true, className: 'col-size' },
      { id: 'actions', label: 'Действия', visible: true, sortable: false, locked: true, className: 'col-actions-compact' },
    ],
    clips: [
      { id: 'title', label: 'Клип', visible: true, sortable: true, locked: true, className: 'col-title' },
      { id: 'uploader', label: 'Канал', visible: true, sortable: true, className: 'col-artist' },
      { id: 'duration', label: 'Время', visible: true, sortable: true, className: 'col-size' },
      { id: 'actions', label: 'Действия', visible: true, sortable: false, locked: true, className: 'col-actions-3' },
    ],
    downloads: [
      { id: 'title', label: 'Название', visible: true, sortable: true, locked: true, className: 'col-title' },
      { id: 'size', label: 'Размер', visible: true, sortable: true, className: 'col-size' },
      { id: 'progress', label: 'Статус / Сиды', visible: true, sortable: true, className: 'col-progress' },
      { id: 'actions', label: 'Действия', visible: true, sortable: false, locked: true, className: 'col-actions' },
    ],
  };
}

function mergeTableColumns(defaults: LiteColumnDef[], saved: unknown): LiteColumnDef[] {
  if (!Array.isArray(saved)) return defaults;
  const byId = new Map(defaults.map((c) => [c.id, c]));
  const result: LiteColumnDef[] = [];
  const seen = new Set<string>();

  for (const item of saved) {
    if (!item || typeof item !== 'object') continue;
    const raw = item as { id?: unknown; visible?: unknown };
    if (typeof raw.id !== 'string') continue;
    const base = byId.get(raw.id);
    if (!base || seen.has(base.id)) continue;
    seen.add(base.id);
    result.push({
      ...base,
      visible: base.locked ? true : typeof raw.visible === 'boolean' ? raw.visible : base.visible,
    });
  }

  for (const col of defaults) {
    if (!seen.has(col.id)) result.push({ ...col });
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
      movies: state.movies.map((c) => ({ id: c.id, visible: c.visible })),
      music: state.music.map((c) => ({ id: c.id, visible: c.visible })),
      clips: state.clips.map((c) => ({ id: c.id, visible: c.visible })),
      downloads: state.downloads.map((c) => ({ id: c.id, visible: c.visible })),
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

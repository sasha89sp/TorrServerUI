import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { MASTER_COLUMN_CATALOG, findColumnSpec } from '../../data/tableCatalog';
import { computeAutoVisibleColumns } from '../../data/tablePresets';
import type { DesignConfig, LayoutConfig, MediaRow } from '../../types/argus';
import type { ColumnPin, ColumnRuntimeState, TableV2Config } from '../../types/tableV2';
import { clampExpandedHeaderScalePct, clampExpandedPosterPx } from '../../utils/mediaText';
import { logUiAction } from '../../utils/activityLogger';
import { getCellRawValue, getHeatmapClass, sortMediaRows } from '../../utils/tableCellValue';
import { ArgusIcon } from '../ArgusIcon';
import {
  getEpisodeItems,
  isLikelySeriesRow,
  parseSavedEpisodeRawIdx,
  type EpisodeItem,
} from '../../utils/mediaEpisodes';
import { UiSurface } from '../primitives/UiSurface';
import { ExpandedDescPanel, ExpandedPosterCell } from './ExpandedMediaCard';
import { EpisodePickerPopover } from './EpisodePickerPopover';
import { TableCellRenderer } from './TableCellRenderer';
import { TableContextMenu, type ContextMenuState } from './TableContextMenu';

type VirtualEntry =
  | { kind: 'group'; key: string; label: string; count: number }
  | { kind: 'row'; key: string; row: MediaRow; idx: number }
  | { kind: 'episodes'; key: string; row: MediaRow; episodes: EpisodeItem[] };

interface UnifiedTableV2Props {
  rows: MediaRow[];
  config: TableV2Config;
  design: DesignConfig;
  layout: LayoutConfig;
  selectedId: string | null;
  checkedIds: Set<string>;
  skeletonMode: boolean;
  editMode: boolean;
  manualSortActive?: boolean;
  onExitManualSort?: () => void;
  playlistMemberHashes?: Set<string>;
  onOpenPlaylistPicker?: (row: MediaRow, anchor: { x: number; y: number }) => void;
  onReorderRows?: (orderedHashes: string[]) => void;
  onSelect: (row: MediaRow) => void;
  onToggleCheck: (id: string) => void;
  onToggleCheckAll: () => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onInspectRow?: (row: MediaRow) => void;
  onPlayFile?: (row: MediaRow, fileIndex: number) => void;
  onCastFile?: (row: MediaRow, fileIndex: number, label?: string) => void;
  onLoadFiles?: (row: MediaRow) => Promise<void> | void;
  loadingFilesId?: string | null;
  getSavedEpisodeIdx?: (row: MediaRow) => number | null;
  onUpdateConfig: (next: TableV2Config, undoLabel?: string) => void;
  onOpenTableConfig: (initialTab?: 'columns' | 'view' | 'summary') => void;
  lanBaseUrl?: string;
  emptyText?: string;
  emptyActionLabel?: string;
  onEmptyAction?: () => void;
  isTrashTab?: boolean;
  getRowPlayState?: (row: MediaRow) => 'playing' | 'paused' | 'idle';
  onVisibleRowsChange?: (rows: MediaRow[]) => void;
  initialScrollTop?: number;
  onScrollChange?: (scrollTop: number) => void;
}

const OVERSCAN = 6;
const THEAD_H = 31;
const GROUP_ROW_H = 28;

function isTextSortColumn(dataType: string): boolean {
  return (
    dataType === 'title' ||
    dataType === 'text' ||
    dataType === 'path' ||
    dataType === 'badge' ||
    dataType === 'status' ||
    dataType === 'hash'
  );
}

interface ColDragState {
  colId: string;
  label: string;
  pointerId: number;
  startX: number;
  startY: number;
  active: boolean;
  overId: string | null;
  insertAfter: boolean;
  threshold: number;
}

export const UnifiedTableV2: React.FC<UnifiedTableV2Props> = React.memo(({
  rows,
  config,
  design,
  layout,
  selectedId,
  checkedIds,
  skeletonMode,
  editMode,
  manualSortActive = false,
  onExitManualSort,
  playlistMemberHashes,
  onOpenPlaylistPicker,
  onReorderRows,
  onSelect,
  onToggleCheck,
  onToggleCheckAll,
  onRowAction,
  onInspectRow,
  onPlayFile,
  onCastFile,
  onLoadFiles,
  loadingFilesId = null,
  getSavedEpisodeIdx,
  onUpdateConfig,
  onOpenTableConfig,
  lanBaseUrl,
  emptyText,
  emptyActionLabel,
  onEmptyAction,
  isTrashTab = false,
  getRowPlayState,
  onVisibleRowsChange,
  initialScrollTop,
  onScrollChange,
}) => {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const restoredScrollRef = useRef(false);
  const shellRef = useRef<HTMLDivElement | null>(null);
  const tableRef = useRef<HTMLTableElement | null>(null);
  const colRefs = useRef<Map<string, HTMLTableColElement>>(new Map());
  const headerRefs = useRef<Map<string, HTMLTableCellElement>>(new Map());
  const rowRefs = useRef<Map<string, HTMLElement>>(new Map());
  const justDraggedRef = useRef(false);
  const dragStateRef = useRef<ColDragState | null>(null);
  const rowDragRef = useRef<{
    rowId: string;
    infohash: string;
    label: string;
    pointerId: number;
    startX: number;
    startY: number;
    active: boolean;
    overRowId: string | null;
    insertAfter: boolean;
    threshold: number;
  } | null>(null);

  const [viewportW, setViewportW] = useState(960);
  const [viewportH, setViewportH] = useState(480);
  const [scrollTop, setScrollTop] = useState(0);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState>(null);
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(new Set());
  const [expandedSeriesId, setExpandedSeriesId] = useState<string | null>(null);
  const [selectedSeasonMap, setSelectedSeasonMap] = useState<Record<string, number | 'all'>>({});
  const [pickerState, setPickerState] = useState<{ rowId: string; anchor: { x: number; y: number } } | null>(null);
  const seriesPlayMode = config.seriesPlayMode ?? 'picker';

  const handleToggleSeries = useCallback(
    (r: MediaRow) => {
      setExpandedSeriesId((prev) => {
        if (prev === r.id) return null;
        const eps = getEpisodeItems(r);
        if (eps.length === 0 && onLoadFiles) {
          void onLoadFiles(r);
        }
        return r.id;
      });
    },
    [onLoadFiles]
  );

  // Pointer drag-and-drop & live resize visual state
  const [dragVisual, setDragVisual] = useState<{
    colId: string;
    label: string;
    x: number;
    y: number;
    overId: string | null;
    insertAfter: boolean;
  } | null>(null);
  const [rowDragVisual, setRowDragVisual] = useState<{
    rowId: string;
    label: string;
    x: number;
    y: number;
    overRowId: string | null;
    insertAfter: boolean;
  } | null>(null);
  const [resizeGuideX, setResizeGuideX] = useState<number | null>(null);
  const [resizingColId, setResizingColId] = useState<string | null>(null);
  const resizeStateRef = useRef<{
    colId: string;
    pointerId: number;
    startX: number;
    startW: number;
    startTotalW: number;
    minW: number;
    finalW: number;
    isPinnedLeft: boolean;
  } | null>(null);

  const configRef = useRef(config);
  configRef.current = config;
  const manualSortActiveRef = useRef(manualSortActive);
  manualSortActiveRef.current = manualSortActive;
  const onExitManualSortRef = useRef(onExitManualSort);
  onExitManualSortRef.current = onExitManualSort;
  const onUpdateConfigRef = useRef(onUpdateConfig);
  onUpdateConfigRef.current = onUpdateConfig;
  const onReorderRowsRef = useRef(onReorderRows);
  onReorderRowsRef.current = onReorderRows;

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    if (el.clientWidth > 0) setViewportW(el.clientWidth);
    if (el.clientHeight > 0) setViewportH(el.clientHeight);
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        setViewportW(Math.floor(entry.contentRect.width));
        setViewportH(Math.floor(entry.contentRect.height));
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const isExpandedView = config.rowViewMode === 'expanded_poster';
  const expandedPosterPx = clampExpandedPosterPx(config.expandedPosterPx);
  const expandedHeaderScalePct = clampExpandedHeaderScalePct(config.expandedHeaderScalePct);
  const expandedShowDesc = config.expandedShowDesc ?? true;
  const expandedMediaKind = useMemo<'poster' | 'square' | 'clip'>(() => {
    if (
      config.activePreset === 'music_wave_chart' ||
      config.activePreset === 'my_tracks' ||
      config.activePreset === 'music_queue' ||
      config.activePreset === 'hum_tracks' ||
      config.activePreset === 'all_playlists'
    ) {
      return 'square';
    }
    if (config.activePreset === 'libreget_media') {
      return 'clip';
    }
    const first = rows[0];
    if (first) {
      if (
        first.type === 'Трек' ||
        first.type === 'Альбом' ||
        first.source === 'hum' ||
        first.source === 'libreget_audio' ||
        first.id.startsWith('hum-') ||
        first.id.startsWith('lga-')
      ) {
        return 'square';
      }
      if (
        first.source === 'libreget_video' ||
        first.id.startsWith('lgv-') ||
        first.id.startsWith('lg-clip-')
      ) {
        return 'clip';
      }
    }
    return 'poster';
  }, [config.activePreset, rows]);
  const expandedPosterW =
    expandedMediaKind === 'square'
      ? expandedPosterPx
      : expandedMediaKind === 'clip'
        ? Math.min(240, Math.round(expandedPosterPx * 1.42))
        : Math.round((expandedPosterPx * 2) / 3);
  const rowHeight = config.rowHeightPx ?? design.sizes.table_row_px ?? 38;
  const effectiveRowHeight = isExpandedView ? expandedPosterPx + 12 : rowHeight;
  const expandedTopRowH = isExpandedView
    ? expandedShowDesc
      ? Math.max(36, Math.round(effectiveRowHeight / 3))
      : effectiveRowHeight
    : rowHeight;
  const expandedDescRowH =
    isExpandedView && expandedShowDesc ? Math.max(32, effectiveRowHeight - expandedTopRowH) : 0;
  const expandedSpanCount = expandedShowDesc ? 2 : 1;
  const widthScale = Math.max(0.6, Math.min(1.8, (config.widthScalePct ?? 100) / 100));
  const clampedPosterPx = Math.max(16, Math.min(design.sizes.poster_px || 28, Math.max(16, rowHeight - 8)));

  useEffect(() => {
    if (restoredScrollRef.current || !scrollRef.current || !initialScrollTop || initialScrollTop <= 0) return;
    scrollRef.current.scrollTop = initialScrollTop;
    setScrollTop(initialScrollTop);
    restoredScrollRef.current = true;
  }, [initialScrollTop, rows.length]);

  const visibleCols = useMemo(() => {
    const rawScaled =
      widthScale === 1
        ? config
        : {
            ...config,
            columns: config.columns.map((c) =>
              c.id === 'select_cb'
                ? c
                : { ...c, widthPx: Math.max(28, Math.round(c.widthPx * widthScale)) }
            ),
          };
    const base = computeAutoVisibleColumns(rawScaled, viewportW).filter((c) => Boolean(findColumnSpec(c.id)));
    const pinned: ColumnRuntimeState[] = [];
    const rest: ColumnRuntimeState[] = [];
    for (const c of base) {
      if (c.pin === 'left') pinned.push(c);
      else rest.push(c);
    }
    const ordered = pinned.length > 0 && rest.length > 0 ? [...pinned, ...rest] : base;
    return ordered.map((c) => {
      if (c.id === 'poster') {
        const minPosterColW = isExpandedView
          ? expandedPosterW + 14
          : clampedPosterPx > 30
            ? clampedPosterPx + 14
            : c.widthPx;
        return minPosterColW > c.widthPx ? { ...c, widthPx: minPosterColW } : c;
      }
      return c;
    });
  }, [config, viewportW, widthScale, isExpandedView, expandedPosterW, clampedPosterPx]);

  const totalTableMinWidth = useMemo(
    () => visibleCols.reduce((sum, c) => sum + c.widthPx, 0) + 34,
    [visibleCols]
  );

  const { leadingSpanCols, topCols, leadingStickyW } = useMemo(() => {
    const posterIdx = visibleCols.findIndex((c) => c.id === 'poster');
    const titleIdx = visibleCols.findIndex((c) => c.id === 'title');
    const splitIdx =
      posterIdx >= 0 && (titleIdx < 0 || posterIdx < titleIdx)
        ? posterIdx + 1
        : titleIdx > 0
          ? titleIdx
          : 0;
    const leading = visibleCols.slice(0, splitIdx);
    const top = visibleCols.slice(splitIdx);
    let stickyW = 0;
    for (const c of leading) {
      if (c.pin === 'left') stickyW += c.widthPx;
    }
    return { leadingSpanCols: leading, topCols: top, leadingStickyW: stickyW };
  }, [visibleCols]);

  // Sticky left offsets for pinned-left columns (partitioned first so sticky columns never overlap unpinned ones)
  const stickyOffsets = useMemo(() => {
    const offsets = new Map<string, number>();
    let acc = 0;
    let lastStickyId: string | null = null;
    for (const c of visibleCols) {
      if (c.pin === 'left') {
        offsets.set(c.id, acc);
        acc += c.widthPx;
        lastStickyId = c.id;
      }
    }
    return { offsets, lastStickyId };
  }, [visibleCols]);

  const visibleColsRef = useRef(visibleCols);
  visibleColsRef.current = visibleCols;

  // Sorted & optionally grouped rows (single source of truth: sortStack, unless manual playlist order is active)
  const entries = useMemo<VirtualEntry[]>(() => {
    const origIdxMap = new Map<string, number>();
    rows.forEach((r, i) => origIdxMap.set(r.id, i));
    const sorted = manualSortActive ? rows : sortMediaRows(rows, config.sortStack);
    const preserveOrigIdx =
      config.sortStack[0]?.colId === 'position' ||
      config.sortStack[0]?.colId === 'queue_pos' ||
      config.sortStack[0]?.colId === 'track_no';
    const out: VirtualEntry[] = [];
    const pushRowWithOptionalEpisodes = (row: MediaRow, idx: number) => {
      out.push({ kind: 'row', key: row.id, row, idx });
      if (expandedSeriesId === row.id) {
        const episodes = getEpisodeItems(row);
        if (episodes.length > 1 || isLikelySeriesRow(row)) {
          out.push({ kind: 'episodes', key: `ep-${row.id}`, row, episodes });
        }
      }
    };
    if (!config.groupBy) {
      sorted.forEach((row, idx) => {
        pushRowWithOptionalEpisodes(row, preserveOrigIdx ? (origIdxMap.get(row.id) ?? idx) : idx);
      });
      return out;
    }
    const groups = new Map<string, MediaRow[]>();
    sorted.forEach((row, idx) => {
      const label = String(getCellRawValue(row, idx, config.groupBy!, config.dateFormat)) || '—';
      const list = groups.get(label) || [];
      list.push(row);
      groups.set(label, list);
    });
    let runningIdx = 0;
    for (const [label, list] of groups.entries()) {
      out.push({ kind: 'group', key: `grp-${label}`, label, count: list.length });
      if (!collapsedGroups.has(label)) {
        for (const row of list) {
          pushRowWithOptionalEpisodes(row, preserveOrigIdx ? (origIdxMap.get(row.id) ?? runningIdx++) : runningIdx++);
        }
      }
    }
    return out;
  }, [rows, config.sortStack, config.groupBy, config.dateFormat, collapsedGroups, manualSortActive, expandedSeriesId]);

  // Precompute cumulative vertical offsets (handles 28px group headers + compact/expanded rows + optional episode drawer)
  const entryOffsets = useMemo(() => {
    const offsets = new Array<number>(entries.length + 1);
    offsets[0] = 0;
    const epCols = Math.max(1, Math.floor(Math.max(240, viewportW - 40) / 226));
    for (let i = 0; i < entries.length; i++) {
      const en = entries[i];
      let h = effectiveRowHeight;
      if (en.kind === 'group') {
        h = GROUP_ROW_H;
      } else if (en.kind === 'episodes') {
        if (en.episodes.length === 0) {
          h = 84;
        } else {
          const seasonsSet = new Set(en.episodes.map((e) => e.season));
          const activeSeason = selectedSeasonMap[en.row.id] ?? 'all';
          const shownCount =
            activeSeason === 'all'
              ? en.episodes.length
              : en.episodes.filter((e) => e.season === activeSeason).length;
          const rowsN = Math.ceil(shownCount / epCols);
          const gridH = Math.min(224, Math.max(36, rowsN * 34));
          const seasonBarH = seasonsSet.size > 1 ? 28 : 0;
          h = 56 + seasonBarH + gridH;
        }
      }
      offsets[i + 1] = offsets[i] + h;
    }
    return offsets;
  }, [entries, effectiveRowHeight, viewportW, selectedSeasonMap]);

  const totalBodyH = entryOffsets[entries.length] || 0;
  const bodyViewportH = Math.max(0, viewportH - THEAD_H);

  // Clamp scrollTop when list shrinks (e.g. switching from a long tab to a shorter one).
  useEffect(() => {
    const maxScroll = Math.max(0, totalBodyH - bodyViewportH);
    if (scrollTop > maxScroll) {
      setScrollTop(maxScroll);
      if (scrollRef.current) scrollRef.current.scrollTop = maxScroll;
    }
  }, [totalBodyH, bodyViewportH, scrollTop]);

  // Virtual window computation (binary search over cumulative offsets)
  const { startIdx, endIdx, topPad, bottomPad } = useMemo(() => {
    if (entries.length === 0) {
      return { startIdx: 0, endIdx: 0, topPad: 0, bottomPad: 0 };
    }
    const targetTop = Math.max(0, scrollTop - THEAD_H);
    const targetBottom = targetTop + bodyViewportH + THEAD_H;
    let lo = 0;
    let hi = entries.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (entryOffsets[mid + 1] <= targetTop) lo = mid + 1;
      else hi = mid;
    }
    const sIdx = Math.max(0, lo - OVERSCAN);
    let eIdx = lo;
    while (eIdx < entries.length && entryOffsets[eIdx] < targetBottom) eIdx++;
    eIdx = Math.min(entries.length, eIdx + OVERSCAN);
    return {
      startIdx: sIdx,
      endIdx: eIdx,
      topPad: entryOffsets[sIdx],
      bottomPad: Math.max(0, totalBodyH - entryOffsets[eIdx]),
    };
  }, [entries.length, entryOffsets, totalBodyH, scrollTop, bodyViewportH]);

  const windowEntries = entries.slice(startIdx, endIdx);

  const visibleHeadSig = windowEntries
    .filter((en): en is Extract<VirtualEntry, { kind: 'row' }> => en.kind === 'row')
    .slice(0, 12)
    .map((en) => en.row.id)
    .join('|');
  useEffect(() => {
    if (!onVisibleRowsChange) return;
    const vis = entries
      .slice(startIdx, Math.min(entries.length, startIdx + 24))
      .filter((en): en is Extract<VirtualEntry, { kind: 'row' }> => en.kind === 'row')
      .map((en) => en.row);
    onVisibleRowsChange(vis);
  }, [onVisibleRowsChange, visibleHeadSig, entries, startIdx]);

  const orderedRowsRef = useRef<MediaRow[]>([]);
  const orderedRows = useMemo(
    () =>
      entries
        .filter((en): en is Extract<VirtualEntry, { kind: 'row' }> => en.kind === 'row')
        .map((en) => en.row),
    [entries]
  );
  orderedRowsRef.current = orderedRows;

  const handleOpenSeriesPicker = useCallback(
    (r: MediaRow, anchor: { x: number; y: number }) => {
      const epsCount = getEpisodeItems(r).length;
      setPickerState({ rowId: r.id, anchor });
      logUiAction('Таблицы', 'ok', 'Открыт выбор серий', `${r.title} (eps=${epsCount})`);
    },
    []
  );

  const handleCellRowAction = useCallback(
    (aid: string, r: MediaRow, e: React.MouseEvent) => {
      if (aid === 'act_more') {
        setCtxMenu({ kind: 'row', x: e.clientX, y: e.clientY, row: r });
      } else if (aid === 'act_add_playlist' && onOpenPlaylistPicker) {
        const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
        onOpenPlaylistPicker(r, { x: rect.left, y: rect.bottom });
      } else if (aid === 'act_play' && isLikelySeriesRow(r)) {
        const eps = getEpisodeItems(r);
        if (seriesPlayMode === 'drawer') {
          handleToggleSeries(r);
          logUiAction('Таблицы', 'ok', 'Play → раскрыты серии', `${r.title} (${eps.length})`);
        } else if (seriesPlayMode === 'picker' && (eps.length > 1 || eps.length === 0)) {
          const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
          setPickerState({ rowId: r.id, anchor: { x: rect.left, y: rect.bottom } });
          logUiAction('Таблицы', 'ok', 'Play → список серий', `${r.title} (${eps.length})`);
        } else {
          onRowAction(aid, r);
        }
      } else {
        onRowAction(aid, r);
      }
    },
    [handleToggleSeries, onOpenPlaylistPicker, onRowAction, seriesPlayMode]
  );

  const renderEpisodeDrawerContent = (epRow: MediaRow, allEps: EpisodeItem[]) => {
    const resumeText = (epRow.resume || '').trim();
    const seasons = Array.from(new Set(allEps.map((e) => e.season))).sort((a, b) => a - b);
    const multiSeason = seasons.length > 1;
    const activeSeason = selectedSeasonMap[epRow.id] ?? 'all';
    const shownEps =
      activeSeason === 'all' ? allEps : allEps.filter((e) => e.season === activeSeason);
    const savedRawIdx = parseSavedEpisodeRawIdx(
      resumeText,
      allEps,
      getSavedEpisodeIdx ? getSavedEpisodeIdx(epRow) : null
    );
    const savedEp = savedRawIdx !== null ? allEps.find((e) => e.rawIdx === savedRawIdx) : null;
    const resumeEp = savedEp || allEps[0] || null;
    const savedPosInAll = savedEp ? allEps.findIndex((e) => e.rawIdx === savedEp.rawIdx) : -1;
    const isLoadingFiles = loadingFilesId === epRow.id;
    return (
      <div className="vt-ep-drawer">
        <div className="vt-ep-drawer-head">
          <strong>Серии: {epRow.title}</strong>
          {resumeText && resumeText !== '—' && (
            <span className="vt-exp-tag accent">Вы остановились: {resumeText}</span>
          )}
          {resumeEp && (
            <button
              type="button"
              className="argus-btn xs primary"
              onClick={() =>
                onPlayFile ? onPlayFile(epRow, resumeEp.rawIdx) : onRowAction('act_play', epRow)
              }
              title={resumeEp.fileName}
            >
              <ArgusIcon name="play" size={11} />
              <span>
                {savedEp ? `Продолжить ${savedEp.shortLabel}` : `Смотреть ${resumeEp.shortLabel}`}
              </span>
            </button>
          )}
          {resumeEp && onCastFile && (
            <button
              type="button"
              className="argus-btn xs"
              onClick={() => onCastFile(epRow, resumeEp.rawIdx, resumeEp.shortLabel)}
              title={`Отправить ${resumeEp.label} на Smart TV`}
            >
              <ArgusIcon name="cast" size={11} />
              <span>На ТВ</span>
            </button>
          )}
          {allEps.length === 0 && onLoadFiles && !isLoadingFiles && (
            <button
              type="button"
              className="argus-btn xs primary"
              onClick={() => void onLoadFiles(epRow)}
            >
              <ArgusIcon name="refresh" size={11} />
              <span>Загрузить серии из MatriX</span>
            </button>
          )}
          <button
            type="button"
            className="btn-icon"
            style={{ width: 20, height: 20, marginLeft: 'auto' }}
            onClick={() => setExpandedSeriesId(null)}
            title="Свернуть список серий"
          >
            <ArgusIcon name="x" size={12} />
          </button>
        </div>
        {allEps.length === 0 ? (
          <div className="vt-ep-empty">
            {isLoadingFiles
              ? 'Загружаю список файлов из MatriX…'
              : 'Список серий пока не получен. Нажмите «Загрузить серии из MatriX».'}
          </div>
        ) : (
          <>
            {multiSeason && (
              <div className="vt-ep-seasons">
                <button
                  type="button"
                  className={`argus-btn xs${activeSeason === 'all' ? ' accent' : ''}`}
                  onClick={() =>
                    setSelectedSeasonMap((prev) => ({ ...prev, [epRow.id]: 'all' }))
                  }
                >
                  Все ({allEps.length})
                </button>
                {seasons.map((s) => {
                  const cnt = allEps.filter((e) => e.season === s).length;
                  return (
                    <button
                      key={s}
                      type="button"
                      className={`argus-btn xs${activeSeason === s ? ' accent' : ''}`}
                      onClick={() =>
                        setSelectedSeasonMap((prev) => ({ ...prev, [epRow.id]: s }))
                      }
                    >
                      Сезон {s} ({cnt})
                    </button>
                  );
                })}
              </div>
            )}
            <div className="vt-ep-grid">
              {shownEps.map((ep) => {
                const isLast = savedRawIdx === ep.rawIdx;
                const epPos = allEps.findIndex((e) => e.rawIdx === ep.rawIdx);
                const isWatched = savedPosInAll >= 0 && epPos >= 0 && epPos < savedPosInAll;
                return (
                  <div
                    key={`${ep.rawIdx}-${ep.fileName}`}
                    className={[
                      'vt-ep-chip',
                      isLast ? 'is-last' : '',
                      isWatched ? 'is-watched' : '',
                    ]
                      .filter(Boolean)
                      .join(' ')}
                    title={`${ep.label} · ${ep.fileName}`}
                  >
                    <button
                      type="button"
                      className="vt-ep-chip-play"
                      onClick={() =>
                        onPlayFile ? onPlayFile(epRow, ep.rawIdx) : onRowAction('act_play', epRow)
                      }
                    >
                      {isWatched && <span className="vt-ep-chip-check">✓</span>}
                      <span className="vt-ep-chip-label">{ep.label}</span>
                      <span style={{ color: 'var(--accent)', flexShrink: 0, marginLeft: 'auto' }}>
                        ▶
                      </span>
                    </button>
                    {onCastFile && (
                      <button
                        type="button"
                        className="vt-ep-chip-cast"
                        title={`Отправить «${ep.label}» на ТВ (DLNA)`}
                        aria-label={`На ТВ: ${ep.label}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          onCastFile(epRow, ep.rawIdx, ep.shortLabel);
                        }}
                      >
                        <ArgusIcon name="cast" size={11} />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          </>
        )}
      </div>
    );
  };

  const startRowDrag = useCallback((e: React.PointerEvent, row: MediaRow) => {
    if (!onReorderRowsRef.current) return;
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.stopPropagation();
    const threshold = e.pointerType === 'mouse' ? 5 : 7;
    rowDragRef.current = {
      rowId: row.id,
      infohash: row.infohash.trim().toLowerCase(),
      label: row.title,
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      active: false,
      overRowId: null,
      insertAfter: false,
      threshold,
    };

    const onMove = (ev: PointerEvent) => {
      const st = rowDragRef.current;
      if (!st || ev.pointerId !== st.pointerId) return;
      if (!st.active) {
        if (Math.hypot(ev.clientX - st.startX, ev.clientY - st.startY) < st.threshold) return;
        st.active = true;
      }
      ev.preventDefault();

      const sc = scrollRef.current;
      if (sc) {
        const sr = sc.getBoundingClientRect();
        if (ev.clientY < sr.top + 56) sc.scrollTop -= 14;
        else if (ev.clientY > sr.bottom - 38) sc.scrollTop += 14;
      }

      let foundId: string | null = null;
      let foundAfter = false;
      for (const [rid, el] of rowRefs.current.entries()) {
        const r = el.getBoundingClientRect();
        if (ev.clientY >= r.top && ev.clientY <= r.bottom) {
          foundId = rid;
          foundAfter = ev.clientY > r.top + r.height / 2;
          break;
        }
      }
      st.overRowId = foundId;
      st.insertAfter = foundAfter;
      setRowDragVisual({
        rowId: st.rowId,
        label: st.label,
        x: ev.clientX,
        y: ev.clientY,
        overRowId: foundId,
        insertAfter: foundAfter,
      });
    };

    const finish = (ev: PointerEvent) => {
      const st = rowDragRef.current;
      if (!st || ev.pointerId !== st.pointerId) return;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', finish);
      window.removeEventListener('pointercancel', finish);
      rowDragRef.current = null;
      setRowDragVisual(null);
      if (st.active && st.overRowId && st.overRowId !== st.rowId) {
        const cur = orderedRowsRef.current;
        const fromIdx = cur.findIndex((r) => r.id === st.rowId);
        const toIdxRaw = cur.findIndex((r) => r.id === st.overRowId);
        if (fromIdx >= 0 && toIdxRaw >= 0) {
          const next = [...cur];
          const [moved] = next.splice(fromIdx, 1);
          const adjustedTo = next.findIndex((r) => r.id === st.overRowId);
          if (adjustedTo >= 0) {
            next.splice(st.insertAfter ? adjustedTo + 1 : adjustedTo, 0, moved);
            const orderedHashes = next
              .map((r) => r.infohash.trim().toLowerCase())
              .filter(Boolean);
            onReorderRowsRef.current?.(orderedHashes);
          }
        }
      }
    };

    window.addEventListener('pointermove', onMove, { passive: false });
    window.addEventListener('pointerup', finish);
    window.addEventListener('pointercancel', finish);
  }, []);

  const handleSortClick = useCallback(
    (colId: string, multi: boolean, forceDesc?: boolean) => {
      const spec = findColumnSpec(colId);
      if (!spec?.sortable) return;
      const cfg = configRef.current;
      const wasManual = manualSortActiveRef.current;
      const defaultDesc = !isTextSortColumn(spec.dataType);
      const prev = wasManual ? [] : [...cfg.sortStack];
      const existingIdx = prev.findIndex((s) => s.colId === colId);
      let nextStack = prev;
      if (forceDesc !== undefined) {
        nextStack = [{ colId, desc: forceDesc }];
      } else if (multi) {
        if (existingIdx >= 0) {
          nextStack[existingIdx] = { colId, desc: !prev[existingIdx].desc };
        } else {
          nextStack = [...prev.slice(0, 2), { colId, desc: defaultDesc }];
        }
      } else if (existingIdx === 0) {
        nextStack = [{ colId, desc: !prev[0].desc }];
      } else {
        nextStack = [{ colId, desc: defaultDesc }];
      }
      if (scrollRef.current && nextStack[0]?.colId !== prev[0]?.colId) {
        scrollRef.current.scrollTop = 0;
      }
      if (wasManual) onExitManualSortRef.current?.();
      onUpdateConfigRef.current({ ...cfg, sortStack: nextStack });
    },
    []
  );

  const handleReorder = useCallback((fromId: string, toId: string, insertAfter: boolean) => {
    if (fromId === toId) return;
    const cfg = configRef.current;
    const cols = [...cfg.columns];
    const fromIdx = cols.findIndex((c) => c.id === fromId);
    if (fromIdx < 0) return;
    const [moved] = cols.splice(fromIdx, 1);
    const toIdx = cols.findIndex((c) => c.id === toId);
    if (toIdx < 0) return;
    const insertIdx = insertAfter ? toIdx + 1 : toIdx;
    cols.splice(insertIdx, 0, moved);
    onUpdateConfigRef.current({ ...cfg, columns: cols }, 'Перестановка столбца');
  }, []);

  const startColDrag = useCallback(
    (e: React.PointerEvent, colId: string, label: string) => {
      if (colId === 'title' || colId === 'select_cb') return;
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      const threshold = e.pointerType === 'mouse' ? 9 : 10;
      dragStateRef.current = {
        colId,
        label: label || 'Столбец',
        pointerId: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        active: false,
        overId: null,
        insertAfter: false,
        threshold,
      };

      const onMove = (ev: PointerEvent) => {
        const st = dragStateRef.current;
        if (!st || ev.pointerId !== st.pointerId) return;
        const dx = ev.clientX - st.startX;
        const dy = ev.clientY - st.startY;
        if (!st.active) {
          if (Math.hypot(dx, dy) < st.threshold) return;
          st.active = true;
          justDraggedRef.current = true;
        }
        ev.preventDefault();

        // Auto-scroll horizontally near viewport edges (clearing sticky gear column on right)
        const sc = scrollRef.current;
        if (sc) {
          const sr = sc.getBoundingClientRect();
          if (ev.clientX < sr.left + 44) sc.scrollLeft -= 16;
          else if (ev.clientX > sr.right - 68) sc.scrollLeft += 16;
        }

        // Hit-test target header by clientX within the same pinned/unpinned group
        const srcPinned = visibleColsRef.current.find((c) => c.id === st.colId)?.pin === 'left';
        let foundId: string | null = null;
        let foundAfter = false;
        let firstEligible: { id: string; left: number } | null = null;
        let lastEligible: { id: string; right: number } | null = null;
        for (const [hid, el] of headerRefs.current.entries()) {
          if (hid === 'title' || hid === 'select_cb') continue;
          const targetPinned = visibleColsRef.current.find((c) => c.id === hid)?.pin === 'left';
          if (Boolean(targetPinned) !== Boolean(srcPinned)) continue;
          const r = el.getBoundingClientRect();
          if (!firstEligible || r.left < firstEligible.left) firstEligible = { id: hid, left: r.left };
          if (!lastEligible || r.right > lastEligible.right) lastEligible = { id: hid, right: r.right };
          if (ev.clientX >= r.left && ev.clientX <= r.right) {
            foundId = hid;
            foundAfter = ev.clientX > r.left + r.width / 2;
            break;
          }
        }
        if (!foundId && firstEligible && lastEligible) {
          if (ev.clientX < firstEligible.left) {
            foundId = firstEligible.id;
            foundAfter = false;
          } else if (ev.clientX > lastEligible.right) {
            foundId = lastEligible.id;
            foundAfter = true;
          }
        }
        st.overId = foundId;
        st.insertAfter = foundAfter;
        setDragVisual({
          colId: st.colId,
          label: st.label,
          x: ev.clientX,
          y: ev.clientY,
          overId: foundId,
          insertAfter: foundAfter,
        });
      };

      const finish = (ev: PointerEvent) => {
        const st = dragStateRef.current;
        if (!st || ev.pointerId !== st.pointerId) return;
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', finish);
        window.removeEventListener('pointercancel', finish);
        dragStateRef.current = null;
        setDragVisual(null);
        if (st.active) {
          if (st.overId && st.overId !== st.colId) {
            handleReorder(st.colId, st.overId, st.insertAfter);
          }
          window.setTimeout(() => {
            justDraggedRef.current = false;
          }, 80);
        }
      };

      window.addEventListener('pointermove', onMove, { passive: false });
      window.addEventListener('pointerup', finish);
      window.addEventListener('pointercancel', finish);
    },
    [handleReorder]
  );

  const startResize = useCallback((e: React.PointerEvent, colState: ColumnRuntimeState) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const spec = findColumnSpec(colState.id);
    if (!spec) return;
    const handleEl = e.currentTarget as HTMLElement;
    try {
      handleEl.setPointerCapture(e.pointerId);
    } catch {
      // ignore if capture unsupported
    }
    const thEl = headerRefs.current.get(colState.id);
    const baseW = colState.widthPx;
    const shellRect = shellRef.current?.getBoundingClientRect();
    resizeStateRef.current = {
      colId: colState.id,
      pointerId: e.pointerId,
      startX: e.clientX,
      startW: baseW,
      startTotalW: totalTableMinWidth,
      minW: spec.minWidth,
      finalW: baseW,
      isPinnedLeft: colState.pin === 'left',
    };
    setResizingColId(colState.id);
    if (shellRect && thEl) {
      setResizeGuideX(Math.max(4, Math.min(shellRect.width - 4, thEl.getBoundingClientRect().right - shellRect.left)));
    }

    const updatePinnedSiblingOffsets = (resizedId: string, nextW: number) => {
      const cols = visibleColsRef.current;
      let acc = 0;
      let passedResized = false;
      for (const c of cols) {
        if (c.pin !== 'left') continue;
        if (passedResized) {
          const siblingTh = headerRefs.current.get(c.id);
          if (siblingTh) siblingTh.style.left = `${acc}px`;
          const cells = tableRef.current?.querySelectorAll<HTMLTableCellElement>(`td[data-col-id="${c.id}"]`);
          cells?.forEach((td) => {
            td.style.left = `${acc}px`;
          });
        }
        if (c.id === resizedId) passedResized = true;
        acc += c.id === resizedId ? nextW : c.widthPx;
      }
    };

    const onMove = (ev: PointerEvent) => {
      const st = resizeStateRef.current;
      if (!st || ev.pointerId !== st.pointerId) return;
      ev.preventDefault();
      const delta = ev.clientX - st.startX;
      const nextW = Math.max(st.minW, Math.min(640, Math.round(st.startW + delta)));
      st.finalW = nextW;
      const colEl = colRefs.current.get(st.colId);
      if (colEl) {
        colEl.style.width = `${nextW}px`;
      }
      if (tableRef.current) {
        tableRef.current.style.minWidth = `${st.startTotalW + (nextW - st.startW)}px`;
      }
      if (st.isPinnedLeft) {
        updatePinnedSiblingOffsets(st.colId, nextW);
      }
      const sr = shellRef.current?.getBoundingClientRect();
      const curTh = headerRefs.current.get(st.colId);
      if (sr && curTh) {
        setResizeGuideX(Math.max(4, Math.min(sr.width - 4, curTh.getBoundingClientRect().right - sr.left)));
      }
    };

    const onUp = (ev: PointerEvent) => {
      const st = resizeStateRef.current;
      if (!st || ev.pointerId !== st.pointerId) return;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      resizeStateRef.current = null;
      setResizeGuideX(null);
      setResizingColId(null);
      const colEl = colRefs.current.get(st.colId);
      if (colEl) colEl.style.width = `${st.finalW}px`;
      if (st.finalW !== st.startW) {
        const cfg = configRef.current;
        const sc = Math.max(0.6, Math.min(1.8, (cfg.widthScalePct ?? 100) / 100));
        const unscaledW =
          st.colId === 'select_cb'
            ? st.finalW
            : Math.max(st.minW, Math.min(640, Math.round(st.finalW / sc)));
        onUpdateConfigRef.current({
          ...cfg,
          columns: cfg.columns.map((c) => (c.id === st.colId ? { ...c, widthPx: unscaledW } : c)),
        });
      } else if (st.isPinnedLeft) {
        updatePinnedSiblingOffsets(st.colId, st.startW);
      }
    };

    window.addEventListener('pointermove', onMove, { passive: false });
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  }, [totalTableMinWidth]);

  const handleAutoFitCol = useCallback(
    (colId: string) => {
      const spec = findColumnSpec(colId);
      if (!spec) return;
      if (colId === 'poster') {
        const nextW = Math.max(spec.minWidth, (isExpandedView ? expandedPosterW : clampedPosterPx) + 14);
        onUpdateConfig({
          ...config,
          columns: config.columns.map((c) => (c.id === colId ? { ...c, widthPx: nextW } : c)),
        });
        return;
      }
      let maxLen = spec.label.length;
      for (let i = 0; i < Math.min(rows.length, 40); i++) {
        const val = String(getCellRawValue(rows[i], i, colId, config.dateFormat, lanBaseUrl));
        if (val.length > maxLen) maxLen = val.length;
      }
      const extraPx =
        colId === 'title' && manualSortActive && onReorderRows
          ? 18
          : 0;
      const nextW = Math.max(spec.minWidth, Math.min(520, Math.round(maxLen * 7.6 + 26 + extraPx)));
      onUpdateConfig({
        ...config,
        columns: config.columns.map((c) => (c.id === colId ? { ...c, widthPx: nextW } : c)),
      });
    },
    [clampedPosterPx, config, expandedPosterW, isExpandedView, lanBaseUrl, manualSortActive, onReorderRows, onUpdateConfig, rows]
  );

  const handlePinCol = useCallback(
    (colId: string, pin: ColumnPin) => {
      onUpdateConfig({
        ...config,
        columns: config.columns.map((c) => (c.id === colId ? { ...c, pin } : c)),
      });
    },
    [config, onUpdateConfig]
  );

  const handleHideCol = useCallback(
    (colId: string) => {
      onUpdateConfig(
        {
          ...config,
          columns: config.columns.map((c) => (c.id === colId ? { ...c, visible: false } : c)),
        },
        'Скрытие столбца'
      );
    },
    [config, onUpdateConfig]
  );

  const handleResetWidth = useCallback(
    (colId: string) => {
      const spec = findColumnSpec(colId);
      if (!spec) return;
      onUpdateConfig({
        ...config,
        columns: config.columns.map((c) => (c.id === colId ? { ...c, widthPx: spec.defaultWidth } : c)),
      });
    },
    [config, onUpdateConfig]
  );

  const runPrimaryRowAction = useCallback(
    (row: MediaRow, trigger: 'dblclick' | 'enter') => {
      const action = config.doubleClickAction ?? 'play_pause';
      if (action === 'none') {
        onSelect(row);
        logUiAction('Таблицы', 'ok', trigger === 'dblclick' ? 'Двойной клик: нет действия' : 'Enter: нет действия', row.title);
        return;
      }
      if (action === 'open_inspector') {
        onSelect(row);
        if (onInspectRow) onInspectRow(row);
        logUiAction('Таблицы', 'ok', 'Двойной клик → инспектор', row.title);
        return;
      }
      if (action === 'cast_tv') {
        logUiAction('Таблицы', 'ok', 'Двойной клик → DLNA ТВ', row.title);
        onRowAction('act_tv', row);
        return;
      }
      if (action === 'toggle_series') {
        const eps = getEpisodeItems(row);
        if (eps.length > 0 || isLikelySeriesRow(row)) {
          handleToggleSeries(row);
          logUiAction('Таблицы', 'ok', 'Двойной клик → серии', `${row.title} (${eps.length})`);
          return;
        }
      }
      if (isLikelySeriesRow(row) && seriesPlayMode === 'drawer') {
        handleToggleSeries(row);
        logUiAction('Таблицы', 'ok', 'Enter/клик → раскрыты серии', row.title);
        return;
      }
      if (isLikelySeriesRow(row) && seriesPlayMode === 'picker') {
        const eps = getEpisodeItems(row);
        if (eps.length > 1 || eps.length === 0) {
          const el = rowRefs.current.get(row.id);
          const rect = el?.getBoundingClientRect();
          setPickerState({
            rowId: row.id,
            anchor: rect ? { x: rect.left + 80, y: rect.bottom } : { x: 160, y: 160 },
          });
          logUiAction('Таблицы', 'ok', 'Enter/клик → список серий', `${row.title} (${eps.length})`);
          return;
        }
      }
      onRowAction('act_play', row);
    },
    [config.doubleClickAction, handleToggleSeries, onInspectRow, onRowAction, onSelect, seriesPlayMode]
  );

  const handleKeyDown = (e: React.KeyboardEvent) => {
    const rowEntryIndexes: number[] = [];
    for (let i = 0; i < entries.length; i++) {
      if (entries[i].kind === 'row') rowEntryIndexes.push(i);
    }
    if (!rowEntryIndexes.length) return;
    const curPos = rowEntryIndexes.findIndex((ei) => {
      const en = entries[ei];
      return en.kind === 'row' && en.row.id === selectedId;
    });
    const scrollToEntry = (ei: number) => {
      const sc = scrollRef.current;
      if (!sc) return;
      const top = entryOffsets[ei];
      const bottom = entryOffsets[ei + 1];
      if (top < sc.scrollTop) {
        sc.scrollTop = top;
      } else if (bottom > sc.scrollTop + bodyViewportH) {
        sc.scrollTop = Math.max(0, bottom - bodyViewportH);
      }
    };
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      const nextPos = Math.min(rowEntryIndexes.length - 1, curPos + 1);
      const ei = rowEntryIndexes[nextPos];
      const next = entries[ei];
      if (next && next.kind === 'row') {
        onSelect(next.row);
        scrollToEntry(ei);
      }
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      const prevPos = Math.max(0, curPos <= 0 ? 0 : curPos - 1);
      const ei = rowEntryIndexes[prevPos];
      const prev = entries[ei];
      if (prev && prev.kind === 'row') {
        onSelect(prev.row);
        scrollToEntry(ei);
      }
    } else if (e.key === 'Enter' && curPos >= 0) {
      const cur = entries[rowEntryIndexes[curPos]];
      if (cur && cur.kind === 'row') {
        e.preventDefault();
        runPrimaryRowAction(cur.row, 'enter');
      }
    } else if (e.key === ' ' && curPos >= 0) {
      const cur = entries[rowEntryIndexes[curPos]];
      if (cur && cur.kind === 'row') {
        e.preventDefault();
        onToggleCheck(cur.row.id);
      }
    }
  };

  if (!layout.zones.table.visible) return null;
  const gridMode = layout.zones.table.grid === 'inherit' ? design.grid.mode : layout.zones.table.grid;
  const allChecked = useMemo(
    () => rows.length > 0 && rows.every((r) => checkedIds.has(r.id)),
    [rows, checkedIds]
  );

  return (
    <UiSurface
      className={`z5-v2-shell rows-${design.decorators.row_style} sel-${design.decorators.selection_style} grid-${gridMode}`}
      gridMode={gridMode}
      editable={editMode}
    >
      <div ref={shellRef} style={{ flex: 1, minHeight: 0, minWidth: 0, display: 'flex', flexDirection: 'column', position: 'relative' }}>
        {resizeGuideX !== null && (
          <div className="z5-resize-guide" style={{ left: resizeGuideX }} />
        )}
        {dragVisual && (
          <div className="vt-drag-ghost" style={{ left: dragVisual.x, top: dragVisual.y }}>
            {dragVisual.label}
          </div>
        )}
        {rowDragVisual && (
          <div className="vt-drag-ghost" style={{ left: rowDragVisual.x, top: rowDragVisual.y }}>
            ↕ {rowDragVisual.label}
          </div>
        )}

        <div
          ref={scrollRef}
          className="z5-v2-scroll"
          tabIndex={0}
          onKeyDown={handleKeyDown}
          onScroll={(e) => {
            const top = e.currentTarget.scrollTop;
            setScrollTop(top);
            onScrollChange?.(top);
          }}
          style={
            {
              '--row-h': `${effectiveRowHeight}px`,
              '--poster-size': `${clampedPosterPx}px`,
            } as React.CSSProperties
          }
        >
          <table ref={tableRef} className="vt-table" style={{ width: '100%', minWidth: totalTableMinWidth }}>
            <colgroup>
              {visibleCols.map((c) => (
                <col
                  key={c.id}
                  ref={(el) => {
                    if (el) colRefs.current.set(c.id, el);
                    else colRefs.current.delete(c.id);
                  }}
                  style={{ width: c.widthPx }}
                />
              ))}
              <col className="vt-spacer-col" />
              <col style={{ width: 34 }} />
            </colgroup>
            <thead>
              <tr>
                {visibleCols.map((colState, colIdx) => {
                  const spec = findColumnSpec(colState.id);
                  if (!spec) return null;
                  const isLastCol = colIdx === visibleCols.length - 1;
                  const sortIdx = manualSortActive
                    ? -1
                    : config.sortStack.findIndex((s) => s.colId === spec.id);
                  const sortEntry = sortIdx >= 0 ? config.sortStack[sortIdx] : null;
                  const stickyLeft = stickyOffsets.offsets.get(spec.id);
                  const isStickyEdge = stickyOffsets.lastStickyId === spec.id;
                  const canDrag = spec.id !== 'title' && spec.id !== 'select_cb';
                  const isDraggingThis = dragVisual?.colId === spec.id;
                  const isOverThis = dragVisual && dragVisual.overId === spec.id && dragVisual.colId !== spec.id;
                  const alignCls = spec.id === 'select_cb' || spec.dataType === 'action_btn' || spec.dataType === 'bool_icon'
                    ? 'c'
                    : spec.rightAlign
                      ? 'r'
                      : '';
                  return (
                    <th
                      key={spec.id}
                      ref={(el) => {
                        if (el) headerRefs.current.set(spec.id, el);
                        else headerRefs.current.delete(spec.id);
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        setCtxMenu({ kind: 'header', x: e.clientX, y: e.clientY, spec, currentPin: colState.pin });
                      }}
                      style={stickyLeft !== undefined ? { left: stickyLeft } : undefined}
                      className={[
                        sortEntry ? 'sort-active' : '',
                        isDraggingThis ? 'dragging-col' : '',
                        isOverThis ? (dragVisual.insertAfter ? 'drag-over-right' : 'drag-over-left') : '',
                        stickyLeft !== undefined ? 'sticky-left' : '',
                        isStickyEdge ? 'sticky-edge' : '',
                        isLastCol ? 'last-col' : '',
                      ].filter(Boolean).join(' ')}
                      title={
                        spec.dataType === 'action_btn'
                          ? `${spec.label} (перетащите для смены порядка)`
                          : `${spec.label} (перетащите для смены порядка · Shift+клик — мультисортировка)`
                      }
                    >
                      <div
                        className={`vt-th-inner ${alignCls}${canDrag ? ' draggable-col' : ''}`}
                        onPointerDown={canDrag ? (e) => startColDrag(e, spec.id, spec.label) : undefined}
                        onClick={(e) => {
                          if (justDraggedRef.current) return;
                          if (spec.sortable) handleSortClick(spec.id, e.shiftKey);
                        }}
                      >
                        {spec.id === 'select_cb' ? (
                          <input
                            type="checkbox"
                            checked={allChecked}
                            onChange={onToggleCheckAll}
                            style={{ accentColor: 'var(--accent)', cursor: 'pointer' }}
                            aria-label="Выбрать все"
                          />
                        ) : spec.dataType === 'action_btn' ? (
                          <ArgusIcon name={spec.actionGlyph || 'more'} size={12} />
                        ) : (
                          <>
                            <span style={{ minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis' }}>{spec.label}</span>
                            {sortEntry && (
                              <span className="vt-sort-badge">
                                <ArgusIcon name={sortEntry.desc ? 'arrow-down' : 'arrow-up'} size={10} />
                                {config.sortStack.length > 1 ? sortIdx + 1 : ''}
                              </span>
                            )}
                          </>
                        )}
                      </div>
                      {spec.id !== 'select_cb' && (
                        <div
                          className={`vt-resize-handle${resizingColId === spec.id ? ' active' : ''}`}
                          onPointerDown={(e) => startResize(e, colState)}
                          onDoubleClick={(e) => {
                            e.stopPropagation();
                            handleAutoFitCol(spec.id);
                          }}
                          title="Тяните для ширины · двойной клик — автоширина"
                        />
                      )}
                    </th>
                  );
                })}
                <th className="vt-spacer-th" aria-hidden />
                <th className="vt-gear-th" title={`Настройка таблицы (${MASTER_COLUMN_CATALOG.length} столбцов)`}>
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ width: 32, height: 29, margin: '0 auto' }}
                    onClick={() => onOpenTableConfig('columns')}
                    title={`Настройка таблицы (${MASTER_COLUMN_CATALOG.length} столбцов)`}
                    aria-label="Настройка таблицы"
                  >
                    <ArgusIcon name="gear" size={13} />
                  </button>
                </th>
              </tr>
            </thead>
            {isExpandedView && !skeletonMode && windowEntries.length > 0 ? (
              <>
                {topPad > 0 && (
                  <tbody>
                    <tr style={{ height: topPad }}>
                      <td colSpan={visibleCols.length + 2} style={{ padding: 0, border: 'none' }} />
                    </tr>
                  </tbody>
                )}
                {windowEntries.map((entry) => {
                  if (entry.kind === 'group') {
                    const isCollapsed = collapsedGroups.has(entry.label);
                    return (
                      <tbody key={entry.key}>
                        <tr
                          className="vt-group-row"
                          onClick={() =>
                            setCollapsedGroups((prev) => {
                              const next = new Set(prev);
                              if (next.has(entry.label)) next.delete(entry.label);
                              else next.add(entry.label);
                              return next;
                            })
                          }
                        >
                          <td colSpan={visibleCols.length + 2}>
                            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                              <ArgusIcon name={isCollapsed ? 'chevron-right' : 'chevron-down'} size={13} />
                              <span>{entry.label}</span>
                              <span style={{ color: 'var(--text-dim)', fontWeight: 400 }}>({entry.count})</span>
                            </span>
                          </td>
                        </tr>
                      </tbody>
                    );
                  }
                  if (entry.kind === 'episodes') {
                    return (
                      <tbody key={entry.key}>
                        <tr className="vt-ep-drawer-tr">
                          <td colSpan={visibleCols.length + 2} style={{ padding: 0 }}>
                            {renderEpisodeDrawerContent(entry.row, entry.episodes)}
                          </td>
                        </tr>
                      </tbody>
                    );
                  }
                  const { row, idx } = entry;
                  const isSel = row.id === selectedId;
                  const isChk = checkedIds.has(row.id);
                  const showProg = config.showProgressBar && design.decorators.progress_underline && row.progress > 0 && row.progress < 100;
                  const isActiveRow =
                    design.decorators.active_row_pulse &&
                    (row.status === 'Загрузка' ||
                      row.status === 'Раздача' ||
                      row.status === 'Раздаётся' ||
                      row.speed_dl_mb > 0.1);
                  const isDraggingRow = rowDragVisual?.rowId === row.id;
                  const isOverRow = rowDragVisual && rowDragVisual.overRowId === row.id && rowDragVisual.rowId !== row.id;
                  const inPlaylist = Boolean(
                    playlistMemberHashes && row.infohash && playlistMemberHashes.has(row.infohash.trim().toLowerCase())
                  );
                  const epItems = getEpisodeItems(row);
                  const rowIsSeries = isLikelySeriesRow(row);
                  const rowPlayState = getRowPlayState ? getRowPlayState(row) : 'idle';
                  return (
                    <tbody
                      key={entry.key}
                      ref={(el) => {
                        if (el) rowRefs.current.set(row.id, el);
                        else rowRefs.current.delete(row.id);
                      }}
                      className={[
                        'vt-exp-tbody',
                        idx % 2 === 1 ? 'is-even' : '',
                        isSel ? 'selected' : '',
                        isChk ? 'checked' : '',
                        isDraggingRow ? 'dragging-row' : '',
                        isOverRow ? (rowDragVisual.insertAfter ? 'drag-over-bottom' : 'drag-over-top') : '',
                      ].filter(Boolean).join(' ')}
                      style={
                        {
                          '--exp-scale': String(expandedHeaderScalePct / 100),
                          '--exp-top-h': `${expandedTopRowH}px`,
                          '--exp-desc-h': `${expandedDescRowH}px`,
                          ...(isActiveRow ? { boxShadow: 'inset 2px 0 0 var(--accent)' } : undefined),
                        } as React.CSSProperties
                      }
                      onClick={() => onSelect(row)}
                      onDoubleClick={() => runPrimaryRowAction(row, 'dblclick')}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        onSelect(row);
                        setCtxMenu({ kind: 'row', x: e.clientX, y: e.clientY, row });
                      }}
                    >
                      <tr className="vt-exp-top-tr">
                        {leadingSpanCols.map((colState) => {
                          const spec = findColumnSpec(colState.id);
                          if (!spec) return null;
                          const stickyLeft = stickyOffsets.offsets.get(spec.id);
                          const isStickyEdge = stickyOffsets.lastStickyId === spec.id;
                          const isPosterCol = spec.id === 'poster';
                          return (
                            <td
                              key={spec.id}
                              rowSpan={expandedSpanCount}
                              data-col-id={spec.id}
                              className={[
                                'vt-exp-lead-td',
                                isPosterCol ? 'vt-exp-poster-td' : '',
                                spec.dataType === 'action_btn' ? 'act-td' : '',
                                stickyLeft !== undefined ? 'sticky-left' : '',
                                isStickyEdge ? 'sticky-edge' : '',
                              ].filter(Boolean).join(' ')}
                              style={{
                                ...(stickyLeft !== undefined ? { left: stickyLeft } : undefined),
                                textAlign: isPosterCol || spec.id === 'select_cb' || spec.dataType === 'action_btn' || spec.dataType === 'bool_icon'
                                  ? 'center'
                                  : spec.rightAlign
                                    ? 'right'
                                    : 'left',
                              }}
                            >
                              {isPosterCol ? (
                                <ExpandedPosterCell
                                  row={row}
                                  posterPx={expandedPosterPx}
                                  posterW={expandedPosterW}
                                  lanBaseUrl={lanBaseUrl}
                                  rowPlayState={rowPlayState}
                                  onRowAction={handleCellRowAction}
                                  showSeriesBadge={!expandedShowDesc && (epItems.length > 1 || rowIsSeries)}
                                  seriesCount={epItems.length}
                                  seriesExpanded={expandedSeriesId === row.id}
                                  seriesLoading={loadingFilesId === row.id}
                                  onToggleSeries={handleToggleSeries}
                                />
                              ) : (
                                <TableCellRenderer
                                  row={row}
                                  rowIdx={idx}
                                  spec={spec}
                                  dateFormat={config.dateFormat}
                                  checkboxMode={config.checkboxMode}
                                  checked={isChk}
                                  hasAnyChecked={checkedIds.size > 0}
                                  showSparklines={config.showSparklines || design.decorators.cell_sparklines}
                                  inPlaylist={inPlaylist}
                                  showRowDragGrip={manualSortActive && Boolean(onReorderRows) && !config.groupBy}
                                  lanBaseUrl={lanBaseUrl}
                                  onStartRowDrag={startRowDrag}
                                  onToggleCheck={onToggleCheck}
                                  onRowAction={handleCellRowAction}
                                  rowPlayState={rowPlayState}
                                />
                              )}
                            </td>
                          );
                        })}
                        {topCols.map((colState) => {
                          const spec = findColumnSpec(colState.id);
                          if (!spec) return null;
                          const stickyLeft = stickyOffsets.offsets.get(spec.id);
                          const isStickyEdge = stickyOffsets.lastStickyId === spec.id;
                          const heat = getHeatmapClass(spec.id, row, config.heatTints && design.decorators.heatmaps);
                          const isAct = spec.dataType === 'action_btn';
                          return (
                            <td
                              key={spec.id}
                              data-col-id={spec.id}
                              className={[
                                isAct ? 'act-td' : '',
                                heat,
                                stickyLeft !== undefined ? 'sticky-left' : '',
                                isStickyEdge ? 'sticky-edge' : '',
                              ].filter(Boolean).join(' ')}
                              style={{
                                ...(stickyLeft !== undefined ? { left: stickyLeft } : undefined),
                                textAlign: spec.rightAlign ? 'right' : isAct || spec.id === 'select_cb' || spec.id === 'poster' || spec.dataType === 'bool_icon' ? 'center' : 'left',
                              }}
                            >
                              <TableCellRenderer
                                row={row}
                                rowIdx={idx}
                                spec={spec}
                                dateFormat={config.dateFormat}
                                checkboxMode={config.checkboxMode}
                                checked={isChk}
                                hasAnyChecked={checkedIds.size > 0}
                                showSparklines={config.showSparklines || design.decorators.cell_sparklines}
                                inPlaylist={inPlaylist}
                                showRowDragGrip={manualSortActive && Boolean(onReorderRows) && !config.groupBy}
                                lanBaseUrl={lanBaseUrl}
                                onStartRowDrag={startRowDrag}
                                onToggleCheck={onToggleCheck}
                                onRowAction={handleCellRowAction}
                                rowPlayState={rowPlayState}
                                showSeriesArrow={seriesPlayMode === 'resume_auto' && rowIsSeries}
                                onOpenSeriesPicker={handleOpenSeriesPicker}
                              />
                              {showProg && !expandedShowDesc && spec.id === 'title' && (
                                <div className="vt-prog-line">
                                  <div className={`vt-prog-fill${row.status === 'Пауза' ? ' amber' : ''}`} style={{ width: `${row.progress}%` }} />
                                </div>
                              )}
                            </td>
                          );
                        })}
                        <td className="vt-spacer-td" />
                        <td className="vt-gear-td" rowSpan={expandedSpanCount} />
                      </tr>
                      {expandedShowDesc && (
                        <tr className="vt-exp-desc-tr">
                          <td colSpan={topCols.length + 1} className="vt-exp-desc-td">
                            <ExpandedDescPanel
                              row={row}
                              descHeightPx={expandedDescRowH}
                              headerScalePct={expandedHeaderScalePct}
                              seriesCount={epItems.length}
                              isLikelySeries={rowIsSeries}
                              seriesExpanded={expandedSeriesId === row.id}
                              seriesLoading={loadingFilesId === row.id}
                              onToggleSeries={handleToggleSeries}
                              stickyLeftPx={leadingStickyW}
                              maxWidthPx={Math.max(220, viewportW - leadingStickyW - 44)}
                            />
                            {showProg && (
                              <div className="vt-prog-line">
                                <div className={`vt-prog-fill${row.status === 'Пауза' ? ' amber' : ''}`} style={{ width: `${row.progress}%` }} />
                              </div>
                            )}
                          </td>
                        </tr>
                      )}
                    </tbody>
                  );
                })}
                {bottomPad > 0 && (
                  <tbody>
                    <tr style={{ height: bottomPad }}>
                      <td colSpan={visibleCols.length + 2} style={{ padding: 0, border: 'none' }} />
                    </tr>
                  </tbody>
                )}
              </>
            ) : (
            <tbody>
              {topPad > 0 && (
                <tr style={{ height: topPad }}>
                  <td colSpan={visibleCols.length + 2} style={{ padding: 0, border: 'none' }} />
                </tr>
              )}
              {skeletonMode ? (
                Array.from({ length: 8 }).map((_, i) => (
                  <tr key={`sk-${i}`}>
                    {visibleCols.map((c) => (
                      <td key={c.id}>
                        <div className="skel-bar" style={{ width: c.id === 'title' ? '72%' : '54%' }} />
                      </td>
                    ))}
                    <td className="vt-spacer-td" />
                    <td className="vt-gear-td" />
                  </tr>
                ))
              ) : windowEntries.length === 0 ? (
                <tr style={{ background: 'transparent' }}>
                  <td
                    colSpan={visibleCols.length + 2}
                    style={{ padding: 0, border: 'none', background: 'transparent' }}
                  >
                    <div
                      style={{
                        position: 'sticky',
                        left: 0,
                        width: viewportW > 0 ? viewportW : '100%',
                        minHeight: Math.max(220, bodyViewportH - 40),
                        boxSizing: 'border-box',
                        display: 'flex',
                        flexDirection: 'column',
                        alignItems: 'center',
                        justifyContent: 'center',
                        gap: 10,
                        padding: '36px 16px',
                        color: 'var(--text-dim)',
                        textAlign: 'center',
                      }}
                    >
                      <span>{emptyText || 'Ничего не найдено. Измените запрос или сбросьте фильтры.'}</span>
                      {emptyActionLabel && onEmptyAction && (
                        <button type="button" className="argus-btn xs" onClick={onEmptyAction}>
                          {emptyActionLabel}
                        </button>
                      )}
                    </div>
                  </td>
                </tr>
              ) : (
                windowEntries.map((entry) => {
                  if (entry.kind === 'group') {
                    const isCollapsed = collapsedGroups.has(entry.label);
                    return (
                      <tr
                        key={entry.key}
                        className="vt-group-row"
                        onClick={() =>
                          setCollapsedGroups((prev) => {
                            const next = new Set(prev);
                            if (next.has(entry.label)) next.delete(entry.label);
                            else next.add(entry.label);
                            return next;
                          })
                        }
                      >
                        <td colSpan={visibleCols.length + 2}>
                          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                            <ArgusIcon name={isCollapsed ? 'chevron-right' : 'chevron-down'} size={13} />
                            <span>{entry.label}</span>
                            <span style={{ color: 'var(--text-dim)', fontWeight: 400 }}>({entry.count})</span>
                          </span>
                        </td>
                      </tr>
                    );
                  }
                  if (entry.kind === 'episodes') {
                    return (
                      <tr key={entry.key} className="vt-ep-drawer-tr">
                        <td colSpan={visibleCols.length + 2} style={{ padding: 0 }}>
                          {renderEpisodeDrawerContent(entry.row, entry.episodes)}
                        </td>
                      </tr>
                    );
                  }
                  const { row, idx } = entry;
                  const isSel = row.id === selectedId;
                  const isChk = checkedIds.has(row.id);
                  const showProg = config.showProgressBar && design.decorators.progress_underline && row.progress > 0 && row.progress < 100;
                  const isActiveRow =
                    design.decorators.active_row_pulse &&
                    (row.status === 'Загрузка' ||
                      row.status === 'Раздача' ||
                      row.status === 'Раздаётся' ||
                      row.speed_dl_mb > 0.1);
                  const isDraggingRow = rowDragVisual?.rowId === row.id;
                  const isOverRow = rowDragVisual && rowDragVisual.overRowId === row.id && rowDragVisual.rowId !== row.id;
                  const inPlaylist = Boolean(
                    playlistMemberHashes && row.infohash && playlistMemberHashes.has(row.infohash.trim().toLowerCase())
                  );
                  return (
                    <tr
                      key={entry.key}
                      ref={(el) => {
                        if (el) rowRefs.current.set(row.id, el);
                        else rowRefs.current.delete(row.id);
                      }}
                      className={[
                        isSel ? 'selected' : '',
                        isChk ? 'checked' : '',
                        isDraggingRow ? 'dragging-row' : '',
                        isOverRow ? (rowDragVisual.insertAfter ? 'drag-over-bottom' : 'drag-over-top') : '',
                      ].filter(Boolean).join(' ')}
                      style={
                        isActiveRow
                          ? { boxShadow: 'inset 2px 0 0 var(--accent)' }
                          : undefined
                      }
                      onClick={() => onSelect(row)}
                      onDoubleClick={() => runPrimaryRowAction(row, 'dblclick')}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        onSelect(row);
                        setCtxMenu({ kind: 'row', x: e.clientX, y: e.clientY, row });
                      }}
                    >
                      {visibleCols.map((colState) => {
                        const spec = findColumnSpec(colState.id);
                        if (!spec) return null;
                        const stickyLeft = stickyOffsets.offsets.get(spec.id);
                        const isStickyEdge = stickyOffsets.lastStickyId === spec.id;
                        const heat = getHeatmapClass(spec.id, row, config.heatTints && design.decorators.heatmaps);
                        const isAct = spec.dataType === 'action_btn';
                        return (
                          <td
                            key={spec.id}
                            data-col-id={spec.id}
                            className={[
                              isAct ? 'act-td' : '',
                              heat,
                              stickyLeft !== undefined ? 'sticky-left' : '',
                              isStickyEdge ? 'sticky-edge' : '',
                            ].filter(Boolean).join(' ')}
                            style={{
                              ...(stickyLeft !== undefined ? { left: stickyLeft } : undefined),
                              textAlign: spec.rightAlign ? 'right' : isAct || spec.id === 'select_cb' || spec.id === 'poster' || spec.dataType === 'bool_icon' ? 'center' : 'left',
                            }}
                          >
                            <TableCellRenderer
                              row={row}
                              rowIdx={idx}
                              spec={spec}
                              dateFormat={config.dateFormat}
                              checkboxMode={config.checkboxMode}
                              checked={isChk}
                              hasAnyChecked={checkedIds.size > 0}
                              showSparklines={config.showSparklines || design.decorators.cell_sparklines}
                              inPlaylist={inPlaylist}
                              showRowDragGrip={manualSortActive && Boolean(onReorderRows) && !config.groupBy}
                              lanBaseUrl={lanBaseUrl}
                              onStartRowDrag={startRowDrag}
                              onToggleCheck={onToggleCheck}
                              onRowAction={handleCellRowAction}
                              rowPlayState={getRowPlayState ? getRowPlayState(row) : 'idle'}
                              showSeriesArrow={seriesPlayMode === 'resume_auto' && isLikelySeriesRow(row)}
                              onOpenSeriesPicker={handleOpenSeriesPicker}
                            />
                            {showProg && spec.id === 'title' && (
                              <div className="vt-prog-line">
                                <div className={`vt-prog-fill${row.status === 'Пауза' ? ' amber' : ''}`} style={{ width: `${row.progress}%` }} />
                              </div>
                            )}
                          </td>
                        );
                      })}
                      <td className="vt-spacer-td" />
                      <td className="vt-gear-td" />
                    </tr>
                  );
                })
              )}
              {bottomPad > 0 && (
                <tr style={{ height: bottomPad }}>
                  <td colSpan={visibleCols.length + 2} style={{ padding: 0, border: 'none' }} />
                </tr>
              )}
            </tbody>
            )}
          </table>
        </div>
      </div>

      <TableContextMenu
        menu={ctxMenu}
        onClose={() => setCtxMenu(null)}
        onRowAction={onRowAction}
        onOpenPlaylistPicker={onOpenPlaylistPicker}
        onSortCol={(colId, desc) => handleSortClick(colId, false, desc)}
        onPinCol={handlePinCol}
        onHideCol={handleHideCol}
        onResetColWidth={handleResetWidth}
        onOpenTableConfig={() => onOpenTableConfig('columns')}
        onOpenRowSizing={() => onOpenTableConfig('view')}
        isTrashTab={isTrashTab}
      />
      {pickerState && (() => {
        const targetRow = rows.find((x) => x.id === pickerState.rowId);
        if (!targetRow) return null;
        return (
          <EpisodePickerPopover
            row={targetRow}
            anchor={pickerState.anchor}
            savedEpisodeIdx={getSavedEpisodeIdx ? getSavedEpisodeIdx(targetRow) : null}
            loading={loadingFilesId === targetRow.id}
            onClose={() => setPickerState(null)}
            onPlayFile={(r, rawIdx) =>
              onPlayFile ? onPlayFile(r, rawIdx) : onRowAction('act_play', r)
            }
            onCastFile={onCastFile}
            onLoadFiles={onLoadFiles}
          />
        );
      })()}
    </UiSurface>
  );
});

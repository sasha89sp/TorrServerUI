import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { findColumnSpec } from '../../data/tableCatalog';
import { computeAutoVisibleColumns } from '../../data/tablePresets';
import type { DesignConfig, LayoutConfig, MediaRow } from '../../types/argus';
import type { ColumnPin, ColumnRuntimeState, TableV2Config } from '../../types/tableV2';
import { getCellRawValue, getHeatmapClass, sortMediaRows } from '../../utils/tableCellValue';
import { ArgusIcon } from '../ArgusIcon';
import { UiSurface } from '../primitives/UiSurface';
import { TableCellRenderer } from './TableCellRenderer';
import { TableContextMenu, type ContextMenuState } from './TableContextMenu';

type VirtualEntry =
  | { kind: 'group'; key: string; label: string; count: number }
  | { kind: 'row'; key: string; row: MediaRow; idx: number };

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
  onUpdateConfig: (next: TableV2Config, undoLabel?: string) => void;
  onOpenTableConfig: () => void;
}

const OVERSCAN = 6;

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
  onUpdateConfig,
  onOpenTableConfig,
}) => {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const shellRef = useRef<HTMLDivElement | null>(null);
  const tableRef = useRef<HTMLTableElement | null>(null);
  const colRefs = useRef<Map<string, HTMLTableColElement>>(new Map());
  const headerRefs = useRef<Map<string, HTMLTableCellElement>>(new Map());
  const rowRefs = useRef<Map<string, HTMLTableRowElement>>(new Map());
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
    startX: number;
    startW: number;
    startTotalW: number;
    minW: number;
    finalW: number;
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
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        setViewportW(Math.floor(entry.contentRect.width));
        setViewportH(Math.floor(entry.contentRect.height));
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const rowHeight = design.sizes.table_row_px || 38;

  const visibleCols = useMemo(
    () => computeAutoVisibleColumns(config, viewportW),
    [config, viewportW]
  );

  const totalTableMinWidth = useMemo(
    () => visibleCols.reduce((sum, c) => sum + c.widthPx, 0) + 34,
    [visibleCols]
  );

  // Sticky left offsets for pinned-left columns (always title + select_cb)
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

  // Sorted & optionally grouped rows (single source of truth: sortStack, unless manual playlist order is active)
  const entries = useMemo<VirtualEntry[]>(() => {
    const origIdxMap = new Map<string, number>();
    rows.forEach((r, i) => origIdxMap.set(r.id, i));
    const sorted = manualSortActive ? rows : sortMediaRows(rows, config.sortStack);
    const preserveOrigIdx =
      config.sortStack[0]?.colId === 'position' || config.sortStack[0]?.colId === 'queue_pos';
    if (!config.groupBy) {
      return sorted.map((row, idx) => ({
        kind: 'row',
        key: row.id,
        row,
        idx: preserveOrigIdx ? (origIdxMap.get(row.id) ?? idx) : idx,
      }));
    }
    const groups = new Map<string, MediaRow[]>();
    sorted.forEach((row, idx) => {
      const label = String(getCellRawValue(row, idx, config.groupBy!, config.dateFormat)) || '—';
      const list = groups.get(label) || [];
      list.push(row);
      groups.set(label, list);
    });
    const out: VirtualEntry[] = [];
    let runningIdx = 0;
    for (const [label, list] of groups.entries()) {
      out.push({ kind: 'group', key: `grp-${label}`, label, count: list.length });
      if (!collapsedGroups.has(label)) {
        for (const row of list) {
          out.push({
            kind: 'row',
            key: row.id,
            row,
            idx: preserveOrigIdx ? (origIdxMap.get(row.id) ?? runningIdx++) : runningIdx++,
          });
        }
      }
    }
    return out;
  }, [rows, config.sortStack, config.groupBy, config.dateFormat, collapsedGroups, manualSortActive]);

  // Clamp scrollTop when list shrinks (e.g. switching from a long tab to a shorter one).
  useEffect(() => {
    const maxScroll = Math.max(0, entries.length * rowHeight - viewportH);
    if (scrollTop > maxScroll) {
      setScrollTop(maxScroll);
      if (scrollRef.current) scrollRef.current.scrollTop = maxScroll;
    }
  }, [entries.length, rowHeight, viewportH, scrollTop]);

  // Virtual window computation
  const startIdx = Math.max(0, Math.floor(scrollTop / rowHeight) - OVERSCAN);
  const visibleCount = Math.ceil(viewportH / rowHeight) + OVERSCAN * 2;
  const endIdx = Math.min(entries.length, startIdx + visibleCount);
  const topPad = startIdx * rowHeight;
  const bottomPad = Math.max(0, (entries.length - endIdx) * rowHeight);
  const windowEntries = entries.slice(startIdx, endIdx);

  const orderedRowsRef = useRef<MediaRow[]>([]);
  orderedRowsRef.current = entries
    .filter((en): en is Extract<VirtualEntry, { kind: 'row' }> => en.kind === 'row')
    .map((en) => en.row);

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

        // Auto-scroll horizontally near viewport edges
        const sc = scrollRef.current;
        if (sc) {
          const sr = sc.getBoundingClientRect();
          if (ev.clientX < sr.left + 38) sc.scrollLeft -= 14;
          else if (ev.clientX > sr.right - 38) sc.scrollLeft += 14;
        }

        // Hit-test target header by clientX
        let foundId: string | null = null;
        let foundAfter = false;
        for (const [hid, el] of headerRefs.current.entries()) {
          if (hid === 'title' || hid === 'select_cb') continue;
          const r = el.getBoundingClientRect();
          if (ev.clientX >= r.left && ev.clientX <= r.right) {
            foundId = hid;
            foundAfter = ev.clientX > r.left + r.width / 2;
            break;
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
    const renderedW = thEl ? Math.round(thEl.getBoundingClientRect().width) : colState.widthPx;
    const shellRect = shellRef.current?.getBoundingClientRect();
    resizeStateRef.current = {
      colId: colState.id,
      startX: e.clientX,
      startW: renderedW,
      startTotalW: totalTableMinWidth,
      minW: spec.minWidth,
      finalW: renderedW,
    };
    setResizingColId(colState.id);
    if (shellRect && thEl) {
      setResizeGuideX(Math.max(4, Math.min(shellRect.width - 4, thEl.getBoundingClientRect().right - shellRect.left)));
    }

    const onMove = (ev: PointerEvent) => {
      const st = resizeStateRef.current;
      if (!st) return;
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
      const sr = shellRef.current?.getBoundingClientRect();
      const curTh = headerRefs.current.get(st.colId);
      if (sr && curTh) {
        setResizeGuideX(Math.max(4, Math.min(sr.width - 4, curTh.getBoundingClientRect().right - sr.left)));
      }
    };

    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      const st = resizeStateRef.current;
      resizeStateRef.current = null;
      setResizeGuideX(null);
      setResizingColId(null);
      if (st) {
        const colEl = colRefs.current.get(st.colId);
        if (colEl) colEl.style.width = `${st.finalW}px`;
        if (st.finalW !== st.startW) {
          const cfg = configRef.current;
          onUpdateConfigRef.current({
            ...cfg,
            columns: cfg.columns.map((c) => (c.id === st.colId ? { ...c, widthPx: st.finalW } : c)),
          });
        }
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
      let maxLen = spec.label.length;
      for (let i = 0; i < Math.min(rows.length, 40); i++) {
        const val = String(getCellRawValue(rows[i], i, colId, config.dateFormat));
        if (val.length > maxLen) maxLen = val.length;
      }
      const nextW = Math.max(spec.minWidth, Math.min(480, Math.round(maxLen * 7.6 + 26)));
      onUpdateConfig({
        ...config,
        columns: config.columns.map((c) => (c.id === colId ? { ...c, widthPx: nextW } : c)),
      });
    },
    [config, onUpdateConfig, rows]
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

  const handleKeyDown = (e: React.KeyboardEvent) => {
    const rowEntries = entries.filter((en): en is Extract<VirtualEntry, { kind: 'row' }> => en.kind === 'row');
    if (!rowEntries.length) return;
    const curIdx = rowEntries.findIndex((en) => en.row.id === selectedId);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      const next = rowEntries[Math.min(rowEntries.length - 1, curIdx + 1)];
      if (next) onSelect(next.row);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      const prev = rowEntries[Math.max(0, curIdx - 1)];
      if (prev) onSelect(prev.row);
    } else if (e.key === 'Enter' && curIdx >= 0) {
      e.preventDefault();
      onRowAction('act_play', rowEntries[curIdx].row);
    } else if (e.key === ' ' && curIdx >= 0) {
      e.preventDefault();
      onToggleCheck(rowEntries[curIdx].row.id);
    }
  };

  if (!layout.zones.table.visible) return null;
  const gridMode = layout.zones.table.grid === 'inherit' ? design.grid.mode : layout.zones.table.grid;
  const allChecked = rows.length > 0 && checkedIds.size === rows.length;

  return (
    <UiSurface
      className={`z5-v2-shell rows-${design.decorators.row_style} sel-${design.decorators.selection_style} grid-${gridMode}`}
      gridMode={gridMode}
      editable={editMode}
    >
      <div ref={shellRef} style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', position: 'relative' }}>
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
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        >
          <table ref={tableRef} className="vt-table" style={{ minWidth: totalTableMinWidth }}>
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
                {visibleCols.map((colState) => {
                  const spec = findColumnSpec(colState.id);
                  if (!spec) return null;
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
                <th className="vt-gear-th" title="Настройка таблицы (138 столбцов)">
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ width: 32, height: 29, margin: '0 auto' }}
                    onClick={onOpenTableConfig}
                  >
                    <ArgusIcon name="gear" size={13} />
                  </button>
                </th>
              </tr>
            </thead>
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
                    <td />
                  </tr>
                ))
              ) : windowEntries.length === 0 ? (
                <tr>
                  <td colSpan={visibleCols.length + 2} style={{ textAlign: 'center', padding: 36, color: 'var(--text-dim)' }}>
                    Ничего не найдено. Измените запрос или сбросьте фильтры.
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
                      onDoubleClick={() => onRowAction('act_play', row)}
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
                            className={[
                              isAct ? 'act-td' : '',
                              heat,
                              stickyLeft !== undefined ? 'sticky-left' : '',
                              isStickyEdge ? 'sticky-edge' : '',
                            ].filter(Boolean).join(' ')}
                            style={{
                              ...(stickyLeft !== undefined ? { left: stickyLeft } : undefined),
                              textAlign: spec.rightAlign ? 'right' : isAct || spec.id === 'select_cb' || spec.dataType === 'bool_icon' ? 'center' : 'left',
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
                              onStartRowDrag={startRowDrag}
                              onToggleCheck={onToggleCheck}
                              onRowAction={(aid, r, e) => {
                                if (aid === 'act_more') {
                                  setCtxMenu({ kind: 'row', x: e.clientX, y: e.clientY, row: r });
                                } else if (aid === 'act_add_playlist' && onOpenPlaylistPicker) {
                                  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
                                  onOpenPlaylistPicker(r, { x: rect.left, y: rect.bottom });
                                } else {
                                  onRowAction(aid, r);
                                }
                              }}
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
                      <td style={{ padding: 0 }} />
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
        onOpenTableConfig={onOpenTableConfig}
      />
    </UiSurface>
  );
});

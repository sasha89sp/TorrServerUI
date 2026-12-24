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
  onSelect: (row: MediaRow) => void;
  onToggleCheck: (id: string) => void;
  onToggleCheckAll: () => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onUpdateConfig: (next: TableV2Config, undoLabel?: string) => void;
  onOpenTableConfig: () => void;
}

const OVERSCAN = 6;

export const UnifiedTableV2: React.FC<UnifiedTableV2Props> = ({
  rows,
  config,
  design,
  layout,
  selectedId,
  checkedIds,
  skeletonMode,
  editMode,
  onSelect,
  onToggleCheck,
  onToggleCheckAll,
  onRowAction,
  onUpdateConfig,
  onOpenTableConfig,
}) => {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const shellRef = useRef<HTMLDivElement | null>(null);
  const [viewportW, setViewportW] = useState(960);
  const [viewportH, setViewportH] = useState(480);
  const [scrollTop, setScrollTop] = useState(0);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState>(null);
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(new Set());

  // Header drag-and-drop & clipped resize guide state
  const [dragColId, setDragColId] = useState<string | null>(null);
  const [dragOverColId, setDragOverColId] = useState<string | null>(null);
  const [resizeGuideX, setResizeGuideX] = useState<number | null>(null);
  const resizeStateRef = useRef<{ colId: string; startX: number; startW: number; minW: number; finalW: number } | null>(null);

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

  // Sorted & optionally grouped rows
  const entries = useMemo<VirtualEntry[]>(() => {
    const sorted = sortMediaRows(rows, config.sortStack);
    if (!config.groupBy) {
      return sorted.map((row, idx) => ({ kind: 'row', key: row.id, row, idx }));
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
          out.push({ kind: 'row', key: row.id, row, idx: runningIdx++ });
        }
      }
    }
    return out;
  }, [rows, config.sortStack, config.groupBy, config.dateFormat, collapsedGroups]);

  // Virtual window computation
  const startIdx = Math.max(0, Math.floor(scrollTop / rowHeight) - OVERSCAN);
  const visibleCount = Math.ceil(viewportH / rowHeight) + OVERSCAN * 2;
  const endIdx = Math.min(entries.length, startIdx + visibleCount);
  const topPad = startIdx * rowHeight;
  const bottomPad = Math.max(0, (entries.length - endIdx) * rowHeight);
  const windowEntries = entries.slice(startIdx, endIdx);

  const handleSortClick = useCallback(
    (colId: string, multi: boolean, forceDesc?: boolean) => {
      const spec = findColumnSpec(colId);
      if (!spec?.sortable) return;
      const prev = [...config.sortStack];
      const existingIdx = prev.findIndex((s) => s.colId === colId);
      let nextStack = prev;
      if (forceDesc !== undefined) {
        nextStack = [{ colId, desc: forceDesc }];
      } else if (multi) {
        if (existingIdx >= 0) {
          nextStack[existingIdx] = { colId, desc: !prev[existingIdx].desc };
        } else {
          nextStack = [...prev.slice(0, 2), { colId, desc: true }];
        }
      } else if (existingIdx === 0) {
        nextStack = [{ colId, desc: !prev[0].desc }];
      } else {
        nextStack = [{ colId, desc: true }];
      }
      onUpdateConfig({ ...config, sortStack: nextStack });
    },
    [config, onUpdateConfig]
  );

  const handleReorder = useCallback(
    (fromId: string, toId: string) => {
      if (fromId === toId) return;
      const cols = [...config.columns];
      const fromIdx = cols.findIndex((c) => c.id === fromId);
      const toIdx = cols.findIndex((c) => c.id === toId);
      if (fromIdx < 0 || toIdx < 0) return;
      const [moved] = cols.splice(fromIdx, 1);
      cols.splice(toIdx, 0, moved);
      onUpdateConfig({ ...config, columns: cols }, 'Перестановка столбца');
    },
    [config, onUpdateConfig]
  );

  const startResize = useCallback(
    (e: React.PointerEvent, colState: ColumnRuntimeState) => {
      e.preventDefault();
      e.stopPropagation();
      const spec = findColumnSpec(colState.id);
      if (!spec) return;
      const shellRect = shellRef.current?.getBoundingClientRect();
      resizeStateRef.current = {
        colId: colState.id,
        startX: e.clientX,
        startW: colState.widthPx,
        minW: spec.minWidth,
        finalW: colState.widthPx,
      };
      if (shellRect) setResizeGuideX(e.clientX - shellRect.left);

      const onMove = (ev: PointerEvent) => {
        const st = resizeStateRef.current;
        if (!st || !shellRef.current) return;
        const delta = ev.clientX - st.startX;
        const nextW = Math.max(st.minW, Math.min(640, st.startW + delta));
        st.finalW = nextW;
        const r = shellRef.current.getBoundingClientRect();
        setResizeGuideX(Math.max(4, Math.min(r.width - 4, ev.clientX - r.left)));
      };

      const onUp = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
        window.removeEventListener('pointercancel', onUp);
        const st = resizeStateRef.current;
        resizeStateRef.current = null;
        setResizeGuideX(null);
        if (st && st.finalW !== st.startW) {
          onUpdateConfig({
            ...config,
            columns: config.columns.map((c) => (c.id === st.colId ? { ...c, widthPx: st.finalW } : c)),
          });
        }
      };

      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
      window.addEventListener('pointercancel', onUp);
    },
    [config, onUpdateConfig]
  );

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

        <div
          ref={scrollRef}
          className="z5-v2-scroll"
          tabIndex={0}
          onKeyDown={handleKeyDown}
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        >
          <table className="vt-table">
            <colgroup>
              {visibleCols.map((c) => (
                <col key={c.id} style={{ width: c.widthPx }} />
              ))}
              <col style={{ width: 34 }} />
            </colgroup>
            <thead>
              <tr>
                {visibleCols.map((colState) => {
                  const spec = findColumnSpec(colState.id);
                  if (!spec) return null;
                  const sortIdx = config.sortStack.findIndex((s) => s.colId === spec.id);
                  const sortEntry = sortIdx >= 0 ? config.sortStack[sortIdx] : null;
                  const stickyLeft = stickyOffsets.offsets.get(spec.id);
                  const isStickyEdge = stickyOffsets.lastStickyId === spec.id;
                  const alignCls = spec.id === 'select_cb' || spec.dataType === 'action_btn' || spec.dataType === 'bool_icon'
                    ? 'c'
                    : spec.rightAlign
                      ? 'r'
                      : '';
                  return (
                    <th
                      key={spec.id}
                      draggable={spec.id !== 'title' && spec.id !== 'select_cb'}
                      onDragStart={() => setDragColId(spec.id)}
                      onDragOver={(e) => {
                        if (!dragColId || spec.id === 'title' || spec.id === 'select_cb') return;
                        e.preventDefault();
                        setDragOverColId(spec.id);
                      }}
                      onDragLeave={() => setDragOverColId((cur) => (cur === spec.id ? null : cur))}
                      onDrop={() => {
                        if (dragColId && spec.id !== 'title' && spec.id !== 'select_cb') {
                          handleReorder(dragColId, spec.id);
                        }
                        setDragColId(null);
                        setDragOverColId(null);
                      }}
                      onDragEnd={() => {
                        setDragColId(null);
                        setDragOverColId(null);
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        setCtxMenu({ kind: 'header', x: e.clientX, y: e.clientY, spec, currentPin: colState.pin });
                      }}
                      style={stickyLeft !== undefined ? { left: stickyLeft } : undefined}
                      className={[
                        sortEntry ? 'sort-active' : '',
                        dragOverColId === spec.id ? 'drag-over' : '',
                        stickyLeft !== undefined ? 'sticky-left' : '',
                        isStickyEdge ? 'sticky-edge' : '',
                      ].filter(Boolean).join(' ')}
                      title={spec.dataType === 'action_btn' ? spec.label : `${spec.label} (Shift+клик — мультисортировка)`}
                    >
                      <div
                        className={`vt-th-inner ${alignCls}`}
                        onClick={(e) => {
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
                            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{spec.label}</span>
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
                          className="vt-resize-handle"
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
                  <td colSpan={visibleCols.length + 1} style={{ padding: 0, border: 'none' }} />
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
                    <td />
                  </tr>
                ))
              ) : windowEntries.length === 0 ? (
                <tr>
                  <td colSpan={visibleCols.length + 1} style={{ textAlign: 'center', padding: 36, color: 'var(--text-dim)' }}>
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
                        <td colSpan={visibleCols.length + 1}>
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
                  return (
                    <tr
                      key={entry.key}
                      className={[isSel ? 'selected' : '', isChk ? 'checked' : ''].filter(Boolean).join(' ')}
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
                              onToggleCheck={onToggleCheck}
                              onRowAction={(aid, r, e) => {
                                if (aid === 'act_more') {
                                  setCtxMenu({ kind: 'row', x: e.clientX, y: e.clientY, row: r });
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
                      <td style={{ padding: 0 }} />
                    </tr>
                  );
                })
              )}
              {bottomPad > 0 && (
                <tr style={{ height: bottomPad }}>
                  <td colSpan={visibleCols.length + 1} style={{ padding: 0, border: 'none' }} />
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
        onSortCol={(colId, desc) => handleSortClick(colId, false, desc)}
        onPinCol={handlePinCol}
        onHideCol={handleHideCol}
        onResetColWidth={handleResetWidth}
        onOpenTableConfig={onOpenTableConfig}
      />
    </UiSurface>
  );
};

import React, { useEffect, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  GripVertical,
  Lock,
  RotateCcw,
  Settings2,
} from 'lucide-react';
import type { LiteColumnDef } from './liteColumnConfig';
import { useLiteColDrag } from './useLiteColDrag';

interface LiteTableHeaderRowProps {
  allColumns: LiteColumnDef[];
  visibleColumns: LiteColumnDef[];
  hasPosterSlot?: boolean;
  lockColumns: boolean;
  sortKey: string;
  sortDir: 'asc' | 'desc';
  getLabel?: (col: LiteColumnDef) => string;
  onToggleSort: (colId: string) => void;
  onReorderColumn: (fromId: string, toId: string) => void;
  onResizeColumn: (colId: string, width: number | undefined) => void;
  onToggleColumn: (colId: string) => void;
  onToggleLockColumns: (locked: boolean) => void;
  onResetColumns: () => void;
}

export const LiteTableHeaderRow: React.FC<LiteTableHeaderRowProps> = ({
  allColumns,
  visibleColumns,
  hasPosterSlot = false,
  lockColumns,
  sortKey,
  sortDir,
  getLabel,
  onToggleSort,
  onReorderColumn,
  onResizeColumn,
  onToggleColumn,
  onToggleLockColumns,
  onResetColumns,
}) => {
  const { overColId, getHeaderDragProps } = useLiteColDrag(onReorderColumn, lockColumns);
  const [menuOpen, setMenuOpen] = useState(false);
  const menuWrapRef = useRef<HTMLTableCellElement | null>(null);

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (menuWrapRef.current && !menuWrapRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [menuOpen]);

  const startResize = (e: React.MouseEvent<HTMLSpanElement>, col: LiteColumnDef) => {
    if (lockColumns) return;
    e.preventDefault();
    e.stopPropagation();
    const th = e.currentTarget.closest('th');
    const startW = th ? th.getBoundingClientRect().width : (col.width ?? col.defaultWidth ?? 120);
    const startX = e.clientX;
    const minW = col.minWidth ?? 60;

    const onMove = (ev: MouseEvent) => {
      const next = Math.max(minW, Math.min(900, Math.round(startW + (ev.clientX - startX))));
      onResizeColumn(col.id, next);
    };
    const onUp = () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
      document.body.style.cursor = '';
    };
    document.body.style.cursor = 'col-resize';
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  };

  return (
    <thead>
      <tr>
        {hasPosterSlot && <th className="col-poster-slot" aria-label="Постер" />}
        {visibleColumns.map((col, idx) => {
          const sortable = Boolean(col.sortable && col.id !== 'actions');
          const label = getLabel ? getLabel(col) : col.label;
          const activeSort = sortKey === col.id;
          const colW = col.width ?? col.defaultWidth;
          const isLast = idx === visibleColumns.length - 1;
          const thStyle: React.CSSProperties | undefined = colW
            ? { width: `${colW}px`, minWidth: `${col.minWidth ?? 60}px` }
            : col.minWidth
              ? { minWidth: `${col.minWidth}px` }
              : undefined;

          return (
            <th
              key={col.id}
              className={`${col.className}${overColId === col.id ? ' is-drag-over' : ''}${activeSort ? ' sort-active' : ''}`}
              style={thStyle}
              {...getHeaderDragProps(col.id)}
            >
              <div className="lite-th-cell-box">
                <div
                  className={`lite-th-inner${lockColumns ? ' is-locked' : ''}`}
                  title={
                    lockColumns
                      ? 'Колонки зафиксированы — снимите замок через значок ⚙ справа'
                      : 'Перетащите заголовок для смены порядка'
                  }
                >
                  {!lockColumns && <GripVertical size={12} className="lite-th-grip" aria-hidden="true" />}
                  {sortable ? (
                    <button
                      type="button"
                      className={`lite-th-btn${activeSort ? ' active' : ''}`}
                      onClick={() => onToggleSort(col.id)}
                    >
                      <span>{label}</span>
                      {!activeSort ? (
                        <ArrowUpDown size={13} opacity={0.45} />
                      ) : sortDir === 'asc' ? (
                        <ArrowUp size={13} />
                      ) : (
                        <ArrowDown size={13} />
                      )}
                    </button>
                  ) : (
                    <span className="lite-th-static">{label}</span>
                  )}
                </div>

                {isLast && (
                  <span
                    ref={menuWrapRef}
                    className="lite-th-gear-wrap"
                    onMouseDown={(e) => e.stopPropagation()}
                    onClick={(e) => e.stopPropagation()}
                  >
                    <button
                      type="button"
                      className={`lite-th-gear-btn${menuOpen ? ' active' : ''}`}
                      title="Настроить колонки таблицы"
                      aria-label="Настроить колонки таблицы"
                      onClick={() => setMenuOpen((v) => !v)}
                    >
                      <Settings2 size={14} />
                    </button>
                    {menuOpen && (
                      <div className="lite-col-popover" role="menu" aria-label="Колонки таблицы">
                        <div className="lite-col-popover-title">Колонки таблицы</div>
                        <div className="lite-col-popover-list">
                          {allColumns.map((c) => (
                            <label key={c.id} className="lite-col-popover-item">
                              <input
                                type="checkbox"
                                checked={c.visible || Boolean(c.locked)}
                                disabled={Boolean(c.locked)}
                                onChange={() => onToggleColumn(c.id)}
                              />
                              <span>{getLabel ? getLabel(c) : c.label}</span>
                              {c.locked && <small>всегда</small>}
                            </label>
                          ))}
                        </div>
                        <div className="lite-col-popover-sep" />
                        <label className="lite-col-popover-item">
                          <input
                            type="checkbox"
                            checked={lockColumns}
                            onChange={(e) => onToggleLockColumns(e.target.checked)}
                          />
                          <Lock size={13} />
                          <span>Зафиксировать колонки</span>
                        </label>
                        <button
                          type="button"
                          className="lite-col-popover-reset"
                          onClick={() => {
                            onResetColumns();
                            setMenuOpen(false);
                          }}
                        >
                          <RotateCcw size={13} />
                          <span>Сбросить вид и ширины</span>
                        </button>
                      </div>
                    )}
                  </span>
                )}
              </div>

              {!lockColumns && !isLast && (
                <span
                  className="lite-col-resizer"
                  role="separator"
                  aria-orientation="vertical"
                  title="Потяните для изменения ширины (двойной клик — сброс)"
                  onMouseDown={(e) => startResize(e, col)}
                  onDoubleClick={(e) => {
                    e.stopPropagation();
                    onResizeColumn(col.id, undefined);
                  }}
                />
              )}
            </th>
          );
        })}
      </tr>
    </thead>
  );
};

import React, { useMemo, useState } from 'react';
import { COLUMN_GROUP_LABELS, MASTER_COLUMN_CATALOG, findColumnSpec } from '../../data/tableCatalog';
import { BUILTIN_PRESETS, MANAGED_TABS, buildTableV2Preset } from '../../data/tablePresets';
import type {
  CheckboxShowMode,
  ColumnGroup,
  DateFormatKindV2,
  PlayCellStyle,
  TableV2Config,
} from '../../types/tableV2';
import { ArgusIcon } from '../ArgusIcon';
import { RowSizeSliders } from './RowSizeSliders';

interface TableV2ModalProps {
  tabId: string;
  tabLabel: string;
  isPerTabScope: boolean;
  config: TableV2Config;
  defaultRowHeightPx?: number;
  initialTab?: 'columns' | 'view';
  onUpdateConfig: (next: TableV2Config) => void;
  onToggleScope: (perTab: boolean) => void;
  onApplyToTabs: (targetTabIds: string[]) => void;
  onClose: () => void;
}

const WidthInput: React.FC<{
  value: number;
  min: number;
  max: number;
  onCommit: (next: number) => void;
}> = ({ value, min, max, onCommit }) => {
  const [draft, setDraft] = useState(String(value));
  React.useEffect(() => {
    setDraft(String(value));
  }, [value]);
  const commit = () => {
    const parsed = Math.round(Number(draft));
    if (Number.isFinite(parsed) && parsed > 0) {
      const clamped = Math.max(min, Math.min(max, parsed));
      setDraft(String(clamped));
      if (clamped !== value) onCommit(clamped);
    } else {
      setDraft(String(value));
    }
  };
  return (
    <input
      type="number"
      className="argus-inp mono tnum"
      style={{ width: 58, height: 24, padding: '0 6px', textAlign: 'right' }}
      value={draft}
      min={min}
      max={max}
      onChange={(e) => {
        const raw = e.target.value;
        setDraft(raw);
        const parsed = Math.round(Number(raw));
        if (raw !== '' && Number.isFinite(parsed) && parsed >= min && parsed <= max) {
          onCommit(parsed);
        }
      }}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          e.currentTarget.blur();
        } else if (e.key === 'Escape') {
          setDraft(String(value));
          e.currentTarget.blur();
        }
      }}
    />
  );
};

export const TableV2Modal: React.FC<TableV2ModalProps> = ({
  tabId,
  tabLabel,
  isPerTabScope,
  config,
  defaultRowHeightPx = 38,
  initialTab = 'columns',
  onUpdateConfig,
  onToggleScope,
  onApplyToTabs,
  onClose,
}) => {
  const [modalTab, setModalTab] = useState<'columns' | 'view'>(initialTab);
  const [groupFilter, setGroupFilter] = useState<'all' | ColumnGroup>('all');
  const [colSearch, setColSearch] = useState('');
  const [presetName, setPresetName] = useState('');
  const [copyTargets, setCopyTargets] = useState<Set<string>>(new Set());
  const [dragState, setDragState] = useState<{
    colId: string;
    label: string;
    x: number;
    y: number;
    overId: string | null;
    insertAfter: boolean;
  } | null>(null);
  const rowRefs = React.useRef<Map<string, HTMLDivElement>>(new Map());
  const listRef = React.useRef<HTMLDivElement | null>(null);

  const filteredCols = useMemo(() => {
    const q = colSearch.trim().toLowerCase();
    return config.columns.filter((cs) => {
      const spec = findColumnSpec(cs.id);
      if (!spec) return false;
      if (groupFilter !== 'all' && spec.group !== groupFilter) return false;
      if (q && !spec.label.toLowerCase().includes(q) && !spec.id.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  }, [config.columns, groupFilter, colSearch]);

  const groupableCols = useMemo(
    () => MASTER_COLUMN_CATALOG.filter((c) => c.groupable),
    []
  );

  const visibleCount = config.columns.filter((c) => c.visible).length;

  const reorderColumn = (fromId: string, toId: string, insertAfter = false) => {
    if (fromId === toId) return;
    const cols = [...config.columns];
    const fromIdx = cols.findIndex((c) => c.id === fromId);
    if (fromIdx < 0) return;
    const [item] = cols.splice(fromIdx, 1);
    const toIdx = cols.findIndex((c) => c.id === toId);
    if (toIdx < 0) return;
    cols.splice(insertAfter ? toIdx + 1 : toIdx, 0, item);
    onUpdateConfig({ ...config, columns: cols });
  };

  const startRowDrag = (e: React.PointerEvent, colId: string, label: string) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const pid = e.pointerId;
    let overId: string | null = null;
    let insertAfter = false;

    const onMove = (ev: PointerEvent) => {
      if (ev.pointerId !== pid) return;
      ev.preventDefault();
      const listEl = listRef.current;
      if (listEl) {
        const lr = listEl.getBoundingClientRect();
        if (ev.clientY < lr.top + 32) listEl.scrollTop -= 12;
        else if (ev.clientY > lr.bottom - 32) listEl.scrollTop += 12;
      }
      let hit: string | null = null;
      let after = false;
      for (const [rid, el] of rowRefs.current.entries()) {
        const r = el.getBoundingClientRect();
        if (ev.clientY >= r.top && ev.clientY <= r.bottom) {
          hit = rid;
          after = ev.clientY > r.top + r.height / 2;
          break;
        }
      }
      overId = hit;
      insertAfter = after;
      setDragState({ colId, label, x: ev.clientX, y: ev.clientY, overId: hit, insertAfter: after });
    };

    const onUp = (ev: PointerEvent) => {
      if (ev.pointerId !== pid) return;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      setDragState(null);
      if (overId && overId !== colId) {
        reorderColumn(colId, overId, insertAfter);
      }
    };

    setDragState({ colId, label, x: e.clientX, y: e.clientY, overId: null, insertAfter: false });
    window.addEventListener('pointermove', onMove, { passive: false });
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  };

  const saveCustomPreset = () => {
    const trimmed = presetName.trim();
    if (!trimmed) return;
    const id = `custom_${Date.now()}`;
    onUpdateConfig({
      ...config,
      activePreset: id,
      customPresets: {
        ...config.customPresets,
        [id]: {
          name: trimmed,
          columns: config.columns,
          sortStack: config.sortStack,
          enabledSummaries: config.enabledSummaries,
          widthMode: config.widthMode,
          groupBy: config.groupBy,
          rowHeightPx: config.rowHeightPx,
          widthScalePct: config.widthScalePct,
          rowViewMode: config.rowViewMode,
          expandedPosterPx: config.expandedPosterPx,
          expandedHeaderScalePct: config.expandedHeaderScalePct,
          expandedIconScalePct: config.expandedIconScalePct,
          expandedShowDesc: config.expandedShowDesc,
          playCellStyle: config.playCellStyle ?? 'pill',
        },
      },
    });
    setPresetName('');
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      {dragState && (
        <div className="vt-drag-ghost" style={{ left: dragState.x, top: dragState.y }}>
          {dragState.label}
        </div>
      )}
      <div className="v2-modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="table" size={15} />
            <strong style={{ fontSize: 13 }}>Настройка таблицы · {tabLabel}</strong>
            <span className="argus-badge accent">{visibleCount} / {MASTER_COLUMN_CATALOG.length}</span>
          </div>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={14} />
          </button>
        </div>

        <div className="v2-modal-tabs">
          {[
            { id: 'columns' as const, label: `Столбцы (${visibleCount})` },
            { id: 'view' as const, label: 'Вид и поведение' },
          ].map((t) => (
            <button
              key={t.id}
              type="button"
              className={`set-tab${modalTab === t.id ? ' active' : ''}`}
              onClick={() => setModalTab(t.id)}
            >
              {t.label}
            </button>
          ))}
          <span style={{ marginLeft: 'auto', fontSize: 11, color: 'var(--text-dim)', alignSelf: 'center', paddingRight: 4 }}>
            Метрики сводки → «Виджеты (верх)»
          </span>
        </div>

        <div className="modal-body">
          {modalTab === 'columns' && (
            <>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                <input
                  type="text"
                  className="argus-inp"
                  style={{ width: 210 }}
                  value={colSearch}
                  onChange={(e) => setColSearch(e.target.value)}
                  placeholder={`Поиск из ${MASTER_COLUMN_CATALOG.length} столбцов…`}
                />
                {(['all', 'general', 'video', 'audio', 'torrent_p2p', 'action'] as const).map((g) => (
                  <button
                    key={g}
                    type="button"
                    className={`argus-btn xs${groupFilter === g ? ' accent' : ''}`}
                    onClick={() => setGroupFilter(g)}
                  >
                    {COLUMN_GROUP_LABELS[g]}
                  </button>
                ))}
              </div>

              <div ref={listRef} className="v2-modal-list" style={{ maxHeight: 390, overflowY: 'auto' }}>
                {filteredCols.map((cs) => {
                  const spec = findColumnSpec(cs.id);
                  if (!spec) return null;
                  const locked = spec.id === 'title';
                  const isDragging = dragState?.colId === cs.id;
                  const isOver = dragState && dragState.overId === cs.id && dragState.colId !== cs.id;
                  return (
                    <div
                      key={cs.id}
                      ref={(el) => {
                        if (el) rowRefs.current.set(cs.id, el);
                        else rowRefs.current.delete(cs.id);
                      }}
                      className={`v2-col-row dnd-row${isDragging ? ' dragging' : ''}${isOver ? (dragState.insertAfter ? ' drag-over-bottom' : ' drag-over-top') : ''}`}
                    >
                      <span
                        className="dnd-grip"
                        onPointerDown={(e) => startRowDrag(e, cs.id, spec.label || 'Чекбокс')}
                        title="Потяните мышкой или пальцем для изменения порядка"
                      >
                        <ArgusIcon name="grip" size={13} />
                      </span>
                      <input
                        type="checkbox"
                        checked={locked || cs.visible}
                        disabled={locked}
                        onChange={() =>
                          onUpdateConfig({
                            ...config,
                            columns: config.columns.map((c) =>
                              c.id === cs.id ? { ...c, visible: !c.visible } : c
                            ),
                          })
                        }
                        style={{ accentColor: 'var(--accent)' }}
                      />
                      <span className="mono" style={{ fontSize: 10, color: 'var(--text-dim)', width: 26 }}>
                        #{spec.index}
                      </span>
                      {spec.dataType === 'action_btn' && (
                        <ArgusIcon name={spec.actionGlyph || 'more'} size={12} />
                      )}
                      <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {spec.label || 'Чекбокс выбора'}
                      </span>
                      <span className="mono" style={{ fontSize: 10, color: 'var(--text-dim)' }}>
                        {spec.id}
                      </span>
                      <WidthInput
                        value={cs.widthPx}
                        min={spec.minWidth}
                        max={640}
                        onCommit={(w) =>
                          onUpdateConfig({
                            ...config,
                            columns: config.columns.map((c) => (c.id === cs.id ? { ...c, widthPx: w } : c)),
                          })
                        }
                      />
                      <button
                        type="button"
                        className={`btn-icon${cs.pin === 'left' ? ' active' : ''}`}
                        disabled={locked}
                        onClick={() =>
                          onUpdateConfig({
                            ...config,
                            columns: config.columns.map((c) =>
                              c.id === cs.id ? { ...c, pin: c.pin === 'left' ? 'none' : 'left' } : c
                            ),
                          })
                        }
                        title={locked ? 'Название закреплено слева' : 'Закрепить слева'}
                        style={cs.pin === 'left' ? { color: 'var(--accent)' } : undefined}
                      >
                        <ArgusIcon name="pin" size={12} />
                      </button>
                    </div>
                  );
                })}
              </div>
            </>
          )}

          {modalTab === 'view' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
                <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>Область настроек таблицы</span>
                <div className="seg-row" style={{ width: 220 }}>
                  <button type="button" className={`seg-btn${!isPerTabScope ? ' active' : ''}`} onClick={() => onToggleScope(false)}>
                    Общая
                  </button>
                  <button type="button" className={`seg-btn${isPerTabScope ? ' active' : ''}`} onClick={() => onToggleScope(true)}>
                    Своя ({tabLabel})
                  </button>
                </div>
              </div>

              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
                <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>Стартовый пресет</span>
                <div style={{ display: 'flex', gap: 6 }}>
                  <select
                    className="argus-select"
                    value={config.activePreset}
                    onChange={(e) => {
                      const pid = e.target.value;
                      const custom = config.customPresets[pid];
                      if (custom) {
                        onUpdateConfig({
                          ...config,
                          activePreset: pid,
                          columns: custom.columns,
                          sortStack: custom.sortStack,
                          enabledSummaries: custom.enabledSummaries,
                          widthMode: custom.widthMode,
                          groupBy: custom.groupBy,
                          rowHeightPx: custom.rowHeightPx,
                          widthScalePct: custom.widthScalePct,
                          rowViewMode: custom.rowViewMode ?? config.rowViewMode,
                          expandedPosterPx: custom.expandedPosterPx ?? config.expandedPosterPx,
                          expandedHeaderScalePct: custom.expandedHeaderScalePct ?? config.expandedHeaderScalePct,
                          expandedIconScalePct: custom.expandedIconScalePct ?? config.expandedIconScalePct,
                          expandedShowDesc: custom.expandedShowDesc ?? config.expandedShowDesc,
                          playCellStyle: custom.playCellStyle ?? config.playCellStyle ?? 'pill',
                        });
                      } else {
                        const fresh = buildTableV2Preset(pid, config.rowViewMode);
                        onUpdateConfig({
                          ...fresh,
                          rowHeightPx: config.rowHeightPx,
                          widthScalePct: config.widthScalePct,
                          rowViewMode: config.rowViewMode,
                          expandedPosterPx: config.expandedPosterPx,
                          expandedHeaderScalePct: config.expandedHeaderScalePct,
                          expandedIconScalePct: config.expandedIconScalePct,
                          expandedShowDesc: config.expandedShowDesc,
                          playCellStyle: config.playCellStyle ?? fresh.playCellStyle ?? 'pill',
                          customPresets: config.customPresets,
                        });
                      }
                    }}
                  >
                    {BUILTIN_PRESETS.map((p) => (
                      <option key={p.id} value={p.id}>{p.label}</option>
                    ))}
                    {Object.entries(config.customPresets).map(([id, snap]) => (
                      <option key={id} value={id}>★ {snap.name}</option>
                    ))}
                  </select>
                </div>
              </div>

              <div style={{ display: 'flex', gap: 6 }}>
                <input
                  type="text"
                  className="argus-inp"
                  style={{ flex: 1 }}
                  value={presetName}
                  onChange={(e) => setPresetName(e.target.value)}
                  placeholder="Название нового пользовательского пресета…"
                />
                <button type="button" className="argus-btn" onClick={saveCustomPreset}>
                  Сохранить пресет
                </button>
              </div>

              <RowSizeSliders
                rowHeightPx={config.rowHeightPx ?? defaultRowHeightPx}
                defaultRowHeightPx={defaultRowHeightPx}
                isCustomHeight={config.rowHeightPx !== undefined}
                widthScalePct={config.widthScalePct ?? 100}
                scopeLabel={isPerTabScope ? tabLabel : 'общая'}
                rowViewMode={config.rowViewMode ?? 'compact'}
                expandedPosterPx={config.expandedPosterPx ?? 145}
                expandedHeaderScalePct={config.expandedHeaderScalePct ?? 100}
                expandedIconScalePct={config.expandedIconScalePct ?? 100}
                expandedShowDesc={config.expandedShowDesc ?? true}
                onChangeRowHeight={(px) => onUpdateConfig({ ...config, rowHeightPx: px })}
                onResetRowHeight={() => onUpdateConfig({ ...config, rowHeightPx: undefined })}
                onChangeWidthScale={(pct) =>
                  onUpdateConfig({ ...config, widthScalePct: pct === 100 ? undefined : pct })
                }
                onResetWidthScale={() => onUpdateConfig({ ...config, widthScalePct: undefined })}
                onChangeRowViewMode={(mode) => onUpdateConfig({ ...config, rowViewMode: mode })}
                onChangeExpandedPosterPx={(px) => onUpdateConfig({ ...config, expandedPosterPx: px })}
                onChangeExpandedHeaderScalePct={(pct) =>
                  onUpdateConfig({ ...config, expandedHeaderScalePct: pct })
                }
                onChangeExpandedIconScalePct={(pct) =>
                  onUpdateConfig({ ...config, expandedIconScalePct: pct })
                }
                onChangeExpandedShowDesc={(show) => onUpdateConfig({ ...config, expandedShowDesc: show })}
              />

              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(170px, 1fr))', gap: 10 }}>
                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 11.4, color: 'var(--text-muted)' }}>
                  Режим ширины
                  <select
                    className="argus-select"
                    value={config.widthMode}
                    onChange={(e) => onUpdateConfig({ ...config, widthMode: e.target.value as 'auto' | 'full' })}
                  >
                    <option value="full">Full — горизонтальная прокрутка (рекомендуется)</option>
                    <option value="auto">Auto — скрывать столбцы приоритетов 4→3→2</option>
                  </select>
                </label>

                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 11.4, color: 'var(--text-muted)' }}>
                  Формат дат
                  <select
                    className="argus-select"
                    value={config.dateFormat}
                    onChange={(e) => onUpdateConfig({ ...config, dateFormat: e.target.value as DateFormatKindV2 })}
                  >
                    <option value="dd.mm.yy">ДД.ММ.ГГ</option>
                    <option value="dd_mon_yy">ДД мес ГГ</option>
                    <option value="relative">Относительно</option>
                  </select>
                </label>

                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 11.4, color: 'var(--text-muted)' }}>
                  Чекбоксы строк
                  <select
                    className="argus-select"
                    value={config.checkboxMode}
                    onChange={(e) => onUpdateConfig({ ...config, checkboxMode: e.target.value as CheckboxShowMode })}
                  >
                    <option value="hover">При наведении</option>
                    <option value="selection">При выделении</option>
                    <option value="always">Всегда видны</option>
                  </select>
                </label>

                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 11.4, color: 'var(--text-muted)' }}>
                  Группировка строк
                  <select
                    className="argus-select"
                    value={config.groupBy || ''}
                    onChange={(e) => onUpdateConfig({ ...config, groupBy: e.target.value || null })}
                  >
                    <option value="">Без группировки</option>
                    {groupableCols.map((c) => (
                      <option key={c.id} value={c.id}>{c.label}</option>
                    ))}
                  </select>
                </label>

                <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 11.4, color: 'var(--text-muted)' }}>
                  Вид кнопки «Смотреть»
                  <select
                    className="argus-select"
                    value={config.playCellStyle ?? 'pill'}
                    onChange={(e) => {
                      const nextStyle = e.target.value as PlayCellStyle;
                      const targetWidth = nextStyle === 'pill' ? 104 : nextStyle === 'stacked' ? 72 : 38;
                      onUpdateConfig({
                        ...config,
                        playCellStyle: nextStyle,
                        columns: config.columns.map((c) =>
                          c.id === 'act_play'
                            ? {
                                ...c,
                                widthPx:
                                  nextStyle === 'pill'
                                    ? Math.max(c.widthPx, targetWidth)
                                    : targetWidth,
                              }
                            : c
                        ),
                      });
                    }}
                  >
                    <option value="pill">Капсула: ▶ серия · время (по умолчанию)</option>
                    <option value="stacked">Двухстрочная: ▶ над подписью</option>
                    <option value="icon_only">Только значок ▶</option>
                  </select>
                </label>
              </div>

              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(170px, 1fr))', gap: 8 }}>
                {[
                  { key: 'heatTints' as const, label: 'Тепловая подсветка (Сиды / КП / FLAC)' },
                  { key: 'showProgressBar' as const, label: '2 px подчёркивание прогресса' },
                  { key: 'showSparklines' as const, label: 'Мини-графики скорости в ячейках' },
                  { key: 'hoverFreeze' as const, label: 'Заморозка порядка при наведении' },
                ].map((opt) => (
                  <label key={opt.key} className="v2-sum-card">
                    <input
                      type="checkbox"
                      checked={config[opt.key]}
                      onChange={() => onUpdateConfig({ ...config, [opt.key]: !config[opt.key] })}
                      style={{ accentColor: 'var(--accent)' }}
                    />
                    <span>{opt.label}</span>
                  </label>
                ))}
              </div>

              <div style={{ borderTop: '1px solid var(--border-soft)', paddingTop: 10 }}>
                <div style={{ fontSize: 11.4, color: 'var(--text-muted)', marginBottom: 6 }}>
                  Применить этот вид к выбранным вкладкам:
                </div>
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5, marginBottom: 8 }}>
                  {MANAGED_TABS.filter((t) => t.id !== tabId).map((t) => {
                    const active = copyTargets.has(t.id);
                    return (
                      <button
                        key={t.id}
                        type="button"
                        className={`argus-btn xs${active ? ' accent' : ''}`}
                        onClick={() =>
                          setCopyTargets((prev) => {
                            const next = new Set(prev);
                            if (next.has(t.id)) next.delete(t.id);
                            else next.add(t.id);
                            return next;
                          })
                        }
                      >
                        {t.label}
                      </button>
                    );
                  })}
                </div>
                <button
                  type="button"
                  className="argus-btn primary"
                  disabled={copyTargets.size === 0}
                  onClick={() => {
                    onApplyToTabs(Array.from(copyTargets));
                    setCopyTargets(new Set());
                  }}
                >
                  Копировать вид ({copyTargets.size})
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

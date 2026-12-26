import React, { useState } from 'react';
import {
  HEADER_WIDGET_CATALOG,
  PLACEMENT_LABELS,
  buildHeaderPreset,
} from '../../data/headerRegistry';
import type { HeaderConfig, HeaderPresetKind, WidgetPlacement } from '../../types/tableV2';
import { ArgusIcon } from '../ArgusIcon';

interface HeaderConfigModalProps {
  config: HeaderConfig;
  onUpdateConfig: (next: HeaderConfig) => void;
  onClose: () => void;
}

export const HeaderConfigModal: React.FC<HeaderConfigModalProps> = ({
  config,
  onUpdateConfig,
  onClose,
}) => {
  const [dragWidgetId, setDragWidgetId] = useState<string | null>(null);
  const [overWidgetId, setOverWidgetId] = useState<string | null>(null);

  const reorderWidget = (fromId: string, toId: string) => {
    if (fromId === toId) return;
    const sorted = [...config.widgets].sort((a, b) => a.order - b.order);
    const fromIdx = sorted.findIndex((w) => w.id === fromId);
    const toIdx = sorted.findIndex((w) => w.id === toId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [item] = sorted.splice(fromIdx, 1);
    sorted.splice(toIdx, 0, item);
    onUpdateConfig({
      ...config,
      widgets: sorted.map((w, i) => ({ ...w, order: (i + 1) * 10 })),
    });
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="v2-modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="sliders" size={15} />
            <strong style={{ fontSize: 13 }}>
              Настройка Единой шапки (Зона 3 · {HEADER_WIDGET_CATALOG.length} виджетов)
            </strong>
          </div>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={14} />
          </button>
        </div>

        <div className="modal-body">
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
            <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>Пресет шапки</span>
            <div className="seg-row wrap" style={{ width: 'auto' }}>
              {([
                { id: 'compact' as HeaderPresetKind, label: 'Компакт (1 строка)' },
                { id: 'standard' as HeaderPresetKind, label: 'Стандарт (2 строки)' },
                { id: 'power' as HeaderPresetKind, label: 'Расшир. (3 строки)' },
              ]).map((p) => (
                <button
                  key={p.id}
                  type="button"
                  style={{ padding: '0 9px', whiteSpace: 'nowrap' }}
                  className={`seg-btn${config.preset === p.id ? ' active' : ''}`}
                  onClick={() => onUpdateConfig(buildHeaderPreset(p.id))}
                >
                  {p.label}
                </button>
              ))}
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
            <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              Ширина единого поиска: <strong className="tnum mono">{config.searchWidthPx} px</strong>
            </span>
            <input
              type="range"
              min={220}
              max={680}
              value={config.searchWidthPx}
              onChange={(e) => onUpdateConfig({ ...config, searchWidthPx: Number(e.target.value) })}
              style={{ width: 'min(260px, 100%)', flex: '0 1 260px', accentColor: 'var(--accent)' }}
            />
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))', gap: 6 }}>
            <label className="v2-sum-card">
              <input
                type="checkbox"
                checked={config.syncSearchPosition}
                onChange={() => onUpdateConfig({ ...config, syncSearchPosition: !config.syncSearchPosition })}
                style={{ accentColor: 'var(--accent)' }}
              />
              <span>Фиксир. ось поиска</span>
            </label>
            <label className="v2-sum-card">
              <input
                type="checkbox"
                checked={config.showRow3}
                onChange={() => onUpdateConfig({ ...config, showRow3: !config.showRow3 })}
                style={{ accentColor: 'var(--accent)' }}
              />
              <span>Показать Ряд 3</span>
            </label>
            <label className="v2-sum-card">
              <input
                type="checkbox"
                checked={config.showMiniPlayerSlot}
                onChange={() => onUpdateConfig({ ...config, showMiniPlayerSlot: !config.showMiniPlayerSlot })}
                style={{ accentColor: 'var(--accent)' }}
              />
              <span>Мини-плеер (Музыка)</span>
            </label>
          </div>

          <div className="v2-modal-list" style={{ maxHeight: 360, overflowY: 'auto' }}>
            {[...config.widgets]
              .sort((a, b) => a.order - b.order)
              .map((w) => {
                const spec = HEADER_WIDGET_CATALOG.find((s) => s.id === w.id);
                if (!spec) return null;
                return (
                  <div
                    key={w.id}
                    draggable
                    className={`v2-col-row dnd-row${dragWidgetId === w.id ? ' dragging' : ''}${overWidgetId === w.id && dragWidgetId !== w.id ? ' drag-over' : ''}`}
                    onDragStart={(e) => {
                      setDragWidgetId(w.id);
                      e.dataTransfer.effectAllowed = 'move';
                      e.dataTransfer.setData('text/plain', w.id);
                    }}
                    onDragOver={(e) => {
                      e.preventDefault();
                      e.dataTransfer.dropEffect = 'move';
                      if (overWidgetId !== w.id) setOverWidgetId(w.id);
                    }}
                    onDragLeave={() => {
                      if (overWidgetId === w.id) setOverWidgetId(null);
                    }}
                    onDrop={(e) => {
                      e.preventDefault();
                      const from = dragWidgetId ?? e.dataTransfer.getData('text/plain');
                      if (from) reorderWidget(from, w.id);
                      setDragWidgetId(null);
                      setOverWidgetId(null);
                    }}
                    onDragEnd={() => {
                      setDragWidgetId(null);
                      setOverWidgetId(null);
                    }}
                  >
                    <span className="dnd-grip" title="Перетащить для изменения порядка">
                      <ArgusIcon name="grip" size={13} />
                    </span>
                    <input
                      type="checkbox"
                      checked={w.visible}
                      onChange={() =>
                        onUpdateConfig({
                          ...config,
                          widgets: config.widgets.map((it) =>
                            it.id === w.id ? { ...it, visible: !it.visible } : it
                          ),
                        })
                      }
                      style={{ accentColor: 'var(--accent)' }}
                    />
                    <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {spec.label}
                    </span>
                    <span className="argus-badge dim">{spec.group}</span>
                    <select
                      className="argus-select"
                      style={{ height: 24, fontSize: 11, width: 146 }}
                      value={w.placement}
                      onChange={(e) =>
                        onUpdateConfig({
                          ...config,
                          widgets: config.widgets.map((it) =>
                            it.id === w.id ? { ...it, placement: e.target.value as WidgetPlacement } : it
                          ),
                        })
                      }
                    >
                      {(Object.keys(PLACEMENT_LABELS) as WidgetPlacement[]).map((plc) => (
                        <option key={plc} value={plc}>{PLACEMENT_LABELS[plc]}</option>
                      ))}
                    </select>
                  </div>
                );
              })}
          </div>
        </div>
      </div>
    </div>
  );
};

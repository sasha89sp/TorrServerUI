import React from 'react';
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
  const moveWidget = (id: string, dir: -1 | 1) => {
    const sorted = [...config.widgets].sort((a, b) => a.order - b.order);
    const idx = sorted.findIndex((w) => w.id === id);
    const target = idx + dir;
    if (idx < 0 || target < 0 || target >= sorted.length) return;
    [sorted[idx], sorted[target]] = [sorted[target], sorted[idx]];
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
            <strong style={{ fontSize: 13 }}>Настройка Единой шапки (Зона 3 · 15 виджетов)</strong>
          </div>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={14} />
          </button>
        </div>

        <div className="modal-body">
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
            <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>Пресет шапки</span>
            <div className="seg-row" style={{ width: 290 }}>
              {([
                { id: 'compact' as HeaderPresetKind, label: 'Компакт' },
                { id: 'standard' as HeaderPresetKind, label: 'Стандарт' },
                { id: 'power' as HeaderPresetKind, label: 'Power' },
              ]).map((p) => (
                <button
                  key={p.id}
                  type="button"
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
              style={{ width: 260, accentColor: 'var(--accent)' }}
            />
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 6 }}>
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
                  <div key={w.id} className="v2-col-row">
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
                    <button type="button" className="btn-icon" onClick={() => moveWidget(w.id, -1)} title="Выше">
                      <ArgusIcon name="arrow-up" size={12} />
                    </button>
                    <button type="button" className="btn-icon" onClick={() => moveWidget(w.id, 1)} title="Ниже">
                      <ArgusIcon name="arrow-down" size={12} />
                    </button>
                  </div>
                );
              })}
          </div>
        </div>
      </div>
    </div>
  );
};

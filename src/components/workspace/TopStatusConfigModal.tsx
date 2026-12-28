import React, { useState } from 'react';
import {
  DEFAULT_SECTION_WIDGETS,
  TOP_SECTION_LABELS,
  TOP_STATUS_CATALOG,
  type TopStatusConfig,
  type TopStatusSection,
} from '../../data/topStatusRegistry';
import { ArgusIcon } from '../ArgusIcon';

interface TopStatusConfigModalProps {
  initialSection: TopStatusSection;
  config: TopStatusConfig;
  onUpdateConfig: (next: TopStatusConfig) => void;
  onOpenHeaderModal: () => void;
  onOpenTableModal: () => void;
  onClose: () => void;
}

export const TopStatusConfigModal: React.FC<TopStatusConfigModalProps> = ({
  initialSection,
  config,
  onUpdateConfig,
  onOpenHeaderModal,
  onOpenTableModal,
  onClose,
}) => {
  const [section, setSection] = useState<TopStatusSection>(initialSection);
  const [dragId, setDragId] = useState<string | null>(null);

  const activeList = config.perSection[section] || [];
  const activeSet = new Set(activeList);
  const orderedAll = [
    ...activeList.map((id) => TOP_STATUS_CATALOG.find((w) => w.id === id)).filter((x): x is NonNullable<typeof x> => Boolean(x)),
    ...TOP_STATUS_CATALOG.filter((w) => !activeSet.has(w.id)),
  ];

  const setList = (nextList: string[]) => {
    onUpdateConfig({
      ...config,
      perSection: { ...config.perSection, [section]: nextList },
    });
  };

  const toggleWidget = (id: string) => {
    if (activeSet.has(id)) {
      if (activeList.length <= 1) return;
      setList(activeList.filter((x) => x !== id));
    } else {
      setList([...activeList, id]);
    }
  };

  const moveActive = (id: string, dir: -1 | 1) => {
    const idx = activeList.indexOf(id);
    if (idx < 0) return;
    const nextIdx = idx + dir;
    if (nextIdx < 0 || nextIdx >= activeList.length) return;
    const copy = [...activeList];
    const [item] = copy.splice(idx, 1);
    copy.splice(nextIdx, 0, item);
    setList(copy);
  };

  const reorderDrop = (fromId: string, toId: string) => {
    if (fromId === toId) return;
    const fi = activeList.indexOf(fromId);
    const ti = activeList.indexOf(toId);
    if (fi < 0 || ti < 0) return;
    const copy = [...activeList];
    const [item] = copy.splice(fi, 1);
    copy.splice(ti, 0, item);
    setList(copy);
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="v2-modal" style={{ maxWidth: 560, width: 'calc(100vw - 24px)' }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="sliders" size={14} />
            <strong style={{ fontSize: 13 }}>Верхний статус-бар и виджеты</strong>
          </div>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={14} />
          </button>
        </div>

        <div className="modal-body" style={{ gap: 10 }}>
          {/* Quick links to hidden Header & Table settings */}
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between' }}>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <button
                type="button"
                className="argus-btn xs"
                onClick={() => {
                  onClose();
                  onOpenHeaderModal();
                }}
              >
                <ArgusIcon name="sliders" size={11} />
                <span>Настроить шапку…</span>
              </button>
              <button
                type="button"
                className="argus-btn xs"
                onClick={() => {
                  onClose();
                  onOpenTableModal();
                }}
              >
                <ArgusIcon name="table" size={11} />
                <span>Настроить таблицу…</span>
              </button>
            </div>
            <div className="seg-row" style={{ width: 'auto' }}>
              <button
                type="button"
                className={`seg-btn${config.mode === 'cards' ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => onUpdateConfig({ ...config, mode: 'cards' })}
              >
                Карточки (64 px)
              </button>
              <button
                type="button"
                className={`seg-btn${config.mode === 'slim' ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => onUpdateConfig({ ...config, mode: 'slim' })}
              >
                Тонкий (26 px)
              </button>
            </div>
          </div>

          {/* Section tabs */}
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between' }}>
            <div className="seg-row wrap" style={{ width: 'auto' }}>
              {(
                [
                  'releases',
                  'search',
                  'my_wave',
                  'offline_downloads',
                  'history',
                  'trash',
                  'hum',
                  'libreget',
                  'settings',
                ] as TopStatusSection[]
              ).map((sec) => (
                <button
                  key={sec}
                  type="button"
                  className={`seg-btn${section === sec ? ' active' : ''}`}
                  style={{ padding: '0 9px' }}
                  onClick={() => setSection(sec)}
                >
                  {TOP_SECTION_LABELS[sec]}
                </button>
              ))}
            </div>
            <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
              <button type="button" className="argus-btn xs" onClick={() => setList([...DEFAULT_SECTION_WIDGETS[section]])}>
                Сброс
              </button>
              <button
                type="button"
                className="argus-btn xs"
                onClick={() =>
                  onUpdateConfig({
                    ...config,
                    perSection: {
                      my_wave: [...activeList],
                      offline_downloads: [...activeList],
                      releases: [...activeList],
                      search: [...activeList],
                      history: [...activeList],
                      trash: [...activeList],
                      hum: [...activeList],
                      libreget: [...activeList],
                      settings: [...activeList],
                    },
                  })
                }
              >
                Ко всем
              </button>
            </div>
          </div>

          {/* Optional show Шапка / Таблица directly on bar */}
          <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', fontSize: 11.5, color: 'var(--text-muted)' }}>
            <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={config.showHeaderBtn}
                onChange={() => onUpdateConfig({ ...config, showHeaderBtn: !config.showHeaderBtn })}
                style={{ accentColor: 'var(--accent)' }}
              />
              <span>Кнопка «Шапка» на полосе</span>
            </label>
            <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={config.showTableBtn}
                onChange={() => onUpdateConfig({ ...config, showTableBtn: !config.showTableBtn })}
                style={{ accentColor: 'var(--accent)' }}
              />
              <span>Кнопка «Таблица» на полосе</span>
            </label>
          </div>

          {/* Reorderable widget list */}
          <div className="v2-modal-list" style={{ maxHeight: 310, overflowY: 'auto' }}>
            {orderedAll.map((w) => {
              const enabled = activeSet.has(w.id);
              const idx = activeList.indexOf(w.id);
              return (
                <div
                  key={w.id}
                  draggable={enabled}
                  className="v2-col-row dnd-row"
                  onDragStart={() => setDragId(w.id)}
                  onDragOver={(e) => {
                    if (enabled) e.preventDefault();
                  }}
                  onDrop={() => {
                    if (dragId && enabled) reorderDrop(dragId, w.id);
                    setDragId(null);
                  }}
                  onDragEnd={() => setDragId(null)}
                >
                  <input
                    type="checkbox"
                    checked={enabled}
                    onChange={() => toggleWidget(w.id)}
                    style={{ accentColor: 'var(--accent)' }}
                  />
                  <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {w.label}
                  </span>
                  {w.isChart && <span className="argus-badge accent">График</span>}
                  {enabled && (
                    <div style={{ display: 'inline-flex', gap: 2 }}>
                      <button
                        type="button"
                        className="btn-icon"
                        style={{ width: 22, height: 22 }}
                        disabled={idx === 0}
                        onClick={() => moveActive(w.id, -1)}
                        title="Влево / выше"
                      >
                        ↑
                      </button>
                      <button
                        type="button"
                        className="btn-icon"
                        style={{ width: 22, height: 22 }}
                        disabled={idx === activeList.length - 1}
                        onClick={() => moveActive(w.id, 1)}
                        title="Вправо / ниже"
                      >
                        ↓
                      </button>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
};

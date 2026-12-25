import React, { useEffect, useRef, useState } from 'react';
import type { LiveTelemetry } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export type DlFilterKey = 'all' | 'active' | 'seeding' | 'done' | 'watched';

interface DownloadsControlBarProps {
  activeFilter: DlFilterKey;
  counts: Record<DlFilterKey, number>;
  selectedCount: number;
  ecoMode: boolean;
  telemetry: LiveTelemetry;
  engineLabel?: string;
  qualityFilter?: string;
  onQualityFilterChange?: (v: string) => void;
  sortMode?: string;
  onSortModeChange?: (v: string) => void;
  onSelectFilter: (f: DlFilterKey) => void;
  onToggleEco: () => void;
  onOpenAddMagnet: () => void;
  onResumeAll: () => void;
  onPauseAll: () => void;
  onOpenFolder: () => void;
  onClearWatched: () => void;
  onBulkStart: () => void;
  onBulkPause: () => void;
  onBulkVerify: () => void;
  onBulkDelete: () => void;
  onClearSelection: () => void;
  onOpenEngineSettings: () => void;
  onOpenStorageSettings: () => void;
  compact?: boolean;
}

const FILTER_CHIPS: { key: DlFilterKey; label: string }[] = [
  { key: 'all', label: 'Все' },
  { key: 'active', label: 'Активные' },
  { key: 'seeding', label: 'Раздаются' },
  { key: 'done', label: 'Готовые' },
  { key: 'watched', label: 'Просм.' },
];

export const DownloadsControlBar: React.FC<DownloadsControlBarProps> = ({
  activeFilter,
  counts,
  selectedCount,
  ecoMode,
  telemetry,
  qualityFilter = 'Все',
  onQualityFilterChange,
  onSelectFilter,
  onToggleEco,
  onOpenAddMagnet,
  onResumeAll,
  onPauseAll,
  onOpenFolder,
  onClearWatched,
  onBulkStart,
  onBulkPause,
  onBulkVerify,
  onBulkDelete,
  onClearSelection,
  onOpenEngineSettings,
  onOpenStorageSettings,
  compact = false,
}) => {
  const [queueOpen, setQueueOpen] = useState(false);
  const [filterOpen, setFilterOpen] = useState(false);
  const queueRef = useRef<HTMLDivElement | null>(null);
  const filterRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!queueOpen && !filterOpen) return;
    const onDown = (e: MouseEvent) => {
      if (queueOpen && queueRef.current && !queueRef.current.contains(e.target as Node)) setQueueOpen(false);
      if (filterOpen && filterRef.current && !filterRef.current.contains(e.target as Node)) setFilterOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setQueueOpen(false);
        setFilterOpen(false);
      }
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [queueOpen, filterOpen]);

  return (
    <div
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '6px 12px',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 6,
        flexWrap: 'wrap',
        flexShrink: 0,
      }}
    >
      {/* Left: Queue filter chips (standard) or compact popover (compact) */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
        {compact ? (
          <div ref={filterRef} style={{ position: 'relative', display: 'inline-flex', alignItems: 'center', gap: 4 }}>
            <button
              type="button"
              className={`argus-btn xs${filterOpen || activeFilter !== 'all' || qualityFilter !== 'Все' ? ' accent' : ''}`}
              onClick={() => setFilterOpen((v) => !v)}
            >
              <ArgusIcon name="filter" size={11} />
              <span>
                {activeFilter === 'all'
                  ? `Фильтры (${counts.all})`
                  : `${FILTER_CHIPS.find((c) => c.key === activeFilter)?.label || ''} (${counts[activeFilter]})`}
              </span>
              <ArgusIcon name="chevron-down" size={11} />
            </button>
            {activeFilter !== 'all' && (
              <button type="button" className="argus-btn xs" style={{ padding: '0 5px' }} onClick={() => onSelectFilter('all')} title="Сбросить фильтр">
                <ArgusIcon name="x" size={10} />
              </button>
            )}
            {filterOpen && (
              <div className="vt-ctx-menu" style={{ position: 'absolute', left: 0, top: 'calc(100% + 4px)', minWidth: 210, maxWidth: 'calc(100vw - 24px)', padding: 6, zIndex: 60 }}>
                {FILTER_CHIPS.map((c) => (
                  <button
                    key={c.key}
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => { onSelectFilter(c.key); setFilterOpen(false); }}
                  >
                    <ArgusIcon name={activeFilter === c.key ? 'check' : 'layers'} size={12} />
                    <span style={{ flex: 1 }}>{c.label}</span>
                    <span className="mono tnum" style={{ opacity: 0.7 }}>{counts[c.key]}</span>
                  </button>
                ))}
                {onQualityFilterChange && (
                  <>
                    <div className="vt-ctx-sep" />
                    <div style={{ padding: '4px 6px' }}>
                      <select
                        className="argus-inp"
                        value={qualityFilter}
                        onChange={(e) => onQualityFilterChange(e.target.value)}
                        style={{ width: '100%', height: 24, fontSize: 11, padding: '0 6px' }}
                        title="Фильтр качества"
                      >
                        <option value="Все">Качество: Все</option>
                        <option value="2160p">2160p (4K)</option>
                        <option value="1080p">1080p</option>
                        <option value="FLAC">FLAC</option>
                        <option value="Офлайн">Офлайн</option>
                      </select>
                    </div>
                  </>
                )}
              </div>
            )}
          </div>
        ) : (
          <>
            {FILTER_CHIPS.map((c) => {
              const active = activeFilter === c.key;
              return (
                <button
                  key={c.key}
                  type="button"
                  className={`argus-btn xs${active ? ' accent' : ''}`}
                  onClick={() => onSelectFilter(c.key)}
                >
                  <span>{c.label}</span>
                  <span className="mono tnum" style={{ opacity: 0.72, fontSize: 10 }}>
                    ({counts[c.key]})
                  </span>
                </button>
              );
            })}
            {onQualityFilterChange && (
              <select
                className="argus-inp"
                value={qualityFilter}
                onChange={(e) => onQualityFilterChange(e.target.value)}
                style={{ height: 24, fontSize: 11, padding: '0 6px' }}
                title="Фильтр качества"
              >
                <option value="Все">Качество: Все</option>
                <option value="2160p">2160p (4K)</option>
                <option value="1080p">1080p</option>
                <option value="FLAC">FLAC</option>
                <option value="Офлайн">Офлайн</option>
              </select>
            )}
          </>
        )}

        <button
          type="button"
          className="argus-btn xs"
          onClick={onOpenStorageSettings}
          title="Управление хранилищем"
        >
          <ArgusIcon name="hard-drive" size={11} />
          <span className="tnum" style={{ color: 'var(--emerald)' }}>
            {telemetry.free_disk_gb.toFixed(1)} ГБ
          </span>
        </button>
      </div>

      {/* Right: Bulk actions when selected, else +Magnet and Queue dropdown */}
      {selectedCount > 0 ? (
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <UiBadge tone="accent">Выбрано: {selectedCount}</UiBadge>
          <UiButton size="xs" onClick={onBulkStart}>
            <ArgusIcon name="play" size={11} /> Старт
          </UiButton>
          <UiButton size="xs" onClick={onBulkPause}>
            <ArgusIcon name="pause" size={11} /> Пауза
          </UiButton>
          <UiButton size="xs" onClick={onBulkVerify}>
            <ArgusIcon name="check-square" size={11} /> BLAKE3
          </UiButton>
          <UiButton size="xs" onClick={onBulkDelete}>
            <ArgusIcon name="trash" size={11} /> Удалить
          </UiButton>
          <UiButton size="xs" onClick={onClearSelection}>
            Снять
          </UiButton>
        </div>
      ) : (
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <UiButton variant="primary" size="xs" onClick={onOpenAddMagnet}>
            <ArgusIcon name="plus" size={11} /> Magnet / .torrent
          </UiButton>

          <div ref={queueRef} style={{ position: 'relative' }}>
            <button
              type="button"
              className={`argus-btn xs${queueOpen || ecoMode ? ' accent' : ''}`}
              onClick={() => setQueueOpen((v) => !v)}
            >
              <ArgusIcon name="sliders" size={11} />
              <span>Очередь</span>
              <ArgusIcon name="chevron-down" size={11} />
            </button>
            {queueOpen && (
              <div className="vt-ctx-menu" style={{ position: 'absolute', right: 0, top: 'calc(100% + 4px)', minWidth: 218, zIndex: 60 }}>
                <button type="button" className="vt-ctx-item" onClick={() => { onResumeAll(); setQueueOpen(false); }}>
                  <ArgusIcon name="play" size={13} /> Возобновить все
                </button>
                <button type="button" className="vt-ctx-item" onClick={() => { onPauseAll(); setQueueOpen(false); }}>
                  <ArgusIcon name="pause" size={13} /> Поставить все на паузу
                </button>
                <button type="button" className="vt-ctx-item" onClick={() => { onOpenFolder(); setQueueOpen(false); }}>
                  <ArgusIcon name="folder" size={13} /> Открыть папку загрузок
                </button>
                {counts.watched > 0 && (
                  <button type="button" className="vt-ctx-item danger" onClick={() => { onClearWatched(); setQueueOpen(false); }}>
                    <ArgusIcon name="trash" size={13} /> Очистить просм. ({counts.watched})
                  </button>
                )}
                <div className="vt-ctx-sep" />
                <button type="button" className="vt-ctx-item" onClick={() => { onToggleEco(); setQueueOpen(false); }}>
                  <ArgusIcon name={ecoMode ? 'check-square' : 'square'} size={13} />
                  <span>Эко-режим: {ecoMode ? 'Вкл' : 'Выкл'}</span>
                </button>
                <button type="button" className="vt-ctx-item" onClick={() => { onOpenEngineSettings(); setQueueOpen(false); }}>
                  <ArgusIcon name="settings" size={13} /> Настройки движка
                </button>
                <button type="button" className="vt-ctx-item" onClick={() => { onOpenStorageSettings(); setQueueOpen(false); }}>
                  <ArgusIcon name="hard-drive" size={13} /> Хранилище и очистка
                </button>
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
};

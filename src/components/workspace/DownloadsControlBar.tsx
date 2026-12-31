import React, { useEffect, useRef, useState } from 'react';
import type { LiveTelemetry } from '../../types/argus';
import {
  SYSTEM_FAVORITES_ID,
  type LocalTabPlaylist,
  type StartupPlaylistPolicy,
  type StartupPlaylistPolicyMode,
} from '../../utils/tabPlaylistsStore';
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
  onBulkOpenMove?: (anchor: { x: number; y: number }) => void;
  onBulkRemoveFromPlaylist?: () => void;
  onOpenEngineSettings: () => void;
  onOpenStorageSettings: () => void;
  compact?: boolean;
  onHideSlot?: () => void;
  playlists?: LocalTabPlaylist[];
  activePlaylistId?: string;
  totalDownloadsCount?: number;
  startupPolicy?: StartupPlaylistPolicy;
  onSelectPlaylist?: (playlistId: string) => void;
  onCreatePlaylist?: (name: string) => void;
  onRenamePlaylist?: (playlistId: string, name: string) => void;
  onDeletePlaylist?: (playlistId: string) => void;
  onChangeStartupPolicy?: (policy: StartupPlaylistPolicy) => void;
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
  onBulkOpenMove,
  onBulkRemoveFromPlaylist,
  onOpenEngineSettings,
  onOpenStorageSettings,
  compact = false,
  onHideSlot,
  playlists,
  activePlaylistId = SYSTEM_FAVORITES_ID,
  totalDownloadsCount,
  startupPolicy,
  onSelectPlaylist,
  onCreatePlaylist,
  onRenamePlaylist,
  onDeletePlaylist,
  onChangeStartupPolicy,
}) => {
  const [queueOpen, setQueueOpen] = useState(false);
  const [filterOpen, setFilterOpen] = useState(false);
  const [newPlOpen, setNewPlOpen] = useState(false);
  const [newPlDraft, setNewPlDraft] = useState('');
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const [startupOpen, setStartupOpen] = useState(false);
  const queueRef = useRef<HTMLDivElement | null>(null);
  const filterRef = useRef<HTMLDivElement | null>(null);
  const startupRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!queueOpen && !filterOpen && !startupOpen) return;
    const onDown = (e: MouseEvent) => {
      if (queueOpen && queueRef.current && !queueRef.current.contains(e.target as Node)) setQueueOpen(false);
      if (filterOpen && filterRef.current && !filterRef.current.contains(e.target as Node)) setFilterOpen(false);
      if (startupOpen && startupRef.current && !startupRef.current.contains(e.target as Node)) setStartupOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setQueueOpen(false);
        setFilterOpen(false);
        setStartupOpen(false);
      }
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [queueOpen, filterOpen, startupOpen]);

  const startupSelectValue = startupPolicy
    ? startupPolicy.mode === 'specific' && startupPolicy.specificId
      ? `specific:${startupPolicy.specificId}`
      : startupPolicy.mode
    : 'last_used';

  const handleStartupChange = (val: string) => {
    if (!onChangeStartupPolicy) return;
    if (val.startsWith('specific:')) {
      onChangeStartupPolicy({ mode: 'specific', specificId: val.slice('specific:'.length) });
    } else {
      onChangeStartupPolicy({ mode: val as StartupPlaylistPolicyMode });
    }
  };

  return (
    <div
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        display: 'flex',
        flexDirection: 'column',
        flexShrink: 0,
      }}
    >
      {playlists && onSelectPlaylist && (
        <div
          style={{
            padding: '5px 12px',
            borderBottom: '1px solid var(--border-soft)',
            display: 'flex',
            alignItems: 'center',
            gap: 5,
            flexWrap: 'wrap',
          }}
        >
          {playlists.map((pl) => {
            const active = activePlaylistId === pl.id;
            const isSystem = pl.is_system || pl.id === SYSTEM_FAVORITES_ID;
            if (renamingId === pl.id) {
              return (
                <input
                  key={pl.id}
                  type="text"
                  className="argus-inp"
                  autoFocus
                  value={renameDraft}
                  onChange={(e) => setRenameDraft(e.target.value)}
                  onBlur={() => {
                    const trimmed = renameDraft.trim();
                    if (trimmed && onRenamePlaylist) onRenamePlaylist(pl.id, trimmed);
                    setRenamingId(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      const trimmed = renameDraft.trim();
                      if (trimmed && onRenamePlaylist) onRenamePlaylist(pl.id, trimmed);
                      setRenamingId(null);
                    }
                    if (e.key === 'Escape') setRenamingId(null);
                  }}
                  style={{ height: 22, width: 130, fontSize: 11, padding: '0 6px' }}
                />
              );
            }
            return (
              <div key={pl.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
                <button
                  type="button"
                  className={`argus-btn xs${active ? ' accent' : ''}`}
                  onClick={() => onSelectPlaylist(pl.id)}
                  onDoubleClick={() => {
                    if (!isSystem && onRenamePlaylist) {
                      setRenamingId(pl.id);
                      setRenameDraft(pl.name);
                    }
                  }}
                  title={isSystem ? 'Приоритетный плейлист загрузок' : 'Двойной клик для переименования'}
                >
                  {isSystem && <ArgusIcon name="star" size={10} />}
                  <span>{pl.name}</span>
                  <span className="mono tnum" style={{ opacity: 0.72, fontSize: 10 }}>
                    ({pl.itemKeys.length})
                  </span>
                </button>
                {active && !isSystem && onDeletePlaylist && (
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ width: 18, height: 18, color: 'var(--rose)' }}
                    onClick={() => onDeletePlaylist(pl.id)}
                    title={`Удалить плейлист «${pl.name}»`}
                  >
                    <ArgusIcon name="x" size={10} />
                  </button>
                )}
              </div>
            );
          })}

          <button
            type="button"
            className={`argus-btn xs${activePlaylistId === 'all' ? ' accent' : ''}`}
            onClick={() => onSelectPlaylist('all')}
          >
            <span>Все загрузки</span>
            {typeof totalDownloadsCount === 'number' && (
              <span className="mono tnum" style={{ opacity: 0.72, fontSize: 10 }}>
                ({totalDownloadsCount})
              </span>
            )}
          </button>

          {onCreatePlaylist &&
            (newPlOpen ? (
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  const trimmed = newPlDraft.trim();
                  if (trimmed) onCreatePlaylist(trimmed);
                  setNewPlDraft('');
                  setNewPlOpen(false);
                }}
                style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}
              >
                <input
                  type="text"
                  className="argus-inp"
                  autoFocus
                  value={newPlDraft}
                  onChange={(e) => setNewPlDraft(e.target.value)}
                  placeholder="Новый плейлист…"
                  style={{ height: 22, width: 135, fontSize: 11, padding: '0 6px' }}
                />
                <button type="submit" className="argus-btn xs primary" disabled={!newPlDraft.trim()}>
                  OK
                </button>
                <button
                  type="button"
                  className="argus-btn xs"
                  onClick={() => {
                    setNewPlOpen(false);
                    setNewPlDraft('');
                  }}
                >
                  <ArgusIcon name="x" size={10} />
                </button>
              </form>
            ) : (
              <button
                type="button"
                className="argus-btn xs"
                onClick={() => setNewPlOpen(true)}
                title="Создать личный плейлист для загрузок"
              >
                <ArgusIcon name="plus" size={10} /> Плейлист
              </button>
            ))}

          {onChangeStartupPolicy && (
            <div ref={startupRef} style={{ position: 'relative', marginLeft: 'auto' }}>
              <button
                type="button"
                className={`btn-icon${startupOpen ? ' accent' : ''}`}
                style={{ width: 22, height: 22 }}
                onClick={() => setStartupOpen((v) => !v)}
                title="Что открывать по умолчанию во вкладке «Офлайн загрузки»"
              >
                <ArgusIcon name="gear" size={11} />
              </button>
              {startupOpen && (
                <div
                  className="vt-ctx-menu"
                  style={{
                    position: 'absolute',
                    right: 0,
                    top: 'calc(100% + 4px)',
                    minWidth: 235,
                    maxWidth: 'calc(100vw - 24px)',
                    padding: 8,
                    zIndex: 60,
                  }}
                >
                  <div style={{ fontSize: 10.6, color: 'var(--text-dim)', marginBottom: 5 }}>
                    Открывать при старте:
                  </div>
                  <select
                    className="argus-inp"
                    value={startupSelectValue}
                    onChange={(e) => {
                      handleStartupChange(e.target.value);
                      setStartupOpen(false);
                    }}
                    style={{ width: '100%', height: 24, fontSize: 11, padding: '0 6px' }}
                  >
                    <option value="last_used">Последний открытый (старт: ★ Избранное)</option>
                    <option value="always_favorites">Всегда «★ Избранное»</option>
                    <option value="all">Все загрузки</option>
                    {playlists.map((pl) => (
                      <option key={pl.id} value={`specific:${pl.id}`}>
                        Всегда: {pl.name}
                      </option>
                    ))}
                  </select>
                </div>
              )}
            </div>
          )}
        </div>
      )}

      <div
        style={{
          padding: '6px 12px',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 6,
          flexWrap: 'wrap',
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
        </div>

        {/* Right: Bulk actions when selected, else +Magnet and Queue dropdown */}
        {selectedCount > 0 ? (
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
            <UiBadge tone="accent">Выбрано: {selectedCount}</UiBadge>
            {onBulkOpenMove && (
              <UiButton
                size="xs"
                variant="primary"
                onClick={(e) => {
                  const rect = e.currentTarget.getBoundingClientRect();
                  onBulkOpenMove({ x: rect.left, y: rect.bottom });
                }}
                title={
                  activePlaylistId && activePlaylistId !== 'all'
                    ? 'Перенести выбранные в другой плейлист'
                    : 'Добавить выбранные в плейлист'
                }
              >
                <ArgusIcon name="refresh" size={11} />{' '}
                {activePlaylistId && activePlaylistId !== 'all' ? 'Перенести…' : 'В плейлист…'}
              </UiButton>
            )}
            {activePlaylistId && activePlaylistId !== 'all' && onBulkRemoveFromPlaylist && (
              <UiButton
                size="xs"
                onClick={onBulkRemoveFromPlaylist}
                title="Убрать выбранные из текущего плейлиста (файлы на диске сохранятся)"
              >
                <ArgusIcon name="x" size={11} /> Убрать
              </UiButton>
            )}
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
            {onHideSlot && (
              <button
                type="button"
                className="slot-hide-btn"
                onClick={onHideSlot}
                title="Скрыть панель быстрых команд"
              >
                Скрыть
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
};


import React, { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { ArgusIcon } from '../ArgusIcon';

export interface BulkPlaylistTarget {
  id: string;
  name: string;
  is_system?: boolean;
  count?: number;
}

interface BulkPlaylistMovePopoverProps {
  anchor: { x: number; y: number };
  selectedCount: number;
  playlists: BulkPlaylistTarget[];
  currentPlaylistId?: string;
  currentPlaylistName?: string;
  subtitle?: string;
  onMoveToPlaylist: (toPlaylistId: string) => Promise<void> | void;
  onCopyToPlaylist?: (toPlaylistId: string) => Promise<void> | void;
  onCreateAndMove: (name: string) => Promise<void> | void;
  onClose: () => void;
}

export const BulkPlaylistMovePopover: React.FC<BulkPlaylistMovePopoverProps> = ({
  anchor,
  selectedCount,
  playlists,
  currentPlaylistId,
  currentPlaylistName,
  subtitle,
  onMoveToPlaylist,
  onCopyToPlaylist,
  onCreateAndMove,
  onClose,
}) => {
  const ref = useRef<HTMLDivElement | null>(null);
  const [newName, setNewName] = useState('');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [onClose]);

  const hasSourcePlaylist = Boolean(
    currentPlaylistId &&
      currentPlaylistId !== 'all' &&
      currentPlaylistId !== 'Все' &&
      currentPlaylistId !== 'history' &&
      currentPlaylistId !== 'search'
  );

  const dedupedPlaylists = playlists.filter((pl, idx, arr) => {
    const key = pl.name.trim().toLowerCase();
    return arr.findIndex((p) => p.name.trim().toLowerCase() === key) === idx;
  });

  const visiblePlaylists = hasSourcePlaylist
    ? dedupedPlaylists.filter((pl) => pl.id !== currentPlaylistId)
    : dedupedPlaylists;

  const popW = Math.min(296, Math.max(220, window.innerWidth - 16));
  const left = Math.max(8, Math.min(anchor.x, window.innerWidth - popW - 8));
  const top = Math.max(8, Math.min(anchor.y + 6, window.innerHeight - 360));
  const anyBusy = Boolean(busyId) || creating;

  const handlePrimary = async (toPlId: string) => {
    if (anyBusy) return;
    setBusyId(toPlId);
    setError(null);
    try {
      await onMoveToPlaylist(toPlId);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleCopy = async (toPlId: string) => {
    if (anyBusy || !onCopyToPlaylist) return;
    setBusyId(toPlId);
    setError(null);
    try {
      await onCopyToPlaylist(toPlId);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newName.trim();
    if (!trimmed || anyBusy) return;
    setCreating(true);
    setError(null);
    try {
      await onCreateAndMove(trimmed);
      setNewName('');
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setCreating(false);
    }
  };

  const node = (
    <div
      ref={ref}
      className="vt-ctx-menu"
      style={{
        left,
        top,
        width: popW,
        maxHeight: 'min(380px, calc(100vh - 16px))',
        padding: 8,
        zIndex: 1700,
      }}
      onClick={(e) => e.stopPropagation()}
    >
      <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 6, marginBottom: 6 }}>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 11.4, fontWeight: 600, color: 'var(--text)' }}>
            {hasSourcePlaylist
              ? `Перенести выбранные (${selectedCount})`
              : `В плейлист (${selectedCount})`}
          </div>
          <div
            style={{
              fontSize: 10.2,
              color: 'var(--accent)',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            {subtitle ||
              (hasSourcePlaylist
                ? `Из «${currentPlaylistName || currentPlaylistId}» (без дублей)`
                : 'Добавить все отмеченные в плейлист')}
          </div>
        </div>
        <button
          type="button"
          className="btn-icon"
          style={{ width: 20, height: 20, flexShrink: 0 }}
          onClick={onClose}
          title="Закрыть"
        >
          <ArgusIcon name="x" size={12} />
        </button>
      </div>

      <div className="vt-ctx-sep" style={{ margin: '4px 0 6px' }} />

      <div style={{ display: 'flex', flexDirection: 'column', gap: 3, maxHeight: 220, overflowY: 'auto' }}>
        {visiblePlaylists.length === 0 ? (
          <div style={{ fontSize: 11, color: 'var(--text-dim)', padding: '6px 4px' }}>
            {hasSourcePlaylist
              ? 'Других плейлистов пока нет. Создайте новый ниже.'
              : 'Плейлистов пока нет. Создайте новый ниже.'}
          </div>
        ) : (
          visiblePlaylists.map((pl) => {
            const isBusy = busyId === pl.id;
            return (
              <div
                key={pl.id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 4,
                  padding: '2px 2px',
                  borderRadius: 4,
                }}
              >
                <button
                  type="button"
                  className="vt-ctx-item"
                  disabled={anyBusy}
                  onClick={() => void handlePrimary(pl.id)}
                  style={{
                    flex: 1,
                    minWidth: 0,
                    display: 'flex',
                    alignItems: 'center',
                    gap: 6,
                    padding: '5px 6px',
                  }}
                  title={
                    hasSourcePlaylist
                      ? `Переместить ${selectedCount} шт. в «${pl.name}» (убрать из текущего)`
                      : `Добавить ${selectedCount} шт. в «${pl.name}»`
                  }
                >
                  <ArgusIcon name={hasSourcePlaylist ? 'refresh' : 'plus'} size={12} />
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1, textAlign: 'left' }}>
                    {isBusy ? 'Перенос…' : pl.name}
                  </span>
                  {typeof pl.count === 'number' && (
                    <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-dim)' }}>
                      ({pl.count})
                    </span>
                  )}
                </button>
                {hasSourcePlaylist && onCopyToPlaylist && (
                  <button
                    type="button"
                    className="vt-act-btn"
                    style={{ width: 24, height: 24, color: 'var(--text-muted)', flexShrink: 0 }}
                    disabled={anyBusy}
                    onClick={() => void handleCopy(pl.id)}
                    title={`Только скопировать в «${pl.name}» (оставить в текущем)`}
                  >
                    <ArgusIcon name="plus" size={11} />
                  </button>
                )}
              </div>
            );
          })
        )}
      </div>

      {error && (
        <div
          style={{
            marginTop: 6,
            fontSize: 10.6,
            color: 'var(--rose)',
            background: 'rgba(251, 113, 133, 0.1)',
            padding: '4px 6px',
            borderRadius: 4,
          }}
        >
          {error}
        </div>
      )}

      <div className="vt-ctx-sep" style={{ margin: '6px 0' }} />

      <form onSubmit={handleCreate} style={{ display: 'flex', gap: 4 }}>
        <input
          type="text"
          className="argus-inp"
          value={newName}
          onChange={(e) => setNewName(e.target.value)}
          placeholder="Новый плейлист…"
          style={{ flex: 1, minWidth: 0, height: 24, fontSize: 11.2, padding: '0 7px' }}
        />
        <button
          type="submit"
          className="argus-btn xs primary"
          disabled={anyBusy || !newName.trim()}
          title={hasSourcePlaylist ? 'Создать и перенести выбранные' : 'Создать и добавить выбранные'}
        >
          {creating ? '…' : hasSourcePlaylist ? '⇄' : '+'}
        </button>
      </form>
    </div>
  );

  return typeof document !== 'undefined' ? createPortal(node, document.body) : node;
};

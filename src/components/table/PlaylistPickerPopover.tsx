import React, { useEffect, useRef, useState } from 'react';
import type { MediaRow } from '../../types/argus';
import type { PlaylistRecord } from '../../types/stage3';
import { ArgusIcon } from '../ArgusIcon';

interface PlaylistPickerPopoverProps {
  row: MediaRow;
  anchor: { x: number; y: number };
  playlists: PlaylistRecord[];
  playlistLinks: Record<string, string[]>;
  lampaPlaylistId: string;
  isInMatrix: boolean;
  mode?: 'media' | 'music' | 'local';
  subtitle?: string;
  currentPlaylistId?: string;
  currentPlaylistName?: string;
  onToggle: (playlistId: string, row: MediaRow, assigned: boolean) => Promise<void> | void;
  onMoveToPlaylist?: (fromPlaylistId: string, toPlaylistId: string, row: MediaRow) => Promise<void> | void;
  onCreateAndAdd: (name: string, row: MediaRow) => Promise<void> | void;
  onToggleLampaPlaylist: (playlistId: string) => void;
  onDeleteMusicPlaylist?: (playlistId: string) => Promise<void> | void;
  onClose: () => void;
}

export const PlaylistPickerPopover: React.FC<PlaylistPickerPopoverProps> = ({
  row,
  anchor,
  playlists,
  playlistLinks,
  lampaPlaylistId,
  isInMatrix,
  mode = 'media',
  subtitle,
  currentPlaylistId,
  currentPlaylistName,
  onToggle,
  onMoveToPlaylist,
  onCreateAndAdd,
  onToggleLampaPlaylist,
  onDeleteMusicPlaylist,
  onClose,
}) => {
  const ref = useRef<HTMLDivElement | null>(null);
  const [newName, setNewName] = useState('');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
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

  const isMusicMode = mode === 'music';
  const isLocalMode = mode === 'local';
  const itemKey = (isMusicMode ? row.id || row.infohash : row.infohash || row.id || '').trim().toLowerCase();
  const dedupedPlaylists = playlists.filter((pl, idx, arr) => {
    const key = pl.name.trim().toLowerCase();
    return arr.findIndex((p) => p.name.trim().toLowerCase() === key) === idx;
  });

  const left = Math.max(8, Math.min(anchor.x, window.innerWidth - 292));
  const top = Math.max(8, Math.min(anchor.y + 6, window.innerHeight - 360));

  const handleToggle = async (plId: string, nextVal: boolean) => {
    setBusyId(plId);
    setError(null);
    try {
      await onToggle(plId, row, nextVal);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleMove = async (toPlId: string) => {
    if (!currentPlaylistId || !onMoveToPlaylist) return;
    setBusyId(toPlId);
    setError(null);
    try {
      await onMoveToPlaylist(currentPlaylistId, toPlId, row);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleDeleteMusic = async (plId: string, plName: string) => {
    if (!onDeleteMusicPlaylist) return;
    if (!window.confirm(`Удалить плейлист «${plName}»?`)) return;
    setBusyId(plId);
    setError(null);
    try {
      await onDeleteMusicPlaylist(plId);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newName.trim();
    if (!trimmed) return;
    setCreating(true);
    setError(null);
    try {
      await onCreateAndAdd(trimmed, row);
      setNewName('');
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setCreating(false);
    }
  };

  return (
    <div
      ref={ref}
      className="vt-ctx-menu"
      style={{ left, top, width: 'min(286px, calc(100vw - 16px))', padding: 8 }}
      onClick={(e) => e.stopPropagation()}
    >
      <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 6, marginBottom: 6 }}>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 11, fontWeight: 600, color: 'var(--text)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {row.title}
          </div>
          <div style={{ fontSize: 10, color: isMusicMode || isLocalMode ? 'var(--accent)' : isInMatrix ? 'var(--emerald)' : 'var(--amber)' }}>
            {subtitle
              ? subtitle
              : isMusicMode
                ? 'Только музыка · SQLite (без MatriX)'
                : isLocalMode
                  ? 'Личные плейлисты вкладки'
                  : isInMatrix
                    ? 'В MatriX · сохранится в SQLite'
                    : 'Добавится в MatriX + SQLite'}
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
        {dedupedPlaylists.length === 0 ? (
          <div style={{ fontSize: 11, color: 'var(--text-dim)', padding: '6px 4px' }}>
            {isMusicMode ? 'Музыкальных плейлистов пока нет. Создайте ниже.' : 'Плейлистов пока нет. Создайте ниже.'}
          </div>
        ) : (
          dedupedPlaylists.map((pl) => {
            const members = playlistLinks[pl.id] || [];
            const checked = Boolean(itemKey && members.some((h) => h.toLowerCase() === itemKey));
            const isLampa = lampaPlaylistId === pl.id;
            const isBusy = busyId === pl.id;
            const isSys = Boolean(pl.is_system || pl.id === 'favorites' || pl.id === 'mpl-favorites');
            const canMoveHere = Boolean(
              currentPlaylistId &&
                currentPlaylistId !== 'all' &&
                currentPlaylistId !== 'Все' &&
                onMoveToPlaylist &&
                pl.id !== currentPlaylistId &&
                itemKey
            );
            return (
              <div
                key={pl.id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 5,
                  padding: '4px 6px',
                  borderRadius: 4,
                  background: checked ? 'rgba(var(--accent-rgb), 0.1)' : 'transparent',
                }}
              >
                <label
                  style={{
                    flex: 1,
                    minWidth: 0,
                    display: 'flex',
                    alignItems: 'center',
                    gap: 6,
                    cursor: isBusy ? 'wait' : 'pointer',
                    fontSize: 11.6,
                    color: 'var(--text)',
                  }}
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    disabled={isBusy || !itemKey}
                    onChange={(e) => void handleToggle(pl.id, e.target.checked)}
                    style={{ accentColor: 'var(--accent)', cursor: isBusy ? 'wait' : 'pointer' }}
                  />
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {pl.name}
                  </span>
                  <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-dim)' }}>
                    ({members.length})
                  </span>
                </label>
                {canMoveHere && (
                  <button
                    type="button"
                    className="vt-act-btn"
                    style={{ width: 22, height: 22, color: 'var(--accent)' }}
                    disabled={isBusy}
                    onClick={() => void handleMove(pl.id)}
                    title={`Переместить сюда (убрать из «${currentPlaylistName || currentPlaylistId}»)`}
                  >
                    <ArgusIcon name="refresh" size={11} />
                  </button>
                )}
                {!isMusicMode && !isLocalMode ? (
                  <button
                    type="button"
                    className={`vt-act-btn${isLampa ? ' active' : ''}`}
                    style={{
                      width: 24,
                      height: 22,
                      color: isLampa ? 'var(--accent)' : 'var(--text-dim)',
                      background: isLampa ? 'rgba(var(--accent-rgb), 0.16)' : undefined,
                    }}
                    onClick={() => onToggleLampaPlaylist(pl.id)}
                    title={isLampa ? 'Активен в Lampa ТВ (нажмите, чтобы отдавать все раздачи)' : 'Отправлять этот плейлист в Lampa ТВ'}
                  >
                    <ArgusIcon name="tv" size={12} />
                  </button>
                ) : onDeleteMusicPlaylist && !isSys ? (
                  <button
                    type="button"
                    className="vt-act-btn"
                    style={{ width: 22, height: 22, color: 'var(--text-dim)' }}
                    disabled={isBusy}
                    onClick={() => void handleDeleteMusic(pl.id, pl.name)}
                    title={`Удалить «${pl.name}»`}
                  >
                    <ArgusIcon name="trash" size={11} />
                  </button>
                ) : null}
              </div>
            );
          })
        )}
      </div>

      {error && (
        <div style={{ fontSize: 10.6, color: 'var(--rose)', background: 'rgba(251, 113, 133, 0.1)', borderRadius: 4, padding: '4px 6px', marginTop: 6 }}>
          {error}
        </div>
      )}

      <div className="vt-ctx-sep" style={{ margin: '6px 0' }} />

      <form onSubmit={(e) => void handleCreate(e)} style={{ display: 'flex', gap: 4 }}>
        <input
          type="text"
          className="argus-inp"
          value={newName}
          onChange={(e) => setNewName(e.target.value)}
          placeholder={isMusicMode ? 'Новый муз. плейлист…' : 'Новый плейлист…'}
          style={{ flex: 1, minWidth: 0, height: 24, fontSize: 11 }}
        />
        <button
          type="submit"
          className="argus-btn xs primary"
          disabled={creating || !newName.trim() || !itemKey}
          title={isMusicMode ? 'Создать муз. плейлист и добавить трек' : 'Создать плейлист и добавить раздачу'}
        >
          <ArgusIcon name="plus" size={11} />
        </button>
      </form>
    </div>
  );
};

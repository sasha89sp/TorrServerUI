import React, { useState } from 'react';
import type { PlaylistRecord } from '../../types/stage3';
import {
  SYSTEM_FAVORITES_ID,
  getStartupPlaylistPolicy,
  setStartupPlaylistPolicy,
  type StartupPlaylistPolicy,
  type StartupPlaylistPolicyMode,
} from '../../utils/tabPlaylistsStore';
import { ArgusIcon } from '../ArgusIcon';

interface PlaylistsManagerModalProps {
  playlists: PlaylistRecord[];
  musicPlaylistsCount: number;
  onCreate: (name: string) => Promise<void>;
  onRename: (id: string, name: string) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
  onReorder: (ids: string[]) => Promise<void>;
  onSetSortMode: (id: string, sortMode: string) => Promise<void>;
  onImportSlintDb: () => Promise<void>;
  onExportJson: () => Promise<void>;
  onImportJson: () => Promise<void>;
  onExportM3uAll: () => Promise<void>;
  onClose: () => void;
  lampaPlaylistId?: string;
  onSetLampaPlaylist?: (id: string) => Promise<void> | void;
  dbStatus?: { inMemory: boolean; error: string | null; path: string };
}

export const PlaylistsManagerModal: React.FC<PlaylistsManagerModalProps> = ({
  playlists,
  musicPlaylistsCount,
  onCreate,
  onRename,
  onDelete,
  onReorder,
  onSetSortMode,
  onImportSlintDb,
  onExportJson,
  onImportJson,
  onExportM3uAll,
  onClose,
  lampaPlaylistId = '',
  onSetLampaPlaylist,
  dbStatus,
}) => {
  const [newName, setNewName] = useState('');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState('');
  const [dragId, setDragId] = useState<string | null>(null);
  const [overId, setOverId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [startupPolicy, setStartupPolicyState] = useState<StartupPlaylistPolicy>(() =>
    getStartupPlaylistPolicy('releases')
  );

  const startupSelectValue =
    startupPolicy.mode === 'specific' && startupPolicy.specificId
      ? `specific:${startupPolicy.specificId}`
      : startupPolicy.mode;

  const handleStartupPolicyChange = (val: string) => {
    let next: StartupPlaylistPolicy;
    if (val.startsWith('specific:')) {
      next = { mode: 'specific', specificId: val.slice('specific:'.length) };
    } else {
      next = { mode: val as StartupPlaylistPolicyMode };
    }
    setStartupPolicyState(next);
    setStartupPlaylistPolicy(next, 'releases');
  };

  const runSafe = async (fn: () => Promise<void>) => {
    setError(null);
    try {
      await fn();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newName.trim();
    if (!trimmed) return;
    setBusy(true);
    setError(null);
    try {
      await onCreate(trimmed);
      setNewName('');
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const commitRename = async (id: string) => {
    const trimmed = editDraft.trim();
    setEditingId(null);
    if (!trimmed) return;
    await runSafe(() => onRename(id, trimmed));
  };

  const handleDrop = async (targetId: string) => {
    const fromId = dragId;
    setDragId(null);
    setOverId(null);
    if (!fromId || fromId === targetId) return;
    const ids = playlists.map((p) => p.id);
    const fromIdx = ids.indexOf(fromId);
    const toIdx = ids.indexOf(targetId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [moved] = ids.splice(fromIdx, 1);
    ids.splice(toIdx, 0, moved);
    await runSafe(() => onReorder(ids));
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="zone-modal" style={{ width: 'min(620px, 100%)' }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="layers" size={15} />
            <strong style={{ fontSize: 13 }}>Плейлисты (SQLite · совместимо со Slint)</strong>
          </div>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={14} />
          </button>
        </div>

        <div className="modal-body">
          {dbStatus?.inMemory && (
            <div style={{ fontSize: 11.4, color: 'var(--rose)', background: 'rgba(251, 113, 133, 0.14)', border: '1px solid rgba(251, 113, 133, 0.42)', padding: '8px 10px', borderRadius: 6, lineHeight: 1.4 }}>
              <strong>SQLite работает в памяти — плейлисты НЕ сохранятся после закрытия!</strong>
              {dbStatus.error && <div style={{ marginTop: 3, fontSize: 10.6, opacity: 0.9 }}>{dbStatus.error}</div>}
              {dbStatus.path && <div style={{ marginTop: 2, fontSize: 10.4, opacity: 0.8 }}>Файл БД: {dbStatus.path}</div>}
            </div>
          )}
          {!dbStatus?.inMemory && dbStatus?.path && (
            <div style={{ fontSize: 10.6, color: 'var(--text-dim)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={dbStatus.path}>
              БД: {dbStatus.path}
            </div>
          )}
          {/* Import / Export bar */}
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, padding: '8px 10px', borderRadius: 6, background: 'var(--bg-input)', border: '1px solid var(--border-soft)' }}>
            <button type="button" className="argus-btn xs primary" onClick={() => void onImportSlintDb()}>
              <ArgusIcon name="download" size={11} /> Импорт из Slint (app_data.db)
            </button>
            <button type="button" className="argus-btn xs" onClick={() => void onImportJson()}>
              Импорт JSON
            </button>
            <button type="button" className="argus-btn xs" onClick={() => void onExportJson()}>
              Экспорт JSON
            </button>
            <button type="button" className="argus-btn xs" onClick={() => void onExportM3uAll()}>
              Экспорт M3U
            </button>
            {musicPlaylistsCount > 0 && (
              <span style={{ marginLeft: 'auto', fontSize: 10.6, color: 'var(--text-dim)', alignSelf: 'center' }}>
                Муз. плейлистов в БД: {musicPlaylistsCount}
              </span>
            )}
          </div>

          {/* Startup playlist policy */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 8,
              flexWrap: 'wrap',
              padding: '7px 10px',
              borderRadius: 6,
              background: 'var(--bg-input)',
              border: '1px solid var(--border-soft)',
            }}
          >
            <span style={{ fontSize: 11.4, color: 'var(--text-muted)' }}>
              При открытии вкладки «Фильмы» открывать:
            </span>
            <select
              className="argus-inp"
              value={startupSelectValue}
              onChange={(e) => handleStartupPolicyChange(e.target.value)}
              style={{ height: 26, fontSize: 11.2, padding: '0 8px', minWidth: 210, maxWidth: '100%' }}
              title="Какой плейлист открывать при запуске или переходе во вкладку «Фильмы»"
            >
              <option value="last_used">Последний открытый (старт: ★ Избранное)</option>
              <option value="always_favorites">Всегда «★ Избранное»</option>
              <option value="all">Все раздачи (без фильтра)</option>
              {playlists.map((pl) => (
                <option key={pl.id} value={`specific:${pl.id}`}>
                  Всегда: {pl.name}
                </option>
              ))}
            </select>
          </div>

          {/* Create form */}
          <form onSubmit={handleCreate} style={{ display: 'flex', gap: 6 }}>
            <input
              type="text"
              className="argus-inp"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              placeholder="Название нового плейлиста…"
              style={{ flex: 1 }}
            />
            <button type="submit" className="argus-btn primary" disabled={busy || !newName.trim()}>
              <ArgusIcon name="plus" size={12} /> Создать
            </button>
          </form>

          {error && (
            <div style={{ fontSize: 11.2, color: 'var(--rose)', background: 'rgba(251, 113, 133, 0.1)', border: '1px solid rgba(251, 113, 133, 0.3)', padding: '6px 9px', borderRadius: 4 }}>
              {error}
            </div>
          )}

          {/* Draggable playlist rows */}
          <div style={{ fontSize: 10.8, color: 'var(--text-dim)' }}>
            Перетаскивайте строки мышью, чтобы изменить порядок плейлистов.
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            {playlists.map((pl) => (
              <div
                key={pl.id}
                draggable
                className={`dnd-row${dragId === pl.id ? ' dragging' : ''}${overId === pl.id && dragId !== pl.id ? ' drag-over' : ''}`}
                onDragStart={(e) => {
                  setDragId(pl.id);
                  e.dataTransfer.effectAllowed = 'move';
                  e.dataTransfer.setData('text/plain', pl.id);
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  e.dataTransfer.dropEffect = 'move';
                  if (overId !== pl.id) setOverId(pl.id);
                }}
                onDragLeave={() => {
                  if (overId === pl.id) setOverId(null);
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  void handleDrop(pl.id);
                }}
                onDragEnd={() => {
                  setDragId(null);
                  setOverId(null);
                }}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  padding: '6px 9px',
                  borderRadius: 5,
                  background: 'var(--bg-surface)',
                  border: '1px solid var(--border-soft)',
                }}
              >
                <span className="dnd-grip" title="Перетащить для изменения порядка">
                  <ArgusIcon name="grip" size={13} />
                </span>

                {editingId === pl.id ? (
                  <input
                    type="text"
                    className="argus-inp"
                    autoFocus
                    value={editDraft}
                    onChange={(e) => setEditDraft(e.target.value)}
                    onBlur={() => void commitRename(pl.id)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') void commitRename(pl.id);
                      if (e.key === 'Escape') setEditingId(null);
                    }}
                    style={{ flex: 1, height: 24 }}
                  />
                ) : (
                  <div style={{ flex: 1, minWidth: 0, display: 'flex', alignItems: 'center', gap: 6 }}>
                    <span style={{ fontWeight: 500, fontSize: 12.2, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {pl.name}
                    </span>
                    <span className="mono tnum" style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>
                      ({pl.count})
                    </span>
                    {pl.is_system && (
                      <span style={{ fontSize: 9.8, color: 'var(--accent)', opacity: 0.8 }}>системн.</span>
                    )}
                    {lampaPlaylistId === pl.id && (
                      <span
                        style={{
                          fontSize: 9.8,
                          color: 'var(--accent)',
                          background: 'rgba(var(--accent-rgb), 0.14)',
                          border: '1px solid rgba(var(--accent-rgb), 0.35)',
                          borderRadius: 999,
                          padding: '0 6px',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        Lampa ТВ
                      </span>
                    )}
                  </div>
                )}

                {onSetLampaPlaylist && (
                  <button
                    type="button"
                    className={`btn-icon${lampaPlaylistId === pl.id ? ' accent' : ''}`}
                    style={{
                      width: 24,
                      height: 22,
                      color: lampaPlaylistId === pl.id ? 'var(--accent)' : 'var(--text-dim)',
                      background: lampaPlaylistId === pl.id ? 'rgba(var(--accent-rgb), 0.14)' : undefined,
                    }}
                    onClick={() => void onSetLampaPlaylist(pl.id)}
                    title={
                      lampaPlaylistId === pl.id
                        ? 'Активный плейлист Lampa ТВ (нажмите, чтобы отдавать все раздачи)'
                        : 'Отправлять этот плейлист в Lampa ТВ'
                    }
                  >
                    <ArgusIcon name="tv" size={12} />
                  </button>
                )}

                <select
                  className="argus-inp"
                  value={pl.sort_mode}
                  onChange={(e) => void runSafe(() => onSetSortMode(pl.id, e.target.value))}
                  style={{ height: 24, fontSize: 10.8, padding: '0 6px' }}
                  title="Сортировка внутри плейлиста"
                >
                  <option value="new">Новые</option>
                  <option value="manual">Ручной</option>
                  <option value="name">Название</option>
                  <option value="seeds">Сиды</option>
                  <option value="size">Размер</option>
                  <option value="kp">КП</option>
                </select>

                {pl.id !== SYSTEM_FAVORITES_ID && (
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ width: 22, height: 22 }}
                    onClick={() => {
                      setEditingId(pl.id);
                      setEditDraft(pl.name);
                    }}
                    title="Переименовать"
                  >
                    <ArgusIcon name="edit" size={11} />
                  </button>
                )}
                {!pl.is_system && (
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ width: 22, height: 22, color: 'var(--rose)' }}
                    onClick={() => void runSafe(() => onDelete(pl.id))}
                    title="Удалить плейлист"
                  >
                    <ArgusIcon name="trash" size={11} />
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
};

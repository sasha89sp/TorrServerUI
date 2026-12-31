import React, { useState } from 'react';
import type { PlaylistFolder, PlaylistTreeState } from '../../utils/playlistFoldersStore';
import { ArgusIcon } from '../ArgusIcon';

export interface UnifiedPlaylistNode {
  id: string;
  name: string;
  count: number;
  isSystem: boolean;
  isProtectedDelete: boolean;
  sortMode?: string;
  isLampa?: boolean;
}

export type SelectedTreeTarget =
  | { kind: 'all' }
  | { kind: 'folder'; id: string }
  | { kind: 'playlist'; id: string };

interface PlaylistTreeSidebarProps {
  playlists: UnifiedPlaylistNode[];
  totalAllCount: number;
  tree: PlaylistTreeState;
  selected: SelectedTreeTarget;
  showLampaControls: boolean;
  onSelect: (target: SelectedTreeTarget) => void;
  onCreatePlaylist: (name: string, folderId: string | null) => Promise<void> | void;
  onRenamePlaylist: (id: string, name: string) => Promise<void> | void;
  onDeletePlaylist: (id: string) => Promise<void> | void;
  onSetPlaylistSort?: (id: string, mode: string) => Promise<void> | void;
  onToggleLampa?: (id: string) => Promise<void> | void;
  onReorderPlaylists?: (ids: string[]) => Promise<void> | void;
  onCreateFolder: (name: string, parentId: string | null) => void;
  onRenameFolder: (id: string, name: string) => void;
  onDeleteFolder: (id: string) => void;
  onToggleFolderCollapsed: (id: string) => void;
  onMovePlaylistToFolder: (playlistId: string, folderId: string | null) => void;
  onMoveFolderToFolder: (folderId: string, newParentId: string | null) => void;
  onDropItemsOnPlaylist: (playlistId: string, itemIds: string[], copyOnly: boolean) => Promise<void> | void;
}

export const PlaylistTreeSidebar: React.FC<PlaylistTreeSidebarProps> = ({
  playlists,
  totalAllCount,
  tree,
  selected,
  showLampaControls,
  onSelect,
  onCreatePlaylist,
  onRenamePlaylist,
  onDeletePlaylist,
  onSetPlaylistSort,
  onToggleLampa,
  onReorderPlaylists,
  onCreateFolder,
  onRenameFolder,
  onDeleteFolder,
  onToggleFolderCollapsed,
  onMovePlaylistToFolder,
  onMoveFolderToFolder,
  onDropItemsOnPlaylist,
}) => {
  const [newMode, setNewMode] = useState<'none' | 'playlist' | 'folder'>('none');
  const [newDraft, setNewDraft] = useState('');
  const [editingKey, setEditingKey] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState('');
  const [dragOverKey, setDragOverKey] = useState<string | null>(null);

  const activeFolderId: string | null =
    selected.kind === 'folder'
      ? selected.id
      : selected.kind === 'playlist'
        ? tree.playlistParent[selected.id] || null
        : null;

  const submitNew = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newDraft.trim();
    if (!trimmed) return;
    if (newMode === 'folder') {
      onCreateFolder(trimmed, activeFolderId);
    } else if (newMode === 'playlist') {
      await onCreatePlaylist(trimmed, activeFolderId);
    }
    setNewDraft('');
    setNewMode('none');
  };

  const handleDropOnFolder = (e: React.DragEvent, targetFolderId: string | null) => {
    e.preventDefault();
    setDragOverKey(null);
    const kind = e.dataTransfer.getData('application/x-asrx-kind');
    const id = e.dataTransfer.getData('text/plain');
    if (!id) return;
    if (kind === 'playlist') {
      onMovePlaylistToFolder(id, targetFolderId);
    } else if (kind === 'folder' && id !== targetFolderId) {
      onMoveFolderToFolder(id, targetFolderId);
    }
  };

  const handleDropOnPlaylist = (e: React.DragEvent, targetPlId: string) => {
    e.preventDefault();
    setDragOverKey(null);
    const kind = e.dataTransfer.getData('application/x-asrx-kind');
    const payload = e.dataTransfer.getData('text/plain');
    if (kind === 'items') {
      try {
        const ids = JSON.parse(payload) as string[];
        if (Array.isArray(ids) && ids.length > 0) {
          void onDropItemsOnPlaylist(targetPlId, ids, e.ctrlKey || e.metaKey || e.altKey);
        }
      } catch {
        // ignore invalid payload
      }
      return;
    }
    if (kind === 'playlist' && payload && payload !== targetPlId && onReorderPlaylists) {
      const ids = playlists.map((p) => p.id);
      const fromIdx = ids.indexOf(payload);
      const toIdx = ids.indexOf(targetPlId);
      if (fromIdx >= 0 && toIdx >= 0) {
        const [moved] = ids.splice(fromIdx, 1);
        ids.splice(toIdx, 0, moved);
        void onReorderPlaylists(ids);
      }
    }
  };

  const renderPlaylistRow = (pl: UnifiedPlaylistNode, depth: number) => {
    const isSel = selected.kind === 'playlist' && selected.id === pl.id;
    const isOver = dragOverKey === `pl:${pl.id}`;
    const isEditing = editingKey === `pl:${pl.id}`;
    return (
      <div
        key={pl.id}
        draggable={!isEditing}
        onDragStart={(e) => {
          e.dataTransfer.setData('application/x-asrx-kind', 'playlist');
          e.dataTransfer.setData('text/plain', pl.id);
          e.dataTransfer.effectAllowed = 'move';
        }}
        onDragOver={(e) => {
          e.preventDefault();
          setDragOverKey(`pl:${pl.id}`);
        }}
        onDragLeave={() => {
          if (dragOverKey === `pl:${pl.id}`) setDragOverKey(null);
        }}
        onDrop={(e) => handleDropOnPlaylist(e, pl.id)}
        onClick={() => onSelect({ kind: 'playlist', id: pl.id })}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 5,
          padding: `5px 6px 5px ${8 + depth * 14}px`,
          borderRadius: 5,
          cursor: 'pointer',
          background: isOver
            ? 'rgba(var(--accent-rgb), 0.24)'
            : isSel
              ? 'rgba(var(--accent-rgb), 0.14)'
              : 'transparent',
          outline: isOver ? '1px solid var(--accent)' : isSel ? '1px solid rgba(var(--accent-rgb), 0.4)' : 'none',
          fontSize: 11.8,
        }}
      >
        <ArgusIcon name={pl.name.startsWith('★') ? 'star' : 'layers'} size={12} />
        {isEditing ? (
          <input
            type="text"
            className="argus-inp"
            autoFocus
            value={editDraft}
            onClick={(e) => e.stopPropagation()}
            onChange={(e) => setEditDraft(e.target.value)}
            onBlur={() => {
              const t = editDraft.trim();
              setEditingKey(null);
              if (t && t !== pl.name) void onRenamePlaylist(pl.id, t);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                const t = editDraft.trim();
                setEditingKey(null);
                if (t && t !== pl.name) void onRenamePlaylist(pl.id, t);
              } else if (e.key === 'Escape') {
                setEditingKey(null);
              }
            }}
            style={{ flex: 1, minWidth: 0, height: 22, fontSize: 11.5, padding: '0 6px' }}
          />
        ) : (
          <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontWeight: isSel ? 600 : 400 }}>
            {pl.name}
          </span>
        )}
        <span className="mono tnum" style={{ fontSize: 10.2, color: 'var(--text-dim)', flexShrink: 0 }}>
          {pl.count}
        </span>
        {showLampaControls && onToggleLampa && (
          <button
            type="button"
            className={`btn-icon${pl.isLampa ? ' active' : ''}`}
            style={{ width: 20, height: 20, color: pl.isLampa ? 'var(--accent)' : undefined }}
            title={pl.isLampa ? 'Отправляется в Lampa TV (снять)' : 'Сделать активным для Lampa TV'}
            onClick={(e) => {
              e.stopPropagation();
              void onToggleLampa(pl.id);
            }}
          >
            <ArgusIcon name="tv" size={11} />
          </button>
        )}
        {!isEditing && !pl.name.startsWith('★') && (
          <button
            type="button"
            className="btn-icon"
            style={{ width: 20, height: 20 }}
            title="Переименовать"
            onClick={(e) => {
              e.stopPropagation();
              setEditingKey(`pl:${pl.id}`);
              setEditDraft(pl.name);
            }}
          >
            <ArgusIcon name="edit" size={10} />
          </button>
        )}
        {!pl.isProtectedDelete && (
          <button
            type="button"
            className="btn-icon"
            style={{ width: 20, height: 20, color: 'var(--rose)' }}
            title="Удалить плейлист"
            onClick={(e) => {
              e.stopPropagation();
              if (window.confirm(`Удалить плейлист «${pl.name}»?`)) void onDeletePlaylist(pl.id);
            }}
          >
            <ArgusIcon name="trash" size={10} />
          </button>
        )}
        {showLampaControls && onSetPlaylistSort && isSel && (
          <select
            className="argus-inp"
            value={pl.sortMode || 'new'}
            onClick={(e) => e.stopPropagation()}
            onChange={(e) => void onSetPlaylistSort(pl.id, e.target.value)}
            title="Сортировка по умолчанию для Lampa TV"
            style={{ height: 20, fontSize: 10, padding: '0 3px', maxWidth: 66 }}
          >
            <option value="new">Новые</option>
            <option value="name">Имя</option>
            <option value="seeds">Сиды</option>
            <option value="size">Размер</option>
            <option value="kp">КП</option>
            <option value="manual">Ручной</option>
          </select>
        )}
      </div>
    );
  };

  const renderBranch = (parentId: string | null, depth: number): React.ReactNode => {
    const childFolders: PlaylistFolder[] = tree.folders
      .filter((f) => f.parentId === parentId)
      .sort((a, b) => a.order - b.order || a.name.localeCompare(b.name, 'ru'));
    const childPlaylists = playlists.filter((p) => {
      const pid = tree.playlistParent[p.id] || null;
      if (parentId === null) {
        return !pid || !tree.folders.some((f) => f.id === pid);
      }
      return pid === parentId;
    });

    return (
      <>
        {childFolders.map((fld) => {
          const isSel = selected.kind === 'folder' && selected.id === fld.id;
          const isOver = dragOverKey === `fld:${fld.id}`;
          const isEditing = editingKey === `fld:${fld.id}`;
          return (
            <React.Fragment key={fld.id}>
              <div
                draggable={!isEditing}
                onDragStart={(e) => {
                  e.dataTransfer.setData('application/x-asrx-kind', 'folder');
                  e.dataTransfer.setData('text/plain', fld.id);
                  e.dataTransfer.effectAllowed = 'move';
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  setDragOverKey(`fld:${fld.id}`);
                }}
                onDragLeave={() => {
                  if (dragOverKey === `fld:${fld.id}`) setDragOverKey(null);
                }}
                onDrop={(e) => handleDropOnFolder(e, fld.id)}
                onClick={() => onSelect({ kind: 'folder', id: fld.id })}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 4,
                  padding: `5px 6px 5px ${6 + depth * 14}px`,
                  borderRadius: 5,
                  cursor: 'pointer',
                  background: isOver
                    ? 'rgba(var(--accent-rgb), 0.24)'
                    : isSel
                      ? 'rgba(var(--accent-rgb), 0.14)'
                      : 'transparent',
                  outline: isOver ? '1px solid var(--accent)' : 'none',
                  fontSize: 11.8,
                }}
              >
                <button
                  type="button"
                  className="btn-icon"
                  style={{ width: 18, height: 18 }}
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleFolderCollapsed(fld.id);
                  }}
                  aria-label={fld.collapsed ? 'Развернуть папку' : 'Свернуть папку'}
                >
                  <ArgusIcon name={fld.collapsed ? 'chevron-right' : 'chevron-down'} size={11} />
                </button>
                <ArgusIcon name="folder" size={12} />
                {isEditing ? (
                  <input
                    type="text"
                    className="argus-inp"
                    autoFocus
                    value={editDraft}
                    onClick={(e) => e.stopPropagation()}
                    onChange={(e) => setEditDraft(e.target.value)}
                    onBlur={() => {
                      const t = editDraft.trim();
                      setEditingKey(null);
                      if (t && t !== fld.name) onRenameFolder(fld.id, t);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        const t = editDraft.trim();
                        setEditingKey(null);
                        if (t && t !== fld.name) onRenameFolder(fld.id, t);
                      } else if (e.key === 'Escape') {
                        setEditingKey(null);
                      }
                    }}
                    style={{ flex: 1, minWidth: 0, height: 22, fontSize: 11.5, padding: '0 6px' }}
                  />
                ) : (
                  <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontWeight: 500 }}>
                    {fld.name}
                  </span>
                )}
                {!isEditing && (
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ width: 20, height: 20 }}
                    title="Переименовать папку"
                    onClick={(e) => {
                      e.stopPropagation();
                      setEditingKey(`fld:${fld.id}`);
                      setEditDraft(fld.name);
                    }}
                  >
                    <ArgusIcon name="edit" size={10} />
                  </button>
                )}
                <button
                  type="button"
                  className="btn-icon"
                  style={{ width: 20, height: 20, color: 'var(--rose)' }}
                  title="Удалить папку (плейлисты поднимутся выше)"
                  onClick={(e) => {
                    e.stopPropagation();
                    onDeleteFolder(fld.id);
                  }}
                >
                  <ArgusIcon name="trash" size={10} />
                </button>
              </div>
              {!fld.collapsed && renderBranch(fld.id, depth + 1)}
            </React.Fragment>
          );
        })}
        {childPlaylists.map((pl) => renderPlaylistRow(pl, depth))}
      </>
    );
  };

  return (
    <aside
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
        minWidth: 0,
        background: 'var(--card-subtle-bg)',
        border: '1px solid var(--border-soft)',
        borderRadius: 6,
        padding: 8,
      }}
    >
      <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
        <button
          type="button"
          className="argus-btn xs primary"
          onClick={() => {
            setNewMode(newMode === 'playlist' ? 'none' : 'playlist');
            setNewDraft('');
          }}
        >
          <ArgusIcon name="plus" size={11} />
          <span>Плейлист</span>
        </button>
        <button
          type="button"
          className="argus-btn xs"
          onClick={() => {
            setNewMode(newMode === 'folder' ? 'none' : 'folder');
            setNewDraft('');
          }}
          title="Создать папку (внутри текущей выделенной папки)"
        >
          <ArgusIcon name="folder" size={11} />
          <span>+ Папка</span>
        </button>
      </div>

      {newMode !== 'none' && (
        <form onSubmit={(e) => void submitNew(e)} style={{ display: 'flex', gap: 4 }}>
          <input
            type="text"
            className="argus-inp"
            autoFocus
            value={newDraft}
            onChange={(e) => setNewDraft(e.target.value)}
            placeholder={newMode === 'folder' ? 'Название папки…' : 'Название плейлиста…'}
            style={{ flex: 1, minWidth: 0, height: 24, fontSize: 11.2, padding: '0 6px' }}
          />
          <button type="submit" className="argus-btn xs primary">ОК</button>
        </form>
      )}

      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragOverKey('root');
        }}
        onDragLeave={() => {
          if (dragOverKey === 'root') setDragOverKey(null);
        }}
        onDrop={(e) => handleDropOnFolder(e, null)}
        onClick={() => onSelect({ kind: 'all' })}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          padding: '5px 8px',
          borderRadius: 5,
          cursor: 'pointer',
          background:
            dragOverKey === 'root'
              ? 'rgba(var(--accent-rgb), 0.2)'
              : selected.kind === 'all'
                ? 'rgba(var(--accent-rgb), 0.14)'
                : 'transparent',
          outline: dragOverKey === 'root' ? '1px dashed var(--accent)' : 'none',
          fontSize: 11.8,
          fontWeight: selected.kind === 'all' ? 600 : 400,
        }}
        title="Показать все записи коллекции (бросьте папку или плейлист, чтобы вынести в корень)"
      >
        <ArgusIcon name="database" size={12} />
        <span style={{ flex: 1 }}>Все записи</span>
        <span className="mono tnum" style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>
          {totalAllCount}
        </span>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 1, maxHeight: 420, overflowY: 'auto' }}>
        {renderBranch(null, 0)}
      </div>

      <div style={{ fontSize: 10.2, color: 'var(--text-dim)', lineHeight: 1.35, paddingTop: 4, borderTop: '1px solid var(--border-soft)' }}>
        Перетаскивайте плейлисты в папки, а записи — прямо на плейлист слева (Ctrl/Alt — копировать).
      </div>
    </aside>
  );
};

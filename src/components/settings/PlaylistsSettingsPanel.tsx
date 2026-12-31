import React, { useEffect, useMemo, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
import { tauriBridge } from '../../api/tauriBridge';
import type { MediaRow } from '../../types/argus';
import type { MusicPlaylistRecord, PlaylistRecord } from '../../types/stage3';
import { logUiAction } from '../../utils/activityLogger';
import {
  PLAYLIST_FOLDERS_CHANGED_EVENT,
  assignPlaylistToFolder,
  collectSubtreeFolderIds,
  createPlaylistFolder,
  deletePlaylistFolder,
  formatFolderBreadcrumb,
  loadPlaylistTree,
  movePlaylistFolder,
  renamePlaylistFolder,
  togglePlaylistFolderCollapsed,
  type PlaylistTreeState,
} from '../../utils/playlistFoldersStore';
import {
  SYSTEM_FAVORITES_ID,
  SYSTEM_MUSIC_FAVORITES_ID,
  TAB_PLAYLISTS_CHANGED_EVENT,
  createLocalTabPlaylist,
  deleteLocalTabPlaylist,
  getStartupPlaylistPolicy,
  loadLocalTabPlaylists,
  moveLocalTabPlaylistItems,
  renameLocalTabPlaylist,
  setStartupPlaylistPolicy,
  toggleLocalTabPlaylistItems,
  type LocalPlaylistTabKey,
  type StartupPlaylistPolicy,
  type StartupPlaylistPolicyMode,
  type StartupPlaylistTabKey,
} from '../../utils/tabPlaylistsStore';
import { ArgusIcon } from '../ArgusIcon';
import { PlaylistItemsPane, type UnifiedPlaylistItem } from './PlaylistItemsPane';
import {
  PlaylistTreeSidebar,
  type SelectedTreeTarget,
  type UnifiedPlaylistNode,
} from './PlaylistTreeSidebar';

interface PlaylistsSettingsPanelProps {
  playlists: PlaylistRecord[];
  playlistLinks: Record<string, string[]>;
  musicPlaylists: MusicPlaylistRecord[];
  musicPlaylistLinks: Record<string, string[]>;
  mediaRows: MediaRow[];
  downloadRows: MediaRow[];
  musicRows: MediaRow[];
  lampaPlaylistId: string;
  dbStatus?: { inMemory: boolean; error: string | null; path: string };
  onCreateReleasePlaylist: (name: string) => Promise<PlaylistRecord | void>;
  onRenameReleasePlaylist: (id: string, name: string) => Promise<void>;
  onDeleteReleasePlaylist: (id: string) => Promise<void>;
  onReorderReleasePlaylists: (ids: string[]) => Promise<void>;
  onSetReleaseSortMode: (id: string, sortMode: string) => Promise<void>;
  onSetLampaPlaylist: (id: string) => Promise<void> | void;
  onRefreshPlaylists: () => Promise<void>;
  onImportSlintDb: () => Promise<void>;
  onExportJson: () => Promise<void>;
  onImportJson: () => Promise<void>;
  onExportM3uAll: () => Promise<void>;
  onToast: (msg: string) => void;
}

const TABS: { id: StartupPlaylistTabKey; label: string }[] = [
  { id: 'releases', label: 'Фильмы (MatriX)' },
  { id: 'offline_downloads', label: 'Офлайн загрузки' },
  { id: 'music_playlists', label: 'Муз. плейлисты' },
  { id: 'hum', label: 'Hum' },
  { id: 'libreget', label: 'LibreGet' },
];

export const PlaylistsSettingsPanel: React.FC<PlaylistsSettingsPanelProps> = ({
  playlists,
  playlistLinks,
  musicPlaylists,
  musicPlaylistLinks,
  mediaRows,
  downloadRows,
  musicRows,
  lampaPlaylistId,
  dbStatus,
  onCreateReleasePlaylist,
  onRenameReleasePlaylist,
  onDeleteReleasePlaylist,
  onReorderReleasePlaylists,
  onSetReleaseSortMode,
  onSetLampaPlaylist,
  onRefreshPlaylists,
  onImportSlintDb,
  onExportJson,
  onImportJson,
  onExportM3uAll,
  onToast,
}) => {
  const [collection, setCollection] = useState<StartupPlaylistTabKey>('releases');
  const [selected, setSelected] = useState<SelectedTreeTarget>({ kind: 'all' });
  const [tree, setTree] = useState<PlaylistTreeState>(() => loadPlaylistTree('releases'));
  const [localTick, setLocalTick] = useState(0);
  const [startupPolicy, setStartupPolicyState] = useState<StartupPlaylistPolicy>(() =>
    getStartupPlaylistPolicy('releases')
  );
  const [musicPlTracks, setMusicPlTracks] = useState<MediaRow[]>([]);

  useEffect(() => {
    setTree(loadPlaylistTree(collection));
    setStartupPolicyState(getStartupPlaylistPolicy(collection));
    setSelected({ kind: 'all' });
  }, [collection]);

  useEffect(() => {
    const bump = () => setLocalTick((n) => n + 1);
    const bumpTree = () => setTree(loadPlaylistTree(collection));
    window.addEventListener(TAB_PLAYLISTS_CHANGED_EVENT, bump);
    window.addEventListener(PLAYLIST_FOLDERS_CHANGED_EVENT, bumpTree);
    return () => {
      window.removeEventListener(TAB_PLAYLISTS_CHANGED_EVENT, bump);
      window.removeEventListener(PLAYLIST_FOLDERS_CHANGED_EVENT, bumpTree);
    };
  }, [collection]);

  useEffect(() => {
    if (collection !== 'music_playlists' || selected.kind !== 'playlist') {
      setMusicPlTracks([]);
      return;
    }
    let alive = true;
    void modulesExtBridge
      .listMusicPlaylistTracks(selected.id)
      .then((rows) => {
        if (alive) setMusicPlTracks(rows || []);
      })
      .catch(() => {
        if (alive) setMusicPlTracks([]);
      });
    return () => {
      alive = false;
    };
  }, [collection, selected, localTick]);

  const localState = useMemo(() => {
    if (collection === 'offline_downloads' || collection === 'hum' || collection === 'libreget') {
      return loadLocalTabPlaylists(collection);
    }
    return null;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [collection, localTick]);

  const nodes = useMemo<UnifiedPlaylistNode[]>(() => {
    if (collection === 'releases') {
      return playlists.map((p) => ({
        id: p.id,
        name: p.name,
        count: playlistLinks[p.id]?.length ?? p.count,
        isSystem: Boolean(p.is_system),
        isProtectedDelete: Boolean(p.is_system),
        sortMode: p.sort_mode,
        isLampa: lampaPlaylistId === p.id,
      }));
    }
    if (collection === 'music_playlists') {
      return musicPlaylists.map((mp) => ({
        id: mp.id,
        name: mp.name,
        count: (musicPlaylistLinks[mp.id] || []).length || mp.track_count,
        isSystem: mp.id === SYSTEM_MUSIC_FAVORITES_ID,
        isProtectedDelete: mp.id === SYSTEM_MUSIC_FAVORITES_ID,
      }));
    }
    return (localState?.playlists || []).map((p) => ({
      id: p.id,
      name: p.name,
      count: p.itemKeys.length,
      isSystem: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
      isProtectedDelete: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
    }));
  }, [collection, playlists, playlistLinks, lampaPlaylistId, musicPlaylists, musicPlaylistLinks, localState]);

  const allItems = useMemo<UnifiedPlaylistItem[]>(() => {
    if (collection === 'releases') {
      const members = new Map<string, string[]>();
      for (const [plId, hashes] of Object.entries(playlistLinks)) {
        for (const h of hashes) {
          const k = h.trim().toLowerCase();
          const arr = members.get(k) || [];
          arr.push(plId);
          members.set(k, arr);
        }
      }
      return mediaRows.map((r) => {
        const key = (r.infohash || r.id).trim().toLowerCase();
        return {
          id: r.id,
          key,
          title: r.title,
          year: r.year,
          tracker: r.tracker || 'MatriX',
          quality: r.quality,
          sizeText: r.size_gb > 0 ? `${r.size_gb.toFixed(1)} ГБ` : undefined,
          memberPlaylistIds: members.get(key) || [],
          raw: r,
        };
      });
    }
    if (collection === 'music_playlists') {
      const members = new Map<string, string[]>();
      for (const [plId, ids] of Object.entries(musicPlaylistLinks)) {
        for (const id of ids) {
          const arr = members.get(id) || [];
          arr.push(plId);
          members.set(id, arr);
        }
      }
      const mergedMap = new Map<string, MediaRow>();
      for (const r of [...musicRows, ...musicPlTracks]) {
        if (!mergedMap.has(r.id)) mergedMap.set(r.id, r);
      }
      return [...mergedMap.values()].map((r) => ({
        id: r.id,
        key: r.infohash || r.id,
        title: r.artist ? `${r.artist} — ${r.title}` : r.title,
        year: r.year,
        tracker: r.tracker || r.source || 'Музыка',
        quality: r.quality || r.format,
        memberPlaylistIds: members.get(r.id) || members.get(r.infohash) || [],
        raw: r,
      }));
    }
    if (!localState) return [];
    const members = new Map<string, string[]>();
    for (const p of localState.playlists) {
      for (const k of p.itemKeys) {
        const arr = members.get(k) || [];
        arr.push(p.id);
        members.set(k, arr);
      }
    }
    const itemsMap = new Map<string, UnifiedPlaylistItem>();
    if (collection === 'offline_downloads') {
      for (const r of downloadRows) {
        const key = (r.infohash || r.id).trim().toLowerCase();
        itemsMap.set(key, {
          id: key,
          key,
          title: r.title,
          year: r.year,
          tracker: r.tracker || 'rqbit',
          quality: r.quality,
          sizeText: r.size_gb > 0 ? `${r.size_gb.toFixed(1)} ГБ` : undefined,
          memberPlaylistIds: members.get(key) || [],
          raw: r,
        });
      }
    }
    for (const [key, snap] of Object.entries(localState.itemsByKey || {})) {
      if (itemsMap.has(key)) continue;
      const obj = snap as { title?: string; artist?: string; year?: number; source?: string; url?: string; quality?: string };
      itemsMap.set(key, {
        id: key,
        key,
        title: obj?.artist && obj?.title ? `${obj.artist} — ${obj.title}` : obj?.title || key,
        year: obj?.year,
        tracker: obj?.source || collection,
        quality: obj?.quality,
        memberPlaylistIds: members.get(key) || [],
        raw: snap,
      });
    }
    for (const [key, plIds] of members.entries()) {
      if (!itemsMap.has(key)) {
        itemsMap.set(key, {
          id: key,
          key,
          title: key,
          tracker: collection,
          memberPlaylistIds: plIds,
        });
      }
    }
    return [...itemsMap.values()];
  }, [collection, playlistLinks, mediaRows, musicPlaylistLinks, musicRows, musicPlTracks, localState, downloadRows]);

  const filteredItems = useMemo(() => {
    if (selected.kind === 'all') return allItems;
    if (selected.kind === 'playlist') {
      return allItems.filter((it) => it.memberPlaylistIds.includes(selected.id));
    }
    const subtree = collectSubtreeFolderIds(tree.folders, selected.id);
    const matchingPlIds = new Set(
      nodes.filter((n) => {
        const pid = tree.playlistParent[n.id];
        return Boolean(pid && subtree.has(pid));
      }).map((n) => n.id)
    );
    return allItems.filter((it) => it.memberPlaylistIds.some((pid) => matchingPlIds.has(pid)));
  }, [allItems, selected, tree, nodes]);

  const sourcePlaylistId = selected.kind === 'playlist' ? selected.id : null;
  const heading =
    selected.kind === 'all'
      ? 'Все записи'
      : selected.kind === 'folder'
        ? tree.folders.find((f) => f.id === selected.id)?.name || 'Папка'
        : nodes.find((n) => n.id === selected.id)?.name || 'Плейлист';
  const breadcrumb =
    selected.kind === 'folder'
      ? formatFolderBreadcrumb(tree.folders, selected.id)
      : selected.kind === 'playlist'
        ? formatFolderBreadcrumb(tree.folders, tree.playlistParent[selected.id])
        : '';

  const handleCreatePlaylist = async (name: string, folderId: string | null) => {
    if (collection === 'releases') {
      const rec = await onCreateReleasePlaylist(name);
      if (rec && folderId) setTree(assignPlaylistToFolder(collection, rec.id, folderId));
      logUiAction('Плейлисты', 'ok', 'Создан плейлист (Фильмы)', name);
    } else if (collection === 'music_playlists') {
      const rec = await modulesExtBridge.createMusicPlaylist(name);
      if (folderId) setTree(assignPlaylistToFolder(collection, rec.id, folderId));
      await onRefreshPlaylists();
      logUiAction('Плейлисты', 'ok', 'Создан муз. плейлист', name);
    } else {
      const rec = createLocalTabPlaylist(collection as LocalPlaylistTabKey, name);
      if (folderId) setTree(assignPlaylistToFolder(collection, rec.id, folderId));
      logUiAction('Плейлисты', 'ok', `Создан плейлист (${collection})`, name);
    }
    onToast(`Плейлист «${name}» создан`);
  };

  const handleMoveItems = async (itemIds: string[], toPlaylistId: string, copyOnly: boolean) => {
    const idSet = new Set(itemIds);
    const targets = allItems.filter((it) => idSet.has(it.id));
    if (targets.length === 0) return;
    const moving = Boolean(!copyOnly && sourcePlaylistId && sourcePlaylistId !== toPlaylistId);
    const toName = nodes.find((n) => n.id === toPlaylistId)?.name || toPlaylistId;

    if (collection === 'releases') {
      for (const it of targets) {
        await tauriBridge.toggleTorrentPlaylist(toPlaylistId, it.key, true);
        if (moving && sourcePlaylistId) {
          await tauriBridge.toggleTorrentPlaylist(sourcePlaylistId, it.key, false);
        }
      }
      await onRefreshPlaylists();
    } else if (collection === 'music_playlists') {
      for (const it of targets) {
        const row = it.raw as MediaRow | undefined;
        if (!row) continue;
        await modulesExtBridge.toggleMusicPlaylistTrack(toPlaylistId, row, true);
        if (moving && sourcePlaylistId) {
          await modulesExtBridge.toggleMusicPlaylistTrack(sourcePlaylistId, row, false);
        }
      }
      await onRefreshPlaylists();
    } else {
      const entries = targets.map((it) => ({ key: it.key, snapshot: it.raw }));
      if (moving && sourcePlaylistId) {
        moveLocalTabPlaylistItems(collection as LocalPlaylistTabKey, sourcePlaylistId, toPlaylistId, entries);
      } else {
        toggleLocalTabPlaylistItems(collection as LocalPlaylistTabKey, toPlaylistId, entries, true);
      }
    }
    logUiAction(
      'Плейлисты',
      'ok',
      moving ? 'Перенос записей (Библиотека)' : 'Копирование записей (Библиотека)',
      `${collection}: ${targets.length} шт. → «${toName}»`
    );
    onToast(`${moving ? 'Перенесено' : 'Добавлено'} в «${toName}»: ${targets.length} шт.`);
  };

  const handleCreateAndMoveItems = async (itemIds: string[], name: string) => {
    let createdId = '';
    if (collection === 'releases') {
      const rec = await onCreateReleasePlaylist(name);
      createdId = rec ? rec.id : '';
    } else if (collection === 'music_playlists') {
      const rec = await modulesExtBridge.createMusicPlaylist(name);
      createdId = rec.id;
    } else {
      const rec = createLocalTabPlaylist(collection as LocalPlaylistTabKey, name);
      createdId = rec.id;
    }
    if (createdId) {
      await handleMoveItems(itemIds, createdId, false);
    }
  };

  const handleRemoveItemsFromSource = async (itemIds: string[]) => {
    if (!sourcePlaylistId) return;
    const idSet = new Set(itemIds);
    const targets = allItems.filter((it) => idSet.has(it.id));
    if (targets.length === 0) return;

    if (collection === 'releases') {
      for (const it of targets) {
        await tauriBridge.toggleTorrentPlaylist(sourcePlaylistId, it.key, false);
      }
      await onRefreshPlaylists();
    } else if (collection === 'music_playlists') {
      for (const it of targets) {
        const row = it.raw as MediaRow | undefined;
        if (row) await modulesExtBridge.toggleMusicPlaylistTrack(sourcePlaylistId, row, false);
      }
      await onRefreshPlaylists();
    } else {
      toggleLocalTabPlaylistItems(
        collection as LocalPlaylistTabKey,
        sourcePlaylistId,
        targets.map((it) => ({ key: it.key, snapshot: it.raw })),
        false
      );
    }
    logUiAction('Плейлисты', 'ok', 'Удалено из плейлиста (Библиотека)', `${collection}: ${targets.length} шт.`);
    onToast(`Убрано из плейлиста: ${targets.length} шт.`);
  };

  const startupValue =
    startupPolicy.mode === 'specific' && startupPolicy.specificId
      ? `specific:${startupPolicy.specificId}`
      : startupPolicy.mode;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
      {/* Top library controls (migrated 100% from PlaylistsManagerModal) */}
      <section className="set-group">
        <div className="set-group-head" style={{ flexWrap: 'wrap', gap: 8 }}>
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7 }}>
            <ArgusIcon name="layers" size={14} />
            <span>Библиотека плейлистов (папки, перенос, импорт/экспорт)</span>
          </span>
          <div className="seg-row wrap" style={{ width: 'auto' }}>
            {TABS.map((t) => (
              <button
                key={t.id}
                type="button"
                className={`seg-btn${collection === t.id ? ' active' : ''}`}
                style={{ padding: '0 9px', whiteSpace: 'nowrap' }}
                onClick={() => setCollection(t.id)}
              >
                {t.label}
              </button>
            ))}
          </div>
        </div>
        <div style={{ padding: 10, display: 'flex', flexDirection: 'column', gap: 8 }}>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between' }}>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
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
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <span style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>При открытии:</span>
              <select
                className="argus-inp"
                value={startupValue}
                onChange={(e) => {
                  const val = e.target.value;
                  const next: StartupPlaylistPolicy = val.startsWith('specific:')
                    ? { mode: 'specific', specificId: val.slice('specific:'.length) }
                    : { mode: val as StartupPlaylistPolicyMode };
                  setStartupPolicyState(next);
                  setStartupPlaylistPolicy(next, collection);
                  onToast('Политика открытия плейлиста сохранена');
                }}
                style={{ height: 25, fontSize: 11.2, padding: '0 6px' }}
              >
                <option value="last_used">Последний открытый</option>
                <option value="always_favorites">Всегда «★ Избранное»</option>
                <option value="all">Все записи</option>
                {nodes.map((n) => (
                  <option key={n.id} value={`specific:${n.id}`}>{n.name}</option>
                ))}
              </select>
            </div>
          </div>
          {dbStatus && (
            <div className="mono" style={{ fontSize: 10.4, color: dbStatus.inMemory ? 'var(--amber)' : 'var(--text-dim)', wordBreak: 'break-all' }}>
              БД: {dbStatus.path}
              {dbStatus.error ? ` · ${dbStatus.error}` : ''}
              {` · Муз. плейлистов в БД: ${musicPlaylists.length}`}
            </div>
          )}
        </div>
      </section>

      {/* Two-pane Firefox Bookmarks Library layout */}
      <section className="set-group" style={{ padding: 10 }}>
        <div
          style={{
            display: 'flex',
            flexWrap: 'wrap',
            gap: 10,
            alignItems: 'flex-start',
          }}
        >
          <div style={{ flex: '0 1 280px', minWidth: 'min(240px, 100%)', maxWidth: '100%' }}>
            <PlaylistTreeSidebar
              playlists={nodes}
              totalAllCount={allItems.length}
              tree={tree}
              selected={selected}
              showLampaControls={collection === 'releases'}
              onSelect={setSelected}
              onCreatePlaylist={handleCreatePlaylist}
              onRenamePlaylist={async (id, name) => {
                if (collection === 'releases') await onRenameReleasePlaylist(id, name);
                else if (collection === 'music_playlists') {
                  await modulesExtBridge.renameMusicPlaylist(id, name);
                  await onRefreshPlaylists();
                } else {
                  renameLocalTabPlaylist(collection as LocalPlaylistTabKey, id, name);
                }
                logUiAction('Плейлисты', 'ok', 'Переименован плейлист', name);
              }}
              onDeletePlaylist={async (id) => {
                if (collection === 'releases') await onDeleteReleasePlaylist(id);
                else if (collection === 'music_playlists') {
                  await modulesExtBridge.deleteMusicPlaylist(id);
                  await onRefreshPlaylists();
                } else {
                  deleteLocalTabPlaylist(collection as LocalPlaylistTabKey, id);
                }
                if (selected.kind === 'playlist' && selected.id === id) setSelected({ kind: 'all' });
                logUiAction('Плейлисты', 'ok', 'Удалён плейлист', id);
              }}
              onSetPlaylistSort={collection === 'releases' ? onSetReleaseSortMode : undefined}
              onToggleLampa={collection === 'releases' ? onSetLampaPlaylist : undefined}
              onReorderPlaylists={collection === 'releases' ? onReorderReleasePlaylists : undefined}
              onCreateFolder={(name, parentId) => {
                createPlaylistFolder(collection, name, parentId);
                setTree(loadPlaylistTree(collection));
                logUiAction('Плейлисты', 'ok', 'Создана папка плейлистов', name);
              }}
              onRenameFolder={(id, name) => {
                setTree(renamePlaylistFolder(collection, id, name));
              }}
              onDeleteFolder={(id) => {
                setTree(deletePlaylistFolder(collection, id));
                if (selected.kind === 'folder' && selected.id === id) setSelected({ kind: 'all' });
              }}
              onToggleFolderCollapsed={(id) => {
                setTree(togglePlaylistFolderCollapsed(collection, id));
              }}
              onMovePlaylistToFolder={(plId, folderId) => {
                setTree(assignPlaylistToFolder(collection, plId, folderId));
                logUiAction('Плейлисты', 'ok', 'Плейлист перемещён в папку', `${plId} → ${folderId || 'корень'}`);
              }}
              onMoveFolderToFolder={(fldId, parentId) => {
                setTree(movePlaylistFolder(collection, fldId, parentId));
              }}
              onDropItemsOnPlaylist={(plId, ids, copyOnly) => handleMoveItems(ids, plId, copyOnly)}
            />
          </div>
          <PlaylistItemsPane
            heading={heading}
            breadcrumb={breadcrumb}
            items={filteredItems}
            playlists={nodes}
            sourcePlaylistId={sourcePlaylistId}
            onMoveItems={handleMoveItems}
            onCreateAndMoveItems={handleCreateAndMoveItems}
            onRemoveItemsFromSource={handleRemoveItemsFromSource}
          />
        </div>
      </section>
    </div>
  );
};

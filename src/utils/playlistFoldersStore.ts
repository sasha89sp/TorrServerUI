import { mirrorUiStateKey } from './portableUiState';
import type { StartupPlaylistTabKey } from './tabPlaylistsStore';

export interface PlaylistFolder {
  id: string;
  name: string;
  parentId: string | null;
  order: number;
  collapsed?: boolean;
}

export interface PlaylistTreeState {
  folders: PlaylistFolder[];
  playlistParent: Record<string, string | null>;
}

type StoredFoldersMap = Partial<Record<StartupPlaylistTabKey, PlaylistTreeState>>;

const STORAGE_KEY = 'asrx.playlist_folders.v1';
export const PLAYLIST_FOLDERS_CHANGED_EVENT = 'asrx:playlist-folders-changed';

function notifyChanged(): void {
  if (typeof window === 'undefined') return;
  try {
    window.dispatchEvent(new CustomEvent(PLAYLIST_FOLDERS_CHANGED_EVENT));
  } catch {
    // ignore non-browser env
  }
}

function readAll(): StoredFoldersMap {
  if (typeof window === 'undefined') return {};
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    return parsed && typeof parsed === 'object' ? (parsed as StoredFoldersMap) : {};
  } catch {
    return {};
  }
}

function saveAll(data: StoredFoldersMap): void {
  if (typeof window === 'undefined') return;
  try {
    const raw = JSON.stringify(data);
    window.localStorage.setItem(STORAGE_KEY, raw);
    mirrorUiStateKey(STORAGE_KEY, raw);
  } catch {
    // ignore quota errors
  }
  notifyChanged();
}

export function loadPlaylistTree(tab: StartupPlaylistTabKey): PlaylistTreeState {
  const all = readAll();
  const entry = all[tab];
  if (!entry || typeof entry !== 'object') {
    return { folders: [], playlistParent: {} };
  }
  return {
    folders: Array.isArray(entry.folders) ? entry.folders : [],
    playlistParent: entry.playlistParent && typeof entry.playlistParent === 'object' ? entry.playlistParent : {},
  };
}

function saveTabTree(tab: StartupPlaylistTabKey, tree: PlaylistTreeState): PlaylistTreeState {
  const all = readAll();
  all[tab] = tree;
  saveAll(all);
  return tree;
}

export function isFolderDescendant(
  folders: PlaylistFolder[],
  ancestorId: string,
  candidateId: string | null
): boolean {
  let cur = candidateId;
  let guard = 0;
  while (cur && guard++ < 64) {
    if (cur === ancestorId) return true;
    const node = folders.find((f) => f.id === cur);
    cur = node ? node.parentId : null;
  }
  return false;
}

export function createPlaylistFolder(
  tab: StartupPlaylistTabKey,
  name: string,
  parentId: string | null = null
): PlaylistFolder {
  const trimmed = name.trim();
  if (!trimmed) throw new Error('Название папки не может быть пустым');
  const tree = loadPlaylistTree(tab);
  const siblings = tree.folders.filter((f) => f.parentId === parentId);
  const folder: PlaylistFolder = {
    id: `fld-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    name: trimmed,
    parentId,
    order: (siblings.length + 1) * 10,
    collapsed: false,
  };
  saveTabTree(tab, {
    ...tree,
    folders: [...tree.folders, folder],
  });
  return folder;
}

export function renamePlaylistFolder(
  tab: StartupPlaylistTabKey,
  folderId: string,
  name: string
): PlaylistTreeState {
  const trimmed = name.trim();
  if (!trimmed) throw new Error('Название папки не может быть пустым');
  const tree = loadPlaylistTree(tab);
  return saveTabTree(tab, {
    ...tree,
    folders: tree.folders.map((f) => (f.id === folderId ? { ...f, name: trimmed } : f)),
  });
}

export function togglePlaylistFolderCollapsed(
  tab: StartupPlaylistTabKey,
  folderId: string
): PlaylistTreeState {
  const tree = loadPlaylistTree(tab);
  return saveTabTree(tab, {
    ...tree,
    folders: tree.folders.map((f) => (f.id === folderId ? { ...f, collapsed: !f.collapsed } : f)),
  });
}

export function movePlaylistFolder(
  tab: StartupPlaylistTabKey,
  folderId: string,
  newParentId: string | null
): PlaylistTreeState {
  const tree = loadPlaylistTree(tab);
  if (folderId === newParentId || isFolderDescendant(tree.folders, folderId, newParentId)) {
    return tree;
  }
  const siblings = tree.folders.filter((f) => f.parentId === newParentId && f.id !== folderId);
  return saveTabTree(tab, {
    ...tree,
    folders: tree.folders.map((f) =>
      f.id === folderId ? { ...f, parentId: newParentId, order: (siblings.length + 1) * 10 } : f
    ),
  });
}

/** Deletes a folder and lifts its subfolders and playlists cleanly to the parent (never deletes playlists/media). */
export function deletePlaylistFolder(
  tab: StartupPlaylistTabKey,
  folderId: string
): PlaylistTreeState {
  const tree = loadPlaylistTree(tab);
  const target = tree.folders.find((f) => f.id === folderId);
  if (!target) return tree;
  const nextParent = target.parentId;
  const nextFolders = tree.folders
    .filter((f) => f.id !== folderId)
    .map((f) => (f.parentId === folderId ? { ...f, parentId: nextParent } : f));
  const nextMap: Record<string, string | null> = { ...tree.playlistParent };
  for (const [plId, pid] of Object.entries(nextMap)) {
    if (pid === folderId) nextMap[plId] = nextParent;
  }
  return saveTabTree(tab, { folders: nextFolders, playlistParent: nextMap });
}

export function assignPlaylistToFolder(
  tab: StartupPlaylistTabKey,
  playlistId: string,
  folderId: string | null
): PlaylistTreeState {
  const tree = loadPlaylistTree(tab);
  const nextMap: Record<string, string | null> = { ...tree.playlistParent };
  if (!folderId) delete nextMap[playlistId];
  else nextMap[playlistId] = folderId;
  return saveTabTree(tab, { ...tree, playlistParent: nextMap });
}

export function collectSubtreeFolderIds(folders: PlaylistFolder[], rootId: string): Set<string> {
  const out = new Set<string>([rootId]);
  let added = true;
  while (added) {
    added = false;
    for (const f of folders) {
      if (f.parentId && out.has(f.parentId) && !out.has(f.id)) {
        out.add(f.id);
        added = true;
      }
    }
  }
  return out;
}

export function formatFolderBreadcrumb(folders: PlaylistFolder[], folderId: string | null | undefined): string {
  const parts: string[] = [];
  let cur = folderId || null;
  let guard = 0;
  while (cur && guard++ < 32) {
    const f = folders.find((x) => x.id === cur);
    if (!f) break;
    parts.unshift(f.name);
    cur = f.parentId;
  }
  return parts.join(' / ');
}

import { mirrorUiStateKey } from './portableUiState';

export const SYSTEM_FAVORITES_ID = 'favorites';
export const SYSTEM_MUSIC_FAVORITES_ID = 'mpl-favorites';
export const SYSTEM_FAVORITES_NAME = '★ Избранное';

export type LocalPlaylistTabKey = 'offline_downloads' | 'hum' | 'libreget';
export type StartupPlaylistTabKey =
  | 'releases'
  | 'offline_downloads'
  | 'music_playlists'
  | 'hum'
  | 'libreget';

export type StartupPlaylistPolicyMode =
  | 'last_used'
  | 'always_favorites'
  | 'all'
  | 'specific';

export interface StartupPlaylistPolicy {
  mode: StartupPlaylistPolicyMode;
  specificId?: string;
}

export interface LocalTabPlaylist {
  id: string;
  name: string;
  is_system?: boolean;
  itemKeys: string[];
  createdAt: number;
}

interface StoredTabPlaylistsState {
  tabs: Partial<
    Record<
      LocalPlaylistTabKey,
      {
        playlists: LocalTabPlaylist[];
        activeId?: string;
        itemsByKey?: Record<string, unknown>;
      }
    >
  >;
}

interface StoredStartupPolicies {
  global?: StartupPlaylistPolicy;
  perTab?: Partial<Record<StartupPlaylistTabKey, StartupPlaylistPolicy>>;
  lastUsed?: Partial<Record<StartupPlaylistTabKey, string>>;
}

const TAB_PLAYLISTS_STORAGE_KEY = 'asrx.tab_playlists_v1';
const STARTUP_POLICY_STORAGE_KEY = 'asrx.startup_playlist_policy_v1';
export const TAB_PLAYLISTS_CHANGED_EVENT = 'asrx:tab-playlists-changed';

function notifyTabPlaylistsChanged(): void {
  if (typeof window === 'undefined') return;
  try {
    window.dispatchEvent(new CustomEvent(TAB_PLAYLISTS_CHANGED_EVENT));
  } catch {
    // ignore in non-browser environment
  }
}

function defaultFavoritesPlaylist(): LocalTabPlaylist {
  return {
    id: SYSTEM_FAVORITES_ID,
    name: SYSTEM_FAVORITES_NAME,
    is_system: true,
    itemKeys: [],
    createdAt: 0,
  };
}

function readStoredTabPlaylists(): StoredTabPlaylistsState {
  if (typeof window === 'undefined') return { tabs: {} };
  try {
    const raw = window.localStorage.getItem(TAB_PLAYLISTS_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as StoredTabPlaylistsState;
      if (parsed && typeof parsed === 'object' && parsed.tabs && typeof parsed.tabs === 'object') {
        return parsed;
      }
    }
  } catch {
    // ignore corrupt storage
  }
  return { tabs: {} };
}

function saveStoredTabPlaylists(state: StoredTabPlaylistsState): void {
  if (typeof window === 'undefined') return;
  try {
    const raw = JSON.stringify(state);
    window.localStorage.setItem(TAB_PLAYLISTS_STORAGE_KEY, raw);
    mirrorUiStateKey(TAB_PLAYLISTS_STORAGE_KEY, raw);
  } catch {
    // ignore storage quota errors
  }
  notifyTabPlaylistsChanged();
}

function readStartupPolicies(): StoredStartupPolicies {
  if (typeof window === 'undefined') return {};
  try {
    const raw = window.localStorage.getItem(STARTUP_POLICY_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as StoredStartupPolicies;
      if (parsed && typeof parsed === 'object') return parsed;
    }
  } catch {
    // ignore corrupt storage
  }
  return {};
}

function saveStartupPolicies(data: StoredStartupPolicies, silent = false): void {
  if (typeof window === 'undefined') return;
  try {
    const raw = JSON.stringify(data);
    window.localStorage.setItem(STARTUP_POLICY_STORAGE_KEY, raw);
    mirrorUiStateKey(STARTUP_POLICY_STORAGE_KEY, raw);
  } catch {
    // ignore storage quota errors
  }
  if (!silent) notifyTabPlaylistsChanged();
}

function ensureFavoritesInList(list?: LocalTabPlaylist[]): LocalTabPlaylist[] {
  const existing = Array.isArray(list) ? list : [];
  const fav = existing.find((p) => p.id === SYSTEM_FAVORITES_ID);
  const rest = existing.filter((p) => p.id !== SYSTEM_FAVORITES_ID);
  const sysFav: LocalTabPlaylist = fav
    ? {
        ...fav,
        id: SYSTEM_FAVORITES_ID,
        name: SYSTEM_FAVORITES_NAME,
        is_system: true,
        itemKeys: Array.isArray(fav.itemKeys) ? fav.itemKeys : [],
      }
    : defaultFavoritesPlaylist();
  return [sysFav, ...rest];
}

export function loadLocalTabPlaylists(tab: LocalPlaylistTabKey): {
  playlists: LocalTabPlaylist[];
  activeId: string;
  itemsByKey: Record<string, unknown>;
} {
  const store = readStoredTabPlaylists();
  const entry = store.tabs[tab];
  const playlists = ensureFavoritesInList(entry?.playlists);
  const itemsByKey =
    entry?.itemsByKey && typeof entry.itemsByKey === 'object' ? entry.itemsByKey : {};
  const activeId = resolveStartupPlaylistId(
    tab,
    playlists.map((p) => p.id),
    entry?.activeId
  );
  return { playlists, activeId, itemsByKey };
}

export function getStartupPlaylistPolicy(tab?: StartupPlaylistTabKey): StartupPlaylistPolicy {
  const data = readStartupPolicies();
  if (tab && data.perTab?.[tab]) {
    return data.perTab[tab]!;
  }
  if (data.global) {
    return data.global;
  }
  return { mode: 'last_used' };
}

export function setStartupPlaylistPolicy(
  policy: StartupPlaylistPolicy,
  tab?: StartupPlaylistTabKey
): void {
  const data = readStartupPolicies();
  if (tab) {
    data.perTab = { ...(data.perTab || {}), [tab]: policy };
  } else {
    data.global = policy;
  }
  saveStartupPolicies(data);
}

export function getLastUsedTabPlaylist(tab: StartupPlaylistTabKey): string | undefined {
  return readStartupPolicies().lastUsed?.[tab];
}

export function setLastUsedTabPlaylist(tab: StartupPlaylistTabKey, value: string): void {
  const data = readStartupPolicies();
  data.lastUsed = { ...(data.lastUsed || {}), [tab]: value };
  saveStartupPolicies(data);
}

export function resolveStartupPlaylistId(
  tab: StartupPlaylistTabKey,
  availableIds: string[],
  fallbackSaved?: string
): string {
  const policy = getStartupPlaylistPolicy(tab);
  const favId = tab === 'music_playlists' ? SYSTEM_MUSIC_FAVORITES_ID : SYSTEM_FAVORITES_ID;
  const hasFav = availableIds.includes(favId);
  const defaultId =
    tab === 'offline_downloads'
      ? 'all'
      : hasFav
        ? favId
        : availableIds[0] || favId;

  if (policy.mode === 'always_favorites') {
    return hasFav ? favId : availableIds[0] || favId;
  }
  if (policy.mode === 'all') {
    return tab === 'music_playlists' ? defaultId : 'all';
  }
  if (policy.mode === 'specific' && policy.specificId) {
    if (policy.specificId === 'all' && tab !== 'music_playlists') return 'all';
    if (availableIds.includes(policy.specificId)) return policy.specificId;
  }

  const saved = getLastUsedTabPlaylist(tab) ?? fallbackSaved;
  if (saved) {
    if (saved === 'all' && tab !== 'music_playlists') return 'all';
    if (tab === 'offline_downloads' && saved === SYSTEM_FAVORITES_ID) {
      try {
        const entry = readStoredTabPlaylists().tabs.offline_downloads;
        const favPl = entry?.playlists?.find((p) => p.id === SYSTEM_FAVORITES_ID);
        if (!favPl || !Array.isArray(favPl.itemKeys) || favPl.itemKeys.length === 0) {
          return 'all';
        }
      } catch {
        return 'all';
      }
    }
    if (availableIds.includes(saved)) return saved;
  }
  return defaultId;
}

export function createLocalTabPlaylist(
  tab: LocalPlaylistTabKey,
  name: string
): LocalTabPlaylist {
  const trimmed = name.trim();
  if (!trimmed) {
    throw new Error('Название плейлиста не может быть пустым');
  }
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  const playlists = ensureFavoritesInList(prev.playlists);
  if (playlists.some((p) => p.name.toLowerCase() === trimmed.toLowerCase())) {
    throw new Error(`Плейлист «${trimmed}» уже существует`);
  }
  const rec: LocalTabPlaylist = {
    id: `tpl_${tab}_${Date.now()}`,
    name: trimmed,
    is_system: false,
    itemKeys: [],
    createdAt: Date.now(),
  };
  store.tabs[tab] = {
    playlists: [...playlists, rec],
    activeId: prev.activeId || SYSTEM_FAVORITES_ID,
    itemsByKey: prev.itemsByKey || {},
  };
  saveStoredTabPlaylists(store);
  return rec;
}

export function renameLocalTabPlaylist(
  tab: LocalPlaylistTabKey,
  playlistId: string,
  newName: string
): void {
  if (playlistId === SYSTEM_FAVORITES_ID) {
    throw new Error('Системный плейлист «★ Избранное» нельзя переименовать');
  }
  const trimmed = newName.trim();
  if (!trimmed) {
    throw new Error('Название плейлиста не может быть пустым');
  }
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  const playlists = ensureFavoritesInList(prev.playlists);
  if (playlists.some((p) => p.id !== playlistId && p.name.toLowerCase() === trimmed.toLowerCase())) {
    throw new Error(`Плейлист «${trimmed}» уже существует`);
  }
  store.tabs[tab] = {
    ...prev,
    playlists: playlists.map((p) => (p.id === playlistId ? { ...p, name: trimmed } : p)),
  };
  saveStoredTabPlaylists(store);
}

export function deleteLocalTabPlaylist(
  tab: LocalPlaylistTabKey,
  playlistId: string
): void {
  if (playlistId === SYSTEM_FAVORITES_ID) {
    throw new Error('Системный плейлист «★ Избранное» нельзя удалить');
  }
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  const playlists = ensureFavoritesInList(prev.playlists).filter((p) => p.id !== playlistId);
  const nextActive = prev.activeId === playlistId ? SYSTEM_FAVORITES_ID : prev.activeId;
  store.tabs[tab] = {
    ...prev,
    playlists,
    activeId: nextActive,
  };
  if (getLastUsedTabPlaylist(tab) === playlistId) {
    setLastUsedTabPlaylist(tab, SYSTEM_FAVORITES_ID);
  }
  saveStoredTabPlaylists(store);
}

export function setActiveLocalTabPlaylist(
  tab: LocalPlaylistTabKey,
  playlistId: string
): void {
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  store.tabs[tab] = {
    ...prev,
    playlists: ensureFavoritesInList(prev.playlists),
    activeId: playlistId,
  };
  const policyData = readStartupPolicies();
  policyData.lastUsed = { ...(policyData.lastUsed || {}), [tab]: playlistId };
  saveStartupPolicies(policyData, true);
  saveStoredTabPlaylists(store);
}

export function toggleLocalTabPlaylistItem(
  tab: LocalPlaylistTabKey,
  playlistId: string,
  itemKey: string,
  assigned?: boolean,
  itemSnapshot?: unknown
): { assignedNow: boolean; playlists: LocalTabPlaylist[] } {
  const key = itemKey.trim();
  if (!key) {
    return { assignedNow: false, playlists: loadLocalTabPlaylists(tab).playlists };
  }
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  const playlists = ensureFavoritesInList(prev.playlists);
  const target = playlists.find((p) => p.id === playlistId);
  if (!target) {
    return { assignedNow: false, playlists };
  }
  const currentlyIn = target.itemKeys.includes(key);
  const nextVal = assigned !== undefined ? assigned : !currentlyIn;
  const nextPlaylists = playlists.map((p) => {
    if (p.id !== playlistId) return p;
    if (nextVal) {
      return p.itemKeys.includes(key) ? p : { ...p, itemKeys: [key, ...p.itemKeys] };
    }
    return { ...p, itemKeys: p.itemKeys.filter((k) => k !== key) };
  });
  const nextItems = { ...(prev.itemsByKey || {}) };
  if (itemSnapshot && nextVal) {
    nextItems[key] = itemSnapshot;
  }
  store.tabs[tab] = {
    ...prev,
    playlists: nextPlaylists,
    itemsByKey: nextItems,
  };
  saveStoredTabPlaylists(store);
  return { assignedNow: nextVal, playlists: nextPlaylists };
}

export function moveLocalTabPlaylistItem(
  tab: LocalPlaylistTabKey,
  fromPlaylistId: string | undefined,
  toPlaylistId: string,
  itemKey: string,
  itemSnapshot?: unknown
): LocalTabPlaylist[] {
  const key = itemKey.trim();
  if (!key) return loadLocalTabPlaylists(tab).playlists;
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  const playlists = ensureFavoritesInList(prev.playlists);
  const nextPlaylists = playlists.map((p) => {
    if (p.id === toPlaylistId) {
      return p.itemKeys.includes(key) ? p : { ...p, itemKeys: [key, ...p.itemKeys] };
    }
    if (fromPlaylistId && fromPlaylistId !== 'all' && fromPlaylistId !== toPlaylistId && p.id === fromPlaylistId) {
      return { ...p, itemKeys: p.itemKeys.filter((k) => k !== key) };
    }
    return p;
  });
  const nextItems = { ...(prev.itemsByKey || {}) };
  if (itemSnapshot) {
    nextItems[key] = itemSnapshot;
  }
  store.tabs[tab] = {
    ...prev,
    playlists: nextPlaylists,
    itemsByKey: nextItems,
  };
  saveStoredTabPlaylists(store);
  return nextPlaylists;
}

export function syncFavoritesItemKeys(
  tab: LocalPlaylistTabKey,
  itemKeys: string[],
  itemsByKey?: Record<string, unknown>
): void {
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  const prevFav = ensureFavoritesInList(prev.playlists).find((p) => p.id === SYSTEM_FAVORITES_ID);
  const prevKeys = prevFav?.itemKeys || [];
  const keysSame =
    prevKeys.length === itemKeys.length && prevKeys.every((k, i) => k === itemKeys[i]);
  const prevSnap = prev.itemsByKey || {};
  let snapChanged = false;
  if (itemsByKey) {
    for (const k of Object.keys(itemsByKey)) {
      if (!(k in prevSnap)) {
        snapChanged = true;
        break;
      }
    }
  }
  if (keysSame && !snapChanged) return;
  const playlists = ensureFavoritesInList(prev.playlists).map((p) =>
    p.id === SYSTEM_FAVORITES_ID ? { ...p, itemKeys: [...itemKeys] } : p
  );
  store.tabs[tab] = {
    ...prev,
    playlists,
    itemsByKey: itemsByKey ? { ...prevSnap, ...itemsByKey } : prevSnap,
  };
  saveStoredTabPlaylists(store);
}

export function toggleLocalTabPlaylistItems(
  tab: LocalPlaylistTabKey,
  playlistId: string,
  entries: { key: string; snapshot?: unknown }[],
  assigned: boolean
): LocalTabPlaylist[] {
  const cleanEntries = entries
    .map((e) => ({ key: e.key.trim(), snapshot: e.snapshot }))
    .filter((e) => Boolean(e.key));
  if (cleanEntries.length === 0) {
    return loadLocalTabPlaylists(tab).playlists;
  }
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  const playlists = ensureFavoritesInList(prev.playlists);
  const keySet = new Set(cleanEntries.map((e) => e.key));
  const nextPlaylists = playlists.map((p) => {
    if (p.id !== playlistId) return p;
    if (assigned) {
      const existingSet = new Set(p.itemKeys);
      const toAdd: string[] = [];
      for (const e of cleanEntries) {
        if (!existingSet.has(e.key)) {
          existingSet.add(e.key);
          toAdd.push(e.key);
        }
      }
      return toAdd.length > 0 ? { ...p, itemKeys: [...toAdd, ...p.itemKeys] } : p;
    }
    return { ...p, itemKeys: p.itemKeys.filter((k) => !keySet.has(k)) };
  });
  const nextItems = { ...(prev.itemsByKey || {}) };
  if (assigned) {
    for (const e of cleanEntries) {
      if (e.snapshot) nextItems[e.key] = e.snapshot;
    }
  }
  store.tabs[tab] = {
    ...prev,
    playlists: nextPlaylists,
    itemsByKey: nextItems,
  };
  saveStoredTabPlaylists(store);
  return nextPlaylists;
}

export function moveLocalTabPlaylistItems(
  tab: LocalPlaylistTabKey,
  fromPlaylistId: string | undefined,
  toPlaylistId: string,
  entries: { key: string; snapshot?: unknown }[]
): LocalTabPlaylist[] {
  const cleanEntries = entries
    .map((e) => ({ key: e.key.trim(), snapshot: e.snapshot }))
    .filter((e) => Boolean(e.key));
  if (cleanEntries.length === 0) {
    return loadLocalTabPlaylists(tab).playlists;
  }
  const store = readStoredTabPlaylists();
  const prev = store.tabs[tab] || { playlists: [], itemsByKey: {} };
  const playlists = ensureFavoritesInList(prev.playlists);
  const keySet = new Set(cleanEntries.map((e) => e.key));
  const nextPlaylists = playlists.map((p) => {
    if (p.id === toPlaylistId) {
      const existingSet = new Set(p.itemKeys);
      const toAdd: string[] = [];
      for (const e of cleanEntries) {
        if (!existingSet.has(e.key)) {
          existingSet.add(e.key);
          toAdd.push(e.key);
        }
      }
      return toAdd.length > 0 ? { ...p, itemKeys: [...toAdd, ...p.itemKeys] } : p;
    }
    if (fromPlaylistId && fromPlaylistId !== 'all' && fromPlaylistId !== toPlaylistId && p.id === fromPlaylistId) {
      return { ...p, itemKeys: p.itemKeys.filter((k) => !keySet.has(k)) };
    }
    return p;
  });
  const nextItems = { ...(prev.itemsByKey || {}) };
  for (const e of cleanEntries) {
    if (e.snapshot) nextItems[e.key] = e.snapshot;
  }
  store.tabs[tab] = {
    ...prev,
    playlists: nextPlaylists,
    itemsByKey: nextItems,
  };
  saveStoredTabPlaylists(store);
  return nextPlaylists;
}

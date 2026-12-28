import { useEffect, useMemo, useRef, useState } from 'react';
import { searchSettingsIndex, type SettingsSearchHit } from '../data/settingsSearchIndex';
import type { SettingsTabId } from '../types/argus';
import { loadNotifications, subscribeNotifications } from '../utils/notificationStore';

export interface SettingsPendingJump {
  tabId: SettingsTabId;
  title: string;
  group: string;
  query: string;
  nonce: number;
}

export function useSettingsSearch(
  activeSubTab: SettingsTabId,
  onSelectSubTab: (id: SettingsTabId) => void,
  isSettingsActive: boolean
) {
  const [query, setQuery] = useState('');
  const [searchMode, setSearchMode] = useState<'global' | 'tab'>('global');
  const [mobileNavOpen, setMobileNavOpen] = useState(false);
  const [pendingJump, setPendingJump] = useState<SettingsPendingJump | null>(null);
  const [unreadNotifications, setUnreadNotifications] = useState<number>(
    () => loadNotifications().filter((n) => !n.read).length
  );
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    const syncUnread = () => {
      setUnreadNotifications(loadNotifications().filter((n) => !n.read).length);
    };
    syncUnread();
    return subscribeNotifications(syncUnread);
  }, []);

  const trimmedQuery = query.trim();
  const { hits: globalHits, countsByTab } = useMemo(
    () => searchSettingsIndex(trimmedQuery),
    [trimmedQuery]
  );

  const groupedHits = useMemo(() => {
    const groups = new Map<
      SettingsTabId,
      { tabLabel: string; tabIcon: string; items: SettingsSearchHit[] }
    >();
    for (const h of globalHits) {
      let bucket = groups.get(h.tabId);
      if (!bucket) {
        bucket = { tabLabel: h.tabLabel, tabIcon: h.tabIcon, items: [] };
        groups.set(h.tabId, bucket);
      }
      bucket.items.push(h);
    }
    return Array.from(groups.entries()).map(([tabId, data]) => ({ tabId, ...data }));
  }, [globalHits]);

  const showGlobalResults = Boolean(trimmedQuery) && searchMode === 'global';

  useEffect(() => {
    if (!isSettingsActive) return;
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
      } else if (e.key === 'Escape' && document.activeElement === searchInputRef.current) {
        setQuery('');
        setSearchMode('global');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [isSettingsActive]);

  const jumpToHit = (hit: SettingsSearchHit) => {
    setSearchMode('tab');
    setPendingJump({
      tabId: hit.tabId,
      title: hit.title,
      group: hit.group,
      query: trimmedQuery,
      nonce: Date.now(),
    });
    onSelectSubTab(hit.tabId);
  };

  const clearQuery = () => {
    setQuery('');
    setPendingJump(null);
    setSearchMode('global');
    searchInputRef.current?.focus();
  };

  return {
    query,
    setQuery,
    searchMode,
    setSearchMode,
    mobileNavOpen,
    setMobileNavOpen,
    pendingJump,
    setPendingJump,
    searchInputRef,
    trimmedQuery,
    globalHits,
    countsByTab,
    groupedHits,
    showGlobalResults,
    unreadNotifications,
    jumpToHit,
    clearQuery,
  };
}

export type SettingsSearchController = ReturnType<typeof useSettingsSearch>;

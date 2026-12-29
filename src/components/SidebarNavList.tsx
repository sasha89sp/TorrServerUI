import React, { useState } from 'react';
import { NAV_GROUP_OF, resolveOrderedNavItems } from '../data/argusCatalog';
import { NAV_ITEM_META, NAV_TREE_GROUPS } from '../data/navTreeMeta';
import type { LayoutConfig, TabId } from '../types/argus';
import { ArgusIcon } from './ArgusIcon';

const PRIMARY_NAV_IDS = new Set<TabId>([
  'releases',
  'offline_downloads',
  'my_wave',
  'hum',
  'libreget',
]);

interface SidebarNavListProps {
  activeTab: TabId;
  layout: LayoutConfig;
  isRail: boolean;
  treeMode: boolean;
  releasesCount: number;
  downloadsCount: number;
  trashCount: number;
  onSelectTab: (tab: TabId) => void;
}

export const SidebarNavList: React.FC<SidebarNavListProps> = ({
  activeTab,
  layout,
  isRail,
  treeMode,
  releasesCount,
  downloadsCount,
  trashCount,
  onSelectTab,
}) => {
  const [hoverInfo, setHoverInfo] = useState<{
    tabId: TabId;
    label: string;
    top: number;
    left: number;
  } | null>(null);

  const navList = resolveOrderedNavItems(layout.nav_order);
  const navMap = new Map(navList.map((it) => [it.id, it]));

  const resolveBadge = (id: TabId, fallback?: string): string | undefined =>
    id === 'releases'
      ? String(releasesCount)
      : id === 'offline_downloads'
        ? String(downloadsCount)
        : id === 'trash'
          ? trashCount > 0
            ? String(trashCount)
            : undefined
          : fallback;

  const isItemActive = (id: TabId): boolean =>
    activeTab === id ||
    (id === 'search_and_top' && (activeTab === 'search' || activeTab === 'top')) ||
    (id === 'history' && activeTab === 'favorites');

  const showTip = (e: React.MouseEvent<HTMLButtonElement>, id: TabId, label: string) => {
    const rect = e.currentTarget.getBoundingClientRect();
    setHoverInfo({
      tabId: id,
      label,
      top: Math.max(8, Math.min(window.innerHeight - 165, rect.top)),
      left: Math.min(window.innerWidth - 280, rect.right + 8),
    });
  };

  const renderBtn = (item: { id: TabId; label: string; subLabel?: string; icon: string; badge?: string }, inTree: boolean) => {
    const active = isItemActive(item.id);
    const isPrimary = PRIMARY_NAV_IDS.has(item.id);
    const badgeVal = resolveBadge(item.id, item.badge);
    const displayLabel = item.label;
    const tipTitle = item.subLabel ? `${displayLabel} (${item.subLabel})` : displayLabel;
    const metaSummary = NAV_ITEM_META[item.id]?.summary;
    return (
      <button
        key={item.id}
        type="button"
        className={`z1-row z-row-item${isPrimary ? ' z1-row-primary' : ''}${inTree ? ' z1-tree-item' : ''}${active ? ' active' : ''}`}
        onClick={() => onSelectTab(item.id)}
        onMouseEnter={(e) => showTip(e, item.id, tipTitle)}
        onMouseLeave={() => setHoverInfo(null)}
        title={metaSummary ? `${tipTitle} — ${metaSummary}` : tipTitle}
      >
        <ArgusIcon name={item.icon} size={isPrimary ? 17 : 15} />
        <span className="z1-label">
          {displayLabel}
          {item.subLabel && (
            <span className="z1-sublabel" aria-hidden="true">
              {item.subLabel}
            </span>
          )}
        </span>
        {badgeVal && <span className="z1-badge tnum">{badgeVal}</span>}
      </button>
    );
  };

  const hoverMeta = hoverInfo ? NAV_ITEM_META[hoverInfo.tabId] : undefined;

  return (
    <div className="z1-list" onScroll={() => setHoverInfo(null)}>
      {treeMode && !isRail
        ? NAV_TREE_GROUPS.map((grp) => {
            const items = grp.ids.map((id) => navMap.get(id)).filter((x): x is NonNullable<typeof x> => Boolean(x));
            if (!items.length) return null;
            return (
              <div key={grp.id} className="z1-tree-group">
                <div className="z1-tree-head">
                  <span>{grp.title}</span>
                  <span className="z1-tree-tag mono">{grp.tag}</span>
                </div>
                <div className="z1-tree-branch">{items.map((item) => renderBtn(item, true))}</div>
              </div>
            );
          })
        : navList.map((item, idx) => {
            const prevItem = idx > 0 ? navList[idx - 1] : null;
            const showSep =
              Boolean(prevItem) &&
              (NAV_GROUP_OF[prevItem!.id] ?? prevItem!.id) !== (NAV_GROUP_OF[item.id] ?? item.id);
            return (
              <React.Fragment key={item.id}>
                {showSep && <div className="z1-sep" role="separator" />}
                {renderBtn(item, false)}
              </React.Fragment>
            );
          })}

      {hoverInfo && hoverMeta && (
        <div
          className="z1-nav-tooltip"
          style={{ top: hoverInfo.top, left: hoverInfo.left }}
          role="tooltip"
        >
          <div style={{ fontWeight: 600, fontSize: 12.2, color: 'var(--text)', marginBottom: 4 }}>
            {hoverInfo.label}
          </div>
          <div style={{ fontSize: 11.1, color: 'var(--text-muted)', lineHeight: 1.45, marginBottom: 6 }}>
            {hoverMeta.summary}
          </div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
            {hoverMeta.links.map((lk) => (
              <span key={lk} className="z1-nav-tooltip-chip">
                {lk}
              </span>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};

import React from 'react';
import { SETTINGS_TABS } from '../../data/argusCatalog';
import type { SettingsTabId } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiButton } from '../primitives/UiControl';

interface SettingsNavGroup {
  title: string;
  ids: SettingsTabId[];
}

const SETTINGS_NAV_GROUPS: SettingsNavGroup[] = [
  { title: 'Интерфейс', ids: ['appearance', 'layout', 'tables_panels', 'animations'] },
  { title: 'Система и сеть', ids: ['system', 'vpn', 'matrix', 'downloads', 'webdav'] },
  { title: 'Контент', ids: ['playlists', 'search_cfg', 'metadata', 'music', 'p2p', 'storage'] },
  { title: 'Сервис', ids: ['notifications', 'diagnostics', 'about'] },
];

interface SettingsRightNavProps {
  activeSubTab: SettingsTabId;
  showGlobalResults: boolean;
  query: string;
  trimmedQuery: string;
  totalHits: number;
  countsByTab: Partial<Record<SettingsTabId, number>>;
  unreadNotifications: number;
  capsulesEnabled: boolean;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
  mobileOpen: boolean;
  onCloseMobile: () => void;
  onHidePanel?: () => void;
  embedded?: boolean;
  onChangeQuery: (q: string) => void;
  onClearQuery: () => void;
  onToggleCapsules: () => void;
  onSelectSubTab: (id: SettingsTabId) => void;
}

export const SettingsRightNav: React.FC<SettingsRightNavProps> = ({
  activeSubTab,
  showGlobalResults,
  query,
  trimmedQuery,
  totalHits,
  countsByTab,
  unreadNotifications,
  capsulesEnabled,
  searchInputRef,
  mobileOpen,
  onCloseMobile,
  onHidePanel,
  embedded = false,
  onChangeQuery,
  onClearQuery,
  onToggleCapsules,
  onSelectSubTab,
}) => {
  const tabMap = new Map(SETTINGS_TABS.map((t) => [t.id, t]));

  return (
    <>
      {!embedded && mobileOpen && (
        <div
          className="settings-nav-backdrop"
          onClick={onCloseMobile}
          aria-hidden="true"
        />
      )}
      <aside
        className={`settings-right-menu${embedded ? ' embedded' : ''}${mobileOpen ? ' open' : ''}`}
        aria-label="Разделы настроек"
      >
        {/* Top bar: Search + Capsules side by side */}
        <div
          style={{
            padding: '8px 8px 6px',
            borderBottom: '1px solid var(--border)',
            background: 'var(--bg-surface)',
            display: 'flex',
            flexDirection: 'column',
            gap: 6,
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
            <div style={{ position: 'relative', flex: 1, minWidth: 0, display: 'flex', alignItems: 'center' }}>
              <input
                ref={searchInputRef}
                type="text"
                className="argus-inp"
                value={query}
                onChange={(e) => onChangeQuery(e.target.value)}
                placeholder="Поиск (Ctrl+F)"
                style={{ width: '100%', height: 26, paddingRight: trimmedQuery ? 48 : 8, fontSize: 11.5 }}
              />
              {trimmedQuery && (
                <div style={{ position: 'absolute', right: 5, display: 'flex', alignItems: 'center', gap: 3 }}>
                  <span className="tnum" style={{ fontSize: 10.2, color: 'var(--accent)', fontWeight: 600 }}>
                    {totalHits}
                  </span>
                  <button
                    type="button"
                    aria-label="Очистить поиск"
                    onClick={onClearQuery}
                    style={{
                      border: 'none',
                      background: 'transparent',
                      color: 'var(--text-muted)',
                      cursor: 'pointer',
                      fontSize: 13,
                      lineHeight: 1,
                      padding: '0 2px',
                    }}
                  >
                    ×
                  </button>
                </div>
              )}
            </div>
            <UiButton
              size="xs"
              variant={capsulesEnabled ? 'accent' : undefined}
              onClick={onToggleCapsules}
              title="Включить или выключить капсульное оформление строк настроек"
            >
              Капсулы: {capsulesEnabled ? 'Вкл' : 'Выкл'}
            </UiButton>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '0 2px', fontSize: 10.5, color: 'var(--text-dim)' }}>
            <span>Разделы настроек</span>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <span className="mono tnum">{SETTINGS_TABS.length}</span>
              {onHidePanel && (
                <button
                  type="button"
                  className="argus-btn xs"
                  style={{ height: 20, padding: '0 6px', fontSize: 10 }}
                  onClick={onHidePanel}
                  title="Скрыть правое меню (центр расширится)"
                >
                  Скрыть
                </button>
              )}
              {mobileOpen && (
                <button
                  type="button"
                  className="btn-icon"
                  style={{ width: 18, height: 18 }}
                  onClick={onCloseMobile}
                  title="Закрыть меню"
                >
                  <ArgusIcon name="x" size={12} />
                </button>
              )}
            </span>
          </div>
        </div>

        {/* All 16 grouped sections */}
        <div style={{ flex: 1, minHeight: 0, overflowY: 'auto', padding: '6px 6px 10px', display: 'flex', flexDirection: 'column', gap: 10 }}>
          {SETTINGS_NAV_GROUPS.map((grp) => (
            <div key={grp.title} style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
              <div
                style={{
                  padding: '2px 8px',
                  fontSize: 10,
                  fontWeight: 600,
                  color: 'var(--text-dim)',
                  textTransform: 'uppercase',
                  letterSpacing: '0.04em',
                }}
              >
                {grp.title}
              </div>
              {grp.ids.map((id) => {
                const t = tabMap.get(id);
                if (!t) return null;
                const active = activeSubTab === t.id && !showGlobalResults;
                const tabCount = trimmedQuery
                  ? countsByTab[t.id] ?? 0
                  : t.id === 'notifications'
                    ? unreadNotifications
                    : 0;
                return (
                  <button
                    key={t.id}
                    type="button"
                    className={`settings-nav-item${active ? ' active' : ''}`}
                    onClick={() => {
                      onSelectSubTab(t.id);
                      onCloseMobile();
                    }}
                  >
                    <ArgusIcon name={t.icon} size={13.5} />
                    <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', textAlign: 'left' }}>
                      {t.label}
                    </span>
                    {tabCount > 0 && <span className="set-tab-badge tnum">{tabCount}</span>}
                  </button>
                );
              })}
            </div>
          ))}
        </div>

        {/* Bottom quick links */}
        <div
          style={{
            padding: 6,
            borderTop: '1px solid var(--border)',
            background: 'var(--bg-surface)',
            display: 'flex',
            gap: 5,
            flexShrink: 0,
          }}
        >
          <button
            type="button"
            className="argus-btn xs"
            style={{ flex: 1, justifyContent: 'center' }}
            onClick={() => {
              onSelectSubTab('diagnostics');
              onCloseMobile();
            }}
          >
            Логи / F9
          </button>
          <button
            type="button"
            className="argus-btn xs"
            style={{ flex: 1, justifyContent: 'center' }}
            onClick={() => {
              onSelectSubTab('about');
              onCloseMobile();
            }}
          >
            О прогр.
          </button>
        </div>
      </aside>
    </>
  );
};

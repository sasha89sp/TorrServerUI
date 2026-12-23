import React, { useState } from 'react';
import { NAV_ITEMS } from '../data/argusCatalog';
import type { DesignConfig, LayoutConfig, ServiceItem, TabId, ZoneId } from '../types/argus';
import { ArgusIcon } from './ArgusIcon';
import { AsrxIconCanvas } from './AsrxIconCanvas';
import { UiSelect } from './primitives/UiControl';
import { UiSurface } from './primitives/UiSurface';

interface LeftSidebarProps {
  activeTab: TabId;
  onSelectTab: (tab: TabId) => void;
  design: DesignConfig;
  layout: LayoutConfig;
  services: ServiceItem[];
  collapsed: boolean;
  onToggleCollapse: () => void;
  onOpenZoneModal: (zone: ZoneId) => void;
  onServiceAction: (svc: ServiceItem) => void;
  hasRunningTask: boolean;
  editMode: boolean;
  narrowHide: boolean;
}

export const LeftSidebar: React.FC<LeftSidebarProps> = ({
  activeTab,
  onSelectTab,
  design,
  layout,
  services,
  collapsed,
  onToggleCollapse,
  onOpenZoneModal,
  onServiceAction,
  hasRunningTask,
  editMode,
  narrowHide,
}) => {
  const [playlist, setPlaylist] = useState('Все');
  const [powerExpanded, setPowerExpanded] = useState(false);
  const [powerModes, setPowerModes] = useState<boolean[]>([true, true, true, true, false, false]);
  const [logoHovered, setLogoHovered] = useState(false);
  const [logoReplay, setLogoReplay] = useState(0);

  if (!layout.zones.left_nav.visible || layout.nav_position === 'top') return null;
  const isRail = collapsed || narrowHide;
  const gridMode = layout.zones.left_nav.grid === 'inherit' ? design.grid.mode : layout.zones.left_nav.grid;
  const capStyle = layout.zones.left_nav.capsules === 'inherit' ? (design.capsules.enabled ? design.capsules.style : 'off') : layout.zones.left_nav.capsules;
  const z2Grid = layout.zones.quick_settings.grid === 'inherit' ? design.grid.mode : layout.zones.quick_settings.grid;
  const ic = design.icon_system;
  const logoMode =
    ic.header.idle_mode === 'scatter_hover'
      ? 'scatter_hover'
      : logoReplay > 0
        ? ic.header.hover_click_mode
        : hasRunningTask && ic.header.active_task_live
          ? 'live'
          : 'off';

  return (
    <UiSurface
      as="aside"
      id="left-sidebar"
      className={`left-sidebar${isRail ? ' rail' : ''}`}
      gridMode={gridMode}
      capsuleStyle={capStyle}
      editable={editMode}
    >
      <div className="zone-subhead">
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 22, height: 22 }}
            onClick={onToggleCollapse}
            title="Свернуть в полосу иконок (52 px)"
          >
            ≡
          </button>
          <div
            onMouseEnter={() => setLogoHovered(true)}
            onMouseLeave={() => setLogoHovered(false)}
            onClick={() => setLogoReplay((n) => n + 1)}
            style={{ cursor: 'pointer', display: 'inline-flex', alignItems: 'center', gap: 6 }}
            title="AsrX — наведите или кликните для анимации"
          >
            <AsrxIconCanvas
              size={24}
              styleId={ic.header.style}
              mode={logoMode}
              gridSize={ic.grid_size}
              seamOpacityPct={ic.seam_opacity_pct}
              enabled={ic.enabled && design.decorators.motion_level !== 'off'}
              hovered={logoHovered}
              activeTaskLive={hasRunningTask && ic.header.active_task_live}
              replayKey={logoReplay}
            />
            <span className="z1-title-txt" style={{ fontWeight: 600, color: 'var(--text)', fontSize: 12 }}>
              AsrX
            </span>
          </div>
        </div>
        <button
          type="button"
          className="btn-icon gear-btn"
          style={{ width: 20, height: 20 }}
          onClick={() => onOpenZoneModal('left_nav')}
          title="Настройки Зоны 1"
        >
          <ArgusIcon name="gear" size={12} />
        </button>
      </div>

      <div className="z1-top-pl">
        <UiSelect
          compact
          value={playlist}
          onChange={setPlaylist}
          style={{ width: '100%' }}
          options={[
            { value: 'Все', label: 'Плейлист: Все' },
            { value: 'Мой', label: 'Плейлист: Мой (154)' },
            { value: 'Общее', label: 'Плейлист: Общее' },
          ]}
        />
      </div>

      <div className="z1-list">
        {NAV_ITEMS.map((item) => {
          const active =
            activeTab === item.id ||
            (item.id === 'search_and_top' && (activeTab === 'search' || activeTab === 'top')) ||
            (item.id === 'history' && activeTab === 'favorites');
          return (
            <button
              key={item.id}
              type="button"
              className={`z1-row z-row-item${active ? ' active' : ''}`}
              onClick={() => onSelectTab(item.id)}
              title={item.label}
            >
              <ArgusIcon name={item.icon} size={15} />
              <span className="z1-label">{item.label}</span>
              {item.badge && <span className="z1-badge tnum">{item.badge}</span>}
            </button>
          );
        })}
      </div>

      {layout.zones.quick_settings.visible && (
        <UiSurface className="z2-wrap" gridMode={z2Grid} editable={editMode}>
          <div className="zone-subhead">
            <span>Зона 2 · Службы</span>
            <button
              type="button"
              className="btn-icon gear-btn"
              style={{ width: 20, height: 20 }}
              onClick={() => onOpenZoneModal('quick_settings')}
              title="Настройки Зоны 2"
            >
              <ArgusIcon name="gear" size={12} />
            </button>
          </div>
          {services.map((svc) => (
            <button
              key={svc.id}
              type="button"
              className="z2-row z-row-item"
              onClick={() => onServiceAction(svc)}
              title={svc.copy_value ? `Копировать ${svc.copy_value}` : svc.label}
            >
              <span
                className={`status-dot ${
                  svc.status === 'ok'
                    ? 'emerald'
                    : svc.status === 'accent'
                      ? 'accent'
                      : svc.status === 'warn'
                        ? 'amber'
                        : 'muted'
                }`}
              />
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {svc.label}
              </span>
              <span className="z2-val tnum">{svc.value}</span>
            </button>
          ))}
          <button
            type="button"
            className="z2-row z-row-item"
            onClick={() => setPowerExpanded((v) => !v)}
          >
            <ArgusIcon name="sliders" size={13} />
            <span>Питание / ОЗУ</span>
            <span className="z2-val tnum">
              {powerModes.filter(Boolean).length}/6 вкл {powerExpanded ? '▾' : '▸'}
            </span>
          </button>
          {powerExpanded && (
            <div className="z2-chips">
              {['Эко CPU', 'Автосон', 'Кэш RAM', 'Пауза P2P', 'Тихий трей', 'GPU off'].map((lbl, idx) => (
                <button
                  key={lbl}
                  type="button"
                  className={`argus-btn xs${powerModes[idx] ? ' accent' : ''}`}
                  onClick={() =>
                    setPowerModes((prev) => prev.map((val, i) => (i === idx ? !val : val)))
                  }
                >
                  {lbl}
                </button>
              ))}
            </div>
          )}
        </UiSurface>
      )}
    </UiSurface>
  );
};

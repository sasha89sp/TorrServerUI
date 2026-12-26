import React, { useEffect, useState } from 'react';
import { parityBridge } from '../api/parityBridge';
import { tauriBridge } from '../api/tauriBridge';
import { NAV_GROUP_OF, resolveOrderedNavItems } from '../data/argusCatalog';
import type { DesignConfig, LayoutConfig, ServiceItem, TabId, ZoneId } from '../types/argus';
import { ArgusIcon } from './ArgusIcon';
import { AsrxIconCanvas } from './AsrxIconCanvas';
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
  onRefreshService?: (svc: ServiceItem) => void;
  winProxyPorts?: { awg: number; tor: number };
  winProxyEnabled?: boolean;
  hasRunningTask: boolean;
  editMode: boolean;
  narrowHide: boolean;
  releasesCount?: number;
  downloadsCount?: number;
  trashCount?: number;
  onRight?: boolean;
  onSwapSides?: () => void;
  powerModes?: boolean[];
  onTogglePower?: (index: number, label: string) => void;
  onToast?: (msg: string) => void;
  miniAudio?: {
    title: string;
    source?: string;
    isPlaying: boolean;
    isResolving?: boolean;
    progressSec: number;
    durationSec: number;
    onTogglePlay: () => void;
    onStop: () => void;
    onPrev?: () => void;
    onNext?: () => void;
  } | null;
}

const POWER_LABELS = ['MatriX', 'Загрузки', 'Tor', 'P2P', 'Lampa', 'AWG'];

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
  onRefreshService,
  winProxyPorts,
  winProxyEnabled,
  hasRunningTask,
  editMode,
  narrowHide,
  releasesCount = 154,
  downloadsCount = 7,
  trashCount = 0,
  onRight = false,
  onSwapSides,
  powerModes: powerModesProp,
  onTogglePower,
  onToast,
  miniAudio,
}) => {
  const [powerExpanded, setPowerExpanded] = useState(false);
  const [powerModesLocal, setPowerModesLocal] = useState<boolean[]>([true, true, false, false, true, true]);
  const powerModes = powerModesProp ?? powerModesLocal;
  const [winProxyOn, setWinProxyOn] = useState(Boolean(winProxyEnabled));
  const [winProxyTarget, setWinProxyTarget] = useState<'AWG' | 'Tor'>('AWG');

  useEffect(() => {
    if (typeof winProxyEnabled === 'boolean') {
      setWinProxyOn(winProxyEnabled);
    }
  }, [winProxyEnabled]);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [logoHovered, setLogoHovered] = useState(false);
  const [logoReplay, setLogoReplay] = useState(0);
  const [dragOver, setDragOver] = useState(false);

  if (!layout.zones.left_nav.visible || layout.nav_position === 'top' || layout.active_device_profile === 'android') return null;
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
      className={`left-sidebar${isRail ? ' rail' : ''}${onRight ? ' on-right' : ''}${dragOver ? ' panel-drag-over' : ''}`}
      gridMode={gridMode}
      capsuleStyle={capStyle}
      editable={editMode}
      onDragOver={(e) => {
        if (!e.dataTransfer.types.includes('text/asrx-panel')) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
        if (!dragOver) setDragOver(true);
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDragOver(false);
      }}
      onDrop={(e) => {
        const src = e.dataTransfer.getData('text/asrx-panel');
        setDragOver(false);
        if (src === 'right' && onSwapSides) {
          e.preventDefault();
          onSwapSides();
        }
      }}
    >
      <div className="zone-subhead" style={{ height: 44, padding: isRail ? '0 2px' : '0 8px' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: isRail ? 2 : 8, minWidth: 0 }}>
          <button
            type="button"
            className="btn-icon"
            style={{ width: isRail ? 20 : 22, height: 22 }}
            onClick={onToggleCollapse}
            title="Свернуть в полосу иконок (52 px)"
          >
            ≡
          </button>
          <div
            onMouseEnter={() => setLogoHovered(true)}
            onMouseLeave={() => setLogoHovered(false)}
            onClick={() => setLogoReplay((n) => n + 1)}
            style={{ cursor: 'pointer', display: 'inline-flex', alignItems: 'center', gap: 8 }}
            title="AsrX — наведите или кликните для анимации"
          >
            <AsrxIconCanvas
              size={isRail ? 22 : 34}
              styleId={ic.header.style}
              mode={logoMode}
              gridSize={ic.grid_size}
              seamOpacityPct={ic.seam_opacity_pct}
              enabled={ic.enabled && design.decorators.motion_level !== 'off'}
              hovered={logoHovered}
              activeTaskLive={hasRunningTask && ic.header.active_task_live}
              replayKey={logoReplay}
            />
            <span className="z1-title-txt" style={{ fontWeight: 600, color: 'var(--text)', fontSize: 14 }}>
              AsrX
            </span>
          </div>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          {!isRail && onSwapSides && (
            <button
              type="button"
              draggable
              className="btn-icon gear-btn dnd-grip"
              style={{ width: 20, height: 20 }}
              onDragStart={(e) => {
                e.dataTransfer.setData('text/asrx-panel', 'left');
                e.dataTransfer.effectAllowed = 'move';
              }}
              onClick={onSwapSides}
              title="Перетащите к противоположной панели или нажмите, чтобы поменять стороны"
            >
              <ArgusIcon name="grip" size={12} />
            </button>
          )}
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
      </div>

      <div className="z1-list">
        {(() => {
          const navList = resolveOrderedNavItems(layout.nav_order);
          return navList.map((item, idx) => {
            const prevItem = idx > 0 ? navList[idx - 1] : null;
            const showSep =
              Boolean(prevItem) &&
              (NAV_GROUP_OF[prevItem!.id] ?? prevItem!.id) !== (NAV_GROUP_OF[item.id] ?? item.id);
            const active =
              activeTab === item.id ||
              (item.id === 'search_and_top' && (activeTab === 'search' || activeTab === 'top')) ||
              (item.id === 'history' && activeTab === 'favorites');
            const badgeVal =
              item.id === 'releases'
                ? String(releasesCount)
                : item.id === 'offline_downloads'
                  ? String(downloadsCount)
                  : item.id === 'trash'
                    ? trashCount > 0
                      ? String(trashCount)
                      : undefined
                    : item.badge;
            return (
              <React.Fragment key={item.id}>
                {showSep && <div className="z1-sep" role="separator" />}
                <button
                  type="button"
                  className={`z1-row z-row-item${active ? ' active' : ''}`}
                  onClick={() => onSelectTab(item.id)}
                  title={item.label}
                >
                  <ArgusIcon name={item.icon} size={15} />
                  <span className="z1-label">{item.label}</span>
                  {badgeVal && <span className="z1-badge tnum">{badgeVal}</span>}
                </button>
              </React.Fragment>
            );
          });
        })()}
      </div>

      {miniAudio && (
        <div
          style={{
            margin: isRail ? '4px 4px 2px' : '4px 6px 2px',
            padding: isRail ? '4px 2px' : '5px 7px',
            borderRadius: 'var(--radius)',
            background: 'var(--bg-elevated)',
            border: '1px solid var(--border-soft)',
            display: 'flex',
            flexDirection: 'column',
            gap: 3,
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 4, justifyContent: isRail ? 'center' : 'space-between' }}>
            {!isRail && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, flex: 1, minWidth: 0 }}>
                {miniAudio.source && (
                  <span
                    className="mono"
                    style={{
                      fontSize: 9.2,
                      padding: '0 4px',
                      borderRadius: 4,
                      background: 'rgba(var(--accent-rgb), 0.16)',
                      color: 'var(--accent)',
                      flexShrink: 0,
                      lineHeight: 1.4,
                    }}
                  >
                    {miniAudio.source}
                  </span>
                )}
                <span
                  style={{
                    fontSize: 10.6,
                    fontWeight: 600,
                    color: 'var(--text)',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    flex: 1,
                    minWidth: 0,
                  }}
                  title={miniAudio.source ? `[${miniAudio.source}] ${miniAudio.title}` : miniAudio.title}
                >
                  {miniAudio.title}
                </span>
              </div>
            )}
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 2, flexShrink: 0 }}>
              {!isRail && miniAudio.onPrev && (
                <button
                  type="button"
                  className="btn-icon"
                  style={{ width: 18, height: 18 }}
                  onClick={miniAudio.onPrev}
                  title="Предыдущий трек"
                >
                  <ArgusIcon name="skip-back" size={10} />
                </button>
              )}
              <button
                type="button"
                className="btn-icon"
                style={{ width: 20, height: 20, color: miniAudio.isPlaying ? 'var(--accent)' : undefined }}
                onClick={miniAudio.onTogglePlay}
                title={miniAudio.isPlaying ? 'Пауза' : 'Воспроизвести'}
              >
                <ArgusIcon name={miniAudio.isResolving ? 'clock' : miniAudio.isPlaying ? 'pause' : 'play'} size={11} />
              </button>
              {!isRail && miniAudio.onNext && (
                <button
                  type="button"
                  className="btn-icon"
                  style={{ width: 18, height: 18 }}
                  onClick={miniAudio.onNext}
                  title="Следующий трек"
                >
                  <ArgusIcon name="skip-forward" size={10} />
                </button>
              )}
              {!isRail && (
                <button
                  type="button"
                  className="btn-icon"
                  style={{ width: 18, height: 18 }}
                  onClick={miniAudio.onStop}
                  title="Остановить"
                >
                  <ArgusIcon name="square" size={9} />
                </button>
              )}
            </div>
          </div>
          <div style={{ height: 2, borderRadius: 2, background: 'var(--border)', overflow: 'hidden' }}>
            <div
              style={{
                height: '100%',
                width: `${
                  miniAudio.durationSec > 0
                    ? Math.max(0, Math.min(100, (miniAudio.progressSec / miniAudio.durationSec) * 100))
                    : miniAudio.isPlaying
                      ? 30
                      : 0
                }%`,
                background: 'var(--accent)',
              }}
            />
          </div>
        </div>
      )}

      {layout.zones.quick_settings.visible && (
        <UiSurface className="z2-wrap" gridMode={z2Grid} editable={editMode}>
          <div className="zone-subhead">
            <span>Браузер · Службы</span>
            <span style={{ fontSize: 9.8, color: 'var(--text-dim)', marginRight: 4 }}>AWG/Tor</span>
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
          {services.map((svc) => {
            const isCopied = copiedId === svc.id;
            const showRefresh = svc.id === 'matrix' || svc.id === 'rqbit';
            const triggerCopy = () => {
              onServiceAction(svc);
              if (svc.copy_value) {
                setCopiedId(svc.id);
                window.setTimeout(() => setCopiedId((cur) => (cur === svc.id ? null : cur)), 1400);
              }
            };
            return (
              <div key={svc.id} className="z2-row z-row-item" style={{ paddingRight: 4, gap: 4 }}>
                <button
                  type="button"
                  onClick={triggerCopy}
                  title={svc.copy_value ? `Копировать ${svc.copy_value}` : svc.label}
                  style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, minWidth: 0, background: 'none', border: 'none', color: 'inherit', padding: 0, cursor: 'pointer', textAlign: 'left' }}
                >
                  <span
                    className={`status-dot ${
                      svc.status === 'ok' ? 'emerald' : svc.status === 'accent' ? 'accent' : svc.status === 'warn' ? 'amber' : 'muted'
                    }`}
                  />
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {svc.label}
                  </span>
                  <span className="z2-val tnum">{svc.value}</span>
                </button>
                <div style={{ width: 38, flexShrink: 0, display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 2 }}>
                  {svc.copy_value && (
                    <button
                      type="button"
                      className="btn-icon"
                      style={{ width: 18, height: 18, color: isCopied ? 'var(--emerald)' : undefined }}
                      onClick={triggerCopy}
                      title={isCopied ? 'Скопировано' : `Копировать ${svc.copy_value}`}
                    >
                      <ArgusIcon name={isCopied ? 'check' : 'copy'} size={10} />
                    </button>
                  )}
                  {showRefresh && (
                    <button
                      type="button"
                      className="btn-icon"
                      style={{ width: 18, height: 18 }}
                      onClick={() => (onRefreshService ? onRefreshService(svc) : onServiceAction(svc))}
                      title="Обновить статус"
                    >
                      <ArgusIcon name="refresh" size={10} />
                    </button>
                  )}
                </div>
              </div>
            );
          })}
          <button
            type="button"
            className="z2-row z-row-item"
            onClick={() => setPowerExpanded((v) => !v)}
          >
            <ArgusIcon name="sliders" size={13} />
            <span>Питание / ОЗУ</span>
            <span className="z2-val tnum" style={{ color: 'var(--emerald)' }}>
              {powerModes.filter(Boolean).length}/6 вкл {powerExpanded ? '▾' : '▸'}
            </span>
          </button>
          {powerExpanded && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4, padding: '4px 6px 6px' }}>
              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 4 }}>
                {POWER_LABELS.map((lbl, idx) => (
                  <button
                    key={lbl}
                    type="button"
                    className={`argus-btn xs${powerModes[idx] ? ' accent' : ''}`}
                    style={{ fontSize: 9.8, padding: '2px 4px', justifyContent: 'center' }}
                    onClick={() => {
                      if (onTogglePower) {
                        onTogglePower(idx, lbl);
                      } else {
                        setPowerModesLocal((prev) => prev.map((val, i) => (i === idx ? !val : val)));
                      }
                    }}
                  >
                    {powerModes[idx] ? '● ' : '○ '}{lbl}
                  </button>
                ))}
              </div>
              <div style={{ display: 'flex', gap: 4 }}>
                <button
                  type="button"
                  className={`argus-btn xs${winProxyOn ? ' primary' : ''}`}
                  style={{ flex: 1, fontSize: 9.8, justifyContent: 'center' }}
                  onClick={async () => {
                    const next = !winProxyOn;
                    const port = winProxyTarget === 'Tor' ? (winProxyPorts?.tor ?? 10809) : (winProxyPorts?.awg ?? 10808);
                    if (tauriBridge.isTauri()) {
                      try {
                        await parityBridge.setWindowsSystemProxy(next, `127.0.0.1:${port}`);
                        setWinProxyOn(next);
                        onToast?.(
                          next
                            ? `Системный прокси ОС включён (${winProxyTarget}: 127.0.0.1:${port})`
                            : 'Системный прокси ОС выключен'
                        );
                      } catch (err) {
                        onToast?.(`Ошибка Win Прокси: ${err instanceof Error ? err.message : String(err)}`);
                      }
                      return;
                    }
                    setWinProxyOn(next);
                    onToast?.(`Win Прокси: ${next ? 'Вкл' : 'Выкл'} (${winProxyTarget})`);
                  }}
                >
                  Win Прокси: {winProxyOn ? 'Вкл' : 'Выкл'}
                </button>
                <select
                  className="argus-inp"
                  value={winProxyTarget}
                  onChange={(e) => setWinProxyTarget(e.target.value as 'AWG' | 'Tor')}
                  style={{ height: 22, fontSize: 9.8, padding: '0 4px', minWidth: 78 }}
                  title="Цель и порт системного прокси ОС"
                  aria-label="Цель системного прокси ОС"
                >
                  <option value="AWG">Amnezia :{winProxyPorts?.awg ?? 10808}</option>
                  <option value="Tor">Tor :{winProxyPorts?.tor ?? 10809}</option>
                </select>
              </div>
            </div>
          )}
        </UiSurface>
      )}
    </UiSurface>
  );
};

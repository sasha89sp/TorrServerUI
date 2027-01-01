import React, { useEffect, useState } from 'react';
import { parityBridge } from '../api/parityBridge';
import { tauriBridge } from '../api/tauriBridge';
import { loadNavTreeMode, saveNavTreeMode } from '../data/navTreeMeta';
import { SIDEBAR_POWER_EVENT, SIDEBAR_POWER_EXPANDED_KEY } from '../utils/presetDesignSanitize';
import type { DesignConfig, LayoutConfig, LeftBlockKey, ServiceItem, TabId, ZoneId } from '../types/argus';
import { ArgusIcon } from './ArgusIcon';
import { AsrxIconCanvas } from './AsrxIconCanvas';
import { SidebarNavList } from './SidebarNavList';
import { UiSurface } from './primitives/UiSurface';
import { SidebarMiniPlayer, type MiniAudioProps } from './workspace/SidebarMiniPlayer';

interface LeftSidebarProps {
  activeTab: TabId;
  onSelectTab: (tab: TabId) => void;
  design: DesignConfig;
  layout: LayoutConfig;
  services: ServiceItem[];
  collapsed: boolean;
  onToggleCollapse: () => void;
  onOpenZoneModal: (zone: ZoneId) => void;
  onHideSidebar?: () => void;
  onToggleLeftBlock?: (block: LeftBlockKey, visible: boolean) => void;
  onServiceAction: (svc: ServiceItem) => void;
  onRefreshService?: (svc: ServiceItem) => void;
  winProxyPorts?: { awg: number; tor: number };
  winProxyEnabled?: boolean;
  winProxyTarget?: 'AWG' | 'Tor';
  onChangeWinProxyEnabled?: (next: boolean) => void;
  onChangeWinProxyTarget?: (next: 'AWG' | 'Tor') => void;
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
  miniAudio?: MiniAudioProps | null;
  closingPreview?: boolean;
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
  onHideSidebar,
  onToggleLeftBlock,
  onServiceAction,
  onRefreshService,
  winProxyPorts,
  winProxyEnabled,
  winProxyTarget: winProxyTargetProp,
  onChangeWinProxyEnabled,
  onChangeWinProxyTarget,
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
  closingPreview = false,
}) => {
  const [powerExpanded, setPowerExpanded] = useState<boolean>(() => {
    try {
      return localStorage.getItem('asrx.sidebar_power_expanded') === '1';
    } catch {
      return false;
    }
  });
  const [powerModesLocal, setPowerModesLocal] = useState<boolean[]>([true, true, false, false, true, true]);
  const powerModes = powerModesProp ?? powerModesLocal;
  const [winProxyOnLocal, setWinProxyOnLocal] = useState(Boolean(winProxyEnabled));
  const [winProxyTargetLocal, setWinProxyTargetLocal] = useState<'AWG' | 'Tor'>('AWG');
  const winProxyOn = typeof winProxyEnabled === 'boolean' ? winProxyEnabled : winProxyOnLocal;
  const winProxyTarget = winProxyTargetProp ?? winProxyTargetLocal;
  const setWinProxyOn = (next: boolean) => {
    setWinProxyOnLocal(next);
    onChangeWinProxyEnabled?.(next);
  };
  const setWinProxyTarget = (next: 'AWG' | 'Tor') => {
    setWinProxyTargetLocal(next);
    onChangeWinProxyTarget?.(next);
  };
  const [treeMode, setTreeMode] = useState<boolean>(() => loadNavTreeMode());

  useEffect(() => {
    const onTree = (e: Event) => {
      setTreeMode(Boolean((e as CustomEvent<boolean>).detail));
    };
    const onPower = (e: Event) => {
      setPowerExpanded(Boolean((e as CustomEvent<boolean>).detail));
    };
    window.addEventListener('asrx:nav-tree-mode', onTree);
    window.addEventListener(SIDEBAR_POWER_EVENT, onPower);
    return () => {
      window.removeEventListener('asrx:nav-tree-mode', onTree);
      window.removeEventListener(SIDEBAR_POWER_EVENT, onPower);
    };
  }, []);

  useEffect(() => {
    if (typeof winProxyEnabled === 'boolean') {
      setWinProxyOnLocal(winProxyEnabled);
    }
  }, [winProxyEnabled]);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [logoHovered, setLogoHovered] = useState(false);
  const [logoReplay, setLogoReplay] = useState(0);
  const [logoBurstActive, setLogoBurstActive] = useState(false);
  const [dragOver, setDragOver] = useState(false);

  useEffect(() => {
    if (logoReplay <= 0) return;
    setLogoBurstActive(true);
    const id = window.setTimeout(() => setLogoBurstActive(false), 1800);
    return () => window.clearTimeout(id);
  }, [logoReplay]);

  if (!layout.zones.left_nav.visible || layout.nav_position === 'top' || layout.active_device_profile === 'android') return null;
  const isRail = collapsed || narrowHide;
  const gridMode = layout.zones.left_nav.grid === 'inherit' ? design.grid.mode : layout.zones.left_nav.grid;
  const capStyle = layout.zones.left_nav.capsules === 'inherit' ? (design.capsules.enabled ? design.capsules.style : 'off') : layout.zones.left_nav.capsules;
  const z2Grid = layout.zones.quick_settings.grid === 'inherit' ? design.grid.mode : layout.zones.quick_settings.grid;
  const showNavBlock = layout.left_blocks?.nav !== false;
  const showAudioBlock = layout.left_blocks?.audio !== false;
  const showQuickBlock = layout.left_blocks?.quick_panel !== false && layout.zones.quick_settings.visible;
  const hiddenBlocks: { key: LeftBlockKey; label: string }[] = [
    ...(!showNavBlock ? [{ key: 'nav' as const, label: 'Разделы' }] : []),
    ...(!showAudioBlock ? [{ key: 'audio' as const, label: 'Плеер' }] : []),
    ...(!showQuickBlock && layout.zones.quick_settings.visible ? [{ key: 'quick_panel' as const, label: 'Быстрая' }] : []),
  ];
  const ic = design.icon_system;
  const logoMode =
    ic.header.idle_mode === 'scatter_hover'
      ? 'scatter_hover'
      : logoBurstActive
        ? ic.header.hover_click_mode
        : hasRunningTask && ic.header.active_task_live && logoHovered
          ? 'live'
          : 'off';

  return (
    <UiSurface
      as="aside"
      id="left-sidebar"
      className={`left-sidebar${isRail ? ' rail' : ''}${onRight ? ' on-right' : ''}${dragOver ? ' panel-drag-over' : ''}${closingPreview ? ' closing-preview' : ''}`}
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
        <div style={{ display: 'flex', alignItems: 'center', gap: isRail ? 2 : 6, minWidth: 0 }}>
          {!isRail && onHideSidebar && (
            <button
              type="button"
              className="btn-icon"
              style={{ width: 22, height: 22, color: 'var(--text-muted)' }}
              onClick={onHideSidebar}
              title="Скрыть левое меню (центр расширится)"
              aria-label="Скрыть левое меню"
              data-log-action="sidebar:hide-left"
            >
              <ArgusIcon name="chevron-left" size={13} />
            </button>
          )}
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
          {!isRail && (
            <button
              type="button"
              className={`btn-icon gear-btn${treeMode ? ' accent' : ''}`}
              style={{ width: 20, height: 20, color: treeMode ? 'var(--accent)' : undefined }}
              onClick={() => {
                const next = !treeMode;
                setTreeMode(next);
                saveNavTreeMode(next);
              }}
              title={treeMode ? 'Дерево связей: Вкл (нажмите для плоского списка)' : 'Дерево связей: Выкл (нажмите, чтобы показать связи модулей)'}
            >
              <ArgusIcon name="layers" size={12} />
            </button>
          )}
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
            title="Настройки левого меню в Настройках"
          >
            <ArgusIcon name="gear" size={12} />
          </button>
        </div>
      </div>

      {/* Block 1: Разделы */}
      {showNavBlock && (
        <div style={{ display: 'flex', flexDirection: 'column', flex: 1, minHeight: 0 }}>
          {!isRail && (
            <div className="zone-subhead">
              <span>Разделы</span>
              {onToggleLeftBlock && (
                <button
                  type="button"
                  className="slot-hide-btn"
                  onClick={() => onToggleLeftBlock('nav', false)}
                  title="Скрыть блок «Разделы»"
                >
                  Скрыть
                </button>
              )}
            </div>
          )}
          <SidebarNavList
            activeTab={activeTab}
            layout={layout}
            isRail={isRail}
            treeMode={treeMode}
            releasesCount={releasesCount}
            downloadsCount={downloadsCount}
            trashCount={trashCount}
            onSelectTab={onSelectTab}
          />
        </div>
      )}

      {!showNavBlock && <div style={{ flex: 1 }} />}

      {/* Block 2: Аудиоплеер */}
      {showAudioBlock && (
        <div style={{ borderTop: '1px solid var(--border-soft)', flexShrink: 0 }}>
          {!isRail && (
            <div className="zone-subhead">
              <span>Аудиоплеер</span>
              {onToggleLeftBlock && (
                <button
                  type="button"
                  className="slot-hide-btn"
                  onClick={() => onToggleLeftBlock('audio', false)}
                  title="Скрыть блок «Аудиоплеер»"
                >
                  Скрыть
                </button>
              )}
            </div>
          )}
          {miniAudio ? (
            <SidebarMiniPlayer miniAudio={miniAudio} isRail={isRail} />
          ) : !isRail ? (
            <div style={{ padding: '7px 10px', fontSize: 10.6, color: 'var(--text-dim)' }}>
              Плеер готов — выберите трек
            </div>
          ) : null}
        </div>
      )}

      {/* Block 3: Быстрая панель */}
      {showQuickBlock && (
        <UiSurface className="z2-wrap" gridMode={z2Grid} editable={editMode}>
          <div className="zone-subhead">
            <span>Браузер · Службы</span>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>AWG/Tor</span>
              {onToggleLeftBlock && (
                <button
                  type="button"
                  className="slot-hide-btn"
                  onClick={() => onToggleLeftBlock('quick_panel', false)}
                  title="Скрыть «Быструю панель»"
                >
                  Скрыть
                </button>
              )}
              <button
                type="button"
                className="btn-icon gear-btn"
                style={{ width: 20, height: 20 }}
                onClick={() => onOpenZoneModal('quick_settings')}
                title="Настройки быстрой панели в Настройках"
              >
                <ArgusIcon name="gear" size={12} />
              </button>
            </div>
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
            onClick={() =>
              setPowerExpanded((v) => {
                const next = !v;
                try {
                  localStorage.setItem(SIDEBAR_POWER_EXPANDED_KEY, next ? '1' : '0');
                } catch {
                  // Ignore quota errors
                }
                return next;
              })
            }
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

      {!isRail && hiddenBlocks.length > 0 && onToggleLeftBlock && (
        <div
          style={{
            padding: '5px 8px',
            borderTop: '1px solid var(--border-soft)',
            background: 'var(--bg-chrome)',
            display: 'flex',
            flexWrap: 'wrap',
            alignItems: 'center',
            gap: 4,
            flexShrink: 0,
          }}
        >
          <span style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>Скрыто:</span>
          {hiddenBlocks.map((b) => (
            <button
              key={b.key}
              type="button"
              className="slot-restore-pill"
              onClick={() => onToggleLeftBlock(b.key, true)}
              title={`Вернуть блок «${b.label}»`}
            >
              + {b.label}
            </button>
          ))}
        </div>
      )}
    </UiSurface>
  );
};

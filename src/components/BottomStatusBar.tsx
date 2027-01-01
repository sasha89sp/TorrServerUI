import React, { useEffect, useMemo, useRef, useState } from 'react';
import { DEFAULT_WORKSPACE_PRESETS } from '../data/argusCatalog';
import type {
  ActivityEvent,
  BottomStatusWidgetId,
  DesignConfig,
  LayoutConfig,
  LiveTelemetry,
  ServiceItem,
  WorkspacePreset,
} from '../types/argus';
import { buildFullSessionLogText, copyTextToClipboard, hasActiveRunningTask } from '../utils/activityFormat';
import { logUiAction } from '../utils/activityLogger';
import { ArgusIcon } from './ArgusIcon';
import { UiStatusWidget } from './primitives/UiStatusWidget';
import { UiSurface } from './primitives/UiSurface';
import { VersionUpdateButton } from './VersionUpdateButton';
import {
  BottomMiniPlayerWidget,
  BottomPowerWidget,
  BottomServicesWidget,
} from './workspace/QuickStatusPopovers';
import type { MiniAudioProps } from './workspace/SidebarMiniPlayer';
import { VpnSpeedBottomChip } from './workspace/VpnTrafficWidget';

export const DEFAULT_BOTTOM_WIDGETS: BottomStatusWidgetId[] = [
  'online',
  'services',
  'power',
  'awg',
  'vpn_speed',
  'tor',
  'webdav',
  'lampa_tv',
  'mini_player',
  'activity',
  'cpu_ram',
  'profile',
  'version',
];

export interface LampaSortStatusBadge {
  mode: 'new' | 'name' | 'seeds' | 'size' | 'kp' | 'manual';
  desc: boolean;
  playlistName: string;
  shortValue: string;
  isFallback: boolean;
  tableColId: string;
  detailText: string;
}

interface BottomStatusBarProps {
  isTauri: boolean;
  appVersion?: string;
  telemetry: LiveTelemetry;
  speedHistory: number[];
  design: DesignConfig;
  layout: LayoutConfig;
  events: ActivityEvent[];
  lampaSortStatus?: LampaSortStatusBadge;
  services?: ServiceItem[];
  onServiceAction?: (svc: ServiceItem) => void;
  onRefreshService?: (svc: ServiceItem) => void;
  powerModes?: boolean[];
  onTogglePower?: (index: number, label: string) => void;
  winProxyEnabled?: boolean;
  winProxyTarget?: 'AWG' | 'Tor';
  winProxyPorts?: { awg: number; tor: number };
  onChangeWinProxyEnabled?: (next: boolean) => void;
  onChangeWinProxyTarget?: (next: 'AWG' | 'Tor') => void;
  miniAudio?: MiniAudioProps | null;
  onReorderWidgets?: (nextIds: BottomStatusWidgetId[]) => void;
  onToggleTracePopover: () => void;
  onApplyPreset: (preset: WorkspacePreset) => void;
  onOpenLayoutPresets?: () => void;
  onOpenLampaSettings?: () => void;
  onOpenVpnSettings?: () => void;
  onToggleAwg: () => void;
  onOpenSettings?: () => void;
  onToast?: (msg: string) => void;
  sessionShotCount?: number;
  onCopySessionScreenshot?: () => void;
  editMode: boolean;
}

function fmtSpeedShort(bps: number): string {
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} МБ/с`;
  if (bps >= 1_000) return `${Math.round(bps / 1_000)} КБ/с`;
  return `${bps} Б/с`;
}

export const BottomStatusBar: React.FC<BottomStatusBarProps> = ({
  isTauri,
  appVersion = '1.7.10',
  telemetry,
  speedHistory,
  design,
  layout,
  events,
  lampaSortStatus,
  services = [],
  onServiceAction,
  onRefreshService,
  powerModes = [true, true, false, false, true, true],
  onTogglePower,
  winProxyEnabled = false,
  winProxyTarget = 'AWG',
  winProxyPorts,
  onChangeWinProxyEnabled,
  onChangeWinProxyTarget,
  miniAudio = null,
  onReorderWidgets,
  onToggleTracePopover,
  onApplyPreset,
  onOpenLayoutPresets,
  onOpenLampaSettings,
  onOpenVpnSettings,
  onToggleAwg,
  onOpenSettings,
  onToast,
  sessionShotCount = 0,
  onCopySessionScreenshot,
  editMode,
}) => {
  const [copiedSession, setCopiedSession] = useState(false);
  const [presetMenuOpen, setPresetMenuOpen] = useState(false);
  const [presetMenuPos, setPresetMenuPos] = useState<{ bottom: number; right: number }>({
    bottom: 34,
    right: 12,
  });
  const copyTimerRef = useRef<number | null>(null);
  const presetBtnRef = useRef<HTMLButtonElement | null>(null);
  const presetMenuRef = useRef<HTMLDivElement | null>(null);

  const barRef = useRef<HTMLDivElement | null>(null);
  const [draggingId, setDraggingId] = useState<BottomStatusWidgetId | null>(null);
  const [dropTarget, setDropTarget] = useState<{ id: BottomStatusWidgetId; side: 'before' | 'after' } | null>(null);
  const dragStateRef = useRef<{
    id: BottomStatusWidgetId;
    startX: number;
    active: boolean;
    drop: { id: BottomStatusWidgetId; side: 'before' | 'after' } | null;
  } | null>(null);
  const suppressClickUntilRef = useRef(0);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
      dragStateRef.current = null;
    };
  }, []);

  useEffect(() => {
    if (!presetMenuOpen) return;
    const onDocDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        presetMenuRef.current?.contains(target) ||
        presetBtnRef.current?.contains(target)
      ) {
        return;
      }
      setPresetMenuOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setPresetMenuOpen(false);
    };
    document.addEventListener('mousedown', onDocDown);
    window.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDocDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [presetMenuOpen]);

  const presets: WorkspacePreset[] =
    layout.workspace_presets && layout.workspace_presets.length > 0
      ? layout.workspace_presets
      : DEFAULT_WORKSPACE_PRESETS;
  const activePresetId = layout.active_workspace_preset_id || presets[0]?.id || 'main';
  const activePreset = presets.find((p) => p.id === activePresetId) || presets[0];

  const handleTogglePresetMenu = () => {
    if (!presetMenuOpen && presetBtnRef.current) {
      const rect = presetBtnRef.current.getBoundingClientRect();
      const bottom = Math.max(28, window.innerHeight - rect.top + 6);
      const right = Math.max(8, Math.min(window.innerWidth - 228, window.innerWidth - rect.right));
      setPresetMenuPos({ bottom, right });
    }
    setPresetMenuOpen((v) => !v);
  };

  const handleCopySession = () => {
    void buildFullSessionLogText(events).then(async ({ text, count }) => {
      const res = await copyTextToClipboard(text);
      if (!res.ok) {
        onToast?.(`Не удалось скопировать сессию: ${res.error ?? 'ошибка буфера'}`);
        return;
      }
      setCopiedSession(true);
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => setCopiedSession(false), 1600);
      onToast?.(`Скопирована сессия с паспортом (${count} строк)`);
    });
  };

  const gridMode =
    layout.zones.bottom_status.grid === 'inherit'
      ? design.grid.mode
      : layout.zones.bottom_status.grid;
  const activeWidgets =
    layout.bottom_status_widgets && layout.bottom_status_widgets.length > 0
      ? layout.bottom_status_widgets
      : DEFAULT_BOTTOM_WIDGETS;
  const activeWidgetsRef = useRef(activeWidgets);
  activeWidgetsRef.current = activeWidgets;
  const onReorderRef = useRef(onReorderWidgets);
  onReorderRef.current = onReorderWidgets;
  const dragCleanupRef = useRef<(() => void) | null>(null);

  useEffect(() => () => {
    dragCleanupRef.current?.();
    dragCleanupRef.current = null;
  }, []);

  const latest = events[events.length - 1];
  const hasRunning = useMemo(() => hasActiveRunningTask(events), [events]);
  const actText = latest
    ? `${latest.action_title} · ${latest.duration_ms} мс`
    : 'Ожидание операций';

  const handleWidgetPointerDown = (id: BottomStatusWidgetId, e: React.PointerEvent<HTMLDivElement>) => {
    if (!onReorderRef.current) return;
    if (e.pointerType !== 'mouse' || e.button !== 0) return;

    dragStateRef.current = {
      id,
      startX: e.clientX,
      active: false,
      drop: null,
    };

    const onMove = (ev: PointerEvent) => {
      const cur = dragStateRef.current;
      if (!cur) return;
      if (!cur.active) {
        if (Math.abs(ev.clientX - cur.startX) < 6) return;
        cur.active = true;
        setDraggingId(cur.id);
      }
      const container = barRef.current;
      if (!container) return;
      const items = Array.from(container.querySelectorAll<HTMLElement>('[data-bottom-widget-id]')).filter(
        (el) => el.dataset.bottomWidgetId !== cur.id
      );
      if (items.length === 0) {
        cur.drop = null;
        setDropTarget(null);
        return;
      }
      let nextDrop: { id: BottomStatusWidgetId; side: 'before' | 'after' } = {
        id: items[items.length - 1].dataset.bottomWidgetId as BottomStatusWidgetId,
        side: 'after',
      };
      for (const el of items) {
        const rect = el.getBoundingClientRect();
        if (ev.clientX < rect.left + rect.width / 2) {
          nextDrop = { id: el.dataset.bottomWidgetId as BottomStatusWidgetId, side: 'before' };
          break;
        }
      }
      cur.drop = nextDrop;
      setDropTarget((prev) =>
        prev && prev.id === nextDrop.id && prev.side === nextDrop.side ? prev : nextDrop
      );
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', cleanup);
      dragCleanupRef.current = null;
      dragStateRef.current = null;
      setDraggingId(null);
      setDropTarget(null);
    };
    dragCleanupRef.current?.();
    dragCleanupRef.current = cleanup;

    const onUp = () => {
      const cur = dragStateRef.current;
      cleanup();
      if (!cur || !cur.active) return;
      suppressClickUntilRef.current = Date.now() + 180;
      if (!cur.drop) return;
      const list = activeWidgetsRef.current;
      if (!list.includes(cur.id)) return;
      const without = list.filter((x) => x !== cur.id);
      const targetIdx = without.indexOf(cur.drop.id);
      if (targetIdx < 0) return;
      const insertAt = cur.drop.side === 'before' ? targetIdx : targetIdx + 1;
      const next = [...without];
      next.splice(insertAt, 0, cur.id);
      if (next.every((v, i) => v === list[i])) return;
      logUiAction(
        'Виджеты',
        'ok',
        'Переставлен виджет нижнего статус-бара',
        `${cur.id} → ${cur.drop.side}:${cur.drop.id} (pos ${insertAt})`
      );
      onReorderRef.current?.(next);
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', cleanup);
  };

  const handleWidgetClickCapture = (e: React.MouseEvent<HTMLDivElement>) => {
    if (Date.now() < suppressClickUntilRef.current) {
      e.preventDefault();
      e.stopPropagation();
    }
  };

  const renderWidget = (id: BottomStatusWidgetId) => {
    switch (id) {
      case 'online':
        return (
          <UiStatusWidget
            dot
            tone={isTauri ? (telemetry.online ? 'emerald' : 'amber') : 'amber'}
            value={
              isTauri
                ? telemetry.online
                  ? `Online · ${telemetry.server_url}`
                  : `MatriX выкл · ${telemetry.server_url}`
                : 'Preview · Mock IPC'
            }
            title={
              isTauri
                ? telemetry.online
                  ? 'TorrServer MatriX отвечает и готов к работе'
                  : 'MatriX не запущен или не отвечает — нажмите ○ MatriX слева'
                : 'Автономный предпросмотр без Rust-процесса'
            }
          />
        );
      case 'services':
        if (!onServiceAction) return null;
        return (
          <BottomServicesWidget
            services={services}
            onServiceAction={onServiceAction}
            onRefreshService={onRefreshService}
          />
        );
      case 'power':
        if (!onTogglePower) return null;
        return (
          <BottomPowerWidget
            powerModes={powerModes}
            onTogglePower={onTogglePower}
            winProxyOn={winProxyEnabled}
            winProxyTarget={winProxyTarget}
            winProxyPorts={winProxyPorts}
            onChangeWinProxyOn={(next) => onChangeWinProxyEnabled?.(next)}
            onChangeWinProxyTarget={(next) => onChangeWinProxyTarget?.(next)}
            onToast={onToast}
          />
        );
      case 'mini_player':
        return <BottomMiniPlayerWidget miniAudio={miniAudio} />;
      case 'awg':
        return (
          <UiStatusWidget
            label="AWG"
            value={telemetry.awg_mode === 'on' ? 'Вкл' : telemetry.awg_mode === 'auto' ? 'Авто' : 'Выкл'}
            tone={telemetry.awg_mode === 'off' ? 'default' : 'accent'}
            onClick={onToggleAwg}
          />
        );
      case 'tor':
        return (
          <UiStatusWidget
            label="Tor"
            value={telemetry.tor_on ? 'Вкл' : 'Выкл'}
            tone={telemetry.tor_on ? 'emerald' : 'default'}
          />
        );
      case 'webdav':
        return (
          <UiStatusWidget
            label="WebDAV"
            value={`rev. ${telemetry.webdav_rev}`}
            className="sb-hide-xs"
          />
        );
      case 'lampa_tv': {
        const val = lampaSortStatus?.shortValue ?? 'Все · Новые ↓';
        const isFb = Boolean(lampaSortStatus?.isFallback);
        const toneColor = isFb ? 'var(--amber)' : 'var(--accent)';
        const tip =
          lampaSortStatus?.detailText ||
          'Сортировка Lampa TV (:8091): Все раздачи · По дате (новые → старые). Аудио-раздачи скрываются на ТВ автоматически. Нажмите для настроек.';
        return (
          <button
            type="button"
            className="sb-chip clickable"
            onClick={onOpenLampaSettings ?? onOpenSettings}
            title={tip}
            data-log-action="Статус сортировки Lampa TV"
            style={{ gap: 5 }}
          >
            <span style={{ color: toneColor, display: 'inline-flex', alignItems: 'center' }}>
              <ArgusIcon name="tv" size={12} />
            </span>
            <span className="sb-hide-xs">Lampa:</span>
            <strong className="tnum" style={{ color: toneColor }}>
              {val}
            </strong>
          </button>
        );
      }
      case 'speed_spark': {
        const bars = speedHistory.slice(-8);
        const maxVal = Math.max(1, ...bars);
        return (
          <div className="sb-chip sb-hide-xs" style={{ gap: 6 }}>
            <span className="tstrip-spark" style={{ height: 12 }}>
              {bars.map((v, i) => (
                <span
                  key={i}
                  className="tstrip-bar"
                  style={{
                    width: 2,
                    height: v > 0 ? `${Math.max(20, Math.round((v / maxVal) * 100))}%` : '14%',
                    opacity: v > 0 ? 1 : 0.28,
                  }}
                />
              ))}
            </span>
            <span className="mono tnum" style={{ color: 'var(--emerald)' }}>
              ↓ {fmtSpeedShort(telemetry.dl_bps)}
            </span>
            <span className="mono tnum">↑ {fmtSpeedShort(telemetry.ul_bps)}</span>
          </div>
        );
      }
      case 'vpn_speed':
        return (
          <VpnSpeedBottomChip
            telemetry={telemetry}
            onOpenVpnSettings={onOpenVpnSettings}
            onToast={onToast}
          />
        );
      case 'activity':
        return (
          <div className="sb-chip" style={{ padding: 0, gap: 0 }}>
            <UiStatusWidget
              dot
              pulse={hasRunning}
              tone={
                hasRunning
                  ? 'accent'
                  : latest?.status === 'error'
                    ? 'rose'
                    : latest?.status === 'warn'
                      ? 'amber'
                      : 'emerald'
              }
              value={actText}
              onClick={onToggleTracePopover}
              className="sb-act-cell sb-hide-xs"
              title="Открыть журнал последних шагов"
            />
            <button
              type="button"
              className="btn-icon"
              data-log-action="Копировать логи текущей сессии"
              onClick={handleCopySession}
              title="Скопировать все логи с последнего запуска (текущую сессию)"
              style={{
                width: 24,
                height: '100%',
                borderRadius: 0,
                borderLeft: '1px solid var(--border-soft)',
                color: copiedSession ? 'var(--emerald)' : 'var(--text-muted)',
              }}
            >
              <ArgusIcon name={copiedSession ? 'check' : 'copy'} size={12} />
            </button>
            <button
              type="button"
              className="btn-icon"
              data-log-action="Копировать скриншот текущей сессии"
              onClick={() => onCopySessionScreenshot?.()}
              title={
                sessionShotCount > 0
                  ? `Скопировать скриншоты текущей сессии в буфер (${sessionShotCount} шт., склейка; съёмка по F9)`
                  : 'Скопировать скриншоты текущей сессии в буфер (снимок окна по F9)'
              }
              style={{
                width: sessionShotCount > 0 ? 34 : 24,
                height: '100%',
                borderRadius: 0,
                borderLeft: '1px solid var(--border-soft)',
                color: sessionShotCount > 0 ? 'var(--accent)' : 'var(--text-muted)',
                gap: 2,
              }}
            >
              <ArgusIcon name="camera" size={12} />
              {sessionShotCount > 0 && (
                <span className="mono tnum" style={{ fontSize: 9.5 }}>
                  {sessionShotCount}
                </span>
              )}
            </button>
          </div>
        );
      case 'cpu_ram':
        return (
          <UiStatusWidget
            value={
              telemetry.ping_ms > 0
                ? `CPU ${telemetry.cpu_pct}% · RAM ${telemetry.ram_mb} MB · пинг ${telemetry.ping_ms} мс`
                : `CPU ${telemetry.cpu_pct}% · RAM ${telemetry.ram_mb} MB`
            }
            className="sb-hide-xs"
            title="Нагрузка процесса и задержка до MatriX"
          />
        );
      case 'profile':
        return (
          <div className="sb-chip" style={{ padding: '0 4px' }}>
            <button
              ref={presetBtnRef}
              type="button"
              data-log-action="Меню пресетов раскладки"
              className={`prof-btn${presetMenuOpen ? ' active' : ''}`}
              onClick={handleTogglePresetMenu}
              title={`Пресет раскладки: ${activePreset?.label ?? 'Основной'} (нажмите, чтобы переключить)`}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 5,
                height: 21,
                padding: '0 8px',
                borderRadius: 4,
                border: `1px solid ${presetMenuOpen ? 'var(--accent)' : 'var(--border)'}`,
              }}
            >
              <ArgusIcon name="layout" size={11} />
              <span>{activePreset?.label ?? 'Основной'}</span>
              <ArgusIcon name={presetMenuOpen ? 'chevron-down' : 'chevron-up'} size={10} />
            </button>
          </div>
        );
      case 'version':
        return (
          <VersionUpdateButton
            isTauri={isTauri}
            appVersion={appVersion}
            onToast={onToast}
          />
        );
      default:
        return null;
    }
  };

  return (
    <div style={{ position: 'relative', flexShrink: 0 }}>
      {presetMenuOpen && (
        <div
          ref={presetMenuRef}
          className="vt-ctx-menu"
          style={{
            position: 'fixed',
            bottom: presetMenuPos.bottom,
            right: presetMenuPos.right,
            width: 'min(230px, calc(100vw - 16px))',
            maxHeight: 'min(320px, 60vh)',
            overflowY: 'auto',
            zIndex: 420,
            padding: 4,
          }}
        >
          <div
            style={{
              padding: '4px 8px 5px',
              fontSize: 10.5,
              color: 'var(--text-dim)',
              borderBottom: '1px solid var(--border-soft)',
              marginBottom: 3,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <span>Пресет раскладки</span>
            <span className="mono tnum">{presets.length}</span>
          </div>
          {presets.map((p) => {
            const isActive = p.id === activePresetId;
            return (
              <button
                key={p.id}
                type="button"
                className="vt-ctx-item"
                data-log-action={`Пресет раскладки: ${p.label}`}
                style={{
                  justifyContent: 'space-between',
                  color: isActive ? 'var(--accent)' : undefined,
                  background: isActive ? 'rgba(var(--accent-rgb), 0.1)' : undefined,
                  fontWeight: isActive ? 600 : 400,
                }}
                onClick={() => {
                  setPresetMenuOpen(false);
                  onApplyPreset(p);
                }}
              >
                <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {p.label}
                </span>
                {isActive && <ArgusIcon name="check" size={12} />}
              </button>
            );
          })}
          {onOpenLayoutPresets && (
            <>
              <div style={{ height: 1, background: 'var(--border-soft)', margin: '4px 0' }} />
              <button
                type="button"
                className="vt-ctx-item"
                style={{ color: 'var(--text-muted)', fontSize: 11 }}
                onClick={() => {
                  setPresetMenuOpen(false);
                  onOpenLayoutPresets();
                }}
              >
                <ArgusIcon name="sliders" size={12} />
                <span>Настроить пресеты…</span>
              </button>
            </>
          )}
        </div>
      )}

      <UiSurface
        as="footer"
        className={`z7-bar${draggingId ? ' is-reordering-widgets' : ''}`}
        gridMode={gridMode}
        editable={editMode}
      >
        <div
          ref={barRef}
          style={{
            display: 'flex',
            alignItems: 'center',
            height: '100%',
            flexShrink: 0,
          }}
        >
          {activeWidgets.map((id) => {
            const node = renderWidget(id);
            if (!node) return null;
            const isDragging = draggingId === id;
            const dropBefore = dropTarget?.id === id && dropTarget.side === 'before';
            const dropAfter = dropTarget?.id === id && dropTarget.side === 'after';
            return (
              <div
                key={id}
                data-bottom-widget-id={id}
                className={`top-widget-drag-item${isDragging ? ' dragging' : ''}${
                  dropBefore ? ' drop-before' : ''
                }${dropAfter ? ' drop-after' : ''}`}
                style={{ height: '100%' }}
                onPointerDown={(e) => handleWidgetPointerDown(id, e)}
                onClickCapture={handleWidgetClickCapture}
              >
                {node}
              </div>
            );
          })}
        </div>

        <div style={{ flex: 1, minWidth: 0 }} />

        {onOpenSettings && (
          <button
            type="button"
            className="sb-chip clickable gear-btn"
            style={{
              position: 'sticky',
              right: 0,
              borderRight: 'none',
              padding: '0 7px',
              background: 'var(--bg-chrome)',
              boxShadow: '-8px 0 10px var(--bg-chrome)',
              zIndex: 4,
              flexShrink: 0,
            }}
            onClick={onOpenSettings}
            title="Настроить статус-бар в Настройках"
          >
            <ArgusIcon name="gear" size={12} />
          </button>
        )}
      </UiSurface>
    </div>
  );
};

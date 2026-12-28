import React, { useEffect, useMemo, useRef, useState } from 'react';
import { DEVICE_PROFILES } from '../data/argusCatalog';
import type {
  ActivityEvent,
  BottomStatusWidgetId,
  DesignConfig,
  DeviceProfileId,
  LayoutConfig,
  LiveTelemetry,
  TelemetryBarPosition,
} from '../types/argus';
import { buildFullSessionLogText, copyTextToClipboard, hasActiveRunningTask } from '../utils/activityFormat';
import { ArgusIcon } from './ArgusIcon';
import { UiStatusWidget } from './primitives/UiStatusWidget';
import { UiSurface } from './primitives/UiSurface';
import { VersionUpdateButton } from './VersionUpdateButton';

export const DEFAULT_BOTTOM_WIDGETS: BottomStatusWidgetId[] = [
  'online',
  'awg',
  'tor',
  'webdav',
  'activity',
  'cpu_ram',
  'profile',
  'version',
];

const ALL_WIDGET_META: { id: BottomStatusWidgetId; label: string }[] = [
  { id: 'online', label: 'Статус сервера / Preview' },
  { id: 'awg', label: 'amnezia-box (VPN)' },
  { id: 'tor', label: 'Tor' },
  { id: 'webdav', label: 'WebDAV ревизия' },
  { id: 'speed_spark', label: 'Скорость и пинг (компакт)' },
  { id: 'activity', label: 'Лента активности' },
  { id: 'cpu_ram', label: 'CPU / RAM / Ping' },
  { id: 'profile', label: 'Переключатель ПК / Android / Лайт' },
  { id: 'version', label: 'Версия приложения' },
];

interface BottomStatusBarProps {
  isTauri: boolean;
  appVersion?: string;
  telemetry: LiveTelemetry;
  speedHistory: number[];
  design: DesignConfig;
  layout: LayoutConfig;
  events: ActivityEvent[];
  onToggleTracePopover: () => void;
  onSelectProfile: (profile: DeviceProfileId) => void;
  onToggleAwg: () => void;
  onUpdateWidgets: (next: BottomStatusWidgetId[]) => void;
  onChangeTelemetryPosition: (pos: TelemetryBarPosition) => void;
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
  appVersion = '1.6.17',
  telemetry,
  speedHistory,
  design,
  layout,
  events,
  onToggleTracePopover,
  onSelectProfile,
  onToggleAwg,
  onUpdateWidgets,
  onChangeTelemetryPosition,
  onToast,
  sessionShotCount = 0,
  onCopySessionScreenshot,
  editMode,
}) => {
  const [cfgOpen, setCfgOpen] = useState(false);
  const [copiedSession, setCopiedSession] = useState(false);
  const [dragId, setDragId] = useState<BottomStatusWidgetId | null>(null);
  const [overId, setOverId] = useState<BottomStatusWidgetId | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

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

  useEffect(() => {
    if (!cfgOpen) return;
    const onDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setCfgOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setCfgOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [cfgOpen]);

  if (!layout.zones.bottom_status.visible) return null;

  const gridMode =
    layout.zones.bottom_status.grid === 'inherit'
      ? design.grid.mode
      : layout.zones.bottom_status.grid;
  const activeWidgets =
    layout.bottom_status_widgets && layout.bottom_status_widgets.length > 0
      ? layout.bottom_status_widgets
      : DEFAULT_BOTTOM_WIDGETS;
  const orderedMeta = [
    ...activeWidgets
      .map((id) => ALL_WIDGET_META.find((m) => m.id === id))
      .filter((m): m is { id: BottomStatusWidgetId; label: string } => Boolean(m)),
    ...ALL_WIDGET_META.filter((m) => !activeWidgets.includes(m.id)),
  ];

  const latest = events[events.length - 1];
  const hasRunning = useMemo(() => hasActiveRunningTask(events), [events]);
  const actText = latest
    ? `${latest.action_title} · ${latest.duration_ms} мс`
    : 'Ожидание операций';
  const telPos = layout.telemetry_bar_position ?? 'above_table';

  const toggleWidget = (id: BottomStatusWidgetId) => {
    const has = activeWidgets.includes(id);
    if (has && activeWidgets.length === 1) return;
    onUpdateWidgets(has ? activeWidgets.filter((w) => w !== id) : [...activeWidgets, id]);
  };

  const reorderWidget = (fromId: BottomStatusWidgetId, toId: BottomStatusWidgetId) => {
    if (fromId === toId) return;
    const baseOrder = orderedMeta.map((m) => m.id);
    const fromIdx = baseOrder.indexOf(fromId);
    const toIdx = baseOrder.indexOf(toId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [item] = baseOrder.splice(fromIdx, 1);
    baseOrder.splice(toIdx, 0, item);
    onUpdateWidgets(baseOrder.filter((id) => activeWidgets.includes(id)));
  };

  const renderWidget = (id: BottomStatusWidgetId) => {
    switch (id) {
      case 'online':
        return (
          <UiStatusWidget
            key={id}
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
      case 'awg':
        return (
          <UiStatusWidget
            key={id}
            label="AWG"
            value={telemetry.awg_mode === 'on' ? 'Вкл' : telemetry.awg_mode === 'auto' ? 'Авто' : 'Выкл'}
            tone={telemetry.awg_mode === 'off' ? 'default' : 'accent'}
            onClick={onToggleAwg}
          />
        );
      case 'tor':
        return (
          <UiStatusWidget
            key={id}
            label="Tor"
            value={telemetry.tor_on ? 'Вкл' : 'Выкл'}
            tone={telemetry.tor_on ? 'emerald' : 'default'}
          />
        );
      case 'webdav':
        return (
          <UiStatusWidget
            key={id}
            label="WebDAV"
            value={`rev. ${telemetry.webdav_rev}`}
            className="sb-hide-xs"
          />
        );
      case 'speed_spark': {
        const bars = speedHistory.slice(-8);
        const maxVal = Math.max(1, ...bars);
        return (
          <div key={id} className="sb-chip sb-hide-xs" style={{ gap: 6 }}>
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
      case 'activity':
        return (
          <div key={id} className="sb-chip" style={{ padding: 0, gap: 0 }}>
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
            key={id}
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
          <div key={id} className="sb-chip" style={{ padding: '0 6px' }}>
            <div className="prof-seg">
              {DEVICE_PROFILES.filter(
                (p) => p.id !== 'lite' || layout.show_lite_in_statusbar !== false
              ).map((p) => (
                <button
                  key={p.id}
                  type="button"
                  className={`prof-btn${layout.active_device_profile === p.id ? ' active' : ''}`}
                  onClick={() => onSelectProfile(p.id)}
                >
                  {p.label}
                </button>
              ))}
            </div>
          </div>
        );
      case 'version':
        return (
          <VersionUpdateButton
            key={id}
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
    <div ref={wrapRef} style={{ position: 'relative', flexShrink: 0 }}>
      <UiSurface as="footer" className="z7-bar" gridMode={gridMode} editable={editMode}>
        {activeWidgets.map((id, idx) => (
          <React.Fragment key={id}>
            {idx === Math.min(4, Math.max(1, activeWidgets.length - 3)) && (
              <div style={{ flex: 1, minWidth: 4 }} />
            )}
            {renderWidget(id)}
          </React.Fragment>
        ))}

        <div style={{ flex: 1, minWidth: 2 }} />
        <button
          type="button"
          className="sb-chip clickable gear-btn"
          style={{ borderRight: 'none', padding: '0 7px' }}
          onClick={() => setCfgOpen((v) => !v)}
          title="Настроить отображение статус-бара"
        >
          <ArgusIcon name="gear" size={12} />
        </button>
      </UiSurface>

      {cfgOpen && (
        <div className="z7-config-pop">
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <strong style={{ fontSize: 12 }}>Настройка статус-бара</strong>
            <button
              type="button"
              className="btn-icon"
              style={{ width: 20, height: 20 }}
              onClick={() => setCfgOpen(false)}
            >
              <ArgusIcon name="x" size={12} />
            </button>
          </div>

          <div style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>
            Полоса скорости (спарклайн)
          </div>
          <div className="seg-row">
            {([
              { id: 'above_table' as const, label: 'Над таблицей' },
              { id: 'above_bottom' as const, label: 'Снизу' },
              { id: 'hidden' as const, label: 'Скрыть' },
            ]).map((p) => (
              <button
                key={p.id}
                type="button"
                className={`seg-btn${telPos === p.id ? ' active' : ''}`}
                style={{ fontSize: 10.4 }}
                onClick={() => onChangeTelemetryPosition(p.id)}
              >
                {p.label}
              </button>
            ))}
          </div>

          <div style={{ fontSize: 10.6, color: 'var(--text-dim)', marginTop: 2 }}>
            Элементы (перетаскивайте для порядка)
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            {orderedMeta.map((m) => (
              <div
                key={m.id}
                draggable
                className={`dnd-row${dragId === m.id ? ' dragging' : ''}${overId === m.id && dragId !== m.id ? ' drag-over' : ''}`}
                onDragStart={(e) => {
                  setDragId(m.id);
                  e.dataTransfer.effectAllowed = 'move';
                  e.dataTransfer.setData('text/plain', m.id);
                }}
                onDragOver={(e) => {
                  e.preventDefault();
                  e.dataTransfer.dropEffect = 'move';
                  if (overId !== m.id) setOverId(m.id);
                }}
                onDragLeave={() => {
                  if (overId === m.id) setOverId(null);
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  const from = dragId ?? (e.dataTransfer.getData('text/plain') as BottomStatusWidgetId);
                  if (from) reorderWidget(from, m.id);
                  setDragId(null);
                  setOverId(null);
                }}
                onDragEnd={() => {
                  setDragId(null);
                  setOverId(null);
                }}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 7,
                  padding: '4px 6px',
                  borderRadius: 4,
                  background: 'var(--bg-input)',
                  border: '1px solid var(--border-soft)',
                  fontSize: 11.2,
                }}
              >
                <span className="dnd-grip" title="Перетащить для изменения порядка">
                  <ArgusIcon name="grip" size={12} />
                </span>
                <input
                  type="checkbox"
                  checked={activeWidgets.includes(m.id)}
                  onChange={() => toggleWidget(m.id)}
                  style={{ accentColor: 'var(--accent)', cursor: 'pointer' }}
                />
                <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis' }}>
                  {m.label}
                </span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};

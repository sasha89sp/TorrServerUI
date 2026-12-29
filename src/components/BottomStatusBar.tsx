import React, { useEffect, useMemo, useRef, useState } from 'react';
import { DEVICE_PROFILES } from '../data/argusCatalog';
import type {
  ActivityEvent,
  BottomStatusWidgetId,
  DesignConfig,
  DeviceProfileId,
  LayoutConfig,
  LiveTelemetry,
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
  appVersion = '1.6.35',
  telemetry,
  speedHistory,
  design,
  layout,
  events,
  onToggleTracePopover,
  onSelectProfile,
  onToggleAwg,
  onOpenSettings,
  onToast,
  sessionShotCount = 0,
  onCopySessionScreenshot,
  editMode,
}) => {
  const [copiedSession, setCopiedSession] = useState(false);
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

  const gridMode =
    layout.zones.bottom_status.grid === 'inherit'
      ? design.grid.mode
      : layout.zones.bottom_status.grid;
  const activeWidgets =
    layout.bottom_status_widgets && layout.bottom_status_widgets.length > 0
      ? layout.bottom_status_widgets
      : DEFAULT_BOTTOM_WIDGETS;

  const latest = events[events.length - 1];
  const hasRunning = useMemo(() => hasActiveRunningTask(events), [events]);
  const actText = latest
    ? `${latest.action_title} · ${latest.duration_ms} мс`
    : 'Ожидание операций';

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
    <div style={{ position: 'relative', flexShrink: 0 }}>
      <UiSurface as="footer" className="z7-bar" gridMode={gridMode} editable={editMode}>
        {activeWidgets.map((id, idx) => (
          <React.Fragment key={id}>
            {idx === Math.min(4, Math.max(1, activeWidgets.length - 3)) && (
              <div style={{ flex: 1, minWidth: 4 }} />
            )}
            {renderWidget(id)}
          </React.Fragment>
        ))}

        {onOpenSettings && (
          <button
            type="button"
            className="sb-chip clickable gear-btn"
            style={{ borderRight: 'none', padding: '0 7px' }}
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

import React from 'react';
import { DEVICE_PROFILES } from '../data/argusCatalog';
import type {
  ActivityEvent,
  DesignConfig,
  DeviceProfileId,
  LayoutConfig,
  LiveTelemetry,
} from '../types/argus';
import { UiStatusWidget } from './primitives/UiStatusWidget';
import { UiSurface } from './primitives/UiSurface';

interface BottomStatusBarProps {
  isTauri: boolean;
  telemetry: LiveTelemetry;
  design: DesignConfig;
  layout: LayoutConfig;
  events: ActivityEvent[];
  onToggleTracePopover: () => void;
  onSelectProfile: (profile: DeviceProfileId) => void;
  onToggleAwg: () => void;
  editMode: boolean;
}

export const BottomStatusBar: React.FC<BottomStatusBarProps> = ({
  isTauri,
  telemetry,
  design,
  layout,
  events,
  onToggleTracePopover,
  onSelectProfile,
  onToggleAwg,
  editMode,
}) => {
  if (!layout.zones.bottom_status.visible) return null;
  const gridMode =
    layout.zones.bottom_status.grid === 'inherit'
      ? design.grid.mode
      : layout.zones.bottom_status.grid;
  const latest = events[events.length - 1];
  const hasRunning = events.some((e) => e.status === 'running');
  const actText = latest
    ? `${latest.action_title} · ${latest.duration_ms} мс`
    : 'Ожидание операций';

  return (
    <UiSurface as="footer" className="z7-bar" gridMode={gridMode} editable={editMode}>
      <UiStatusWidget
        dot
        tone={isTauri ? 'emerald' : 'amber'}
        value={isTauri ? `Online · ${telemetry.server_url}` : 'Preview · Mock IPC'}
        title={isTauri ? 'Подключено к локальному Rust-бэкенду' : 'Автономный предпросмотр без Rust-процесса'}
      />
      <UiStatusWidget
        label="AWG"
        value={telemetry.awg_mode === 'on' ? 'Вкл' : telemetry.awg_mode === 'auto' ? 'Авто' : 'Выкл'}
        tone={telemetry.awg_mode === 'off' ? 'default' : 'accent'}
        onClick={onToggleAwg}
      />
      <UiStatusWidget
        label="Tor"
        value={telemetry.tor_on ? 'Вкл' : 'Выкл'}
        tone={telemetry.tor_on ? 'emerald' : 'default'}
      />
      <UiStatusWidget label="WebDAV" value={`rev. ${telemetry.webdav_rev}`} className="sb-hide-xs" />

      <div style={{ flex: 1, minWidth: 4 }} />

      <UiStatusWidget
        dot
        pulse={hasRunning}
        tone={hasRunning ? 'accent' : latest?.status === 'error' ? 'rose' : latest?.status === 'warn' ? 'amber' : 'emerald'}
        value={actText}
        onClick={onToggleTracePopover}
        className="sb-act-cell sb-hide-xs"
        title="Открыть журнал последних шагов"
      />

      <UiStatusWidget
        value={`CPU ${telemetry.cpu_pct}% · RAM ${telemetry.ram_mb} MB · Ping ${telemetry.ping_ms} ms`}
        className="sb-hide-xs"
      />

      <div className="sb-chip" style={{ padding: '0 6px', borderRight: 'none' }}>
        <div className="prof-seg">
          {DEVICE_PROFILES.map((p) => (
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

      <UiStatusWidget value="v1.5.1" className="sb-hide-xs" />
    </UiSurface>
  );
};

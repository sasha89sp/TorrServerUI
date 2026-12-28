import React from 'react';
import type {
  LiveTelemetry,
  TelemetryBarPosition,
  TelemetryWidgetId,
} from '../types/argus';
import { ArgusIcon } from './ArgusIcon';

export const DEFAULT_TELEMETRY_WIDGETS: TelemetryWidgetId[] = [
  'spark',
  'dl',
  'ul',
  'cache',
  'ping',
];

interface TelemetryStripBarProps {
  telemetry: LiveTelemetry;
  speedHistory: number[];
  position: TelemetryBarPosition;
  widgets?: TelemetryWidgetId[];
  onChangePosition: (pos: TelemetryBarPosition) => void;
  onOpenSettings?: () => void;
}

function fmtSpeedRu(bps: number): string {
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} МБ/с`;
  if (bps >= 1_000) return `${Math.round(bps / 1_000)} КБ/с`;
  return `${bps} Б/с`;
}

function fmtCacheRu(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} ГБ`;
  return `${Math.round(bytes / (1024 * 1024))} МБ`;
}

export const TelemetryStripBar: React.FC<TelemetryStripBarProps> = ({
  telemetry,
  speedHistory,
  position,
  widgets,
  onChangePosition,
  onOpenSettings,
}) => {
  const activeWidgets = widgets && widgets.length > 0 ? widgets : DEFAULT_TELEMETRY_WIDGETS;

  if (position === 'hidden') return null;

  const bars = speedHistory.slice(-13);
  const maxVal = Math.max(1, ...bars);
  const showSpark = activeWidgets.includes('spark');
  const showDl = activeWidgets.includes('dl');
  const showUl = activeWidgets.includes('ul');
  const showCache = activeWidgets.includes('cache');
  const showPing = activeWidgets.includes('ping');

  const dlDisplay = fmtSpeedRu(telemetry.dl_bps);
  const ulDisplay = fmtSpeedRu(telemetry.ul_bps);
  const pingTone =
    !telemetry.online || telemetry.ping_ms <= 0
      ? 'var(--text-dim)'
      : telemetry.ping_ms < 120
        ? 'var(--emerald)'
        : telemetry.ping_ms < 300
          ? 'var(--amber)'
          : 'var(--rose)';

  return (
    <div style={{ position: 'relative', flexShrink: 0 }}>
      <div
        draggable
        onDragStart={(e) => {
          e.dataTransfer.setData('text/asrx-strip', 'telemetry');
          e.dataTransfer.effectAllowed = 'move';
        }}
        className={`telemetry-strip${position === 'above_bottom' ? ' dock-bottom' : ''}`}
        title="Перетащите полосу вверх (над таблицей) или вниз (над нижним статус-баром)"
      >
        <span className="dnd-grip" title="Перетащить статус-бар телеметрии">
          <ArgusIcon name="grip" size={12} />
        </span>

        {showSpark && (
          <div className="tstrip-spark" aria-hidden="true">
            {bars.map((v, i) => (
              <span
                key={i}
                className="tstrip-bar"
                style={{
                  height: v > 0 ? `${Math.max(22, Math.round((v / maxVal) * 100))}%` : '14%',
                  opacity: v > 0 ? 0.65 + (0.35 * i) / Math.max(1, bars.length - 1) : 0.24,
                }}
              />
            ))}
          </div>
        )}

        {showDl && (
          <span className="mono tnum" style={{ color: 'var(--emerald)', fontWeight: 500 }}>
            ↓ {dlDisplay}
          </span>
        )}
        {showUl && (
          <span className="mono tnum" style={{ color: 'var(--text-muted)' }}>
            ↑ {ulDisplay}
          </span>
        )}
        {showCache && (
          <span className="mono tnum" style={{ color: 'var(--text-muted)' }}>
            Кэш: <span style={{ color: 'var(--text)' }}>{fmtCacheRu(telemetry.cache_bytes)}</span>
          </span>
        )}
        {showPing && (
          <span className="mono tnum" style={{ color: pingTone, fontWeight: 500 }}>
            {telemetry.ping_ms} мс
          </span>
        )}

        <div style={{ flex: 1, minWidth: 8 }} />

        <button
          type="button"
          className="btn-icon gear-btn"
          style={{ width: 20, height: 20 }}
          onClick={() =>
            onChangePosition(position === 'above_table' ? 'above_bottom' : 'above_table')
          }
          title={
            position === 'above_table'
              ? 'Перенести полосу вниз (к нижнему статус-бару)'
              : 'Перенести полосу вверх (над таблицей)'
          }
        >
          <ArgusIcon name={position === 'above_table' ? 'arrow-down' : 'arrow-up'} size={11} />
        </button>

        {onOpenSettings && (
          <button
            type="button"
            className="btn-icon gear-btn"
            style={{ width: 20, height: 20 }}
            onClick={onOpenSettings}
            title="Настроить полосу скорости в Настройках"
          >
            <ArgusIcon name="gear" size={11} />
          </button>
        )}
      </div>
    </div>
  );
};

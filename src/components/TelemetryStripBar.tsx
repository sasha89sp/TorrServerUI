import React, { useEffect, useRef, useState } from 'react';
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

const TELEMETRY_WIDGET_META: { id: TelemetryWidgetId; label: string }[] = [
  { id: 'spark', label: 'Спарклайн скорости' },
  { id: 'dl', label: 'Скорость загрузки (↓)' },
  { id: 'ul', label: 'Скорость отдачи (↑)' },
  { id: 'cache', label: 'Кэш RAM' },
  { id: 'ping', label: 'Пинг (мс)' },
];

interface TelemetryStripBarProps {
  telemetry: LiveTelemetry;
  speedHistory: number[];
  position: TelemetryBarPosition;
  widgets?: TelemetryWidgetId[];
  onChangePosition: (pos: TelemetryBarPosition) => void;
  onChangeWidgets: (next: TelemetryWidgetId[]) => void;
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
  onChangeWidgets,
}) => {
  const [menuOpen, setMenuOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const activeWidgets = widgets && widgets.length > 0 ? widgets : DEFAULT_TELEMETRY_WIDGETS;

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [menuOpen]);

  if (position === 'hidden') return null;

  const bars = speedHistory.slice(-13);
  const maxVal = Math.max(1, ...bars);
  const showSpark = activeWidgets.includes('spark');
  const showDl = activeWidgets.includes('dl');
  const showUl = activeWidgets.includes('ul');
  const showCache = activeWidgets.includes('cache');
  const showPing = activeWidgets.includes('ping');

  const toggleWidget = (id: TelemetryWidgetId) => {
    const has = activeWidgets.includes(id);
    if (has && activeWidgets.length === 1) return;
    const next = has ? activeWidgets.filter((w) => w !== id) : [...activeWidgets, id];
    onChangeWidgets(next);
  };

  const dlDisplay =
    telemetry.dl_bps > 0
      ? fmtSpeedRu(telemetry.dl_bps)
      : bars.length > 0 && bars[bars.length - 1] > 0
        ? `${bars[bars.length - 1].toFixed(1)} МБ/с`
        : '0 Б/с';
  const ulDisplay = fmtSpeedRu(telemetry.ul_bps);
  const pingTone =
    telemetry.ping_ms <= 0
      ? 'var(--text-dim)'
      : telemetry.ping_ms < 120
        ? 'var(--emerald)'
        : telemetry.ping_ms < 300
          ? 'var(--amber)'
          : 'var(--rose)';

  return (
    <div ref={wrapRef} style={{ position: 'relative', flexShrink: 0 }}>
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
                  height: `${Math.max(22, Math.round((v / maxVal) * 100))}%`,
                  opacity: 0.65 + (0.35 * i) / Math.max(1, bars.length - 1),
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

        <button
          type="button"
          className="btn-icon gear-btn"
          style={{ width: 20, height: 20 }}
          onClick={() => setMenuOpen((v) => !v)}
          title="Настроить отображение полосы скорости"
        >
          <ArgusIcon name="gear" size={11} />
        </button>
      </div>

      {menuOpen && (
        <div
          className="z7-config-pop"
          style={
            position === 'above_table'
              ? { bottom: 'auto', top: 'calc(100% + 4px)', right: 8 }
              : { bottom: 'calc(100% + 4px)', right: 8 }
          }
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <strong style={{ fontSize: 11.8 }}>Полоса телеметрии</strong>
            <button
              type="button"
              className="btn-icon"
              style={{ width: 20, height: 20 }}
              onClick={() => setMenuOpen(false)}
            >
              <ArgusIcon name="x" size={12} />
            </button>
          </div>

          <div style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>Положение</div>
          <div className="seg-row">
            {([
              { id: 'above_table' as const, label: 'Над таблицей' },
              { id: 'above_bottom' as const, label: 'Снизу' },
              { id: 'hidden' as const, label: 'Скрыть' },
            ]).map((p) => (
              <button
                key={p.id}
                type="button"
                className={`seg-btn${position === p.id ? ' active' : ''}`}
                style={{ fontSize: 10.4 }}
                onClick={() => {
                  onChangePosition(p.id);
                  if (p.id === 'hidden') setMenuOpen(false);
                }}
              >
                {p.label}
              </button>
            ))}
          </div>

          <div style={{ fontSize: 10.6, color: 'var(--text-dim)', marginTop: 2 }}>
            Показывать показатели
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            {TELEMETRY_WIDGET_META.map((m) => (
              <label
                key={m.id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  fontSize: 11.2,
                  cursor: 'pointer',
                  padding: '2px 4px',
                  borderRadius: 4,
                }}
              >
                <input
                  type="checkbox"
                  checked={activeWidgets.includes(m.id)}
                  onChange={() => toggleWidget(m.id)}
                  style={{ accentColor: 'var(--accent)' }}
                />
                <span>{m.label}</span>
              </label>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};

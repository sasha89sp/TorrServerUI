import React, { useState } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import type { ActivityEvent, DesignConfig, LayoutConfig } from '../types/argus';
import { ArgusIcon } from './ArgusIcon';
import { UiBadge } from './primitives/UiBadge';
import { UiButton } from './primitives/UiControl';

interface ActivityTracePopoverProps {
  events: ActivityEvent[];
  onClose: () => void;
  onOpenDiagnostics: (traceId?: string) => void;
}

function fmtTime(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}:${String(d.getSeconds()).padStart(2, '0')}`;
}

export const ActivityTracePopover: React.FC<ActivityTracePopoverProps> = ({
  events,
  onClose,
  onOpenDiagnostics,
}) => {
  const [scope, setScope] = useState<'latest' | 'all'>('latest');
  const latestTraceId = events[events.length - 1]?.trace_id;
  const shown =
    scope === 'latest' && latestTraceId
      ? events.filter((e) => e.trace_id === latestTraceId)
      : events.slice(-24);

  return (
    <div className="trace-pop">
      <div className="modal-head" style={{ padding: '8px 11px' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <strong style={{ fontSize: 12 }}>Журнал активности</strong>
          <UiBadge>{events.length} / 10k</UiBadge>
          <div className="seg-row" style={{ width: 'auto' }}>
            <button
              type="button"
              className={`seg-btn${scope === 'latest' ? ' active' : ''}`}
              style={{ height: 22, padding: '0 8px', fontSize: 10.6 }}
              onClick={() => setScope('latest')}
            >
              Текущая
            </button>
            <button
              type="button"
              className={`seg-btn${scope === 'all' ? ' active' : ''}`}
              style={{ height: 22, padding: '0 8px', fontSize: 10.6 }}
              onClick={() => setScope('all')}
            >
              Последние
            </button>
          </div>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <UiButton
            size="xs"
            onClick={() => {
              const text = shown
                .map((e) => {
                  const dt = new Date(e.timestamp_ms);
                  const pad = (n: number, w = 2) => String(n).padStart(w, '0');
                  const stamp = `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(dt.getDate())} ${pad(dt.getHours())}:${pad(dt.getMinutes())}:${pad(dt.getSeconds())}.${pad(dt.getMilliseconds(), 3)}`;
                  const det = e.details ? ` | ${e.details.replace(/\s+/g, ' ').trim()}` : '';
                  return `[${stamp}] [${e.status.toUpperCase()}] [${e.module}] [${e.source}] [${e.action_title}] ${e.message} (${e.duration_ms} ms) | ${e.trace_id}${det}`;
                })
                .join('\n');
              if (navigator.clipboard) void navigator.clipboard.writeText(text).catch(() => undefined);
            }}
          >
            Копировать
          </UiButton>
          <UiButton size="xs" onClick={() => onOpenDiagnostics(undefined)}>
            Монитор ↗
          </UiButton>
          <UiButton size="xs" onClick={() => tauriBridge.clearActivity()}>
            Очистить
          </UiButton>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={13} />
          </button>
        </div>
      </div>

      <div style={{ flex: 1, overflowY: 'auto', padding: '6px 10px', display: 'flex', flexDirection: 'column', gap: 4 }}>
        {shown.length === 0 ? (
          <div style={{ padding: 24, textAlign: 'center', color: 'var(--text-muted)', fontSize: 11.5 }}>
            Записей нет.
          </div>
        ) : (
          shown.map((ev) => (
            <div
              key={ev.id}
              style={{
                display: 'grid',
                gridTemplateColumns: '58px 66px 1fr 48px',
                gap: 6,
                alignItems: 'center',
                padding: '4px 6px',
                borderRadius: 4,
                background: 'var(--bg-input)',
                border: '1px solid var(--border-soft)',
                fontSize: 11,
              }}
            >
              <span className="mono tnum" style={{ color: 'var(--text-dim)', fontSize: 10.2 }}>
                {fmtTime(ev.timestamp_ms)}
              </span>
              <UiBadge
                tone={
                  ev.status === 'ok'
                    ? 'emerald'
                    : ev.status === 'warn' || ev.status === 'retry'
                      ? 'amber'
                      : ev.status === 'error'
                        ? 'rose'
                        : 'accent'
                }
              >
                {ev.module}
              </UiBadge>
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={ev.details || ev.message}>
                {ev.message}
              </span>
              <span
                className="mono tnum"
                style={{
                  textAlign: 'right',
                  fontSize: 10.2,
                  color: ev.duration_ms > 2000 ? 'var(--rose)' : ev.duration_ms > 500 ? 'var(--amber)' : 'var(--text-dim)',
                }}
              >
                +{ev.duration_ms}м
              </span>
            </div>
          ))
        )}
      </div>
    </div>
  );
};

interface ZoneGearModalProps {
  zoneId: keyof LayoutConfig['zones'];
  zoneLabel: string;
  design: DesignConfig;
  layout: LayoutConfig;
  onUpdateLayout: (next: LayoutConfig) => void;
  onClose: () => void;
}

export const ZoneGearModal: React.FC<ZoneGearModalProps> = ({
  zoneId,
  zoneLabel,
  design,
  layout,
  onUpdateLayout,
  onClose,
}) => {
  const z = layout.zones[zoneId];
  const patchZone = (partial: Partial<typeof z>) => {
    onUpdateLayout({
      ...layout,
      zones: {
        ...layout.zones,
        [zoneId]: { ...z, ...partial },
      },
    });
  };

  return (
    <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div className="zone-modal">
        <div className="modal-head">
          <strong style={{ fontSize: 13 }}>Настройка: {zoneLabel}</strong>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={14} />
          </button>
        </div>
        <div className="modal-body">
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <span style={{ fontSize: 12 }}>Область действия</span>
            <div className="seg-row" style={{ width: 230 }}>
              <button
                type="button"
                className={`seg-btn${(z.scope || 'global') === 'global' ? ' active' : ''}`}
                onClick={() => patchZone({ scope: 'global' })}
              >
                Общая
              </button>
              <button
                type="button"
                className={`seg-btn${z.scope === 'tab' ? ' active' : ''}`}
                onClick={() => patchZone({ scope: 'tab' })}
              >
                Своя для вкладки
              </button>
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <span style={{ fontSize: 12 }}>Видимость зоны</span>
            <UiButton
              variant={z.visible ? 'accent' : 'default'}
              onClick={() => patchZone({ visible: !z.visible })}
            >
              {z.visible ? 'Показана' : 'Скрыта'}
            </UiButton>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <span style={{ fontSize: 12 }}>Сетка зоны</span>
            <div className="seg-row" style={{ width: 280 }}>
              {([
                { id: 'inherit', lbl: 'Как везде' },
                { id: 'none', lbl: 'Нет' },
                { id: 'rows_only', lbl: 'Строки' },
                { id: 'full', lbl: 'Полная' },
              ] as const).map((g) => (
                <button
                  key={g.id}
                  type="button"
                  className={`seg-btn${z.grid === g.id ? ' active' : ''}`}
                  onClick={() => patchZone({ grid: g.id })}
                >
                  {g.lbl}
                </button>
              ))}
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <span style={{ fontSize: 12 }}>Единые капсулы</span>
            <div className="seg-row" style={{ width: 280 }}>
              {([
                { id: 'inherit', lbl: 'Как везде' },
                { id: 'off', lbl: 'Выкл' },
                { id: 'outline', lbl: 'Контур' },
                { id: 'pill', lbl: 'Пилюля' },
              ] as const).map((c) => (
                <button
                  key={c.id}
                  type="button"
                  className={`seg-btn${z.capsules === c.id ? ' active' : ''}`}
                  onClick={() => patchZone({ capsules: c.id })}
                >
                  {c.lbl}
                </button>
              ))}
            </div>
          </div>

          <div style={{ fontSize: 11, color: 'var(--text-dim)', paddingTop: 6, borderTop: '1px solid var(--border-soft)' }}>
            Базовый профиль: тема {design.theme}, сетка {design.grid.mode} ({design.grid.opacity_pct}%).
          </div>
        </div>
      </div>
    </div>
  );
};

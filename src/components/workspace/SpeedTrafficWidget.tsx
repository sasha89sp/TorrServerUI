import React, { useId, useState } from 'react';
import { createPortal } from 'react-dom';
import type { LiveTelemetry } from '../../types/argus';
import { logUiAction } from '../../utils/activityLogger';
import { SpeedTrafficPopoverBody } from './SpeedTrafficPopover';
import { VPN_POPOVER_STYLE, fmtVpnBytes, fmtVpnSpeed } from './VpnTrafficPopover';
import { useAnchoredPopover } from './VpnTrafficWidget';

interface SpeedWidgetProps {
  telemetry: LiveTelemetry;
  speedHistory: number[];
  ulHistory?: number[];
  onOpenEngineSettings?: () => void;
  onOpenDiagnostics?: () => void;
  onToast?: (msg: string) => void;
}

export const SpeedBottomChip: React.FC<SpeedWidgetProps> = ({
  telemetry,
  speedHistory,
  ulHistory = [],
  onOpenEngineSettings,
  onOpenDiagnostics,
  onToast,
}) => {
  const [open, setOpen] = useState(false);
  const { btnRef, popRef, pos, updatePos } = useAnchoredPopover(open, setOpen, 'up', 332, 400);
  const bars = speedHistory.slice(-8);
  const maxVal = Math.max(0.001, ...bars);
  const isBusy = telemetry.dl_bps > 512 || telemetry.ul_bps > 512;
  const dotClass = isBusy ? 'emerald pulse' : telemetry.online ? 'accent' : 'muted';

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        className="sb-chip clickable sb-hide-xs"
        onClick={() => {
          if (!open) updatePos();
          logUiAction(
            'Телеметрия',
            'ok',
            open ? 'Закрыть сводку скорости P2P' : 'Открыть сводку скорости P2P',
            `bottom_chip dl=${telemetry.dl_bps}`
          );
          setOpen((v) => !v);
        }}
        title="Скорость скачивания/отдачи и статистика P2P за сессию и месяц. Нажмите для подробностей."
        data-log-action="Виджет скорости P2P (нижняя панель)"
        style={{ gap: 6 }}
      >
        <span className={`status-dot ${dotClass}`} style={{ width: 6, height: 6 }} />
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
        <span className="mono tnum" style={{ color: isBusy ? 'var(--emerald)' : 'var(--accent)' }}>
          ↓ {fmtVpnSpeed(telemetry.dl_bps)}
        </span>
        <span className="mono tnum" style={{ color: 'var(--text-muted)' }}>
          ↑ {fmtVpnSpeed(telemetry.ul_bps)}
        </span>
      </button>

      {open &&
        createPortal(
          <div ref={popRef} style={{ ...VPN_POPOVER_STYLE, left: pos.left, bottom: pos.bottom, width: pos.width }}>
            <SpeedTrafficPopoverBody
              open={open}
              telemetry={telemetry}
              speedHistory={speedHistory}
              ulHistory={ulHistory}
              onClose={() => setOpen(false)}
              onOpenEngineSettings={onOpenEngineSettings}
              onOpenDiagnostics={onOpenDiagnostics}
              onToast={onToast}
            />
          </div>,
          document.body
        )}
    </>
  );
};

export const SpeedTopTile: React.FC<SpeedWidgetProps & { slim?: boolean }> = ({
  telemetry,
  speedHistory,
  ulHistory = [],
  onOpenEngineSettings,
  onOpenDiagnostics,
  onToast,
  slim = false,
}) => {
  const gradId = useId();
  const [open, setOpen] = useState(false);
  const { btnRef, popRef, pos, updatePos } = useAnchoredPopover(open, setOpen, 'down', 332, 410);

  const dl = Math.max(0, telemetry.dl_bps || 0);
  const ul = Math.max(0, telemetry.ul_bps || 0);
  const sessBytes = Math.max(0, telemetry.p2p_session_bytes || 0);
  const isBusy = dl > 512 || ul > 512;
  const dotClass = isBusy ? 'emerald pulse' : telemetry.online ? 'accent' : 'muted';

  const dlPts =
    speedHistory.length >= 2
      ? speedHistory.slice(-24).map((mb) => Math.max(0, mb * 1024 * 1024))
      : [0, 0, 0, 0, dl];
  const ulPts =
    ulHistory.length >= 2
      ? ulHistory.slice(-24).map((mb) => Math.max(0, mb * 1024 * 1024))
      : Array.from({ length: dlPts.length }, (_, i) => (i === dlPts.length - 1 ? ul : 0));

  const max = Math.max(1024, ...dlPts, ...ulPts);
  const w = 112;
  const h = 20;
  const toPoly = (arr: number[]) =>
    arr
      .map((v, i) => {
        const x = (i / Math.max(1, arr.length - 1)) * w;
        const y = h - (Math.max(0, v) / max) * (h - 3) - 1.5;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(' ');
  const dlPoly = toPoly(dlPts);
  const ulPoly = toPoly(ulPts);
  const dlArea = `0,${h} ${dlPoly} ${w},${h}`;
  const lastY = h - (Math.max(0, dlPts[dlPts.length - 1] || 0) / max) * (h - 3) - 1.5;

  const handleToggle = () => {
    if (!open) updatePos();
    logUiAction(
      'Телеметрия',
      'ok',
      open ? 'Закрыть сводку скорости P2P' : 'Открыть сводку скорости P2P',
      `top_widget online=${telemetry.online} dl=${dl}`
    );
    setOpen((v) => !v);
  };

  return (
    <>
      {slim ? (
        <button
          ref={btnRef}
          type="button"
          className="sb-chip clickable"
          onClick={handleToggle}
          title="Скорость P2P (MatriX + rqbit) и трафик за месяц. Нажмите для сводки."
          data-log-action="Виджет скорости P2P (верхняя панель)"
          style={{ gap: 5 }}
        >
          <span className={`status-dot ${dotClass}`} style={{ width: 6, height: 6 }} />
          <span>Скорость</span>
          <strong className="mono tnum" style={{ color: isBusy ? 'var(--emerald)' : 'var(--accent)' }}>
            ↓ {fmtVpnSpeed(dl)} · ↑ {fmtVpnSpeed(ul)}
          </strong>
        </button>
      ) : (
        <button
          ref={btnRef}
          type="button"
          onClick={handleToggle}
          title="Скорость P2P (MatriX + rqbit) и статистика за месяц. Нажмите для графика и деталей."
          data-log-action="Виджет скорости P2P (карточка)"
          style={{
            background: 'var(--card-subtle-bg)',
            border: `1px solid ${open ? 'var(--accent)' : 'var(--border-soft)'}`,
            borderRadius: 6,
            padding: '5px 9px',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
            height: 52,
            minWidth: 158,
            flexShrink: 0,
            boxSizing: 'border-box',
            cursor: 'pointer',
            textAlign: 'left',
            fontFamily: 'inherit',
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6, width: '100%' }}>
            <span
              className="mono tnum"
              style={{
                fontSize: 10,
                color: isBusy ? 'var(--emerald)' : 'var(--accent)',
                whiteSpace: 'nowrap',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
              }}
            >
              <span className={`status-dot ${dotClass}`} style={{ width: 5, height: 5 }} />
              ↓ {fmtVpnSpeed(dl)}
            </span>
            <span className="mono tnum" style={{ fontSize: 9.8, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
              {sessBytes > 0 && !isBusy
                ? fmtVpnBytes(sessBytes)
                : `↑ ${fmtVpnSpeed(ul)} · ${telemetry.ping_ms} мс`}
            </span>
          </div>
          <svg
            width={w}
            height={h}
            viewBox={`0 0 ${w} ${h}`}
            style={{ width: '100%', height: h, display: 'block', overflow: 'visible' }}
          >
            <defs>
              <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={isBusy ? 'rgba(52, 211, 153, 0.28)' : 'rgba(34, 211, 238, 0.22)'} />
                <stop offset="100%" stopColor="rgba(34, 211, 238, 0.01)" />
              </linearGradient>
            </defs>
            <polygon points={dlArea} fill={`url(#${gradId})`} />
            <polyline
              points={ulPoly}
              fill="none"
              stroke="var(--amber)"
              strokeWidth="1"
              strokeDasharray="2 2"
              opacity="0.65"
            />
            <polyline
              points={dlPoly}
              fill="none"
              stroke={isBusy ? 'var(--emerald)' : 'var(--accent)'}
              strokeWidth="1.6"
              strokeLinejoin="round"
              strokeLinecap="round"
            />
            {isBusy && <circle cx={w} cy={lastY} r="2.5" fill="var(--emerald)" />}
          </svg>
        </button>
      )}

      {open &&
        createPortal(
          <div ref={popRef} style={{ ...VPN_POPOVER_STYLE, left: pos.left, top: pos.top, width: pos.width }}>
            <SpeedTrafficPopoverBody
              open={open}
              telemetry={telemetry}
              speedHistory={speedHistory}
              ulHistory={ulHistory}
              onClose={() => setOpen(false)}
              onOpenEngineSettings={onOpenEngineSettings}
              onOpenDiagnostics={onOpenDiagnostics}
              onToast={onToast}
            />
          </div>,
          document.body
        )}
    </>
  );
};

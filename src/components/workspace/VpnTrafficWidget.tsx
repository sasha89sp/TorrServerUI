import React, { useCallback, useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { ModuleVpnKey } from '../../api/parityBridge';
import type { LiveTelemetry } from '../../types/argus';
import { logUiAction } from '../../utils/activityLogger';
import { MODE_LABEL, MODULE_LABELS, useModuleVpnRoute } from './ModuleVpnToggle';
import {
  VPN_POPOVER_STYLE,
  VpnTrafficPopoverBody,
  fmtVpnBytes,
  fmtVpnSpeed,
} from './VpnTrafficPopover';

export function useAnchoredPopover(
  open: boolean,
  setOpen: (v: boolean) => void,
  direction: 'up' | 'down',
  estWidth = 316,
  estHeight = 360
) {
  const btnRef = useRef<HTMLButtonElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top?: number; bottom?: number; width: number }>({
    left: 8,
    width: estWidth,
  });

  const updatePos = useCallback(() => {
    const el = btnRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const width = Math.min(estWidth, window.innerWidth - 16);
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    if (direction === 'up') {
      const bottom = Math.max(30, Math.min(window.innerHeight - estHeight - 16, window.innerHeight - rect.top + 6));
      setPos({ left, bottom, width });
    } else {
      const top = Math.max(8, Math.min(rect.bottom + 6, window.innerHeight - 160));
      setPos({ left, top, width });
    }
  }, [direction, estHeight, estWidth]);

  useEffect(() => {
    if (!open) return;
    updatePos();
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (btnRef.current?.contains(target) || popRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    const onResize = () => setOpen(false);
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onResize);
    };
  }, [open, setOpen, updatePos]);

  return { btnRef, popRef, pos, updatePos };
}

function summarizeChip(telemetry: LiveTelemetry) {
  const isOn = telemetry.awg_mode === 'on' || telemetry.awg_mode === 'auto';
  const dl = Math.max(0, telemetry.vpn_dl_bps || 0);
  const ul = Math.max(0, telemetry.vpn_ul_bps || 0);
  const sess = Math.max(0, telemetry.vpn_session_bytes || 0);
  const isBusy = dl > 100 || ul > 100;
  if (!isOn) return { isOn: false, isBusy: false, dotClass: 'muted' as const, valueText: 'Выкл' };
  if (isBusy) return { isOn: true, isBusy: true, dotClass: 'emerald' as const, valueText: `↓ ${fmtVpnSpeed(dl)}` };
  if (sess > 0) return { isOn: true, isBusy: false, dotClass: 'accent' as const, valueText: fmtVpnBytes(sess) };
  return { isOn: true, isBusy: false, dotClass: 'accent' as const, valueText: '0 КБ/с' };
}

interface VpnSpeedWidgetProps {
  telemetry: LiveTelemetry;
  vpnSpeedHistory?: number[];
  vpnModule?: ModuleVpnKey;
  onToggleVpn?: () => void;
  onOpenVpnSettings?: () => void;
  onToast?: (msg: string) => void;
}

export const VpnSpeedBottomChip: React.FC<VpnSpeedWidgetProps> = ({
  telemetry,
  onOpenVpnSettings,
  onToast,
}) => {
  const [open, setOpen] = useState(false);
  const { btnRef, popRef, pos, updatePos } = useAnchoredPopover(open, setOpen, 'up', 316, 360);
  const info = summarizeChip(telemetry);

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        className="sb-chip clickable"
        onClick={() => {
          if (!open) updatePos();
          logUiAction('VPN', 'ok', open ? 'Закрыть детали VPN' : 'Открыть детали VPN', `mode=${telemetry.awg_mode}`);
          setOpen((v) => !v);
        }}
        title="Скорость и трафик VPN-канала (amnezia-box). Нажмите для подробностей."
        data-log-action="Виджет скорости VPN (нижняя панель)"
        style={{ gap: 5 }}
      >
        <span className={`status-dot ${info.dotClass}${info.isBusy ? ' pulse' : ''}`} style={{ width: 6, height: 6 }} />
        <span className="sb-hide-xs" style={{ color: 'var(--text-muted)' }}>VPN</span>
        <strong className="mono tnum" style={{ color: !info.isOn ? 'var(--text-dim)' : info.isBusy ? 'var(--emerald)' : 'var(--accent)' }}>
          {info.valueText}
        </strong>
      </button>

      {open &&
        createPortal(
          <div ref={popRef} style={{ ...VPN_POPOVER_STYLE, left: pos.left, bottom: pos.bottom, width: pos.width }}>
            <VpnTrafficPopoverBody open={open} onClose={() => setOpen(false)} onOpenVpnSettings={onOpenVpnSettings} onToast={onToast} />
          </div>,
          document.body
        )}
    </>
  );
};

export const VpnSpeedTopTile: React.FC<VpnSpeedWidgetProps & { slim?: boolean }> = ({
  telemetry,
  vpnSpeedHistory = [],
  vpnModule = 'movies',
  onToggleVpn,
  onOpenVpnSettings,
  onToast,
  slim = false,
}) => {
  const gradId = useId();
  const [open, setOpen] = useState(false);
  const cardRef = useRef<HTMLDivElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number; width: number }>({
    left: 8,
    top: 60,
    width: 316,
  });
  const route = useModuleVpnRoute(vpnModule, onToast);

  const updatePos = useCallback(() => {
    const el = cardRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const width = Math.min(316, window.innerWidth - 16);
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    const top = Math.max(8, Math.min(rect.bottom + 6, window.innerHeight - 160));
    setPos({ left, top, width });
  }, []);

  useEffect(() => {
    if (!open) return;
    updatePos();
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (cardRef.current?.contains(target) || popRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    const onResize = () => setOpen(false);
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onResize);
    };
  }, [open, updatePos]);

  const info = summarizeChip(telemetry);
  const dl = Math.max(0, telemetry.vpn_dl_bps || 0);
  const ul = Math.max(0, telemetry.vpn_ul_bps || 0);
  const sess = Math.max(0, telemetry.vpn_session_bytes || 0);
  const pts = vpnSpeedHistory.length >= 2 ? vpnSpeedHistory.slice(-20) : [0, 0, 0, dl];
  const max = Math.max(1000, ...pts);
  const w = 104;
  const h = 18;
  const lastY = h - (Math.max(0, pts[pts.length - 1] || 0) / max) * (h - 2) - 1;
  const poly = pts.map((v, i) => `${((i / Math.max(1, pts.length - 1)) * w).toFixed(1)},${(h - (Math.max(0, v) / max) * (h - 2) - 1).toFixed(1)}`).join(' ');
  const area = `0,${h} ${poly} ${w},${h}`;

  const handleToggleDetails = () => {
    if (!open) updatePos();
    logUiAction('VPN', 'ok', open ? 'Закрыть детали VPN' : 'Открыть детали VPN', `top_widget mode=${telemetry.awg_mode}`);
    setOpen((v) => !v);
  };

  const handleTogglePower = () => {
    if (!onToggleVpn) {
      handleToggleDetails();
      return;
    }
    logUiAction('VPN', 'ok', info.isOn ? 'Выключение VPN (график 1/3)' : 'Включение VPN (график 1/3)', `mode=${telemetry.awg_mode}`);
    onToggleVpn();
  };

  const powerTip = onToggleVpn
    ? `Левая треть: ${info.isOn ? 'выключить' : 'включить'} VPN (amnezia-box)`
    : 'Скорость и трафик VPN-канала (amnezia-box)';
  const routeTip = `Средняя треть: режим маршрута «${MODULE_LABELS[vpnModule]}» — ${MODE_LABEL[route.mode]} (клик: Авто → VPN → Прямое)`;
  const detailsTip = 'Правая треть: счётчики трафика, профили и список сайтов VPN';

  return (
    <>
      {slim ? (
        <div
          ref={cardRef}
          className="sb-chip vpn-tri-chip"
          style={{ gap: 0, padding: 0, overflow: 'hidden' }}
        >
          <button
            type="button"
            className="vpn-tri-zone is-slim"
            onClick={handleTogglePower}
            title={powerTip}
            data-log-action="Виджет скорости VPN: вкл/выкл (1/3)"
          >
            <span className={`status-dot ${info.dotClass}${info.isBusy ? ' pulse' : ''}`} style={{ width: 6, height: 6 }} />
            <span>VPN</span>
          </button>
          <button
            type="button"
            className="vpn-tri-zone is-slim"
            onClick={route.cycleMode}
            disabled={route.busy}
            title={routeTip}
            data-log-action="Виджет скорости VPN: режим (2/3)"
            style={{ color: route.colorVar, fontWeight: 600 }}
          >
            {MODE_LABEL[route.mode]}
          </button>
          <button
            type="button"
            className="vpn-tri-zone is-slim"
            onClick={handleToggleDetails}
            title={detailsTip}
            data-log-action="Виджет скорости VPN: детали (3/3)"
          >
            <strong className="mono tnum" style={{ color: info.isOn ? (info.isBusy ? 'var(--emerald)' : 'var(--accent)') : 'var(--text-dim)' }}>
              {info.valueText}
            </strong>
          </button>
        </div>
      ) : (
        <div
          ref={cardRef}
          className="vpn-tri-card"
          style={{
            position: 'relative',
            background: 'var(--card-subtle-bg)',
            border: `1px solid ${open ? 'var(--emerald)' : 'var(--border-soft)'}`,
            borderRadius: 6,
            padding: '5px 9px',
            display: 'flex',
            flexDirection: 'column',
            justifyContent: 'space-between',
            height: 52,
            minWidth: 162,
            flexShrink: 0,
            boxSizing: 'border-box',
            overflow: 'hidden',
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6, width: '100%', pointerEvents: 'none' }}>
            <span className="mono tnum" style={{ fontSize: 10, color: !info.isOn ? 'var(--text-dim)' : info.isBusy ? 'var(--emerald)' : 'var(--accent)', whiteSpace: 'nowrap', display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              <span className={`status-dot ${info.dotClass}${info.isBusy ? ' pulse' : ''}`} style={{ width: 5, height: 5 }} />
              VPN {info.isOn ? `↓ ${fmtVpnSpeed(dl)}` : 'Выкл'}
            </span>
            <span className="mono tnum" style={{ fontSize: 9.5, color: route.colorVar, fontWeight: 600, whiteSpace: 'nowrap' }}>
              {MODE_LABEL[route.mode]}
            </span>
            <span className="mono tnum" style={{ fontSize: 9.8, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
              {info.isOn ? (sess > 0 ? fmtVpnBytes(sess) : `↑ ${fmtVpnSpeed(ul)}`) : '—'}
            </span>
          </div>
          <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} style={{ width: '100%', height: h, display: 'block', overflow: 'visible', pointerEvents: 'none' }}>
            <defs>
              <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={info.isOn ? 'rgba(52, 211, 153, 0.28)' : 'rgba(148, 155, 168, 0.12)'} />
                <stop offset="100%" stopColor="rgba(52, 211, 153, 0.01)" />
              </linearGradient>
            </defs>
            <polygon points={area} fill={`url(#${gradId})`} />
            <polyline points={poly} fill="none" stroke={info.isOn ? 'var(--emerald)' : 'var(--text-dim)'} strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" />
            {info.isBusy && <circle cx={w} cy={lastY} r="2.5" fill="var(--emerald)" />}
          </svg>
          <div className="vpn-tri-overlay" aria-label="Управление VPN">
            <button
              type="button"
              className="vpn-tri-zone"
              onClick={handleTogglePower}
              title={powerTip}
              aria-label={powerTip}
              data-log-action="Виджет скорости VPN: вкл/выкл (1/3)"
            />
            <button
              type="button"
              className="vpn-tri-zone"
              onClick={route.cycleMode}
              disabled={route.busy}
              title={routeTip}
              aria-label={routeTip}
              data-log-action="Виджет скорости VPN: режим (2/3)"
            />
            <button
              type="button"
              className="vpn-tri-zone"
              onClick={handleToggleDetails}
              title={detailsTip}
              aria-label={detailsTip}
              data-log-action="Виджет скорости VPN: детали (3/3)"
            />
          </div>
        </div>
      )}

      {open &&
        createPortal(
          <div ref={popRef} style={{ ...VPN_POPOVER_STYLE, left: pos.left, top: pos.top, width: pos.width }}>
            <VpnTrafficPopoverBody open={open} onClose={() => setOpen(false)} onOpenVpnSettings={onOpenVpnSettings} onToast={onToast} />
          </div>,
          document.body
        )}
    </>
  );
};

import React, { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { LiveTelemetry } from '../../types/argus';
import { logUiAction } from '../../utils/activityLogger';
import {
  VPN_POPOVER_STYLE,
  VpnTrafficPopoverBody,
  fmtVpnBytes,
  fmtVpnSpeed,
} from './VpnTrafficPopover';

function useAnchoredPopover(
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
        <span className={`status-dot ${info.dotClass}`} style={{ width: 6, height: 6 }} />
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
  onOpenVpnSettings,
  onToast,
  slim = false,
}) => {
  const [open, setOpen] = useState(false);
  const { btnRef, popRef, pos, updatePos } = useAnchoredPopover(open, setOpen, 'down', 316, 360);
  const info = summarizeChip(telemetry);
  const dl = Math.max(0, telemetry.vpn_dl_bps || 0);
  const ul = Math.max(0, telemetry.vpn_ul_bps || 0);
  const sess = Math.max(0, telemetry.vpn_session_bytes || 0);
  const pts = vpnSpeedHistory.length >= 2 ? vpnSpeedHistory.slice(-20) : [0, 0, 0, dl];
  const max = Math.max(1000, ...pts);
  const w = 104;
  const h = 18;
  const poly = pts.map((v, i) => `${((i / Math.max(1, pts.length - 1)) * w).toFixed(1)},${(h - (Math.max(0, v) / max) * (h - 2) - 1).toFixed(1)}`).join(' ');
  const area = `0,${h} ${poly} ${w},${h}`;

  const handleToggle = () => {
    if (!open) updatePos();
    logUiAction('VPN', 'ok', open ? 'Закрыть детали VPN' : 'Открыть детали VPN', `top_widget mode=${telemetry.awg_mode}`);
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
          title="Скорость и трафик VPN-канала (amnezia-box). Нажмите для подробностей."
          data-log-action="Виджет скорости VPN (верхняя панель)"
          style={{ gap: 5 }}
        >
          <span className={`status-dot ${info.dotClass}`} style={{ width: 6, height: 6 }} />
          <span>VPN</span>
          <strong className="mono tnum" style={{ color: info.isOn ? (info.isBusy ? 'var(--emerald)' : 'var(--accent)') : 'var(--text-dim)' }}>
            {info.valueText}
          </strong>
        </button>
      ) : (
        <button
          ref={btnRef}
          type="button"
          onClick={handleToggle}
          title="Скорость и трафик именно по VPN-каналу (amnezia-box). Нажмите для деталей и списка сайтов."
          data-log-action="Виджет скорости VPN (карточка)"
          style={{
            background: 'var(--card-subtle-bg)', border: '1px solid var(--border-soft)', borderRadius: 6,
            padding: '5px 9px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between',
            height: 52, minWidth: 144, flexShrink: 0, boxSizing: 'border-box', cursor: 'pointer', textAlign: 'left',
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6, width: '100%' }}>
            <span className="mono tnum" style={{ fontSize: 10, color: !info.isOn ? 'var(--text-dim)' : info.isBusy ? 'var(--emerald)' : 'var(--accent)', whiteSpace: 'nowrap', display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              <span className={`status-dot ${info.dotClass}`} style={{ width: 5, height: 5 }} />
              VPN {info.isOn ? `↓ ${fmtVpnSpeed(dl)}` : 'Выкл'}
            </span>
            <span className="mono tnum" style={{ fontSize: 9.8, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
              {info.isOn ? (sess > 0 ? fmtVpnBytes(sess) : `↑ ${fmtVpnSpeed(ul)}`) : '—'}
            </span>
          </div>
          <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} style={{ width: '100%', height: h, display: 'block' }}>
            <polygon points={area} fill="rgba(52, 211, 153, 0.14)" />
            <polyline points={poly} fill="none" stroke={info.isOn ? 'var(--emerald)' : 'var(--text-dim)'} strokeWidth="1.5" strokeLinejoin="round" />
          </svg>
        </button>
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

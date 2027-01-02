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
  const [openMenu, setOpenMenu] = useState<'none' | 'ctrl' | 'stats'>('none');
  const cardRef = useRef<HTMLDivElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number; width: number }>({
    left: 8,
    top: 60,
    width: 316,
  });
  const route = useModuleVpnRoute(vpnModule, onToast);

  const updatePos = useCallback((estWidth: number) => {
    const el = cardRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const width = Math.min(estWidth, window.innerWidth - 16);
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    const top = Math.max(8, Math.min(rect.bottom + 6, window.innerHeight - 180));
    setPos({ left, top, width });
  }, []);

  useEffect(() => {
    if (openMenu === 'none') return;
    updatePos(openMenu === 'ctrl' ? 236 : 316);
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (cardRef.current?.contains(target) || popRef.current?.contains(target)) return;
      setOpenMenu('none');
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpenMenu('none');
    };
    const onResize = () => setOpenMenu('none');
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onResize);
    };
  }, [openMenu, updatePos]);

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

  const toggleCtrlMenu = () => {
    const next = openMenu === 'ctrl' ? 'none' : 'ctrl';
    if (next === 'ctrl') updatePos(236);
    logUiAction('VPN', 'ok', next === 'ctrl' ? 'Открыто меню управления VPN (1/3)' : 'Закрыто меню VPN', `mode=${route.mode} awg=${telemetry.awg_mode}`);
    setOpenMenu(next);
  };

  const toggleStatsMenu = () => {
    const next = openMenu === 'stats' ? 'none' : 'stats';
    if (next === 'stats') updatePos(316);
    logUiAction('VPN', 'ok', next === 'stats' ? 'Открыть детали VPN' : 'Закрыть детали VPN', `top_widget mode=${telemetry.awg_mode}`);
    setOpenMenu(next);
  };

  const handleTogglePower = () => {
    if (!onToggleVpn) return;
    logUiAction('VPN', 'ok', info.isOn ? 'Выключение VPN (меню)' : 'Включение VPN (меню)', `mode=${telemetry.awg_mode}`);
    onToggleVpn();
  };

  const ctrlTip = `Управление VPN и режимом «${MODULE_LABELS[vpnModule]}» (${MODE_LABEL[route.mode]}). Нажмите для выбора.`;
  const statsTip = 'Статистика, счётчики трафика и список сайтов VPN. Нажмите для подробностей.';

  const modeChoices: Array<{ id: 'auto' | 'direct' | 'vpn'; label: string; hint: string }> = [
    { id: 'auto', label: 'Авто', hint: 'AWG → Tor → Прямое' },
    { id: 'direct', label: 'Прямое', hint: 'Всегда без прокси' },
    { id: 'vpn', label: 'VPN', hint: 'Только прокси (без утечки IP)' },
  ];

  return (
    <>
      {slim ? (
        <div
          ref={cardRef}
          className="sb-chip vpn-split-chip"
          style={{ gap: 0, padding: 0, overflow: 'hidden' }}
        >
          <button
            type="button"
            className="vpn-split-btn is-slim"
            onClick={toggleCtrlMenu}
            title={ctrlTip}
            data-log-action="Виджет скорости VPN: меню (1/3)"
            style={{ color: route.colorVar }}
          >
            <span className={`status-dot ${info.dotClass}${info.isBusy ? ' pulse' : ''}`} style={{ width: 6, height: 6 }} />
            <span>{MODE_LABEL[route.mode]}</span>
            <span style={{ fontSize: 9, opacity: 0.8 }}>▾</span>
          </button>
          <button
            type="button"
            className="vpn-split-btn is-slim"
            onClick={toggleStatsMenu}
            title={statsTip}
            data-log-action="Виджет скорости VPN: статистика (2/3)"
          >
            <strong className="mono tnum" style={{ color: info.isOn ? (info.isBusy ? 'var(--emerald)' : 'var(--accent)') : 'var(--text-dim)' }}>
              {info.valueText}
            </strong>
          </button>
        </div>
      ) : (
        <div
          ref={cardRef}
          className="vpn-split-card"
          style={{
            background: 'var(--card-subtle-bg)',
            border: `1px solid ${openMenu !== 'none' ? 'var(--emerald)' : 'var(--border-soft)'}`,
            borderRadius: 6,
            display: 'grid',
            gridTemplateColumns: '1fr 2fr',
            height: 52,
            minWidth: 186,
            flexShrink: 0,
            boxSizing: 'border-box',
            overflow: 'hidden',
          }}
        >
          {/* Left 1/3: Power & Mode menu trigger */}
          <button
            type="button"
            className={`vpn-split-ctrl${openMenu === 'ctrl' ? ' is-open' : ''}`}
            onClick={toggleCtrlMenu}
            title={ctrlTip}
            aria-label={ctrlTip}
            data-log-action="Виджет скорости VPN: меню (1/3)"
          >
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, fontSize: 10, color: info.isOn ? 'var(--text)' : 'var(--text-dim)', fontWeight: 600 }}>
              <span className={`status-dot ${info.dotClass}${info.isBusy ? ' pulse' : ''}`} style={{ width: 6, height: 6 }} />
              VPN
            </span>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 2, fontSize: 10.2, color: route.colorVar, fontWeight: 600, whiteSpace: 'nowrap' }}>
              {MODE_LABEL[route.mode]}
              <span style={{ fontSize: 9, opacity: 0.78 }}>▾</span>
            </span>
          </button>

          {/* Right 2/3: Speed & traffic sparkline graph (opens stats popover) */}
          <button
            type="button"
            className={`vpn-split-graph${openMenu === 'stats' ? ' is-open' : ''}`}
            onClick={toggleStatsMenu}
            title={statsTip}
            aria-label={statsTip}
            data-log-action="Виджет скорости VPN: статистика (2/3)"
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6, width: '100%' }}>
              <span className="mono tnum" style={{ fontSize: 10, color: !info.isOn ? 'var(--text-dim)' : info.isBusy ? 'var(--emerald)' : 'var(--accent)', whiteSpace: 'nowrap' }}>
                {info.isOn ? `↓ ${fmtVpnSpeed(dl)}` : 'Выкл'}
              </span>
              <span className="mono tnum" style={{ fontSize: 9.6, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
                {info.isOn ? (sess > 0 ? fmtVpnBytes(sess) : `↑ ${fmtVpnSpeed(ul)}`) : '—'}
              </span>
            </div>
            <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} style={{ width: '100%', height: h, display: 'block', overflow: 'visible' }}>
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
          </button>
        </div>
      )}

      {openMenu === 'ctrl' &&
        createPortal(
          <div ref={popRef} style={{ ...VPN_POPOVER_STYLE, left: pos.left, top: pos.top, width: pos.width, gap: 6 }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 11, color: 'var(--text-dim)', padding: '0 2px' }}>
              <span>VPN · {MODULE_LABELS[vpnModule]}</span>
              <span style={{ color: info.isOn ? 'var(--emerald)' : 'var(--text-dim)', fontWeight: 600 }}>
                {info.isOn ? 'Включён' : 'Выключен'}
              </span>
            </div>
            {onToggleVpn && (
              <button
                type="button"
                className={`argus-btn sm${info.isOn ? ' primary' : ''}`}
                style={{ width: '100%', justifyContent: 'center', gap: 6 }}
                onClick={() => {
                  handleTogglePower();
                  setOpenMenu('none');
                }}
              >
                <span className={`status-dot ${info.dotClass}`} style={{ width: 6, height: 6 }} />
                {info.isOn ? 'Выключить VPN' : 'Включить VPN'}
              </button>
            )}
            <div style={{ fontSize: 10.2, color: 'var(--text-dim)', padding: '2px 2px 0' }}>
              Режим маршрута вкладки
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              {modeChoices.map((ch) => {
                const active = route.mode === ch.id;
                return (
                  <button
                    key={ch.id}
                    type="button"
                    className={`vt-ctx-item${active ? ' active' : ''}`}
                    disabled={route.busy}
                    onClick={(e) => {
                      route.setMode(ch.id, e);
                      setOpenMenu('none');
                    }}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                      borderRadius: 5,
                      border: active ? '1px solid rgba(var(--accent-rgb), 0.55)' : '1px solid transparent',
                      background: active ? 'rgba(var(--accent-rgb), 0.14)' : 'transparent',
                      padding: '5px 8px',
                    }}
                  >
                    <span style={{ fontWeight: active ? 600 : 500, color: active ? 'var(--accent)' : 'var(--text)' }}>
                      {active ? '✓ ' : ''}{ch.label}
                    </span>
                    <span style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>{ch.hint}</span>
                  </button>
                );
              })}
            </div>
          </div>,
          document.body
        )}

      {openMenu === 'stats' &&
        createPortal(
          <div ref={popRef} style={{ ...VPN_POPOVER_STYLE, left: pos.left, top: pos.top, width: pos.width }}>
            <VpnTrafficPopoverBody open={openMenu === 'stats'} onClose={() => setOpenMenu('none')} onOpenVpnSettings={onOpenVpnSettings} onToast={onToast} />
          </div>,
          document.body
        )}
    </>
  );
};

import React, { useCallback, useEffect, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
import type { VpnTrafficDetailsPayload } from '../../types/modules567';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

export function fmtVpnSpeed(bps: number): string {
  const n = Math.max(0, Number(bps || 0));
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)} МБ/с`;
  if (n >= 1_000) return `${Math.round(n / 1_000)} КБ/с`;
  return `${Math.round(n)} Б/с`;
}

export function fmtVpnBytes(bytes: number): string {
  const b = Math.max(0, Number(bytes || 0));
  if (b >= 1_073_741_824) return `${(b / 1_073_741_824).toFixed(2)} ГБ`;
  if (b >= 1_048_576) return `${(b / 1_048_576).toFixed(b >= 10_485_760 ? 0 : 1)} МБ`;
  if (b >= 1_024) return `${Math.round(b / 1_024)} КБ`;
  return `${Math.round(b)} Б`;
}

export const VPN_POPOVER_STYLE: React.CSSProperties = {
  position: 'fixed',
  zIndex: 1250,
  background: 'var(--bg-elevated)',
  border: '1px solid var(--border-modal)',
  borderRadius: 8,
  boxShadow: '0 16px 40px rgba(0, 0, 0, 0.62)',
  padding: 10,
  maxWidth: 'calc(100vw - 16px)',
  maxHeight: 'min(440px, calc(100vh - 56px))',
  overflowY: 'auto',
  display: 'flex',
  flexDirection: 'column',
  gap: 8,
};

interface PopoverBodyProps {
  open: boolean;
  onClose: () => void;
  onOpenVpnSettings?: () => void;
  onToast?: (msg: string) => void;
}

const STAT_BOX_STYLE: React.CSSProperties = {
  padding: '5px 7px',
  borderRadius: 5,
  background: 'rgba(255,255,255,0.025)',
  border: '1px solid var(--border-soft)',
};

export const VpnTrafficPopoverBody: React.FC<PopoverBodyProps> = ({
  open,
  onClose,
  onOpenVpnSettings,
  onToast,
}) => {
  const [data, setData] = useState<VpnTrafficDetailsPayload | null>(null);
  const [loading, setLoading] = useState(false);
  const [resetting, setResetting] = useState(false);

  const load = useCallback(async (showSpin = false) => {
    if (showSpin) setLoading(true);
    try {
      setData(await modulesExtBridge.getVpnTrafficDetails());
    } catch (err) {
      if (showSpin) {
        logUiAction('VPN', 'warn', 'Не удалось получить статистику VPN', String(err));
      }
    } finally {
      if (showSpin) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    void load(true);
    const id = window.setInterval(() => void load(false), 3000);
    return () => window.clearInterval(id);
  }, [open, load]);

  const handleReset = async () => {
    setResetting(true);
    try {
      await modulesExtBridge.resetVpnTrafficStats();
      logUiAction('VPN', 'ok', 'Сброс счётчика трафика VPN', 'Выполнено из виджета VPN');
      onToast?.('Счётчик трафика VPN сброшен');
      await load(false);
    } catch (err) {
      onToast?.(`Ошибка сброса: ${String(err)}`);
    } finally {
      setResetting(false);
    }
  };

  const sessionVpn = data ? data.session_vpn_rx + data.session_vpn_tx : 0;
  const sessionDirect = data ? data.session_direct_rx + data.session_direct_tx : 0;
  const sessionTor = data ? data.session_tor_rx + data.session_tor_tx : 0;
  const monthTotal = data ? data.month_rx_bytes + data.month_tx_bytes : 0;
  const allTotal = data ? data.total_rx_bytes + data.total_tx_bytes : 0;

  return (
    <>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          <span style={{ color: data?.vpn_running ? 'var(--emerald)' : 'var(--text-dim)', display: 'inline-flex', flexShrink: 0 }}>
            <ArgusIcon name="shield" size={14} />
          </span>
          <strong style={{ fontSize: 12, color: 'var(--text)', whiteSpace: 'nowrap' }}>VPN-канал</strong>
          {data?.active_profile_name && (
            <span
              style={{ fontSize: 10.5, color: 'var(--text-muted)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
              title={data.active_profile_name}
            >
              · {data.active_profile_name}
            </span>
          )}
        </div>
        <span
          style={{
            fontSize: 10,
            padding: '1px 6px',
            borderRadius: 99,
            border: '1px solid var(--border-soft)',
            background: data?.vpn_running ? 'rgba(52, 211, 153, 0.12)' : 'var(--bg-input)',
            color: data?.vpn_running ? (data.clash_api_ok ? 'var(--emerald)' : 'var(--amber)') : 'var(--text-dim)',
            whiteSpace: 'nowrap',
            flexShrink: 0,
          }}
        >
          {!data ? (loading ? '…' : '—') : !data.vpn_running ? 'Выкл' : data.clash_api_ok ? `Активен · ${data.active_vpn_conns}` : 'Нет API'}
        </span>
      </div>

      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6, padding: '7px 8px', borderRadius: 6, background: 'var(--bg-input)', border: '1px solid var(--border-soft)' }}>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
          <span style={{ fontSize: 10, color: 'var(--text-dim)' }}>Входящая (VPN)</span>
          <span className="mono tnum" style={{ fontSize: 13, fontWeight: 600, color: 'var(--emerald)' }}>↓ {fmtVpnSpeed(data?.vpn_dl_bps || 0)}</span>
        </div>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
          <span style={{ fontSize: 10, color: 'var(--text-dim)' }}>Исходящая (VPN)</span>
          <span className="mono tnum" style={{ fontSize: 13, fontWeight: 600, color: 'var(--accent)' }}>↑ {fmtVpnSpeed(data?.vpn_ul_bps || 0)}</span>
        </div>
      </div>

      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 6 }}>
        <div style={STAT_BOX_STYLE}>
          <div style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>Сессия</div>
          <div className="mono tnum" style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--text)' }}>{fmtVpnBytes(sessionVpn)}</div>
        </div>
        <div style={STAT_BOX_STYLE}>
          <div style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>За месяц</div>
          <div className="mono tnum" style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--text)' }}>{fmtVpnBytes(monthTotal)}</div>
        </div>
        <div style={STAT_BOX_STYLE}>
          <div style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>Всего</div>
          <div className="mono tnum" style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--text)' }}>{fmtVpnBytes(allTotal)}</div>
        </div>
      </div>

      {data && (sessionDirect > 0 || sessionTor > 0) && (
        <div style={{ fontSize: 10.5, color: 'var(--text-muted)', display: 'flex', gap: 10, flexWrap: 'wrap' }}>
          <span>Мимо VPN (Direct): <strong className="mono tnum" style={{ color: 'var(--text)' }}>{fmtVpnBytes(sessionDirect)}</strong></span>
          {sessionTor > 0 && <span>Tor: <strong className="mono tnum" style={{ color: 'var(--text)' }}>{fmtVpnBytes(sessionTor)}</strong></span>}
        </div>
      )}

      <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
        <span style={{ fontSize: 10, color: 'var(--text-dim)', textTransform: 'uppercase', letterSpacing: '0.03em' }}>
          Через VPN сейчас / недавно
        </span>
        {!data || data.hosts.length === 0 ? (
          <div style={{ fontSize: 11, color: 'var(--text-dim)', padding: '4px 0' }}>
            {data?.vpn_running
              ? 'Пока нет соединений через туннель (сайты РФ и торренты идут напрямую).'
              : 'Запустите amnezia-box, чтобы видеть скорость и сайты через VPN.'}
          </div>
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            {data.hosts.map((h) => (
              <div
                key={h.host}
                style={{
                  display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8,
                  padding: '3px 6px', borderRadius: 4, fontSize: 11,
                  background: h.active ? 'rgba(52, 211, 153, 0.06)' : 'transparent',
                }}
              >
                <span
                  style={{
                    display: 'inline-flex', alignItems: 'center', gap: 5, minWidth: 0,
                    overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap',
                    color: h.active ? 'var(--text)' : 'var(--text-muted)',
                  }}
                  title={h.host}
                >
                  <span className={`status-dot ${h.active ? 'emerald' : 'muted'}`} style={{ width: 6, height: 6, flexShrink: 0 }} />
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{h.host}</span>
                </span>
                <span className="mono tnum" style={{ fontSize: 10.5, color: 'var(--text-muted)', flexShrink: 0 }}>
                  {fmtVpnBytes(h.rx_bytes + h.tx_bytes)}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      <div style={{ fontSize: 9.8, color: 'var(--text-dim)', lineHeight: 1.35 }}>
        Учитывается трафик через встроенный <span className="mono">amnezia-box</span> (отдельно от прямых торрентов и сторонних VPN ОС).
      </div>

      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, paddingTop: 4, borderTop: '1px solid var(--border-soft)' }}>
        <button type="button" className="btn btn-xs" onClick={() => void handleReset()} disabled={resetting} data-log-action="Сбросить счётчик трафика VPN (виджет)">
          {resetting ? 'Сброс…' : 'Сбросить счётчик'}
        </button>
        {onOpenVpnSettings && (
          <button
            type="button" className="btn btn-xs accent"
            onClick={() => { onClose(); onOpenVpnSettings(); }}
            data-log-action="Открыть настройки VPN из виджета скорости"
          >
            Настройки VPN
          </button>
        )}
      </div>
    </>
  );
};

import React, { useCallback, useEffect, useId, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
import type { LiveTelemetry } from '../../types/argus';
import type { P2pTrafficDetailsPayload } from '../../types/modules567';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';
import { VPN_POPOVER_STYLE, fmtVpnBytes, fmtVpnSpeed } from './VpnTrafficPopover';

interface SpeedTrafficPopoverBodyProps {
  open: boolean;
  telemetry: LiveTelemetry;
  speedHistory: number[];
  ulHistory?: number[];
  onClose: () => void;
  onOpenEngineSettings?: () => void;
  onOpenDiagnostics?: () => void;
  onToast?: (msg: string) => void;
}

const STAT_BOX_STYLE: React.CSSProperties = {
  padding: '6px 8px',
  borderRadius: 6,
  background: 'rgba(255,255,255,0.025)',
  border: '1px solid var(--border-soft)',
  minWidth: 0,
};

const ENGINE_ROW_STYLE: React.CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  gap: 8,
  padding: '5px 8px',
  borderRadius: 5,
  background: 'var(--bg-input)',
  border: '1px solid var(--border-soft)',
};

function fmtMonthLabel(monthKey: string): string {
  if (!monthKey) return 'За месяц';
  const [y, m] = monthKey.split('-');
  const names = [
    'янв',
    'фев',
    'мар',
    'апр',
    'май',
    'июн',
    'июл',
    'авг',
    'сен',
    'окт',
    'ноя',
    'дек',
  ];
  const idx = Number(m) - 1;
  if (idx >= 0 && idx < 12 && y) {
    return `За ${names[idx]} ${y}`;
  }
  return `За ${monthKey}`;
}

export const SpeedTrafficPopoverBody: React.FC<SpeedTrafficPopoverBodyProps> = ({
  open,
  telemetry,
  speedHistory,
  ulHistory = [],
  onClose,
  onOpenEngineSettings,
  onOpenDiagnostics,
  onToast,
}) => {
  const gradDlId = useId();
  const gradUlId = useId();
  const [data, setData] = useState<P2pTrafficDetailsPayload | null>(null);
  const [loading, setLoading] = useState(false);
  const [resetting, setResetting] = useState(false);

  const load = useCallback(async (showSpin = false) => {
    if (showSpin) setLoading(true);
    try {
      setData(await modulesExtBridge.getP2pTrafficDetails());
    } catch (err) {
      if (showSpin) {
        logUiAction('Телеметрия', 'warn', 'Не удалось получить детали P2P-трафика', String(err));
      }
    } finally {
      if (showSpin) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    void load(true);
    const id = window.setInterval(() => void load(false), 2000);
    return () => window.clearInterval(id);
  }, [open, load]);

  const handleReset = async (resetAll: boolean) => {
    setResetting(true);
    try {
      await modulesExtBridge.resetP2pTrafficStats(resetAll);
      logUiAction(
        'Телеметрия',
        'ok',
        resetAll ? 'Сброшен весь P2P-трафик (месяц/всего)' : 'Сброшен счётчик P2P-трафика за сессию',
        'Выполнено из виджета скорости'
      );
      onToast?.(resetAll ? 'Вся статистика P2P-трафика сброшена' : 'Счётчик сессии P2P сброшен');
      await load(false);
    } catch (err) {
      onToast?.(`Ошибка сброса: ${String(err)}`);
    } finally {
      setResetting(false);
    }
  };

  const dlBps = data?.dl_bps ?? telemetry.dl_bps ?? 0;
  const ulBps = data?.ul_bps ?? telemetry.ul_bps ?? 0;
  const peakDl = Math.max(data?.peak_dl_bps ?? 0, dlBps);
  const peakUl = Math.max(data?.peak_ul_bps ?? 0, ulBps);
  const isActive = dlBps > 512 || ulBps > 512;
  const matrixOnline = data?.matrix_online ?? telemetry.online;
  const rqbitOnline = data?.rqbit_online ?? false;

  const sessionTotal = data
    ? data.session_rx_bytes + data.session_tx_bytes
    : telemetry.p2p_session_bytes ?? 0;
  const monthTotal = data
    ? data.month_rx_bytes + data.month_tx_bytes
    : telemetry.p2p_month_bytes ?? 0;
  const allTotal = data ? data.total_rx_bytes + data.total_tx_bytes : monthTotal;

  // Dual animated sparkline points (bytes/sec)
  const dlPtsBps =
    speedHistory.length >= 2
      ? speedHistory.slice(-24).map((mb) => Math.max(0, mb * 1024 * 1024))
      : [0, 0, 0, dlBps];
  const ulPtsBps =
    ulHistory.length >= 2
      ? ulHistory.slice(-24).map((mb) => Math.max(0, mb * 1024 * 1024))
      : Array.from({ length: dlPtsBps.length }, (_, i) => (i === dlPtsBps.length - 1 ? ulBps : 0));

  const chartMax = Math.max(1024, ...dlPtsBps, ...ulPtsBps);
  const w = 296;
  const h = 48;
  const toPoly = (arr: number[]) =>
    arr
      .map((v, i) => {
        const x = (i / Math.max(1, arr.length - 1)) * w;
        const y = h - (Math.max(0, v) / chartMax) * (h - 6) - 3;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(' ');
  const dlPoly = toPoly(dlPtsBps);
  const ulPoly = toPoly(ulPtsBps);
  const dlArea = `0,${h} ${dlPoly} ${w},${h}`;
  const lastDlY = h - (Math.max(0, dlPtsBps[dlPtsBps.length - 1] || 0) / chartMax) * (h - 6) - 3;

  const cacheMb = (data?.cache_bytes ?? telemetry.cache_bytes ?? 0) / (1024 * 1024);
  const freeDisk = data?.free_disk_gb ?? telemetry.free_disk_gb ?? 0;
  const pingMs = data?.ping_ms ?? telemetry.ping_ms ?? 0;
  const activeTorrents = data?.active_torrents ?? telemetry.active_torrents ?? 0;
  const offlineCount = data?.offline_count ?? telemetry.offline_count ?? 0;
  const channelLabel = (data?.tor_on ?? telemetry.tor_on)
    ? 'Tor'
    : (data?.awg_mode ?? telemetry.awg_mode) === 'off'
      ? 'Прямой'
      : 'AWG';

  return (
    <div style={{ ...VPN_POPOVER_STYLE, position: 'static', boxShadow: 'none', border: 'none', padding: 0, maxHeight: 'none', overflow: 'visible' }}>
      {/* Header */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          <span style={{ color: isActive ? 'var(--emerald)' : 'var(--accent)', display: 'inline-flex', flexShrink: 0 }}>
            <ArgusIcon name="activity" size={14} />
          </span>
          <strong style={{ fontSize: 12.2, color: 'var(--text)', whiteSpace: 'nowrap' }}>
            Скорость и P2P-трафик
          </strong>
        </div>
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 5,
            fontSize: 10,
            padding: '2px 7px',
            borderRadius: 99,
            border: '1px solid var(--border-soft)',
            background: isActive ? 'rgba(52, 211, 153, 0.12)' : 'var(--bg-input)',
            color: isActive ? 'var(--emerald)' : matrixOnline || rqbitOnline ? 'var(--accent)' : 'var(--text-dim)',
            whiteSpace: 'nowrap',
            flexShrink: 0,
          }}
        >
          <span
            className={`status-dot ${isActive ? 'emerald pulse' : matrixOnline || rqbitOnline ? 'accent' : 'muted'}`}
            style={{ width: 6, height: 6 }}
          />
          {!data && loading
            ? 'Загрузка…'
            : isActive
              ? 'Обмен данными'
              : matrixOnline || rqbitOnline
                ? 'Онлайн · ожидание'
                : 'Движки выкл'}
        </span>
      </div>

      {/* Live speed cards */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: '1fr 1fr',
          gap: 6,
          padding: '7px 8px',
          borderRadius: 6,
          background: 'var(--bg-input)',
          border: '1px solid var(--border-soft)',
        }}
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          <span style={{ fontSize: 10, color: 'var(--text-dim)' }}>Скачивание (DL)</span>
          <span className="mono tnum" style={{ fontSize: 13.5, fontWeight: 700, color: 'var(--emerald)' }}>
            ↓ {fmtVpnSpeed(dlBps)}
          </span>
          <span className="mono tnum" style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>
            Пик: {fmtVpnSpeed(peakDl)}
          </span>
        </div>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          <span style={{ fontSize: 10, color: 'var(--text-dim)' }}>Отдача (UL)</span>
          <span className="mono tnum" style={{ fontSize: 13.5, fontWeight: 700, color: 'var(--accent)' }}>
            ↑ {fmtVpnSpeed(ulBps)}
          </span>
          <span className="mono tnum" style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>
            Пик: {fmtVpnSpeed(peakUl)}
          </span>
        </div>
      </div>

      {/* Live SVG Chart */}
      <div
        style={{
          borderRadius: 6,
          background: 'var(--bg-input)',
          border: '1px solid var(--border-soft)',
          padding: '6px 8px 4px',
        }}
      >
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 3, fontSize: 9.8, color: 'var(--text-dim)' }}>
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, color: 'var(--emerald)' }}>
              <span style={{ width: 8, height: 2, background: 'var(--emerald)', display: 'inline-block' }} /> ↓ DL
            </span>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, color: 'var(--accent)' }}>
              <span style={{ width: 8, height: 2, background: 'var(--accent)', display: 'inline-block' }} /> ↑ UL
            </span>
          </span>
          <span className="mono tnum">Шкала до {fmtVpnSpeed(chartMax)}</span>
        </div>
        <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} style={{ width: '100%', height: h, display: 'block', overflow: 'visible' }}>
          <defs>
            <linearGradient id={gradDlId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="rgba(52, 211, 153, 0.32)" />
              <stop offset="100%" stopColor="rgba(52, 211, 153, 0.02)" />
            </linearGradient>
            <linearGradient id={gradUlId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="rgba(34, 211, 238, 0.22)" />
              <stop offset="100%" stopColor="rgba(34, 211, 238, 0.01)" />
            </linearGradient>
          </defs>
          <line x1="0" y1={h * 0.5} x2={w} y2={h * 0.5} stroke="var(--border-soft)" strokeDasharray="3 3" />
          <polygon points={dlArea} fill={`url(#${gradDlId})`} />
          <polyline points={ulPoly} fill="none" stroke="var(--accent)" strokeWidth="1.2" strokeDasharray="3 2" opacity="0.8" />
          <polyline points={dlPoly} fill="none" stroke="var(--emerald)" strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" />
          {isActive && (
            <circle cx={w} cy={lastDlY} r="3" fill="var(--emerald)" />
          )}
        </svg>
      </div>

      {/* Totals: Session / Month / Total */}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 6 }}>
        <div style={STAT_BOX_STYLE}>
          <div style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>Сессия</div>
          <div className="mono tnum" style={{ fontSize: 11.8, fontWeight: 600, color: 'var(--text)' }}>
            {fmtVpnBytes(sessionTotal)}
          </div>
          {data && (
            <div className="mono tnum" style={{ fontSize: 9.4, color: 'var(--text-dim)' }}>
              ↓{fmtVpnBytes(data.session_rx_bytes)} · ↑{fmtVpnBytes(data.session_tx_bytes)}
            </div>
          )}
        </div>
        <div style={STAT_BOX_STYLE}>
          <div style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>{fmtMonthLabel(data?.month_key || '')}</div>
          <div className="mono tnum" style={{ fontSize: 11.8, fontWeight: 600, color: 'var(--accent)' }}>
            {fmtVpnBytes(monthTotal)}
          </div>
          {data && (
            <div className="mono tnum" style={{ fontSize: 9.4, color: 'var(--text-dim)' }}>
              ↓{fmtVpnBytes(data.month_rx_bytes)} · ↑{fmtVpnBytes(data.month_tx_bytes)}
            </div>
          )}
        </div>
        <div style={STAT_BOX_STYLE}>
          <div style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>Всего</div>
          <div className="mono tnum" style={{ fontSize: 11.8, fontWeight: 600, color: 'var(--text)' }}>
            {fmtVpnBytes(allTotal)}
          </div>
          {data && (
            <div className="mono tnum" style={{ fontSize: 9.4, color: 'var(--text-dim)' }}>
              ↓{fmtVpnBytes(data.total_rx_bytes)} · ↑{fmtVpnBytes(data.total_tx_bytes)}
            </div>
          )}
        </div>
      </div>

      {/* Per-Engine Breakdown */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
        <span style={{ fontSize: 10, color: 'var(--text-dim)', textTransform: 'uppercase', letterSpacing: '0.03em' }}>
          Движки и ресурсы
        </span>
        <div style={ENGINE_ROW_STYLE}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
            <span className={`status-dot ${matrixOnline ? ((data?.matrix_dl_bps ?? 0) > 512 ? 'emerald pulse' : 'accent') : 'muted'}`} style={{ width: 6, height: 6 }} />
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 11.2, fontWeight: 600, color: 'var(--text)' }}>
                MatriX <span style={{ fontWeight: 400, color: 'var(--text-dim)', fontSize: 10.2 }}>({activeTorrents} торр.{pingMs > 0 ? ` · ${pingMs} мс` : ''})</span>
              </div>
              <div className="mono tnum" style={{ fontSize: 9.8, color: 'var(--text-muted)' }}>
                Кэш RAM: {cacheMb.toFixed(0)} МБ · Сессия: {fmtVpnBytes((data?.session_matrix_rx ?? 0) + (data?.session_matrix_tx ?? 0))}
              </div>
            </div>
          </div>
          <div className="mono tnum" style={{ textAlign: 'right', fontSize: 10.5, flexShrink: 0 }}>
            <div style={{ color: 'var(--emerald)' }}>↓ {fmtVpnSpeed(data?.matrix_dl_bps ?? telemetry.matrix_dl_bps ?? 0)}</div>
            <div style={{ color: 'var(--text-dim)' }}>↑ {fmtVpnSpeed(data?.matrix_ul_bps ?? telemetry.matrix_ul_bps ?? 0)}</div>
          </div>
        </div>

        <div style={ENGINE_ROW_STYLE}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
            <span className={`status-dot ${rqbitOnline ? ((data?.rqbit_dl_bps ?? 0) > 512 ? 'emerald pulse' : 'accent') : 'muted'}`} style={{ width: 6, height: 6 }} />
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 11.2, fontWeight: 600, color: 'var(--text)' }}>
                rqbit <span style={{ fontWeight: 400, color: 'var(--text-dim)', fontSize: 10.2 }}>({offlineCount} оффлайн)</span>
              </div>
              <div className="mono tnum" style={{ fontSize: 9.8, color: 'var(--text-muted)' }}>
                Диск свободен: {freeDisk.toFixed(1)} ГБ · Сессия: {fmtVpnBytes((data?.session_rqbit_rx ?? 0) + (data?.session_rqbit_tx ?? 0))}
              </div>
            </div>
          </div>
          <div className="mono tnum" style={{ textAlign: 'right', fontSize: 10.5, flexShrink: 0 }}>
            <div style={{ color: 'var(--emerald)' }}>↓ {fmtVpnSpeed(data?.rqbit_dl_bps ?? telemetry.rqbit_dl_bps ?? 0)}</div>
            <div style={{ color: 'var(--text-dim)' }}>↑ {fmtVpnSpeed(data?.rqbit_ul_bps ?? telemetry.rqbit_ul_bps ?? 0)}</div>
          </div>
        </div>
      </div>

      {/* Footer note & actions */}
      <div style={{ fontSize: 9.8, color: 'var(--text-dim)', lineHeight: 1.35 }}>
        Канал: <strong style={{ color: 'var(--text-muted)' }}>{channelLabel}</strong> · Месячная статистика хранится в{' '}
        <span className="mono">p2p_traffic.json</span>.
      </div>

      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, flexWrap: 'wrap', paddingTop: 5, borderTop: '1px solid var(--border-soft)' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            type="button"
            className="btn btn-xs"
            onClick={() => void handleReset(false)}
            disabled={resetting}
            title="Сбросить только счётчик текущей сессии"
            data-log-action="Сбросить сессию P2P-трафика (виджет скорости)"
          >
            {resetting ? '…' : 'Сброс сессии'}
          </button>
          <button
            type="button"
            className="btn btn-xs"
            onClick={() => void handleReset(true)}
            disabled={resetting}
            title="Обнулить счётчики за месяц и всё время"
            data-log-action="Сбросить всю статистику P2P-трафика"
          >
            Всё
          </button>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          {onOpenDiagnostics && (
            <button
              type="button"
              className="btn btn-xs"
              onClick={() => {
                onClose();
                onOpenDiagnostics();
              }}
              data-log-action="Открыть Монитор из виджета скорости"
            >
              Монитор
            </button>
          )}
          {onOpenEngineSettings && (
            <button
              type="button"
              className="btn btn-xs accent"
              onClick={() => {
                onClose();
                onOpenEngineSettings();
              }}
              data-log-action="Открыть настройки MatriX/rqbit из виджета скорости"
            >
              Движки
            </button>
          )}
        </div>
      </div>
    </div>
  );
};

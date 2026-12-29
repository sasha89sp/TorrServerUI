import React from 'react';
import { ArgusIcon } from '../ArgusIcon';

function fmtSpeedShort(bps: number): string {
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} МБ/с`;
  if (bps >= 1_000) return `${Math.round(bps / 1_000)} КБ/с`;
  return `${bps} Б/с`;
}

const CARD_STYLE: React.CSSProperties = {
  background: 'var(--card-subtle-bg)',
  border: '1px solid var(--border-soft)',
  borderRadius: 6,
  padding: '5px 9px',
  display: 'flex',
  flexDirection: 'column',
  justifyContent: 'space-between',
  height: 52,
  minWidth: 96,
  flexShrink: 0,
  boxSizing: 'border-box',
};

const TONE_COLOR: Record<string, string> = {
  default: 'var(--text)',
  emerald: 'var(--emerald)',
  accent: 'var(--accent)',
  amber: 'var(--amber)',
  rose: '#fb7185',
};

export const MetricTile: React.FC<{ label: string; value: string; tone?: string }> = ({
  label,
  value,
  tone = 'default',
}) => (
  <div style={CARD_STYLE}>
    <span style={{ fontSize: 10, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>{label}</span>
    <span
      className="mono tnum"
      style={{ fontSize: 13, fontWeight: 600, color: TONE_COLOR[tone] || 'var(--text)', whiteSpace: 'nowrap' }}
    >
      {value}
    </span>
  </div>
);

export const SpeedSparkTile: React.FC<{
  speedHistory: number[];
  dlBps: number;
  ulBps: number;
  pingMs: number;
}> = ({ speedHistory, dlBps, ulBps, pingMs }) => {
  const pts = speedHistory.length >= 2 ? speedHistory.slice(-24) : [0, 0, 0, 0, dlBps];
  const max = Math.max(1000, ...pts);
  const w = 104;
  const h = 20;
  const poly = pts
    .map((v, i) => {
      const x = (i / Math.max(1, pts.length - 1)) * w;
      const y = h - (Math.max(0, v) / max) * (h - 2) - 1;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(' ');
  const area = `0,${h} ${poly} ${w},${h}`;

  return (
    <div style={{ ...CARD_STYLE, minWidth: 148 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6 }}>
        <span className="mono tnum" style={{ fontSize: 10, color: 'var(--accent)', whiteSpace: 'nowrap' }}>
          ↓ {fmtSpeedShort(dlBps)}
        </span>
        <span className="mono tnum" style={{ fontSize: 9.8, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
          ↑ {fmtSpeedShort(ulBps)} · {pingMs} мс
        </span>
      </div>
      <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} style={{ width: '100%', height: h, display: 'block' }}>
        <polygon points={area} fill="rgba(34, 211, 238, 0.14)" />
        <polyline points={poly} fill="none" stroke="var(--accent)" strokeWidth="1.5" strokeLinejoin="round" />
      </svg>
    </div>
  );
};

export const GaugeTile: React.FC<{
  label: string;
  value: string;
  pct: number;
  color: string;
}> = ({ label, value, pct, color }) => {
  const safe = Math.max(0, Math.min(100, Math.round(pct)));
  return (
    <div style={{ ...CARD_STYLE, minWidth: 126 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8, alignItems: 'baseline' }}>
        <span style={{ fontSize: 10, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>{label}</span>
        <span className="mono tnum" style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--text)', whiteSpace: 'nowrap' }}>
          {value}
        </span>
      </div>
      <div style={{ height: 5, borderRadius: 99, background: 'var(--track-bg)', overflow: 'hidden' }}>
        <div style={{ height: '100%', width: `${safe}%`, background: color, borderRadius: 99, transition: 'width 0.25s ease' }} />
      </div>
    </div>
  );
};

export const FormatMixTile: React.FC<{ flacCnt: number; mp3Cnt: number; otherCnt: number }> = ({
  flacCnt,
  mp3Cnt,
  otherCnt,
}) => {
  const total = Math.max(1, flacCnt + mp3Cnt + otherCnt);
  const fp = (flacCnt / total) * 100;
  const mp = (mp3Cnt / total) * 100;
  const op = Math.max(0, 100 - fp - mp);
  return (
    <div style={{ ...CARD_STYLE, minWidth: 132 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', gap: 6, fontSize: 10, whiteSpace: 'nowrap' }}>
        <span style={{ color: 'var(--accent)' }}>FLAC {flacCnt}</span>
        <span style={{ color: 'var(--emerald)' }}>MP3 {mp3Cnt}</span>
        {otherCnt > 0 && <span style={{ color: 'var(--text-dim)' }}>{otherCnt}</span>}
      </div>
      <div style={{ display: 'flex', height: 6, borderRadius: 99, overflow: 'hidden', background: 'var(--track-bg)' }}>
        {fp > 0 && <div style={{ width: `${fp}%`, background: 'var(--accent)' }} />}
        {mp > 0 && <div style={{ width: `${mp}%`, background: 'var(--emerald)' }} />}
        {op > 0 && <div style={{ width: `${op}%`, background: 'rgba(148,163,184,0.45)' }} />}
      </div>
    </div>
  );
};

export const RatingsTile: React.FC<{ kpAvg: number | null; imdbAvg: number | null }> = ({ kpAvg, imdbAvg }) => (
  <div style={{ ...CARD_STYLE, minWidth: 122 }}>
    <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 10 }}>
      <span style={{ width: 26, color: 'var(--amber)' }}>КП</span>
      <div style={{ flex: 1, height: 4, borderRadius: 99, background: 'var(--track-bg)', overflow: 'hidden' }}>
        <div style={{ height: '100%', width: `${kpAvg ? Math.min(100, kpAvg * 10) : 0}%`, background: 'var(--amber)' }} />
      </div>
      <span className="mono tnum" style={{ color: 'var(--text)', minWidth: 20, textAlign: 'right' }}>
        {kpAvg ? kpAvg.toFixed(1) : '—'}
      </span>
    </div>
    <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 10 }}>
      <span style={{ width: 26, color: 'var(--accent)' }}>IMDb</span>
      <div style={{ flex: 1, height: 4, borderRadius: 99, background: 'var(--track-bg)', overflow: 'hidden' }}>
        <div style={{ height: '100%', width: `${imdbAvg ? Math.min(100, imdbAvg * 10) : 0}%`, background: 'var(--accent)' }} />
      </div>
      <span className="mono tnum" style={{ color: 'var(--text)', minWidth: 20, textAlign: 'right' }}>
        {imdbAvg ? imdbAvg.toFixed(1) : '—'}
      </span>
    </div>
  </div>
);

export const LampaTvTile: React.FC<{
  shortValue: string;
  isFallback: boolean;
  detailText: string;
  onClick?: () => void;
}> = ({ shortValue, isFallback, detailText, onClick }) => {
  const toneColor = isFallback ? 'var(--amber)' : 'var(--accent)';
  return (
    <button
      type="button"
      onClick={onClick}
      title={detailText}
      data-log-action="Статус Lampa TV (верхний статус-бар)"
      style={{
        ...CARD_STYLE,
        minWidth: 116,
        cursor: onClick ? 'pointer' : 'default',
        textAlign: 'left',
        fontFamily: 'inherit',
        borderColor: isFallback ? 'rgba(245, 158, 11, 0.38)' : 'var(--border-soft)',
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 5,
          fontSize: 10,
          color: 'var(--text-dim)',
          whiteSpace: 'nowrap',
        }}
      >
        <span style={{ color: toneColor, display: 'inline-flex', alignItems: 'center' }}>
          <ArgusIcon name="tv" size={11} />
        </span>
        <span>Lampa TV</span>
      </div>
      <span
        className="tnum"
        style={{
          fontSize: 12.2,
          fontWeight: 600,
          color: toneColor,
          whiteSpace: 'nowrap',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          maxWidth: 164,
        }}
      >
        {shortValue}
      </span>
    </button>
  );
};

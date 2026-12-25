import React from 'react';
import { ArgusIcon } from '../ArgusIcon';

export interface UnifiedMiniAudioProps {
  title: string;
  subtitle?: string;
  isPlaying: boolean;
  isResolving?: boolean;
  progressSec: number;
  durationSec: number;
  onTogglePlay: () => void;
  onStop: () => void;
  onSeek: (sec: number) => void;
  onClose?: () => void;
}

function fmtSec(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
}

export const UnifiedMiniAudioBar: React.FC<UnifiedMiniAudioProps> = ({
  title,
  subtitle,
  isPlaying,
  isResolving = false,
  progressSec,
  durationSec,
  onTogglePlay,
  onStop,
  onSeek,
  onClose,
}) => {
  const maxDur = durationSec > 0 ? durationSec : Math.max(progressSec + 1, 1);
  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: 8,
        padding: '4px 10px',
        background: 'var(--bg-surface)',
        borderTop: '1px solid var(--border)',
        flexShrink: 0,
        minHeight: 34,
        flexWrap: 'wrap',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
        <button
          type="button"
          className="argus-btn xs primary"
          onClick={onTogglePlay}
          title={isResolving ? 'Загрузка потока…' : isPlaying ? 'Пауза' : 'Воспроизвести'}
          style={{ width: 24, height: 22, padding: 0, justifyContent: 'center' }}
        >
          <ArgusIcon name={isResolving ? 'clock' : isPlaying ? 'pause' : 'play'} size={11} />
        </button>
        <button
          type="button"
          className="argus-btn xs"
          onClick={onStop}
          title="Остановить"
          style={{ width: 22, height: 22, padding: 0, justifyContent: 'center' }}
        >
          <ArgusIcon name="square" size={9} />
        </button>
      </div>

      <div
        style={{
          minWidth: 0,
          flex: '0 1 220px',
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          overflow: 'hidden',
        }}
      >
        <ArgusIcon name="music" size={12} />
        <span
          style={{
            fontSize: 11.4,
            fontWeight: 600,
            color: 'var(--text)',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
          title={subtitle ? `${title} — ${subtitle}` : title}
        >
          {title}
        </span>
        {subtitle && (
          <span
            style={{
              fontSize: 10.6,
              color: 'var(--text-dim)',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            {subtitle}
          </span>
        )}
      </div>

      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: '1 1 140px', minWidth: 100 }}>
        <span className="mono tnum" style={{ fontSize: 10.2, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
          {fmtSec(progressSec)}
        </span>
        <input
          type="range"
          min={0}
          max={maxDur}
          value={Math.min(progressSec, maxDur)}
          onChange={(e) => onSeek(Number(e.target.value))}
          style={{ flex: 1, minWidth: 50, accentColor: 'var(--accent)' }}
          aria-label="Перемотка аудио"
        />
        <span className="mono tnum" style={{ fontSize: 10.2, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
          {durationSec > 0 ? fmtSec(durationSec) : '--:--'}
        </span>
      </div>

      {onClose && (
        <button
          type="button"
          className="btn-icon"
          style={{ width: 20, height: 20, marginLeft: 'auto' }}
          onClick={onClose}
          title="Закрыть мини-плеер"
        >
          <ArgusIcon name="x" size={11} />
        </button>
      )}
    </div>
  );
};

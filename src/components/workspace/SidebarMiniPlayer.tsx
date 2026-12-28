import React from 'react';
import { ArgusIcon } from '../ArgusIcon';

export interface MiniAudioProps {
  title: string;
  subtitle?: string;
  source?: string;
  coverUrl?: string;
  isPlaying: boolean;
  isResolving?: boolean;
  progressSec: number;
  durationSec: number;
  muted?: boolean;
  liked?: boolean;
  lyricsOpen?: boolean;
  onTogglePlay: () => void;
  onStop: () => void;
  onPrev?: () => void;
  onNext?: () => void;
  onSeek?: (sec: number) => void;
  onToggleMute?: () => void;
  onToggleLike?: () => void;
  onToggleLyrics?: () => void;
  onOpenSource?: () => void;
}

function fmtShortTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec || 0));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r < 10 ? '0' : ''}${r}`;
}

export const SidebarMiniPlayer: React.FC<{ miniAudio: MiniAudioProps; isRail: boolean }> = ({
  miniAudio,
  isRail,
}) => {
  const maxDur = Math.max(1, miniAudio.durationSec || 0);
  const curSec = Math.max(0, Math.min(maxDur, miniAudio.progressSec || 0));
  const pct = miniAudio.durationSec > 0 ? Math.max(0, Math.min(100, (curSec / maxDur) * 100)) : miniAudio.isPlaying ? 25 : 0;

  if (isRail) {
    return (
      <div
        style={{
          margin: '4px 4px 2px',
          padding: '4px 2px',
          borderRadius: 'var(--radius)',
          background: 'var(--bg-elevated)',
          border: `1px solid ${miniAudio.isPlaying ? 'rgba(var(--accent-rgb), 0.55)' : 'var(--border-soft)'}`,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          gap: 3,
          flexShrink: 0,
        }}
      >
        <button
          type="button"
          className="btn-icon"
          style={{ width: 24, height: 24, color: miniAudio.isPlaying ? 'var(--accent)' : undefined }}
          onClick={miniAudio.onTogglePlay}
          title={`${miniAudio.source ? `[${miniAudio.source}] ` : ''}${miniAudio.title}`}
        >
          <ArgusIcon name={miniAudio.isResolving ? 'clock' : miniAudio.isPlaying ? 'pause' : 'play'} size={12} />
        </button>
        <div style={{ width: '80%', height: 2, borderRadius: 2, background: 'var(--border)', overflow: 'hidden' }}>
          <div style={{ width: `${pct}%`, height: '100%', background: 'var(--accent)' }} />
        </div>
      </div>
    );
  }

  return (
    <div
      style={{
        margin: '4px 6px 3px',
        padding: '7px 8px',
        borderRadius: 8,
        background: 'var(--bg-elevated)',
        border: `1px solid ${miniAudio.isPlaying ? 'rgba(var(--accent-rgb), 0.52)' : 'var(--border-soft)'}`,
        boxShadow: miniAudio.isPlaying ? '0 0 14px rgba(34, 211, 238, 0.12)' : undefined,
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
        flexShrink: 0,
      }}
    >
      {/* Top: cover glow + clickable source/title + live EQ */}
      <div
        onClick={miniAudio.onOpenSource}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 7,
          minWidth: 0,
          cursor: miniAudio.onOpenSource ? 'pointer' : 'default',
        }}
        title={miniAudio.onOpenSource ? `Открыть «${miniAudio.source || 'плеер'}»` : miniAudio.title}
      >
        <div
          style={{
            width: 30,
            height: 30,
            borderRadius: 6,
            flexShrink: 0,
            overflow: 'hidden',
            background: 'var(--bg-chrome)',
            border: `1px solid ${miniAudio.isPlaying ? 'rgba(34, 211, 238, 0.65)' : 'var(--border)'}`,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: 'var(--accent)',
          }}
        >
          {miniAudio.coverUrl ? (
            <img
              src={miniAudio.coverUrl}
              alt=""
              referrerPolicy="no-referrer"
              style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
            />
          ) : (
            <ArgusIcon name="music" size={14} />
          )}
        </div>
        <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 1 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 4, minWidth: 0 }}>
            {miniAudio.source && (
              <span
                className="mono"
                style={{
                  fontSize: 9,
                  padding: '0 4px',
                  borderRadius: 4,
                  background: 'rgba(var(--accent-rgb), 0.16)',
                  color: 'var(--accent)',
                  flexShrink: 0,
                  lineHeight: 1.45,
                }}
              >
                {miniAudio.source}
              </span>
            )}
            <span
              style={{
                fontSize: 11,
                fontWeight: 600,
                color: 'var(--text)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
                flex: 1,
                minWidth: 0,
              }}
            >
              {miniAudio.title}
            </span>
            {miniAudio.isPlaying && (
              <span className="ax-eq" aria-hidden="true">
                <span />
                <span />
                <span />
              </span>
            )}
          </div>
          {miniAudio.subtitle && (
            <span
              style={{
                fontSize: 9.8,
                color: 'var(--text-muted)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {miniAudio.subtitle}
            </span>
          )}
        </div>
      </div>

      {/* Interactive seek scrubber + timestamps */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
        <span className="mono tnum" style={{ fontSize: 9.4, color: 'var(--text-dim)', minWidth: 24 }}>
          {fmtShortTime(miniAudio.progressSec)}
        </span>
        <div
          role={miniAudio.onSeek ? 'slider' : undefined}
          aria-valuenow={Math.round(pct)}
          aria-valuemin={0}
          aria-valuemax={100}
          onClick={(e) => {
            if (!miniAudio.onSeek || miniAudio.durationSec <= 0) return;
            const rect = e.currentTarget.getBoundingClientRect();
            if (rect.width > 0) {
              const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
              miniAudio.onSeek(ratio * miniAudio.durationSec);
            }
          }}
          style={{
            flex: 1,
            height: 12,
            display: 'flex',
            alignItems: 'center',
            cursor: miniAudio.onSeek && miniAudio.durationSec > 0 ? 'pointer' : 'default',
          }}
          title={miniAudio.onSeek ? 'Перемотать трек' : undefined}
        >
          <div style={{ width: '100%', height: 3.5, borderRadius: 99, background: 'var(--track-bg)', position: 'relative' }}>
            <div
              style={{
                width: `${pct}%`,
                height: '100%',
                borderRadius: 99,
                background: 'linear-gradient(90deg, #06b6d4, #22d3ee 60%, #34d399)',
                position: 'relative',
              }}
            >
              {miniAudio.onSeek && miniAudio.durationSec > 0 && (
                <span
                  style={{
                    position: 'absolute',
                    right: -3.5,
                    top: '50%',
                    transform: 'translateY(-50%)',
                    width: 7,
                    height: 7,
                    borderRadius: '50%',
                    background: 'var(--bg-elevated)',
                    border: '1.5px solid var(--accent)',
                  }}
                />
              )}
            </div>
          </div>
        </div>
        <span className="mono tnum" style={{ fontSize: 9.4, color: 'var(--text-dim)', minWidth: 24, textAlign: 'right' }}>
          {miniAudio.durationSec > 0 ? fmtShortTime(miniAudio.durationSec) : '—'}
        </span>
      </div>

      {/* Controls: Mute · Like · Prev · Play/Pause · Next · Stop */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 2 }}>
        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 1 }}>
          {miniAudio.onToggleMute && (
            <button
              type="button"
              className="btn-icon"
              style={{ width: 20, height: 20, color: miniAudio.muted ? 'var(--amber)' : undefined }}
              onClick={miniAudio.onToggleMute}
              title={miniAudio.muted ? 'Включить звук' : 'Без звука'}
            >
              <ArgusIcon name={miniAudio.muted ? 'volume-x' : 'volume'} size={11} />
            </button>
          )}
          {miniAudio.onToggleLike && (
            <button
              type="button"
              className={`btn-icon${miniAudio.liked ? ' rose' : ''}`}
              style={{ width: 20, height: 20, color: miniAudio.liked ? 'var(--rose)' : undefined }}
              onClick={miniAudio.onToggleLike}
              title={miniAudio.liked ? 'Убрать из любимого' : 'Нравится'}
            >
              <ArgusIcon name="heart" size={11} />
            </button>
          )}
        </div>

        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
          {miniAudio.onPrev && (
            <button type="button" className="btn-icon" style={{ width: 20, height: 20 }} onClick={miniAudio.onPrev} title="Предыдущий трек">
              <ArgusIcon name="skip-back" size={11} />
            </button>
          )}
          <button
            type="button"
            style={{
              width: 24,
              height: 24,
              borderRadius: '50%',
              border: `1px solid ${miniAudio.isResolving ? 'var(--amber)' : 'rgba(34, 211, 238, 0.8)'}`,
              background: 'radial-gradient(circle at 30% 30%, rgba(34, 211, 238, 0.25), rgba(34, 211, 238, 0.08))',
              color: miniAudio.isResolving ? 'var(--amber)' : 'var(--accent)',
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              cursor: 'pointer',
            }}
            onClick={miniAudio.onTogglePlay}
            title={miniAudio.isPlaying ? 'Пауза' : 'Воспроизвести'}
          >
            <ArgusIcon name={miniAudio.isResolving ? 'refresh' : miniAudio.isPlaying ? 'pause' : 'play'} size={11} />
          </button>
          {miniAudio.onNext && (
            <button type="button" className="btn-icon" style={{ width: 20, height: 20 }} onClick={miniAudio.onNext} title="Следующий трек">
              <ArgusIcon name="skip-forward" size={11} />
            </button>
          )}
        </div>

        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 1 }}>
          {miniAudio.onToggleLyrics && (
            <button
              type="button"
              className="btn-icon"
              style={{ width: 20, height: 20, color: miniAudio.lyricsOpen ? 'var(--accent)' : undefined }}
              onClick={miniAudio.onToggleLyrics}
              title={miniAudio.lyricsOpen ? 'Закрыть текст песни' : 'Показать текст песни'}
              aria-label="Текст песни"
            >
              <ArgusIcon name="file-text" size={11} />
            </button>
          )}
          <button type="button" className="btn-icon" style={{ width: 20, height: 20 }} onClick={miniAudio.onStop} title="Остановить">
            <ArgusIcon name="square" size={10} />
          </button>
        </div>
      </div>
    </div>
  );
};

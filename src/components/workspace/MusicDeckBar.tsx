import React, { useEffect, useRef, useState } from 'react';
import type { MediaRow, TabId } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export type MusicPlayerPosition = 'bottom' | 'top';

export interface MusicDeckBarProps {
  activeTab: TabId;
  currentTrack: MediaRow | null;
  isPlaying: boolean;
  isResolving?: boolean;
  progressSec: number;
  durationSec: number;
  volume: number;
  muted: boolean;
  shuffle: boolean;
  repeatMode: 'off' | 'queue' | 'one';
  sleepTimerMin: number;
  replayGain: boolean;
  crossfade: boolean;
  tvCast: boolean;
  libraryCount: number;
  queueCount: number;
  waveBusy?: boolean;
  placement?: MusicPlayerPosition;
  onChangePlacement?: (pos: MusicPlayerPosition) => void;
  onTogglePlay: () => void;
  onStop: () => void;
  onPrev: () => void;
  onNext: () => void;
  onSeek: (sec: number) => void;
  onVolumeChange: (vol: number) => void;
  onToggleMute: () => void;
  onToggleShuffle: () => void;
  onCycleRepeat: () => void;
  onToggleLike: (row: MediaRow) => void;
  onDislike: (row: MediaRow) => void;
  onToggleSaveOffline: (row: MediaRow) => void;
  onToggleTvCast: () => void;
  onCycleSleepTimer: () => void;
  onToggleReplayGain: () => void;
  onToggleCrossfade: () => void;
  onRebuildWave: () => void;
  onSeedAll: () => void;
  onClearQueue: () => void;
  onToast: (msg: string) => void;
}

function fmtSec(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
}

export const MusicDeckBar: React.FC<MusicDeckBarProps> = ({
  activeTab,
  currentTrack,
  isPlaying,
  isResolving = false,
  progressSec,
  durationSec,
  volume,
  muted,
  shuffle,
  repeatMode,
  sleepTimerMin,
  replayGain,
  crossfade,
  tvCast,
  libraryCount,
  queueCount,
  waveBusy = false,
  placement = 'bottom',
  onChangePlacement,
  onTogglePlay,
  onStop,
  onPrev,
  onNext,
  onSeek,
  onVolumeChange,
  onToggleMute,
  onToggleShuffle,
  onCycleRepeat,
  onToggleLike,
  onDislike,
  onToggleSaveOffline,
  onToggleTvCast,
  onCycleSleepTimer,
  onToggleReplayGain,
  onToggleCrossfade,
  onRebuildWave,
  onSeedAll,
  onClearQueue,
  onToast,
}) => {
  const [menuOpen, setMenuOpen] = useState(false);
  const [coverErr, setCoverErr] = useState(false);
  const menuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setCoverErr(false);
  }, [currentTrack?.id, currentTrack?.poster_url]);

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) setMenuOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [menuOpen]);

  const effVol = muted ? 0 : Math.max(0, Math.min(1, volume));
  const pct = durationSec > 0 ? Math.max(0, Math.min(100, (progressSec / durationSec) * 100)) : 0;
  const isOffline = currentTrack?.offline_state === 'offline';
  const isPreview = Boolean(
    currentTrack?.stream_url &&
      (currentTrack.stream_url.includes('dzcdn.net') || currentTrack.stream_url.includes('mzstatic.com'))
  );
  const hasMenuAccent = crossfade || sleepTimerMin > 0 || tvCast;

  return (
    <div className={`ax-wave-player ${placement === 'top' ? 'pos-top' : 'pos-bottom'}`}>
      {/* Zone 1: Artwork with soft glow + Title + Live mini-EQ */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 9, minWidth: 0 }}>
        <div
          style={{
            width: 40,
            height: 40,
            borderRadius: 7,
            flexShrink: 0,
            overflow: 'hidden',
            background: currentTrack
              ? `linear-gradient(145deg, rgba(${currentTrack.poster_tint}, 0.92), rgba(${currentTrack.poster_tint}, 0.32))`
              : 'var(--bg-elevated)',
            border: `1px solid ${isPlaying ? 'rgba(34, 211, 238, 0.7)' : 'var(--border)'}`,
            boxShadow: isPlaying ? '0 0 14px rgba(34, 211, 238, 0.18)' : 'none',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: '#f8fafc',
            fontWeight: 700,
            fontSize: 12,
          }}
        >
          {currentTrack?.poster_url && !coverErr ? (
            <img
              src={currentTrack.poster_url}
              alt={currentTrack.title}
              referrerPolicy="no-referrer"
              onError={() => setCoverErr(true)}
              style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
            />
          ) : currentTrack ? (
            currentTrack.poster_code
          ) : (
            <ArgusIcon name="music" size={16} />
          )}
        </div>

        <div style={{ minWidth: 0, flex: 1 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, minWidth: 0 }}>
            <span style={{ fontWeight: 600, fontSize: 12.6, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {currentTrack ? currentTrack.title : 'Выберите трек или нажмите «Волна»'}
            </span>
            {isPlaying && (
              <span className="ax-eq" aria-hidden="true">
                <span />
                <span />
                <span />
              </span>
            )}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 10.4, color: 'var(--text-muted)', whiteSpace: 'nowrap', overflow: 'hidden' }}>
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {currentTrack
                ? `${currentTrack.artist || 'Неизвестный'}${currentTrack.album ? ` · ${currentTrack.album}` : ''}`
                : 'Аудиоплеер готов'}
            </span>
            {currentTrack?.format && (
              <UiBadge tone={currentTrack.format.includes('FLAC') ? 'accent' : 'default'}>{currentTrack.format}</UiBadge>
            )}
            {isPreview && <UiBadge tone="amber">30с превью</UiBadge>}
            {isResolving && (
              <span style={{ fontSize: 10, fontWeight: 600, color: 'var(--amber)' }}>Загрузка…</span>
            )}
          </div>
        </div>
      </div>

      {/* Zone 2: Transport + Gradient Scrubber */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 0 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 5 }}>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 24, height: 24, color: shuffle ? 'var(--accent)' : undefined }}
            onClick={onToggleShuffle}
            title="Перемешивать (Mix)"
          >
            <ArgusIcon name="shuffle" size={12} />
          </button>
          <button type="button" className="btn-icon" style={{ width: 26, height: 26 }} onClick={onPrev} title="Предыдущий трек">
            <ArgusIcon name="skip-back" size={13} />
          </button>
          <button
            type="button"
            style={{
              width: 32,
              height: 32,
              borderRadius: '50%',
              border: `1px solid ${isResolving ? 'var(--amber)' : 'rgba(34, 211, 238, 0.85)'}`,
              background: isResolving
                ? 'rgba(245, 158, 11, 0.16)'
                : 'radial-gradient(circle at 30% 30%, rgba(34, 211, 238, 0.28), rgba(34, 211, 238, 0.08))',
              color: isResolving ? 'var(--amber)' : 'var(--accent)',
              boxShadow: isPlaying ? '0 0 12px rgba(34, 211, 238, 0.22)' : 'none',
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              cursor: 'pointer',
            }}
            onClick={onTogglePlay}
            title={isResolving ? 'Подключение…' : isPlaying ? 'Пауза' : 'Воспроизвести'}
          >
            <ArgusIcon name={isResolving ? 'clock' : isPlaying ? 'pause' : 'play'} size={14} />
          </button>
          <button type="button" className="btn-icon" style={{ width: 26, height: 26 }} onClick={onNext} title="Следующий трек">
            <ArgusIcon name="skip-forward" size={13} />
          </button>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 24, height: 24, color: repeatMode !== 'off' ? 'var(--accent)' : undefined }}
            onClick={onCycleRepeat}
            title={`Повтор: ${repeatMode === 'one' ? '1 трек' : repeatMode === 'queue' ? 'Очередь' : 'Выкл'}`}
          >
            <ArgusIcon name="repeat" size={12} />
          </button>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
          <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-muted)', minWidth: 32 }}>
            {fmtSec(progressSec)}
          </span>
          <div
            role="slider"
            aria-valuenow={Math.round(pct)}
            aria-valuemin={0}
            aria-valuemax={100}
            onClick={(e) => {
              const rect = e.currentTarget.getBoundingClientRect();
              if (rect.width > 0 && durationSec > 0) {
                const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
                onSeek(ratio * durationSec);
              }
            }}
            style={{ flex: 1, height: 12, display: 'flex', alignItems: 'center', cursor: 'pointer' }}
          >
            <div style={{ width: '100%', height: 4, borderRadius: 99, background: 'rgba(255,255,255,0.09)', position: 'relative' }}>
              <div
                style={{
                  width: `${pct}%`,
                  height: '100%',
                  borderRadius: 99,
                  background: 'linear-gradient(90deg, #06b6d4, #22d3ee 60%, #34d399)',
                  position: 'relative',
                  transition: isPlaying ? 'width 0.25s linear' : 'none',
                }}
              >
                <span
                  style={{
                    position: 'absolute',
                    right: -5,
                    top: '50%',
                    transform: 'translateY(-50%)',
                    width: 10,
                    height: 10,
                    borderRadius: '50%',
                    background: 'var(--bg-elevated)',
                    border: '2px solid var(--accent)',
                    boxShadow: '0 0 6px rgba(34, 211, 238, 0.55)',
                  }}
                />
              </div>
            </div>
          </div>
          <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-muted)', minWidth: 32, textAlign: 'right' }}>
            {fmtSec(durationSec)}
          </span>
        </div>
      </div>

      {/* Zone 3: Volume pill + Quick actions + More menu */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 4, justifyContent: 'flex-end', flexWrap: 'wrap' }}>
        <div
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 4,
            padding: '2px 7px',
            borderRadius: 99,
            background: 'var(--bg-input)',
            border: '1px solid var(--border-soft)',
          }}
        >
          <button
            type="button"
            className="btn-icon"
            style={{ width: 20, height: 20 }}
            onClick={onToggleMute}
            title={muted ? 'Включить звук' : 'Выключить звук'}
          >
            <ArgusIcon name={muted || volume <= 0.01 ? 'volume-x' : 'volume'} size={12} />
          </button>
          <input
            type="range"
            min={0}
            max={100}
            value={Math.round(effVol * 100)}
            onChange={(e) => onVolumeChange(Number(e.target.value) / 100)}
            style={{ width: 54, accentColor: 'var(--accent)', cursor: 'pointer' }}
            title="Громкость"
          />
          <span className="mono tnum" style={{ fontSize: 9.8, minWidth: 24, textAlign: 'right', color: 'var(--text-muted)' }}>
            {Math.round(effVol * 100)}%
          </span>
        </div>

        <UiButton
          size="xs"
          variant={currentTrack?.liked ? 'accent' : 'default'}
          disabled={!currentTrack}
          onClick={() => currentTrack && onToggleLike(currentTrack)}
          title="Нравится"
        >
          <ArgusIcon name="heart" size={12} />
        </UiButton>
        <UiButton
          size="xs"
          disabled={!currentTrack}
          onClick={() => currentTrack && onDislike(currentTrack)}
          title="Не моё"
        >
          <ArgusIcon name="thumbs-down" size={12} />
        </UiButton>
        <UiButton
          size="xs"
          variant={isOffline ? 'accent' : 'default'}
          disabled={!currentTrack}
          onClick={() => currentTrack && onToggleSaveOffline(currentTrack)}
          title={isOffline ? 'Сохранено офлайн' : 'Сохранить офлайн'}
        >
          <ArgusIcon name={isOffline ? 'check' : 'download'} size={12} />
        </UiButton>
        <UiButton size="xs" variant="accent" disabled={waveBusy} onClick={onRebuildWave} title="Пересобрать волну">
          <ArgusIcon name="sparkles" size={11} />
          <span>{waveBusy ? 'Подбор…' : 'Волна'}</span>
        </UiButton>

        <div ref={menuRef} style={{ position: 'relative' }}>
          <button
            type="button"
            className={`argus-btn xs${menuOpen || hasMenuAccent ? ' accent' : ''}`}
            onClick={() => setMenuOpen((v) => !v)}
            title="Звук, таймер сна, Smart TV, позиция плеера"
          >
            <ArgusIcon name="sliders" size={11} />
            <ArgusIcon name="chevron-down" size={10} />
          </button>
          {menuOpen && (
            <div
              className="vt-ctx-menu"
              style={{
                position: 'absolute',
                right: 0,
                ...(placement === 'bottom'
                  ? { bottom: 'calc(100% + 5px)' }
                  : { top: 'calc(100% + 5px)' }),
                minWidth: 236,
                padding: 6,
                display: 'flex',
                flexDirection: 'column',
                gap: 2,
                zIndex: 70,
              }}
            >
              {onChangePlacement && (
                <>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      onChangePlacement(placement === 'bottom' ? 'top' : 'bottom');
                      setMenuOpen(false);
                    }}
                  >
                    <ArgusIcon name="layout" size={13} />
                    <span>Позиция: {placement === 'bottom' ? 'Снизу → перенести вверх' : 'Сверху → перенести вниз'}</span>
                  </button>
                  <div className="vt-ctx-sep" />
                </>
              )}
              <button type="button" className="vt-ctx-item" onClick={onStop}>
                <ArgusIcon name="square" size={12} />
                <span>Стоп</span>
              </button>
              <button type="button" className="vt-ctx-item" onClick={onToggleReplayGain}>
                <ArgusIcon name={replayGain ? 'check-square' : 'square'} size={13} />
                <span>ReplayGain (нормализация)</span>
              </button>
              <button type="button" className="vt-ctx-item" onClick={onToggleCrossfade}>
                <ArgusIcon name={crossfade ? 'check-square' : 'square'} size={13} />
                <span>Crossfade (переходы)</span>
              </button>
              <button type="button" className="vt-ctx-item" onClick={onCycleSleepTimer}>
                <ArgusIcon name="clock" size={13} />
                <span>Таймер сна: {sleepTimerMin > 0 ? `${sleepTimerMin} мин` : 'Выкл'}</span>
              </button>
              <div className="vt-ctx-sep" />
              <button
                type="button"
                className="vt-ctx-item"
                onClick={() => {
                  onToggleTvCast();
                  setMenuOpen(false);
                }}
              >
                <ArgusIcon name="tv" size={13} />
                <span>{tvCast ? 'Отключить ТВ' : 'Отправить на Smart TV'}</span>
              </button>
              <button
                type="button"
                className="vt-ctx-item"
                disabled={!currentTrack}
                onClick={() => {
                  if (!currentTrack) return;
                  const shareText = currentTrack.stream_url?.startsWith('http')
                    ? currentTrack.stream_url
                    : currentTrack.magnet?.startsWith('magnet:')
                      ? currentTrack.magnet
                      : `${currentTrack.artist || ''} — ${currentTrack.title}`.trim();
                  navigator.clipboard?.writeText(shareText).catch(() => undefined);
                  onToast(`Скопировано: ${currentTrack.title}`);
                  setMenuOpen(false);
                }}
              >
                <ArgusIcon name="share" size={13} />
                <span>Поделиться ссылкой</span>
              </button>
              {activeTab === 'my_tracks' && (
                <button
                  type="button"
                  className="vt-ctx-item"
                  onClick={() => {
                    onSeedAll();
                    setMenuOpen(false);
                  }}
                >
                  <ArgusIcon name="arrow-up" size={13} />
                  <span>Раздавать все ({libraryCount})</span>
                </button>
              )}
              {activeTab === 'queue' && (
                <button
                  type="button"
                  className="vt-ctx-item danger"
                  onClick={() => {
                    onClearQueue();
                    setMenuOpen(false);
                  }}
                >
                  <ArgusIcon name="trash" size={13} />
                  <span>Очистить очередь ({queueCount})</span>
                </button>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

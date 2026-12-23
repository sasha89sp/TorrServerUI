import React, { useEffect, useState } from 'react';
import type { MediaRow, TabId } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export interface MusicDeckBarProps {
  activeTab: TabId;
  currentTrack: MediaRow | null;
  isPlaying: boolean;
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
  const [soundOpen, setSoundOpen] = useState(false);

  useEffect(() => {
    if (!soundOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setSoundOpen(false);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [soundOpen]);

  const effVol = muted ? 0 : Math.max(0, Math.min(1, volume));
  const pct = durationSec > 0 ? Math.max(0, Math.min(100, (progressSec / durationSec) * 100)) : 0;
  const isOffline = currentTrack?.offline_state === 'offline';

  return (
    <div
      style={{
        position: 'relative',
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '8px 12px',
        display: 'flex',
        flexDirection: 'column',
        gap: 7,
        flexShrink: 0,
      }}
    >
      {/* Row 1: Artwork + Metadata | Transport | Volume + Sound */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 200, flex: '1 1 240px' }}>
          <div
            style={{
              width: 44,
              height: 44,
              borderRadius: 6,
              flexShrink: 0,
              background: currentTrack
                ? `linear-gradient(145deg, rgba(${currentTrack.poster_tint}, 0.92), rgba(${currentTrack.poster_tint}, 0.32))`
                : 'var(--bg-elevated)',
              border: `1px solid ${isPlaying ? 'var(--accent)' : 'var(--border)'}`,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              color: '#f8fafc',
              fontWeight: 700,
              fontSize: 13,
            }}
          >
            {currentTrack ? currentTrack.poster_code : <ArgusIcon name="music" size={18} />}
          </div>

          <div style={{ minWidth: 0, flex: 1 }}>
            <div
              style={{
                fontWeight: 600,
                fontSize: 13,
                whiteSpace: 'nowrap',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
              }}
            >
              {currentTrack ? currentTrack.title : 'Выберите трек или включите «Мою волну»'}
            </div>
            <div
              style={{
                fontSize: 11,
                color: 'var(--text-muted)',
                whiteSpace: 'nowrap',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
              }}
            >
              {currentTrack
                ? `${currentTrack.artist || 'Неизвестный'}${currentTrack.album ? ` — ${currentTrack.album}` : ''}`
                : 'Аудиоплеер готов к запуску'}
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 5, marginTop: 3, flexWrap: 'wrap' }}>
              {currentTrack?.format && (
                <UiBadge tone={currentTrack.format.includes('FLAC') ? 'accent' : 'default'}>
                  {currentTrack.format}
                  {currentTrack.bitrate ? ` ${currentTrack.bitrate}` : ''}
                </UiBadge>
              )}
              {currentTrack?.source && <UiBadge>{currentTrack.source}</UiBadge>}
              {currentTrack?.rgain && <UiBadge tone="emerald">RG {currentTrack.rgain}</UiBadge>}
              <span
                style={{
                  fontSize: 10.2,
                  fontWeight: 600,
                  color: isPlaying ? 'var(--accent)' : 'var(--text-dim)',
                }}
              >
                {isPlaying ? 'Играет' : currentTrack ? 'Пауза' : 'Ожидание'}
              </span>
            </div>
          </div>
        </div>

        {/* Center transport */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            type="button"
            className={`argus-btn xs${shuffle ? ' accent' : ''}`}
            onClick={onToggleShuffle}
            title="Перемешивать очередь"
          >
            <ArgusIcon name="refresh" size={12} />
            <span>Mix</span>
          </button>
          <button type="button" className="btn-icon" onClick={onPrev} title="Предыдущий трек">
            <ArgusIcon name="arrow-up" size={14} />
          </button>
          <button
            type="button"
            className="play-ring"
            style={{
              width: 36,
              height: 36,
              borderRadius: '50%',
              border: '1px solid var(--accent)',
              background: isPlaying ? 'rgba(var(--accent-rgb), 0.22)' : 'rgba(var(--accent-rgb), 0.12)',
              color: 'var(--accent)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              cursor: 'pointer',
            }}
            onClick={onTogglePlay}
            title={isPlaying ? 'Пауза' : 'Воспроизвести'}
          >
            <ArgusIcon name={isPlaying ? 'pause' : 'play'} size={16} />
          </button>
          <button type="button" className="btn-icon" onClick={onStop} title="Остановить">
            <ArgusIcon name="square" size={12} />
          </button>
          <button type="button" className="btn-icon" onClick={onNext} title="Следующий трек">
            <ArgusIcon name="arrow-down" size={14} />
          </button>
          <button
            type="button"
            className={`argus-btn xs${repeatMode !== 'off' ? ' accent' : ''}`}
            onClick={onCycleRepeat}
            title="Режим повтора (Выкл / Очередь / Трек)"
          >
            {repeatMode === 'one' ? 'Повтор 1' : repeatMode === 'queue' ? 'Повтор ∞' : 'Повтор'}
          </button>
        </div>

        {/* Right volume + sound settings */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 6,
              padding: '3px 8px',
              borderRadius: 16,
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
              <ArgusIcon name={muted || volume <= 0.01 ? 'x' : 'bolt'} size={12} />
            </button>
            <input
              type="range"
              min={0}
              max={100}
              value={Math.round(effVol * 100)}
              onChange={(e) => onVolumeChange(Number(e.target.value) / 100)}
              style={{ width: 72, accentColor: 'var(--accent)', cursor: 'pointer' }}
              title="Громкость"
            />
            <span className="mono tnum" style={{ fontSize: 10.5, minWidth: 28, textAlign: 'right', color: 'var(--text-muted)' }}>
              {Math.round(effVol * 100)}%
            </span>
          </div>

          <button
            type="button"
            className={`argus-btn xs${soundOpen || crossfade || sleepTimerMin > 0 ? ' accent' : ''}`}
            onClick={() => setSoundOpen((v) => !v)}
            title="ReplayGain, Crossfade и Таймер сна"
          >
            <ArgusIcon name="sliders" size={12} />
            <span>Звук</span>
          </button>
        </div>
      </div>

      {/* Row 2: Seek progress scrubber */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <span className="mono tnum" style={{ fontSize: 10.8, color: 'var(--text-muted)', minWidth: 36 }}>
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
          style={{
            flex: 1,
            height: 12,
            display: 'flex',
            alignItems: 'center',
            cursor: 'pointer',
          }}
        >
          <div
            style={{
              width: '100%',
              height: 4,
              borderRadius: 2,
              background: 'var(--bg-elevated)',
              position: 'relative',
              overflow: 'hidden',
            }}
          >
            <div
              style={{
                width: `${pct}%`,
                height: '100%',
                borderRadius: 2,
                background: 'var(--accent)',
                transition: isPlaying ? 'width 0.25s linear' : 'none',
              }}
            />
          </div>
        </div>
        <span className="mono tnum" style={{ fontSize: 10.8, color: 'var(--text-muted)', minWidth: 36, textAlign: 'right' }}>
          {fmtSec(durationSec)}
        </span>
      </div>

      {/* Row 3: Quick actions + subtab bulk controls */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <UiButton
            size="xs"
            variant={currentTrack?.liked ? 'accent' : 'default'}
            disabled={!currentTrack}
            onClick={() => currentTrack && onToggleLike(currentTrack)}
          >
            <ArgusIcon name="heart" size={12} />
            {currentTrack?.liked ? 'Нравится' : 'Лайк'}
          </UiButton>
          <UiButton
            size="xs"
            disabled={!currentTrack}
            onClick={() => currentTrack && onDislike(currentTrack)}
          >
            <ArgusIcon name="thumbs-down" size={12} />
            Не моё
          </UiButton>
          <UiButton
            size="xs"
            variant={isOffline ? 'accent' : 'default'}
            disabled={!currentTrack}
            onClick={() => currentTrack && onToggleSaveOffline(currentTrack)}
          >
            <ArgusIcon name={isOffline ? 'check' : 'download'} size={12} />
            {isOffline ? 'Сохранено' : 'Сохранить'}
          </UiButton>
          <UiButton size="xs" onClick={onRebuildWave}>
            <ArgusIcon name="sparkles" size={12} />
            Пересобрать волну
          </UiButton>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          {activeTab === 'my_tracks' && (
            <UiButton size="xs" onClick={onSeedAll}>
              <ArgusIcon name="arrow-up" size={12} />
              Раздавать все ({libraryCount})
            </UiButton>
          )}
          {activeTab === 'queue' && (
            <UiButton size="xs" onClick={onClearQueue}>
              <ArgusIcon name="trash" size={12} />
              Очистить очередь ({queueCount})
            </UiButton>
          )}
          <UiButton size="xs" variant={tvCast ? 'accent' : 'default'} onClick={onToggleTvCast}>
            <ArgusIcon name="tv" size={12} />
            {tvCast ? 'ТВ: Вкл' : 'На ТВ'}
          </UiButton>
          <UiButton
            size="xs"
            disabled={!currentTrack}
            onClick={() => {
              if (!currentTrack) return;
              const link = `magnet:?xt=urn:btih:${currentTrack.infohash}`;
              navigator.clipboard?.writeText(link).catch(() => undefined);
              onToast(`Ссылка на трек скопирована: ${currentTrack.title}`);
            }}
          >
            <ArgusIcon name="share" size={12} />
          </UiButton>
        </div>
      </div>

      {/* Inline sound popover */}
      {soundOpen && (
        <div
          className="vt-ctx-menu"
          style={{
            position: 'absolute',
            right: 12,
            top: 52,
            minWidth: 230,
            padding: 10,
            display: 'flex',
            flexDirection: 'column',
            gap: 6,
            zIndex: 40,
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.5, fontWeight: 600 }}>
            <span>Звук и таймер сна</span>
            <button type="button" className="btn-icon" style={{ width: 20, height: 20 }} onClick={() => setSoundOpen(false)}>
              <ArgusIcon name="x" size={12} />
            </button>
          </div>
          <button type="button" className="vt-ctx-item" onClick={onToggleReplayGain}>
            <ArgusIcon name={replayGain ? 'check-square' : 'square'} size={13} />
            <span>ReplayGain (нормализация)</span>
          </button>
          <button type="button" className="vt-ctx-item" onClick={onToggleCrossfade}>
            <ArgusIcon name={crossfade ? 'check-square' : 'square'} size={13} />
            <span>Crossfade (плавные переходы)</span>
          </button>
          <button type="button" className="vt-ctx-item" onClick={onCycleSleepTimer}>
            <ArgusIcon name="clock" size={13} />
            <span>Таймер сна: {sleepTimerMin > 0 ? `${sleepTimerMin} мин` : 'Выкл'}</span>
          </button>
        </div>
      )}
    </div>
  );
};

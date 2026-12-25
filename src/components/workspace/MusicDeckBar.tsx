import React, { useEffect, useRef, useState } from 'react';
import type { MediaRow, TabId } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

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
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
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
  const hasMenuAccent = shuffle || repeatMode !== 'off' || crossfade || sleepTimerMin > 0 || tvCast;

  return (
    <div
      style={{
        position: 'relative',
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '7px 12px',
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
        flexShrink: 0,
      }}
    >
      {/* Row 1: Artwork + Metadata | Transport | Volume | Actions + Player dropdown */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 9, minWidth: 190, flex: '1 1 220px' }}>
          <div
            style={{
              width: 40,
              height: 40,
              borderRadius: 6,
              flexShrink: 0,
              overflow: 'hidden',
              background: currentTrack
                ? `linear-gradient(145deg, rgba(${currentTrack.poster_tint}, 0.92), rgba(${currentTrack.poster_tint}, 0.32))`
                : 'var(--bg-elevated)',
              border: `1px solid ${isPlaying ? 'var(--accent)' : 'var(--border)'}`,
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
            <div style={{ fontWeight: 600, fontSize: 12.8, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {currentTrack ? currentTrack.title : 'Выберите трек или нажмите «Пересобрать»'}
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 10.8, color: 'var(--text-muted)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>
                {currentTrack ? `${currentTrack.artist || 'Неизвестный'}${currentTrack.album ? ` · ${currentTrack.album}` : ''}` : 'Аудиоплеер готов'}
              </span>
              {currentTrack?.format && <UiBadge tone={currentTrack.format.includes('FLAC') ? 'accent' : 'default'}>{currentTrack.format}</UiBadge>}
              {isPreview && <UiBadge tone="amber">30с превью</UiBadge>}
              <span style={{ fontSize: 10.2, fontWeight: 600, color: isResolving ? 'var(--amber)' : isPlaying ? 'var(--accent)' : 'var(--text-dim)' }}>
                {isResolving ? 'Загрузка…' : isPlaying ? 'Играет' : currentTrack ? 'Пауза' : ''}
              </span>
            </div>
          </div>
        </div>

        {/* Center transport */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
          <button type="button" className="btn-icon" onClick={onPrev} title="Предыдущий трек">
            <ArgusIcon name="skip-back" size={14} />
          </button>
          <button
            type="button"
            className="play-ring"
            style={{
              width: 34,
              height: 34,
              borderRadius: '50%',
              border: `1px solid ${isResolving ? 'var(--amber)' : 'var(--accent)'}`,
              background: isResolving
                ? 'rgba(245, 158, 11, 0.16)'
                : isPlaying
                  ? 'rgba(var(--accent-rgb), 0.22)'
                  : 'rgba(var(--accent-rgb), 0.12)',
              color: isResolving ? 'var(--amber)' : 'var(--accent)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              cursor: 'pointer',
            }}
            onClick={onTogglePlay}
            title={isResolving ? 'Подключение аудиопотока… (нажмите, чтобы отменить)' : isPlaying ? 'Пауза' : 'Воспроизвести'}
          >
            <ArgusIcon name={isResolving ? 'clock' : isPlaying ? 'pause' : 'play'} size={15} />
          </button>
          <button type="button" className="btn-icon" onClick={onStop} title="Остановить">
            <ArgusIcon name="square" size={11} />
          </button>
          <button type="button" className="btn-icon" onClick={onNext} title="Следующий трек">
            <ArgusIcon name="skip-forward" size={14} />
          </button>
        </div>

        {/* Volume */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 5,
            padding: '2px 7px',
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
            <ArgusIcon name={muted || volume <= 0.01 ? 'volume-x' : 'volume'} size={13} />
          </button>
          <input
            type="range"
            min={0}
            max={100}
            value={Math.round(effVol * 100)}
            onChange={(e) => onVolumeChange(Number(e.target.value) / 100)}
            style={{ width: 64, accentColor: 'var(--accent)', cursor: 'pointer' }}
            title="Громкость"
          />
          <span className="mono tnum" style={{ fontSize: 10.2, minWidth: 26, textAlign: 'right', color: 'var(--text-muted)' }}>
            {Math.round(effVol * 100)}%
          </span>
        </div>

        {/* Compact quick actions + Player dropdown */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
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
          <UiButton size="xs" disabled={waveBusy} onClick={onRebuildWave} title="Пересобрать волну">
            <ArgusIcon name="sparkles" size={12} />
            <span>{waveBusy ? 'Подбор…' : 'Волна'}</span>
          </UiButton>

          <div ref={menuRef} style={{ position: 'relative' }}>
            <button
              type="button"
              className={`argus-btn xs${menuOpen || hasMenuAccent ? ' accent' : ''}`}
              onClick={() => setMenuOpen((v) => !v)}
              title="Режимы плеера, звук, таймер сна, ТВ и действия"
            >
              <ArgusIcon name="sliders" size={12} />
              <span>Плеер</span>
              <ArgusIcon name="chevron-down" size={11} />
            </button>
            {menuOpen && (
              <div
                className="vt-ctx-menu"
                style={{
                  position: 'absolute',
                  right: 0,
                  top: 'calc(100% + 4px)',
                  minWidth: 232,
                  padding: 6,
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 2,
                  zIndex: 50,
                }}
              >
                <button type="button" className="vt-ctx-item" onClick={onToggleShuffle}>
                  <ArgusIcon name={shuffle ? 'check-square' : 'square'} size={13} />
                  <span>Перемешивать (Mix)</span>
                </button>
                <button type="button" className="vt-ctx-item" onClick={onCycleRepeat}>
                  <ArgusIcon name="refresh" size={13} />
                  <span>Повтор: {repeatMode === 'one' ? '1 трек' : repeatMode === 'queue' ? 'Очередь' : 'Выкл'}</span>
                </button>
                <div className="vt-ctx-sep" />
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
                  <span>Поделиться ссылкой / названием</span>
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

      {/* Row 2: Seek progress scrubber */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <span className="mono tnum" style={{ fontSize: 10.4, color: 'var(--text-muted)', minWidth: 34 }}>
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
          style={{ flex: 1, height: 10, display: 'flex', alignItems: 'center', cursor: 'pointer' }}
        >
          <div style={{ width: '100%', height: 4, borderRadius: 2, background: 'var(--bg-elevated)', position: 'relative', overflow: 'hidden' }}>
            <div style={{ width: `${pct}%`, height: '100%', borderRadius: 2, background: 'var(--accent)', transition: isPlaying ? 'width 0.25s linear' : 'none' }} />
          </div>
        </div>
        <span className="mono tnum" style={{ fontSize: 10.4, color: 'var(--text-muted)', minWidth: 34, textAlign: 'right' }}>
          {fmtSec(durationSec)}
        </span>
      </div>
    </div>
  );
};

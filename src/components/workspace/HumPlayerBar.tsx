import React, { useEffect, useRef, useState } from 'react';
import { formatHumTime, type HumPlayerController } from '../../hooks/useHumPlayer';
import type { HumTrack } from '../../types/hum';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import type { MusicPlayerPosition } from './MusicDeckBar';

interface HumPlayerBarProps {
  player: HumPlayerController;
  placement: MusicPlayerPosition;
  showLyrics: boolean;
  onChangePlacement: (pos: MusicPlayerPosition) => void;
  onToggleLyrics: () => void;
  onToggleLike: (track: HumTrack) => void;
  onSaveOffline: (track: HumTrack) => void;
}

export const HumPlayerBar: React.FC<HumPlayerBarProps> = ({
  player,
  placement,
  showLyrics,
  onChangePlacement,
  onToggleLyrics,
  onToggleLike,
  onSaveOffline,
}) => {
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement | null>(null);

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

  const cur = player.currentTrack;
  const maxDur = Math.max(1, player.durationSec);
  const pct = Math.max(0, Math.min(100, (player.progressSec / maxDur) * 100));
  const effVol = player.muted ? 0 : Math.max(0, Math.min(1, player.volume));
  const codecLbl = player.streamInfo?.mime_type
    ? player.streamInfo.mime_type.includes('webm') || player.streamInfo.mime_type.includes('opus')
      ? 'OPUS'
      : 'M4A'
    : '';
  const hasMenuAccent = player.sleepTimerMin > 0 || player.engineMode === 'mpv';

  return (
    <div className={`ax-wave-player ${placement === 'top' ? 'pos-top' : 'pos-bottom'}`}>
      {/* Zone 1: Cover glow + Title + Live mini-EQ */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 9, minWidth: 0 }}>
        <div
          style={{
            width: 38,
            height: 38,
            borderRadius: 7,
            flexShrink: 0,
            overflow: 'hidden',
            background: 'var(--bg-elevated)',
            border: `1px solid ${player.isPlaying ? 'rgba(34, 211, 238, 0.7)' : 'var(--border)'}`,
            boxShadow: player.isPlaying ? '0 0 12px rgba(34, 211, 238, 0.18)' : 'none',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: 'var(--accent)',
          }}
        >
          {cur?.cover_url ? (
            <img src={cur.cover_url} alt="" referrerPolicy="no-referrer" style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }} />
          ) : (
            <ArgusIcon name="radio" size={16} />
          )}
        </div>
        <div style={{ minWidth: 0, flex: 1 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, minWidth: 0 }}>
            <span style={{ fontSize: 12.2, fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {cur ? cur.title : 'Hum готов к запуску'}
            </span>
            {player.isPlaying && (
              <span className="ax-eq" aria-hidden="true">
                <span />
                <span />
                <span />
              </span>
            )}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 10.2, color: 'var(--text-muted)', whiteSpace: 'nowrap', overflow: 'hidden' }}>
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {cur
                ? player.loadingStream
                  ? 'Загрузка аудиопотока…'
                  : cur.artist
                : 'YouTube Music · LRCLIB · Бесконечное радио'}
            </span>
            {codecLbl && <UiBadge tone="accent">{codecLbl}{player.streamInfo?.bitrate ? ` ${player.streamInfo.bitrate}` : ''}</UiBadge>}
          </div>
        </div>
      </div>

      {/* Zone 2: Transport + Gradient Scrubber */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 0 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 5 }}>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 24, height: 24, color: player.shuffle ? 'var(--accent)' : undefined }}
            onClick={player.toggleShuffle}
            title="Перемешать"
          >
            <ArgusIcon name="shuffle" size={12} />
          </button>
          <button type="button" className="btn-icon" style={{ width: 25, height: 25 }} onClick={() => void player.prevTrack()} title="Предыдущий">
            <ArgusIcon name="skip-back" size={13} />
          </button>
          <button
            type="button"
            style={{
              width: 30,
              height: 30,
              borderRadius: '50%',
              border: `1px solid ${player.loadingStream ? 'var(--amber)' : 'rgba(34, 211, 238, 0.85)'}`,
              background: player.loadingStream
                ? 'rgba(245, 158, 11, 0.16)'
                : 'radial-gradient(circle at 30% 30%, rgba(34, 211, 238, 0.28), rgba(34, 211, 238, 0.08))',
              color: player.loadingStream ? 'var(--amber)' : 'var(--accent)',
              boxShadow: player.isPlaying ? '0 0 12px rgba(34, 211, 238, 0.22)' : 'none',
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              cursor: 'pointer',
            }}
            onClick={() => void player.togglePlay()}
            title={player.isPlaying ? 'Пауза' : 'Воспроизвести'}
          >
            <ArgusIcon name={player.loadingStream ? 'refresh' : player.isPlaying ? 'pause' : 'play'} size={13} />
          </button>
          <button type="button" className="btn-icon" style={{ width: 25, height: 25 }} onClick={() => void player.nextTrack()} title="Следующий">
            <ArgusIcon name="skip-forward" size={13} />
          </button>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 24, height: 24, color: player.repeatMode !== 'off' ? 'var(--accent)' : undefined }}
            onClick={player.cycleRepeat}
            title={`Повтор: ${player.repeatMode}`}
          >
            <ArgusIcon name="repeat" size={12} />
          </button>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-dim)', minWidth: 32, textAlign: 'right' }}>
            {formatHumTime(player.progressSec)}
          </span>
          <div
            role="slider"
            aria-valuenow={Math.round(pct)}
            aria-valuemin={0}
            aria-valuemax={100}
            onClick={(e) => {
              const rect = e.currentTarget.getBoundingClientRect();
              if (rect.width > 0 && player.durationSec > 0) {
                const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
                void player.seekTo(ratio * player.durationSec);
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
                }}
              >
                <span
                  style={{
                    position: 'absolute',
                    right: -4.5,
                    top: '50%',
                    transform: 'translateY(-50%)',
                    width: 9,
                    height: 9,
                    borderRadius: '50%',
                    background: 'var(--bg-elevated)',
                    border: '2px solid var(--accent)',
                    boxShadow: '0 0 6px rgba(34, 211, 238, 0.5)',
                  }}
                />
              </div>
            </div>
          </div>
          <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-dim)', minWidth: 32 }}>
            {formatHumTime(player.durationSec)}
          </span>
        </div>
      </div>

      {/* Zone 3: Volume pill + Radio + Like + Lyrics + More */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 4, justifyContent: 'flex-end', flexWrap: 'wrap' }}>
        <div
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 4,
            padding: '2px 6px',
            borderRadius: 99,
            background: 'var(--bg-input)',
            border: '1px solid var(--border-soft)',
          }}
        >
          <button type="button" className="btn-icon" style={{ width: 18, height: 18 }} onClick={player.toggleMute} title="Звук">
            <ArgusIcon name={player.muted || player.volume === 0 ? 'volume-x' : 'volume'} size={12} />
          </button>
          <input
            type="range"
            min={0}
            max={100}
            value={Math.round(effVol * 100)}
            onChange={(e) => player.setVolume(Number(e.target.value) / 100)}
            style={{ width: 52, accentColor: 'var(--accent)', height: 3, cursor: 'pointer' }}
            title="Громкость"
          />
          <span className="mono tnum" style={{ fontSize: 9.8, minWidth: 24, textAlign: 'right', color: 'var(--text-muted)' }}>
            {Math.round(effVol * 100)}%
          </span>
        </div>
        <button
          type="button"
          className={`argus-btn xs ${player.radioEnabled ? 'accent' : ''}`}
          onClick={player.toggleRadio}
          title="Автоподбор следующих треков (Hum Radio)"
        >
          <ArgusIcon name="radio" size={11} />
          <span>Радио</span>
        </button>
        {cur && (
          <button
            type="button"
            className={`btn-icon ${cur.liked ? 'rose' : ''}`}
            style={{ width: 24, height: 24 }}
            onClick={() => onToggleLike(cur)}
            title="Нравится"
          >
            <ArgusIcon name="heart" size={13} />
          </button>
        )}
        <button
          type="button"
          className={`argus-btn xs ${showLyrics ? 'accent' : ''}`}
          onClick={onToggleLyrics}
          title="Синхронизированный текст LRCLIB"
        >
          Текст
        </button>

        <div ref={menuRef} style={{ position: 'relative' }}>
          <button
            type="button"
            className={`argus-btn xs${menuOpen || hasMenuAccent ? ' accent' : ''}`}
            onClick={() => setMenuOpen((v) => !v)}
            title="Стоп, движок, ReplayGain, таймер сна, позиция плеера"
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
              <button
                type="button"
                className="vt-ctx-item"
                onClick={() => {
                  onChangePlacement(placement === 'bottom' ? 'top' : 'bottom');
                  setMenuOpen(false);
                }}
              >
                <ArgusIcon name="layout" size={13} />
                <span>Позиция: {placement === 'bottom' ? 'Снизу → вверх' : 'Сверху → вниз'}</span>
              </button>
              <div className="vt-ctx-sep" />
              <button type="button" className="vt-ctx-item" onClick={() => { void player.stop(); setMenuOpen(false); }}>
                <ArgusIcon name="square" size={12} />
                <span>Стоп</span>
              </button>
              <button
                type="button"
                className="vt-ctx-item"
                onClick={() => {
                  player.setEngineMode(player.engineMode === 'mpv' ? 'webaudio' : 'mpv');
                  setMenuOpen(false);
                }}
              >
                <ArgusIcon name="sliders" size={13} />
                <span>Движок: {player.engineMode === 'mpv' ? 'mpv.exe → WebAudio' : 'WebAudio → mpv.exe'}</span>
              </button>
              <button type="button" className="vt-ctx-item" onClick={player.toggleNormalize}>
                <ArgusIcon name={player.normalize ? 'check-square' : 'square'} size={13} />
                <span>ReplayGain (нормализация)</span>
              </button>
              <button type="button" className="vt-ctx-item" onClick={player.cycleSleepTimer}>
                <ArgusIcon name="clock" size={13} />
                <span>
                  Таймер сна: {player.sleepTimerMin > 0 ? formatHumTime(player.sleepRemainingSec) : 'Выкл'}
                </span>
              </button>
              {cur && (
                <>
                  <div className="vt-ctx-sep" />
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      onSaveOffline(cur);
                      setMenuOpen(false);
                    }}
                  >
                    <ArgusIcon name="download" size={13} />
                    <span>Сохранить трек офлайн</span>
                  </button>
                </>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

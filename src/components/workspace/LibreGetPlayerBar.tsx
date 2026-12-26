import React, { useEffect, useRef, useState } from 'react';
import { formatLibreGetTime, type LibreGetAudioController, type LibreGetQueueItem } from '../../hooks/useLibreGetAudioPlayer';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import type { MusicPlayerPosition } from './MusicDeckBar';

interface LibreGetPlayerBarProps {
  player: LibreGetAudioController;
  placement: MusicPlayerPosition;
  queueOpen: boolean;
  onChangePlacement: (pos: MusicPlayerPosition) => void;
  onOpenQueue: () => void;
  onDownloadItem: (item: LibreGetQueueItem) => void;
  onCastItem: (item: LibreGetQueueItem) => void;
  onOpenInMpv: (item: LibreGetQueueItem) => void;
  onCopyUrl: (url: string) => void;
}

export const LibreGetPlayerBar: React.FC<LibreGetPlayerBarProps> = ({
  player,
  placement,
  queueOpen,
  onChangePlacement,
  onOpenQueue,
  onDownloadItem,
  onCastItem,
  onOpenInMpv,
  onCopyUrl,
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
  const srcShort = cur?.provider === 'SoundCloud' ? 'SC' : cur?.provider === 'YouTube' ? 'YT' : cur?.provider || 'LG';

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
          {cur?.thumb_url ? (
            <img
              src={cur.thumb_url}
              alt=""
              referrerPolicy="no-referrer"
              style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
            />
          ) : (
            <ArgusIcon name="music" size={16} />
          )}
        </div>
        <div style={{ minWidth: 0, flex: 1 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, minWidth: 0 }}>
            <span style={{ fontSize: 12.2, fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {cur ? cur.title : 'LibreGet готов к воспроизведению'}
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
                ? player.isResolving
                  ? 'Извлечение аудиопотока…'
                  : cur.subtitle || cur.provider || 'LibreGet'
                : 'Выберите трек из поиска или подборки'}
            </span>
            {cur && (
              <UiBadge tone="accent">
                {srcShort}
                {player.queue.length > 0 ? ` · ${player.currentIndex + 1}/${player.queue.length}` : ''}
              </UiBadge>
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
            style={{ width: 24, height: 24, color: player.shuffle ? 'var(--accent)' : undefined }}
            onClick={player.toggleShuffle}
            title="Перемешать очередь"
          >
            <ArgusIcon name="shuffle" size={12} />
          </button>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 25, height: 25 }}
            onClick={() => void player.prevTrack()}
            disabled={!player.queue.length}
            title="Предыдущий трек"
          >
            <ArgusIcon name="skip-back" size={13} />
          </button>
          <button
            type="button"
            style={{
              width: 30,
              height: 30,
              borderRadius: '50%',
              border: `1px solid ${player.isResolving ? 'var(--amber)' : 'rgba(34, 211, 238, 0.85)'}`,
              background: player.isResolving
                ? 'rgba(245, 158, 11, 0.16)'
                : 'radial-gradient(circle at 30% 30%, rgba(34, 211, 238, 0.28), rgba(34, 211, 238, 0.08))',
              color: player.isResolving ? 'var(--amber)' : 'var(--accent)',
              boxShadow: player.isPlaying ? '0 0 12px rgba(34, 211, 238, 0.22)' : 'none',
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              cursor: 'pointer',
            }}
            onClick={() => void player.togglePlay()}
            disabled={!cur && !player.queue.length}
            title={player.isPlaying ? 'Пауза' : 'Воспроизвести'}
          >
            <ArgusIcon name={player.isResolving ? 'refresh' : player.isPlaying ? 'pause' : 'play'} size={13} />
          </button>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 25, height: 25 }}
            onClick={() => void player.nextTrack()}
            disabled={!player.queue.length}
            title="Следующий трек"
          >
            <ArgusIcon name="skip-forward" size={13} />
          </button>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 24, height: 24, color: player.repeatMode !== 'off' ? 'var(--accent)' : undefined }}
            onClick={player.cycleRepeat}
            title={`Повтор: ${player.repeatMode === 'one' ? 'Один трек' : player.repeatMode === 'queue' ? 'Очередь' : 'Выкл'}`}
          >
            <ArgusIcon name="repeat" size={12} />
          </button>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-dim)', minWidth: 32, textAlign: 'right' }}>
            {formatLibreGetTime(player.progressSec)}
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
                player.seekTo(ratio * player.durationSec);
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
            {formatLibreGetTime(player.durationSec)}
          </span>
        </div>
      </div>

      {/* Zone 3: Volume pill + Queue + Download + TV + More */}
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
          className={`argus-btn xs ${queueOpen ? 'accent' : ''}`}
          onClick={onOpenQueue}
          title="Открыть живую очередь справа"
        >
          <ArgusIcon name="list-music" size={11} />
          <span className="tnum">{player.queue.length}</span>
        </button>

        {cur && (
          <>
            <button
              type="button"
              className="btn-icon"
              style={{ width: 24, height: 24 }}
              onClick={() => onDownloadItem(cur)}
              title="Скачать текущий трек"
            >
              <ArgusIcon name="download" size={13} />
            </button>
            <button
              type="button"
              className="btn-icon"
              style={{ width: 24, height: 24 }}
              onClick={() => onCastItem(cur)}
              title="Транслировать на Smart TV (DLNA)"
            >
              <ArgusIcon name="tv" size={13} />
            </button>
          </>
        )}

        <div ref={menuRef} style={{ position: 'relative' }}>
          <button
            type="button"
            className={`argus-btn xs${menuOpen ? ' accent' : ''}`}
            onClick={() => setMenuOpen((v) => !v)}
            title="Позиция плеера, стоп, очистка очереди, mpv"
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
                minWidth: 224,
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
              <button
                type="button"
                className="vt-ctx-item"
                onClick={() => {
                  player.stop();
                  setMenuOpen(false);
                }}
              >
                <ArgusIcon name="square" size={12} />
                <span>Стоп</span>
              </button>
              <button
                type="button"
                className="vt-ctx-item"
                disabled={!player.queue.length}
                onClick={() => {
                  player.clearQueue();
                  setMenuOpen(false);
                }}
              >
                <ArgusIcon name="trash" size={13} />
                <span>Очистить очередь</span>
              </button>
              {cur && (
                <>
                  <div className="vt-ctx-sep" />
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      onOpenInMpv(cur);
                      setMenuOpen(false);
                    }}
                  >
                    <ArgusIcon name="play" size={13} />
                    <span>Открыть в mpv</span>
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      onCopyUrl(cur.url);
                      setMenuOpen(false);
                    }}
                  >
                    <ArgusIcon name="copy" size={13} />
                    <span>Копировать URL</span>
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

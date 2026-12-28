import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { formatHumTime } from '../../hooks/useHumPlayer';
import { humBridge } from '../../api/humBridge';
import type { HumLyricsPayload, HumStreamResult, HumTrack } from '../../types/hum';
import { ArgusIcon } from '../ArgusIcon';

interface HumLyricsPanelProps {
  track: HumTrack | null;
  progressSec: number;
  lyrics?: HumLyricsPayload | null;
  lyricsLoading?: boolean;
  streamInfo?: HumStreamResult | null;
  prefetchedVideoId?: string | null;
  nextVideoId?: string | null;
  isActivePlayingTrack?: boolean;
  variant?: 'default' | 'lite' | 'embedded';
  onSeekTo: (sec: number) => void;
  onRefreshLyrics?: () => void;
  onClose?: () => void;
}

export const HumLyricsPanel: React.FC<HumLyricsPanelProps> = ({
  track,
  progressSec,
  lyrics: controlledLyrics,
  lyricsLoading: controlledLoading,
  streamInfo = null,
  prefetchedVideoId = null,
  nextVideoId,
  isActivePlayingTrack = true,
  variant = 'default',
  onSeekTo,
  onRefreshLyrics,
  onClose,
}) => {
  const activeLineRef = useRef<HTMLButtonElement | null>(null);
  const progressMs = Math.max(0, Math.round(progressSec * 1000));
  const useSelfLoad = controlledLyrics === undefined;
  const [selfLyrics, setSelfLyrics] = useState<HumLyricsPayload | null>(null);
  const [selfLoading, setSelfLoading] = useState(false);

  const loadSelf = useCallback(async (force = false) => {
    if (!track || !useSelfLoad) return;
    setSelfLoading(true);
    try {
      const res = await humBridge.getLyrics(track, force);
      setSelfLyrics(res);
    } catch {
      setSelfLyrics(null);
    } finally {
      setSelfLoading(false);
    }
  }, [track, useSelfLoad]);

  useEffect(() => {
    if (!useSelfLoad || !track) return;
    void loadSelf(false);
  }, [useSelfLoad, track?.video_id, loadSelf]);

  const lyrics = useSelfLoad ? selfLyrics : controlledLyrics;
  const lyricsLoading = useSelfLoad ? selfLoading : Boolean(controlledLoading);
  const handleRefresh = onRefreshLyrics ?? (() => void loadSelf(true));

  const activeLineIdx = useMemo(() => {
    if (!isActivePlayingTrack || !lyrics?.synced || !lyrics.lines.length) return -1;
    let best = -1;
    for (let i = 0; i < lyrics.lines.length; i += 1) {
      if (lyrics.lines[i].time_ms <= progressMs + 180) {
        best = i;
      } else {
        break;
      }
    }
    return best;
  }, [isActivePlayingTrack, lyrics, progressMs]);

  useEffect(() => {
    if (activeLineRef.current) {
      activeLineRef.current.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }
  }, [activeLineIdx]);

  return (
    <aside
      className={variant === 'lite' ? 'lite-lyrics-panel' : undefined}
      aria-label="Текст песни"
      style={
        variant === 'lite'
          ? undefined
          : variant === 'embedded'
            ? {
                width: '100%',
                flex: 1,
                minWidth: 0,
                display: 'flex',
                flexDirection: 'column',
                background: 'var(--bg-chrome)',
                minHeight: 0,
                overflow: 'hidden',
              }
            : {
                width: 310,
                minWidth: 260,
                flexShrink: 0,
                display: 'flex',
                flexDirection: 'column',
                borderLeft: '1px solid var(--border)',
                background: 'var(--bg-chrome)',
                minHeight: 0,
                overflow: 'hidden',
              }
      }
    >
      <div
        style={{
          height: 36,
          padding: '0 10px',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          borderBottom: '1px solid var(--border-soft)',
          flexShrink: 0,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 12, fontWeight: 600 }}>
          <ArgusIcon name="file-text" size={14} />
          <span>Сейчас и текст</span>
          {lyrics?.synced && (
            <span
              className="tnum"
              style={{
                fontSize: 10,
                padding: '1px 5px',
                borderRadius: 4,
                background: 'rgba(var(--accent-rgb), 0.14)',
                color: 'var(--accent)',
              }}
            >
              SYNC
            </span>
          )}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            type="button"
            className="btn-icon"
            title="Обновить текст LRCLIB"
            onClick={handleRefresh}
            disabled={!track || lyricsLoading}
          >
            <ArgusIcon name="refresh" size={13} />
          </button>
          {onClose && (
            <button type="button" className="btn-icon" title="Скрыть панель текста" onClick={onClose}>
              <ArgusIcon name="x" size={13} />
            </button>
          )}
        </div>
      </div>

      {!track ? (
        <div
          style={{
            flex: 1,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 20,
            textAlign: 'center',
            color: 'var(--text-dim)',
            gap: 8,
            fontSize: 12,
          }}
        >
          <ArgusIcon name="radio" size={24} />
          <div>Выберите трек в Hum, чтобы увидеть обложку, параметры потока и синхронизированный текст LRCLIB.</div>
        </div>
      ) : (
        <>
          {/* Ambient track card */}
          <div
            style={{
              padding: 12,
              borderBottom: '1px solid var(--border-soft)',
              background:
                'radial-gradient(90% 80% at 20% 0%, rgba(var(--accent-rgb), 0.14), transparent 70%)',
              display: 'flex',
              gap: 10,
              alignItems: 'center',
              flexShrink: 0,
            }}
          >
            {track.cover_url ? (
              <img
                src={track.cover_url}
                alt={track.title}
                style={{
                  width: 56,
                  height: 56,
                  borderRadius: 'var(--radius)',
                  objectFit: 'cover',
                  border: '1px solid var(--border)',
                  flexShrink: 0,
                }}
              />
            ) : (
              <div
                style={{
                  width: 56,
                  height: 56,
                  borderRadius: 'var(--radius)',
                  background: 'var(--bg-elevated)',
                  border: '1px solid var(--border)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: 'var(--accent)',
                  flexShrink: 0,
                }}
              >
                <ArgusIcon name="disc" size={22} />
              </div>
            )}
            <div style={{ minWidth: 0, flex: 1 }}>
              <div
                style={{
                  fontSize: 13,
                  fontWeight: 600,
                  color: 'var(--text)',
                  whiteSpace: 'nowrap',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                }}
                title={track.title}
              >
                {track.title}
              </div>
              <div
                style={{
                  fontSize: 11.5,
                  color: 'var(--text-muted)',
                  whiteSpace: 'nowrap',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  marginTop: 2,
                }}
              >
                {track.artist}
              </div>
              <div
                className="tnum"
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  flexWrap: 'wrap',
                  gap: 6,
                  marginTop: 5,
                  fontSize: 10.5,
                  color: 'var(--text-dim)',
                }}
              >
                {streamInfo && (
                  <span>
                    {streamInfo.bitrate} kbps · {streamInfo.client_used === 'ANDROID_VR' ? 'YT VR' : streamInfo.client_used === 'TVHTML5_SIMPLY_EMBEDDED_PLAYER' ? 'YT TV' : streamInfo.client_used} ({streamInfo.proxy_used})
                  </span>
                )}
                {nextVideoId && prefetchedVideoId === nextVideoId && (
                  <span style={{ color: 'var(--emerald)' }}>· Предзагружен</span>
                )}
              </div>
            </div>
          </div>

          {/* Lyrics stream */}
          <div style={{ flex: 1, overflowY: 'auto', padding: '10px 12px' }}>
            {lyricsLoading ? (
              <div style={{ color: 'var(--text-muted)', fontSize: 12, padding: '12px 0' }}>
                Поиск текста в LRCLIB…
              </div>
            ) : lyrics?.synced && lyrics.lines.length > 0 ? (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                {lyrics.lines.map((line, i) => {
                  const isActive = i === activeLineIdx;
                  return (
                    <button
                      key={`${line.time_ms}-${i}`}
                      ref={isActive ? activeLineRef : null}
                      type="button"
                      onClick={() => isActivePlayingTrack && onSeekTo(line.time_ms / 1000)}
                      style={{
                        textAlign: 'left',
                        background: isActive ? 'rgba(var(--accent-rgb), 0.12)' : 'transparent',
                        border: 'none',
                        borderLeft: isActive ? '2px solid var(--accent)' : '2px solid transparent',
                        borderRadius: '0 var(--radius-sm) var(--radius-sm) 0',
                        padding: '5px 8px',
                        cursor: 'pointer',
                        display: 'flex',
                        alignItems: 'baseline',
                        gap: 8,
                        color: isActive ? 'var(--text)' : 'var(--text-muted)',
                        fontWeight: isActive ? 600 : 400,
                        fontSize: isActive ? 13 : 12,
                        fontFamily: 'inherit',
                        transition: 'background var(--trans), color var(--trans)',
                      }}
                    >
                      <span
                        className="tnum"
                        style={{ fontSize: 10, color: isActive ? 'var(--accent)' : 'var(--text-dim)', flexShrink: 0 }}
                      >
                        {formatHumTime(line.time_ms / 1000)}
                      </span>
                      <span style={{ lineHeight: 1.4 }}>{line.text || '♪'}</span>
                    </button>
                  );
                })}
                <div style={{ marginTop: 10, fontSize: 10.5, color: 'var(--text-dim)' }}>
                  Источник: {lyrics.source} · Клик по строке перематывает трек
                </div>
              </div>
            ) : lyrics?.plain_lyrics ? (
              <div
                style={{
                  whiteSpace: 'pre-wrap',
                  fontSize: 12.2,
                  lineHeight: 1.55,
                  color: 'var(--text-muted)',
                }}
              >
                {lyrics.plain_lyrics}
                <div style={{ marginTop: 12, fontSize: 10.5, color: 'var(--text-dim)' }}>
                  Источник: {lyrics.source} (без таймкодов)
                </div>
              </div>
            ) : (
              <div style={{ color: 'var(--text-dim)', fontSize: 12, padding: '14px 0' }}>
                Текст для «{track.title}» в LRCLIB не найден.
              </div>
            )}
          </div>
        </>
      )}
    </aside>
  );
};

import React, { useEffect, useRef, useState } from 'react';
import Hls from 'hls.js';
import { parityBridge } from '../../api/parityBridge';
import type { BuiltinPlayerEngine } from '../../types/modules234';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export interface BuiltinHlsPlayerRequest {
  mediaUrl: string;
  title: string;
  infohash?: string;
  episodeIdx?: number;
  episodeLabel?: string;
  isMovie?: boolean;
  fileName?: string;
  totalEpisodes?: number;
  startSecs?: number;
  rememberPosition?: boolean;
  engine?: BuiltinPlayerEngine;
  audioMode?: 'auto' | 'ac3' | 'aac' | 'copy';
  directPlay?: boolean;
  canonicalKey?: string;
}

interface BuiltinHlsPlayerModalProps {
  request: BuiltinHlsPlayerRequest;
  onClose: () => void;
  onToast?: (msg: string) => void;
}

function fmtTime(secs: number): string {
  if (!Number.isFinite(secs) || secs < 0) return '0:00';
  const s = Math.floor(secs);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, '0')}:${String(rem).padStart(2, '0')}`
    : `${m}:${String(rem).padStart(2, '0')}`;
}

export const BuiltinHlsPlayerModal: React.FC<BuiltinHlsPlayerModalProps> = ({
  request,
  onClose,
  onToast,
}) => {
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const hlsRef = useRef<Hls | null>(null);
  const sessionIdRef = useRef<string>('');
  const lastSavedRef = useRef<number>(-1);

  const [status, setStatus] = useState<'loading' | 'playing' | 'paused' | 'error'>('loading');
  const [statusText, setStatusText] = useState('Подготовка потока…');
  const [errorMsg, setErrorMsg] = useState('');
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [muted, setMuted] = useState(false);
  const [volume, setVolume] = useState(1);

  const flushPosition = (force = false, explicitPos?: number) => {
    if (!request.rememberPosition || !request.infohash) return;
    const el = videoRef.current;
    if (!el) return;
    const base = request.directPlay ? 0 : request.startSecs || 0;
    const rawPos = explicitPos !== undefined ? explicitPos : el.currentTime || 0;
    const pos = Math.floor(rawPos + base);
    const dur = Math.floor(el.duration || 0);
    if (pos < 5) return;
    if (!force && lastSavedRef.current >= 0 && Math.abs(pos - lastSavedRef.current) < 5) return;
    lastSavedRef.current = pos;
    void parityBridge
      .saveMediaPosition({
        infohash: request.infohash.toLowerCase(),
        title: request.title,
        position_secs: pos,
        duration_secs: Number.isFinite(dur) ? dur : 0,
        episode_idx: request.episodeIdx ?? 0,
        episode_label: request.episodeLabel ?? '',
        is_movie: Boolean(request.isMovie),
        file_name: request.fileName ?? '',
        total_episodes: request.totalEpisodes ?? 0,
        pos_updated_at: Date.now(),
        is_exact: true,
        canonical_key: request.canonicalKey || '',
        source: 'builtin_hls',
      })
      .catch(() => undefined);
  };

  useEffect(() => {
    let cancelled = false;
    const stopSession = () => {
      if (hlsRef.current) {
        try {
          hlsRef.current.destroy();
        } catch {
          // ignore destroy errors
        }
        hlsRef.current = null;
      }
      const sid = sessionIdRef.current;
      sessionIdRef.current = '';
      if (sid) {
        void parityBridge.hlsStopRemux(sid).catch(() => undefined);
      }
    };

    const onBeforeUnload = () => {
      flushPosition(true);
      stopSession();
    };
    const onPageHide = () => {
      flushPosition(true);
    };
    const onVisibilityChange = () => {
      if (document.visibilityState === 'hidden') flushPosition(true);
    };
    window.addEventListener('beforeunload', onBeforeUnload);
    window.addEventListener('pagehide', onPageHide);
    document.addEventListener('visibilitychange', onVisibilityChange);

    const start = async () => {
      setStatus('loading');
      setErrorMsg('');
      const lowUrl = request.mediaUrl.toLowerCase();
      const isDirectPlayable =
        Boolean(request.directPlay) ||
        lowUrl.includes('.m3u8') ||
        /\.(mp4|webm|m4v|mp3|aac|ogg|wav)(\?|$)/i.test(lowUrl);

      let playUrl = request.mediaUrl;
      let isHls = lowUrl.includes('.m3u8');

      if (!isDirectPlayable) {
        setStatusText('Готовлю поток (HLS)…');
        const info = await parityBridge.hlsStartRemux({
          media_url: request.mediaUrl,
          seek_secs: request.startSecs && request.startSecs >= 5 ? Math.floor(request.startSecs) : 0,
          audio_mode: request.audioMode ?? 'aac',
          encoder_mode: 'auto',
          owner_key: `builtin-${Date.now()}`,
        });
        if (cancelled) {
          void parityBridge.hlsStopRemux(info.session_id).catch(() => undefined);
          return;
        }
        sessionIdRef.current = info.session_id;
        playUrl = info.playlist_url;
        isHls = true;
        logUiAction(
          'Плеер',
          'ok',
          'Встроенный HLS-плеер запущен',
          `${request.title} · sid=${info.session_id} · video=${info.encoder} · audio=${info.audio_plan}`
        );
      } else {
        logUiAction('Плеер', 'ok', 'Встроенный плеер (прямой поток)', `${request.title} · hls=${isHls}`);
      }

      const el = videoRef.current;
      if (!el || cancelled) return;

      const engine = request.engine ?? 'auto';
      const canNativeHls = Boolean(el.canPlayType('application/vnd.apple.mpegurl'));
      const useHlsJs =
        isHls &&
        Hls.isSupported() &&
        (engine === 'hlsjs' || (engine === 'auto' && !canNativeHls));

      if (useHlsJs) {
        setStatusText('Буферизация (hls.js)…');
        const hls = new Hls({
          lowLatencyMode: false,
          backBufferLength: 60,
          maxBufferLength: 30,
        });
        hlsRef.current = hls;
        hls.loadSource(playUrl);
        hls.attachMedia(el);
        hls.on(Hls.Events.MANIFEST_PARSED, () => {
          if (cancelled) return;
          void el.play().catch(() => {
            setStatus('paused');
            setStatusText('Нажмите Play для старта');
          });
        });
        hls.on(Hls.Events.ERROR, (_evt, data) => {
          if (!data.fatal || cancelled) return;
          logUiAction('Плеер', 'error', 'Ошибка встроенного HLS (hls.js)', `${data.type}: ${data.details}`);
          setStatus('error');
          setErrorMsg(`Ошибка потока: ${data.details || data.type}`);
        });
      } else {
        setStatusText(isHls ? 'Буферизация (нативный HLS)…' : 'Загрузка видео…');
        el.src = playUrl;
        if (request.directPlay && request.startSecs && request.startSecs >= 5) {
          el.onloadedmetadata = () => {
            try {
              el.currentTime = Math.floor(request.startSecs || 0);
            } catch {
              // ignore seek error on live streams
            }
          };
        }
        void el.play().catch(() => {
          setStatus('paused');
          setStatusText('Нажмите Play для старта');
        });
      }
    };

    void start().catch((err) => {
      if (cancelled) return;
      const msg = err instanceof Error ? err.message : String(err);
      setStatus('error');
      setErrorMsg(msg);
      logUiAction('Плеер', 'error', 'Ошибка запуска встроенного плеера', msg);
      onToast?.(`Встроенный плеер: ${msg}`);
    });

    return () => {
      cancelled = true;
      window.removeEventListener('beforeunload', onBeforeUnload);
      window.removeEventListener('pagehide', onPageHide);
      document.removeEventListener('visibilitychange', onVisibilityChange);
      flushPosition(true);
      stopSession();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [request.mediaUrl, request.startSecs, request.engine, request.directPlay]);

  const togglePlay = () => {
    const el = videoRef.current;
    if (!el) return;
    if (el.paused) {
      void el.play().catch(() => undefined);
    } else {
      el.pause();
      flushPosition(true);
    }
  };

  const seekBy = (delta: number) => {
    const el = videoRef.current;
    if (!el) return;
    el.currentTime = Math.max(0, (el.currentTime || 0) + delta);
  };

  const toggleFullscreen = () => {
    const node = containerRef.current;
    if (!node) return;
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => undefined);
    } else {
      void node.requestFullscreen?.().catch(() => undefined);
    }
  };

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 1200,
        background: 'rgba(6, 8, 12, 0.84)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        padding: 12,
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={containerRef}
        style={{
          width: 'min(960px, 100%)',
          maxHeight: 'calc(100vh - 24px)',
          background: 'var(--bg-surface, #151820)',
          border: '1px solid var(--border, #2a2f38)',
          borderRadius: 10,
          overflow: 'hidden',
          display: 'flex',
          flexDirection: 'column',
          boxShadow: '0 24px 64px rgba(0,0,0,0.65)',
        }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            padding: '8px 12px',
            borderBottom: '1px solid var(--border-soft, rgba(255,255,255,0.08))',
            flexWrap: 'wrap',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0, flex: 1 }}>
            <ArgusIcon name="play" size={14} />
            <span
              style={{
                fontSize: 12.5,
                fontWeight: 600,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
              title={request.title}
            >
              {request.title}
            </span>
            <UiBadge tone="accent">HLS</UiBadge>
          </div>
          <UiButton size="xs" onClick={onClose}>
            Закрыть
          </UiButton>
        </div>

        <div
          style={{
            position: 'relative',
            width: '100%',
            aspectRatio: '16 / 9',
            background: '#000',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}
        >
          <video
            ref={videoRef}
            playsInline
            onClick={togglePlay}
            onPlaying={() => {
              setStatus('playing');
              setStatusText('Воспроизведение');
            }}
            onPause={() => {
              setStatus('paused');
              flushPosition(true);
            }}
            onSeeked={() => flushPosition(true)}
            onEnded={(e) => {
              setStatus('paused');
              const el = e.currentTarget;
              const endPos = Number.isFinite(el.duration) && el.duration > 0 ? el.duration : el.currentTime;
              flushPosition(true, endPos);
            }}
            onWaiting={() => setStatusText('Буферизация…')}
            onTimeUpdate={(e) => {
              const el = e.currentTarget;
              setCurrentTime(el.currentTime || 0);
              if (Number.isFinite(el.duration) && el.duration > 0) setDuration(el.duration);
              flushPosition(false);
            }}
            onError={() => {
              setStatus('error');
              setErrorMsg('Браузер не смог декодировать поток');
            }}
            style={{ width: '100%', height: '100%', objectFit: 'contain', cursor: 'pointer' }}
          />
          {status === 'loading' && (
            <div
              style={{
                position: 'absolute',
                inset: 0,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                background: 'rgba(0,0,0,0.45)',
                color: '#fff',
                fontSize: 13,
                pointerEvents: 'none',
              }}
            >
              {statusText}
            </div>
          )}
          {status === 'error' && (
            <div
              style={{
                position: 'absolute',
                inset: 0,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 8,
                background: 'rgba(0,0,0,0.72)',
                color: '#fff',
                padding: 16,
                textAlign: 'center',
                fontSize: 12.5,
              }}
            >
              <div>{errorMsg || 'Ошибка воспроизведения'}</div>
              <UiButton size="xs" onClick={onClose}>
                Закрыть
              </UiButton>
            </div>
          )}
        </div>

        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            padding: '8px 12px',
            borderTop: '1px solid var(--border-soft, rgba(255,255,255,0.08))',
            flexWrap: 'wrap',
          }}
        >
          <UiButton size="xs" variant="primary" onClick={togglePlay}>
            <ArgusIcon name={status === 'playing' ? 'pause' : 'play'} size={12} />
            <span>{status === 'playing' ? 'Пауза' : 'Play'}</span>
          </UiButton>
          <UiButton size="xs" onClick={() => seekBy(-10)}>−10с</UiButton>
          <UiButton size="xs" onClick={() => seekBy(10)}>+10с</UiButton>
          <input
            type="range"
            min={0}
            max={Math.max(1, Math.floor(duration || currentTime + 120))}
            value={Math.floor(currentTime)}
            onChange={(e) => {
              const el = videoRef.current;
              if (el) el.currentTime = Number(e.target.value) || 0;
            }}
            style={{ flex: '1 1 120px', accentColor: 'var(--accent, #22d3ee)' }}
          />
          <span className="mono tnum" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
            {fmtTime(currentTime)} / {duration > 0 ? fmtTime(duration) : 'live'}
          </span>
          <UiButton
            size="xs"
            onClick={() => {
              const el = videoRef.current;
              const next = !muted;
              setMuted(next);
              if (el) el.muted = next;
            }}
          >
            <ArgusIcon name="volume" size={12} />
          </UiButton>
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={muted ? 0 : volume}
            onChange={(e) => {
              const v = Number(e.target.value);
              setVolume(v);
              setMuted(v === 0);
              const el = videoRef.current;
              if (el) {
                el.volume = v;
                el.muted = v === 0;
              }
            }}
            style={{ width: 64, accentColor: 'var(--accent, #22d3ee)' }}
          />
          <UiButton size="xs" onClick={toggleFullscreen} title="Полный экран">
            ⛶
          </UiButton>
        </div>
      </div>
    </div>
  );
};

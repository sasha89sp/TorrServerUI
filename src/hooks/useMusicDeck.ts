import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { modulesExtBridge } from '../api/modulesExtBridge';
import { tauriBridge } from '../api/tauriBridge';
import { logUiAction } from '../utils/activityLogger';
import {
  loadAudioSession,
  readLastAudioOwner,
  saveAudioSession,
} from '../utils/audioSessionStore';
import type { MediaRow } from '../types/argus';
import type { WaveFilterState } from '../components/workspace/MusicWaveFilterBar';

export function parseDurationToSec(dur?: string): number {
  if (!dur) return 240;
  const parts = dur.split(':').map(Number);
  if (parts.some((n) => !Number.isFinite(n))) return 240;
  if (parts.length === 2) return Math.max(10, parts[0] * 60 + parts[1]);
  if (parts.length === 3) return Math.max(10, parts[0] * 3600 + parts[1] * 60 + parts[2]);
  return 240;
}

function parseReplayGainFactor(rgain?: string, enabled = true): number {
  if (!enabled) return 1.0;
  if (!rgain || rgain === '—') return 0.94;
  const m = rgain.match(/([+-]?\d+(?:[.,]\d+)?)/);
  if (!m) return 0.94;
  const db = Number(m[1].replace(',', '.'));
  if (!Number.isFinite(db)) return 0.94;
  const clampedDb = Math.max(-18, Math.min(6, db));
  return Math.max(0.1, Math.min(1.5, Math.pow(10, clampedDb / 20)));
}

const DEFAULT_WAVE_FILTERS: WaveFilterState = { genre: 'Все', subgenre: 'Любой', language: 'Любой', vibe: 'Любое', familiarity: 'Баланс' };

export interface MusicDeckCallbacks {
  onFeedback?: (track: MediaRow, action: 'play' | 'complete' | 'skip') => void;
  onQueueLow?: (remaining: number, current: MediaRow) => void;
}

export function useMusicDeck(
  musicRows: MediaRow[],
  onToast: (msg: string) => void,
  onEmptyQueue?: () => void,
  callbacks?: MusicDeckCallbacks
) {
  const callbacksRef = useRef<MusicDeckCallbacks | undefined>(callbacks);
  callbacksRef.current = callbacks;
  const playFeedbackKeyRef = useRef<string>('');
  const initSession = useMemo(() => loadAudioSession<MediaRow>('music'), []);
  const initTrack = initSession?.queue[initSession.currentIndex] ?? null;
  const resumeSeekRef = useRef<number | null>(initSession && initSession.progressSec > 1 ? initSession.progressSec : null);
  const autoResumedRef = useRef(false);
  const [currentTrackId, setCurrentTrackId] = useState<string | null>(initTrack?.id ?? null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [isResolving, setIsResolving] = useState(false);
  const [progressSec, setProgressSec] = useState(initSession?.progressSec ?? 0);
  const [realDurSec, setRealDurSec] = useState<number | null>(initSession?.durationSec ?? null);
  const [resolvedUrl, setResolvedUrl] = useState<string>('');
  const [volume, setVolume] = useState(0.85);
  const [muted, setMuted] = useState(false);
  const [shuffle, setShuffle] = useState(false);
  const [repeatMode, setRepeatMode] = useState<'off' | 'queue' | 'one'>('off');
  const [sleepTimerMin, setSleepTimerMin] = useState(0);
  const [replayGain, setReplayGain] = useState(true);
  const [crossfade, setCrossfade] = useState(false);
  const [pauseOnUnplug, setPauseOnUnplug] = useState(true);
  const [tvCast, setTvCast] = useState(false);
  const [waveFilters, setWaveFilters] = useState<WaveFilterState>(DEFAULT_WAVE_FILTERS);
  const prevAudioOutCountRef = useRef<number | null>(null);

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const currentAudioSrcRef = useRef<string>('');
  const fadeTimerRef = useRef<number | null>(null);
  const sleepTimeoutRef = useRef<number | null>(null);
  const cfgLoadedRef = useRef(false);
  const saveTimerRef = useRef<number | null>(null);
  const lastResolvedRawRef = useRef<string>('');
  const fadeOutTriggeredRef = useRef<boolean>(false);

  useEffect(() => {
    let active = true;
    void modulesExtBridge.loadMusicConfig().then((cfg) => {
      if (!active || !cfg) return;
      if (typeof cfg.volume === 'number' && cfg.volume >= 0 && cfg.volume <= 1) setVolume(cfg.volume);
      if (cfg.repeat_mode === 'off' || cfg.repeat_mode === 'queue' || cfg.repeat_mode === 'one') setRepeatMode(cfg.repeat_mode);
      if (typeof cfg.replay_gain_enabled === 'boolean') setReplayGain(cfg.replay_gain_enabled);
      if (typeof cfg.crossfade_enabled === 'boolean') setCrossfade(cfg.crossfade_enabled);
      if (typeof cfg.pause_on_headphone_unplug === 'boolean') setPauseOnUnplug(cfg.pause_on_headphone_unplug);
      cfgLoadedRef.current = true;
    }).catch(() => {
      cfgLoadedRef.current = true;
    });
    const onMusicCfgChanged = (ev: Event) => {
      const detail = (ev as CustomEvent<{ pause_on_headphone_unplug?: boolean; replay_gain_enabled?: boolean; crossfade_enabled?: boolean }>).detail;
      if (!detail) return;
      if (typeof detail.pause_on_headphone_unplug === 'boolean') setPauseOnUnplug(detail.pause_on_headphone_unplug);
      if (typeof detail.replay_gain_enabled === 'boolean') setReplayGain(detail.replay_gain_enabled);
      if (typeof detail.crossfade_enabled === 'boolean') setCrossfade(detail.crossfade_enabled);
    };
    const onExclusive = (ev: Event) => {
      const owner = (ev as CustomEvent<{ owner?: string }>).detail?.owner;
      if (owner && owner !== 'music') {
        setIsPlaying(false);
        audioRef.current?.pause();
      }
    };
    window.addEventListener('asrx:music-settings-changed', onMusicCfgChanged);
    window.addEventListener('asrx:audio-exclusive', onExclusive);
    return () => {
      active = false;
      window.removeEventListener('asrx:music-settings-changed', onMusicCfgChanged);
      window.removeEventListener('asrx:audio-exclusive', onExclusive);
    };
  }, []);

  // Real pause on headphone / Bluetooth audio output disconnect.
  useEffect(() => {
    const md = navigator.mediaDevices;
    if (!md?.enumerateDevices || !md?.addEventListener) return;
    let alive = true;
    const countOutputs = async () => {
      try {
        const list = await md.enumerateDevices();
        return list.filter((d) => d.kind === 'audiooutput').length;
      } catch {
        return null;
      }
    };
    void countOutputs().then((n) => {
      if (alive && n !== null) prevAudioOutCountRef.current = n;
    });
    const onDeviceChange = () => {
      void countOutputs().then((n) => {
        if (!alive || n === null) return;
        const prev = prevAudioOutCountRef.current;
        prevAudioOutCountRef.current = n;
        if (prev !== null && n < prev && pauseOnUnplug && isPlaying) {
          audioRef.current?.pause();
          setIsPlaying(false);
          onToast('Пауза: отключены наушники / аудиовыход');
        }
      });
    };
    md.addEventListener('devicechange', onDeviceChange);
    return () => {
      alive = false;
      md.removeEventListener('devicechange', onDeviceChange);
    };
  }, [pauseOnUnplug, isPlaying, onToast]);

  // Persist deck settings back to music_settings.json (debounced).
  useEffect(() => {
    if (!cfgLoadedRef.current) return;
    if (saveTimerRef.current !== null) window.clearTimeout(saveTimerRef.current);
    saveTimerRef.current = window.setTimeout(() => {
      void modulesExtBridge
        .loadMusicConfig()
        .then((cur) =>
          modulesExtBridge.saveMusicConfig({
            ...cur,
            volume,
            repeat_mode: repeatMode,
            replay_gain_enabled: replayGain,
            crossfade_enabled: crossfade,
          })
        )
        .catch(() => undefined);
    }, 450);
    return () => {
      if (saveTimerRef.current !== null) window.clearTimeout(saveTimerRef.current);
    };
  }, [volume, repeatMode, replayGain, crossfade]);

  // Real sleep timer timeout.
  useEffect(() => {
    if (sleepTimeoutRef.current !== null) {
      window.clearTimeout(sleepTimeoutRef.current);
      sleepTimeoutRef.current = null;
    }
    if (sleepTimerMin > 0) {
      sleepTimeoutRef.current = window.setTimeout(() => {
        setIsPlaying(false);
        setSleepTimerMin(0);
        onToast('Таймер сна: воспроизведение остановлено');
      }, sleepTimerMin * 60_000);
    }
    return () => {
      if (sleepTimeoutRef.current !== null) {
        window.clearTimeout(sleepTimeoutRef.current);
        sleepTimeoutRef.current = null;
      }
    };
  }, [sleepTimerMin, onToast]);

  useEffect(() => {
    return () => {
      if (fadeTimerRef.current !== null) {
        window.clearInterval(fadeTimerRef.current);
        fadeTimerRef.current = null;
      }
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.removeAttribute('src');
        audioRef.current.load();
      }
    };
  }, []);

  const [activeTrack, setActiveTrack] = useState<MediaRow | null>(null);

  useEffect(() => {
    if (!currentTrackId && musicRows.length > 0) {
      setCurrentTrackId(musicRows[0].id);
    }
  }, [currentTrackId, musicRows]);

  const currentTrack = useMemo(() => {
    if (activeTrack && activeTrack.id === currentTrackId) {
      return activeTrack;
    }
    return musicRows.find((r) => r.id === currentTrackId) || activeTrack || musicRows[0] || null;
  }, [activeTrack, currentTrackId, musicRows]);

  const durationSec = useMemo(
    () => (realDurSec && Number.isFinite(realDurSec) && realDurSec > 0 ? Math.round(realDurSec) : parseDurationToSec(currentTrack?.duration)),
    [realDurSec, currentTrack?.duration]
  );

  // Resolve and verify all non-loopback Music URLs via Rust proxy (with fallback search by artist/title).
  useEffect(() => {
    const raw = currentTrack?.stream_url?.trim() || '';
    const trackKey = `${currentTrack?.id || ''}|${raw}`;
    if (raw.startsWith('http://127.0.0.1:') || raw.startsWith('http://localhost:')) {
      lastResolvedRawRef.current = trackKey;
      setResolvedUrl(raw);
      return;
    }
    if (lastResolvedRawRef.current !== trackKey) {
      setResolvedUrl('');
    }
    if (!isPlaying) {
      return;
    }
    if (!tauriBridge.isTauri()) {
      if (raw.startsWith('http://') || raw.startsWith('https://')) {
        lastResolvedRawRef.current = trackKey;
        setResolvedUrl(raw);
      }
      return;
    }
    if (lastResolvedRawRef.current === trackKey) {
      return;
    }
    let alive = true;
    setIsResolving(true);
    const trackLabel = `${currentTrack?.artist || ''} — ${currentTrack?.title || 'трек'}`.trim();
    logUiAction('Музыка', 'running', 'Резолв аудиопотока', `Запрос URL для «${trackLabel}»`, { source: 'MusicDeck' });
    void modulesExtBridge
      .resolveMusicStreamUrl(raw, currentTrack?.artist, currentTrack?.title)
      .then((direct) => {
        if (!alive) return;
        lastResolvedRawRef.current = trackKey;
        setResolvedUrl(direct);
        setIsResolving(false);
      })
      .catch((err) => {
        if (!alive) return;
        lastResolvedRawRef.current = '';
        setResolvedUrl('');
        setIsResolving(false);
        setIsPlaying(false);
        const msg = err instanceof Error ? err.message : String(err);
        logUiAction('Музыка', 'error', 'Ошибка резолва трека', `${trackLabel}: ${msg}`, { source: 'MusicDeck' });
        onToast(`Поток недоступен: ${msg}`);
      });
    return () => {
      alive = false;
      setIsResolving(false);
    };
  }, [currentTrack?.id, currentTrack?.stream_url, currentTrack?.artist, currentTrack?.title, isPlaying, onToast]);

  const ensureAudioUnlocked = () => {
    // Touch/prime the HTMLAudioElement synchronously inside the user gesture so WebView2/WKWebView/Android autoplay policies allow subsequent async src playback.
    if (!audioRef.current) {
      const el = new Audio();
      el.preload = 'auto';
      audioRef.current = el;
    }
    const audio = audioRef.current;
    if (!currentAudioSrcRef.current && audio.paused) {
      const silentWav = 'data:audio/wav;base64,UklGRigAAABXQVZFZm10IBIAAAABAAEARKwAAIhYAQACABAAAABkYXRhAgAAAAEA';
      audio.src = silentWav;
      void audio.play().catch(() => undefined);
    }
  };

  const stopAndClearAudio = useCallback(() => {
    currentAudioSrcRef.current = '';
    lastResolvedRawRef.current = '';
    setResolvedUrl('');
    setRealDurSec(null);
    setProgressSec(0);
    if (audioRef.current) {
      audioRef.current.pause();
      audioRef.current.removeAttribute('src');
      audioRef.current.load();
    }
  }, []);

  const playTrack = (row: MediaRow) => {
    window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'music' } }));
    ensureAudioUnlocked();
    setActiveTrack(row);
    if (currentTrackId === row.id) {
      setIsPlaying((v) => {
        const next = !v;
        logUiAction('Музыка', 'ok', next ? 'Возобновление трека' : 'Пауза трека', `${row.artist || ''} — ${row.title}`, { source: 'MusicDeck' });
        return next;
      });
      return;
    }
    stopAndClearAudio();
    logUiAction('Музыка', 'running', 'Нажата кнопка Play (Музыка)', `${row.artist || ''} — ${row.title} (${row.tracker || row.studio || 'источник'})`, { source: 'MusicDeck' });
    fadeOutTriggeredRef.current = false;
    setCurrentTrackId(row.id);
    setIsPlaying(true);
  };

  const nextTrack = useCallback((isAutoOrEvent?: boolean | unknown) => {
    if (musicRows.length === 0) return;
    const isAuto = isAutoOrEvent === true;
    if (!isAuto && currentTrack && progressRef.current >= 1 && progressRef.current < 20) {
      callbacksRef.current?.onFeedback?.(currentTrack, 'skip');
    }
    window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'music' } }));
    fadeOutTriggeredRef.current = false;
    stopAndClearAudio();
    const idx = musicRows.findIndex((r) => r.id === currentTrack?.id);
    const nextIdx = shuffle
      ? Math.floor(Math.random() * musicRows.length)
      : idx === -1
        ? 0
        : (idx + 1) % musicRows.length;
    const nextRow = musicRows[nextIdx];
    setActiveTrack(nextRow);
    setCurrentTrackId(nextRow.id);
    setIsPlaying(true);
    const remaining = musicRows.length - 1 - nextIdx;
    if (!shuffle && remaining <= 5) {
      callbacksRef.current?.onQueueLow?.(remaining, nextRow);
    }
  }, [currentTrack, musicRows, shuffle, stopAndClearAudio]);

  const prevTrack = useCallback(() => {
    if (musicRows.length === 0) return;
    window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'music' } }));
    fadeOutTriggeredRef.current = false;
    stopAndClearAudio();
    const idx = musicRows.findIndex((r) => r.id === currentTrack?.id);
    const prevIdx = idx <= 0 ? musicRows.length - 1 : idx - 1;
    const prevRow = musicRows[prevIdx];
    setActiveTrack(prevRow);
    setCurrentTrackId(prevRow.id);
    setIsPlaying(true);
  }, [currentTrack?.id, musicRows, stopAndClearAudio]);

  // Apply ReplayGain + volume directly on HTML5 Audio (no CORS taint) with optional JS fade ramps.
  const applyGain = useCallback(
    (targetBaseVol: number, fadeIn = false) => {
      const audio = audioRef.current;
      if (!audio) return;
      if (fadeTimerRef.current !== null) {
        window.clearInterval(fadeTimerRef.current);
        fadeTimerRef.current = null;
      }
      const rg = parseReplayGainFactor(currentTrack?.rgain, replayGain);
      const effective = muted ? 0 : Math.max(0, Math.min(1, targetBaseVol * rg));
      if (fadeIn && crossfade && effective > 0.02) {
        const steps = 14;
        let i = 0;
        audio.volume = 0.02;
        fadeTimerRef.current = window.setInterval(() => {
          i += 1;
          const next = 0.02 + ((effective - 0.02) * i) / steps;
          if (audioRef.current) {
            audioRef.current.volume = Math.max(0, Math.min(1, next));
          }
          if (i >= steps && fadeTimerRef.current !== null) {
            window.clearInterval(fadeTimerRef.current);
            fadeTimerRef.current = null;
          }
        }, 90);
      } else {
        audio.volume = effective;
      }
    },
    [crossfade, currentTrack?.rgain, muted, replayGain]
  );

  // Direct HTML5 Audio playback avoids Web Audio CORS silence on Hitmotop/Sefon/Deezer/iTunes/YouTube CDN.
  useEffect(() => {
    const url = resolvedUrl.trim();
    if (!url) {
      setRealDurSec(null);
      currentAudioSrcRef.current = '';
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.removeAttribute('src');
        audioRef.current.load();
      }
      return;
    }
    if (!audioRef.current) {
      audioRef.current = new Audio();
      audioRef.current.preload = 'auto';
    }
    const audio = audioRef.current;
    const isNewSrc = currentAudioSrcRef.current !== url;
    if (isNewSrc) {
      fadeOutTriggeredRef.current = false;
      currentAudioSrcRef.current = url;
      audio.src = url;
      audio.load();
      audio.currentTime = 0;
      setRealDurSec(null);
    }
    applyGain(volume, isNewSrc && isPlaying);

    if (isPlaying) {
      void audio.play().catch((err) => {
        if (err instanceof DOMException && err.name === 'AbortError') return;
        setIsPlaying(false);
        const msg = err instanceof Error ? err.message : String(err);
        logUiAction('Музыка', 'error', 'Ошибка audio.play()', `${currentTrack?.title || 'трек'}: ${msg}`, { source: 'HTML5 Audio' });
        onToast(`Не удалось воспроизвести: ${msg}`);
      });
    } else {
      audio.pause();
    }

    let loggedPlayRef = false;
    const onMeta = () => {
      if (Number.isFinite(audio.duration) && audio.duration > 0) {
        setRealDurSec(audio.duration);
        if (resumeSeekRef.current !== null) {
          const target = Math.min(resumeSeekRef.current, Math.max(0, audio.duration - 1));
          resumeSeekRef.current = null;
          try {
            audio.currentTime = target;
            setProgressSec(target);
          } catch {
            // ignore
          }
        }
      }
    };
    const onPlaying = () => {
      if (!loggedPlayRef) {
        loggedPlayRef = true;
        if (currentTrack && playFeedbackKeyRef.current !== currentTrack.id) {
          playFeedbackKeyRef.current = currentTrack.id;
          callbacksRef.current?.onFeedback?.(currentTrack, 'play');
        }
        logUiAction(
          'Музыка',
          'ok',
          'Воспроизведение пошло (HTML5 Audio)',
          `${currentTrack?.artist || ''} — ${currentTrack?.title || 'трек'} (dur=${Number.isFinite(audio.duration) ? Math.round(audio.duration) : '?'}s, rs=${audio.readyState})`,
          { source: 'HTML5 Audio' }
        );
      }
    };
    const onStalled = () => {
      if (!isPlaying) return;
      logUiAction(
        'Музыка',
        'warn',
        'Буферизация / задержка аудиопотока',
        `${currentTrack?.title || 'трек'} (rs=${audio.readyState}, ns=${audio.networkState})`,
        { source: 'HTML5 Audio' }
      );
    };
    const onTime = () => {
      const cur = audio.currentTime || 0;
      setProgressSec(Math.floor(cur));
      // Smooth JS Crossfade fade-out in the last 2.2s before track end.
      if (
        crossfade &&
        !fadeOutTriggeredRef.current &&
        Number.isFinite(audio.duration) &&
        audio.duration > 6 &&
        audio.duration - cur <= 2.2
      ) {
        fadeOutTriggeredRef.current = true;
        if (fadeTimerRef.current !== null) window.clearInterval(fadeTimerRef.current);
        const startVol = audio.volume;
        const steps = 12;
        let i = 0;
        fadeTimerRef.current = window.setInterval(() => {
          i += 1;
          if (audioRef.current) {
            audioRef.current.volume = Math.max(0.02, startVol * (1 - i / steps));
          }
          if (i >= steps && fadeTimerRef.current !== null) {
            window.clearInterval(fadeTimerRef.current);
            fadeTimerRef.current = null;
          }
        }, Math.max(60, Math.round(((audio.duration - cur) * 1000) / steps)));
      }
    };
    const onError = () => {
      if (!isPlaying) return;
      const errCode = audio.error?.code;
      const errMsg = audio.error?.message?.trim() || '';
      if (errCode === 1) return;
      let pathOnly = currentAudioSrcRef.current;
      try {
        pathOnly = new URL(currentAudioSrcRef.current).pathname;
      } catch {
        // keep raw
      }
      setIsPlaying(false);
      logUiAction(
        'Музыка',
        'error',
        'Ошибка загрузки аудиопотока',
        `${currentTrack?.title || 'трек'} (code=${errCode ?? '?'}${errMsg ? `, ${errMsg}` : ''}, rs=${audio.readyState}, ns=${audio.networkState}, path=${pathOnly})`,
        { source: 'HTML5 Audio' }
      );
      onToast(`Ошибка загрузки аудиопотока: ${currentTrack?.title || 'трек'}`);
    };
    const onEnded = () => {
      if (currentTrack) {
        callbacksRef.current?.onFeedback?.(currentTrack, 'complete');
      }
      if (repeatMode === 'one') {
        fadeOutTriggeredRef.current = false;
        audio.currentTime = 0;
        applyGain(volume, true);
        void audio.play().catch(() => undefined);
      } else if (repeatMode === 'queue' || shuffle) {
        nextTrack(true);
      } else {
        setIsPlaying(false);
      }
    };
    audio.addEventListener('loadedmetadata', onMeta);
    audio.addEventListener('durationchange', onMeta);
    audio.addEventListener('playing', onPlaying);
    audio.addEventListener('stalled', onStalled);
    audio.addEventListener('timeupdate', onTime);
    audio.addEventListener('error', onError);
    audio.addEventListener('ended', onEnded);
    return () => {
      audio.removeEventListener('loadedmetadata', onMeta);
      audio.removeEventListener('durationchange', onMeta);
      audio.removeEventListener('playing', onPlaying);
      audio.removeEventListener('stalled', onStalled);
      audio.removeEventListener('timeupdate', onTime);
      audio.removeEventListener('error', onError);
      audio.removeEventListener('ended', onEnded);
    };
  }, [resolvedUrl, isPlaying, muted, volume, repeatMode, shuffle, crossfade, replayGain, currentTrack, applyGain, nextTrack, onToast]);

  // Preview-only fallback ticker (disabled inside Tauri when stream_url is missing).
  useEffect(() => {
    if (tauriBridge.isTauri() || !isPlaying || !currentTrack || currentTrack.stream_url) return;
    const timer = window.setInterval(() => {
      setProgressSec((prev) => {
        if (prev + 1 >= durationSec) {
          if (repeatMode === 'one') return 0;
          if (repeatMode === 'queue' || shuffle) {
            window.setTimeout(() => nextTrack(true), 0);
            return 0;
          }
          setIsPlaying(false);
          return durationSec;
        }
        return prev + 1;
      });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [isPlaying, currentTrack, durationSec, repeatMode, shuffle, nextTrack]);

  const seek = (sec: number) => {
    setProgressSec(sec);
    if (audioRef.current && resolvedUrl) {
      audioRef.current.currentTime = Math.max(0, Math.min(durationSec, sec));
    }
  };

  const currentTrackRef = useRef<MediaRow | null>(null);
  const progressRef = useRef(progressSec);
  const realDurRef = useRef(realDurSec);
  const isPlayingRef = useRef(isPlaying);
  currentTrackRef.current = currentTrack;
  progressRef.current = progressSec;
  realDurRef.current = realDurSec;
  isPlayingRef.current = isPlaying;

  useEffect(() => {
    const flush = () => {
      const tr = currentTrackRef.current;
      saveAudioSession('music', {
        queue: tr ? [tr] : [],
        currentIndex: tr ? 0 : -1,
        progressSec: progressRef.current,
        durationSec: realDurRef.current ?? undefined,
        wasPlaying: isPlayingRef.current,
        savedAt: Date.now(),
      });
    };
    flush();
    window.addEventListener('beforeunload', flush);
    window.addEventListener('pagehide', flush);
    const tick = isPlaying ? window.setInterval(flush, 3000) : null;
    return () => {
      window.removeEventListener('beforeunload', flush);
      window.removeEventListener('pagehide', flush);
      if (tick !== null) window.clearInterval(tick);
    };
  }, [currentTrack, isPlaying]);

  useEffect(() => {
    if (autoResumedRef.current || !initTrack || !initSession?.wasPlaying) return;
    if (readLastAudioOwner() !== 'music') {
      autoResumedRef.current = true;
      return;
    }
    if (musicRows.some((r) => r.id === initTrack.id)) {
      autoResumedRef.current = true;
      setCurrentTrackId(initTrack.id);
      setIsPlaying(true);
    }
  }, [initSession, initTrack, musicRows]);

  return {
    currentTrack,
    resolvedUrl,
    isPlaying,
    isResolving,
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
    waveFilters,
    setVolume,
    setProgressSec: seek,
    setWaveFilters,
    resetWaveFilters: () => {
      setWaveFilters(DEFAULT_WAVE_FILTERS);
      onToast('Фильтры «Моей волны» сброшены');
    },
    playTrack,
    pause: () => {
      setIsPlaying(false);
      audioRef.current?.pause();
    },
    togglePlay: () => {
      if (!currentTrack) {
        logUiAction('Музыка', 'warn', 'Нажата кнопка Play при пустом списке', 'Запуск подбора «Моей волны»', { source: 'MusicDeck' });
        onToast('Список треков пуст — загружаю «Мою волну»…');
        onEmptyQueue?.();
        return;
      }
      ensureAudioUnlocked();
      setIsPlaying((v) => {
        const next = !v;
        if (next) {
          window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'music' } }));
        }
        logUiAction(
          'Музыка',
          next ? 'running' : 'ok',
          next ? 'Нажата кнопка Play (дека)' : 'Нажата кнопка Пауза (дека)',
          `${currentTrack.artist || ''} — ${currentTrack.title}`,
          { source: 'MusicDeck' }
        );
        return next;
      });
    },
    stop: () => {
      logUiAction('Музыка', 'ok', 'Остановка воспроизведения (дека)', currentTrack ? `${currentTrack.artist || ''} — ${currentTrack.title}` : '—', { source: 'MusicDeck' });
      setIsPlaying(false);
      setIsResolving(false);
      setProgressSec(0);
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.currentTime = 0;
      }
    },
    prevTrack,
    nextTrack,
    toggleMute: () => setMuted((v) => !v),
    toggleShuffle: () => {
      setShuffle((v) => {
        onToast(!v ? 'Перемешивание включено' : 'Перемешивание выключено');
        return !v;
      });
    },
    cycleRepeat: () => {
      setRepeatMode((prev) => {
        const next = prev === 'off' ? 'queue' : prev === 'queue' ? 'one' : 'off';
        onToast(next === 'one' ? 'Повтор: один трек' : next === 'queue' ? 'Повтор: вся очередь' : 'Повтор выключен');
        return next;
      });
    },
    cycleSleepTimer: () => {
      setSleepTimerMin((prev) => {
        const next = prev === 0 ? 15 : prev === 15 ? 30 : prev === 30 ? 60 : 0;
        onToast(next > 0 ? `Таймер сна: ${next} мин` : 'Таймер сна выключен');
        return next;
      });
    },
    toggleReplayGain: () => setReplayGain((v) => !v),
    toggleCrossfade: () => setCrossfade((v) => !v),
    toggleTvCast: () => setTvCast((v) => !v),
  };
}

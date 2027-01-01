import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { humBridge } from '../api/humBridge';
import { isTauriRuntime } from '../api/tauriBridge';
import { logUiAction } from '../utils/activityLogger';
import {
  loadAudioSession,
  readLastAudioOwner,
  saveAudioSession,
} from '../utils/audioSessionStore';
import type {
  HumEngineMode,
  HumLyricsPayload,
  HumRepeatMode,
  HumStreamResult,
  HumTrack,
} from '../types/hum';

const PREFS_KEY = 'asrx.hum_player_prefs.v1';

interface HumPrefs {
  volume: number;
  engineMode: HumEngineMode;
  normalize: boolean;
  radioEnabled: boolean;
  repeatMode: HumRepeatMode;
}

function loadPrefs(): HumPrefs {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (raw) {
      const p = JSON.parse(raw) as Partial<HumPrefs>;
      return {
        volume: typeof p.volume === 'number' ? Math.max(0, Math.min(1, p.volume)) : 0.85,
        engineMode: p.engineMode === 'mpv' && isTauriRuntime() ? 'mpv' : 'webaudio',
        normalize: p.normalize !== false,
        radioEnabled: p.radioEnabled !== false,
        repeatMode: p.repeatMode === 'queue' || p.repeatMode === 'one' ? p.repeatMode : 'off',
      };
    }
  } catch {
    // ignore
  }
  return {
    volume: 0.85,
    engineMode: 'webaudio',
    normalize: true,
    radioEnabled: true,
    repeatMode: 'off',
  };
}

export function formatHumTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec || 0));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${rem < 10 ? '0' : ''}${rem}`;
}

export interface HumPlayerController {
  queue: HumTrack[];
  currentIndex: number;
  currentTrack: HumTrack | null;
  isPlaying: boolean;
  loadingStream: boolean;
  progressSec: number;
  durationSec: number;
  volume: number;
  muted: boolean;
  shuffle: boolean;
  repeatMode: HumRepeatMode;
  normalize: boolean;
  sleepTimerMin: number;
  sleepRemainingSec: number;
  radioEnabled: boolean;
  engineMode: HumEngineMode;
  streamInfo: HumStreamResult | null;
  prefetchedVideoId: string | null;
  lyrics: HumLyricsPayload | null;
  lyricsLoading: boolean;
  playTrack: (track: HumTrack, nextQueue?: HumTrack[]) => Promise<void>;
  startRadioFromTrack: (track: HumTrack) => Promise<void>;
  togglePlay: () => Promise<void>;
  stop: () => Promise<void>;
  prevTrack: () => Promise<void>;
  nextTrack: () => Promise<void>;
  seekTo: (sec: number) => Promise<void>;
  setVolume: (v: number) => void;
  toggleMute: () => void;
  toggleShuffle: () => void;
  cycleRepeat: () => void;
  toggleNormalize: () => void;
  cycleSleepTimer: () => void;
  toggleRadio: () => void;
  setEngineMode: (mode: HumEngineMode) => void;
  addToQueue: (track: HumTrack) => void;
  playNext: (track: HumTrack) => void;
  removeFromQueue: (idx: number) => void;
  clearQueue: () => void;
  syncTrackLikedFlag: (videoId: string, liked: boolean) => void;
  refreshLyrics: () => void;
}

export function useHumPlayer(
  onToast: (msg: string) => void,
  onLibraryChanged?: () => void,
  externalAudioActive = false
): HumPlayerController {
  const init = useMemo(loadPrefs, []);
  const initSession = useMemo(() => loadAudioSession<HumTrack>('hum'), []);
  const resumeSeekRef = useRef<number | null>(initSession && initSession.progressSec > 1 ? initSession.progressSec : null);
  const autoResumedRef = useRef(false);
  const [queue, setQueue] = useState<HumTrack[]>(initSession?.queue ?? []);
  const [currentIndex, setCurrentIndex] = useState<number>(initSession?.currentIndex ?? -1);
  const [isPlaying, setIsPlaying] = useState(false);
  const [loadingStream, setLoadingStream] = useState(false);
  const [isBuffering, setIsBuffering] = useState(false);
  const [progressSec, setProgressSec] = useState(initSession?.progressSec ?? 0);
  const [realDurSec, setRealDurSec] = useState<number>(initSession?.durationSec ?? 0);
  const [volume, setVolumeState] = useState<number>(init.volume);
  const [muted, setMuted] = useState(false);
  const [shuffle, setShuffle] = useState(false);
  const [repeatMode, setRepeatMode] = useState<HumRepeatMode>(init.repeatMode);
  const [normalize, setNormalize] = useState<boolean>(init.normalize);
  const [sleepTimerMin, setSleepTimerMin] = useState(0);
  const [sleepRemainingSec, setSleepRemainingSec] = useState(0);
  const [radioEnabled, setRadioEnabled] = useState<boolean>(init.radioEnabled);
  const [engineMode, setEngineModeState] = useState<HumEngineMode>(init.engineMode);
  const [streamInfo, setStreamInfo] = useState<HumStreamResult | null>(null);
  const [prefetchedVideoId, setPrefetchedVideoId] = useState<string | null>(null);
  const [lyrics, setLyrics] = useState<HumLyricsPayload | null>(null);
  const [lyricsLoading, setLyricsLoading] = useState(false);

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const prefetchRef = useRef<Map<string, HumStreamResult>>(new Map());
  const prefetchBusyRef = useRef<Set<string>>(new Set());
  const radioBusyRef = useRef(false);
  const playReqSeqRef = useRef(0);
  const eofHandledRef = useRef(false);
  const activeUrlRef = useRef('');
  const activeTrackIdRef = useRef('');
  const resolvingTrackIdRef = useRef('');
  const activeStreamMetaRef = useRef<HumStreamResult | null>(null);
  const activeTrackTitleRef = useRef('');
  const webAutoMpvFallbackRef = useRef(false);
  const effectiveVolumeRef = useRef(0.85);
  const normalizeRef = useRef(true);
  const engineModeRef = useRef<HumEngineMode>(init.engineMode);
  const mpvLoadAtRef = useRef(0);
  const mpvFallbackDoneRef = useRef(false);
  const nextTrackRef = useRef<() => Promise<void>>(async () => undefined);
  const prevTrackRef = useRef<() => Promise<void>>(async () => undefined);
  const togglePlayRef = useRef<() => Promise<void>>(async () => undefined);
  const seekToRef = useRef<(sec: number) => Promise<void>>(async () => undefined);

  const currentTrack = useMemo(
    () => (currentIndex >= 0 && currentIndex < queue.length ? queue[currentIndex] : null),
    [queue, currentIndex]
  );

  const durationSec = useMemo(() => {
    if (realDurSec > 1) return realDurSec;
    if (currentTrack?.duration_sec && currentTrack.duration_sec > 0) return currentTrack.duration_sec;
    return 180;
  }, [realDurSec, currentTrack]);

  // Persist Hum playback preferences
  useEffect(() => {
    try {
      const data: HumPrefs = { volume, engineMode, normalize, radioEnabled, repeatMode };
      localStorage.setItem(PREFS_KEY, JSON.stringify(data));
    } catch {
      // ignore
    }
  }, [volume, engineMode, normalize, radioEnabled, repeatMode]);

  // Sync HTML5 audio volume with normalization factor
  const effectiveVolume = useCallback(
    (fadeMul = 1.0) => {
      if (muted) return 0;
      const normFactor = normalize ? 0.92 : 1.0;
      return Math.max(0, Math.min(1, volume * normFactor * fadeMul));
    },
    [muted, normalize, volume]
  );

  useEffect(() => {
    const vol = effectiveVolume(1.0);
    effectiveVolumeRef.current = vol;
    normalizeRef.current = normalize;
    engineModeRef.current = engineMode;
    const a = audioRef.current;
    if (a) a.volume = vol;
    if (engineMode === 'mpv' && isTauriRuntime()) {
      void humBridge
        .mpvCommand(['set_property', 'volume', Math.round(vol * 100)])
        .catch(() => undefined);
    }
  }, [effectiveVolume, engineMode, normalize]);

  // Create and manage HTML5 Audio element
  useEffect(() => {
    const audio = new Audio();
    audio.preload = 'auto';
    audioRef.current = audio;

    const onMeta = () => {
      if (Number.isFinite(audio.duration) && audio.duration > 1) {
        setRealDurSec(Math.round(audio.duration));
        if (resumeSeekRef.current !== null) {
          const target = Math.min(resumeSeekRef.current, audio.duration - 1);
          resumeSeekRef.current = null;
          try {
            audio.currentTime = Math.max(0, target);
            setProgressSec(Math.max(0, target));
          } catch {
            // ignore
          }
        }
      }
    };
    const onTime = () => {
      if (Number.isFinite(audio.currentTime)) {
        setProgressSec(audio.currentTime);
      }
    };
    const onEnded = () => {
      void nextTrackRef.current();
    };
    const onError = () => {
      const currentSrc = audio.getAttribute('src') || '';
      const errCode = audio.error?.code;
      const errMsg = audio.error?.message?.trim() || '';
      if (!currentSrc || errCode === 1) return;
      if (activeUrlRef.current && currentSrc !== activeUrlRef.current) return;
      const vid = activeTrackIdRef.current || 'track';
      const meta = activeStreamMetaRef.current;
      let pathOnly = currentSrc;
      try {
        pathOnly = new URL(currentSrc).pathname;
      } catch {
        // keep raw
      }
      const diag = `${vid} (code=${errCode ?? '?'}${errMsg ? `, ${errMsg}` : ''}, rs=${audio.readyState}, ns=${audio.networkState}, mime=${meta?.mime_type ?? '?'}, src=${meta?.client_used ?? '?'}, proxy=${meta?.proxy_used ?? '?'}, path=${pathOnly})`;
      if (activeTrackIdRef.current) {
        prefetchRef.current.delete(activeTrackIdRef.current);
      }
      logUiAction('Hum', 'error', 'Ошибка аудиопотока Hum', diag, { source: 'WebAudio' });
      if (
        errCode === 4 &&
        isTauriRuntime() &&
        engineModeRef.current === 'webaudio' &&
        !webAutoMpvFallbackRef.current &&
        activeUrlRef.current
      ) {
        webAutoMpvFallbackRef.current = true;
        const fallbackUrl = activeUrlRef.current;
        const trackTitle = activeTrackTitleRef.current || vid;
        logUiAction('Hum', 'retry', 'Автооткат WebAudio → mpv', diag, { source: 'WebAudio' });
        void humBridge
          .mpvPlay(fallbackUrl, trackTitle, effectiveVolumeRef.current * 100, normalizeRef.current)
          .then(
            () => {
              onToast('WebAudio не декодировал формат — поток передан в mpv.exe');
            },
            (mpvErr) => {
              logUiAction(
                'Hum',
                'error',
                'Автооткат mpv не удался',
                mpvErr instanceof Error ? mpvErr.message : String(mpvErr),
                { source: 'mpv' }
              );
              onToast('Hum: поток не поддерживается WebAudio (переключите движок на mpv или проверьте AWG/Tor)');
              setIsPlaying(false);
            }
          );
        return;
      }
      onToast('Hum: не удалось воспроизвести поток (проверьте AWG/Tor или переключите движок)');
      setIsPlaying(false);
    };

    const onWaiting = () => {
      setIsBuffering(true);
      logUiAction(
        'Hum',
        'warn',
        'Буферизация аудио Hum',
        `${activeTrackIdRef.current || 'track'} (rs=${audio.readyState}, ns=${audio.networkState}, t=${Math.round(audio.currentTime)}s)`,
        { source: 'WebAudio' }
      );
    };
    const onPlaying = () => {
      setIsBuffering(false);
      logUiAction(
        'Hum',
        'ok',
        'Звук пошёл (Hum WebAudio)',
        `${activeTrackIdRef.current || 'track'} (rs=${audio.readyState}, vol=${Math.round(audio.volume * 100)}%, muted=${audio.muted})`,
        { source: 'WebAudio' }
      );
    };
    const onCanPlay = () => {
      setIsBuffering(false);
    };
    audio.addEventListener('loadedmetadata', onMeta);
    audio.addEventListener('durationchange', onMeta);
    audio.addEventListener('timeupdate', onTime);
    audio.addEventListener('ended', onEnded);
    audio.addEventListener('error', onError);
    audio.addEventListener('waiting', onWaiting);
    audio.addEventListener('playing', onPlaying);
    audio.addEventListener('canplay', onCanPlay);
    return () => {
      audio.pause();
      audio.removeAttribute('src');
      audio.load();
      audio.removeEventListener('loadedmetadata', onMeta);
      audio.removeEventListener('durationchange', onMeta);
      audio.removeEventListener('timeupdate', onTime);
      audio.removeEventListener('ended', onEnded);
      audio.removeEventListener('error', onError);
      audio.removeEventListener('waiting', onWaiting);
      audio.removeEventListener('playing', onPlaying);
      audio.removeEventListener('canplay', onCanPlay);
      audioRef.current = null;
    };
  }, [onToast]);

  // Preview mode fallback ticker ONLY in browser preview (never fake-advance progress in Tauri desktop!)
  useEffect(() => {
    if (!isPlaying || isTauriRuntime()) return;
    if (engineMode === 'mpv') return;
    const a = audioRef.current;
    const curSrc = a?.getAttribute('src') || '';
    if (curSrc.startsWith('http')) return;
    const id = window.setInterval(() => {
      setProgressSec((prev) => {
        if (prev + 1 >= durationSec) {
          void nextTrackRef.current();
          return 0;
        }
        return prev + 1;
      });
    }, 1000);
    return () => window.clearInterval(id);
  }, [isPlaying, engineMode, durationSec]);

  // Poll headless mpv IPC status when engineMode === 'mpv' (with auto fallback to WebAudio if mpv stalls/fails)
  useEffect(() => {
    if (engineMode !== 'mpv' || !isTauriRuntime() || !currentTrack || !isPlaying) return;
    const polledTrackId = currentTrack.video_id;
    let cancelled = false;
    const id = window.setInterval(() => {
      void humBridge
        .mpvStatus()
        .then((st) => {
          if (cancelled || activeTrackIdRef.current !== polledTrackId) return;
          const fallbackToWebAudio = (reason: string) => {
            if (mpvFallbackDoneRef.current || activeTrackIdRef.current !== polledTrackId) return;
            const audio = audioRef.current;
            const fallbackUrl = activeUrlRef.current;
            if (!audio || !fallbackUrl) {
              setIsPlaying(false);
              onToast(reason);
              return;
            }
            mpvFallbackDoneRef.current = true;
            logUiAction('Hum', 'retry', 'Откат mpv → WebAudio', `${reason} (${polledTrackId})`, { source: 'mpv' });
            audio.src = fallbackUrl;
            audio.volume = effectiveVolume(1.0);
            void audio.play().then(
              () => {
                onToast(reason);
              },
              () => {
                setIsPlaying(false);
                logUiAction('Hum', 'error', 'Сбой обоих движков Hum', 'Не удалось воспроизвести поток через mpv и WebAudio', { source: 'Hum' });
                onToast('Не удалось воспроизвести поток через mpv и WebAudio');
              }
            );
          };

          if (mpvFallbackDoneRef.current) return;

          if (!st.connected) {
            if (!loadingStream && mpvLoadAtRef.current > 0 && Date.now() - mpvLoadAtRef.current > 4500) {
              fallbackToWebAudio('mpv.exe не отвечает — переключено на WebAudio');
            }
            return;
          }

          if (st.duration_secs > 1) setRealDurSec(Math.round(st.duration_secs));
          if (!st.idle_active) {
            setProgressSec(st.position_secs || 0);
          }

          if (st.eof_reached) {
            if (!eofHandledRef.current) {
              eofHandledRef.current = true;
              const dur = st.duration_secs || currentTrack?.duration_sec || 0;
              const pos = st.position_secs || 0;
              const isPremature = dur > 40 && pos < 25;
              if (isPremature) {
                logUiAction(
                  'Hum',
                  'warn',
                  'Преждевременный обрыв аудиопотока',
                  `${currentTrack?.title || 'трек'}: остановлен на ${Math.round(pos)}с из ${Math.round(dur)}с (CDN обрыв)`,
                  { source: 'Hum' }
                );
                setIsPlaying(false);
                onToast(`Поток оборвался на ${Math.round(pos)}с (CDN обрыв). Остановлено.`);
                return;
              }
              void nextTrackRef.current();
            }
            return;
          }

          eofHandledRef.current = false;
          if (
            st.idle_active &&
            !loadingStream &&
            mpvLoadAtRef.current > 0 &&
            Date.now() - mpvLoadAtRef.current > 4500 &&
            (st.position_secs || 0) < 2
          ) {
            fallbackToWebAudio('mpv не открыл поток — переключено на WebAudio');
          }
        })
        .catch(() => undefined);
    }, 450);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [engineMode, currentTrack, isPlaying, loadingStream, effectiveVolume, onToast]);

  // Sleep timer countdown with 5s smooth fade-out
  useEffect(() => {
    if (sleepTimerMin <= 0) {
      setSleepRemainingSec(0);
      return;
    }
    setSleepRemainingSec(sleepTimerMin * 60);
    const id = window.setInterval(() => {
      setSleepRemainingSec((rem) => {
        if (rem <= 1) {
          setIsPlaying(false);
          if (audioRef.current) audioRef.current.pause();
          if (engineMode === 'mpv' && isTauriRuntime()) {
            void humBridge.mpvCommand(['set_property', 'pause', true]).catch(() => undefined);
          }
          setSleepTimerMin(0);
          onToast('Таймер сна Hum: воспроизведение остановлено');
          return 0;
        }
        if (rem <= 6 && audioRef.current) {
          audioRef.current.volume = effectiveVolume((rem - 1) / 5);
        }
        return rem - 1;
      });
    }, 1000);
    return () => window.clearInterval(id);
  }, [sleepTimerMin, engineMode, effectiveVolume, onToast]);

  // Prefetch next track stream in background only while Hum is actively playing (and no other player took over)
  useEffect(() => {
    if (!isPlaying || externalAudioActive || currentIndex < 0 || queue.length === 0) return;
    const nextIdx = currentIndex + 1 < queue.length ? currentIndex + 1 : repeatMode === 'queue' ? 0 : -1;
    if (nextIdx < 0 || nextIdx === currentIndex) return;
    const nextItem = queue[nextIdx];
    if (!nextItem || prefetchRef.current.has(nextItem.video_id) || prefetchBusyRef.current.has(nextItem.video_id)) {
      if (nextItem && prefetchRef.current.has(nextItem.video_id)) {
        setPrefetchedVideoId(nextItem.video_id);
      }
      return;
    }
    let cancelled = false;
    const timerId = window.setTimeout(() => {
      if (cancelled || prefetchRef.current.has(nextItem.video_id) || prefetchBusyRef.current.has(nextItem.video_id)) {
        return;
      }
      prefetchBusyRef.current.add(nextItem.video_id);
      void humBridge
        .resolveStream(nextItem.video_id)
        .then((res) => {
          if (cancelled) return;
          prefetchRef.current.set(nextItem.video_id, res);
          setPrefetchedVideoId(nextItem.video_id);
        })
        .catch(() => undefined)
        .finally(() => {
          prefetchBusyRef.current.delete(nextItem.video_id);
        });
    }, 7000);
    return () => {
      cancelled = true;
      window.clearTimeout(timerId);
    };
  }, [isPlaying, externalAudioActive, currentIndex, queue, repeatMode]);

  // Endless radio auto-replenish when <= 2 tracks remain
  useEffect(() => {
    if (!radioEnabled || !currentTrack || radioBusyRef.current) return;
    const remaining = queue.length - 1 - currentIndex;
    if (currentIndex >= 0 && remaining <= 1) {
      const seedTrack = queue[queue.length - 1] || currentTrack;
      radioBusyRef.current = true;
      void humBridge
        .getRadio(seedTrack.video_id, seedTrack.playlist_id)
        .then((items) => {
          if (!items.length) return;
          setQueue((prev) => {
            const seen = new Set(prev.map((t) => t.video_id));
            const fresh = items.filter((t) => !seen.has(t.video_id));
            return fresh.length ? [...prev, ...fresh] : prev;
          });
        })
        .catch(() => undefined)
        .finally(() => {
          radioBusyRef.current = false;
        });
    }
  }, [radioEnabled, currentTrack, currentIndex, queue]);

  // Load lyrics whenever current track changes
  const loadLyricsFor = useCallback((track: HumTrack, force = false) => {
    setLyricsLoading(true);
    void humBridge
      .getLyrics(track, force)
      .then((res) => setLyrics(res))
      .catch(() => setLyrics(null))
      .finally(() => setLyricsLoading(false));
  }, []);

  useEffect(() => {
    if (!currentTrack) {
      setLyrics(null);
      return;
    }
    loadLyricsFor(currentTrack, false);
  }, [currentTrack?.video_id, loadLyricsFor]);

  // OS MediaSession integration (Windows SMTC / media keys / artwork)
  useEffect(() => {
    if (!('mediaSession' in navigator) || !currentTrack) return;
    try {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: currentTrack.title,
        artist: currentTrack.artist,
        album: currentTrack.album || 'Hum · YouTube Music',
        artwork: currentTrack.cover_url
          ? [{ src: currentTrack.cover_url, sizes: '512x512', type: 'image/jpeg' }]
          : [],
      });
      navigator.mediaSession.playbackState = isPlaying ? 'playing' : 'paused';
      navigator.mediaSession.setActionHandler('play', () => void togglePlayRef.current());
      navigator.mediaSession.setActionHandler('pause', () => void togglePlayRef.current());
      navigator.mediaSession.setActionHandler('previoustrack', () => void prevTrackRef.current());
      navigator.mediaSession.setActionHandler('nexttrack', () => void nextTrackRef.current());
      navigator.mediaSession.setActionHandler('seekto', (details) => {
        if (typeof details.seekTime === 'number') void seekToRef.current(details.seekTime);
      });
    } catch {
      // ignore unsupported handlers
    }
  }, [currentTrack, isPlaying]);

  const startPlaybackForTrack = useCallback(
    async (track: HumTrack) => {
      if (resolvingTrackIdRef.current === track.video_id) {
        logUiAction('Hum', 'ok', 'Пропуск повторного клика Play (Hum)', track.video_id);
        return;
      }
      resolvingTrackIdRef.current = track.video_id;
      const reqId = ++playReqSeqRef.current;
      eofHandledRef.current = false;
      mpvFallbackDoneRef.current = false;
      webAutoMpvFallbackRef.current = false;
      mpvLoadAtRef.current = 0;
      activeTrackIdRef.current = track.video_id;
      activeTrackTitleRef.current = `${track.artist} — ${track.title}`;
      activeUrlRef.current = '';
      activeStreamMetaRef.current = null;
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.removeAttribute('src');
        audioRef.current.load();
      }
      setLoadingStream(true);
      setProgressSec(0);
      setRealDurSec(track.duration_sec || 0);

      try {
        const cached = prefetchRef.current.get(track.video_id);
        const resolved = cached ?? (await humBridge.resolveStream(track.video_id));
        if (playReqSeqRef.current !== reqId) return;
        prefetchRef.current.set(track.video_id, resolved);
        activeUrlRef.current = resolved.url;
        activeStreamMetaRef.current = resolved;
        setStreamInfo(resolved);

        if (resolved.duration_sec && resolved.duration_sec > 1) {
          const rDur = Math.round(resolved.duration_sec);
          setRealDurSec(rDur);
          if (!track.duration_sec) {
            setQueue((prev) =>
              prev.map((t) =>
                t.video_id === track.video_id && !t.duration_sec
                  ? { ...t, duration_sec: rDur, duration: formatHumTime(rDur) }
                  : t
              )
            );
          }
        }

        void humBridge
          .recordPlay(track)
          .then(() => onLibraryChanged?.())
          .catch(() => undefined);

        const audio = audioRef.current;
        if (engineMode === 'mpv' && isTauriRuntime() && resolved.url) {
          if (audio) {
            audio.pause();
            audio.removeAttribute('src');
            audio.load();
          }
          mpvLoadAtRef.current = Date.now();
          try {
            await humBridge.mpvPlay(
              resolved.url,
              `${track.artist} — ${track.title}`,
              effectiveVolume(1.0) * 100,
              normalize
            );
          } catch (mpvErr) {
            if (playReqSeqRef.current !== reqId) return;
            if (audio) {
              mpvFallbackDoneRef.current = true;
              audio.src = resolved.url;
              audio.volume = effectiveVolume(1.0);
              await audio.play().catch(() => {
                throw mpvErr;
              });
              onToast('mpv недоступен — воспроизведение через WebAudio');
            } else {
              throw mpvErr;
            }
          }
          if (playReqSeqRef.current !== reqId) return;
          setIsPlaying(true);
        } else {
          let aborted = false;
          if (isTauriRuntime() && resolved.url && audio) {
            setIsBuffering(true);
            audio.src = resolved.url;
            audio.volume = effectiveVolume(1.0);
            await audio.play().catch((playErr: unknown) => {
              if (playErr instanceof DOMException && playErr.name === 'AbortError') {
                aborted = true;
                return;
              }
              setIsBuffering(false);
              prefetchRef.current.delete(track.video_id);
              const detail = playErr instanceof Error ? `${playErr.name}: ${playErr.message}` : String(playErr);
              logUiAction('Hum', 'error', 'Ошибка audio.play() Hum', `${track.video_id}: ${detail} (${resolved.mime_type}, ${resolved.client_used})`, { source: 'WebAudio' });
              throw new Error(`Не удалось запустить поток (${detail})`);
            });
          } else if (audio && resolved.url && resolved.url.startsWith('http')) {
            audio.src = resolved.url;
            audio.volume = effectiveVolume(1.0);
            await audio.play().catch(() => undefined);
          }
          if (aborted || playReqSeqRef.current !== reqId) return;
          setIsPlaying(true);
        }
      } catch (err) {
        if (playReqSeqRef.current !== reqId) return;
        setIsPlaying(false);
        onToast(err instanceof Error ? err.message : String(err));
      } finally {
        if (resolvingTrackIdRef.current === track.video_id) resolvingTrackIdRef.current = '';
        if (playReqSeqRef.current === reqId) setLoadingStream(false);
      }
    },
    [engineMode, effectiveVolume, normalize, onLibraryChanged, onToast]
  );

  const playTrack = useCallback(
    async (track: HumTrack, nextQueue?: HumTrack[]) => {
      window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'hum' } }));
      if (nextQueue && nextQueue.length > 0) {
        const idx = nextQueue.findIndex((t) => t.video_id === track.video_id);
        setQueue(nextQueue);
        setCurrentIndex(idx >= 0 ? idx : 0);
      } else {
        setQueue((prev) => {
          const existing = prev.findIndex((t) => t.video_id === track.video_id);
          if (existing >= 0) {
            setCurrentIndex(existing);
            return prev;
          }
          const next = [track, ...prev];
          setCurrentIndex(0);
          return next;
        });
      }
      await startPlaybackForTrack(track);
    },
    [startPlaybackForTrack]
  );

  const startRadioFromTrack = useCallback(
    async (track: HumTrack) => {
      window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'hum' } }));
      setRadioEnabled(true);
      setQueue([track]);
      setCurrentIndex(0);
      const pPlay = startPlaybackForTrack(track);
      const pRadio = humBridge
        .getRadio(track.video_id, track.playlist_id)
        .then((items) => {
          if (items.length > 0) {
            setQueue([track, ...items]);
            onToast(`Hum Radio: добавлено ${items.length} треков`);
          }
        })
        .catch(() => undefined);
      await Promise.all([pPlay, pRadio]);
    },
    [startPlaybackForTrack, onToast]
  );

  const stop = useCallback(async () => {
    playReqSeqRef.current += 1;
    resolvingTrackIdRef.current = '';
    setIsPlaying(false);
    setProgressSec(0);
    if (audioRef.current) {
      audioRef.current.pause();
      audioRef.current.currentTime = 0;
    }
    if (engineMode === 'mpv' && isTauriRuntime()) {
      await humBridge.mpvCommand(['stop']).catch(() => undefined);
    }
  }, [engineMode]);

  const togglePlay = useCallback(async () => {
    if (!currentTrack) {
      if (queue.length > 0) {
        setCurrentIndex(0);
        await startPlaybackForTrack(queue[0]);
      }
      return;
    }
    const next = !isPlaying;
    if (next) {
      window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'hum' } }));
    } else if (loadingStream) {
      // Cancel in-flight stream resolution so a paused track doesn't burst in later.
      playReqSeqRef.current += 1;
      setLoadingStream(false);
    }
    setIsPlaying(next);
    if (engineMode === 'mpv' && isTauriRuntime()) {
      await humBridge.mpvCommand(['set_property', 'pause', !next]).catch(() => undefined);
    } else if (audioRef.current && audioRef.current.src) {
      if (next) {
        await audioRef.current.play().catch(() => undefined);
      } else {
        audioRef.current.pause();
      }
    }
  }, [currentTrack, queue, isPlaying, loadingStream, engineMode, startPlaybackForTrack]);

  const seekTo = useCallback(
    async (sec: number) => {
      const clamped = Math.max(0, Math.min(durationSec, sec));
      setProgressSec(clamped);
      if (engineMode === 'mpv' && isTauriRuntime()) {
        await humBridge.mpvCommand(['seek', clamped, 'absolute']).catch(() => undefined);
      } else if (audioRef.current && audioRef.current.src) {
        audioRef.current.currentTime = clamped;
      }
    },
    [durationSec, engineMode]
  );

  const nextTrack = useCallback(async () => {
    if (queue.length === 0) return;
    if (repeatMode === 'one' && currentTrack) {
      eofHandledRef.current = false;
      await seekTo(0);
      setIsPlaying(true);
      if (engineMode === 'mpv' && isTauriRuntime()) {
        await humBridge.mpvCommand(['set_property', 'pause', false]).catch(() => undefined);
      } else if (audioRef.current && audioRef.current.src) {
        await audioRef.current.play().catch(() => undefined);
      }
      return;
    }
    let nextIdx = currentIndex + 1;
    if (shuffle && queue.length > 1) {
      do {
        nextIdx = Math.floor(Math.random() * queue.length);
      } while (nextIdx === currentIndex);
    } else if (nextIdx >= queue.length) {
      if (repeatMode === 'queue' || radioEnabled) {
        nextIdx = 0;
      } else {
        await stop();
        return;
      }
    }
    setCurrentIndex(nextIdx);
    await startPlaybackForTrack(queue[nextIdx]);
  }, [queue, repeatMode, currentTrack, currentIndex, shuffle, radioEnabled, isPlaying, seekTo, togglePlay, stop, startPlaybackForTrack]);

  const prevTrack = useCallback(async () => {
    if (queue.length === 0) return;
    if (progressSec > 5) {
      await seekTo(0);
      return;
    }
    const prevIdx = currentIndex <= 0 ? queue.length - 1 : currentIndex - 1;
    setCurrentIndex(prevIdx);
    await startPlaybackForTrack(queue[prevIdx]);
  }, [queue, progressSec, currentIndex, seekTo, startPlaybackForTrack]);

  nextTrackRef.current = nextTrack;
  prevTrackRef.current = prevTrack;
  togglePlayRef.current = togglePlay;
  seekToRef.current = seekTo;

  const setEngineMode = useCallback(
    (mode: HumEngineMode) => {
      if (mode === 'mpv' && !isTauriRuntime()) {
        onToast('Движок mpv.exe доступен только в установленном приложении AsrX');
        return;
      }
      if (mode === engineMode) return;
      void stop().then(() => {
        setEngineModeState(mode);
        onToast(
          mode === 'mpv'
            ? 'Аудиодвижок Hum: встроенный mpv.exe (IPC)'
            : 'Аудиодвижок Hum: встроенный WebAudio'
        );
      });
    },
    [engineMode, stop, onToast]
  );

  const addToQueue = useCallback(
    (track: HumTrack) => {
      setQueue((prev) => {
        if (prev.some((t) => t.video_id === track.video_id)) {
          onToast(`Трек «${track.title}» уже в очереди`);
          return prev;
        }
        onToast(`Добавлено в очередь: ${track.title}`);
        return [...prev, track];
      });
    },
    [onToast]
  );

  useEffect(() => {
    const onExclusive = (ev: Event) => {
      const owner = (ev as CustomEvent<{ owner?: string }>).detail?.owner;
      if (owner && owner !== 'hum') {
        void stop();
      }
    };
    window.addEventListener('asrx:audio-exclusive', onExclusive);
    return () => window.removeEventListener('asrx:audio-exclusive', onExclusive);
  }, [stop]);

  const playNext = useCallback(
    (track: HumTrack) => {
      setQueue((prev) => {
        const filtered = prev.filter((t) => t.video_id !== track.video_id);
        const insertAt = Math.max(0, Math.min(filtered.length, currentIndex + 1));
        const copy = [...filtered];
        copy.splice(insertAt, 0, track);
        return copy;
      });
      onToast(`Следующим в очереди: ${track.title}`);
    },
    [currentIndex, onToast]
  );

  const removeFromQueue = useCallback(
    (idx: number) => {
      if (idx < 0) return;
      setQueue((prev) => {
        if (idx >= prev.length) return prev;
        return prev.filter((_, i) => i !== idx);
      });
      setCurrentIndex((cur) => {
        if (idx < cur) return Math.max(0, cur - 1);
        if (idx === cur) {
          const nextLen = Math.max(0, queueRef.current.length - 1);
          if (nextLen === 0) return -1;
          return Math.min(cur, nextLen - 1);
        }
        return cur;
      });
    },
    []
  );

  const clearQueue = useCallback(() => {
    void stop();
    setQueue([]);
    setCurrentIndex(-1);
  }, [stop]);

  const syncTrackLikedFlag = useCallback((videoId: string, liked: boolean) => {
    setQueue((prev) => prev.map((t) => (t.video_id === videoId ? { ...t, liked } : t)));
  }, []);

  const queueRef = useRef(queue);
  const currentIndexRef = useRef(currentIndex);
  const progressRef = useRef(progressSec);
  const realDurRef = useRef(realDurSec);
  const isPlayingRef = useRef(isPlaying);
  queueRef.current = queue;
  currentIndexRef.current = currentIndex;
  progressRef.current = progressSec;
  realDurRef.current = realDurSec;
  isPlayingRef.current = isPlaying;

  useEffect(() => {
    const flush = () => {
      saveAudioSession('hum', {
        queue: queueRef.current,
        currentIndex: currentIndexRef.current,
        progressSec: progressRef.current,
        durationSec: realDurRef.current,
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
  }, [queue, currentIndex, isPlaying]);

  useEffect(() => {
    if (autoResumedRef.current) return;
    autoResumedRef.current = true;
    if (initSession?.wasPlaying && readLastAudioOwner() === 'hum') {
      const t = initSession.queue[initSession.currentIndex];
      if (t) {
        void startPlaybackForTrack(t);
      }
    }
  }, [initSession, startPlaybackForTrack]);

  return {
    queue,
    currentIndex,
    currentTrack,
    isPlaying,
    loadingStream: loadingStream || isBuffering,
    progressSec,
    durationSec,
    volume,
    muted,
    shuffle,
    repeatMode,
    normalize,
    sleepTimerMin,
    sleepRemainingSec,
    radioEnabled,
    engineMode,
    streamInfo,
    prefetchedVideoId,
    lyrics,
    lyricsLoading,
    playTrack,
    startRadioFromTrack,
    togglePlay,
    stop,
    prevTrack,
    nextTrack,
    seekTo,
    setVolume: (v: number) => setVolumeState(Math.max(0, Math.min(1, v))),
    toggleMute: () => setMuted((v) => !v),
    toggleShuffle: () => setShuffle((v) => !v),
    cycleRepeat: () =>
      setRepeatMode((prev) => (prev === 'off' ? 'queue' : prev === 'queue' ? 'one' : 'off')),
    toggleNormalize: () => setNormalize((v) => !v),
    cycleSleepTimer: () =>
      setSleepTimerMin((prev) => (prev === 0 ? 15 : prev === 15 ? 30 : prev === 30 ? 60 : 0)),
    toggleRadio: () => setRadioEnabled((v) => !v),
    setEngineMode,
    addToQueue,
    playNext,
    removeFromQueue,
    clearQueue,
    syncTrackLikedFlag,
    refreshLyrics: () => {
      if (currentTrack) loadLyricsFor(currentTrack, true);
    },
  };
}

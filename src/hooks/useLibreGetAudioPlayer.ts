import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { libregetBridge } from '../api/libregetBridge';
import { logUiAction } from '../utils/activityLogger';
import {
  loadAudioSession,
  readLastAudioOwner,
  saveAudioSession,
} from '../utils/audioSessionStore';

export type LibreGetRepeatMode = 'off' | 'queue' | 'one';

export interface LibreGetQueueItem {
  id: string;
  url: string;
  title: string;
  subtitle?: string;
  thumb_url?: string;
  provider?: string;
  duration_sec?: number;
  duration_str?: string;
}

export function formatLibreGetTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec || 0));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${rem < 10 ? '0' : ''}${rem}`;
}

const PREFS_KEY = 'asrx.libreget_audio_prefs.v1';

function loadAudioPrefs(): { volume: number; repeatMode: LibreGetRepeatMode; shuffle: boolean } {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (raw) {
      const p = JSON.parse(raw) as Partial<{ volume: number; repeatMode: LibreGetRepeatMode; shuffle: boolean }>;
      return {
        volume: typeof p.volume === 'number' ? Math.max(0, Math.min(1, p.volume)) : 0.85,
        repeatMode: p.repeatMode === 'queue' || p.repeatMode === 'one' ? p.repeatMode : 'off',
        shuffle: Boolean(p.shuffle),
      };
    }
  } catch {
    // ignore storage errors
  }
  return { volume: 0.85, repeatMode: 'off', shuffle: false };
}

export interface LibreGetAudioController {
  audioRef: React.RefObject<HTMLAudioElement | null>;
  queue: LibreGetQueueItem[];
  currentIndex: number;
  currentTrack: LibreGetQueueItem | null;
  isPlaying: boolean;
  isResolving: boolean;
  progressSec: number;
  durationSec: number;
  volume: number;
  muted: boolean;
  shuffle: boolean;
  repeatMode: LibreGetRepeatMode;
  playItem: (item: LibreGetQueueItem, nextQueue?: LibreGetQueueItem[]) => Promise<void>;
  playAtIndex: (idx: number) => Promise<void>;
  togglePlay: () => Promise<void>;
  stop: () => void;
  prevTrack: () => Promise<void>;
  nextTrack: () => Promise<void>;
  seekTo: (sec: number) => void;
  setVolume: (v: number) => void;
  toggleMute: () => void;
  toggleShuffle: () => void;
  cycleRepeat: () => void;
  addToQueue: (item: LibreGetQueueItem) => void;
  playNext: (item: LibreGetQueueItem) => void;
  removeFromQueue: (idx: number) => void;
  moveInQueue: (idx: number, dir: -1 | 1) => void;
  clearQueue: () => void;
  handleTimeUpdate: (el: HTMLAudioElement) => void;
  handleLoadedMetadata: (el: HTMLAudioElement) => void;
  handleEnded: () => void;
  handleError: () => void;
}

export function useLibreGetAudioPlayer(onToast: (msg: string) => void): LibreGetAudioController {
  const init = useMemo(loadAudioPrefs, []);
  const initSession = useMemo(() => loadAudioSession<LibreGetQueueItem>('libreget'), []);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const reqSeqRef = useRef(0);
  const resolvingUrlRef = useRef<string | null>(null);
  const waitingLoggedRef = useRef(false);
  const resumeSeekRef = useRef<number | null>(initSession && initSession.progressSec > 1 ? initSession.progressSec : null);
  const autoResumedRef = useRef(false);

  const [queue, setQueue] = useState<LibreGetQueueItem[]>(initSession?.queue ?? []);
  const [currentIndex, setCurrentIndex] = useState(initSession?.currentIndex ?? -1);
  const [isPlaying, setIsPlaying] = useState(false);
  const [isResolving, setIsResolving] = useState(false);
  const [progressSec, setProgressSec] = useState(initSession?.progressSec ?? 0);
  const [durationSec, setDurationSec] = useState(initSession?.durationSec ?? 0);
  const [volume, setVolumeState] = useState(init.volume);
  const [muted, setMuted] = useState(false);
  const [shuffle, setShuffle] = useState(init.shuffle);
  const [repeatMode, setRepeatMode] = useState<LibreGetRepeatMode>(init.repeatMode);

  const queueRef = useRef(queue);
  const indexRef = useRef(currentIndex);
  const shuffleRef = useRef(shuffle);
  const repeatRef = useRef(repeatMode);
  const progressRef = useRef(progressSec);
  const durationRef = useRef(durationSec);
  const isPlayingRef = useRef(isPlaying);
  queueRef.current = queue;
  indexRef.current = currentIndex;
  shuffleRef.current = shuffle;
  repeatRef.current = repeatMode;
  progressRef.current = progressSec;
  durationRef.current = durationSec;
  isPlayingRef.current = isPlaying;

  useEffect(() => {
    const flush = () => {
      saveAudioSession('libreget', {
        queue: queueRef.current,
        currentIndex: indexRef.current,
        progressSec: progressRef.current,
        durationSec: durationRef.current,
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

  const currentTrack = currentIndex >= 0 && currentIndex < queue.length ? queue[currentIndex] : null;

  useEffect(() => {
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify({ volume, repeatMode, shuffle }));
    } catch {
      // ignore quota errors
    }
  }, [volume, repeatMode, shuffle]);

  useEffect(() => {
    const el = audioRef.current;
    if (el) {
      el.volume = muted ? 0 : Math.max(0, Math.min(1, volume));
      el.muted = muted;
    }
  }, [volume, muted]);

  useEffect(() => {
    const onExclusive = (ev: Event) => {
      const owner = (ev as CustomEvent<{ owner?: string }>).detail?.owner;
      if (owner && owner !== 'libreget') {
        audioRef.current?.pause();
        setIsPlaying(false);
      }
    };
    window.addEventListener('asrx:audio-exclusive', onExclusive);
    return () => window.removeEventListener('asrx:audio-exclusive', onExclusive);
  }, []);

  const loadAndPlayItem = useCallback(
    async (item: LibreGetQueueItem) => {
      // Guard against duplicate clicks on the same URL while yt-dlp extraction is already running.
      if (resolvingUrlRef.current === item.url) {
        logUiAction('LibreGet', 'ok', 'Повторный клик объединён', item.title, { source: 'LibreGetPlayer' });
        return;
      }
      const mySeq = ++reqSeqRef.current;
      resolvingUrlRef.current = item.url;
      waitingLoggedRef.current = false;
      window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'libreget' } }));
      setIsResolving(true);
      setIsPlaying(false);
      setProgressSec(0);
      setDurationSec(item.duration_sec || 0);
      logUiAction('LibreGet', 'running', 'Аудиопоток LibreGet', `Извлечение: ${item.title}`, {
        source: 'LibreGetPlayer',
      });
      try {
        const directUrl = await libregetBridge.resolveAudioUrl(item.url, item.title);
        if (reqSeqRef.current !== mySeq) return;
        const el = audioRef.current;
        if (el) {
          el.src = directUrl;
          el.volume = muted ? 0 : Math.max(0, Math.min(1, volume));
          el.muted = muted;
          const onFirstPlaying = () => {
            el.removeEventListener('playing', onFirstPlaying);
            logUiAction(
              'LibreGet',
              'ok',
              'Звук пошёл (LibreGet Audio)',
              `${item.title} (rs=${el.readyState}, ns=${el.networkState}, dur=${Number.isFinite(el.duration) ? Math.round(el.duration) : '?'}s)`,
              { source: 'HTML5 Audio' }
            );
          };
          const onWaiting = () => {
            if (waitingLoggedRef.current) return;
            waitingLoggedRef.current = true;
            logUiAction(
              'LibreGet',
              'warn',
              'Буферизация LibreGet',
              `${item.title} (rs=${el.readyState}, ns=${el.networkState})`,
              { source: 'HTML5 Audio' }
            );
          };
          el.addEventListener('playing', onFirstPlaying, { once: true });
          el.addEventListener('waiting', onWaiting, { once: true });
          await el.play().catch((err) => {
            if (err instanceof DOMException && err.name === 'AbortError') return;
            if (reqSeqRef.current === mySeq) {
              const msg = err instanceof Error ? err.message : String(err);
              onToast(`Ошибка воспроизведения аудио: ${msg}`);
              logUiAction('LibreGet', 'error', 'Ошибка HTML5 Audio (LibreGet)', msg, { source: 'HTML5 Audio' });
            }
            throw err;
          });
        }
        if (reqSeqRef.current !== mySeq) return;
        setIsResolving(false);
        setIsPlaying(true);
        logUiAction('LibreGet', 'ok', 'Воспроизведение LibreGet', item.title, { source: 'LibreGetPlayer' });
      } catch (err) {
        if (err instanceof DOMException && err.name === 'AbortError') return;
        if (reqSeqRef.current !== mySeq) return;
        const msg = err instanceof Error ? err.message : String(err);
        setIsResolving(false);
        setIsPlaying(false);
        // Backend IPC already records the authoritative error row; keep player notice concise.
        const shortMsg = msg.length > 180 ? `${msg.slice(0, 177)}…` : msg;
        logUiAction('LibreGet', 'warn', 'Воспроизведение LibreGet остановлено', shortMsg, {
          source: 'LibreGetPlayer',
        });
        onToast(shortMsg);
      } finally {
        if (resolvingUrlRef.current === item.url) {
          resolvingUrlRef.current = null;
        }
      }
    },
    [muted, volume, onToast]
  );

  const playAtIndex = useCallback(
    async (idx: number) => {
      const list = queueRef.current;
      if (idx < 0 || idx >= list.length) return;
      setCurrentIndex(idx);
      indexRef.current = idx;
      await loadAndPlayItem(list[idx]);
    },
    [loadAndPlayItem]
  );

  const playItem = useCallback(
    async (item: LibreGetQueueItem, nextQueue?: LibreGetQueueItem[]) => {
      let targetList = nextQueue && nextQueue.length > 0 ? nextQueue : queueRef.current;
      let idx = targetList.findIndex((x) => x.url === item.url);
      if (idx < 0) {
        targetList = [...targetList, item];
        idx = targetList.length - 1;
      }
      setQueue(targetList);
      queueRef.current = targetList;
      setCurrentIndex(idx);
      indexRef.current = idx;
      await loadAndPlayItem(item);
    },
    [loadAndPlayItem]
  );

  const togglePlay = useCallback(async () => {
    const el = audioRef.current;
    const list = queueRef.current;
    const idx = indexRef.current;
    if (!el || !list.length) return;
    if (idx < 0) {
      await playAtIndex(0);
      return;
    }
    if (isPlaying) {
      el.pause();
      setIsPlaying(false);
    } else {
      window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'libreget' } }));
      if (!el.src) {
        await loadAndPlayItem(list[idx]);
        return;
      }
      await el.play().catch((err) => {
        onToast(`Ошибка запуска: ${err instanceof Error ? err.message : String(err)}`);
      });
      setIsPlaying(true);
    }
  }, [isPlaying, loadAndPlayItem, onToast, playAtIndex]);

  const stop = useCallback(() => {
    reqSeqRef.current++;
    resolvingUrlRef.current = null;
    const el = audioRef.current;
    if (el) {
      el.pause();
      el.currentTime = 0;
      el.removeAttribute('src');
    }
    setIsPlaying(false);
    setIsResolving(false);
    setProgressSec(0);
  }, []);

  const prevTrack = useCallback(async () => {
    const list = queueRef.current;
    if (!list.length) return;
    const el = audioRef.current;
    if (el && el.currentTime > 4) {
      el.currentTime = 0;
      setProgressSec(0);
      return;
    }
    const prevIdx = indexRef.current <= 0 ? list.length - 1 : indexRef.current - 1;
    await playAtIndex(prevIdx);
  }, [playAtIndex]);

  const nextTrack = useCallback(async () => {
    const list = queueRef.current;
    if (!list.length) return;
    let nextIdx: number;
    if (shuffleRef.current && list.length > 1) {
      nextIdx = (indexRef.current + 1 + Math.floor(Math.random() * (list.length - 1))) % list.length;
    } else if (indexRef.current + 1 < list.length) {
      nextIdx = indexRef.current + 1;
    } else if (repeatRef.current === 'queue') {
      nextIdx = 0;
    } else {
      setIsPlaying(false);
      return;
    }
    await playAtIndex(nextIdx);
  }, [playAtIndex]);

  const seekTo = useCallback((sec: number) => {
    const el = audioRef.current;
    if (el && Number.isFinite(sec)) {
      el.currentTime = Math.max(0, sec);
    }
    setProgressSec(Math.max(0, sec));
  }, []);

  const setVolume = useCallback((v: number) => {
    const clamped = Math.max(0, Math.min(1, v));
    setVolumeState(clamped);
    if (clamped > 0) setMuted(false);
  }, []);

  const toggleMute = useCallback(() => setMuted((m) => !m), []);
  const toggleShuffle = useCallback(() => setShuffle((s) => !s), []);
  const cycleRepeat = useCallback(
    () => setRepeatMode((r) => (r === 'off' ? 'queue' : r === 'queue' ? 'one' : 'off')),
    []
  );

  const addToQueue = useCallback(
    (item: LibreGetQueueItem) => {
      setQueue((prev) => {
        if (prev.some((x) => x.url === item.url)) return prev;
        return [...prev, item];
      });
      onToast(`В очередь: ${item.title}`);
    },
    [onToast]
  );

  const playNext = useCallback(
    (item: LibreGetQueueItem) => {
      setQueue((prev) => {
        const filtered = prev.filter((x) => x.url !== item.url);
        const curIdx = indexRef.current;
        const insertAt = Math.min(filtered.length, Math.max(0, curIdx + 1));
        const copy = [...filtered];
        copy.splice(insertAt, 0, item);
        return copy;
      });
      onToast(`Будет следующим: ${item.title}`);
    },
    [onToast]
  );

  const removeFromQueue = useCallback((idx: number) => {
    setQueue((prev) => {
      if (idx < 0 || idx >= prev.length) return prev;
      const next = prev.filter((_, i) => i !== idx);
      setCurrentIndex((cur) => {
        if (next.length === 0) return -1;
        if (idx < cur) return cur - 1;
        if (idx === cur) return Math.min(cur, next.length - 1);
        return cur;
      });
      return next;
    });
  }, []);

  const moveInQueue = useCallback((idx: number, dir: -1 | 1) => {
    setQueue((prev) => {
      const target = idx + dir;
      if (idx < 0 || target < 0 || idx >= prev.length || target >= prev.length) return prev;
      const copy = [...prev];
      const [moved] = copy.splice(idx, 1);
      copy.splice(target, 0, moved);
      setCurrentIndex((cur) => {
        if (cur === idx) return target;
        if (cur === target) return idx;
        return cur;
      });
      return copy;
    });
  }, []);

  const clearQueue = useCallback(() => {
    stop();
    setQueue([]);
    setCurrentIndex(-1);
    setDurationSec(0);
  }, [stop]);

  useEffect(() => {
    if (autoResumedRef.current) return;
    autoResumedRef.current = true;
    if (initSession?.wasPlaying && readLastAudioOwner() === 'libreget') {
      const target = initSession.queue[initSession.currentIndex];
      if (target) {
        void loadAndPlayItem(target);
      }
    }
  }, [initSession, loadAndPlayItem]);

  const handleTimeUpdate = useCallback((el: HTMLAudioElement) => {
    setProgressSec(el.currentTime || 0);
    if (Number.isFinite(el.duration) && el.duration > 0) {
      setDurationSec(el.duration);
    }
  }, []);

  const handleLoadedMetadata = useCallback((el: HTMLAudioElement) => {
    if (Number.isFinite(el.duration) && el.duration > 0) {
      setDurationSec(el.duration);
    }
    if (resumeSeekRef.current !== null && Number.isFinite(el.duration) && el.duration > 2) {
      const target = Math.min(resumeSeekRef.current, el.duration - 1);
      resumeSeekRef.current = null;
      try {
        el.currentTime = Math.max(0, target);
        setProgressSec(Math.max(0, target));
      } catch {
        // ignore seek before ready
      }
    }
  }, []);

  const handleEnded = useCallback(() => {
    if (repeatRef.current === 'one' && indexRef.current >= 0) {
      const el = audioRef.current;
      if (el) {
        el.currentTime = 0;
        void el.play().catch(() => undefined);
      }
      return;
    }
    void nextTrack();
  }, [nextTrack]);

  const handleError = useCallback(() => {
    if (!audioRef.current?.src) return;
    setIsPlaying(false);
    setIsResolving(false);
    onToast('Ошибка воспроизведения аудиопотока LibreGet');
    logUiAction('LibreGet', 'error', 'Ошибка HTML5 Audio (LibreGet)', 'audio element error', { source: 'HTML5 Audio' });
  }, [onToast]);

  return {
    audioRef,
    queue,
    currentIndex,
    currentTrack,
    isPlaying,
    isResolving,
    progressSec,
    durationSec,
    volume,
    muted,
    shuffle,
    repeatMode,
    playItem,
    playAtIndex,
    togglePlay,
    stop,
    prevTrack,
    nextTrack,
    seekTo,
    setVolume,
    toggleMute,
    toggleShuffle,
    cycleRepeat,
    addToQueue,
    playNext,
    removeFromQueue,
    moveInQueue,
    clearQueue,
    handleTimeUpdate,
    handleLoadedMetadata,
    handleEnded,
    handleError,
  };
}

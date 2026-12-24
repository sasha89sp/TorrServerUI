import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { modulesExtBridge } from '../api/modulesExtBridge';
import { tauriBridge } from '../api/tauriBridge';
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

const DEFAULT_WAVE_FILTERS: WaveFilterState = {
  genre: 'Все',
  subgenre: 'Любой',
  language: 'Любой',
  vibe: 'Любое',
  familiarity: 'Баланс',
};

export function useMusicDeck(musicRows: MediaRow[], onToast: (msg: string) => void) {
  const [currentTrackId, setCurrentTrackId] = useState<string | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [progressSec, setProgressSec] = useState(0);
  const [realDurSec, setRealDurSec] = useState<number | null>(null);
  const [volume, setVolume] = useState(0.85);
  const [muted, setMuted] = useState(false);
  const [shuffle, setShuffle] = useState(false);
  const [repeatMode, setRepeatMode] = useState<'off' | 'queue' | 'one'>('off');
  const [sleepTimerMin, setSleepTimerMin] = useState(0);
  const [replayGain, setReplayGain] = useState(true);
  const [crossfade, setCrossfade] = useState(false);
  const [tvCast, setTvCast] = useState(false);
  const [waveFilters, setWaveFilters] = useState<WaveFilterState>(DEFAULT_WAVE_FILTERS);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const sleepTimeoutRef = useRef<number | null>(null);
  const cfgLoadedRef = useRef(false);
  const saveTimerRef = useRef<number | null>(null);

  useEffect(() => {
    let active = true;
    void modulesExtBridge.loadMusicConfig().then((cfg) => {
      if (!active || !cfg) return;
      if (typeof cfg.volume === 'number' && cfg.volume >= 0 && cfg.volume <= 1) {
        setVolume(cfg.volume);
      }
      if (cfg.repeat_mode === 'off' || cfg.repeat_mode === 'queue' || cfg.repeat_mode === 'one') {
        setRepeatMode(cfg.repeat_mode);
      }
      if (typeof cfg.replay_gain_enabled === 'boolean') setReplayGain(cfg.replay_gain_enabled);
      if (typeof cfg.crossfade_enabled === 'boolean') setCrossfade(cfg.crossfade_enabled);
      cfgLoadedRef.current = true;
    }).catch(() => {
      cfgLoadedRef.current = true;
    });
    return () => {
      active = false;
    };
  }, []);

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

  // Cleanup audio element on unmount.
  useEffect(() => {
    return () => {
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.src = '';
      }
    };
  }, []);

  useEffect(() => {
    if (!currentTrackId && musicRows.length > 0) {
      setCurrentTrackId(musicRows[0].id);
    }
  }, [currentTrackId, musicRows]);

  const currentTrack = useMemo(
    () => musicRows.find((r) => r.id === currentTrackId) || musicRows[0] || null,
    [currentTrackId, musicRows]
  );

  const durationSec = useMemo(
    () => (realDurSec && Number.isFinite(realDurSec) && realDurSec > 0 ? Math.round(realDurSec) : parseDurationToSec(currentTrack?.duration)),
    [realDurSec, currentTrack?.duration]
  );

  const playTrack = (row: MediaRow) => {
    if (currentTrackId === row.id) {
      setIsPlaying((v) => !v);
      return;
    }
    setCurrentTrackId(row.id);
    setProgressSec(0);
    setRealDurSec(null);
    if (tauriBridge.isTauri() && !row.stream_url?.trim()) {
      onToast(`У трека «${row.title}» нет прямой ссылки для воспроизведения`);
      setIsPlaying(false);
      return;
    }
    setIsPlaying(true);
  };

  const nextTrack = useCallback(() => {
    if (musicRows.length === 0) return;
    const idx = musicRows.findIndex((r) => r.id === currentTrack?.id);
    const nextIdx = shuffle
      ? Math.floor(Math.random() * musicRows.length)
      : (idx + 1) % musicRows.length;
    setCurrentTrackId(musicRows[nextIdx].id);
    setProgressSec(0);
    setRealDurSec(null);
    setIsPlaying(true);
  }, [currentTrack?.id, musicRows, shuffle]);

  const prevTrack = useCallback(() => {
    if (musicRows.length === 0) return;
    const idx = musicRows.findIndex((r) => r.id === currentTrack?.id);
    const prevIdx = idx <= 0 ? musicRows.length - 1 : idx - 1;
    setCurrentTrackId(musicRows[prevIdx].id);
    setProgressSec(0);
    setRealDurSec(null);
    setIsPlaying(true);
  }, [currentTrack?.id, musicRows]);

  // Real HTML5 audio playback when the current track has a direct `stream_url`.
  useEffect(() => {
    const url = currentTrack?.stream_url?.trim() || '';
    if (!url) {
      setRealDurSec(null);
      if (audioRef.current) {
        audioRef.current.pause();
        audioRef.current.src = '';
      }
      return;
    }
    if (!audioRef.current) {
      audioRef.current = new Audio();
      audioRef.current.preload = 'auto';
    }
    const audio = audioRef.current;
    if (audio.src !== url) {
      audio.src = url;
      audio.currentTime = 0;
      setRealDurSec(null);
    }
    audio.volume = muted ? 0 : Math.max(0, Math.min(1, volume));
    if (isPlaying) {
      void audio.play().catch((err) => {
        setIsPlaying(false);
        onToast(`Не удалось воспроизвести: ${err instanceof Error ? err.message : String(err)}`);
      });
    } else {
      audio.pause();
    }
    const onMeta = () => {
      if (Number.isFinite(audio.duration) && audio.duration > 0) {
        setRealDurSec(audio.duration);
      }
    };
    const onTime = () => setProgressSec(Math.floor(audio.currentTime || 0));
    const onEnded = () => {
      if (repeatMode === 'one') {
        audio.currentTime = 0;
        void audio.play().catch(() => undefined);
      } else if (repeatMode === 'queue' || shuffle) {
        nextTrack();
      } else {
        setIsPlaying(false);
      }
    };
    audio.addEventListener('loadedmetadata', onMeta);
    audio.addEventListener('durationchange', onMeta);
    audio.addEventListener('timeupdate', onTime);
    audio.addEventListener('ended', onEnded);
    return () => {
      audio.removeEventListener('loadedmetadata', onMeta);
      audio.removeEventListener('durationchange', onMeta);
      audio.removeEventListener('timeupdate', onTime);
      audio.removeEventListener('ended', onEnded);
    };
  }, [currentTrack?.stream_url, isPlaying, muted, volume, repeatMode, shuffle, nextTrack, onToast]);

  // Preview-only fallback ticker (disabled inside Tauri when stream_url is missing).
  useEffect(() => {
    if (tauriBridge.isTauri() || !isPlaying || !currentTrack || currentTrack.stream_url) return;
    const timer = window.setInterval(() => {
      setProgressSec((prev) => {
        if (prev + 1 >= durationSec) {
          if (repeatMode === 'one') return 0;
          if (repeatMode === 'queue' || shuffle) {
            window.setTimeout(nextTrack, 0);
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
    if (audioRef.current && currentTrack?.stream_url) {
      audioRef.current.currentTime = Math.max(0, Math.min(durationSec, sec));
    }
  };

  const cycleRepeat = () => {
    setRepeatMode((prev) => {
      const next = prev === 'off' ? 'queue' : prev === 'queue' ? 'one' : 'off';
      onToast(
        next === 'one'
          ? 'Повтор: один трек'
          : next === 'queue'
            ? 'Повтор: вся очередь'
            : 'Повтор выключен'
      );
      return next;
    });
  };

  const cycleSleepTimer = () => {
    setSleepTimerMin((prev) => {
      const next = prev === 0 ? 15 : prev === 15 ? 30 : prev === 30 ? 60 : 0;
      onToast(next > 0 ? `Таймер сна: ${next} мин` : 'Таймер сна выключен');
      return next;
    });
  };

  const resetWaveFilters = () => {
    setWaveFilters(DEFAULT_WAVE_FILTERS);
    onToast('Фильтры «Моей волны» сброшены');
  };

  return {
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
    waveFilters,
    setVolume,
    setProgressSec: seek,
    setWaveFilters,
    resetWaveFilters,
    playTrack,
    togglePlay: () => {
      if (!currentTrack) return;
      if (!isPlaying && tauriBridge.isTauri() && !currentTrack.stream_url?.trim()) {
        onToast(`У трека «${currentTrack.title}» нет прямой ссылки для воспроизведения`);
        return;
      }
      setIsPlaying((v) => !v);
    },
    stop: () => {
      setIsPlaying(false);
      setProgressSec(0);
      if (audioRef.current) {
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
    cycleRepeat,
    cycleSleepTimer,
    toggleReplayGain: () => setReplayGain((v) => !v),
    toggleCrossfade: () => setCrossfade((v) => !v),
    toggleTvCast: () => {
      setTvCast((v) => {
        onToast(!v ? 'Режим отправки аудио на ТВ включён' : 'Трансляция аудио на ТВ остановлена');
        return !v;
      });
    },
  };
}

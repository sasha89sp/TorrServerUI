import { useEffect, useMemo, useRef, useState } from 'react';
import { modulesExtBridge } from '../api/modulesExtBridge';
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
    }).catch(() => undefined);
    return () => {
      active = false;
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
    () => parseDurationToSec(currentTrack?.duration),
    [currentTrack?.duration]
  );

  const playTrack = (row: MediaRow) => {
    if (currentTrackId === row.id) {
      setIsPlaying((v) => !v);
      return;
    }
    setCurrentTrackId(row.id);
    setProgressSec(0);
    setIsPlaying(true);
  };

  const nextTrack = () => {
    if (musicRows.length === 0) return;
    const idx = musicRows.findIndex((r) => r.id === currentTrack?.id);
    const nextIdx = shuffle
      ? Math.floor(Math.random() * musicRows.length)
      : (idx + 1) % musicRows.length;
    setCurrentTrackId(musicRows[nextIdx].id);
    setProgressSec(0);
    setIsPlaying(true);
  };

  const prevTrack = () => {
    if (musicRows.length === 0) return;
    const idx = musicRows.findIndex((r) => r.id === currentTrack?.id);
    const prevIdx = idx <= 0 ? musicRows.length - 1 : idx - 1;
    setCurrentTrackId(musicRows[prevIdx].id);
    setProgressSec(0);
    setIsPlaying(true);
  };

  // Real HTML5 audio playback when the current track has a direct `stream_url`.
  useEffect(() => {
    const url = currentTrack?.stream_url?.trim() || '';
    if (!url) {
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
    }
    audio.volume = muted ? 0 : Math.max(0, Math.min(1, volume));
    if (isPlaying) {
      void audio.play().catch(() => undefined);
    } else {
      audio.pause();
    }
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
    audio.addEventListener('timeupdate', onTime);
    audio.addEventListener('ended', onEnded);
    return () => {
      audio.removeEventListener('timeupdate', onTime);
      audio.removeEventListener('ended', onEnded);
    };
  }, [currentTrack?.stream_url, isPlaying, muted, volume, repeatMode, shuffle]);

  useEffect(() => {
    if (!isPlaying || !currentTrack || currentTrack.stream_url) return;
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
  }, [isPlaying, currentTrack, durationSec, repeatMode, shuffle, musicRows.length]);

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
    setProgressSec,
    setWaveFilters,
    resetWaveFilters,
    playTrack,
    togglePlay: () => {
      if (!currentTrack) return;
      setIsPlaying((v) => !v);
    },
    stop: () => {
      setIsPlaying(false);
      setProgressSec(0);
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
        onToast(!v ? 'Аудиопоток переключён на Smart TV / DLNA' : 'Трансляция аудио на ТВ остановлена');
        return !v;
      });
    },
  };
}

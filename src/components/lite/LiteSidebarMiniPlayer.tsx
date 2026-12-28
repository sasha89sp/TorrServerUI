import React from 'react';
import { Play, Pause, SkipBack, SkipForward, Square, FileText } from 'lucide-react';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import type { LibreGetAudioController } from '../../hooks/useLibreGetAudioPlayer';
import { LitePoster } from './LitePoster';

interface LiteSidebarMiniPlayerProps {
  humPlayer: HumPlayerController;
  libreAudioPlayer: LibreGetAudioController;
  lyricsOpen: boolean;
  onToggleLyrics: () => void;
  onOpenSourceSection: (target: 'music' | 'clips') => void;
}

export const LiteSidebarMiniPlayer: React.FC<LiteSidebarMiniPlayerProps> = ({
  humPlayer,
  libreAudioPlayer,
  lyricsOpen,
  onToggleLyrics,
  onOpenSourceSection,
}) => {
  const humTrack = humPlayer.currentTrack;
  const clipTrack = libreAudioPlayer.currentTrack;

  const useClip = Boolean(
    clipTrack && (libreAudioPlayer.isPlaying || !humTrack || (!humPlayer.isPlaying && clipTrack))
  );

  if (!humTrack && !clipTrack) return null;

  const title = useClip ? clipTrack!.title : humTrack!.title;
  const subtitle = useClip
    ? (clipTrack!.subtitle || 'Клип · аудио')
    : (humTrack!.artist || (humPlayer.loadingStream ? 'Подготовка…' : 'Hum'));
  const cover = useClip ? clipTrack!.thumb_url : humTrack!.cover_url;
  const isPlaying = useClip ? libreAudioPlayer.isPlaying : humPlayer.isPlaying;
  const progressSec = useClip ? libreAudioPlayer.progressSec : humPlayer.progressSec;
  const durationSec = useClip ? libreAudioPlayer.durationSec : humPlayer.durationSec;
  const pct = durationSec > 0 ? Math.max(0, Math.min(100, (progressSec / durationSec) * 100)) : 0;

  return (
    <div className="lite-side-player" aria-label="Мини-плеер">
      <button
        type="button"
        className="lite-side-player-head"
        onClick={() => onOpenSourceSection(useClip ? 'clips' : 'music')}
        title={useClip ? 'Открыть раздел «Видеоклипы»' : 'Открыть раздел «Музыка»'}
      >
        <LitePoster posterUrl={cover} title={title} kind="audio" size="square" />
        <div className="lite-side-player-meta">
          <strong>{title}</strong>
          <span>{useClip ? `🎧 ${subtitle}` : subtitle}</span>
        </div>
      </button>

      <div className="lite-side-player-bar">
        <div className="lite-side-player-fill" style={{ width: `${pct}%` }} />
      </div>

      <div className="lite-side-player-btns">
        <button
          type="button"
          className="lite-side-ctrl"
          onClick={() => void (useClip ? libreAudioPlayer.prevTrack() : humPlayer.prevTrack())}
          aria-label="Предыдущий"
        >
          <SkipBack size={16} />
        </button>
        <button
          type="button"
          className="lite-side-ctrl main"
          onClick={() => void (useClip ? libreAudioPlayer.togglePlay() : humPlayer.togglePlay())}
          aria-label={isPlaying ? 'Пауза' : 'Играть'}
        >
          {isPlaying ? <Pause size={17} /> : <Play size={17} />}
        </button>
        <button
          type="button"
          className="lite-side-ctrl"
          onClick={() => void (useClip ? libreAudioPlayer.nextTrack() : humPlayer.nextTrack())}
          aria-label="Следующий"
        >
          <SkipForward size={16} />
        </button>
        <button
          type="button"
          className="lite-side-ctrl"
          onClick={() => void (useClip ? libreAudioPlayer.stop() : humPlayer.stop())}
          aria-label="Остановить"
        >
          <Square size={14} />
        </button>
        {!useClip && humTrack && (
          <button
            type="button"
            className={`lite-side-ctrl${lyricsOpen ? ' active' : ''}`}
            onClick={onToggleLyrics}
            title={lyricsOpen ? 'Закрыть текст песни' : 'Показать текст песни'}
            aria-label="Текст песни"
          >
            <FileText size={15} />
          </button>
        )}
      </div>
    </div>
  );
};

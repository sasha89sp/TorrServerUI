import { humBridge } from '../api/humBridge';
import type { MiniAudioProps } from '../components/workspace/SidebarMiniPlayer';
import type { HumPlayerController } from '../hooks/useHumPlayer';
import type { LibreGetAudioController } from '../hooks/useLibreGetAudioPlayer';

export function buildLibreGetMiniAudio(
  libreAudioPlayer: LibreGetAudioController,
  onOpenSource: () => void,
  sourceLabel = 'LibreGet',
  exclusive = false
): MiniAudioProps | null {
  const track = libreAudioPlayer.currentTrack;
  if (!track) return null;
  return {
    title: track.title,
    subtitle: track.subtitle || track.provider || 'Аудио',
    source: sourceLabel,
    coverUrl: track.thumb_url || undefined,
    isPlaying: libreAudioPlayer.isPlaying,
    isResolving: libreAudioPlayer.isResolving,
    progressSec: libreAudioPlayer.progressSec,
    durationSec: libreAudioPlayer.durationSec,
    muted: libreAudioPlayer.muted,
    onTogglePlay: () => {
      if (exclusive && !libreAudioPlayer.isPlaying) {
        window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'libreget' } }));
      }
      void libreAudioPlayer.togglePlay();
    },
    onStop: () => void libreAudioPlayer.stop(),
    onPrev: () => void libreAudioPlayer.prevTrack(),
    onNext: () => void libreAudioPlayer.nextTrack(),
    onSeek: (sec) => void libreAudioPlayer.seekTo(sec),
    onToggleMute: () => libreAudioPlayer.toggleMute(),
    onOpenSource,
  };
}

export function buildHumMiniAudio(
  humPlayer: HumPlayerController,
  onOpenSource: () => void,
  onToast: (msg: string) => void,
  options?: {
    sourceLabel?: string;
    exclusive?: boolean;
    lyricsOpen?: boolean;
    onToggleLyrics?: () => void;
  }
): MiniAudioProps | null {
  const tr = humPlayer.currentTrack;
  if (!tr) return null;
  return {
    title: tr.title,
    subtitle: tr.artist,
    source: options?.sourceLabel ?? 'Hum',
    coverUrl: tr.cover_url || undefined,
    isPlaying: humPlayer.isPlaying,
    isResolving: humPlayer.loadingStream,
    progressSec: humPlayer.progressSec,
    durationSec: humPlayer.durationSec,
    muted: humPlayer.muted,
    liked: Boolean(tr.liked),
    lyricsOpen: options?.lyricsOpen,
    onTogglePlay: () => {
      if (options?.exclusive && !humPlayer.isPlaying) {
        window.dispatchEvent(new CustomEvent('asrx:audio-exclusive', { detail: { owner: 'hum' } }));
      }
      void humPlayer.togglePlay();
    },
    onStop: () => void humPlayer.stop(),
    onPrev: () => void humPlayer.prevTrack(),
    onNext: () => void humPlayer.nextTrack(),
    onSeek: (sec) => void humPlayer.seekTo(sec),
    onToggleMute: () => humPlayer.toggleMute(),
    onToggleLike: () => {
      void humBridge
        .toggleLike(tr)
        .then((nextLiked) => humPlayer.syncTrackLikedFlag(tr.video_id, nextLiked))
        .catch((err) => onToast(err instanceof Error ? err.message : String(err)));
    },
    onToggleLyrics: options?.onToggleLyrics,
    onOpenSource,
  };
}

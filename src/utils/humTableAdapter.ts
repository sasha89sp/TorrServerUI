import { formatHumTime } from '../hooks/useHumPlayer';
import type { MediaRow } from '../types/argus';
import type { HumTrack } from '../types/hum';

export interface HumRowAdapterOptions {
  queueMode?: boolean;
  currentTrackId?: string;
  currentIndex?: number;
  isPlaying?: boolean;
  durationSec?: number;
}

export function humRowKey(track: HumTrack, idx: number, queueMode: boolean): string {
  return queueMode ? `hum-q-${track.video_id}-${idx}` : `hum-${track.video_id}-${idx}`;
}

export function humTrackToMediaRow(
  track: HumTrack,
  idx: number,
  opts: HumRowAdapterOptions = {}
): MediaRow {
  const queueMode = Boolean(opts.queueMode);
  const isCurrent =
    opts.currentTrackId === track.video_id &&
    (!queueMode || idx === opts.currentIndex);
  const isPlayingThis = isCurrent && Boolean(opts.isPlaying);
  const displayDuration =
    isCurrent &&
    (opts.durationSec ?? 0) > 0 &&
    (!track.duration || track.duration === '—')
      ? formatHumTime(opts.durationSec ?? 0)
      : track.duration || '—';

  const descParts = [
    track.album ? `Альбом: ${track.album}` : '',
    track.artist ? `Исполнитель: ${track.artist}` : '',
    'YouTube Music · Hum Audio',
  ].filter(Boolean);

  return {
    id: humRowKey(track, idx, queueMode),
    title: track.title,
    year: 0,
    type: 'Трек',
    raw_name: `${track.artist || 'Unknown'} - ${track.title}`,
    studio: track.album || 'YouTube Music',
    tracker: 'Hum',
    playlist: track.album || '',
    quality: 'OPUS',
    hdr: '—',
    kp: null,
    imdb: null,
    seeds: 0,
    leechers: 0,
    peers: 0,
    size_gb: 0,
    downloaded_gb: 0,
    speed_dl_mb: 0,
    speed_ul_mb: 0,
    progress: isCurrent ? 100 : 0,
    ratio: 0,
    eta: '—',
    status: isPlayingThis ? 'Играет' : isCurrent ? 'Пауза' : 'Онлайн',
    date_ts: 0,
    in_lib: Boolean(track.liked),
    watched: false,
    resume: '—',
    opens: 0,
    artist: track.artist || '—',
    album: track.album || '—',
    format: 'OPUS',
    bitrate: 160,
    duration: displayDuration,
    source: 'hum',
    liked: Boolean(track.liked),
    offline_state: 'online',
    poster_tint: '34, 211, 238',
    poster_code: 'HUM',
    poster_url: track.cover_url || undefined,
    topic_url: track.video_id,
    infohash: track.video_id,
    note: track.album_id ? `album:${track.album_id}` : '',
    files: [],
    description: descParts.join(' · '),
  };
}

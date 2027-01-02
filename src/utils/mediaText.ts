import type { MediaRow } from '../types/argus';

export const DEFAULT_EXPANDED_POSTER_PX = 145;
export const DEFAULT_EXPANDED_HEADER_SCALE_PCT = 100;
export const DEFAULT_EXPANDED_ICON_SCALE_PCT = 100;

export function clampExpandedPosterPx(v?: number): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) return DEFAULT_EXPANDED_POSTER_PX;
  return Math.max(100, Math.min(240, Math.round(v)));
}

export function clampExpandedHeaderScalePct(v?: number): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) return DEFAULT_EXPANDED_HEADER_SCALE_PCT;
  return Math.max(80, Math.min(130, Math.round(v)));
}

export function clampExpandedIconScalePct(v?: number): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) return DEFAULT_EXPANDED_ICON_SCALE_PCT;
  return Math.max(80, Math.min(200, Math.round(v)));
}

export function isRawOrPlaceholderDesc(d?: string | null): boolean {
  const raw = (d || '').trim();
  if (!raw) return true;
  return (
    /^источник:/i.test(raw) ||
    /^загружено напрямую из/i.test(raw) ||
    /описание пока не загружено/i.test(raw) ||
    /ещё не добавлена в MatriX/i.test(raw) ||
    /^rutracker \(https?:\/\//i.test(raw)
  );
}

export function cleanMediaDescription(
  row: Pick<MediaRow, 'description' | 'tracker' | 'year' | 'studio'>
): { text: string; isPlaceholder: boolean } {
  const raw = (row.description || '').trim();
  if (isRawOrPlaceholderDesc(raw)) {
    const parts: string[] = [];
    if (row.tracker && row.tracker !== '—') parts.push(row.tracker);
    if (row.year > 1900) parts.push(String(row.year));
    if (row.studio && row.studio !== '—' && !/^rutor$/i.test(row.studio)) parts.push(row.studio);
    if (parts.length > 0) {
      return { text: `${parts.join(' · ')} — описание пока не загружено.`, isPlaceholder: true };
    }
    return { text: 'Описание пока не загружено.', isPlaceholder: true };
  }
  return { text: raw, isPlaceholder: false };
}

export function formatMediaFooterLine(row: MediaRow): string {
  const parts: string[] = [];
  if (row.type && row.type !== 'Файл') parts.push(row.type);
  const qual = [row.quality, row.hdr && row.hdr !== 'SDR' && row.hdr !== '—' ? row.hdr : '']
    .map((x) => (x || '').trim())
    .filter((x) => x && x !== '—' && x !== '-');
  if (qual.length > 0) parts.push(`Качество: ${qual.join(', ')}`);
  if (row.studio && row.studio !== '—' && !/^rutor$/i.test(row.studio)) parts.push(row.studio);
  if (row.tracker && row.tracker !== '—') parts.push(row.tracker);
  return parts.join(' · ');
}

export interface CoverClickActionMeta {
  actionId: 'act_play' | 'act_trailer' | 'act_download';
  kind: 'audio' | 'video' | 'trailer' | 'download';
  iconKind: 'play' | 'pause' | 'trailer' | 'download';
  tooltip: string;
  overlayLabel: string;
}

const NON_MEDIA_TORRENT_TYPES = new Set<string>(['Софт', 'Игра', 'Книга', 'Файл']);

export function isNonMediaTorrentRow(
  row: Pick<MediaRow, 'type'>
): boolean {
  return NON_MEDIA_TORRENT_TYPES.has(String(row.type || ''));
}

export function resolveCoverClickAction(
  row: Pick<MediaRow, 'id' | 'type' | 'source'>,
  rowPlayState: 'playing' | 'paused' | 'idle' = 'idle'
): CoverClickActionMeta {
  const isPlaying = rowPlayState === 'playing';
  const isAudio =
    row.type === 'Трек' ||
    row.type === 'Альбом' ||
    row.source === 'libreget_audio' ||
    row.source === 'hum' ||
    row.id.startsWith('hum-') ||
    row.id.startsWith('lga-');
  if (isAudio) {
    return {
      actionId: 'act_play',
      kind: 'audio',
      iconKind: isPlaying ? 'pause' : 'play',
      tooltip: isPlaying ? 'Пауза' : 'Слушать',
      overlayLabel: isPlaying ? 'Пауза' : 'Слушать',
    };
  }
  const isVideoClip =
    row.source === 'libreget_video' ||
    row.id.startsWith('lgv-') ||
    row.id.startsWith('lg-clip-');
  if (isVideoClip) {
    return {
      actionId: 'act_play',
      kind: 'video',
      iconKind: isPlaying ? 'pause' : 'play',
      tooltip: isPlaying ? 'Пауза' : 'Смотреть клип',
      overlayLabel: isPlaying ? 'Пауза' : 'Клип',
    };
  }
  if (isNonMediaTorrentRow(row)) {
    return {
      actionId: 'act_download',
      kind: 'download',
      iconKind: 'download',
      tooltip: 'Скачать (rqbit)',
      overlayLabel: 'Скачать',
    };
  }
  return {
    actionId: 'act_trailer',
    kind: 'trailer',
    iconKind: 'trailer',
    tooltip: 'Смотреть трейлер',
    overlayLabel: 'Трейлер',
  };
}


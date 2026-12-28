import type { MediaRow } from '../../types/argus';

export function fmtSize(sizeGb: number): string {
  if (!Number.isFinite(sizeGb) || sizeGb <= 0) return '—';
  return sizeGb < 1 ? `${Math.round(sizeGb * 1024)} МБ` : `${sizeGb.toFixed(1)} ГБ`;
}

export function qualityScore(row: MediaRow): number {
  const s = `${row.quality || ''} ${row.hdr || ''} ${row.raw_name || ''}`.toUpperCase();
  if (s.includes('2160') || s.includes('4K')) return 40 + (s.includes('HDR') || s.includes('DV') ? 5 : 0);
  if (s.includes('1080')) return 20;
  if (s.includes('720')) return 10;
  return 0;
}

export function qualityTooltip(row: MediaRow): string {
  const s = `${row.quality || ''} ${row.hdr || ''}`.toUpperCase();
  if (s.includes('2160') || s.includes('4K')) return 'Очень чёткое изображение (4K Ultra HD)';
  if (s.includes('1080')) return 'Хорошее чёткое изображение (Full HD)';
  if (s.includes('720')) return 'Обычное изображение (HD)';
  return 'Качество видео';
}

export function ratingScore(row: MediaRow): number {
  return row.kp && row.kp > 0 ? row.kp : row.imdb && row.imdb > 0 ? row.imdb : 0;
}

export function formatQuality(row: MediaRow): string {
  return (
    [row.quality, row.hdr && row.hdr !== 'SDR' ? row.hdr : '']
      .map((x) => (x || '').trim())
      .filter((x) => x && x !== '—' && x !== '-')
      .join(' ') || '—'
  );
}

export function getEpisodeFiles(row: MediaRow): string[] {
  const files = (row.files || []).filter(Boolean);
  const video = files.filter((f) => /\.(mkv|mp4|avi|mov|m4v|webm|ts)$/i.test(f));
  return video.length > 0 ? video : files;
}

export function speedLabel(seeds: number): { cls: 'fast' | 'medium' | 'low'; text: string } {
  if (seeds >= 50) return { cls: 'fast', text: 'Быстро' };
  if (seeds >= 10) return { cls: 'medium', text: 'Средне' };
  return { cls: 'low', text: 'Медленно' };
}

export function formatLiteDescription(row: MediaRow): string {
  const raw = (row.description || '').trim();
  if (!raw || /^источник:/i.test(raw) || /^загружено напрямую из/i.test(raw)) {
    const parts: string[] = [];
    if (row.tracker && row.tracker !== '—') parts.push(row.tracker);
    if (row.year > 1900) parts.push(String(row.year));
    if (row.studio && row.studio !== '—' && !/^rutor$/i.test(row.studio)) parts.push(row.studio);
    if (parts.length > 0) {
      return `${parts.join(' · ')} — описание пока не загружено.`;
    }
    return 'Описание пока не загружено.';
  }
  return raw;
}

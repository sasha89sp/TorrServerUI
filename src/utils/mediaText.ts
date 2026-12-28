import type { MediaRow } from '../types/argus';

export const DEFAULT_EXPANDED_POSTER_PX = 145;
export const DEFAULT_EXPANDED_HEADER_SCALE_PCT = 100;

export function clampExpandedPosterPx(v?: number): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) return DEFAULT_EXPANDED_POSTER_PX;
  return Math.max(100, Math.min(240, Math.round(v)));
}

export function clampExpandedHeaderScalePct(v?: number): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) return DEFAULT_EXPANDED_HEADER_SCALE_PCT;
  return Math.max(80, Math.min(130, Math.round(v)));
}

export function cleanMediaDescription(
  row: Pick<MediaRow, 'description' | 'tracker' | 'year' | 'studio'>
): { text: string; isPlaceholder: boolean } {
  const raw = (row.description || '').trim();
  if (!raw || /^источник:/i.test(raw) || /^загружено напрямую из/i.test(raw)) {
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

import type { MediaRow } from '../types/argus';

export function getEpisodeFiles(row: MediaRow): string[] {
  const files = (row.files || []).filter(Boolean);
  const video = files.filter((f) => /\.(mkv|mp4|avi|mov|m4v|webm|ts)$/i.test(f));
  return video.length > 0 ? video : files;
}

export function cleanEpisodeLabel(raw: string, idx: number): string {
  const base = raw.split(/[\\/]/).pop() || raw;
  const sxe = base.match(/s(\d{1,2})\s*e(\d{1,3})/i);
  if (sxe) return `Сезон ${Number(sxe[1])} · Серия ${Number(sxe[2])}`;
  const ep = base.match(/(?:ep\.?|сери[яи])\s*(\d{1,3})/i);
  if (ep) return `Серия ${Number(ep[1])}`;
  return `Серия ${idx + 1}`;
}

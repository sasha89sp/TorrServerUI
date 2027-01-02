import type { MediaRow } from '../types/argus';

export interface EpisodeItem {
  /** 1-based index inside the original unfiltered `row.files` array (for MatriX / LAN / DLNA). */
  rawIdx: number;
  fileName: string;
  season: number;
  episode: number;
  /** Human label for lists/drawers, e.g. `Сезон 1 · Серия 3`. */
  label: string;
  /** Compact chip label, e.g. `С1·Е3` or `Е3`. */
  shortLabel: string;
}

const VIDEO_EXT_RE = /\.(mkv|mp4|avi|mov|m4v|webm|ts|m2ts|wmv|mpg|mpeg)$/i;
const SERIES_TITLE_RE =
  /(?:\(\s*сериал\s*\)|\bмини[- ]?сериал\b|\bсериал\b|\[\s*\d{1,2}\s*[xх×]\s*\d{1,3}(?:\s*-\s*\d{1,3})?(?:\s*(?:из|iz)\s*\d{1,3})?\s*\]|\[\s*\d{1,2}(?:-\d{1,2})?\s*сезон|\[\s*s\d{1,2}\s*\]|\b\d{1,2}\s*сезон\b|\bсезон\s*\d{1,2}\b|\bseason\s*\d{1,2}\b|\bs\d{1,2}\s*e\d{1,3}\b|(?:^|[\s._\-[/])s0?\d{1,2}(?:[\s._\-/\]]|$)|\b\d{1,2}\s*[xх×]\s*\d{1,3}(?:\s*-\s*\d{1,3})?(?:\s*(?:из|iz)\s*\d{1,3})?\b|\bep\.?\s*\d{1,3}\b|\bсери[яий]\s*\d{1,3}|\b\d{1,3}\s*-\s*\d{1,3}\s*(?:из|iz)\s*\d{1,3}\b|\bвсе\s*серии\b)/i;

export function parseSeasonEpisode(raw: string, fallbackIdx: number): { season: number; episode: number } {
  const base = raw.split(/[\\/]/).pop() || raw;
  const sxe = base.match(/(?:^|[\s._\-[])s(\d{1,2})\s*e(\d{1,3})(?:[\s._\-/\]]|$)/i);
  if (sxe) {
    return { season: Math.max(1, Number(sxe[1])), episode: Math.max(1, Number(sxe[2])) };
  }
  const nxm = base.match(/(?:^|[\s._\-[])(\d{1,2})\s*[xх×]\s*(\d{1,3})(?:[\s._\-/\]]|$)/i);
  if (nxm) {
    return { season: Math.max(1, Number(nxm[1])), episode: Math.max(1, Number(nxm[2])) };
  }
  const folderSeason = raw.match(/(?:season|сезон)\s*(\d{1,2})|s(\d{1,2})[\\/]/i);
  const season = folderSeason ? Math.max(1, Number(folderSeason[1] || folderSeason[2] || 1)) : 1;
  const ep = base.match(/(?:ep\.?|сери[яи]|e)\s*(\d{1,3})(?:[\s._\-/\]]|$)/i);
  if (ep) {
    return { season, episode: Math.max(1, Number(ep[1])) };
  }
  const numOnly = base.match(/(?:^|[\s._\-[])(\d{1,2})(?:[\s._\-/\]]|$)/);
  if (numOnly && Number(numOnly[1]) > 0 && Number(numOnly[1]) <= 99) {
    return { season, episode: Number(numOnly[1]) };
  }
  return { season, episode: fallbackIdx + 1 };
}

export function cleanEpisodeLabel(raw: string, idx: number): string {
  const base = raw.split(/[\\/]/).pop() || raw;
  const sxe = base.match(/s(\d{1,2})\s*e(\d{1,3})/i);
  if (sxe) return `Сезон ${Number(sxe[1])} · Серия ${Number(sxe[2])}`;
  const nxm = base.match(/(\d{1,2})\s*[xх×]\s*(\d{1,3})/i);
  if (nxm) return `Сезон ${Number(nxm[1])} · Серия ${Number(nxm[2])}`;
  const ep = base.match(/(?:ep\.?|сери[яи])\s*(\d{1,3})/i);
  if (ep) return `Серия ${Number(ep[1])}`;
  return `Серия ${idx + 1}`;
}

export function formatShortEpisodeLabel(season: number, episode: number, multiSeason: boolean): string {
  return multiSeason ? `С${season}·Е${episode}` : `С${episode}`;
}

/**
 * Extracts video files preserving their exact 1-based `rawIdx` inside `row.files`,
 * so `.srt`/`.nfo`/`.jpg` entries never shift episode playback or DLNA casting.
 */
export function getEpisodeItems(row: MediaRow): EpisodeItem[] {
  const rawFiles = row.files || [];
  const indexed = rawFiles
    .map((fileName, i) => ({ fileName: (fileName || '').trim(), rawIdx: i + 1 }))
    .filter((x) => Boolean(x.fileName));
  const videoOnly = indexed.filter((x) => VIDEO_EXT_RE.test(x.fileName));
  const nonSampleVideo = videoOnly.filter((x) => {
    const base = x.fileName.split(/[\\/]/).pop() || x.fileName;
    return !/^sample(?:[\s._-]|$)|\bsample\.(?:mkv|mp4|avi|mov|m4v|webm|ts|m2ts|wmv|mpg|mpeg)$/i.test(base);
  });
  const chosen = nonSampleVideo.length > 0 ? nonSampleVideo : videoOnly.length > 0 ? videoOnly : indexed;

  const parsed = chosen.map((item, pos) => {
    const { season, episode } = parseSeasonEpisode(item.fileName, pos);
    return { ...item, season, episode, pos };
  });
  const seasonsSet = new Set(parsed.map((p) => p.season));
  const multiSeason = seasonsSet.size > 1;

  return parsed.map((p) => {
    const base = p.fileName.split(/[\\/]/).pop() || p.fileName;
    const hasExplicitTag =
      /s\d{1,2}\s*e\d{1,3}|\d{1,2}\s*[xх×]\s*\d{1,3}|(?:ep\.?|сери[яи])\s*\d{1,3}/i.test(base);
    const label = hasExplicitTag
      ? multiSeason
        ? `Сезон ${p.season} · Серия ${p.episode}`
        : `Серия ${p.episode}`
      : `Серия ${p.pos + 1}`;
    const shortLabel = multiSeason
      ? `С${p.season}·Е${p.episode}`
      : `С${hasExplicitTag ? p.episode : p.pos + 1}`;
    return {
      rawIdx: p.rawIdx,
      fileName: p.fileName,
      season: p.season,
      episode: hasExplicitTag ? p.episode : p.pos + 1,
      label,
      shortLabel,
    };
  });
}

export function getEpisodeFiles(row: MediaRow): string[] {
  return getEpisodeItems(row).map((e) => e.fileName);
}

export function isLikelySeriesTitle(rawTitle: string): boolean {
  const t = (rawTitle || '').trim();
  if (!t) return false;
  return SERIES_TITLE_RE.test(t);
}

export function isLikelySeriesRow(row: MediaRow): boolean {
  if (row.type === 'Трек' || row.type === 'Альбом' || row.type === 'Плейлист' || row.type === 'Игра') {
    return false;
  }
  if (row.type === 'Сериал') return true;
  if (getEpisodeItems(row).length > 1) return true;
  return (
    isLikelySeriesTitle(row.raw_name || '') ||
    isLikelySeriesTitle(row.title || '') ||
    isLikelySeriesTitle(row.topic_url || '')
  );
}

/**
 * Tries to infer the last saved episode `rawIdx` (1-based) from `row.resume` text
 * or an explicit `savedEpisodeIdx` stored in SQLite state.
 */
export function parseSavedEpisodeRawIdx(
  resumeText: string | undefined | null,
  episodes: EpisodeItem[],
  savedIdx?: number | null
): number | null {
  if (episodes.length === 0) return null;
  if (savedIdx && savedIdx >= 1) {
    const exact = episodes.find((e) => e.rawIdx === savedIdx);
    if (exact) return exact.rawIdx;
  }
  const rt = (resumeText || '').trim();
  if (!rt || rt === '—') return null;

  const sxe = rt.match(/(?:s|с|сезон\s*)(\d{1,2})\s*(?:e|е|·\s*е|сери[яи]\s*|\s+)(\d{1,3})/i);
  if (sxe) {
    const s = Number(sxe[1]);
    const ep = Number(sxe[2]);
    const match = episodes.find((e) => e.season === s && e.episode === ep);
    if (match) return match.rawIdx;
  }
  const epOnly = rt.match(/(?:сери[яи]|ep\.?|с|е)\s*(\d{1,3})\b/i);
  if (epOnly) {
    const n = Number(epOnly[1]);
    const matchByEp = episodes.find((e) => e.episode === n);
    if (matchByEp) return matchByEp.rawIdx;
    const matchByPos = episodes[n - 1];
    if (matchByPos) return matchByPos.rawIdx;
  }
  return null;
}

export function formatMediaClock(secsRaw: number): string {
  const s = Math.max(0, Math.floor(secsRaw));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`
    : `${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
}

export interface PlayCellSummary {
  isSeries: boolean;
  hasResume: boolean;
  /** Compact inline label for Play button pill/subline, e.g. `42:15`, `С2 · 14:20`, `12 сер.`, or empty string. */
  compactLabel: string;
  /** Full resume text for tooltip, e.g. `С2 · 14:20 (3/12)`. */
  fullLabel: string;
  episodeCount: number;
}

export function getPlayCellSummary(
  row: MediaRow,
  savedPosSecs?: number | null,
  savedEpisodeIdx?: number | null
): PlayCellSummary {
  const eps = getEpisodeItems(row);
  const isSeries = isLikelySeriesRow(row) || eps.length > 1;
  const rawResume = (row.resume || '').trim();
  const cleanResume = rawResume && rawResume !== '—' && rawResume !== '00:00' ? rawResume : '';
  const hasPosSecs = typeof savedPosSecs === 'number' && savedPosSecs >= 5;
  const hasResume = hasPosSecs || Boolean(cleanResume);

  let compactLabel = '';
  let fullLabel = cleanResume;

  if (cleanResume) {
    // Strip trailing `(3/12)` progress suffix inside tight cell pill; keep full in tooltip.
    compactLabel = cleanResume.replace(/\s*\(\d+\/\d+\)\s*$/, '').trim();
  } else if (hasPosSecs && savedPosSecs) {
    const clock = formatMediaClock(savedPosSecs);
    if (isSeries) {
      const matched =
        savedEpisodeIdx && savedEpisodeIdx >= 1
          ? eps.find((e) => e.rawIdx === savedEpisodeIdx)
          : undefined;
      const epTag = matched?.shortLabel || (savedEpisodeIdx && savedEpisodeIdx >= 1 ? `С${savedEpisodeIdx}` : '');
      compactLabel = epTag ? `${epTag} · ${clock}` : clock;
    } else {
      compactLabel = clock;
    }
    fullLabel = compactLabel;
  } else if (isSeries) {
    compactLabel = eps.length > 1 ? `${eps.length} сер.` : 'Серии';
    fullLabel = eps.length > 1 ? `Выбрать серию (${eps.length})` : 'Выбрать серию';
  }

  return {
    isSeries,
    hasResume,
    compactLabel,
    fullLabel,
    episodeCount: eps.length,
  };
}


import type { MediaRow } from '../types/argus';
import type { TopReleaseProfile } from '../types/modules234';
import { isNonMediaTorrentRow } from './mediaText';

export interface PickedReleaseResult {
  picked: MediaRow | null;
  score: number;
  reason: string;
  candidatesCount: number;
}

const DISC_IMAGE_RE = /\b(bdmv|dvd5|dvd9|dvd-r|iso|disc\s*image|full\s*disc|blu-ray\s*disc)\b/i;
const CAM_RE = /\b(camrip|cam|ts\b|hdcam|telecine|telesync|screener|workprint|tc\b)\b/i;
const RU_AUDIO_RE = /\b(dub|дубляж|лицензия|mvo|rus|рус|многоголос|профессиональн)\b/i;
const HEVC_RE = /\b(hevc|x265|h\.?265|10[\s-]?bit|hdr10\+?|dolby\s*vision|dv\b)\b/i;
const H264_RE = /\b(h\.?264|x264|avc)\b/i;
const AUDIO_COMPAT_RE = /\b(ac3|aac|mp3|stereo)\b/i;
const AUDIO_HEAVY_RE = /\b(dts-?hd|truehd|atmos|eac3|e-ac-3|ddp)\b/i;

function scoreCandidate(row: MediaRow, profile: TopReleaseProfile): number {
  const hay = `${row.title} ${row.quality || ''} ${row.studio || ''}`;
  const seeds = Math.max(0, Number(row.seeds) || 0);
  const sizeGb = Number(row.size_gb) || 0;
  const is4k = /2160p|4k|uhd/i.test(hay);
  const is1080 = /1080p|fhd|full\s*hd/i.test(hay);
  const is720 = /720p/i.test(hay);
  const isRemux = /\bremux\b/i.test(hay);

  let score = Math.min(48, Math.log2(seeds + 1) * 7.2);

  if (CAM_RE.test(hay)) score -= 55;
  if (RU_AUDIO_RE.test(hay)) score += 9;
  if (/web-?dl|bdrip|brrip|bluray/i.test(hay)) score += 4;
  if (sizeGb > 0 && sizeGb < 0.45 && row.type !== 'Сериал') score -= 18;

  switch (profile) {
    case 'light_6gb': {
      if (sizeGb > 0 && sizeGb <= 6) score += 22;
      else if (sizeGb > 6 && sizeGb <= 10) score -= 4;
      else if (sizeGb > 10) score -= 30;
      if (is1080 || is720) score += 10;
      if (is4k || isRemux) score -= 24;
      break;
    }
    case 'hd_1080p': {
      if (is1080) score += 28;
      else if (is720) score += 6;
      else if (is4k) score -= 10;
      if (isRemux) score -= 10;
      if (sizeGb >= 1.5 && sizeGb <= 14) score += 8;
      else if (sizeGb > 25) score -= 14;
      break;
    }
    case 'max_4k': {
      if (is4k) score += 34;
      else if (is1080) score += 8;
      if (/hdr|dv\b|dolby/i.test(hay)) score += 8;
      if (isRemux) score += 6;
      break;
    }
    case 'tv_compat': {
      if (H264_RE.test(hay)) score += 22;
      if (HEVC_RE.test(hay)) score -= 22;
      if (AUDIO_COMPAT_RE.test(hay)) score += 10;
      if (AUDIO_HEAVY_RE.test(hay)) score -= 14;
      if (/\.avi\b|\bdivx\b|\bxvid\b/i.test(hay)) score -= 16;
      if (is1080) score += 12;
      if (is4k) score -= 12;
      if (sizeGb > 0 && sizeGb <= 12) score += 8;
      break;
    }
    case 'auto':
    default: {
      if (is1080) score += 18;
      else if (is4k && !isRemux) score += 12;
      else if (is720) score += 5;
      if (sizeGb >= 1.2 && sizeGb <= 18) score += 10;
      else if (sizeGb > 35) score -= 18;
      else if (sizeGb > 18) score -= 6;
      if (isRemux && sizeGb > 35) score -= 12;
      break;
    }
  }

  return score;
}

export function pickBestRelease(
  rows: MediaRow[],
  profile: TopReleaseProfile = 'auto'
): PickedReleaseResult {
  const valid = rows.filter((r) => {
    if (!r || !r.infohash || !/^[0-9a-f]{32,40}$/i.test(r.infohash.trim())) return false;
    if (isNonMediaTorrentRow(r)) return false;
    const hay = `${r.title} ${r.quality || ''}`;
    if (DISC_IMAGE_RE.test(hay)) return false;
    return (Number(r.seeds) || 0) > 0;
  });

  const pool =
    valid.length > 0
      ? valid
      : rows.filter(
          (r) =>
            r &&
            Boolean(r.infohash) &&
            /^[0-9a-f]{32,40}$/i.test(r.infohash.trim()) &&
            !isNonMediaTorrentRow(r) &&
            !DISC_IMAGE_RE.test(`${r.title} ${r.quality || ''}`)
        );

  if (pool.length === 0) {
    return { picked: null, score: 0, reason: 'Нет подходящих живых раздач', candidatesCount: 0 };
  }

  let best = pool[0];
  let bestScore = scoreCandidate(best, profile);
  for (let i = 1; i < pool.length; i += 1) {
    const s = scoreCandidate(pool[i], profile);
    if (s > bestScore) {
      best = pool[i];
      bestScore = s;
    }
  }

  const parts: string[] = [];
  if (best.quality) parts.push(best.quality);
  if (best.size_gb > 0) parts.push(`${best.size_gb.toFixed(1)} ГБ`);
  if (best.seeds > 0) parts.push(`${best.seeds} сидов`);
  parts.push(`профиль: ${profile}`);

  return {
    picked: best,
    score: Math.round(bestScore * 10) / 10,
    reason: parts.join(' · '),
    candidatesCount: pool.length,
  };
}

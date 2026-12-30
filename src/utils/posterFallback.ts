import { logUiAction } from './activityLogger';

const MAX_POSTER_ERR_LOGS = 40;
const MAX_FAILED_CACHE = 400;
let posterErrLogged = 0;
const failedPosterUrls = new Set<string>();

/**
 * Builds an ordered list of poster URLs to try in WebView2:
 * primary -> Kinopoisk alternate size -> Stremio Metahub by tt-ID -> local backend proxy/cache.
 * Skips URLs that already failed during this session so virtual scroll remounts don't re-timeout.
 */
export function buildPosterCandidates(
  primaryUrl?: string | null,
  imdbId?: string | null,
  localProxyBase?: string | null
): string[] {
  const out: string[] = [];
  const push = (u?: string | null) => {
    const t = (u || '').trim();
    if (!t || (!t.startsWith('http://') && !t.startsWith('https://'))) return;
    if (failedPosterUrls.has(t) || out.includes(t)) return;
    out.push(t);
  };

  const primary = (primaryUrl || '').trim();
  const tt = (imdbId || '').trim();
  const validTt = /^tt\d{6,}$/i.test(tt) ? tt : '';

  const base = (localProxyBase || '').trim().replace(/\/+$/, '');
  const lowPrimary = primary.toLowerCase();
  const proxyFirst = Boolean(
    base &&
      (lowPrimary.includes('image.tmdb.org') ||
        lowPrimary.includes('m.media-amazon.com') ||
        lowPrimary.includes('media-imdb.com'))
  );
  const proxyUrl =
    base && (primary || validTt)
      ? (() => {
          const qp = new URLSearchParams();
          if (primary) qp.set('url', primary);
          if (validTt) qp.set('imdb', validTt);
          return `${base}/api/poster-proxy?${qp.toString()}`;
        })()
      : '';

  if (proxyFirst && proxyUrl) {
    push(proxyUrl);
  }
  push(primary);
  if (primary.includes('i.ytimg.com/vi/') && /hq720_custom_\d+\.jpg/i.test(primary)) {
    push(primary.replace(/hq720_custom_\d+\.jpg/i, 'hqdefault.jpg'));
    push(primary.replace(/hq720_custom_\d+\.jpg/i, 'mqdefault.jpg'));
  }
  if (primary.includes('st.kp.yandex.net/images/film_iphone/iphone360_')) {
    push(primary.replace('/film_iphone/iphone360_', '/film_big/'));
  } else if (primary.includes('st.kp.yandex.net/images/film_big/')) {
    push(primary.replace('/film_big/', '/film_iphone/iphone360_'));
  }
  if (validTt) {
    push(`https://images.metahub.space/poster/medium/${validTt}/img`);
  }
  if (!proxyFirst && proxyUrl) {
    push(proxyUrl);
  }

  return out;
}

export function logPosterLoadFailure(url: string, title?: string): void {
  if (url && failedPosterUrls.size < MAX_FAILED_CACHE) {
    failedPosterUrls.add(url.trim());
  }
  if (posterErrLogged >= MAX_POSTER_ERR_LOGS) return;
  posterErrLogged += 1;
  logUiAction(
    'Метаданные',
    'warn',
    'Ошибка загрузки постера',
    title ? `Не загрузился постер для «${title.slice(0, 48)}»` : 'Не загрузился постер',
    {
      source: 'PosterThumb',
      details: url.slice(0, 180),
    }
  );
}

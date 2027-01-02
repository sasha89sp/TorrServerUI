export type SmartInputKind =
  | 'magnet'
  | 'infohash'
  | 'torrent_url'
  | 'direct_media'
  | 'web_video'
  | 'text';

export interface SmartInputMatch {
  kind: SmartInputKind;
  raw: string;
  normalized: string;
  badgeLabel: string;
  badgeTone: 'accent' | 'emerald' | 'amber' | 'default';
  canPlayDirect: boolean;
  canSendToTv: boolean;
  downloadLabel: string;
}

const WEB_VIDEO_HOST_RE =
  /(^|\.)(youtube\.com|youtu\.be|rutube\.ru|vkvideo\.ru|vk\.com|vimeo\.com|soundcloud\.com|bandcamp\.com|twitch\.tv|dailymotion\.com|tiktok\.com|instagram\.com)$/i;

const DIRECT_MEDIA_EXT_RE = /\.(mp4|mkv|webm|mov|avi|m4v|ts|m3u8|mp3|flac|aac|ogg|opus|wav)(\?.*)?$/i;
const TORRENT_EXT_RE = /\.torrent(\?.*)?$/i;

export function classifySmartInput(rawInput: string): SmartInputMatch {
  const raw = rawInput.trim();
  if (!raw) {
    return {
      kind: 'text',
      raw: '',
      normalized: '',
      badgeLabel: '',
      badgeTone: 'default',
      canPlayDirect: false,
      canSendToTv: false,
      downloadLabel: 'Скачать',
    };
  }

  if (/^magnet:\?/i.test(raw) && /urn:btih:/i.test(raw)) {
    return {
      kind: 'magnet',
      raw,
      normalized: raw,
      badgeLabel: 'Magnet',
      badgeTone: 'accent',
      canPlayDirect: true,
      canSendToTv: true,
      downloadLabel: 'Скачать',
    };
  }

  if (/^[0-9a-f]{40}$/i.test(raw) || /^[A-Z2-7]{32}$/i.test(raw)) {
    return {
      kind: 'infohash',
      raw,
      normalized: `magnet:?xt=urn:btih:${raw}`,
      badgeLabel: 'Hash',
      badgeTone: 'accent',
      canPlayDirect: true,
      canSendToTv: true,
      downloadLabel: 'Скачать',
    };
  }

  if (/^https?:\/\//i.test(raw) && !/\s/.test(raw)) {
    try {
      const parsed = new URL(raw);
      const pathAndQuery = `${parsed.pathname}${parsed.search}`;
      if (TORRENT_EXT_RE.test(pathAndQuery)) {
        return {
          kind: 'torrent_url',
          raw,
          normalized: raw,
          badgeLabel: '.torrent',
          badgeTone: 'accent',
          canPlayDirect: true,
          canSendToTv: true,
          downloadLabel: 'Скачать',
        };
      }
      if (DIRECT_MEDIA_EXT_RE.test(pathAndQuery)) {
        return {
          kind: 'direct_media',
          raw,
          normalized: raw,
          badgeLabel: 'Видео URL',
          badgeTone: 'emerald',
          canPlayDirect: true,
          canSendToTv: true,
          downloadLabel: 'В LibreGet',
        };
      }
      if (WEB_VIDEO_HOST_RE.test(parsed.hostname)) {
        const hostLow = parsed.hostname.toLowerCase();
        const badgeLabel = hostLow.includes('youtube') || hostLow.includes('youtu.be')
          ? 'YouTube'
          : hostLow.includes('rutube')
            ? 'RuTube'
            : hostLow.includes('vk')
              ? 'VK Видео'
              : hostLow.includes('soundcloud')
                ? 'SoundCloud'
                : 'Видео URL';
        return {
          kind: 'web_video',
          raw,
          normalized: raw,
          badgeLabel,
          badgeTone: 'amber',
          canPlayDirect: false,
          canSendToTv: false,
          downloadLabel: 'В LibreGet',
        };
      }
    } catch {
      // Fall through to plain text search.
    }
  }

  return {
    kind: 'text',
    raw,
    normalized: raw,
    badgeLabel: '',
    badgeTone: 'default',
    canPlayDirect: false,
    canSendToTv: false,
    downloadLabel: 'Скачать',
  };
}

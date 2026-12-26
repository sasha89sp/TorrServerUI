import type { TabId } from '../types/argus';

export interface NavTreeGroup {
  id: string;
  title: string;
  tag: string;
  ids: TabId[];
}

export interface NavItemTooltipMeta {
  summary: string;
  links: string[];
}

export const NAV_TREE_GROUPS: NavTreeGroup[] = [
  {
    id: 'video',
    title: 'Видео и торренты',
    tag: 'MatriX · LAN',
    ids: ['search_and_top', 'releases', 'offline_downloads'],
  },
  {
    id: 'audio',
    title: 'Аудио и медиа',
    tag: 'Плееры · AWG',
    ids: ['my_wave', 'hum', 'libreget'],
  },
  {
    id: 'social',
    title: 'Сеть и архив',
    tag: 'SQLite · P2P',
    ids: ['community', 'history', 'trash'],
  },
  {
    id: 'control',
    title: 'Управление',
    tag: 'Система',
    ids: ['settings'],
  },
];

export const NAV_ITEM_META: Partial<Record<string, NavItemTooltipMeta>> = {
  search_and_top: {
    summary:
      'Единый поиск по видео, музыке и торрентам (RuTor, RuTracker, JacRed, Hitmotop, Deezer, Audius) с Топ-24 и фильтрами.',
    links: ['Фильмы (Lampa TV Matrix)', 'Торренты (RQBit Matrix)', 'Музыка (Торренты...)'],
  },
  releases: {
    summary:
      'Библиотека торрентов MatriX с кэшем SQLite, постерами, оценками КП/IMDb, стримингом на Smart TV (DLNA) и Lampa LAN (:8091).',
    links: ['MatriX', 'Lampa LAN', 'История и Избранное'],
  },
  offline_downloads: {
    summary:
      'Офлайн-загрузки на диск через встроенный rqbit (или aria2c) с прогрессом, раздачей, проверкой файлов и отдачей в DLNA.',
    links: ['rqbit', 'aria2c', 'Lampa LAN / DLNA'],
  },
  my_wave: {
    summary:
      'Умный музыкальный поток и локальная фонотека с фильтрами по жанру, языку, настроению и «Балансу». Общая пауза с Hum и LibreGet.',
    links: ['Hum', 'LibreGet', 'Загрузки (Музыка)'],
  },
  hum: {
    summary:
      'Клиент YouTube Music: подборки, альбомы, бесконечное радио, синхронизированные тексты LRCLIB и выбор движка WebAudio / mpv.',
    links: ['Музыка (Торренты...)', 'AWG / Tor', 'LRCLIB'],
  },
  libreget: {
    summary:
      'Загрузчик видео, аудио и галерей с 1800+ сайтов (yt-dlp / gallery-dl / ffmpeg). Режимы Аудио (живая очередь) и Видео, мост (:18765).',
    links: ['Встроенный браузер', 'yt-dlp / ffmpeg', 'Lampa / DLNA'],
  },
  community: {
    summary:
      'Децентрализованный чат и обмен файлами на базе iroh QUIC, iroh-gossip, ChaCha20/Ed25519 (E2E), SQLite WAL и BLAKE3/zstd (asrx-p2p :17890).',
    links: ['asrx-p2p', 'Фильмы (Lampa TV Matrix)', 'Торренты (RQBit Matrix)'],
  },
  history: {
    summary:
      'История просмотров (DLNA, mpv, Lampa) с сохранённой позицией, автоотметкой ≥90%, лайками и избранными элементами из SQLite.',
    links: ['Фильмы (Lampa TV Matrix)', 'Музыка (Торренты...)', 'SQLite WAL'],
  },
  trash: {
    summary:
      'Корзина удалённых раздач и записей с безопасным восстановлением в 1 клик или полной очисткой.',
    links: ['Фильмы (Lampa TV Matrix)', 'Торренты (RQBit Matrix)', 'SQLite WAL'],
  },
  settings: {
    summary:
      '16 разделов настроек: Sidecar Hub (11 движков), VPN/Tor (amnezia-box), MatriX, WebDAV, Уведомления, Диагностика и Реальный монитор (F9).',
    links: ['Все модули и движки', 'WebDAV', 'F9 / Логи'],
  },
};

export const NAV_TREE_STORAGE_KEY = 'asrx.nav_tree_mode';

export function loadNavTreeMode(): boolean {
  try {
    const raw = localStorage.getItem(NAV_TREE_STORAGE_KEY);
    if (raw === '0' || raw === 'false') return false;
  } catch {
    // ignore storage errors
  }
  return true; // Default ON per user request
}

export function saveNavTreeMode(enabled: boolean): void {
  try {
    localStorage.setItem(NAV_TREE_STORAGE_KEY, enabled ? '1' : '0');
  } catch {
    // ignore storage errors
  }
  window.dispatchEvent(new CustomEvent('asrx:nav-tree-mode', { detail: enabled }));
}

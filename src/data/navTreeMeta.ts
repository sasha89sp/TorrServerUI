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
    ids: ['releases', 'offline_downloads'],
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
    links: ['Фильмы', 'Оффлайн загрузки', 'Музыка'],
  },
  releases: {
    summary:
      'Фильмы и сериалы (Lampa TV · TorrServer MatriX): онлайн-стриминг без ожидания скачивания, плейлисты в SQLite, встроенный поиск RuTor/JacRed, топ-подборки, постеры и оценки КП/IMDb, вывод на Smart TV (DLNA) и Lampa LAN (:8091).',
    links: ['MatriX', 'Lampa LAN (:8091)', 'DLNA', 'Топ и подборки'],
  },
  offline_downloads: {
    summary:
      'Оффлайн загрузки на диск (rqbit · MatriX): постоянное скачивание торрентов на диск, выбор отдельных файлов и серий, контроль скорости, раздача, проверка целостности и просмотр без интернета или через DLNA.',
    links: ['rqbit', 'MatriX', 'Выбор файлов', 'DLNA'],
  },
  my_wave: {
    summary:
      'Музыка (торренты и локальная фонотека): поиск и воспроизведение альбомов и сборников (FLAC / MP3), личные плейлисты, «Моя волна» с фильтрами по жанру, языку и настроению. Общая пауза с «Музыка (hum)» и «Видеоклипы».',
    links: ['Торренты (FLAC/MP3)', 'Плейлисты', 'Моя волна'],
  },
  hum: {
    summary:
      'Музыка · hum (онлайн-стриминг YouTube Music): мгновенное прослушивание треков, альбомов, чартов и бесконечного радио без скачивания, синхронизированные тексты LRCLIB и выбор движка WebAudio / mpv.',
    links: ['YouTube Music', 'Чарты и радио', 'LRCLIB', 'AWG / Tor'],
  },
  libreget: {
    summary:
      'Видеоклипы и медиа (yt-dlp · gallery-dl · ffmpeg): поиск, просмотр и сохранение клипов, видео, аудио и галерей с 1800+ сайтов. Переключатель Аудио/Видео, офлайн-коллекция и мост браузера (:18765).',
    links: ['yt-dlp / ffmpeg', '1800+ сайтов', 'Мост :18765', 'Офлайн-коллекция'],
  },
  community: {
    summary:
      'Децентрализованный чат и обмен файлами на базе iroh QUIC, iroh-gossip, ChaCha20/Ed25519 (E2E), SQLite WAL и BLAKE3/zstd (asrx-p2p :17890).',
    links: ['asrx-p2p', 'Фильмы', 'Оффлайн загрузки'],
  },
  history: {
    summary:
      'Общая история просмотров и прослушиваний (DLNA, mpv, Lampa) с сохранённой позицией, автоотметкой ≥90% и быстрым переходом к раздачам. Избранное (★) теперь отдельное внутри каждой вкладки.',
    links: ['Фильмы', 'Музыка', 'SQLite WAL'],
  },
  trash: {
    summary:
      'Корзина удалённых раздач и записей с безопасным восстановлением в 1 клик или полной очисткой.',
    links: ['Фильмы', 'Оффлайн загрузки', 'SQLite WAL'],
  },
  settings: {
    summary:
      '16 разделов настроек: Sidecar Hub (10 движков), VPN/Tor (amnezia-box), MatriX, WebDAV, Уведомления, Диагностика и Реальный монитор (F9).',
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

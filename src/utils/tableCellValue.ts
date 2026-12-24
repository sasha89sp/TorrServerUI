import type { MediaRow } from '../types/argus';
import type { DateFormatKindV2, SortKey } from '../types/tableV2';
import { formatGb } from '../data/summaryRegistry';

const MONTHS_RU = ['янв', 'фев', 'мар', 'апр', 'май', 'июн', 'июл', 'авг', 'сен', 'окт', 'ноя', 'дек'];

export function normalizeTsMs(tsRaw: number): number {
  if (!tsRaw || !Number.isFinite(tsRaw) || tsRaw <= 0) return 0;
  // Backends send Unix ms (`>= 1e11`), while legacy mock/Slint entries may send Unix seconds.
  return tsRaw > 10_000_000_000 ? tsRaw : tsRaw * 1000;
}

export function formatDateV2(tsRaw: number, fmt: DateFormatKindV2): string {
  const ms = normalizeTsMs(tsRaw);
  if (!ms) return '—';
  const d = new Date(ms);
  if (Number.isNaN(d.getTime()) || d.getFullYear() < 1990 || d.getFullYear() > 2100) return '—';
  if (fmt === 'relative') {
    const diffHours = Math.round((Date.now() - d.getTime()) / 3_600_000);
    if (diffHours < 1) return 'только что';
    if (diffHours < 24) return `${diffHours} ч назад`;
    const diffDays = Math.round(diffHours / 24);
    if (diffDays === 1) return 'вчера';
    if (diffDays < 30) return `${diffDays} д назад`;
    return `${Math.round(diffDays / 30)} мес назад`;
  }
  const dd = String(d.getDate()).padStart(2, '0');
  const yy = String(d.getFullYear()).slice(-2);
  if (fmt === 'dd_mon_yy') {
    return `${dd} ${MONTHS_RU[d.getMonth()]} ${yy}`;
  }
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  return `${dd}.${mm}.${yy}`;
}

export function getCellRawValue(row: MediaRow, rowIdx: number, colId: string, dateFmt: DateFormatKindV2): string | number | boolean {
  switch (colId) {
    case 'position':
    case 'queue_pos': return rowIdx + 1;
    case 'title': return row.title;
    case 'media_type': return row.type;
    case 'status': return row.status;
    case 'pause_reason': return row.status === 'Пауза' ? 'Ручная' : '—';
    case 'file_state': return row.progress >= 100 ? 'На диске' : row.progress > 0 ? 'Частично' : 'Поток';
    case 'date':
    case 'published_at':
    case 'added_at':
    case 'updated_at':
    case 'file_modified':
    case 'last_played':
      return formatDateV2(row.date_ts, dateFmt);
    case 'finished_at': return row.progress >= 100 ? formatDateV2(row.date_ts, dateFmt) : '—';
    case 'duration': return row.duration || (row.type === 'Сериал' ? '48:00' : '2:18:00');
    case 'time_left': return row.eta || '—';
    case 'playlist': return row.playlist || '—';
    case 'user_tags': return row.hdr !== '—' ? row.hdr : '—';
    case 'my_rating': return row.kp ? Math.round(row.kp / 2) : 0;
    case 'note': return row.note || '—';
    case 'raw_filename': return row.raw_name;
    case 'file_ext': {
      const m = row.raw_name.match(/\.([a-z0-9]+)$/i);
      return m ? m[1].toUpperCase() : '—';
    }
    case 'edition': return row.studio || '—';
    case 'has_cover': return true;
    case 'duplicate_flag': return '—';
    case 'integrity': return row.progress >= 100 ? 'OK' : 'Ожидание';
    case 'webdav_sync': return row.in_lib ? 'Синхр.' : '—';
    case 'devices': return 'ПК, ТВ';
    case 'error_message': return '—';
    case 'release': return row.studio || '—';
    case 'orig_title': return row.raw_name.split('.')[0] || row.title;
    case 'director': return row.artist || '—';
    case 'year': return row.year || 0;
    case 'country': return row.type === 'Трек' ? '—' : 'США';
    case 'genre': return row.type === 'Трек' ? 'Электроника' : 'Фантастика';
    case 'age_rating': return row.type === 'Трек' ? '—' : '16+';
    case 'season_episodes': return row.type === 'Сериал' ? 'S02E01–E08' : '—';
    case 'audio_tracks': return row.type === 'Трек' ? 'Stereo' : 'RU 5.1, EN';
    case 'subtitles': return row.type === 'Трек' ? '—' : 'RU, EN';
    case 'quality': return row.quality || '—';
    case 'hdr_profile': return row.hdr || '—';
    case 'video_codec': return row.quality === '2160p' ? 'HEVC' : row.type === 'Трек' ? '—' : 'H.264';
    case 'video_bitrate': return row.quality === '2160p' ? 24.5 : row.type === 'Трек' ? 0 : 8.2;
    case 'kp': return row.kp ?? -1;
    case 'imdb': return row.imdb ?? -1;
    case 'library': return row.in_lib;
    case 'watched': return row.watched;
    case 'resume_pos': return row.resume || '—';
    case 'launch_count': return row.opens;
    case 'rec': return row.kp && row.kp >= 8.3 ? 'Топ' : '—';
    case 'files_count': return row.files.length;
    case 'description': return row.description;
    case 'artist': return row.artist || '—';
    case 'album': return row.album || '—';
    case 'track_no': return row.type === 'Трек' ? `${rowIdx + 1}` : '—';
    case 'audio_codec': return row.format || (row.type === 'Трек' ? 'MP3' : 'AC3');
    case 'audio_bitrate': return row.bitrate || (row.type === 'Трек' ? 320 : 640);
    case 'sample_rate': return row.format === 'FLAC' ? '48 kHz / 24b' : '44.1 kHz';
    case 'audio_source': return row.source || row.tracker;
    case 'replay_gain': return row.rgain || '—';
    case 'bpm': return row.type === 'Трек' ? 112 + (rowIdx * 9) % 34 : 0;
    case 'music_key': return row.type === 'Трек' ? 'Am' : '—';
    case 'mood': return row.type === 'Трек' ? 'Вечер' : '—';
    case 'reaction': return row.liked ? 'Лайк' : '—';
    case 'play_count': return row.opens;
    case 'audio_cache': return row.offline_state === 'offline' ? 'Офлайн' : row.offline_state === 'cached' ? 'В кэше' : 'Онлайн';
    case 'has_lyrics': return row.type === 'Трек';
    case 'curator': return 'Редакция';
    case 'tracker': return row.tracker;
    case 'tracker_cat': return row.type === 'Сериал' ? 'Сериалы' : row.type === 'Трек' ? 'Музыка' : 'Кино';
    case 'uploader': return row.studio;
    case 'seeds': return row.seeds;
    case 'leechers': return row.leechers;
    case 'peers': return `${row.seeds}/${row.leechers}`;
    case 'p2p_active_peers': return row.peers;
    case 'completed_count': return row.seeds * 4 + row.opens * 3;
    case 'availability': return row.seeds > 0 ? 100 : row.progress;
    case 'speed_dl': return row.speed_dl_mb;
    case 'speed_ul': return row.speed_ul_mb;
    case 'size': return formatGb(row.size_gb);
    case 'downloaded_bytes': return formatGb(row.downloaded_gb);
    case 'dl_of_size': return `${formatGb(row.downloaded_gb)} / ${formatGb(row.size_gb)}`;
    case 'uploaded_total': return formatGb(row.downloaded_gb * row.ratio);
    case 'uploaded_session': return formatGb(row.speed_ul_mb * 0.12);
    case 'remaining_bytes': return formatGb(Math.max(0, row.size_gb - row.downloaded_gb));
    case 'progress': return row.progress;
    case 'eta': return row.eta;
    case 'ratio': return row.ratio;
    case 'engine': return row.offline_state === 'offline' ? 'librqbit' : row.status === 'Загрузка' ? 'aria2c' : 'MatriX';
    case 'ram': return row.status === 'Загрузка' ? '128 MB' : row.in_lib ? '32 MB' : '0 MB';
    case 'priority': return row.speed_dl_mb > 0 ? 'Высокий' : 'Обычный';
    case 'hash_status': return 'OK';
    case 'seed_limit': return '1.00';
    case 'activity_time': return `${row.opens * 18}м`;
    case 'announce_status': return row.seeds > 0 ? 'OK (3)' : '—';
    case 'privacy_mode': return row.has_p2p ? 'DHT+PEX' : 'Public';
    case 'lan_url': return `http://192.168.1.24:8091/play/${row.infohash.slice(0, 8)}`;
    case 'infohash': return row.infohash.slice(0, 10);
    case 'magnet_url': return `magnet:?xt=urn:btih:${row.infohash}`;
    case 'disk_path': return `UserData/Downloads/${row.raw_name}`;
    default: return '—';
  }
}

function parseDurationSeconds(val: string | undefined): number {
  if (!val || val === '—') return 0;
  const parts = val.trim().split(':').map((p) => Number(p));
  if (parts.some((n) => !Number.isFinite(n))) return 0;
  if (parts.length === 3) return parts[0] * 3600 + parts[1] * 60 + parts[2];
  if (parts.length === 2) return parts[0] * 60 + parts[1];
  return parts[0] || 0;
}

function qualityRank(raw: string | undefined): number {
  const q = (raw || '').trim().toLowerCase();
  if (!q || q === '—') return 0;
  if (q.includes('2160') || q.includes('4k')) return 5;
  if (q.includes('1080')) return 4;
  if (q.includes('flac')) return 4;
  if (q.includes('720')) return 3;
  if (q.includes('mp3')) return 2;
  if (q.includes('hd')) return 1;
  return 0;
}

const ZERO_IS_MISSING_COLS = new Set([
  'new', 'date', 'added_at', 'published_at', 'updated_at', 'file_modified',
  'last_played', 'finished_at', 'year', 'my_rating', 'quality', 'audio_bitrate',
  'video_bitrate', 'duration',
]);

function isMissingSortVal(val: number | string, colId: string): boolean {
  if (typeof val === 'number') {
    if (!Number.isFinite(val)) return true;
    if ((colId === 'kp' || colId === 'imdb') && val <= 0) return true;
    if (ZERO_IS_MISSING_COLS.has(colId) && val <= 0) return true;
    return false;
  }
  const s = val.trim();
  return !s || s === '—' || s === '-';
}

export function getSortKeyValue(row: MediaRow, rowIdx: number, colId: string): number | string {
  switch (colId) {
    case 'name':
    case 'title': return row.title.toLowerCase();
    case 'position':
    case 'queue_pos': return rowIdx;
    case 'size': return Number.isFinite(row.size_gb) ? row.size_gb : 0;
    case 'remaining_bytes': return Math.max(0, (row.size_gb || 0) - (row.downloaded_gb || 0));
    case 'downloaded_bytes':
    case 'dl_of_size': return row.downloaded_gb || 0;
    case 'uploaded_total': return (row.downloaded_gb || 0) * (row.ratio || 0);
    case 'uploaded_session': return (row.speed_ul_mb || 0) * 0.12;
    case 'new':
    case 'date':
    case 'added_at':
    case 'published_at':
    case 'updated_at':
    case 'file_modified':
    case 'last_played': return normalizeTsMs(row.date_ts);
    case 'finished_at': return row.progress >= 100 ? normalizeTsMs(row.date_ts) : 0;
    case 'quality': return qualityRank(row.quality);
    case 'duration': return parseDurationSeconds(row.duration || (row.type === 'Сериал' ? '48:00' : '2:18:00'));
    case 'seeds': return row.seeds || 0;
    case 'leechers': return row.leechers || 0;
    case 'peers': return (row.seeds || 0) * 1_000_000 + (row.leechers || 0);
    case 'p2p_active_peers': return row.peers || 0;
    case 'completed_count': return (row.seeds || 0) * 4 + (row.opens || 0) * 3;
    case 'availability': return row.seeds > 0 ? 100 : (row.progress || 0);
    case 'kp': return row.kp != null && Number.isFinite(row.kp) ? row.kp : -1;
    case 'imdb': return row.imdb != null && Number.isFinite(row.imdb) ? row.imdb : -1;
    case 'my_rating': return row.kp ? Math.round(row.kp / 2) : 0;
    case 'video_bitrate': return row.quality === '2160p' ? 24.5 : row.type === 'Трек' ? 0 : 8.2;
    case 'files_count': return row.files.length;
    case 'bpm': return row.type === 'Трек' ? 112 + (rowIdx * 9) % 34 : 0;
    case 'speed_dl': return row.speed_dl_mb || 0;
    case 'speed_ul': return row.speed_ul_mb || 0;
    case 'progress': return row.progress || 0;
    case 'ratio': return row.ratio || 0;
    case 'year': return row.year || 0;
    case 'launch_count':
    case 'play_count': return row.opens || 0;
    case 'audio_bitrate': return row.bitrate || 0;
    case 'library': return row.in_lib ? 1 : 0;
    case 'watched': return row.watched ? 1 : 0;
    case 'has_cover': return 1;
    case 'has_lyrics': return row.type === 'Трек' ? 1 : 0;
    case 'ram': return row.status === 'Загрузка' ? 128 : row.in_lib ? 32 : 0;
    default:
      return String(getCellRawValue(row, rowIdx, colId, 'dd.mm.yy')).toLowerCase();
  }
}

export function sortMediaRows(rows: MediaRow[], sortStack: SortKey[]): MediaRow[] {
  if (!sortStack.length) return rows;
  const indexed = rows.map((row, idx) => ({ row, idx }));
  indexed.sort((a, b) => {
    for (const key of sortStack) {
      const av = getSortKeyValue(a.row, a.idx, key.colId);
      const bv = getSortKeyValue(b.row, b.idx, key.colId);
      const aMiss = isMissingSortVal(av, key.colId);
      const bMiss = isMissingSortVal(bv, key.colId);
      if (aMiss !== bMiss) return aMiss ? 1 : -1;
      if (aMiss && bMiss) continue;
      let cmp = 0;
      if (typeof av === 'number' && typeof bv === 'number') {
        cmp = av - bv;
      } else {
        cmp = String(av).localeCompare(String(bv), 'ru', { numeric: true, sensitivity: 'base' });
      }
      if (cmp !== 0) return key.desc ? -cmp : cmp;
    }
    return a.idx - b.idx;
  });
  return indexed.map((item) => item.row);
}

export function getHeatmapClass(colId: string, row: MediaRow, enabled: boolean): string {
  if (!enabled) return '';
  if (colId === 'seeds' && row.seeds >= 200) return 'hm-amber';
  if (colId === 'size' && row.size_gb >= 8) return 'hm-violet';
  if (colId === 'kp' && row.kp != null && row.kp >= 8.0) return 'hm-amber';
  if (colId === 'imdb' && row.imdb != null && row.imdb >= 8.0) return 'hm-cyan';
  if (colId === 'audio_codec' && row.format === 'FLAC') return 'hm-teal';
  if (colId === 'audio_codec' && row.format === 'MP3' && (row.bitrate || 0) <= 128) return 'hm-dim';
  if (colId === 'ratio' && row.ratio >= 1) return 'hm-emerald';
  if ((colId === 'speed_dl' && row.speed_dl_mb > 0) || (colId === 'speed_ul' && row.speed_ul_mb > 0)) return 'hm-emerald';
  return '';
}

export function generateStressRows(baseRows: MediaRow[], targetCount: number): MediaRow[] {
  if (baseRows.length === 0) return [];
  const out: MediaRow[] = [];
  for (let i = 0; i < targetCount; i++) {
    const src = baseRows[i % baseRows.length];
    if (i < baseRows.length) {
      out.push(src);
      continue;
    }
    const batch = Math.floor(i / baseRows.length);
    out.push({
      ...src,
      id: `${src.id}-v${i}`,
      title: `${src.title} #${batch + 1}`,
      seeds: Math.max(0, src.seeds + ((i * 37) % 180) - 60),
      leechers: Math.max(0, src.leechers + ((i * 13) % 40) - 10),
      size_gb: Number((src.size_gb * (0.75 + ((i * 17) % 60) / 100)).toFixed(2)),
      progress: src.progress === 100 ? 100 : (src.progress + i * 7) % 100,
      date_ts: src.date_ts - i * 3600,
      infohash: `${src.infohash.slice(0, 6)}${i.toString(16).padStart(4, '0')}`,
    });
  }
  return out;
}

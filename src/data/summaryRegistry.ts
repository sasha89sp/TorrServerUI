import type { MediaRow } from '../types/argus';
import type { SummaryDisplayChip, SummaryMetricSpec } from '../types/tableV2';

export const SUMMARY_METRICS: SummaryMetricSpec[] = [
  { index: 1, key: 'records', label: 'Записей', defaultEnabled: true },
  { index: 2, key: 'volume', label: 'Объём', defaultEnabled: true },
  { index: 3, key: 'max_seeds', label: 'Макс. сидов', defaultEnabled: true },
  { index: 4, key: 'speed_dl_ul', label: 'Скорость ↓/↑', defaultEnabled: true },
  { index: 5, key: 'selected', label: 'Выбрано', defaultEnabled: true },
  { index: 6, key: 'total_duration', label: 'Общая длительность', defaultEnabled: false },
  { index: 7, key: 'type_breakdown', label: 'Разбивка по типам', defaultEnabled: false },
  { index: 8, key: 'downloaded_remaining', label: 'Скачано / Осталось', defaultEnabled: false },
  { index: 9, key: 'remaining_vs_disk', label: 'Осталось vs свободно', defaultEnabled: true },
  { index: 10, key: 'avg_progress', label: 'Средний прогресс %', defaultEnabled: false },
  { index: 11, key: 'uploaded_total', label: 'Отдано всего', defaultEnabled: false },
  { index: 12, key: 'total_ratio', label: 'Общее Ratio', defaultEnabled: false },
  { index: 13, key: 'total_leechers', label: 'Всего личей', defaultEnabled: false },
  { index: 14, key: 'total_peers', label: 'Всего пиров', defaultEnabled: false },
  { index: 15, key: 'avg_seeds', label: 'Средние сиды', defaultEnabled: false },
  { index: 16, key: 'ram_cache_sum', label: 'Сумма кэша RAM', defaultEnabled: true },
  { index: 17, key: 'active_tasks', label: 'Активные задачи', defaultEnabled: false },
  { index: 18, key: 'errors', label: 'Ошибки', defaultEnabled: true },
  { index: 19, key: 'watched_played', label: 'Просмотрено / Прослушано', defaultEnabled: false },
  { index: 20, key: 'in_library', label: 'В библиотеке', defaultEnabled: false },
  { index: 21, key: 'avg_ratings', label: 'Средний КП / IMDb', defaultEnabled: false },
  { index: 22, key: 'avg_bitrate_codecs', label: 'Средний битрейт и FLAC/MP3', defaultEnabled: false },
  { index: 23, key: 'total_launches', label: 'Всего запусков', defaultEnabled: false },
  { index: 24, key: 'free_disk', label: 'Свободно на диске', defaultEnabled: true },
  { index: 25, key: 'eco_mode', label: 'Режим Эко', defaultEnabled: false },
  { index: 26, key: 'active_engine_proxy', label: 'Активный движок / прокси', defaultEnabled: false },
];

export function formatGb(gb: number): string {
  if (gb >= 1000) return `${(gb / 1000).toFixed(2)} ТБ`;
  if (gb >= 1) return `${gb.toFixed(1)} ГБ`;
  return `${Math.round(gb * 1024)} МБ`;
}

function parseDurSecs(dur?: string): number {
  if (!dur) return 0;
  const parts = dur.split(':').map((p) => Number(p) || 0);
  if (parts.length === 2) return parts[0] * 60 + parts[1];
  if (parts.length === 3) return parts[0] * 3600 + parts[1] * 60 + parts[2];
  return 0;
}

function formatHmsShort(totalSecs: number): string {
  const h = Math.floor(totalSecs / 3600);
  const m = Math.floor((totalSecs % 3600) / 60);
  if (h > 0) return `${h}ч ${String(m).padStart(2, '0')}м`;
  return `${m}м ${String(totalSecs % 60).padStart(2, '0')}с`;
}

export interface SummaryContext {
  rows: MediaRow[];
  selectedIds: Set<string>;
  freeDiskGb: number;
  ecoMode: boolean;
  engineProxyLabel: string;
  ramCacheMb: number;
}

export function computeSummaryChips(
  ctx: SummaryContext,
  enabledKeys: string[]
): SummaryDisplayChip[] {
  const { rows, selectedIds, freeDiskGb, ecoMode, engineProxyLabel, ramCacheMb } = ctx;
  const enabledSet = new Set(enabledKeys);

  let totalGb = 0;
  let dlGb = 0;
  let remGb = 0;
  let maxSeeds = 0;
  let sumSeeds = 0;
  let sumLeech = 0;
  let sumPeers = 0;
  let sumDlMb = 0;
  let sumUlMb = 0;
  let sumProg = 0;
  let upGb = 0;
  let active = 0;
  let errors = 0;
  let watched = 0;
  let watchedGb = 0;
  let inLib = 0;
  let kpSum = 0;
  let kpCnt = 0;
  let imdbSum = 0;
  let imdbCnt = 0;
  let brSum = 0;
  let brCnt = 0;
  let flacCnt = 0;
  let mp3Cnt = 0;
  let launches = 0;
  let durSecs = 0;
  let selGb = 0;
  const types = new Map<string, number>();

  for (const r of rows) {
    totalGb += r.size_gb;
    dlGb += r.downloaded_gb;
    remGb += Math.max(0, r.size_gb - r.downloaded_gb);
    maxSeeds = Math.max(maxSeeds, r.seeds);
    sumSeeds += r.seeds;
    sumLeech += r.leechers;
    sumPeers += r.peers;
    sumDlMb += r.speed_dl_mb;
    sumUlMb += r.speed_ul_mb;
    sumProg += r.progress;
    upGb += r.downloaded_gb * r.ratio;
    if (r.speed_dl_mb > 0 || r.status === 'Загрузка') active++;
    if (r.status.toLowerCase().includes('ошиб')) errors++;
    if (r.watched) { watched++; watchedGb += r.size_gb; }
    if (r.in_lib) inLib++;
    if (r.kp != null) { kpSum += r.kp; kpCnt++; }
    if (r.imdb != null) { imdbSum += r.imdb; imdbCnt++; }
    if (r.bitrate) { brSum += r.bitrate; brCnt++; }
    if (r.format === 'FLAC') flacCnt++;
    if (r.format === 'MP3') mp3Cnt++;
    launches += r.opens;
    durSecs += r.duration ? parseDurSecs(r.duration) : r.type === 'Фильм' ? 7200 : r.type === 'Сериал' ? 14400 : 0;
    types.set(r.type, (types.get(r.type) || 0) + 1);
    if (selectedIds.has(r.id)) selGb += r.size_gb;
  }

  const out: SummaryDisplayChip[] = [];
  for (const spec of SUMMARY_METRICS) {
    if (!enabledSet.has(spec.key)) continue;
    let value = '—';
    let semantic: SummaryDisplayChip['semantic'] = 0;

    switch (spec.key) {
      case 'records':
        value = String(rows.length);
        break;
      case 'volume':
        value = formatGb(totalGb);
        break;
      case 'max_seeds':
        value = String(maxSeeds);
        semantic = maxSeeds > 0 ? 3 : 0;
        break;
      case 'speed_dl_ul':
        value = `↓ ${sumDlMb.toFixed(1)} / ↑ ${sumUlMb.toFixed(1)} МБ/с`;
        semantic = sumDlMb > 0 || sumUlMb > 0 ? 1 : 0;
        break;
      case 'selected':
        if (selectedIds.size === 0) continue;
        value = `${selectedIds.size} · ${formatGb(selGb)}`;
        semantic = 2;
        break;
      case 'total_duration':
        value = formatHmsShort(durSecs);
        break;
      case 'type_breakdown':
        value = types.size === 0 ? '—' : Array.from(types.entries()).map(([k, v]) => `${k}:${v}`).join(' ');
        break;
      case 'downloaded_remaining':
        value = `${formatGb(dlGb)} / ${formatGb(remGb)}`;
        break;
      case 'remaining_vs_disk': {
        if (remGb <= 0.05 || freeDiskGb <= 0) continue;
        const warn = remGb > freeDiskGb;
        value = `${formatGb(remGb)} / ${formatGb(freeDiskGb)} ${warn ? 'Мало места!' : 'ок'}`;
        semantic = warn ? 5 : 1;
        break;
      }
      case 'avg_progress':
        value = `${rows.length ? Math.round(sumProg / rows.length) : 0}%`;
        semantic = 2;
        break;
      case 'uploaded_total':
        value = formatGb(upGb);
        break;
      case 'total_ratio': {
        const ratio = dlGb > 0 ? upGb / dlGb : 0;
        value = `R ${ratio.toFixed(2)}`;
        semantic = ratio >= 1 ? 1 : 3;
        break;
      }
      case 'total_leechers':
        value = String(sumLeech);
        break;
      case 'total_peers':
        value = String(sumPeers);
        break;
      case 'avg_seeds':
        value = (rows.length ? sumSeeds / rows.length : 0).toFixed(1);
        break;
      case 'ram_cache_sum':
        value = `${Math.round(ramCacheMb)} МБ`;
        break;
      case 'active_tasks':
        value = String(active);
        semantic = active > 0 ? 2 : 0;
        break;
      case 'errors':
        if (errors === 0) continue;
        value = String(errors);
        semantic = 5;
        break;
      case 'watched_played':
        value = `${watched} · ${formatGb(watchedGb)}`;
        break;
      case 'in_library':
        value = String(inLib);
        semantic = 1;
        break;
      case 'avg_ratings':
        value = `${kpCnt ? (kpSum / kpCnt).toFixed(1) : '—'} / ${imdbCnt ? (imdbSum / imdbCnt).toFixed(1) : '—'}`;
        semantic = 3;
        break;
      case 'avg_bitrate_codecs':
        value = `${brCnt ? Math.round(brSum / brCnt) : 0} kbps · FLAC:${flacCnt} MP3:${mp3Cnt}`;
        semantic = 2;
        break;
      case 'total_launches':
        value = String(launches);
        break;
      case 'free_disk':
        value = formatGb(freeDiskGb);
        break;
      case 'eco_mode':
        value = ecoMode ? 'Вкл' : 'Выкл';
        semantic = ecoMode ? 1 : 0;
        break;
      case 'active_engine_proxy':
        value = engineProxyLabel || '—';
        break;
      default:
        continue;
    }

    out.push({ key: spec.key, label: spec.label, value, semantic });
  }
  return out;
}

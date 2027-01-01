import React, { useEffect, useState } from 'react';
import { metadataBridge } from '../../api/metadataBridge';
import {
  DEFAULT_METADATA_SETTINGS,
  type MetadataCacheStats,
  type MetadataProbeResult,
  type MetadataSettingsConfig,
  type SearchPreviewScope,
  type SelectedFetchPolicy,
} from '../../types/metadata';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface MetadataSettingsPanelProps {
  onToast: (msg: string) => void;
}

const SCOPE_OPTIONS: { value: SearchPreviewScope; label: string }[] = [
  { value: 'all_matching', label: 'Все совпадения (по названию)' },
  { value: 'selected_only', label: 'Только выделенная раздача' },
  { value: 'entire_query', label: 'Весь поисковый запрос (автофон)' },
];

type BoolKey = {
  [K in keyof MetadataSettingsConfig]: MetadataSettingsConfig[K] extends boolean ? K : never;
}[keyof MetadataSettingsConfig];

const PROVIDER_ITEMS: { key: BoolKey; title: string; subtitle: string; icon: string }[] = [
  { key: 'enable_tracker_html', title: 'HTML раздачи (RuTor / RuTracker)', subtitle: 'Парсинг страницы раздачи, оценок и ID КП/IMDb (через AWG/Tor при блокировке)', icon: 'globe' },
  { key: 'enable_kp_xml_rating', title: 'Кинопоиск XML без ключа', subtitle: 'Открытые оценки КП и IMDb по kp_id (rating.kinopoisk.ru)', icon: 'activity' },
  { key: 'enable_imdb', title: 'IMDb (Suggest + открытый JSON-LD)', subtitle: 'Поиск tt-ID, оценка IMDb со страницы фильма и Stremio Cinemeta', icon: 'star' },
  { key: 'enable_ruwiki', title: 'RuWikipedia / Wikidata', subtitle: 'Поиск ID КП/IMDb (P2603/P345) и описания русских фильмов/сериалов', icon: 'search' },
  { key: 'enable_itunes', title: 'Apple / iTunes RU', subtitle: 'Открытые русские постеры и синопсис', icon: 'sparkles' },
  { key: 'enable_tvmaze', title: 'TVMaze', subtitle: 'Открытый каталог сериалов: постеры, синопсис и рейтинги', icon: 'tv' },
];

export const MetadataSettingsPanel: React.FC<MetadataSettingsPanelProps> = ({ onToast }) => {
  const [cfg, setCfg] = useState<MetadataSettingsConfig>(DEFAULT_METADATA_SETTINGS);
  const [cacheStats, setCacheStats] = useState<MetadataCacheStats | null>(null);
  const [searchMetaCount, setSearchMetaCount] = useState<number>(0);
  const [probeQuery, setProbeQuery] = useState('Дюна');
  const [probeResult, setProbeResult] = useState<MetadataProbeResult | null>(null);
  const [probing, setProbing] = useState(false);
  const [statusNote, setStatusNote] = useState('');

  useEffect(() => {
    let active = true;
    void Promise.all([
      metadataBridge.loadConfig(),
      metadataBridge.getCacheStats(),
      metadataBridge.getSearchMetaCount(),
    ]).then(([loadedCfg, loadedCache, loadedSearchCnt]) => {
      if (!active) return;
      setCfg(loadedCfg);
      setCacheStats(loadedCache);
      setSearchMetaCount(loadedSearchCnt);
    });
    return () => {
      active = false;
    };
  }, []);

  const patch = <K extends keyof MetadataSettingsConfig>(key: K, value: MetadataSettingsConfig[K]) => {
    const next = { ...cfg, [key]: value };
    setCfg(next);
    window.dispatchEvent(new CustomEvent('asrx:meta-settings-changed', { detail: next }));
    void metadataBridge.saveConfig(next).then(() => {
      setStatusNote('Настройки метаданных сохранены');
    });
  };

  const handleClearCache = async () => {
    try {
      const next = await metadataBridge.clearCache();
      setCacheStats(next);
      setStatusNote('Локальные кеши постеров и оценок очищены');
      onToast('Кеш постеров и оценок очищен');
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleProbe = async () => {
    setProbing(true);
    try {
      const res = await metadataBridge.testLookup(probeQuery);
      setProbeResult(res);
      if (res.error) {
        onToast(res.error);
      } else {
        onToast(`Найдено через ${res.source} (${res.latency_ms} мс)`);
      }
    } finally {
      setProbing(false);
    }
  };

  const enabledProviders = PROVIDER_ITEMS.filter((p) => cfg[p.key]).length;

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="database" size={14} />
            Метаданные, постеры, оценки и трейлеры (открытые источники)
          </span>
          <UiBadge tone="accent">{enabledProviders}/{PROVIDER_ITEMS.length} источников</UiBadge>
        </div>
        <div style={{ padding: '12px 16px', fontSize: 11.4, lineHeight: 1.5, color: 'var(--text-muted)', borderBottom: '1px solid var(--border)' }}>
          <strong style={{ color: 'var(--text)', display: 'block', marginBottom: 4 }}>
            Только открытые источники без API-ключей (кеш {cfg.meta_cache_ttl_days ?? 14} дн., промахи 20 мин):
          </strong>
          1) Страница RuTor (оценки + ID КП/IMDb с прокси AWG/Tor) → 2) Wikidata (P2603 / P345) → 3) Кинопоиск XML → 4) IMDb Suggest → 5) Stremio Cinemeta → 6) Открытый HTML IMDb (JSON-LD) → 7) Apple iTunes RU / RuWikipedia / TVMaze. Ход поиска и причины промахов пишутся в «Реальный монитор» (раздел «Рейтинги»).
        </div>

        <UiSettingsRow
          icon="sparkles"
          title="Автоматически подгружать постеры, описания и оценки в фоне"
          subtitle="Заполнение карточек без блокировки интерфейса"
          statusNode={<UiBadge tone={cfg.auto_fetch ? 'emerald' : 'default'}>{cfg.auto_fetch ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.auto_fetch} onChange={(v) => patch('auto_fetch', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="refresh"
          title="Автоматически подгружать инфо для записей SQLite (infohash → постеры и оценки)"
          subtitle="Получает названия, размеры и постеры из iTorrents/Torrage в SQLite без добавления в MatriX и загрузки"
          statusNode={
            <UiBadge tone={cfg.auto_restore_playlist_hashes ? 'emerald' : 'default'}>
              {cfg.auto_restore_playlist_hashes ? 'Вкл' : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSwitch
              checked={cfg.auto_restore_playlist_hashes}
              onChange={(v) => patch('auto_restore_playlist_hashes', v)}
              label="Вкл"
            />
          }
        />
        <UiSettingsRow
          icon="hard-drive"
          title="Отправлять найденные постеры в MatriX"
          subtitle="Чтобы Lampa и Smart TV видели их по LAN"
          statusNode={<UiBadge tone={cfg.sync_posters_to_matrix ? 'emerald' : 'default'}>{cfg.sync_posters_to_matrix ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.sync_posters_to_matrix} onChange={(v) => patch('sync_posters_to_matrix', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="globe"
          title="Русский приоритет для кириллических названий"
          subtitle="Защита от чужих зарубежных постеров IMDb"
          statusNode={<UiBadge tone={cfg.prefer_ru_for_cyrillic ? 'emerald' : 'default'}>{cfg.prefer_ru_for_cyrillic ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.prefer_ru_for_cyrillic} onChange={(v) => patch('prefer_ru_for_cyrillic', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="layers"
          title="Не загружать кадры из фильмов автоматически"
          subtitle="Экономит RAM и диск; кадры можно загрузить вручную"
          statusNode={<UiBadge tone={cfg.skip_frames ? 'amber' : 'default'}>{cfg.skip_frames ? 'Экономия' : 'Авто'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.skip_frames} onChange={(v) => patch('skip_frames', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="bolt"
          title="Экономные постеры (180×260 JPEG ~15 КБ)"
          subtitle="Сразу сжимать и удалять тяжёлые оригиналы"
          statusNode={<UiBadge tone={cfg.compact_posters_only ? 'emerald' : 'default'}>{cfg.compact_posters_only ? '15 КБ' : 'Оригинал'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.compact_posters_only} onChange={(v) => patch('compact_posters_only', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="search"
          title="Подгрузка постеров и инфо в Топах и Поиске"
          subtitle="По умолчанию загружает весь запрос (постеры, описания и оценки)"
          statusNode={<UiBadge tone="accent">Топ/Поиск</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.search_preview_scope}
              options={SCOPE_OPTIONS}
              onChange={(v) => patch('search_preview_scope', v as SearchPreviewScope)}
            />
          }
        />
        <UiSettingsRow
          icon="sliders"
          title="Порядок очереди метаданных по сортировке таблицы"
          subtitle="Подгружать постеры и описания сверху вниз в точном порядке текущей сортировки"
          statusNode={<UiBadge tone={(cfg.follow_table_sort ?? true) ? 'emerald' : 'default'}>{(cfg.follow_table_sort ?? true) ? 'Сверху вниз' : 'Сырой'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={cfg.follow_table_sort ?? true}
              onChange={(v) => patch('follow_table_sort', v)}
              label="Вкл"
            />
          }
        />
        <UiSettingsRow
          icon="database"
          title="Поведение при клике по уже загруженной строке"
          subtitle="Брать готовые данные из кэша (полностью или при наличии постера+описания) либо обновлять сеть"
          statusNode={
            <UiBadge
              tone={
                (cfg.selected_fetch_policy || 'cache_first') === 'always_refresh'
                  ? 'amber'
                  : cfg.selected_fetch_policy === 'poster_desc_ok'
                    ? 'accent'
                    : 'emerald'
              }
            >
              {(cfg.selected_fetch_policy || 'cache_first') === 'always_refresh'
                ? 'Всегда'
                : cfg.selected_fetch_policy === 'poster_desc_ok'
                  ? 'Постер+опис.'
                  : 'Из кэша'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={cfg.selected_fetch_policy || 'cache_first'}
              options={[
                { value: 'cache_first', label: 'Брать из кэша (если всё есть)' },
                { value: 'poster_desc_ok', label: 'Брать из кэша (если есть постер и описание)' },
                { value: 'always_refresh', label: 'Всегда обновлять при выборе' },
              ]}
              onChange={(v) => patch('selected_fetch_policy', v as SelectedFetchPolicy)}
            />
          }
        />
        <UiSettingsRow
          icon="layers"
          title="Фоновая очередь: достаточно постера и описания"
          subtitle="Опционально не догружать отсутствующие оценки КП/IMDb в фоне, если постер и описание уже есть"
          statusNode={
            <UiBadge tone={cfg.queue_skip_ratings_if_poster_desc ? 'emerald' : 'default'}>
              {cfg.queue_skip_ratings_if_poster_desc ? 'Вкл' : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSwitch
              checked={Boolean(cfg.queue_skip_ratings_if_poster_desc)}
              onChange={(v) => patch('queue_skip_ratings_if_poster_desc', v)}
              label="Вкл"
            />
          }
        />
        <UiSettingsRow
          icon="clock"
          title="Кэш метаданных Поиска и Топов (срок хранения в днях)"
          subtitle="Хранит только постеры, описания и оценки поисковых запросов в SQLite (0 = отключить кэш)"
          statusNode={
            <UiBadge tone={(cfg.meta_cache_ttl_days ?? 14) > 0 ? 'emerald' : 'default'}>
              {(cfg.meta_cache_ttl_days ?? 14) > 0
                ? `${cfg.meta_cache_ttl_days ?? 14} дн. · ${searchMetaCount} зап.`
                : 'Выкл'}
            </UiBadge>
          }
          wide
          controlNode={
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', width: '100%' }}>
              <input
                type="number"
                min={0}
                max={365}
                className="argus-inp mono tnum"
                value={cfg.meta_cache_ttl_days ?? 14}
                onChange={(e) => {
                  const raw = Number(e.target.value);
                  const clamped = Number.isFinite(raw) ? Math.max(0, Math.min(365, Math.round(raw))) : 14;
                  patch('meta_cache_ttl_days', clamped);
                }}
                style={{ width: 68, fontSize: 11.5 }}
                aria-label="Срок хранения кэша метаданных поиска в днях"
              />
              {[0, 7, 14, 30].map((d) => {
                const active = (cfg.meta_cache_ttl_days ?? 14) === d;
                return (
                  <UiButton
                    key={d}
                    size="xs"
                    variant={active ? 'primary' : 'default'}
                    onClick={() => patch('meta_cache_ttl_days', d)}
                  >
                    {d === 0 ? 'Выкл' : `${d}д`}
                  </UiButton>
                );
              })}
              <UiButton
                size="xs"
                onClick={async () => {
                  const removed = await metadataBridge.clearSearchMetaCache();
                  setSearchMetaCount(0);
                  window.dispatchEvent(new CustomEvent('asrx:search-meta-cleared'));
                  setStatusNote(`Кэш метаданных поиска очищен (${removed})`);
                  onToast(`Кэш метаданных поиска очищен (${removed} записей)`);
                }}
              >
                Очистить кэш поиска
              </UiButton>
            </div>
          }
        />
        <UiSettingsRow
          icon="bolt"
          title="Параллельность фоновой очереди метаданных"
          subtitle="Больше — быстрее для больших запросов, но выше риск HTTP 429 от источников"
          statusNode={<UiBadge tone="accent">{cfg.meta_concurrency || 4} потока</UiBadge>}
          controlNode={
            <UiSelect
              value={String(cfg.meta_concurrency || 4)}
              options={[
                { value: '1', label: '1 поток (бережно)' },
                { value: '2', label: '2 потока (умеренно)' },
                { value: '3', label: '3 потока (быстро)' },
                { value: '4', label: '4 потока (по умолчанию)' },
                { value: '6', label: '6 потоков (турбо)' },
              ]}
              onChange={(v) => patch('meta_concurrency', Number(v) || 4)}
            />
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Открытые источники постеров, описаний и оценок</span>
          <span className="tnum" style={{ fontSize: 11, color: 'var(--text-dim)' }}>{enabledProviders} актив.</span>
        </div>
        {PROVIDER_ITEMS.map((item) => (
          <UiSettingsRow
            key={item.key}
            icon={item.icon}
            title={item.title}
            subtitle={item.subtitle}
            statusNode={<UiBadge tone={cfg[item.key] ? 'emerald' : 'default'}>{cfg[item.key] ? 'Вкл' : 'Выкл'}</UiBadge>}
            controlNode={<UiSwitch checked={cfg[item.key]} onChange={(v) => patch(item.key, v)} label="Вкл" />}
          />
        ))}
      </section>

      <section className="set-group">
        <div className="set-group-head"><span>Отображение в интерфейсе</span></div>
        <UiSettingsRow
          icon="eye"
          title="Показывать оценки КП и IMDb в правой панели «Обзор»"
          subtitle="Отображение бейджей рейтинга в инспекторе"
          statusNode={<UiBadge tone={cfg.show_ratings_overview ? 'emerald' : 'default'}>{cfg.show_ratings_overview ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.show_ratings_overview} onChange={(v) => patch('show_ratings_overview', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="layout"
          title="Показывать оценки КП и IMDb на карточках в списке раздач"
          subtitle="Компактные рейтинги в строках и карточках"
          statusNode={<UiBadge tone={cfg.show_ratings_cards ? 'emerald' : 'default'}>{cfg.show_ratings_cards ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.show_ratings_cards} onChange={(v) => patch('show_ratings_cards', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="play"
          title="Показывать кнопку «Трейлер» в панели «Обзор»"
          subtitle="Быстрый поиск и открытие трейлера"
          statusNode={<UiBadge tone={cfg.show_trailer_button ? 'emerald' : 'default'}>{cfg.show_trailer_button ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.show_trailer_button} onChange={(v) => patch('show_trailer_button', v)} label="Вкл" />}
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Проверка открытого каскада и локальный кеш</span>
          <span className="mono tnum" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
            {cacheStats?.size_text || '…'}
          </span>
        </div>
        <UiSettingsRow
          icon="search"
          title="Живой тест открытого поиска (RuTor / KP XML / IMDb / iTunes RU / TVMaze)"
          subtitle="Проверка ответа и оценок прямо в Монитор"
          statusNode={
            <UiBadge tone={probeResult?.error ? 'amber' : probeResult ? 'emerald' : 'default'}>
              {probeResult ? (probeResult.error ? 'Нет' : `${probeResult.latency_ms} мс`) : '—'}
            </UiBadge>
          }
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <input
                type="text"
                className="argus-inp"
                value={probeQuery}
                onChange={(e) => setProbeQuery(e.target.value)}
                placeholder="Название фильма или сериала…"
                style={{ flex: 1, fontSize: 11 }}
              />
              <UiButton variant="primary" size="xs" disabled={probing} onClick={() => void handleProbe()}>
                {probing ? 'Поиск…' : 'Проверить'}
              </UiButton>
            </div>
          }
        />
        {probeResult && (
          <div style={{ padding: '10px 16px', fontSize: 11.4, color: 'var(--text-muted)', borderBottom: '1px solid var(--border)', lineHeight: 1.45 }}>
            {probeResult.error ? (
              <span style={{ color: 'var(--amber)' }}>{probeResult.error}</span>
            ) : (
              <>
                <strong style={{ color: 'var(--text)' }}>{probeResult.title}</strong>
                {probeResult.year ? ` (${probeResult.year})` : ''} · {probeResult.source} · оценки: {probeResult.rating}
                {probeResult.description && <div style={{ marginTop: 4, color: 'var(--text-dim)' }}>{probeResult.description}</div>}
              </>
            )}
          </div>
        )}
        <UiSettingsRow
          icon="trash"
          title="Обслуживание кеша постеров и оценок"
          subtitle={cacheStats?.path || 'UserData/cache/posters + ratings'}
          statusNode={<UiBadge>{cacheStats ? `${cacheStats.files_count} файл.` : '—'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  const st = await metadataBridge.getCacheStats();
                  setCacheStats(st);
                  onToast(`Кеш постеров: ${st.size_text}`);
                }}
              >
                Обновить
              </UiButton>
              <UiButton size="xs" onClick={() => void handleClearCache()}>
                Очистить кеш и оценки
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => {
                  window.dispatchEvent(new CustomEvent('asrx:meta-backfill-missing'));
                  onToast('Догрузка отсутствующих постеров и оценок запущена');
                }}
              >
                Догрузить отсутствующие
              </UiButton>
              <UiButton
                size="xs"
                variant="primary"
                onClick={() => {
                  window.dispatchEvent(new CustomEvent('asrx:restore-missing-playlist-hashes'));
                  onToast('Запущено обновление инфо SQLite-плейлистов (без добавления в MatriX)');
                }}
              >
                Обновить инфо плейлистов SQLite
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  try {
                    const st = await metadataBridge.pruneCacheFrames();
                    setCacheStats(st);
                    onToast(`Кеш сжат — актуально: ${st.size_text}`);
                  } catch (err) {
                    onToast(`Ошибка сжатия: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Сжать кеш (убрать кадры)
              </UiButton>
            </div>
          }
        />
      </section>

      {statusNote && (
        <div style={{ fontSize: 11.2, color: 'var(--accent)', padding: '2px 4px' }}>
          {statusNote}
        </div>
      )}
    </>
  );
};

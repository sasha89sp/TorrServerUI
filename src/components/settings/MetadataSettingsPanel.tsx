import React, { useEffect, useState } from 'react';
import { metadataBridge } from '../../api/metadataBridge';
import {
  DEFAULT_METADATA_SETTINGS,
  type MetadataCacheStats,
  type MetadataKeysStatus,
  type MetadataProbeResult,
  type MetadataSettingsConfig,
  type SearchPreviewScope,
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
  { key: 'enable_tracker_html', title: 'HTML раздачи (RuTracker / RuTor)', subtitle: 'Парсинг страницы раздачи и ссылки на КП', icon: 'globe' },
  { key: 'enable_kp_api', title: 'Кинопоиск Unofficial API', subtitle: 'Постер, описание, оценка КП и трейлер', icon: 'database' },
  { key: 'enable_tmdb_api', title: 'TMDB API v3/v4', subtitle: 'RU описание, HD-постеры, страны и трейлер', icon: 'database' },
  { key: 'enable_kp_xml_rating', title: 'Кинопоиск XML без ключа', subtitle: 'Оценки КП и IMDb по идентификатору', icon: 'activity' },
  { key: 'enable_ruwiki', title: 'RuWikipedia / Wikidata', subtitle: 'Русские фильмы/сериалы и поиск ID КП', icon: 'search' },
  { key: 'enable_itunes', title: 'Apple / iTunes RU', subtitle: 'Официальные русские постеры и синопсис', icon: 'sparkles' },
  { key: 'enable_imdb', title: 'IMDb', subtitle: 'Оценка IMDb, кадры, трейлер и метаданные', icon: 'star' },
  { key: 'enable_tvmaze', title: 'TVMaze', subtitle: 'Сериалы: постеры, синопсис и рейтинги', icon: 'tv' },
];

export const MetadataSettingsPanel: React.FC<MetadataSettingsPanelProps> = ({ onToast }) => {
  const [cfg, setCfg] = useState<MetadataSettingsConfig>(DEFAULT_METADATA_SETTINGS);
  const [cacheStats, setCacheStats] = useState<MetadataCacheStats | null>(null);
  const [keysStatus, setKeysStatus] = useState<MetadataKeysStatus>({
    has_kp_key: false,
    has_tmdb_key: false,
    kp_masked: '',
    tmdb_masked: '',
  });
  const [kpInput, setKpInput] = useState('');
  const [tmdbInput, setTmdbInput] = useState('');
  const [probeQuery, setProbeQuery] = useState('Дюна');
  const [probeResult, setProbeResult] = useState<MetadataProbeResult | null>(null);
  const [probing, setProbing] = useState(false);
  const [statusNote, setStatusNote] = useState('');

  useEffect(() => {
    let active = true;
    void Promise.all([
      metadataBridge.loadConfig(),
      metadataBridge.getCacheStats(),
      metadataBridge.getKeysStatus(),
    ]).then(([loadedCfg, loadedCache, loadedKeys]) => {
      if (!active) return;
      setCfg(loadedCfg);
      setCacheStats(loadedCache);
      setKeysStatus(loadedKeys);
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

  const handleSaveKeys = async () => {
    try {
      const next = await metadataBridge.saveKeys(kpInput, tmdbInput);
      setKeysStatus(next);
      setKpInput('');
      setTmdbInput('');
      setStatusNote('Ключи сохранены локально (не попадают в ZIP-архив профиля)');
      onToast('API-ключи метаданных сохранены');
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleClearCache = async () => {
    try {
      const next = await metadataBridge.clearCache();
      setCacheStats(next);
      setStatusNote('Локальный кеш постеров очищен');
      onToast('Кеш постеров очищен');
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
            Метаданные, постеры, оценки и трейлеры
          </span>
          <UiBadge tone="accent">{enabledProviders}/{PROVIDER_ITEMS.length} источников</UiBadge>
        </div>
        <div style={{ padding: '12px 16px', fontSize: 11.4, lineHeight: 1.5, color: 'var(--text-muted)', borderBottom: '1px solid var(--border)' }}>
          <strong style={{ color: 'var(--text)', display: 'block', marginBottom: 4 }}>
            Порядок каскада получения инфо (кешируется локально на 14 дней, промахи — на 2 ч):
          </strong>
          1) Lampa / TorrServer → 2) Страница трекера (RuTracker/RuTor) → 3) Кинопоиск API / TMDB API (если заданы) → 4) Бесключевые: Кинопоиск Direct, Wikidata RU, Stremio Cinemeta, RuWiki, Apple iTunes RU, IMDb, TVMaze, JacRed → 5) Рейтинги КП XML
        </div>

        <UiSettingsRow
          icon="sparkles"
          title="Автоматически подгружать постеры, описания и оценки в фоне"
          subtitle="Заполнение карточек без блокировки интерфейса"
          statusNode={<UiBadge tone={cfg.auto_fetch ? 'emerald' : 'default'}>{cfg.auto_fetch ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.auto_fetch} onChange={(v) => patch('auto_fetch', v)} label="Вкл" />}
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
          title="Подгрузка постеров и инфо в Поиске"
          subtitle="Область автоматической загрузки результатов"
          statusNode={<UiBadge tone="accent">Поиск</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.search_preview_scope}
              options={SCOPE_OPTIONS}
              onChange={(v) => patch('search_preview_scope', v as SearchPreviewScope)}
            />
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Активные источники постеров, описаний, оценок и трейлеров</span>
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
          <span>API-ключи провайдеров (опционально)</span>
          <UiBadge tone="default">metadata_keys.local.json</UiBadge>
        </div>
        <UiSettingsRow
          icon="lock"
          title="Кинопоиск API (X-API-KEY)"
          subtitle="kinopoiskapiunofficial.tech (не включается в архив .zip)"
          statusNode={<UiBadge tone={keysStatus.has_kp_key ? 'emerald' : 'default'}>{keysStatus.has_kp_key ? keysStatus.kp_masked : 'Не задан'}</UiBadge>}
          controlNode={
            <input
              type="password"
              className="argus-inp mono"
              value={kpInput}
              onChange={(e) => setKpInput(e.target.value)}
              placeholder="Введите новый X-API-KEY…"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />
        <UiSettingsRow
          icon="lock"
          title="TMDB API (v3 Key или v4 Bearer)"
          subtitle="Опциональный ключ для HD-постеров и RU синопсиса"
          statusNode={<UiBadge tone={keysStatus.has_tmdb_key ? 'emerald' : 'default'}>{keysStatus.has_tmdb_key ? keysStatus.tmdb_masked : 'Не задан'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <input
                type="password"
                className="argus-inp mono"
                value={tmdbInput}
                onChange={(e) => setTmdbInput(e.target.value)}
                placeholder="Введите TMDB v3 / v4 ключ…"
                style={{ flex: 1, fontSize: 11 }}
              />
              <UiButton variant="primary" size="xs" onClick={() => void handleSaveKeys()}>
                Сохранить
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Проверка каскада и локальный кеш постеров</span>
          <span className="mono tnum" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
            {cacheStats?.size_text || '…'}
          </span>
        </div>
        <UiSettingsRow
          icon="search"
          title="Живой тест бесключевого поиска (iTunes RU / TVMaze)"
          subtitle="Проверка ответа каскада прямо из настроек"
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
                {probeResult.year ? ` (${probeResult.year})` : ''} · {probeResult.source} · рейтинг: {probeResult.rating}
                {probeResult.description && <div style={{ marginTop: 4, color: 'var(--text-dim)' }}>{probeResult.description}</div>}
              </>
            )}
          </div>
        )}
        <UiSettingsRow
          icon="trash"
          title="Обслуживание кеша постеров"
          subtitle={cacheStats?.path || 'UserData/cache/posters'}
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
                Очистить кеш постеров
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => {
                  window.dispatchEvent(new CustomEvent('asrx:meta-backfill-missing'));
                  onToast('Догрузка отсутствующих постеров и описаний запущена');
                }}
              >
                Догрузить отсутствующие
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

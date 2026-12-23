import React, { useEffect, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
import {
  DEFAULT_MUSIC_SETTINGS,
  MUSIC_PROVIDER_DEFAULT_ORDER,
  MUSIC_PROVIDER_LABELS,
  type MusicDiscoveryLevel,
  type MusicProviderSettings,
  type MusicQualityPref,
  type MusicRepeatMode,
  type MusicSettings,
} from '../../types/modules567';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSlider, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface MusicSettingsPanelProps {
  onToast: (msg: string) => void;
}

const PROVIDER_FLAG_MAP: Record<string, keyof MusicProviderSettings> = {
  hitmotop: 'enable_hitmotop',
  sefon: 'enable_sefon',
  soundcloud: 'enable_soundcloud',
  youtube_music: 'enable_youtube_music',
  audius: 'enable_audius',
  drivemusic: 'enable_drivemusic',
  archive: 'enable_archive',
  ytdlp: 'enable_ytdlp',
  custom: 'enable_custom',
};

function normalizeOrder(order: string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const key of [...order, ...MUSIC_PROVIDER_DEFAULT_ORDER]) {
    if (key in PROVIDER_FLAG_MAP && !seen.has(key)) {
      seen.add(key);
      out.push(key);
    }
  }
  return out;
}

export const MusicSettingsPanel: React.FC<MusicSettingsPanelProps> = ({ onToast }) => {
  const [cfg, setCfg] = useState<MusicSettings>(DEFAULT_MUSIC_SETTINGS);
  const [dirDraft, setDirDraft] = useState('');
  const [customName, setCustomName] = useState('');
  const [customUrl, setCustomUrl] = useState('');

  useEffect(() => {
    let active = true;
    void modulesExtBridge.loadMusicConfig().then((loaded) => {
      if (!active) return;
      setCfg(loaded);
      setDirDraft(loaded.music_dir);
      setCustomName(loaded.providers.custom_name);
      setCustomUrl(loaded.providers.custom_url_template);
    });
    return () => {
      active = false;
    };
  }, []);

  const persist = (next: MusicSettings) => {
    setCfg(next);
    void modulesExtBridge.saveMusicConfig(next);
  };

  const patch = <K extends keyof MusicSettings>(key: K, val: MusicSettings[K]) => {
    persist({ ...cfg, [key]: val });
  };

  const patchProviders = (nextProv: MusicProviderSettings) => {
    persist({ ...cfg, providers: nextProv });
  };

  const ordered = normalizeOrder(cfg.providers.priority_order);

  const moveProvider = (index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= ordered.length) return;
    const nextOrder = [...ordered];
    [nextOrder[index], nextOrder[target]] = [nextOrder[target], nextOrder[index]];
    patchProviders({ ...cfg.providers, priority_order: nextOrder });
  };

  const toggleProvider = (key: string, enabled: boolean) => {
    const flag = PROVIDER_FLAG_MAP[key];
    if (!flag) return;
    patchProviders({ ...cfg.providers, [flag]: enabled });
  };

  const isProviderEnabled = (key: string): boolean => {
    const flag = PROVIDER_FLAG_MAP[key];
    if (!flag) return false;
    return Boolean(cfg.providers[flag]);
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="music" size={14} />
            Аудиоплеер и поведение воспроизведения
          </span>
          <UiBadge tone="accent">{cfg.quality_pref}</UiBadge>
        </div>

        <UiSettingsRow
          icon="layout"
          title="Нижний плеер и мини-плеер в сайдбаре"
          subtitle="Управление видимостью элементов аудиоплеера"
          statusNode={
            <UiBadge tone={cfg.show_bottom_player || cfg.show_sidebar_player ? 'emerald' : 'default'}>
              {(cfg.show_bottom_player ? 'Низ' : '') + (cfg.show_bottom_player && cfg.show_sidebar_player ? ' + ' : '') + (cfg.show_sidebar_player ? 'Меню' : '') || 'Скрыты'}
            </UiBadge>
          }
          controlNode={
            <div style={{ display: 'flex', gap: 14, alignItems: 'center' }}>
              <UiSwitch
                checked={cfg.show_bottom_player}
                onChange={(v) => patch('show_bottom_player', v)}
                label="Нижний"
              />
              <UiSwitch
                checked={cfg.show_sidebar_player}
                onChange={(v) => patch('show_sidebar_player', v)}
                label="Сайдбар"
              />
            </div>
          }
        />

        <UiSettingsRow
          icon="sliders"
          title="Качество аудио по умолчанию"
          subtitle="Приоритет при поиске и скачивании треков"
          statusNode={<UiBadge tone="accent">{cfg.quality_pref === 'prefer_flac' ? 'FLAC' : cfg.quality_pref === 'prefer_mp3' ? 'MP3' : 'Авто'}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.quality_pref}
              options={[
                { value: 'any', label: 'Любое (авто)' },
                { value: 'prefer_mp3', label: 'Предпочитать MP3' },
                { value: 'prefer_flac', label: 'Предпочитать FLAC' },
              ]}
              onChange={(v) => patch('quality_pref', v as MusicQualityPref)}
            />
          }
        />

        <UiSettingsRow
          icon="sparkles"
          title="Режим рекомендаций (Волна)"
          subtitle="Доля знакомых исполнителей против открытий"
          statusNode={<UiBadge>{cfg.discovery_level === 'familiar85' ? '85%' : cfg.discovery_level === 'explore50' ? '50%' : '75%'}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.discovery_level}
              options={[
                { value: 'familiar85', label: 'Знакомое (85%)' },
                { value: 'balanced75', label: 'Баланс (75%)' },
                { value: 'explore50', label: 'Открытия (50%)' },
              ]}
              onChange={(v) => patch('discovery_level', v as MusicDiscoveryLevel)}
            />
          }
        />

        <UiSettingsRow
          icon="refresh"
          title="Повтор и громкость"
          subtitle="Режим повтора очереди и стартовый уровень звука"
          statusNode={<span className="mono tnum">{Math.round(cfg.volume * 100)}%</span>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 10, alignItems: 'center', width: '100%' }}>
              <UiSelect
                value={cfg.repeat_mode}
                options={[
                  { value: 'off', label: 'Без повтора' },
                  { value: 'queue', label: 'Очередь' },
                  { value: 'one', label: 'Один трек' },
                ]}
                onChange={(v) => patch('repeat_mode', v as MusicRepeatMode)}
              />
              <UiSlider
                value={Math.round(cfg.volume * 100)}
                min={0}
                max={100}
                unit="%"
                onChange={(v) => patch('volume', v / 100)}
              />
            </div>
          }
        />

        <UiSettingsRow
          icon="pause"
          title="Автопауза и переходы"
          subtitle="Пауза при запуске видео / отключении наушников, ReplayGain и Crossfade"
          statusNode={<UiBadge tone={cfg.replay_gain_enabled ? 'emerald' : 'default'}>RG {cfg.replay_gain_enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiSwitch checked={cfg.auto_pause_on_video} onChange={(v) => patch('auto_pause_on_video', v)} label="На видео" />
              <UiSwitch checked={cfg.pause_on_headphone_unplug} onChange={(v) => patch('pause_on_headphone_unplug', v)} label="Наушники" />
              <UiSwitch checked={cfg.replay_gain_enabled} onChange={(v) => patch('replay_gain_enabled', v)} label="ReplayGain" />
              <UiSwitch checked={cfg.crossfade_enabled} onChange={(v) => patch('crossfade_enabled', v)} label="Crossfade" />
            </div>
          }
        />

        <UiSettingsRow
          icon="download"
          title="Офлайн-библиотека и yt-dlp"
          subtitle="Автосохранение лайкнутых треков, раздача и фолбэк yt-dlp"
          statusNode={<UiBadge tone={cfg.ytdlp_enabled ? 'emerald' : 'default'}>{cfg.ytdlp_enabled ? 'yt-dlp' : 'Без yt-dlp'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiSwitch checked={cfg.auto_download_liked} onChange={(v) => patch('auto_download_liked', v)} label="Качать лайки" />
              <UiSwitch checked={cfg.auto_seed_saved_tracks} onChange={(v) => patch('auto_seed_saved_tracks', v)} label="Автораздача" />
              <UiSwitch checked={cfg.ytdlp_enabled} onChange={(v) => patch('ytdlp_enabled', v)} label="yt-dlp" />
            </div>
          }
        />

        <UiSettingsRow
          icon="folder"
          title="Папка сохранения музыки"
          subtitle="Пусто = UserData/Music (портативно)"
          statusNode={<UiBadge>{cfg.music_dir ? 'Своя' : 'По умолч.'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={dirDraft}
                onChange={(e) => setDirDraft(e.target.value)}
                placeholder="UserData/Music"
                style={{ flex: 1, fontSize: 11 }}
              />
              <UiButton
                size="xs"
                onClick={() => {
                  patch('music_dir', dirDraft.trim());
                  onToast('Папка музыки сохранена');
                }}
              >
                Сохранить
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('Выберите папку для хранения музыки')}>Выбрать</UiButton>
              <UiButton size="xs" onClick={() => onToast('Папка музыки открыта в проводнике')}>Открыть</UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="trash"
          title="Сброс профиля вкусов и истории"
          subtitle="Удаляет локальный кеш рекомендаций и историю прослушиваний"
          statusNode={<UiBadge tone="amber">Локально</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton size="xs" onClick={() => onToast('Проверка обновления yt-dlp: актуальная версия')}>
                Обновить yt-dlp
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('История прослушиваний очищена')}>
                Очистить историю
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  const msg = await modulesExtBridge.resetMusicTasteCache();
                  onToast(msg);
                }}
              >
                Сбросить вкусы
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="layers" size={14} />
            Цепочка музыкальных провайдеров ({ordered.length})
          </span>
          <span style={{ fontSize: 11, fontWeight: 400, color: 'var(--text-dim)' }}>
            Приоритет сверху вниз
          </span>
        </div>

        {ordered.map((key, idx) => {
          const enabled = isProviderEnabled(key);
          return (
            <UiSettingsRow
              key={key}
              icon="music"
              title={`${idx + 1}. ${MUSIC_PROVIDER_LABELS[key] ?? key}`}
              subtitle={key === 'custom' && customUrl ? customUrl : `Ключ провайдера: ${key}`}
              statusNode={<UiBadge tone={enabled ? 'emerald' : 'default'}>{enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
              controlNode={
                <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                  <UiSwitch checked={enabled} onChange={(v) => toggleProvider(key, v)} label="" />
                  <UiButton size="xs" onClick={() => moveProvider(idx, -1)} title="Выше">
                    <ArgusIcon name="arrow-up" size={12} />
                  </UiButton>
                  <UiButton size="xs" onClick={() => moveProvider(idx, 1)} title="Ниже">
                    <ArgusIcon name="arrow-down" size={12} />
                  </UiButton>
                </div>
              }
            />
          );
        })}

        <UiSettingsRow
          icon="link"
          title="Свой источник (Custom URL template)"
          subtitle="Используйте плейсхолдер {query} в строке поиска"
          statusNode={<UiBadge tone={cfg.providers.enable_custom ? 'emerald' : 'default'}>{cfg.providers.enable_custom ? 'Активен' : 'Выкл'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%', flexWrap: 'wrap' }}>
              <input
                type="text"
                className="argus-inp"
                value={customName}
                onChange={(e) => setCustomName(e.target.value)}
                placeholder="Название"
                style={{ width: 120, fontSize: 11 }}
              />
              <input
                type="text"
                className="argus-inp mono"
                value={customUrl}
                onChange={(e) => setCustomUrl(e.target.value)}
                placeholder="https://example.com/search?q={query}"
                style={{ flex: 1, minWidth: 160, fontSize: 11 }}
              />
              <UiButton
                size="xs"
                variant="primary"
                onClick={() => {
                  patchProviders({
                    ...cfg.providers,
                    custom_name: customName.trim(),
                    custom_url_template: customUrl.trim(),
                  });
                  onToast('Пользовательский источник сохранён');
                }}
              >
                Сохранить
              </UiButton>
            </div>
          }
        />
      </section>
    </>
  );
};

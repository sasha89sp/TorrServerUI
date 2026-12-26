import React, { useEffect, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
import { invokeTauri, tauriBridge } from '../../api/tauriBridge';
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
  const [dragKey, setDragKey] = useState<string | null>(null);
  const [overKey, setOverKey] = useState<string | null>(null);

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
    window.dispatchEvent(new CustomEvent('asrx:music-settings-changed', { detail: next }));
    void modulesExtBridge.saveMusicConfig(next);
  };

  const patch = <K extends keyof MusicSettings>(key: K, val: MusicSettings[K]) => {
    persist({ ...cfg, [key]: val });
  };

  const patchProviders = (nextProv: MusicProviderSettings) => {
    persist({ ...cfg, providers: nextProv });
  };

  const ordered = normalizeOrder(cfg.providers.priority_order);

  const reorderProvider = (fromKey: string, toKey: string) => {
    if (fromKey === toKey) return;
    const fromIdx = ordered.indexOf(fromKey);
    const toIdx = ordered.indexOf(toKey);
    if (fromIdx < 0 || toIdx < 0) return;
    const nextOrder = [...ordered];
    const [item] = nextOrder.splice(fromIdx, 1);
    nextOrder.splice(toIdx, 0, item);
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
          <UiBadge tone="accent">
            {cfg.quality_pref === 'prefer_flac' ? 'FLAC' : cfg.quality_pref === 'prefer_mp3' ? 'MP3' : 'Авто'}
          </UiBadge>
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
            <div style={{ display: 'flex', gap: 12, alignItems: 'center', flexWrap: 'wrap' }}>
              <UiSwitch
                checked={cfg.show_bottom_player}
                onChange={(v) => patch('show_bottom_player', v)}
                label="Плеер"
              />
              <UiSwitch
                checked={cfg.show_sidebar_player}
                onChange={(v) => patch('show_sidebar_player', v)}
                label="Сайдбар"
              />
              <UiSelect
                compact
                value={(() => {
                  try {
                    return localStorage.getItem('asrx.music_player_position') === 'top' ? 'top' : 'bottom';
                  } catch {
                    return 'bottom';
                  }
                })()}
                onChange={(v) => {
                  const pos = v === 'top' ? 'top' : 'bottom';
                  try {
                    localStorage.setItem('asrx.music_player_position', pos);
                  } catch {
                    // ignore
                  }
                  window.dispatchEvent(new CustomEvent('asrx:music-player-position', { detail: pos }));
                  onToast(pos === 'top' ? 'Аудиоплеер: сверху (над графиками)' : 'Аудиоплеер: снизу (над статус-баром)');
                }}
                options={[
                  { value: 'bottom', label: 'Снизу' },
                  { value: 'top', label: 'Сверху' },
                ]}
              />
            </div>
          }
        />

        <UiSettingsRow
          icon="sliders"
          title="Качество аудио по умолчанию"
          subtitle="Приоритет при поиске и скачивании треков"
          statusNode={<UiBadge tone="accent">Качество</UiBadge>}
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
          statusNode={<UiBadge>Открытия</UiBadge>}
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
          statusNode={
            <UiBadge>
              {cfg.repeat_mode === 'one' ? 'Один трек' : cfg.repeat_mode === 'queue' ? 'Очередь' : 'Без повтора'}
            </UiBadge>
          }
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
          statusNode={<UiBadge tone={cfg.replay_gain_enabled ? 'emerald' : 'default'}>{cfg.replay_gain_enabled ? 'Активно' : 'Выкл'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center', justifyContent: 'flex-end' }}>
              <UiSwitch
                checked={cfg.auto_pause_on_video}
                onChange={(v) => patch('auto_pause_on_video', v)}
                label="На видео"
                title="Ставит музыку на паузу при запуске фильма/видео"
              />
              <UiSwitch
                checked={cfg.pause_on_headphone_unplug}
                onChange={(v) => patch('pause_on_headphone_unplug', v)}
                label="Наушники"
                title="Работает с v1.5.47: ставит на паузу при отключении аудиовыхода (MediaDevices)"
              />
              <UiSwitch
                checked={cfg.replay_gain_enabled}
                onChange={(v) => patch('replay_gain_enabled', v)}
                label="ReplayGain"
                title="Выравнивание громкости треков"
              />
              <UiSwitch
                checked={cfg.crossfade_enabled}
                onChange={(v) => patch('crossfade_enabled', v)}
                label="Crossfade"
                title="Плавное затухание и переход между треками"
              />
            </div>
          }
        />

        <UiSettingsRow
          icon="download"
          title="Офлайн-библиотека и yt-dlp"
          subtitle="Автосохранение лайкнутых треков, раздача и фолбэк yt-dlp"
          statusNode={<UiBadge tone={cfg.ytdlp_enabled ? 'emerald' : 'default'}>{cfg.ytdlp_enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center', justifyContent: 'flex-end' }}>
              <UiSwitch
                checked={cfg.auto_download_liked}
                onChange={(v) => patch('auto_download_liked', v)}
                label="Качать лайки"
                title="Работает: автосохранение лайкнутых треков с stream_url в music_dir (по умолчанию UserData/Downloads/Music)"
              />
              <UiSwitch
                checked={cfg.auto_seed_saved_tracks}
                onChange={(v) => patch('auto_seed_saved_tracks', v)}
                label="Автораздача"
                title="Скоро: автосоздание торрент-раздач для локальных MP3 (нужна отдельная связка с rqbit/торрент-креатором)"
              />
              <UiSwitch
                checked={cfg.ytdlp_enabled}
                onChange={(v) => patch('ytdlp_enabled', v)}
                label="yt-dlp"
                title="Использовать yt-dlp как резервный источник поиска и стримов"
              />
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
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Выбор папки доступен в Tauri v2');
                    return;
                  }
                  try {
                    const picked = await invokeTauri<string | null>('libreget_pick_folder');
                    if (picked && picked.trim()) {
                      setDirDraft(picked.trim());
                      patch('music_dir', picked.trim());
                      onToast(`Папка музыки выбрана: ${picked.trim()}`);
                    }
                  } catch (err) {
                    onToast(`Выбор папки: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Выбрать
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => onToast(await tauriBridge.revealDownloadsFolder())}
              >
                Открыть
              </UiButton>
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
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (tauriBridge.isTauri()) {
                    onToast('Обновление yt-dlp…');
                    try {
                      const res = await invokeTauri<{ version?: string; installed?: boolean }>('libreget_install_tool', { tool: 'ytdlp' });
                      onToast(res?.version ? `yt-dlp обновлён (${res.version})` : 'yt-dlp обновлён');
                      return;
                    } catch (err) {
                      onToast(`Ошибка обновления yt-dlp: ${err instanceof Error ? err.message : String(err)}`);
                      return;
                    }
                  }
                  void tauriBridge.openExternalUrl('https://github.com/yt-dlp/yt-dlp/releases/latest').then(() => onToast('Открыта страница релизов yt-dlp'));
                }}
              >
                Обновить yt-dlp
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  const msg = await modulesExtBridge.resetMusicTasteCache();
                  onToast(msg);
                }}
              >
                Сбросить вкусы и историю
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
            Перетаскивайте строки (приоритет сверху вниз)
          </span>
        </div>

        {ordered.map((key, idx) => {
          const enabled = isProviderEnabled(key);
          return (
            <div
              key={key}
              draggable
              className={`dnd-row${dragKey === key ? ' dragging' : ''}${overKey === key && dragKey !== key ? ' drag-over' : ''}`}
              onDragStart={(e) => {
                setDragKey(key);
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('text/plain', key);
              }}
              onDragOver={(e) => {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'move';
                if (overKey !== key) setOverKey(key);
              }}
              onDragLeave={() => {
                if (overKey === key) setOverKey(null);
              }}
              onDrop={(e) => {
                e.preventDefault();
                const from = dragKey ?? e.dataTransfer.getData('text/plain');
                if (from) reorderProvider(from, key);
                setDragKey(null);
                setOverKey(null);
              }}
              onDragEnd={() => {
                setDragKey(null);
                setOverKey(null);
              }}
            >
              <UiSettingsRow
                icon="music"
                title={`${idx + 1}. ${MUSIC_PROVIDER_LABELS[key] ?? key}`}
                subtitle={key === 'custom' && customUrl ? customUrl : `Ключ провайдера: ${key}`}
                statusNode={<UiBadge tone={enabled ? 'emerald' : 'default'}>{enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={
                  <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
                    <UiSwitch checked={enabled} onChange={(v) => toggleProvider(key, v)} label="" />
                    <span className="dnd-grip" title="Перетащить для изменения приоритета">
                      <ArgusIcon name="grip" size={14} />
                    </span>
                  </div>
                }
              />
            </div>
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

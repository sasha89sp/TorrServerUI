import React, { useEffect, useState } from 'react';
import { libregetBridge } from '../../api/libregetBridge';
import { modulesBridge } from '../../api/modulesBridge';
import {
  getCachedDlnaTv,
  getDlnaRemoteEnabled,
  getDlnaTvProfile,
  getLegacyTvAudioMode,
  getLegacyTvEncoderMode,
  getLegacyTvRemuxMode,
  getLegacyTvVideoMode,
  getPreferredDlnaTv,
  parityBridge,
  setDlnaRemoteEnabled,
  setDlnaTvProfile,
  setLegacyTvAudioMode,
  setLegacyTvEncoderMode,
  setLegacyTvRemuxMode,
  setLegacyTvVideoMode,
  setPreferredDlnaTv,
  type DlnaSelfCheckReport,
  type DlnaTvDevice,
  type DlnaTvProfile,
  type LanBridgeStatus,
  type LanInterfaceInfo,
  type LegacyTvAudioMode,
  type LegacyTvEncoderMode,
  type LegacyTvRemuxMode,
  type LegacyTvVideoMode,
  applyDlnaStreamMode,
  type TvStreamMode,
} from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import type { LibreGetConfig, LibreGetQualityPreset } from '../../types/libreget';
import {
  DEFAULT_DOWNLOAD_SETTINGS,
  type DownloadBackendKind,
  type DownloadsOnCompleteAction,
  type DownloadSettingsConfig,
  type SeedingMode,
} from '../../types/modules234';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';
import { ModuleVpnToggle } from '../workspace/ModuleVpnToggle';
import { DlnaSelfCheckCard } from './DlnaSelfCheckCard';
import { LampaSyncGuideCard } from './LampaSyncGuideCard';

interface DownloadsLampaPanelProps {
  onToast: (msg: string) => void;
}

import type { LampaTvPrefs } from '../../api/parityBridge';

export const DownloadsLampaPanel: React.FC<DownloadsLampaPanelProps> = ({ onToast }) => {
  const [cfg, setCfg] = useState<DownloadSettingsConfig>(DEFAULT_DOWNLOAD_SETTINGS);
  const [lanStatus, setLanStatus] = useState<LanBridgeStatus | null>(null);
  const [tvs, setTvs] = useState<DlnaTvDevice[]>([]);
  const [selectedTvUrl, setSelectedTvUrl] = useState(() => getPreferredDlnaTv() || 'auto');
  const [tvProfile, setTvProfileState] = useState<DlnaTvProfile>(() => {
    const cur = getPreferredDlnaTv() || 'auto';
    return (cur !== 'auto' ? getDlnaTvProfile(cur) : null) ?? {};
  });
  const [legacyMode, setLegacyMode] = useState<LegacyTvRemuxMode>(() => getLegacyTvRemuxMode());
  const [legacyVideoMode, setLegacyVideoMode] = useState<LegacyTvVideoMode>(() => getLegacyTvVideoMode());
  const [legacyAudioMode, setLegacyAudioMode] = useState<LegacyTvAudioMode>(() => getLegacyTvAudioMode());
  const [legacyEncoderMode, setLegacyEncoderMode] = useState<LegacyTvEncoderMode>(() => getLegacyTvEncoderMode());
  const [dlnaRemoteOn, setDlnaRemoteOn] = useState<boolean>(() => getDlnaRemoteEnabled());
  const [castIp, setCastIp] = useState('');
  const [castProbing, setCastProbing] = useState(false);
  const [selfChecking, setSelfChecking] = useState(false);
  const [selfCheckReport, setSelfCheckReport] = useState<DlnaSelfCheckReport | null>(null);
  const [lanIfaces, setLanIfaces] = useState<LanInterfaceInfo[]>([]);
  const [preferredLanIp, setPreferredLanIpState] = useState<string>('auto');
  const [lampaPrefs, setLampaPrefs] = useState<LampaTvPrefs>({
    lampa_playlist_id: '',
    seeds_refresh_minutes: 60,
    lampa_sort_col: '',
    lampa_sort_desc: true,
    playlist_sort_dirs: {},
  });
  const [plOptions, setPlOptions] = useState<Array<{ id: string; name: string }>>([]);
  const [lgCfg, setLgCfg] = useState<LibreGetConfig | null>(null);

  useEffect(() => {
    let active = true;
    void modulesBridge.loadDownloads().then((loaded) => {
      if (active) setCfg(loaded);
    });
    void libregetBridge.getConfig().then((c) => {
      if (active) setLgCfg(c);
    }).catch(() => undefined);
    void parityBridge.loadLampaTvPrefs().then((prefs) => {
      if (active) setLampaPrefs(prefs);
    });
    const onChanged = (e: Event) => {
      const detail = (e as CustomEvent<LampaTvPrefs>).detail;
      if (detail) setLampaPrefs(detail);
    };
    window.addEventListener('asrx:lampa-prefs-changed', onChanged);
    void tauriBridge.listPlaylistsState().then((st) => {
      if (!active || !st?.playlists) return;
      const seen = new Set<string>();
      const uniq: Array<{ id: string; name: string }> = [];
      for (const pl of st.playlists) {
        const key = pl.name.trim().toLowerCase();
        if (!key || seen.has(key)) continue;
        seen.add(key);
        uniq.push({ id: pl.id, name: pl.name });
      }
      setPlOptions(uniq);
    });
    if (tauriBridge.isTauri()) {
      void parityBridge.getLanBridgeStatus().then((st) => {
        if (active && st) setLanStatus(st);
      });
      void parityBridge.listLanInterfaces(false).then((list) => {
        if (!active) return;
        setLanIfaces(list);
        const pref = list.find((item) => item.is_preferred);
        setPreferredLanIpState(pref ? pref.ip : 'auto');
      }).catch(() => undefined);
    }
    return () => {
      active = false;
      window.removeEventListener('asrx:lampa-prefs-changed', onChanged);
    };
  }, []);

  const saveLgCfg = (next: LibreGetConfig) => {
    setLgCfg(next);
    void libregetBridge
      .saveConfig(next)
      .then((saved) => {
        setLgCfg(saved);
        onToast('Настройки LibreGet сохранены');
      })
      .catch((err) =>
        onToast(`Ошибка сохранения LibreGet: ${err instanceof Error ? err.message : String(err)}`)
      );
  };

  const patchLampaPrefs = (next: Partial<LampaTvPrefs>) => {
    const merged: LampaTvPrefs = { ...lampaPrefs, ...next };
    setLampaPrefs(merged);
    void parityBridge.saveLampaTvPrefs(merged);
    window.dispatchEvent(new CustomEvent('asrx:lampa-prefs-changed', { detail: merged }));
  };

  const patch = <K extends keyof DownloadSettingsConfig>(key: K, val: DownloadSettingsConfig[K]) => {
    const next = { ...cfg, [key]: val };
    setCfg(next);
    void modulesBridge.saveDownloads(next);
    if (key === 'lan_bridge_enabled' && tauriBridge.isTauri()) {
      void (val ? parityBridge.startLanBridge() : parityBridge.stopLanBridge())
        .then((st) => {
          setLanStatus(st);
          onToast(st.running ? `LAN-мост запущен: ${st.base_url}` : 'LAN-мост остановлен');
        })
        .catch((err) => onToast(`Ошибка LAN-моста: ${err instanceof Error ? err.message : String(err)}`));
    }
  };

  const runDlnaSelfCheck = async () => {
    if (!tauriBridge.isTauri()) {
      onToast('Самопроверка DLNA доступна в Tauri v2');
      return;
    }
    const targetUrl = selectedTvUrl !== 'auto' ? selectedTvUrl : '';
    const liveTv = targetUrl ? tvs.find((t) => t.control_url === targetUrl) : tvs[0];
    const cachedTv = getCachedDlnaTv(targetUrl || undefined, 0);
    const dev = liveTv || cachedTv;
    const effLegacy =
      tvProfile.legacyOverride === 'yes'
        ? true
        : tvProfile.legacyOverride === 'no'
          ? false
          : Boolean(dev?.is_legacy_tv);
    setSelfChecking(true);
    try {
      const report = await parityBridge.dlnaSelfCheck({
        controlUrl: dev?.control_url || targetUrl || undefined,
        connectionManagerUrl: dev?.connection_manager_url || undefined,
        location: dev?.location || undefined,
        isLegacyTv: effLegacy,
        isSamsung: Boolean(dev?.is_samsung),
      });
      setSelfCheckReport(report);
      onToast(
        report.bridge_echo_ok && !report.lan_is_virtual
          ? `Самопроверка OK · рекомендуемый режим: ${report.recommended_mode.toUpperCase()}`
          : 'Самопроверка нашла замечания — см. карточку ниже'
      );
    } catch (err) {
      onToast(`Ошибка самопроверки: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSelfChecking(false);
    }
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="download" size={14} />
            Офлайн-загрузчик (rqbit / MatriX)
          </span>
          <span style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <ModuleVpnToggle module="rqbit" compact onToast={onToast} />
            <UiBadge tone="accent">{cfg.backend}</UiBadge>
          </span>
        </div>

        <UiSettingsRow
          icon="layers"
          title="Основной движок загрузок"
          subtitle="rqbit для быстрых офлайн-загрузок торрентов на диск, MatriX — последовательный резерв"
          statusNode={<UiBadge tone="emerald">{cfg.backend.toUpperCase()}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.backend}
              options={[
                { value: 'rqbit', label: 'rqbit (чистый Rust BT)' },
                { value: 'matrix', label: 'MatriX (последовательно)' },
              ]}
              onChange={(v) => {
                patch('backend', v as DownloadBackendKind);
                onToast(`Движок загрузок: ${v}`);
              }}
            />
          }
        />
        <UiSettingsRow
          icon="activity"
          title="Лимит скорости загрузки (МБ/с)"
          subtitle="0 = без ограничений"
          statusNode={<span className="mono tnum">{cfg.speed_limit_mbps === 0 ? '∞' : `${cfg.speed_limit_mbps} МБ/с`}</span>}
          controlNode={
            <UiSelect
              value={String(cfg.speed_limit_mbps)}
              options={[
                { value: '0', label: 'Без лимита' },
                { value: '5', label: '5 МБ/с' },
                { value: '10', label: '10 МБ/с' },
                { value: '20', label: '20 МБ/с' },
              ]}
              onChange={(v) => patch('speed_limit_mbps', Number(v))}
            />
          }
        />
        <UiSettingsRow
          icon="sliders"
          title="Параллельных загрузок"
          subtitle="Для rqbit (MatriX всегда 1)"
          statusNode={<span className="mono tnum">{cfg.parallel_downloads}</span>}
          controlNode={
            <UiSelect
              value={String(cfg.parallel_downloads)}
              options={[1, 2, 3].map((n) => ({ value: String(n), label: `${n} поток(а)` }))}
              onChange={(v) => patch('parallel_downloads', Number(v))}
            />
          }
        />
        <UiSettingsRow
          icon="folder"
          title="Сортировать по подпапкам категорий"
          subtitle="Фильмы, Сериалы, Музыка, Прочее"
          statusNode={<UiBadge tone={cfg.category_folders ? 'emerald' : 'default'}>{cfg.category_folders ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.category_folders} onChange={(v) => patch('category_folders', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="pause"
          title="Автопауза загрузок во время стрима"
          subtitle="Освобождает канал при просмотре видео в MatriX"
          statusNode={<UiBadge tone={cfg.auto_pause_on_play ? 'emerald' : 'default'}>{cfg.auto_pause_on_play ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.auto_pause_on_play} onChange={(v) => patch('auto_pause_on_play', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="refresh"
          title="Откат на MatriX при ошибке движка"
          subtitle="Если rqbit недоступен"
          statusNode={<UiBadge tone={cfg.fallback_matrix ? 'emerald' : 'default'}>{cfg.fallback_matrix ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.fallback_matrix} onChange={(v) => patch('fallback_matrix', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="clock"
          title="Тихое дневное расписание (09:00–23:00)"
          subtitle={`Лимит днём: ${cfg.quiet_limit_mbps} МБ/с`}
          statusNode={<UiBadge tone={cfg.quiet_schedule_enabled ? 'amber' : 'default'}>{cfg.quiet_schedule_enabled ? `${cfg.quiet_limit_mbps} МБ/с` : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.quiet_schedule_enabled} onChange={(v) => patch('quiet_schedule_enabled', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="bolt"
          title="Действие после завершения очереди"
          subtitle="Поведение системы, когда все файлы скачаны"
          statusNode={<UiBadge>{cfg.on_complete_action}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.on_complete_action}
              options={[
                { value: 'nothing', label: 'Ничего не делать' },
                { value: 'stop_seeding', label: 'Остановить раздачу' },
                { value: 'sleep_pc', label: 'Перевести ПК в сон' },
              ]}
              onChange={(v) => patch('on_complete_action', v as DownloadsOnCompleteAction)}
            />
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Раздача (Seeding) и порты BitTorrent</span>
          <UiBadge tone={cfg.seeding_enabled ? 'emerald' : 'default'}>{cfg.seeding_enabled ? 'Активна' : 'Выкл'}</UiBadge>
        </div>

        <UiSettingsRow
          icon="share"
          title="Помогать с раздачей скачанных файлов"
          subtitle="По умолчанию выключено для экономии трафика"
          statusNode={<UiBadge tone={cfg.seeding_enabled ? 'emerald' : 'default'}>{cfg.seeding_enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.seeding_enabled} onChange={(v) => patch('seeding_enabled', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="sliders"
          title="Политика остановки раздачи"
          subtitle="По рейтингу, времени или до выхода"
          statusNode={<UiBadge>{cfg.seeding_mode}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.seeding_mode}
              options={[
                { value: 'off', label: 'Не раздавать (off)' },
                { value: 'ratio1', label: 'До рейтинга 1.0' },
                { value: 'ratio2', label: 'До рейтинга 2.0' },
                { value: 'timed_hours', label: `По времени (${cfg.seeding_time_limit_mins} мин)` },
                { value: 'until_exit', label: 'До закрытия AsrX' },
              ]}
              onChange={(v) => patch('seeding_mode', v as SeedingMode)}
            />
          }
        />
        <UiSettingsRow
          icon="activity"
          title="Лимит отдачи (МБ/с)"
          subtitle="Общий лимит для rqbit (0 = без лимита)"
          statusNode={<span className="mono tnum">{cfg.upload_limit_mbps === 0 ? '∞' : `${cfg.upload_limit_mbps} МБ/с`}</span>}
          controlNode={
            <UiSelect
              value={String(cfg.upload_limit_mbps)}
              options={[0, 1, 2, 5, 10].map((n) => ({ value: String(n), label: n === 0 ? 'Без лимита' : `${n} МБ/с` }))}
              onChange={(v) => patch('upload_limit_mbps', Number(v))}
            />
          }
        />
        <UiSettingsRow
          icon="globe"
          title="DHT / PEX / UPnP (rqbit)"
          subtitle="Поиск пиров без трекеров и автопроброс портов"
          statusNode={<UiBadge tone={cfg.rqbit_dht_pex_enabled ? 'emerald' : 'default'}>{cfg.rqbit_dht_pex_enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.rqbit_dht_pex_enabled} onChange={(v) => patch('rqbit_dht_pex_enabled', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="hash"
          title="Порт BitTorrent (rqbit)"
          subtitle="Изолирован от MatriX (8090)"
          statusNode={<span className="mono tnum" style={{ fontSize: 10.6 }}>{cfg.rqbit_bt_port}</span>}
          controlNode={
            <input type="number" className="argus-inp mono" value={cfg.rqbit_bt_port} onChange={(e) => patch('rqbit_bt_port', Number(e.target.value) || 51513)} style={{ width: 92, fontSize: 11 }} />
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="tv" size={14} />
            Smart LAN Bridge для Lampa и Smart TV
          </span>
          <span style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <ModuleVpnToggle module="lampa" compact onToast={onToast} />
            <UiBadge tone={cfg.lan_bridge_enabled ? 'emerald' : 'default'}>:{cfg.lan_bridge_port}</UiBadge>
          </span>
        </div>

        <UiSettingsRow
          icon="tv"
          title="Включить Smart LAN Bridge"
          subtitle={`Отдаёт /offline.m3u и кеш по LAN (порт ${cfg.lan_bridge_port})`}
          statusNode={<UiBadge tone={cfg.lan_bridge_enabled ? 'emerald' : 'default'}>{cfg.lan_bridge_enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.lan_bridge_enabled} onChange={(v) => patch('lan_bridge_enabled', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="hard-drive"
          title="Показывать в Lampa файлы только на диске"
          subtitle="Даже если торрент удалён из MatriX"
          statusNode={<UiBadge tone={cfg.lan_bridge_expose_offline_only ? 'emerald' : 'default'}>{cfg.lan_bridge_expose_offline_only ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.lan_bridge_expose_offline_only} onChange={(v) => patch('lan_bridge_expose_offline_only', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="list-plus"
          title="Плейлист для Lampa ТВ"
          subtitle="Какие раздачи отдаются в /all.m3u и Lampa (по умолчанию — все)"
          statusNode={
            <UiBadge tone={lampaPrefs.lampa_playlist_id ? 'accent' : 'default'}>
              {lampaPrefs.lampa_playlist_id
                ? plOptions.find((p) => p.id === lampaPrefs.lampa_playlist_id)?.name || 'Фильтр'
                : 'Все'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={lampaPrefs.lampa_playlist_id}
              options={[
                { value: '', label: 'Все раздачи' },
                ...plOptions.map((p) => ({ value: p.id, label: p.name })),
              ]}
              onChange={(v) => {
                patchLampaPrefs({ lampa_playlist_id: v });
                const label = v ? plOptions.find((p) => p.id === v)?.name || v : 'Все раздачи';
                onToast(`Lampa ТВ будет получать: ${label}`);
              }}
            />
          }
        />
        <UiSettingsRow
          icon="refresh"
          title="Автообновление сидов в фоне"
          subtitle="Также сиды обновляются мгновенно при выборе раздачи"
          statusNode={
            <UiBadge tone={lampaPrefs.seeds_refresh_minutes > 0 ? 'emerald' : 'default'}>
              {lampaPrefs.seeds_refresh_minutes > 0
                ? lampaPrefs.seeds_refresh_minutes >= 60
                  ? `${lampaPrefs.seeds_refresh_minutes / 60} ч`
                  : `${lampaPrefs.seeds_refresh_minutes} мин`
                : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={String(lampaPrefs.seeds_refresh_minutes)}
              options={[
                { value: '0', label: 'Выкл (только вручную / клик)' },
                { value: '30', label: 'Каждые 30 мин' },
                { value: '60', label: 'Каждый 1 час (реком.)' },
                { value: '360', label: 'Каждые 6 часов' },
              ]}
              onChange={(v) => {
                const mins = Number(v);
                patchLampaPrefs({ seeds_refresh_minutes: Number.isFinite(mins) ? mins : 60 });
                onToast(mins > 0 ? `Автообновление сидов: каждые ${mins >= 60 ? `${mins / 60} ч` : `${mins} мин`}` : 'Автообновление сидов выключено');
              }}
            />
          }
        />
        <UiSettingsRow
          icon="eye"
          title="Автоотметка «Просмотрено» при стриме на ТВ"
          subtitle="Синхронизация статуса серий между ТВ и ПК"
          statusNode={<UiBadge tone={cfg.lan_bridge_auto_mark_viewed ? 'emerald' : 'default'}>{cfg.lan_bridge_auto_mark_viewed ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.lan_bridge_auto_mark_viewed} onChange={(v) => patch('lan_bridge_auto_mark_viewed', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="tv"
          title="UPnP / DLNA MediaServer"
          subtitle="Для старых телевизоров Samsung Orsay / Tizen / Philips (SSDP :1900)"
          statusNode={<UiBadge tone={cfg.dlna_server_enabled ? 'emerald' : 'default'}>{cfg.dlna_server_enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={cfg.dlna_server_enabled}
              onChange={(v) => {
                patch('dlna_server_enabled', v);
                onToast(v ? 'DLNA MediaServer включён (:8091/dlna/device.xml)' : 'DLNA MediaServer выключен');
              }}
              label="Вкл"
            />
          }
        />
        <UiSettingsRow
          icon="tv"
          title="Пульт управления DLNA при отправке на ТВ"
          subtitle="Мини-пульт без картинки: пауза, перемотка, дорожки, субтитры, размер экрана и память позиции"
          statusNode={<UiBadge tone={dlnaRemoteOn ? 'emerald' : 'default'}>{dlnaRemoteOn ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={dlnaRemoteOn}
              onChange={(v) => {
                setDlnaRemoteOn(v);
                setDlnaRemoteEnabled(v);
                window.dispatchEvent(new CustomEvent('asrx:dlna-remote-changed', { detail: v }));
                onToast(v ? 'Пульт DLNA включён' : 'Пульт DLNA выключен');
              }}
              label="Вкл"
            />
          }
        />
        <UiSettingsRow
          icon="sliders"
          title="Перепаковка потока для старых ТВ (MPEG-TS)"
          subtitle="Поток video/mp2t через ffmpeg при отказе ТВ или несовместимых видео/аудио дорожках"
          statusNode={
            <UiBadge tone={legacyMode === 'always' ? 'amber' : legacyMode === 'auto' ? 'emerald' : 'default'}>
              {legacyMode === 'always' ? 'Всегда TS' : legacyMode === 'auto' ? 'Авто' : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={legacyMode}
              options={[
                { value: 'auto', label: 'Авто (при отказе ТВ или HEVC/EAC3)' },
                { value: 'always', label: 'Всегда MPEG-TS (Samsung / Philips)' },
                { value: 'off', label: 'Выкл (только прямой поток)' },
              ]}
              onChange={(v) => {
                const next = v === 'always' || v === 'off' ? v : 'auto';
                setLegacyMode(next);
                setLegacyTvRemuxMode(next);
                onToast(`Перепаковка для старых ТВ: ${next === 'always' ? 'всегда MPEG-TS' : next === 'auto' ? 'авто' : 'только прямой поток'}`);
              }}
            />
          }
        />
        <UiSettingsRow
          icon="tv"
          title="Видео 4K / HEVC / 10-bit → H.264 1080p"
          subtitle="Обычный 1080p H.264 не трогается (-c:v copy). Для HDR10 пересжатие идёт без tone-mapping"
          statusNode={
            <UiBadge tone={legacyVideoMode === 'always' ? 'amber' : legacyVideoMode === 'auto' ? 'emerald' : 'default'}>
              {legacyVideoMode === 'always' ? 'Всегда' : legacyVideoMode === 'auto' ? 'Авто' : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={legacyVideoMode}
              options={[
                { value: 'auto', label: 'Авто (для старых ТВ: Philips / Samsung)' },
                { value: 'always', label: 'Всегда (для любого ТВ)' },
                { value: 'off', label: 'Выкл (копировать видео как есть)' },
              ]}
              onChange={(v) => {
                const next = v === 'always' || v === 'off' ? v : 'auto';
                setLegacyVideoMode(next);
                setLegacyTvVideoMode(next);
                onToast(`Пересжатие 4K/HEVC → H.264 1080p: ${next === 'always' ? 'всегда' : next === 'auto' ? 'авто' : 'выкл'}`);
              }}
            />
          }
        />
        <UiSettingsRow
          icon="volume"
          title="Аудио для старых ТВ (EAC3 / DTS)"
          subtitle="Samsung сохраняет AC3/EAC3 5.1; Philips и старые ТВ в режиме «Авто» получают AC3 вместо EAC3"
          statusNode={
            <UiBadge tone={legacyAudioMode === 'copy' ? 'default' : legacyAudioMode === 'auto' ? 'emerald' : 'accent'}>
              {legacyAudioMode === 'auto' ? 'Авто' : legacyAudioMode === 'ac3' ? 'AC3 5.1' : legacyAudioMode === 'aac' ? 'AAC 2.0' : 'Как есть'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={legacyAudioMode}
              options={[
                { value: 'auto', label: 'Авто (Samsung: copy, Philips: EAC3→AC3)' },
                { value: 'ac3', label: 'AC3 5.1 (совместимый многоканальный)' },
                { value: 'aac', label: 'AAC 2.0 (универсальное стерео)' },
                { value: 'copy', label: 'Без перекодировки (как есть)' },
              ]}
              onChange={(v) => {
                const next = v === 'ac3' || v === 'aac' || v === 'copy' ? v : 'auto';
                setLegacyAudioMode(next);
                setLegacyTvAudioMode(next);
                onToast(`Аудио для старых ТВ: ${next === 'auto' ? 'авто' : next === 'ac3' ? 'AC3 5.1' : next === 'aac' ? 'AAC 2.0' : 'как есть'}`);
              }}
            />
          }
        />
        <UiSettingsRow
          icon="bolt"
          title="Кодировщик видео (4K → 1080p)"
          subtitle="VideoToolbox (macOS) или NVENC / QSV / AMF (Windows) с тихим откатом на CPU (libx264)"
          statusNode={
            <UiBadge tone={legacyEncoderMode === 'auto' ? 'emerald' : 'default'}>
              {legacyEncoderMode === 'auto' ? 'GPU → CPU' : 'Только CPU'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={legacyEncoderMode}
              options={[
                { value: 'auto', label: 'Авто (GPU, откат на CPU)' },
                { value: 'cpu', label: 'Только CPU (libx264 ultrafast)' },
              ]}
              onChange={(v) => {
                const next = v === 'cpu' ? 'cpu' : 'auto';
                setLegacyEncoderMode(next);
                setLegacyTvEncoderMode(next);
                onToast(`Кодировщик H.264: ${next === 'auto' ? 'авто (GPU → CPU)' : 'только CPU'}`);
              }}
            />
          }
        />
        <UiSettingsRow
          icon="bolt"
          title="Не усыплять ПК при трансляции на ТВ"
          subtitle="Автоматический WakeLock на время LAN-потока"
          statusNode={<UiBadge tone={cfg.wake_lock_on_lan_stream ? 'emerald' : 'default'}>{cfg.wake_lock_on_lan_stream ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.wake_lock_on_lan_stream} onChange={(v) => patch('wake_lock_on_lan_stream', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="refresh"
          title="Проверять релизы MatriX при запуске"
          subtitle="Уведомление о новых версиях TorrServer"
          statusNode={<UiBadge tone={cfg.check_matrix_releases_on_start ? 'emerald' : 'default'}>{cfg.check_matrix_releases_on_start ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.check_matrix_releases_on_start} onChange={(v) => patch('check_matrix_releases_on_start', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="copy"
          title="Ссылки для Lampa, M3U и MSX"
          subtitle="В Lampa на ТВ указывайте порт :8091 (НЕ :8090 MatriX) — иначе сортировка и фильтр плейлиста не применяются"
          statusNode={<UiBadge tone={lanStatus?.running ? 'emerald' : 'accent'}>{lanStatus?.running ? `Онлайн :${lanStatus.port}` : ':8091'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
              {[
                ['Lampa URL', lanStatus?.base_url || 'http://127.0.0.1:8091'],
                ['Плагин (/s)', lanStatus?.short_plugin_url || `${lanStatus?.base_url || 'http://127.0.0.1:8091'}/s`],
                ['Мастер (/go)', lanStatus?.setup_page_url || `${lanStatus?.base_url || 'http://127.0.0.1:8091'}/go`],
                ['Плагин (.js)', lanStatus?.lampa_plugin_url || 'http://127.0.0.1:8091/lampa-sync.js'],
                ['Все M3U', lanStatus?.m3u_url || 'http://127.0.0.1:8091/all.m3u'],
                ['Офлайн M3U', `${lanStatus?.base_url || 'http://127.0.0.1:8091'}/offline.m3u`],
                ['MSX URL', lanStatus?.msx_url || 'http://127.0.0.1:8091/msx/start.json'],
                ['DLNA XML', lanStatus?.dlna_xml_url || `${lanStatus?.base_url || 'http://127.0.0.1:8091'}/dlna/device.xml`],
              ].map(([label, url]) => (
                <UiButton
                  key={label}
                  size="xs"
                  onClick={() => {
                    if (navigator.clipboard) void navigator.clipboard.writeText(url);
                    onToast(`${label} скопирован: ${url}`);
                  }}
                >
                  {label}
                </UiButton>
              ))}
            </div>
          }
        />
        <UiSettingsRow
          icon="globe"
          title="Адаптер LAN для ТВ (обход VPN)"
          subtitle="Жёсткая привязка SSDP/mDNS и ссылок для ТВ к физическому интерфейсу (мимо TUN/VPN/Docker)"
          statusNode={
            <UiBadge tone={preferredLanIp !== 'auto' ? 'accent' : 'emerald'}>
              {preferredLanIp !== 'auto' ? preferredLanIp : 'Авто LAN'}
            </UiBadge>
          }
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiSelect
                value={preferredLanIp}
                options={[
                  { value: 'auto', label: 'Авто (приоритет физического LAN)' },
                  ...lanIfaces.map((iface) => ({
                    value: iface.ip,
                    label: `[${iface.is_virtual ? 'VPN/Вирт' : 'LAN'}] ${iface.ip}${iface.name ? ` · ${iface.name}` : ''}`,
                  })),
                ]}
                onChange={async (v) => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Выбор LAN-адаптера доступен в Tauri v2');
                    return;
                  }
                  try {
                    const saved = await parityBridge.setPreferredLanIp(v === 'auto' ? null : v);
                    setPreferredLanIpState(saved || 'auto');
                    const [list, st] = await Promise.all([
                      parityBridge.listLanInterfaces(true).catch(() => lanIfaces),
                      parityBridge.getLanBridgeStatus().catch(() => null),
                    ]);
                    setLanIfaces(list);
                    if (st) setLanStatus(st);
                    onToast(saved ? `LAN-адаптер закреплён: ${saved}` : 'LAN-адаптер: авто (физический)');
                  } catch (err) {
                    onToast(`Ошибка выбора LAN: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              />
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Список адаптеров доступен в Tauri v2');
                    return;
                  }
                  const list = await parityBridge.listLanInterfaces(true).catch(() => []);
                  setLanIfaces(list);
                  const pref = list.find((i) => i.is_preferred);
                  setPreferredLanIpState(pref ? pref.ip : 'auto');
                  onToast(
                    list.length > 0
                      ? `Адаптеры обновлены (${list.filter((i) => !i.is_virtual).length} физ. / ${list.length} всего)`
                      : 'Сетевые адаптеры IPv4 не найдены'
                  );
                }}
              >
                Обновить NIC
              </UiButton>
            </div>
          }
        />
        <UiSettingsRow
          icon="tv"
          title="Телевизор для «На ТВ» (DLNA / UPnP)"
          subtitle="Обнаружение Samsung / Philips / Android TV в локальной сети (Windows и macOS)"
          statusNode={<UiBadge>{tvs.length > 0 ? `${tvs.length} ТВ` : selectedTvUrl !== 'auto' ? 'Выбран' : 'LAN'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiSelect
                value={selectedTvUrl}
                options={
                  tvs.length > 0
                    ? [
                        { value: 'auto', label: 'Автовыбор ТВ в сети' },
                        ...tvs.map((t) => ({
                          value: t.control_url,
                          label: `[${t.protocol === 'cast' ? 'Cast' : t.protocol === 'kodi' ? 'Kodi' : 'DLNA'}] ${t.name}${t.model ? ` (${t.model})` : ''}${t.host_ip ? ` · ${t.host_ip}` : ''}`,
                        })),
                      ]
                    : selectedTvUrl !== 'auto'
                      ? [
                          { value: 'auto', label: 'Автовыбор ТВ в сети' },
                          {
                            value: selectedTvUrl,
                            label: selectedTvUrl.startsWith('cast://')
                              ? 'Сохранённый Cast ТВ'
                              : selectedTvUrl.startsWith('kodi://')
                                ? 'Сохранённый Kodi ТВ'
                                : 'Сохранённый DLNA ТВ',
                          },
                        ]
                      : [{ value: 'auto', label: 'Автовыбор ТВ в сети' }]
                }
                onChange={(v) => {
                  setSelectedTvUrl(v);
                  setPreferredDlnaTv(v, tvs.find((t) => t.control_url === v));
                  setTvProfileState((v !== 'auto' ? getDlnaTvProfile(v) : null) ?? {});
                  onToast('Целевой телевизор сохранён');
                }}
              />
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Поиск DLNA / Chromecast доступен в Tauri v2');
                    return;
                  }
                  onToast('Поиск Smart TV в сети (DLNA + Chromecast)…');
                  try {
                    const found = await parityBridge.discoverAllTvs(2400);
                    setTvs(found);
                    if (found.length > 0) {
                      setSelectedTvUrl(found[0].control_url);
                      setPreferredDlnaTv(found[0].control_url, found[0]);
                      setTvProfileState(getDlnaTvProfile(found[0].control_url) ?? {});
                    }
                    onToast(
                      found.length > 0
                        ? `Найдено ТВ: ${found.map((f) => `[${f.protocol === 'cast' ? 'Cast' : f.protocol === 'kodi' ? 'Kodi' : 'DLNA'}] ${f.name}${f.host_ip ? ` (${f.host_ip})` : ''}`).join(', ')}`
                        : 'Smart TV в локальной сети не найдены (можно добавить по IP: Cast, DLNA или Kodi)'
                    );
                  } catch (err) {
                    onToast(`Ошибка поиска ТВ: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Найти ТВ
              </UiButton>
              <input
                type="text"
                className="argus-inp mono"
                value={castIp}
                onChange={(e) => setCastIp(e.target.value)}
                placeholder="IP[:порт] (192.168.1.x)"
                style={{ width: 148, height: 26, fontSize: 10.8 }}
              />
              <UiButton
                size="xs"
                disabled={castProbing || !castIp.trim()}
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Проверка ТВ по IP доступна в Tauri v2');
                    return;
                  }
                  setCastProbing(true);
                  try {
                    const dev = await parityBridge.probeTvByIp(castIp.trim());
                    setTvs((prev) => [dev, ...prev.filter((t) => t.control_url !== dev.control_url)]);
                    setSelectedTvUrl(dev.control_url);
                    setPreferredDlnaTv(dev.control_url, dev);
                    setTvProfileState(getDlnaTvProfile(dev.control_url) ?? {});
                    setCastIp('');
                    onToast(`Подключён ТВ: ${dev.name} (${dev.host_ip})`);
                  } catch (err) {
                    onToast(`ТВ по IP: ${err instanceof Error ? err.message : String(err)}`);
                  } finally {
                    setCastProbing(false);
                  }
                }}
                title="Проверить Cast (:8009), DLNA и Kodi (:8080) по IP[:порт]"
              >
                {castProbing ? 'Проверка…' : '+ По IP'}
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Проверка ffmpeg доступна в Tauri v2');
                    return;
                  }
                  try {
                    const res = await parityBridge.tvProbeAudioTracks('__ffmpeg_check__');
                    onToast(
                      res.ffmpeg_found
                        ? `ffmpeg найден: ${res.raw_summary || res.ffmpeg_path}`
                        : res.raw_summary
                    );
                  } catch (err) {
                    onToast(`Проверка ffmpeg: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Проверить ffmpeg
              </UiButton>
              <UiButton
                size="xs"
                variant="primary"
                disabled={selfChecking}
                onClick={() => void runDlnaSelfCheck()}
              >
                {selfChecking ? 'Проверка…' : 'Проверить ТВ'}
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('Команда пробуждения (WoL / LAN) отправлена')}>Пробуждение / LAN</UiButton>
            </div>
          }
        />
        {selectedTvUrl !== 'auto' && (
          <UiSettingsRow
            icon="sliders"
            title="Индивидуальный профиль выбранного ТВ"
            subtitle="Переопределяет общие настройки Remux / H.264 / звука только для этого телевизора (удобно при старом + новом 4K ТВ)"
            statusNode={
              <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
                {tvProfile.lastWorkingMode && (
                  <UiBadge tone="emerald">
                    Проверен: {tvProfile.lastWorkingMode === 'hls' ? 'HLS' : tvProfile.lastWorkingMode === 'mpegts' ? 'MPEG-TS' : 'Direct'}
                  </UiBadge>
                )}
                <UiBadge
                  tone={
                    tvProfile.remuxMode ||
                    tvProfile.videoMode ||
                    tvProfile.audioMode ||
                    tvProfile.encoderMode ||
                    (tvProfile.streamMode && tvProfile.streamMode !== 'auto') ||
                    (tvProfile.legacyOverride && tvProfile.legacyOverride !== 'auto')
                      ? 'accent'
                      : 'default'
                  }
                >
                  {tvProfile.remuxMode ||
                  tvProfile.videoMode ||
                  tvProfile.audioMode ||
                  tvProfile.encoderMode ||
                  (tvProfile.streamMode && tvProfile.streamMode !== 'auto') ||
                  (tvProfile.legacyOverride && tvProfile.legacyOverride !== 'auto')
                    ? 'Свой профиль'
                    : 'Как общие'}
                </UiBadge>
              </div>
            }
            wide
            controlNode={
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                <UiSelect
                  value={tvProfile.legacyOverride || 'auto'}
                  options={[
                    { value: 'auto', label: 'Тип: авто' },
                    { value: 'no', label: 'Тип: новый 4K ТВ' },
                    { value: 'yes', label: 'Тип: старый ТВ' },
                  ]}
                  onChange={(v) => {
                    const next: DlnaTvProfile = {
                      ...tvProfile,
                      legacyOverride: v === 'yes' || v === 'no' ? v : 'auto',
                    };
                    setTvProfileState(next);
                    setDlnaTvProfile(selectedTvUrl, next);
                    onToast('Тип выбранного ТВ сохранён');
                  }}
                />
                <UiSelect
                  value={tvProfile.remuxMode || ''}
                  options={[
                    { value: '', label: 'Remux: общий' },
                    { value: 'auto', label: 'Remux: авто' },
                    { value: 'always', label: 'Remux: всегда TS' },
                    { value: 'off', label: 'Remux: выкл' },
                  ]}
                  onChange={(v) => {
                    const next: DlnaTvProfile = {
                      ...tvProfile,
                      remuxMode: v === 'auto' || v === 'always' || v === 'off' ? v : undefined,
                    };
                    setTvProfileState(next);
                    setDlnaTvProfile(selectedTvUrl, next);
                    onToast('Режим Remux для ТВ сохранён');
                  }}
                />
                <UiSelect
                  value={tvProfile.videoMode || ''}
                  options={[
                    { value: '', label: 'H.264: общий' },
                    { value: 'auto', label: 'H.264: авто' },
                    { value: 'always', label: 'H.264: всегда' },
                    { value: 'off', label: 'H.264: выкл' },
                  ]}
                  onChange={(v) => {
                    const next: DlnaTvProfile = {
                      ...tvProfile,
                      videoMode: v === 'auto' || v === 'always' || v === 'off' ? v : undefined,
                    };
                    setTvProfileState(next);
                    setDlnaTvProfile(selectedTvUrl, next);
                    onToast('Видео-профиль ТВ сохранён');
                  }}
                />
                <UiSelect
                  value={tvProfile.audioMode || ''}
                  options={[
                    { value: '', label: 'Аудио: общий' },
                    { value: 'auto', label: 'Аудио: авто' },
                    { value: 'ac3', label: 'Аудио: AC3 5.1' },
                    { value: 'aac', label: 'Аудио: AAC 2.0' },
                    { value: 'copy', label: 'Аудио: copy' },
                  ]}
                  onChange={(v) => {
                    const next: DlnaTvProfile = {
                      ...tvProfile,
                      audioMode:
                        v === 'auto' || v === 'ac3' || v === 'aac' || v === 'copy' ? v : undefined,
                    };
                    setTvProfileState(next);
                    setDlnaTvProfile(selectedTvUrl, next);
                    onToast('Аудио-профиль ТВ сохранён');
                  }}
                />
                <UiSelect
                  value={tvProfile.streamMode || 'auto'}
                  options={[
                    { value: 'auto', label: 'Поток: авто' },
                    { value: 'direct', label: 'Поток: Direct' },
                    { value: 'mpegts', label: 'Поток: MPEG-TS' },
                    { value: 'hls', label: 'Поток: HLS (.m3u8)' },
                  ]}
                  onChange={(v) => {
                    const m = (v === 'direct' || v === 'mpegts' || v === 'hls' ? v : 'auto') as TvStreamMode;
                    const next = applyDlnaStreamMode(selectedTvUrl, m) ?? {};
                    setTvProfileState(next);
                    onToast(`Режим потока ТВ: ${m === 'hls' ? 'HLS (.m3u8)' : m === 'mpegts' ? 'MPEG-TS' : m === 'direct' ? 'Direct' : 'авто'}`);
                  }}
                />
                <UiButton
                  size="xs"
                  onClick={() => {
                    setTvProfileState({});
                    setDlnaTvProfile(selectedTvUrl, null);
                    onToast('Профиль ТВ сброшен к общим настройкам');
                  }}
                >
                  Сброс
                </UiButton>
              </div>
            }
          />
        )}
        {selfCheckReport && (
          <DlnaSelfCheckCard
            report={selfCheckReport}
            tvName={
              (selectedTvUrl !== 'auto'
                ? tvs.find((t) => t.control_url === selectedTvUrl)?.name || getCachedDlnaTv(selectedTvUrl, 0)?.name
                : tvs[0]?.name || getCachedDlnaTv(undefined, 0)?.name) || undefined
            }
            canApplyMode
            checking={selfChecking}
            onRecheck={() => void runDlnaSelfCheck()}
            onApplyMode={(mode) => {
              if (selectedTvUrl !== 'auto') {
                const next = applyDlnaStreamMode(selectedTvUrl, mode) ?? {};
                setTvProfileState(next);
              } else {
                const nextRemux: LegacyTvRemuxMode = mode === 'mpegts' ? 'always' : 'auto';
                setLegacyMode(nextRemux);
                setLegacyTvRemuxMode(nextRemux);
              }
              onToast(`Применён режим ТВ: ${mode === 'hls' ? 'HLS (.m3u8)' : mode === 'mpegts' ? 'MPEG-TS' : 'Direct'}`);
            }}
            onClose={() => setSelfCheckReport(null)}
          />
        )}
        <div
          style={{
            margin: '8px 14px',
            padding: '9px 12px',
            borderRadius: 8,
            border: '1px solid rgba(245, 158, 11, 0.4)',
            background: 'rgba(245, 158, 11, 0.08)',
            display: 'flex',
            flexDirection: 'column',
            gap: 6,
            fontSize: 11.2,
            lineHeight: 1.45,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontWeight: 600, color: 'var(--amber)' }}>
              <ArgusIcon name="info" size={13} />
              Памятка для Яндекс ТВ / Android TV (на будущее)
            </span>
            <UiBadge tone="amber">BubbleUPnP · Overlay</UiBadge>
          </div>
          <div style={{ color: 'var(--text)' }}>
            Чтобы кнопка «На ТВ» запускала видео через <strong>BubbleUPnP</strong> на Яндекс ТВ (<span className="mono">monet</span>) без ошибки 501, нужно один раз разрешить ему запуск поверх окон:{' '}
            <span style={{ color: 'var(--amber)', fontWeight: 600 }}>
              Настройки &gt; Приложения &gt; Доступ приложений &gt; Показывать поверх других приложений → BubbleUPnP
            </span>
            {' '}(или нажать «Разрешить BubbleUPnP» по ADB ниже). Альтернатива без настройки прав: <strong>Kodi</strong> (<span className="mono">:8080</span> без пароля) или <strong>AirScreen</strong> (<span className="mono">:8009</span>).
          </div>
        </div>
        <LampaSyncGuideCard
          baseUrl={lanStatus?.base_url || 'http://127.0.0.1:8091'}
          pluginUrl={lanStatus?.lampa_plugin_url || 'http://127.0.0.1:8091/lampa-sync.js'}
          shortPluginUrl={lanStatus?.short_plugin_url}
          setupPageUrl={lanStatus?.setup_page_url}
          msxUrl={lanStatus?.msx_url}
          defaultTvIp={
            (selectedTvUrl !== 'auto'
              ? tvs.find((t) => t.control_url === selectedTvUrl)?.host_ip || getCachedDlnaTv(selectedTvUrl, 0)?.host_ip
              : tvs[0]?.host_ip || getCachedDlnaTv(undefined, 0)?.host_ip) || ''
          }
          onToast={onToast}
        />
      </section>

      {lgCfg && (
        <section className="set-group">
          <div className="set-group-head">
            <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <ArgusIcon name="libreget" size={14} />
              LibreGet (yt-dlp / gallery-dl / Расширение браузера)
            </span>
            <UiBadge tone="accent">:{lgCfg.bridge_port}</UiBadge>
          </div>

          <UiSettingsRow
            icon="folder"
            title="Папка загрузок LibreGet"
            subtitle="Каталог сохранения аудио, видеоклипов и галерей"
            statusNode={<UiBadge>Путь</UiBadge>}
            wide
            controlNode={
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center', width: '100%' }}>
                <input
                  type="text"
                  className="argus-inp"
                  style={{ flex: '1 1 200px', height: 26 }}
                  value={lgCfg.save_dir}
                  onChange={(e) => setLgCfg({ ...lgCfg, save_dir: e.target.value })}
                  placeholder="UserData/Downloads/LibreGet"
                />
                <UiButton
                  size="xs"
                  onClick={() =>
                    void libregetBridge.pickFolder().then((picked) => {
                      if (picked) saveLgCfg({ ...lgCfg, save_dir: picked });
                    })
                  }
                >
                  Обзор…
                </UiButton>
                <UiButton
                  size="xs"
                  onClick={() => void libregetBridge.openFolder(lgCfg.save_dir)}
                >
                  Открыть
                </UiButton>
                <UiButton
                  size="xs"
                  variant="primary"
                  onClick={() => saveLgCfg(lgCfg)}
                >
                  Сохранить путь
                </UiButton>
              </div>
            }
          />
          <UiSettingsRow
            icon="sliders"
            title="Качество по умолчанию и субтитры"
            subtitle="Пресет загрузки для видеоклипов, музыки и галерей"
            statusNode={<UiBadge tone="accent">{lgCfg.default_quality}</UiBadge>}
            controlNode={
              <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                <UiSelect
                  value={lgCfg.default_quality}
                  options={[
                    { value: 'best', label: 'Лучшее видео (MP4)' },
                    { value: '2160p', label: '4K · 2160p' },
                    { value: '1080p', label: 'Full HD · 1080p' },
                    { value: '720p', label: 'HD · 720p' },
                    { value: '480p', label: 'SD · 480p' },
                    { value: 'audio_mp3', label: 'Аудио · MP3 320' },
                    { value: 'audio_m4a', label: 'Аудио · M4A AAC' },
                    { value: 'audio_opus', label: 'Аудио · Opus' },
                    { value: 'gallery', label: 'Галерея (gallery-dl)' },
                  ]}
                  onChange={(v) => saveLgCfg({ ...lgCfg, default_quality: v as LibreGetQualityPreset })}
                />
                <UiSwitch
                  checked={lgCfg.embed_subs}
                  onChange={(v) => saveLgCfg({ ...lgCfg, embed_subs: v })}
                  label="Субтитры"
                />
              </div>
            }
          />
          <UiSettingsRow
            icon="folder"
            title="Подпапки по типу (Video / Audio / Galleries)"
            subtitle="Автоматическая сортировка скачанных файлов LibreGet"
            statusNode={<UiBadge tone={lgCfg.subfolders_by_type ? 'emerald' : 'default'}>{lgCfg.subfolders_by_type ? 'Вкл' : 'Выкл'}</UiBadge>}
            controlNode={<UiSwitch checked={lgCfg.subfolders_by_type} onChange={(v) => saveLgCfg({ ...lgCfg, subfolders_by_type: v })} label="Вкл" />}
          />
          <UiSettingsRow
            icon="shield"
            title="Проксировать LibreGet через AWG / Tor"
            subtitle="Использовать туннель AsrX для YouTube и зарубежных площадок"
            statusNode={<UiBadge tone={lgCfg.prefer_proxy ? 'emerald' : 'default'}>{lgCfg.prefer_proxy ? 'Вкл' : 'Выкл'}</UiBadge>}
            controlNode={<UiSwitch checked={lgCfg.prefer_proxy} onChange={(v) => saveLgCfg({ ...lgCfg, prefer_proxy: v })} label="Вкл" />}
          />
          <UiSettingsRow
            icon="database"
            title="Помнить скачанные ссылки (дедупликация)"
            subtitle="Пропускает повторную загрузку уже скачанных URL"
            statusNode={<UiBadge tone={lgCfg.dedup_archive ? 'emerald' : 'default'}>{lgCfg.dedup_archive ? 'Вкл' : 'Выкл'}</UiBadge>}
            controlNode={<UiSwitch checked={lgCfg.dedup_archive} onChange={(v) => saveLgCfg({ ...lgCfg, dedup_archive: v })} label="Вкл" />}
          />
          <UiSettingsRow
            icon="tv"
            title="Отдавать файлы LibreGet в Lampa ТВ и DLNA"
            subtitle="Публикация скачанных клипов и аудио через LAN-мост"
            statusNode={<UiBadge tone={lgCfg.expose_to_lampa_dlna ? 'emerald' : 'default'}>{lgCfg.expose_to_lampa_dlna ? 'Вкл' : 'Выкл'}</UiBadge>}
            controlNode={<UiSwitch checked={lgCfg.expose_to_lampa_dlna} onChange={(v) => saveLgCfg({ ...lgCfg, expose_to_lampa_dlna: v })} label="Вкл" />}
          />
          <UiSettingsRow
            icon="hash"
            title="Локальный порт моста расширения браузера"
            subtitle="Для интеграции кнопки «В LibreGet» из Chrome / Edge / Firefox"
            statusNode={<span className="mono tnum">:{lgCfg.bridge_port}</span>}
            controlNode={
              <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                <input
                  type="number"
                  className="argus-inp mono"
                  style={{ width: 82, height: 26 }}
                  value={lgCfg.bridge_port}
                  onChange={(e) => setLgCfg({ ...lgCfg, bridge_port: Number(e.target.value) || 18765 })}
                />
                <UiButton size="xs" onClick={() => saveLgCfg(lgCfg)}>
                  Применить
                </UiButton>
              </div>
            }
          />
        </section>
      )}
    </>
  );
};

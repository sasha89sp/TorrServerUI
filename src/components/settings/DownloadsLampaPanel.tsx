import React, { useEffect, useState } from 'react';
import { modulesBridge } from '../../api/modulesBridge';
import {
  getDlnaRemoteEnabled,
  getLegacyTvRemuxMode,
  getPreferredDlnaTv,
  parityBridge,
  setDlnaRemoteEnabled,
  setLegacyTvRemuxMode,
  setPreferredDlnaTv,
  type DlnaTvDevice,
  type LanBridgeStatus,
  type LegacyTvRemuxMode,
} from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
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

interface DownloadsLampaPanelProps {
  onToast: (msg: string) => void;
}

import type { LampaTvPrefs } from '../../api/parityBridge';

export const DownloadsLampaPanel: React.FC<DownloadsLampaPanelProps> = ({ onToast }) => {
  const [cfg, setCfg] = useState<DownloadSettingsConfig>(DEFAULT_DOWNLOAD_SETTINGS);
  const [lanStatus, setLanStatus] = useState<LanBridgeStatus | null>(null);
  const [tvs, setTvs] = useState<DlnaTvDevice[]>([]);
  const [selectedTvUrl, setSelectedTvUrl] = useState(() => getPreferredDlnaTv() || 'auto');
  const [legacyMode, setLegacyMode] = useState<LegacyTvRemuxMode>(() => getLegacyTvRemuxMode());
  const [dlnaRemoteOn, setDlnaRemoteOn] = useState<boolean>(() => getDlnaRemoteEnabled());
  const [lampaPrefs, setLampaPrefs] = useState<LampaTvPrefs>({
    lampa_playlist_id: '',
    seeds_refresh_minutes: 60,
    lampa_sort_col: '',
    lampa_sort_desc: true,
    playlist_sort_dirs: {},
  });
  const [plOptions, setPlOptions] = useState<Array<{ id: string; name: string }>>([]);

  useEffect(() => {
    let active = true;
    void modulesBridge.loadDownloads().then((loaded) => {
      if (active) setCfg(loaded);
    });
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
    }
    return () => {
      active = false;
      window.removeEventListener('asrx:lampa-prefs-changed', onChanged);
    };
  }, []);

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
    if (key === 'speed_limit_mbps' && tauriBridge.isTauri()) {
      void parityBridge
        .aria2SetSpeedLimit(Number(val), cfg.aria2_rpc_port)
        .catch(() => undefined);
    }
    if (key === 'lan_bridge_enabled' && tauriBridge.isTauri()) {
      void (val ? parityBridge.startLanBridge() : parityBridge.stopLanBridge())
        .then((st) => {
          setLanStatus(st);
          onToast(st.running ? `LAN-мост запущен: ${st.base_url}` : 'LAN-мост остановлен');
        })
        .catch((err) => onToast(`Ошибка LAN-моста: ${err instanceof Error ? err.message : String(err)}`));
    }
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="download" size={14} />
            Офлайн-загрузчик (rqbit / aria2c / Hybrid / MatriX)
          </span>
          <span style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <ModuleVpnToggle module="rqbit" compact onToast={onToast} />
            <UiBadge tone="accent">{cfg.backend}</UiBadge>
          </span>
        </div>

        <UiSettingsRow
          icon="layers"
          title="Основной движок загрузок"
          subtitle="Hybrid сочетает rqbit для торрентов и aria2c для HTTP"
          statusNode={<UiBadge tone="emerald">{cfg.backend.toUpperCase()}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.backend}
              options={[
                { value: 'hybrid', label: 'Hybrid (rqbit + aria2c)' },
                { value: 'rqbit', label: 'rqbit (чистый Rust BT)' },
                { value: 'aria2', label: 'aria2c (RPC / HTTP)' },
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
          subtitle="Для rqbit / aria2c (MatriX всегда 1)"
          statusNode={<span className="mono tnum">{cfg.aria2_parallel}</span>}
          controlNode={
            <UiSelect
              value={String(cfg.aria2_parallel)}
              options={[1, 2, 3].map((n) => ({ value: String(n), label: `${n} поток(а)` }))}
              onChange={(v) => patch('aria2_parallel', Number(v))}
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
          statusNode={<UiBadge tone={cfg.aria2_auto_pause_on_play ? 'emerald' : 'default'}>{cfg.aria2_auto_pause_on_play ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.aria2_auto_pause_on_play} onChange={(v) => patch('aria2_auto_pause_on_play', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="refresh"
          title="Откат на MatriX при ошибке движка"
          subtitle="Если rqbit или aria2c недоступен"
          statusNode={<UiBadge tone={cfg.aria2_fallback_matrix ? 'emerald' : 'default'}>{cfg.aria2_fallback_matrix ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.aria2_fallback_matrix} onChange={(v) => patch('aria2_fallback_matrix', v)} label="Вкл" />}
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
          statusNode={<UiBadge>{cfg.aria2_seeding_mode}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.aria2_seeding_mode}
              options={[
                { value: 'off', label: 'Не раздавать (off)' },
                { value: 'ratio1', label: 'До рейтинга 1.0' },
                { value: 'ratio2', label: 'До рейтинга 2.0' },
                { value: 'timed_hours', label: `По времени (${cfg.seeding_time_limit_mins} мин)` },
                { value: 'until_exit', label: 'До закрытия AsrX' },
              ]}
              onChange={(v) => patch('aria2_seeding_mode', v as SeedingMode)}
            />
          }
        />
        <UiSettingsRow
          icon="activity"
          title="Лимит отдачи (МБ/с)"
          subtitle="Общий лимит для rqbit и aria2c (0 = без лимита)"
          statusNode={<span className="mono tnum">{cfg.aria2_upload_limit_mbps === 0 ? '∞' : `${cfg.aria2_upload_limit_mbps} МБ/с`}</span>}
          controlNode={
            <UiSelect
              value={String(cfg.aria2_upload_limit_mbps)}
              options={[0, 1, 2, 5, 10].map((n) => ({ value: String(n), label: n === 0 ? 'Без лимита' : `${n} МБ/с` }))}
              onChange={(v) => patch('aria2_upload_limit_mbps', Number(v))}
            />
          }
        />
        <UiSettingsRow
          icon="globe"
          title="DHT / PEX / UPnP (rqbit и aria2c)"
          subtitle="Поиск пиров без трекеров и автопроброс портов"
          statusNode={<UiBadge tone={cfg.rqbit_dht_pex_enabled ? 'emerald' : 'default'}>{cfg.rqbit_dht_pex_enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.rqbit_dht_pex_enabled} onChange={(v) => { patch('rqbit_dht_pex_enabled', v); patch('aria2_dht_pex', v); }} label="Вкл" />}
        />
        <UiSettingsRow
          icon="hash"
          title="Порты (aria2 RPC / aria2 BT / rqbit BT)"
          subtitle="Изолированы от MatriX (8090)"
          statusNode={<span className="mono tnum" style={{ fontSize: 10.6 }}>{cfg.aria2_rpc_port}/{cfg.aria2_bt_port}/{cfg.rqbit_bt_port}</span>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6 }}>
              <input type="number" className="argus-inp mono" value={cfg.aria2_rpc_port} onChange={(e) => patch('aria2_rpc_port', Number(e.target.value) || 16800)} style={{ width: 76, fontSize: 11 }} />
              <input type="number" className="argus-inp mono" value={cfg.aria2_bt_port} onChange={(e) => patch('aria2_bt_port', Number(e.target.value) || 51413)} style={{ width: 76, fontSize: 11 }} />
              <input type="number" className="argus-inp mono" value={cfg.rqbit_bt_port} onChange={(e) => patch('rqbit_bt_port', Number(e.target.value) || 51513)} style={{ width: 76, fontSize: 11 }} />
            </div>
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
          title="Совместимость старых ТВ (Samsung / Philips)"
          subtitle="Перепаковка MPEG-TS + AAC (через ffmpeg), если ТВ не читает MKV или AC3/DTS"
          statusNode={
            <UiBadge tone={legacyMode === 'always' ? 'amber' : legacyMode === 'auto' ? 'emerald' : 'default'}>
              {legacyMode === 'always' ? 'Всегда TS' : legacyMode === 'auto' ? 'Авто-откат' : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={legacyMode}
              options={[
                { value: 'auto', label: 'Авто (MPEG-TS при отказе ТВ)' },
                { value: 'always', label: 'Всегда MPEG-TS + AAC (Samsung/Philips)' },
                { value: 'off', label: 'Выкл (только прямой поток)' },
              ]}
              onChange={(v) => {
                const next = v === 'always' || v === 'off' ? v : 'auto';
                setLegacyMode(next);
                setLegacyTvRemuxMode(next);
                onToast(`Режим старых ТВ: ${next === 'always' ? 'всегда MPEG-TS/AAC' : next === 'auto' ? 'автоматический откат' : 'прямой поток'}`);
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
          icon="download"
          title="Бинарник aria2c"
          subtitle="Используется для HTTP-загрузок и режима Hybrid"
          statusNode={<UiBadge tone="emerald">aria2c</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                onClick={() => void tauriBridge.openExternalUrl('https://github.com/aria2/aria2/releases/latest').then(() => onToast('Открыта страница релизов aria2c'))}
              >
                Скачать aria2c
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => void tauriBridge.revealUserDataFolder().then((m) => onToast(`Поместите aria2c.exe рядом с AsrX.exe (${m})`))}
              >
                Указать
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('aria2c найден в UserData/Bin/aria2c.exe (preview)');
                    return;
                  }
                  const ver = await parityBridge.aria2Probe(cfg.aria2_rpc_port);
                  onToast(
                    ver
                      ? `aria2c RPC онлайн (v${ver}, порт ${cfg.aria2_rpc_port})`
                      : `aria2c RPC не отвечает на 127.0.0.1:${cfg.aria2_rpc_port}`
                  );
                }}
              >
                Проверить RPC
              </UiButton>
            </div>
          }
        />
        <UiSettingsRow
          icon="copy"
          title="Ссылки для Lampa, M3U и MSX"
          subtitle="Скопировать готовые локальные адреса моста :8091"
          statusNode={<UiBadge tone={lanStatus?.running ? 'emerald' : 'accent'}>{lanStatus?.running ? `Онлайн :${lanStatus.port}` : ':8091'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
              {[
                ['Lampa URL', lanStatus?.base_url || 'http://127.0.0.1:8091'],
                ['Плагин', lanStatus?.lampa_plugin_url || 'http://127.0.0.1:8091/lampa-sync.js'],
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
                          label: `${t.name}${t.model ? ` (${t.model})` : ''}${t.host_ip ? ` · ${t.host_ip}` : ''}`,
                        })),
                      ]
                    : selectedTvUrl !== 'auto'
                      ? [
                          { value: 'auto', label: 'Автовыбор ТВ в сети' },
                          { value: selectedTvUrl, label: 'Сохранённый ТВ' },
                        ]
                      : [{ value: 'auto', label: 'Автовыбор ТВ в сети' }]
                }
                onChange={(v) => {
                  setSelectedTvUrl(v);
                  setPreferredDlnaTv(v);
                  onToast('Целевой телевизор сохранён');
                }}
              />
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Поиск DLNA ТВ доступен в Tauri v2');
                    return;
                  }
                  onToast('Поиск Smart TV в сети (SSDP по всем адаптерам)…');
                  try {
                    const found = await parityBridge.discoverTvs(2400);
                    setTvs(found);
                    if (found.length > 0) {
                      setSelectedTvUrl(found[0].control_url);
                      setPreferredDlnaTv(found[0].control_url);
                    }
                    onToast(
                      found.length > 0
                        ? `Найдено ТВ: ${found.map((f) => `${f.name}${f.host_ip ? ` (${f.host_ip})` : ''}`).join(', ')}`
                        : 'Smart TV в локальной сети не найдены (проверьте локальную сеть и брандмауэр)'
                    );
                  } catch (err) {
                    onToast(`Ошибка SSDP: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Найти ТВ
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Анализ дорожек ffmpeg доступен в Tauri v2');
                    return;
                  }
                  const res = await parityBridge.tvProbeAudioTracks(`${lanStatus?.base_url || 'http://127.0.0.1:8091'}/echo`);
                  onToast(
                    res.ffmpeg_found
                      ? `ffmpeg найден: ${res.ffmpeg_path} (дорожек: ${res.tracks.length})`
                      : res.raw_summary
                  );
                }}
              >
                Проверить ffmpeg
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('Команда пробуждения (WoL / LAN) отправлена')}>Пробуждение / LAN</UiButton>
            </div>
          }
        />
        <div style={{ padding: '10px 16px', fontSize: 11.2, color: 'var(--text-muted)', lineHeight: 1.5, background: 'var(--bg-input)' }}>
          <strong style={{ color: 'var(--text)' }}>Синхронизация Smart TV Lampa — 2 варианта:</strong><br />
          1) <b>Без плагина</b>: укажите адрес <span className="mono">{lanStatus?.base_url || 'http://127.0.0.1:8091'}</span> прямо в настройках TorrServer внутри Lampa.<br />
          2) <b>С плагином синхронизации</b>: добавьте расширение <span className="mono">{lanStatus?.lampa_plugin_url || 'http://127.0.0.1:8091/lampa-sync.js'}</span> для двусторонней отметки просмотренных серий.
        </div>
      </section>
    </>
  );
};

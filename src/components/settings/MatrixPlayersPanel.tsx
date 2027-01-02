import React, { useEffect, useState } from 'react';
import { modulesBridge } from '../../api/modulesBridge';
import { parityBridge } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import {
  DEFAULT_ENGINE_SETTINGS,
  DEFAULT_PLAYER_SETTINGS,
  type BuiltinPlayerEngine,
  type EngineSettingsConfig,
  type PlayerFallbackMode,
  type PlayerSettingsConfig,
} from '../../types/modules234';
import type { MatrixProbeResult } from '../../types/stage3';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface MatrixPlayersPanelProps {
  onUrlChange: (url: string) => void;
  onToast: (msg: string) => void;
}

export const MatrixPlayersPanel: React.FC<MatrixPlayersPanelProps> = ({ onUrlChange, onToast }) => {
  const [eng, setEng] = useState<EngineSettingsConfig>(DEFAULT_ENGINE_SETTINGS);
  const [player, setPlayer] = useState<PlayerSettingsConfig>(DEFAULT_PLAYER_SETTINGS);
  const [probe, setProbe] = useState<MatrixProbeResult | null>(null);
  const [lanIp, setLanIp] = useState('127.0.0.1');
  const [latestTag, setLatestTag] = useState<string | null>(null);
  const [guideOpen, setGuideOpen] = useState(false);
  const [autoResume, setAutoResume] = useState(true);
  const [detectedPlayers, setDetectedPlayers] = useState<{ name: string; path: string; kind: string }[]>([]);
  const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform || navigator.userAgent);

  useEffect(() => {
    let active = true;
    void Promise.all([
      modulesBridge.loadEngine(),
      modulesBridge.loadPlayer(),
      parityBridge.getPlayerAutoResume(),
      tauriBridge.detectExternalPlayers().catch(() => []),
    ]).then(([e, p, ar, detected]) => {
      if (!active) return;
      setEng(e);
      setPlayer(p);
      setAutoResume(ar !== false);
      setDetectedPlayers(detected);
      const url = e.mode === 'local' ? `http://127.0.0.1:${e.port}` : e.remote_url;
      if (tauriBridge.isTauri()) {
        void tauriBridge.probeMatrix(url).then((res) => {
          if (active) setProbe(res);
        });
      }
    });
    if (tauriBridge.isTauri()) {
      void parityBridge.getLanBridgeStatus().then((st) => {
        if (active && st?.lan_ip) setLanIp(st.lan_ip);
      });
    }
    return () => {
      active = false;
    };
  }, []);

  const patchEng = <K extends keyof EngineSettingsConfig>(key: K, val: EngineSettingsConfig[K]) => {
    const next = { ...eng, [key]: val };
    setEng(next);
    void modulesBridge.saveEngine(next);
    if (key === 'port' && next.mode === 'local') {
      onUrlChange(`http://127.0.0.1:${next.port}`);
    } else if (key === 'remote_url' && next.mode === 'remote') {
      onUrlChange(next.remote_url);
    } else if (key === 'mode') {
      onUrlChange(next.mode === 'local' ? `http://127.0.0.1:${next.port}` : next.remote_url);
    }
  };

  useEffect(() => {
    const onSync = (e: Event) => {
      const detail = (e as CustomEvent<{ cfg?: PlayerSettingsConfig }>).detail;
      if (detail?.cfg) setPlayer(detail.cfg);
    };
    window.addEventListener('asrx:player-settings-changed', onSync);
    return () => window.removeEventListener('asrx:player-settings-changed', onSync);
  }, []);

  const patchPlayer = <K extends keyof PlayerSettingsConfig>(key: K, val: PlayerSettingsConfig[K]) => {
    const next = { ...player, [key]: val };
    setPlayer(next);
    void modulesBridge.savePlayer(next);
    window.dispatchEvent(
      new CustomEvent('asrx:player-settings-changed', {
        detail: {
          cfg: next,
          ...(key === 'use_embedded_player'
            ? { playerMode: val ? 'embedded_mpv' : 'external_exe' }
            : {}),
          ...(key === 'custom_exe_path'
            ? { customPath: String(val ?? '') }
            : {}),
        },
      })
    );
  };

  const activeUrl = eng.mode === 'local' ? `http://127.0.0.1:${eng.port}` : eng.remote_url;

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="bolt" size={14} />
            Движок TorrServer MatriX
          </span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'nowrap' }}>
            <UiButton
              size="xs"
              variant="primary"
              onClick={async () => {
                const res = await tauriBridge.probeMatrix(activeUrl);
                setProbe(res);
                onToast(res.online ? `MatriX Online: ${res.version} (${res.ping_ms} мс)` : `Недоступен: ${res.error || 'ошибка'}`);
              }}
            >
              Проверить
            </UiButton>
            <UiButton size="xs" onClick={() => void tauriBridge.openExternalUrl(activeUrl).then(() => onToast('Web UI открыт в браузере'))}>
              Web UI
            </UiButton>
            <UiButton size="xs" onClick={async () => onToast(await modulesBridge.dropMatrixCache())}>
              Сбросить кеш RAM
            </UiButton>
          </div>
        </div>

        <UiSettingsRow
          icon="refresh"
          title="Синхронизация и обновления MatriX"
          subtitle="Чтение актуальной конфигурации с сервера и проверка релизов YouROK/TorrServer"
          statusNode={<UiBadge tone="accent">API</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Чтение /settings доступно в Tauri v2');
                    return;
                  }
                  try {
                    const loaded = await modulesBridge.pullEngineFromMatrix();
                    setEng(loaded);
                    onToast(`Считано с MatriX: кеш ${loaded.cache_size_mb} МБ, preload ${loaded.preload_pct}%`);
                  } catch (err) {
                    onToast(`Ошибка чтения: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Считать с сервера
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Проверка обновлений MatriX доступна в Tauri v2');
                    return;
                  }
                  try {
                    const rel = await modulesBridge.checkMatrixLatestRelease();
                    if (rel.error) {
                      onToast(`Ошибка проверки MatriX: ${rel.error}`);
                      return;
                    }
                    setLatestTag(rel.tag_name || null);
                    onToast(`Последний релиз YouROK/TorrServer: ${rel.tag_name || '—'}`);
                  } catch (err) {
                    onToast(`Ошибка GitHub: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Проверить обновления
              </UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="layers"
          title="Версия бинарника MatriX"
          subtitle="Управление локальным TorrServer.exe (YouROK/TorrServer)"
          statusNode={<UiBadge tone={probe?.online ? 'emerald' : 'default'}>{latestTag ? `${probe?.version || '—'} → ${latestTag}` : probe?.version || 'Не опрошен'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                onClick={() => void tauriBridge.openExternalUrl('https://github.com/YouROK/TorrServer/releases/latest').then(() => onToast('Открыта страница релизов YouROK/TorrServer'))}
              >
                Скачать / Обновить
              </UiButton>
              <UiButton
                size="xs"
                title="Открыть папку рядом с AsrX.exe / UserData для замены TorrServer.exe"
                onClick={() => void tauriBridge.revealUserDataFolder().then((m) => onToast(`Замените TorrServer.exe вручную рядом с AsrX.exe (${m})`))}
              >
                Папка .exe
              </UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="copy"
          title="Быстрое копирование адресов"
          subtitle="Local, LAN и URL для приложения Lampa на Smart TV"
          statusNode={<UiBadge>URL</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <UiButton size="xs" onClick={() => { if (navigator.clipboard) void navigator.clipboard.writeText(`http://127.0.0.1:${eng.port}`); onToast('Local URL скопирован'); }}>Копир. Local</UiButton>
              <UiButton size="xs" onClick={() => { const u = `http://${lanIp}:${eng.port}`; if (navigator.clipboard) void navigator.clipboard.writeText(u); onToast(`LAN URL скопирован: ${u}`); }}>Копир. LAN</UiButton>
              <UiButton size="xs" title="Копирует адрес плагина LAN-моста Lampa (порт 8091)" onClick={() => { const u = `http://${lanIp}:8091`; if (navigator.clipboard) void navigator.clipboard.writeText(u); onToast(`Lampa URL скопирован: ${u}`); }}>Копир. Lampa</UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="hard-drive"
          title="Режим работы движка"
          subtitle="Локальный процесс рядом с AsrX.exe или удалённый сервер"
          statusNode={<UiBadge tone={probe?.online ? 'emerald' : probe ? 'amber' : 'accent'}>{probe ? (probe.online ? `${probe.ping_ms} мс` : 'Offline') : eng.mode}</UiBadge>}
          controlNode={
            <UiSelect
              value={eng.mode}
              options={[
                { value: 'local', label: 'Локальный (встроенный / sidecar)' },
                { value: 'remote', label: 'Удалённый сервер (ПК / ТВ)' },
              ]}
              onChange={(v) => patchEng('mode', v as EngineSettingsConfig['mode'])}
            />
          }
        />

        {eng.mode === 'local' ? (
          <UiSettingsRow
            icon="sliders"
            title="Локальный порт MatriX"
            subtitle={`Адрес: http://127.0.0.1:${eng.port}`}
            statusNode={<UiBadge>Локальный</UiBadge>}
            controlNode={
              <input
                type="number"
                className="argus-inp mono"
                value={eng.port}
                min={1024}
                max={65535}
                onChange={(e) => patchEng('port', Math.max(1024, Math.min(65535, Number(e.target.value) || 8090)))}
                style={{ width: 120, fontSize: 11 }}
              />
            }
          />
        ) : (
          <UiSettingsRow
            icon="link"
            title="URL удалённого сервера"
            subtitle="Например: http://192.168.1.50:8090"
            statusNode={<UiBadge>Remote</UiBadge>}
            controlNode={
              <input
                type="text"
                className="argus-inp mono"
                value={eng.remote_url}
                onChange={(e) => patchEng('remote_url', e.target.value)}
                style={{ width: '100%', fontSize: 11 }}
              />
            }
          />
        )}

        <UiSettingsRow
          icon="lock"
          title="Basic Auth логин"
          subtitle="Если включена авторизация на сервере MatriX"
          statusNode={<UiBadge>{eng.basic_auth_user ? 'Задан' : 'Нет'}</UiBadge>}
          controlNode={
            <input
              type="text"
              className="argus-inp mono"
              value={eng.basic_auth_user}
              onChange={(e) => patchEng('basic_auth_user', e.target.value)}
              placeholder="Логин (опционально)"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />

        <div style={{ padding: '8px 16px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, borderBottom: '1px solid var(--border)', fontSize: 11.2, color: 'var(--text-muted)' }}>
          <span>Чтобы LAN-адрес для Lampa / Smart TV не менялся после перезагрузки роутера:</span>
          <div style={{ display: 'flex', gap: 6 }}>
            <UiButton size="xs" onClick={() => void tauriBridge.openExternalUrl('http://192.168.1.1')}>
              Открыть роутер
            </UiButton>
            <UiButton size="xs" onClick={() => setGuideOpen((v) => !v)}>
              {guideOpen ? 'Скрыть памятку' : 'Как закрепить IP?'}
            </UiButton>
          </div>
        </div>
        {guideOpen && (
          <div style={{ padding: '10px 16px', fontSize: 11.2, color: 'var(--text-dim)', lineHeight: 1.5, borderBottom: '1px solid var(--border)' }}>
            1. Откройте настройки роутера (обычно 192.168.1.1 или 192.168.0.1).<br />
            2. Перейдите в «Локальная сеть / DHCP / Привязка IP к MAC (Static Lease)».<br />
            3. Закрепите текущий ПК, чтобы Smart TV всегда находил MatriX по одному адресу.
          </div>
        )}
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Тюнинг памяти, предзагрузки и синхронизации MatriX</span>
          <UiButton
            size="xs"
            variant="primary"
            onClick={async () => {
              try {
                onToast(await modulesBridge.pushEngineToMatrix(eng));
              } catch (err) {
                onToast(err instanceof Error ? err.message : String(err));
              }
            }}
          >
            Применить в MatriX
          </UiButton>
        </div>

        <UiSettingsRow
          icon="database"
          title="Кеш RAM (МБ)"
          subtitle="Объём кольцевого буфера потока"
          statusNode={<UiBadge>Буфер</UiBadge>}
          controlNode={
            <UiSelect
              value={String(eng.cache_size_mb)}
              options={[32, 64, 128, 256, 512].map((n) => ({ value: String(n), label: `${n} МБ` }))}
              onChange={(v) => patchEng('cache_size_mb', Number(v))}
            />
          }
        />
        <UiSettingsRow
          icon="activity"
          title="Предзагрузка (Preload)"
          subtitle="Доля буфера перед стартом видео"
          statusNode={<UiBadge>Старт</UiBadge>}
          controlNode={
            <UiSelect
              value={String(eng.preload_pct)}
              options={[25, 50, 75, 100].map((n) => ({ value: String(n), label: `${n}%` }))}
              onChange={(v) => patchEng('preload_pct', Number(v))}
            />
          }
        />
        <UiSettingsRow
          icon="zap"
          title="Опережение (Read-ahead)"
          subtitle="Сколько буфера держать впереди позиции"
          statusNode={<UiBadge>Вперёд</UiBadge>}
          controlNode={
            <UiSelect
              value={String(eng.readahead_pct)}
              options={[50, 80, 95].map((n) => ({ value: String(n), label: `${n}%` }))}
              onChange={(v) => patchEng('readahead_pct', Number(v))}
            />
          }
        />
        <UiSettingsRow
          icon="layers"
          title="Лимит соединений (пиров)"
          subtitle="Максимальное число активных подключений"
          statusNode={<UiBadge>Пиры</UiBadge>}
          controlNode={
            <UiSelect
              value={String(eng.connections_limit)}
              options={[15, 25, 50, 100].map((n) => ({ value: String(n), label: `${n}` }))}
              onChange={(v) => patchEng('connections_limit', Number(v))}
            />
          }
        />
        <UiSettingsRow
          icon="hard-drive"
          title="Кешировать на диск вместо RAM"
          subtitle="Полезно на ПК с малым объёмом ОЗУ"
          statusNode={<UiBadge tone={eng.use_disk_cache ? 'amber' : 'default'}>{eng.use_disk_cache ? 'Диск' : 'RAM'}</UiBadge>}
          controlNode={<UiSwitch checked={eng.use_disk_cache} onChange={(v) => patchEng('use_disk_cache', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="tv"
          title="Встроенный DLNA сервер MatriX"
          subtitle="Для старых Smart TV без приложения Lampa"
          statusNode={<UiBadge tone={eng.dlna ? 'emerald' : 'default'}>{eng.dlna ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={eng.dlna} onChange={(v) => patchEng('dlna', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="shield"
          title="Экономия ОЗУ Go (GOGC=50 + GOMEMLIMIT)"
          subtitle="Ограничивает кучу Go и ускоряет возврат памяти ОС локальным MatriX"
          statusNode={<UiBadge tone={eng.low_memory_mode ? 'emerald' : 'default'}>{eng.low_memory_mode ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={eng.low_memory_mode} onChange={(v) => patchEng('low_memory_mode', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="search"
          title="Встроенная база RuTor внутри MatriX"
          subtitle={eng.rutor_search ? 'Внимание: занимает ~450–650 МБ ОЗУ!' : 'Отключена (экономит ~500 МБ ОЗУ)'}
          statusNode={<UiBadge tone={eng.rutor_search ? 'amber' : 'emerald'}>{eng.rutor_search ? 'Тяжёлая' : 'Экономия'}</UiBadge>}
          controlNode={<UiSwitch checked={eng.rutor_search} onChange={(v) => patchEng('rutor_search', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="globe"
          title="Поддержка IPv6"
          subtitle="Включать только при полноценном IPv6 у провайдера"
          statusNode={<UiBadge>{eng.ipv6 ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={eng.ipv6} onChange={(v) => patchEng('ipv6', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="clock"
          title="Интервал обновления сидов (сек)"
          subtitle="0 = отключить периодический опрос UDP"
          statusNode={<UiBadge>UDP</UiBadge>}
          controlNode={
            <input
              type="number"
              className="argus-inp mono"
              value={eng.seeds_refresh_interval_secs}
              min={0}
              max={600}
              onChange={(e) => patchEng('seeds_refresh_interval_secs', Math.max(0, Number(e.target.value) || 0))}
              style={{ width: 100, fontSize: 11 }}
            />
          }
        />
        <UiSettingsRow
          icon="clock"
          title="Автоостановка MatriX в простое"
          subtitle="Останавливает локальный MatriX (в т.ч. в трее), если нет активных стримов, ТВ и плеера; LAN-мост :8091 продолжает работать"
          statusNode={
            <UiBadge tone={eng.idle_autostop_mins > 0 ? 'emerald' : 'default'}>
              {eng.idle_autostop_mins > 0 ? `${eng.idle_autostop_mins} мин` : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={String(eng.idle_autostop_mins || 0)}
              options={[
                { value: '0', label: 'Выкл (всегда включён)' },
                { value: '15', label: 'Через 15 минут простоя' },
                { value: '30', label: 'Через 30 минут простоя' },
                { value: '60', label: 'Через 60 минут простоя' },
              ]}
              onChange={(v) => {
                const mins = Math.max(0, Number(v) || 0);
                if (mins > 0 && !eng.wake_on_lan_request) {
                  const next: EngineSettingsConfig = {
                    ...eng,
                    idle_autostop_mins: mins,
                    wake_on_lan_request: true,
                  };
                  setEng(next);
                  void modulesBridge.saveEngine(next);
                  onToast(`Автоостановка MatriX: ${mins} мин · пробуждение по запросу Lampa/ТВ включено`);
                } else {
                  patchEng('idle_autostop_mins', mins);
                  onToast(
                    mins > 0
                      ? `Автоостановка MatriX в простое: ${mins} мин`
                      : 'Автоостановка MatriX в простое отключена'
                  );
                }
              }}
            />
          }
        />
        <UiSettingsRow
          icon="zap"
          title="Пробуждать MatriX по запросу Lampa / ТВ"
          subtitle="Если локальный MatriX остановлен, LAN-мост (:8091) автоматически запустит его при открытии Lampa, M3U или DLNA"
          statusNode={
            <UiBadge tone={eng.wake_on_lan_request ? 'emerald' : 'default'}>
              {eng.wake_on_lan_request ? 'Вкл' : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSwitch
              checked={eng.wake_on_lan_request}
              onChange={(v) => {
                patchEng('wake_on_lan_request', v);
                onToast(
                  v
                    ? 'Пробуждение MatriX по запросу Lampa/ТВ включено'
                    : 'Пробуждение MatriX по запросу Lampa/ТВ отключено'
                );
              }}
              label="Вкл"
            />
          }
        />
        <UiSettingsRow
          icon="database"
          title="Автосброс RAM-кэша MatriX после просмотра"
          subtitle="Не останавливает MatriX, но через 1 мин после конца потока очищает кольцевой буфер ОЗУ (/cache drop)"
          statusNode={
            <UiBadge tone={eng.auto_drop_cache_after_stream ? 'emerald' : 'default'}>
              {eng.auto_drop_cache_after_stream ? 'Вкл' : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSwitch
              checked={eng.auto_drop_cache_after_stream}
              onChange={(v) => {
                patchEng('auto_drop_cache_after_stream', v);
                onToast(
                  v
                    ? 'Автосброс RAM-кэша MatriX после просмотра включён'
                    : 'Автосброс RAM-кэша MatriX отключён'
                );
              }}
              label="Вкл"
            />
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="play" size={14} />
            Видеоплееры (MPV / внешний)
          </span>
          <UiBadge tone="accent">{player.use_embedded_player ? 'Встроенный MPV' : 'Внешний'}</UiBadge>
        </div>

        <UiSettingsRow
          icon="play"
          title="Использовать встроенный плеер MPV"
          subtitle="Встроенный MPV (IPC) и внешний VLC (локальный HTTP) автоматически отслеживают позицию и серию"
          statusNode={<UiBadge tone={player.use_embedded_player ? 'emerald' : 'default'}>{player.use_embedded_player ? 'MPV' : 'Внешний'}</UiBadge>}
          controlNode={<UiSwitch checked={player.use_embedded_player} onChange={(v) => patchPlayer('use_embedded_player', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="tv"
          title="Резервный встроенный плеер (HLS)"
          subtitle="Открывается поверх HLS remux, если mpv или VLC не найдены / не запустились"
          statusNode={
            <UiBadge tone={player.player_fallback_mode === 'builtin_hls' ? 'emerald' : player.player_fallback_mode === 'ask' ? 'accent' : 'default'}>
              {player.player_fallback_mode === 'builtin_hls' ? 'Авто HLS' : player.player_fallback_mode === 'ask' ? 'Спросить' : 'Выкл'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={player.player_fallback_mode}
              options={[
                { value: 'builtin_hls', label: 'Открывать при отсутствии mpv / VLC' },
                { value: 'ask', label: 'Спрашивать перед открытием' },
                { value: 'off', label: 'Выкл (только внешний плеер)' },
              ]}
              onChange={(v) => patchPlayer('player_fallback_mode', v as PlayerFallbackMode)}
            />
          }
        />
        {player.player_fallback_mode !== 'off' && (
          <UiSettingsRow
            icon="sliders"
            title="Движок встроенного плеера"
            subtitle="Авто выбирает hls.js в WebView2/Android и нативный <video> в Safari/macOS"
            statusNode={<UiBadge tone="accent">{player.builtin_player_engine.toUpperCase()}</UiBadge>}
            controlNode={
              <UiSelect
                value={player.builtin_player_engine}
                options={[
                  { value: 'auto', label: 'Авто (рекомендуется)' },
                  { value: 'hlsjs', label: 'hls.js (Windows / Linux / Android)' },
                  { value: 'native', label: 'Нативный <video> (macOS / Safari)' },
                ]}
                onChange={(v) => patchPlayer('builtin_player_engine', v as BuiltinPlayerEngine)}
              />
            }
          />
        )}
        <UiSettingsRow
          icon="check"
          title="Сразу запускать единственный файл"
          subtitle="Если в торренте 1 видеофайл или есть сохранённая серия — без лишнего окна выбора"
          statusNode={<UiBadge tone={player.auto_pick_single_file ? 'emerald' : 'default'}>{player.auto_pick_single_file ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={player.auto_pick_single_file} onChange={(v) => patchPlayer('auto_pick_single_file', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="activity"
          title="Статус запуска видео в 1 строку"
          subtitle="Тонкая полоска прогресса над нижней панелью (Поиск пиров → Буфер → Старт)"
          statusNode={<UiBadge tone={player.startup_status_hints ? 'emerald' : 'default'}>{player.startup_status_hints ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={player.startup_status_hints} onChange={(v) => patchPlayer('startup_status_hints', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="folder"
          title="Внешний видеоплеер (путь)"
          subtitle="При указании пути (IINA.app, VLC.app, mpv.exe) используется выбранный плеер вместо встроенного"
          statusNode={<UiBadge tone={player.custom_exe_path.trim() ? 'accent' : 'default'}>{player.custom_exe_path.trim() ? 'Свой' : 'Авто'}</UiBadge>}
          controlNode={
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, width: '100%' }}>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                <input
                  type="text"
                  className="argus-inp mono"
                  value={player.custom_exe_path}
                  onChange={(e) => patchPlayer('custom_exe_path', e.target.value)}
                  placeholder={isMac ? '/Applications/IINA.app или /Applications/VLC.app' : 'Пусто = авто (встроенный mpv / системный)'}
                  style={{ flex: 1, minWidth: 160, fontSize: 11 }}
                />
                <UiButton
                  size="xs"
                  onClick={() => {
                    void tauriBridge.pickExternalPlayer(isMac).then((picked) => {
                      if (picked) {
                        patchPlayer('custom_exe_path', picked);
                        onToast(`Выбран плеер: ${picked}`);
                      }
                    }).catch((err) => onToast(`Ошибка выбора плеера: ${err instanceof Error ? err.message : String(err)}`));
                  }}
                >
                  {isMac ? 'Выбрать .app…' : 'Выбрать…'}
                </UiButton>
                {isMac && (
                  <UiButton
                    size="xs"
                    onClick={() => {
                      void tauriBridge.pickExternalPlayer(false).then((picked) => {
                        if (picked) {
                          patchPlayer('custom_exe_path', picked);
                          onToast(`Выбран бинарник плеера: ${picked}`);
                        }
                      }).catch((err) => onToast(`Ошибка выбора файла: ${err instanceof Error ? err.message : String(err)}`));
                    }}
                  >
                    Файл…
                  </UiButton>
                )}
                {player.custom_exe_path.trim() && (
                  <UiButton size="xs" onClick={() => patchPlayer('custom_exe_path', '')}>
                    Сброс
                  </UiButton>
                )}
              </div>
              {detectedPlayers.length > 0 && (
                <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap', alignItems: 'center' }}>
                  <span style={{ fontSize: 10.5, color: 'var(--text-dim)' }}>Найденные:</span>
                  {detectedPlayers.map((dp) => (
                    <UiButton
                      key={dp.path}
                      size="xs"
                      variant={player.custom_exe_path === dp.path ? 'accent' : 'default'}
                      title={dp.path}
                      onClick={() => {
                        patchPlayer('custom_exe_path', dp.path);
                        onToast(`Установлен плеер: ${dp.name}`);
                      }}
                    >
                      {dp.name}
                    </UiButton>
                  ))}
                </div>
              )}
            </div>
          }
        />
        <UiSettingsRow
          icon="monitor"
          title="Режим рендера видео"
          subtitle="Авто, GPU (vo=gpu) или программный SW (RGBA)"
          statusNode={<UiBadge>{player.render_mode.toUpperCase()}</UiBadge>}
          controlNode={
            <UiSelect
              value={player.render_mode}
              options={[
                { value: 'auto', label: 'Авто' },
                { value: 'gpu', label: 'GPU (vo=gpu)' },
                { value: 'sw', label: 'SW (RGBA)' },
              ]}
              onChange={(v) => patchPlayer('render_mode', v as PlayerSettingsConfig['render_mode'])}
            />
          }
        />
        <UiSettingsRow
          icon="bookmark"
          title="Запоминать позицию воспроизведения"
          subtitle="Фиксировать время и серию в «Позиция / Серия» (MPV, VLC, DLNA, Lampa)"
          statusNode={<UiBadge tone={player.remember_position ? 'emerald' : 'default'}>{player.remember_position ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={player.remember_position} onChange={(v) => patchPlayer('remember_position', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="history"
          title="Автопродолжение с места остановки"
          subtitle="По умолчанию включено: mpv --start, VLC --start-time и автоперемотка DLNA"
          statusNode={<UiBadge tone={autoResume ? 'emerald' : 'default'}>{autoResume ? 'Вкл' : 'С начала'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={autoResume}
              onChange={(v) => {
                setAutoResume(v);
                void parityBridge.setPlayerAutoResume(v);
                onToast(v ? 'Автопродолжение с паузы включено' : 'Автопродолжение отключено (всегда с начала)');
              }}
              label="Вкл"
            />
          }
        />
        <UiSettingsRow
          icon="sliders"
          title="Доп. аргументы командной строки плеера"
          subtitle="Передаются при запуске mpv / VLC / внешнего плеера"
          statusNode={<UiBadge>CLI</UiBadge>}
          controlNode={
            <input
              type="text"
              className="argus-inp mono"
              value={player.custom_args}
              onChange={(e) => patchPlayer('custom_args', e.target.value)}
              placeholder="--hwdec=auto --volume-max=150"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />
      </section>
    </>
  );
};

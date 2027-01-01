import React, { useEffect, useRef, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
import { parityBridge } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import {
  DEFAULT_AMNEZIA_SETTINGS,
  type AmneziaMode,
  type AmneziaSettings,
  type SysProxyTarget,
  type VpnRouteMode,
  type VpnRoutingScope,
  type YoutubeRouteMode,
} from '../../types/modules567';
import { ArgusIcon } from '../ArgusIcon';
import { VpnGuideSection } from './VpnGuideSection';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface VpnTorSettingsPanelProps {
  onToast: (msg: string) => void;
}

function fmtBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return '0 КБ';
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} КБ`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} МБ`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} ГБ`;
}

export const VpnTorSettingsPanel: React.FC<VpnTorSettingsPanelProps> = ({ onToast }) => {
  const [cfg, setCfg] = useState<AmneziaSettings>(DEFAULT_AMNEZIA_SETTINGS);
  const [importName, setImportName] = useState('');
  const [importText, setImportText] = useState('');
  const [awgPortText, setAwgPortText] = useState('10808');
  const [torPortText, setTorPortText] = useState('10809');
  const [proxyDomainsDraft, setProxyDomainsDraft] = useState('');
  const [directDomainsDraft, setDirectDomainsDraft] = useState('');
  const [sysProxyOn, setSysProxyOn] = useState(false);
  const [bridgesDraft, setBridgesDraft] = useState('');
  const [vpnLogTail, setVpnLogTail] = useState<string | null>(null);
  const [torLogTail, setTorLogTail] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    let active = true;
    const syncLoaded = () => {
      void modulesExtBridge.loadVpnConfig().then((loaded) => {
        if (!active) return;
        setCfg(loaded);
        setAwgPortText(String(loaded.local_socks_port));
        setTorPortText(String(loaded.tor.local_socks_port));
        setProxyDomainsDraft(loaded.custom_proxy_domains ?? '');
        setDirectDomainsDraft(loaded.custom_direct_domains ?? '');
        setBridgesDraft(loaded.tor.bridges_text);
        setSysProxyOn(
          Boolean(loaded.sys_proxy_enabled || (loaded.route_mode === 'system_proxy' && loaded.mode !== 'off'))
        );
      });
    };
    syncLoaded();
    const unsub = tauriBridge.subscribeVpnStateChanged(() => {
      syncLoaded();
    });
    return () => {
      active = false;
      unsub();
    };
  }, []);

  const persist = (next: AmneziaSettings) => {
    setCfg(next);
    void modulesExtBridge.saveVpnConfig(next);
  };

  const patch = <K extends keyof AmneziaSettings>(key: K, val: AmneziaSettings[K]) => {
    persist({ ...cfg, [key]: val });
  };

  const patchTor = <K extends keyof AmneziaSettings['tor']>(
    key: K,
    val: AmneziaSettings['tor'][K]
  ) => {
    persist({ ...cfg, tor: { ...cfg.tor, [key]: val } });
  };

  const savePorts = () => {
    const parsePort = (raw: string, fallback: number) => {
      const n = Number(raw);
      return Number.isFinite(n) && n >= 1024 && n <= 65535 ? Math.round(n) : fallback;
    };
    const next: AmneziaSettings = {
      ...cfg,
      local_socks_port: parsePort(awgPortText, 10808),
      tor: {
        ...cfg.tor,
        local_socks_port: parsePort(torPortText, 10809),
      },
    };
    setAwgPortText(String(next.local_socks_port));
    setTorPortText(String(next.tor.local_socks_port));
    persist(next);
    onToast(`Порты сохранены: amnezia-box :${next.local_socks_port}, Tor :${next.tor.local_socks_port}`);
  };

  const handleImport = async () => {
    try {
      const res = await modulesExtBridge.importVpnProfile(importText, importName);
      setCfg(res.config);
      setImportName('');
      setImportText('');
      onToast(`Профиль «${res.added.name}» [${res.added.protocol_tag}] добавлен (${res.added.endpoint})`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handlePickFile = async () => {
    try {
      if (tauriBridge.isTauri()) {
        const res = await modulesExtBridge.pickAndImportVpnConfig(importName);
        if (!res) return;
        setCfg(res.config);
        setImportName('');
        setImportText('');
        onToast(`Профиль «${res.added.name}» [${res.added.protocol_tag}] добавлен из файла (${res.added.endpoint})`);
        return;
      }
      fileInputRef.current?.click();
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleBrowserFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    try {
      const text = await file.text();
      const baseName = importName.trim() || file.name.replace(/\.[^.]+$/, '');
      const res = await modulesExtBridge.importVpnProfile(text, baseName);
      setCfg(res.config);
      setImportName('');
      setImportText('');
      onToast(`Профиль «${res.added.name}» [${res.added.protocol_tag}] добавлен из файла`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRemoveProfile = async (id: string, name: string) => {
    const next = await modulesExtBridge.removeVpnProfile(id);
    setCfg(next);
    onToast(`Профиль «${name}» удалён`);
  };

  const disabledIds = cfg.disabled_config_ids ?? [];
  const enabledProfileCount = cfg.configs_meta.filter((m) => !disabledIds.includes(m.id)).length;

  const moveProfile = (index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= cfg.configs_meta.length) return;
    const nextList = [...cfg.configs_meta];
    const [moved] = nextList.splice(index, 1);
    nextList.splice(target, 0, moved);
    const normalized = nextList.map((entry, idx) => ({ ...entry, priority: idx + 1 }));
    persist({ ...cfg, configs_meta: normalized });
    onToast(`Приоритет «${moved.name}»: #${target + 1}`);
  };

  const toggleProfileEnabled = (id: string, name: string) => {
    const currentlyDisabled = disabledIds.includes(id);
    const nextDisabled = currentlyDisabled
      ? disabledIds.filter((item) => item !== id)
      : [...disabledIds, id];
    let nextActive = cfg.active_config_id;
    if (currentlyDisabled) {
      if (!nextActive) nextActive = id;
    } else if (nextActive === id) {
      nextActive = cfg.configs_meta.find((m) => m.id !== id && !nextDisabled.includes(m.id))?.id ?? '';
    }
    persist({
      ...cfg,
      disabled_config_ids: nextDisabled,
      active_config_id: nextActive,
    });
    onToast(currentlyDisabled ? `Профиль «${name}» включён` : `Профиль «${name}» временно отключён`);
  };

  const monthTotal = cfg.traffic.month_rx_bytes + cfg.traffic.month_tx_bytes;
  const allTotal = cfg.traffic.total_rx_bytes + cfg.traffic.total_tx_bytes;
  const bridgeCount = bridgesDraft
    .split(/[\r\n;]+/)
    .map((s) => s.trim())
    .filter((s) => s && !s.startsWith('#')).length;

  const routeModeLabel =
    cfg.route_mode === 'tun'
      ? 'TUN (весь ПК)'
      : cfg.route_mode === 'system_proxy'
        ? 'Системный прокси'
        : 'Прокси (без прав)';

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="shield" size={14} />
            amnezia-box — единое VPN-ядро (AWG / VLESS / Reality / Trojan / Hy2 / SS / VMess)
          </span>
          <UiBadge tone={cfg.mode === 'off' ? 'default' : cfg.mode === 'always' ? 'emerald' : 'accent'}>
            {cfg.mode === 'off' ? 'Выкл' : cfg.mode === 'always' ? 'Всегда' : 'Авто'}
          </UiBadge>
        </div>

        <UiSettingsRow
          icon="zap"
          title="Режим работы amnezia-box"
          subtitle="По умолчанию потоки MatriX и торренты идут напрямую (без потерь скорости)"
          statusNode={
            <UiBadge tone={cfg.mode === 'off' ? 'default' : cfg.mode === 'always' ? 'emerald' : 'accent'}>
              {cfg.mode === 'off' ? 'Выкл' : cfg.mode === 'always' ? 'Всегда' : 'Авто'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={cfg.mode}
              options={[
                { value: 'off', label: 'Выкл (напрямую)' },
                { value: 'auto', label: 'Авто (поиск, музыка)' },
                { value: 'always', label: 'Всегда активен' },
              ]}
              onChange={(v) => {
                patch('mode', v as AmneziaMode);
                onToast(`Режим amnezia-box: ${v}`);
              }}
            />
          }
        />

        <UiSettingsRow
          icon="globe"
          title="Входной порт Mixed (SOCKS5h + HTTP) и Tor"
          subtitle="amnezia-box (10808 SOCKS5/HTTP в одном порту), Tor (10809)"
          statusNode={<span className="mono tnum">{cfg.local_socks_port}/{cfg.tor.local_socks_port}</span>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={awgPortText}
                onChange={(e) => setAwgPortText(e.target.value)}
                style={{ width: 72, fontSize: 11 }}
                title="Mixed порт amnezia-box (SOCKS5h + HTTP)"
              />
              <input
                type="text"
                className="argus-inp mono"
                value={torPortText}
                onChange={(e) => setTorPortText(e.target.value)}
                style={{ width: 72, fontSize: 11 }}
                title="Порт SOCKS5h Tor"
              />
              <UiButton size="xs" onClick={savePorts}>Сохранить</UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="refresh"
          title="Откат на прямое соединение"
          subtitle="Пробовать напрямую, если активный VPN-туннель недоступен"
          statusNode={<UiBadge tone={cfg.fallback_to_direct ? 'amber' : 'default'}>{cfg.fallback_to_direct ? 'Разрешён' : 'Строго'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={cfg.fallback_to_direct}
              onChange={(v) => patch('fallback_to_direct', v)}
              label="Откат"
            />
          }
        />

        <UiSettingsRow
          icon="layers"
          title="Автоперебор профилей при отказе"
          subtitle="При отказе первого профиля пробует следующий включённый (#1 → #2 → ...). Если все отказали — отключает Win Прокси, переходит на прямой интернет и пишет в «Уведомления»."
          statusNode={
            <UiBadge tone={cfg.auto_failover ? 'emerald' : 'default'}>
              {cfg.auto_failover ? 'Перебор вкл' : 'Только активный'}
            </UiBadge>
          }
          controlNode={
            <UiSwitch
              checked={cfg.auto_failover}
              onChange={(v) => {
                patch('auto_failover', v);
                onToast(v ? 'Автоперебор VPN-профилей включён' : 'Автоперебор VPN-профилей выключен');
              }}
              label="Перебор"
            />
          }
        />

        <UiSettingsRow
          icon="music"
          title="Маршрут YouTube (Hum и LibreGet)"
          subtitle="В режиме «Авто» при проверке на бота поток уходит напрямую на 15 мин без отключения VPN для остального. Сбрасывается при смене профиля VPN."
          statusNode={
            <UiBadge
              tone={
                cfg.youtube_route_mode === 'direct'
                  ? 'amber'
                  : cfg.youtube_route_mode === 'vpn_only'
                    ? 'accent'
                    : 'emerald'
              }
            >
              {cfg.youtube_route_mode === 'direct'
                ? 'Напрямую'
                : cfg.youtube_route_mode === 'vpn_only'
                  ? 'Только VPN'
                  : 'Авто'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={cfg.youtube_route_mode || 'auto'}
              options={[
                { value: 'auto', label: 'Авто (AWG → напрямую)' },
                { value: 'direct', label: 'Сразу напрямую' },
                { value: 'vpn_only', label: 'Только через VPN' },
              ]}
              onChange={(v) => {
                const nextMode = v as YoutubeRouteMode;
                patch('youtube_route_mode', nextMode);
                onToast(
                  nextMode === 'direct'
                    ? 'YouTube (Hum/LibreGet): сразу напрямую'
                    : nextMode === 'vpn_only'
                      ? 'YouTube (Hum/LibreGet): только через VPN'
                      : 'YouTube (Hum/LibreGet): авто (откат на прямое на 15 мин при bot-check)'
                );
              }}
            />
          }
        />

        <UiSettingsRow
          icon="activity"
          title="Диагностика amnezia-box и внешний IP"
          subtitle="Проверка порта 127.0.0.1, реального выходного IP и просмотр лога"
          statusNode={<UiBadge tone="emerald">sing-box + AWG</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Проверка VPN-туннеля доступна в Tauri v2');
                    return;
                  }
                  if (cfg.configs_meta.length === 0) {
                    onToast('VPN не запущен: добавьте профиль (.conf, vpn://, vless://) в блоке ниже');
                    return;
                  }
                  if (cfg.mode === 'off') {
                    onToast('amnezia-box выключен: переключите режим работы с «Выкл» на «Авто» или «Всегда»');
                    return;
                  }
                  const port = Number(awgPortText) || cfg.local_socks_port;
                  const res = await parityBridge.vpnCheckExternalIp(port, 'amnezia-box');
                  onToast(
                    res.reachable
                      ? `amnezia-box OK (${res.host_port}): IP ${res.external_ip}, ${res.latency_ms} мс`
                      : `amnezia-box недоступен: ${res.error || 'нет ответа'}`
                  );
                }}
              >
                Проверить IP
              </UiButton>
              <UiButton
                size="xs"
                variant="primary"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Запуск туннеля доступен в Tauri v2');
                    return;
                  }
                  if (cfg.configs_meta.length === 0) {
                    onToast('Нет добавленных VPN-профилей. Добавьте конфиг в блоке «Импорт профиля» ниже.');
                    return;
                  }
                  try {
                    const msg = await modulesExtBridge.startVpn();
                    onToast(msg);
                  } catch (err) {
                    onToast(`Ошибка запуска: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Запустить / Перезапустить
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  const tail = await modulesExtBridge.readVpnLogTail(50);
                  setVpnLogTail((cur) => (cur === null ? tail || '(лог пуст)' : null));
                }}
              >
                {vpnLogTail === null ? 'Лог VPN' : 'Скрыть лог'}
              </UiButton>
              <UiButton
                size="xs"
                onClick={() =>
                  void tauriBridge
                    .openExternalUrl('https://github.com/amnezia-vpn/amnezia-box/releases')
                    .then(() => onToast('Открыт репозиторий amnezia-box'))
                }
              >
                GitHub
              </UiButton>
              <UiButton
                size="xs"
                onClick={() =>
                  void tauriBridge
                    .revealUserDataFolder()
                    .then((m) => onToast(`amnezia-box.exe размещается рядом с AsrX.exe или в ${m}`))
                }
              >
                Папка
              </UiButton>
            </div>
          }
        />
        {vpnLogTail !== null && (
          <div className="set-subbar">
            <pre
              className="mono"
              style={{
                margin: 0,
                maxHeight: 160,
                overflow: 'auto',
                fontSize: 10.5,
                lineHeight: 1.35,
                color: 'var(--text-muted)',
                whiteSpace: 'pre-wrap',
                wordBreak: 'break-all',
              }}
            >
              {vpnLogTail}
            </pre>
          </div>
        )}

        <UiSettingsRow
          icon="activity"
          title="Статистика трафика VPN / Tor"
          subtitle="Поиск, музыка, обложки и окно авторизации"
          statusNode={
            <span className="mono tnum" title={`Всего за всё время: ${fmtBytes(allTotal)}`}>
              {fmtBytes(monthTotal)}
            </span>
          }
          controlNode={
            <div style={{ display: 'flex', gap: 8, alignItems: 'center', justifyContent: 'flex-end' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  const next = await modulesExtBridge.resetVpnTrafficStats();
                  setCfg(next);
                  onToast('Счётчики трафика VPN/Tor сброшены');
                }}
              >
                Сброс
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="layers" size={14} />
            Маршрутизация и режим трафика
          </span>
          <UiBadge tone={cfg.route_mode === 'tun' ? 'amber' : 'accent'}>
            {routeModeLabel}
          </UiBadge>
        </div>

        <UiSettingsRow
          icon="sliders"
          title="Режим маршрутизации (вход трафика)"
          subtitle="Прокси работает без прав администратора; Системный прокси направляет браузеры; TUN — весь ПК"
          statusNode={<UiBadge tone={cfg.route_mode === 'tun' ? 'amber' : 'emerald'}>{routeModeLabel}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.route_mode}
              options={[
                { value: 'proxy', label: 'Прокси SOCKS5/HTTP' },
                { value: 'system_proxy', label: 'Системный прокси ОС' },
                { value: 'tun', label: 'TUN (весь ПК)' },
              ]}
              onChange={(v) => {
                const mode = v as VpnRouteMode;
                patch('route_mode', mode);
                setSysProxyOn(mode === 'system_proxy');
                onToast(`Режим маршрутизации: ${v}`);
              }}
            />
          }
        />

        <UiSettingsRow
          icon="globe"
          title="Политика направлений (Split-Tunneling)"
          subtitle="В режиме «Авто» внутри AsrX сайты РФ и LAN идут напрямую, а трекеры и неизвестные домены — через VPN. Для amnezia-box выберите «Обход РФ и LAN»"
          statusNode={
            <UiBadge tone="accent">
              {cfg.routing_scope === 'bypass_ru_lan'
                ? 'Без РФ и LAN'
                : cfg.routing_scope === 'proxy_list_only'
                  ? 'Только список'
                  : 'Весь трафик'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={cfg.routing_scope}
              options={[
                { value: 'all', label: 'Весь трафик (без LAN)' },
                { value: 'bypass_ru_lan', label: 'Обход РФ и LAN (умный авто)' },
                { value: 'proxy_list_only', label: 'Только Proxy-список' },
              ]}
              onChange={(v) => patch('routing_scope', v as VpnRoutingScope)}
            />
          }
        />

        <UiSettingsRow
          icon="tv"
          title="Всегда исключать локальную сеть (LAN)"
          subtitle="Сохраняет доступ к Smart TV (DLNA), Lampa LAN Bridge и локальному MatriX"
          statusNode={<UiBadge tone={cfg.bypass_lan ? 'emerald' : 'default'}>{cfg.bypass_lan ? 'Исключена' : 'Через VPN'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={cfg.bypass_lan}
              onChange={(v) => patch('bypass_lan', v)}
              label="Без LAN"
            />
          }
        />

        <UiSettingsRow
          icon="shield"
          title="DNS-резолвер внутри туннеля"
          subtitle="DoH через Cloudflare защищает от DNS-спуфинга; Системный — использует DNS ОС"
          statusNode={
            <UiBadge>
              {cfg.dns_mode === 'doh' ? 'DoH' : cfg.dns_mode === 'udp' ? 'UDP' : 'Системный'}
            </UiBadge>
          }
          controlNode={
            <UiSelect
              value={cfg.dns_mode}
              options={[
                { value: 'doh', label: 'DoH Cloudflare (1.1.1.1)' },
                { value: 'udp', label: 'UDP DNS (8.8.8.8)' },
                { value: 'system', label: 'Системный DNS' },
              ]}
              onChange={(v) => patch('dns_mode', v as AmneziaSettings['dns_mode'])}
            />
          }
        />

        {cfg.route_mode === 'tun' && (
          <>
            <UiSettingsRow
              icon="layers"
              title="Стек системного TUN-адаптера"
              subtitle="mixed рекомендуется для Windows; system — максимум скорости; gvisor — совместимость"
              statusNode={<UiBadge tone="amber">{cfg.tun_stack}</UiBadge>}
              controlNode={
                <UiSelect
                  value={cfg.tun_stack}
                  options={[
                    { value: 'mixed', label: 'Mixed (рекомендуется)' },
                    { value: 'system', label: 'System (TCP/UDP ядро)' },
                    { value: 'gvisor', label: 'gVisor (user-space)' },
                  ]}
                  onChange={(v) => patch('tun_stack', v as AmneziaSettings['tun_stack'])}
                />
              }
            />
            <UiSettingsRow
              icon="lock"
              title="Строгая маршрутизация (strict_route)"
              subtitle="Блокирует утечки в обход TUN (может блокировать LAN-обнаружение на некоторых ПК)"
              statusNode={<UiBadge>{cfg.tun_strict_route ? 'Вкл' : 'Выкл'}</UiBadge>}
              controlNode={
                <UiSwitch
                  checked={cfg.tun_strict_route}
                  onChange={(v) => patch('tun_strict_route', v)}
                  label="Strict Route"
                />
              }
            />
          </>
        )}

        <UiSettingsRow
          icon="monitor"
          title="Быстрый системный прокси ОС (браузеры)"
          subtitle="Включает прокси ОС на mixed-порт amnezia-box или Tor и автоматически снимает при выходе"
          statusNode={
            <UiBadge tone={sysProxyOn ? 'emerald' : 'default'}>
              {sysProxyOn
                ? `Вкл :${cfg.sys_proxy_target === 'tor' ? torPortText : awgPortText}`
                : 'Выкл'}
            </UiBadge>
          }
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center', justifyContent: 'flex-end' }}>
              <UiSelect
                value={cfg.sys_proxy_target}
                options={[
                  { value: 'awg', label: `amnezia-box (:${awgPortText})` },
                  { value: 'tor', label: `Tor (:${torPortText})` },
                ]}
                onChange={async (v) => {
                  const target = v as SysProxyTarget;
                  patch('sys_proxy_target', target);
                  if (sysProxyOn && tauriBridge.isTauri()) {
                    const port =
                      target === 'tor'
                        ? Number(torPortText) || cfg.tor.local_socks_port
                        : Number(awgPortText) || cfg.local_socks_port;
                    try {
                      await parityBridge.setWindowsSystemProxy(true, `127.0.0.1:${port}`);
                      onToast(`Системный прокси переключён на 127.0.0.1:${port}`);
                    } catch (err) {
                      onToast(`Ошибка прокси: ${err instanceof Error ? err.message : String(err)}`);
                    }
                  }
                }}
              />
              <UiButton
                size="xs"
                variant="primary"
                onClick={async () => {
                  const next = !sysProxyOn;
                  const port =
                    cfg.sys_proxy_target === 'tor'
                      ? Number(torPortText) || cfg.tor.local_socks_port
                      : Number(awgPortText) || cfg.local_socks_port;
                  if (tauriBridge.isTauri()) {
                    try {
                      await parityBridge.setWindowsSystemProxy(next, `127.0.0.1:${port}`);
                      setSysProxyOn(next);
                      persist({ ...cfg, sys_proxy_enabled: next });
                      onToast(
                        next
                          ? `Системный прокси ОС включён (127.0.0.1:${port})`
                          : 'Системный прокси ОС выключен'
                      );
                    } catch (err) {
                      onToast(`Ошибка прокси: ${err instanceof Error ? err.message : String(err)}`);
                    }
                    return;
                  }
                  setSysProxyOn(next);
                  persist({ ...cfg, sys_proxy_enabled: next });
                  onToast(`Системный прокси переключён (${cfg.sys_proxy_target.toUpperCase()})`);
                }}
              >
                {sysProxyOn ? 'Выключить' : 'Включить'}
              </UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="link"
          title="Домены через VPN и исключения (Split Rules)"
          subtitle="По одному домену на строку или через запятую · применяются при сохранении"
          statusNode={<UiBadge>Список</UiBadge>}
          controlNode={
            <UiButton
              size="xs"
              variant="primary"
              onClick={() => {
                persist({
                  ...cfg,
                  custom_proxy_domains: proxyDomainsDraft,
                  custom_direct_domains: directDomainsDraft,
                });
                onToast('Пользовательские правила доменов сохранены');
              }}
            >
              Применить правила
            </UiButton>
          }
        />
        <div className="set-subbar" style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))', gap: 8 }}>
          <div>
            <div style={{ fontSize: 10.5, color: 'var(--text-dim)', marginBottom: 4 }}>
              Всегда через VPN (Proxy)
            </div>
            <textarea
              className="argus-inp mono"
              value={proxyDomainsDraft}
              onChange={(e) => setProxyDomainsDraft(e.target.value)}
              rows={4}
              placeholder="rutracker.org&#10;youtube.com&#10;music.youtube.com"
              style={{ width: '100%', minHeight: 84, lineHeight: 1.4, fontSize: 11, padding: '6px 8px', resize: 'vertical' }}
            />
          </div>
          <div>
            <div style={{ fontSize: 10.5, color: 'var(--text-dim)', marginBottom: 4 }}>
              Всегда напрямую (Direct)
            </div>
            <textarea
              className="argus-inp mono"
              value={directDomainsDraft}
              onChange={(e) => setDirectDomainsDraft(e.target.value)}
              rows={4}
              placeholder="lampa.mx&#10;kinopoisk.ru"
              style={{ width: '100%', minHeight: 84, lineHeight: 1.4, fontSize: 11, padding: '6px 8px', resize: 'vertical' }}
            />
          </div>
        </div>
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="lock" size={14} />
            Универсальные профили VPN ({enabledProfileCount}/{cfg.configs_meta.length} вкл)
          </span>
          <span style={{ fontSize: 11, fontWeight: 400, color: 'var(--text-dim)' }}>
            Порядок #1 → #2 задаёт приоритет · отключённые сохраняются в списке
          </span>
        </div>

        <UiSettingsRow
          icon="plus"
          title="Импорт .conf, vpn://, vless://, hy2://, trojan://, ss://, vmess://, JSON"
          subtitle="Автоматическое распознавание протокола · ключи не попадают в ZIP-архивы профиля"
          statusNode={<UiBadge tone="emerald">Мульти</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%', alignItems: 'center' }}>
              <input
                type="text"
                className="argus-inp"
                value={importName}
                onChange={(e) => setImportName(e.target.value)}
                placeholder="Название профиля (опционально)"
                style={{ flex: 1, minWidth: 140, fontSize: 11 }}
              />
              <input
                ref={fileInputRef}
                type="file"
                accept=".conf,.json,.vpn,.txt,.cfg,*"
                style={{ display: 'none' }}
                onChange={(e) => void handleBrowserFileSelected(e)}
              />
              <UiButton
                size="xs"
                onClick={() => void handlePickFile()}
                data-log-action="Выбрать файл VPN-конфига"
              >
                Выбрать файл
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  try {
                    const txt = await tauriBridge.readClipboardText();
                    if (!txt.trim()) {
                      onToast('Буфер обмена пуст');
                      return;
                    }
                    setImportText(txt);
                    onToast('Конфиг вставлен из буфера обмена — нажмите «Импорт»');
                  } catch (err) {
                    onToast(`Буфер: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Из буфера
              </UiButton>
              <UiButton variant="primary" size="xs" onClick={handleImport}>
                Импорт
              </UiButton>
            </div>
          }
        />
        <div className="set-subbar">
          <textarea
            className="argus-inp mono"
            value={importText}
            onChange={(e) => setImportText(e.target.value)}
            rows={3}
            placeholder="[Interface] ..., vpn://..., vless://..., hy2://..., trojan://..., ss://..., vmess://... или { sing-box JSON }"
            style={{ width: '100%', fontSize: 11, padding: '6px 8px', resize: 'vertical' }}
          />
        </div>

        {cfg.configs_meta.map((item, idx) => {
          const isDisabled = disabledIds.includes(item.id);
          const isActive = cfg.active_config_id === item.id && !isDisabled;
          return (
            <UiSettingsRow
              key={item.id}
              icon="link"
              title={`#${idx + 1} · ${item.name}`}
              subtitle={`${item.protocol_tag} · ${item.endpoint || 'без endpoint'}${isDisabled ? ' · отключён (не участвует в переборе)' : ''}`}
              wide
              statusNode={
                <UiBadge tone={isDisabled ? 'amber' : isActive ? 'emerald' : 'default'}>
                  {isDisabled ? 'Отключён' : isActive ? 'Активен' : item.protocol_tag}
                </UiBadge>
              }
              controlNode={
                <div style={{ display: 'flex', gap: 6, alignItems: 'center', flexWrap: 'wrap', justifyContent: 'flex-end' }}>
                  <UiButton
                    size="xs"
                    disabled={idx === 0}
                    onClick={() => moveProfile(idx, -1)}
                    title="Выше в приоритете"
                  >
                    ↑
                  </UiButton>
                  <UiButton
                    size="xs"
                    disabled={idx === cfg.configs_meta.length - 1}
                    onClick={() => moveProfile(idx, 1)}
                    title="Ниже в приоритете"
                  >
                    ↓
                  </UiButton>
                  <UiSwitch
                    checked={!isDisabled}
                    onChange={() => toggleProfileEnabled(item.id, item.name)}
                    label={isDisabled ? 'Выкл' : 'Вкл'}
                  />
                  <UiButton
                    size="xs"
                    variant={isActive ? 'accent' : 'default'}
                    onClick={() => {
                      const nextDisabled = disabledIds.filter((id) => id !== item.id);
                      persist({
                        ...cfg,
                        disabled_config_ids: nextDisabled,
                        active_config_id: item.id,
                      });
                      onToast(`Выбран активный профиль «${item.name}»`);
                    }}
                  >
                    {isActive ? 'Выбран' : 'Выбрать'}
                  </UiButton>
                  <UiButton size="xs" onClick={() => handleRemoveProfile(item.id, item.name)} title="Удалить профиль">
                    <ArgusIcon name="trash" size={12} />
                  </UiButton>
                </div>
              }
            />
          );
        })}
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="eye" size={14} />
            Встроенный Tor (On-Demand)
          </span>
          <UiBadge tone={cfg.tor.enabled ? 'emerald' : 'default'}>
            {cfg.tor.enabled ? 'Включён' : 'Выкл'}
          </UiBadge>
        </div>

        <UiSettingsRow
          icon="shield"
          title="Включить резервный Tor-клиент"
          subtitle="Используется как 2-й уровень в режиме «Авто» и для .onion зеркал"
          statusNode={<UiBadge tone={cfg.tor.enabled ? 'emerald' : 'default'}>{cfg.tor.enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={cfg.tor.enabled}
              onChange={(v) => patchTor('enabled', v)}
              label="Tor"
            />
          }
        />

        <UiSettingsRow
          icon="clock"
          title="Автозасыпание при простое"
          subtitle="Освобождает память, когда запросы через Tor не выполняются"
          statusNode={<UiBadge>{cfg.tor.idle_sleep_minutes === 0 ? 'Выкл' : 'Простой'}</UiBadge>}
          controlNode={
            <UiSelect
              value={String(cfg.tor.idle_sleep_minutes)}
              options={[
                { value: '0', label: 'Не усыплять' },
                { value: '10', label: 'Через 10 мин' },
                { value: '15', label: 'Через 15 мин' },
                { value: '30', label: 'Через 30 мин' },
              ]}
              onChange={(v) => patchTor('idle_sleep_minutes', Number(v))}
            />
          }
        />

        <UiSettingsRow
          icon="activity"
          title="Управление процессом Tor"
          subtitle="Запуск, остановка, смена выходной цепочки, проверка IP и просмотр лога"
          statusNode={<UiBadge tone="default">:{torPortText}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <UiButton
                size="xs"
                variant="primary"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Запуск Tor доступен в Tauri v2');
                    return;
                  }
                  try {
                    const msg = await modulesExtBridge.startTor();
                    onToast(msg);
                  } catch (err) {
                    onToast(`Tor: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Запустить Tor
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  try {
                    const msg = await modulesExtBridge.stopTor();
                    onToast(msg);
                  } catch (err) {
                    onToast(`Tor: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Стоп
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Смена цепочки Tor доступна в Tauri v2');
                    return;
                  }
                  try {
                    const msg = await modulesExtBridge.torNewnym();
                    onToast(msg);
                  } catch (err) {
                    onToast(`Tor: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Новая цепочка
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Проверка Tor доступна в Tauri v2');
                    return;
                  }
                  const port = Number(torPortText) || cfg.tor.local_socks_port;
                  const res = await parityBridge.vpnCheckExternalIp(port, 'Tor');
                  onToast(
                    res.reachable
                      ? `Tor доступен (${res.host_port}): IP ${res.external_ip}, ${res.latency_ms} мс`
                      : `Tor недоступен: ${res.error || 'запустите Tor'}`
                  );
                }}
              >
                Проверить Tor
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  const text = await modulesExtBridge.readTorLogTail(80);
                  setTorLogTail(text || 'Лог tor.log пуст — запустите Tor для диагностики');
                }}
              >
                Лог Tor
              </UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="layers"
          title="Мосты Tor (obfs4 / snowflake / webtunnel)"
          subtitle="По одной строке или через точку с запятой · lyrebird ✓"
          statusNode={<UiBadge tone={bridgeCount > 0 ? 'accent' : 'default'}>{bridgeCount > 0 ? `${bridgeCount} шт.` : 'Не заданы'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  try {
                    const txt = await tauriBridge.readClipboardText();
                    if (!txt.trim()) {
                      onToast('Буфер обмена пуст');
                      return;
                    }
                    setBridgesDraft(txt.trim());
                    patchTor('bridges_text', txt.trim());
                    onToast('Мосты вставлены из буфера и сохранены');
                  } catch (err) {
                    onToast(`Буфер: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Из буфера
              </UiButton>
              <UiButton
                size="xs"
                variant="primary"
                onClick={() => {
                  patchTor('bridges_text', bridgesDraft);
                  onToast(`Мосты Tor сохранены (${bridgeCount})`);
                }}
              >
                Сохранить мосты
              </UiButton>
            </div>
          }
        />
        <div className="set-subbar">
          <textarea
            className="argus-inp mono"
            value={bridgesDraft}
            onChange={(e) => setBridgesDraft(e.target.value)}
            rows={3}
            placeholder="obfs4 IP:PORT ..."
            style={{ width: '100%', minHeight: 74, lineHeight: 1.4, fontSize: 11, padding: '6px 8px', resize: 'vertical' }}
          />
        </div>
        {torLogTail !== null && (
          <div className="set-subbar" style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <span className="mono" style={{ fontSize: 10.5, color: 'var(--text-muted)' }}>
                UserData/tor/tor.log (последние строки)
              </span>
              <UiButton size="xs" onClick={() => setTorLogTail(null)}>Скрыть</UiButton>
            </div>
            <pre
              className="mono"
              style={{
                margin: 0,
                maxHeight: 170,
                overflow: 'auto',
                fontSize: 10.3,
                padding: '6px 8px',
                borderRadius: 4,
                background: 'var(--bg-input)',
                border: '1px solid var(--border-soft)',
                whiteSpace: 'pre-wrap',
                wordBreak: 'break-word',
              }}
            >
              {torLogTail}
            </pre>
          </div>
        )}
      </section>
      <VpnGuideSection />
    </>
  );
};

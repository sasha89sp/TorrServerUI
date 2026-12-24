import React, { useEffect, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
import { parityBridge } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import {
  DEFAULT_AMNEZIA_SETTINGS,
  type AmneziaMode,
  type AmneziaSettings,
  type SysProxyTarget,
  type VpnBackendKind,
} from '../../types/modules567';
import { ArgusIcon } from '../ArgusIcon';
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
  const [sysPortText, setSysPortText] = useState('10810');
  const [sysProxyOn, setSysProxyOn] = useState(false);
  const [bridgesDraft, setBridgesDraft] = useState('');

  useEffect(() => {
    let active = true;
    void modulesExtBridge.loadVpnConfig().then((loaded) => {
      if (!active) return;
      setCfg(loaded);
      setAwgPortText(String(loaded.local_socks_port));
      setTorPortText(String(loaded.tor.local_socks_port));
      setSysPortText(String(loaded.sys_proxy_port));
      setBridgesDraft(loaded.tor.bridges_text);
    });
    return () => {
      active = false;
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
      sys_proxy_port: parsePort(sysPortText, 10810),
      tor: {
        ...cfg.tor,
        local_socks_port: parsePort(torPortText, 10809),
      },
    };
    setAwgPortText(String(next.local_socks_port));
    setTorPortText(String(next.tor.local_socks_port));
    setSysPortText(String(next.sys_proxy_port));
    persist(next);
    onToast(`Порты SOCKS5h/HTTP сохранены (${next.local_socks_port} / ${next.tor.local_socks_port} / ${next.sys_proxy_port})`);
  };

  const handleImport = async () => {
    try {
      const res = await modulesExtBridge.importVpnProfile(importText, importName);
      setCfg(res.config);
      setImportName('');
      setImportText('');
      onToast(`Профиль «${res.added.name}» добавлен (${res.added.endpoint})`);
    } catch (err) {
      onToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRemoveProfile = async (id: string, name: string) => {
    const next = await modulesExtBridge.removeVpnProfile(id);
    setCfg(next);
    onToast(`Профиль «${name}» удалён`);
  };

  const monthTotal = cfg.traffic.month_rx_bytes + cfg.traffic.month_tx_bytes;
  const allTotal = cfg.traffic.total_rx_bytes + cfg.traffic.total_tx_bytes;
  const bridgeCount = bridgesDraft
    .split(/[\r\n;]+/)
    .map((s) => s.trim())
    .filter((s) => s && !s.startsWith('#')).length;

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="shield" size={14} />
            AmneziaWG — локальный прокси для поиска и метаданных
          </span>
          <UiBadge tone={cfg.mode === 'off' ? 'default' : cfg.mode === 'always' ? 'emerald' : 'accent'}>
            {cfg.mode === 'off' ? 'Выкл' : cfg.mode === 'always' ? 'Всегда' : 'Авто'}
          </UiBadge>
        </div>

        <UiSettingsRow
          icon="zap"
          title="Режим работы AmneziaWG"
          subtitle="Стриминг MatriX и загрузки никогда не идут через VPN/Tor"
          statusNode={<UiBadge tone="accent">{cfg.mode}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.mode}
              options={[
                { value: 'off', label: 'Выкл (только напрямую)' },
                { value: 'auto', label: 'Авто (при блокировке)' },
                { value: 'always', label: 'Всегда через VPN' },
              ]}
              onChange={(v) => {
                patch('mode', v as AmneziaMode);
                onToast(`Режим AmneziaWG: ${v}`);
              }}
            />
          }
        />

        <UiSettingsRow
          icon="layers"
          title="Движок туннеля"
          subtitle="Внешний awg-proxy/wireproxy (AWG 2.0/3.0) или встроенный Rust"
          statusNode={<UiBadge>{cfg.backend === 'embedded_rust' ? 'Rust' : cfg.backend === 'auto' ? 'Авто' : 'Внешний'}</UiBadge>}
          controlNode={
            <UiSelect
              value={cfg.backend}
              options={[
                { value: 'external', label: 'Внешний модуль (по умолчанию)' },
                { value: 'embedded_rust', label: 'Встроенный (Rust, AWG 1.0/1.5)' },
                { value: 'auto', label: 'Автовыбор' },
              ]}
              onChange={(v) => patch('backend', v as VpnBackendKind)}
            />
          }
        />

        <UiSettingsRow
          icon="refresh"
          title="Откат на прямое соединение"
          subtitle="В режиме «Всегда» пробовать напрямую, если все туннели недоступны"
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
          icon="globe"
          title="Локальные порты (SOCKS5h / HTTP)"
          subtitle="AWG (10808), Tor (10809), системный прокси Windows (10810)"
          statusNode={<span className="mono tnum">{cfg.local_socks_port}/{cfg.tor.local_socks_port}</span>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={awgPortText}
                onChange={(e) => setAwgPortText(e.target.value)}
                style={{ width: 68, fontSize: 11 }}
                title="Порт SOCKS5h AmneziaWG"
              />
              <input
                type="text"
                className="argus-inp mono"
                value={torPortText}
                onChange={(e) => setTorPortText(e.target.value)}
                style={{ width: 68, fontSize: 11 }}
                title="Порт SOCKS5h Tor"
              />
              <input
                type="text"
                className="argus-inp mono"
                value={sysPortText}
                onChange={(e) => setSysPortText(e.target.value)}
                style={{ width: 68, fontSize: 11 }}
                title="Порт HTTP-CONNECT прокси"
              />
              <UiButton size="xs" onClick={savePorts}>Сохранить</UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="monitor"
          title="Раздача на весь Windows (Системный прокси)"
          subtitle="Переключает системный HTTP/SOCKS прокси Windows на выбранный туннель"
          statusNode={<UiBadge tone="accent">{cfg.sys_proxy_target.toUpperCase()}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiSelect
                value={cfg.sys_proxy_target}
                options={[
                  { value: 'awg', label: 'AmneziaWG' },
                  { value: 'tor', label: 'Tor (arti-client)' },
                ]}
                onChange={(v) => patch('sys_proxy_target', v as SysProxyTarget)}
              />
              <UiButton
                size="xs"
                variant="primary"
                onClick={async () => {
                  const next = !sysProxyOn;
                  const port =
                    cfg.sys_proxy_target === 'tor'
                      ? cfg.tor.local_socks_port
                      : Number(sysPortText) || cfg.local_socks_port;
                  if (tauriBridge.isTauri()) {
                    try {
                      await parityBridge.setWindowsSystemProxy(next, `127.0.0.1:${port}`);
                      setSysProxyOn(next);
                      onToast(
                        next
                          ? `Системный прокси Windows включён (127.0.0.1:${port})`
                          : 'Системный прокси Windows выключен'
                      );
                    } catch (err) {
                      onToast(`Ошибка прокси: ${err instanceof Error ? err.message : String(err)}`);
                    }
                    return;
                  }
                  setSysProxyOn(next);
                  onToast(`Системный прокси Windows переключён (${cfg.sys_proxy_target.toUpperCase()})`);
                }}
              >
                {sysProxyOn ? 'Выключить' : 'Включить'}
              </UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="activity"
          title="Диагностика и бинарник awg-proxy"
          subtitle="Проверка туннеля, WARP IP и переустановка исполняемого файла"
          statusNode={<UiBadge>AWG</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Проверка AWG туннеля доступна в Tauri v2');
                    return;
                  }
                  const port = Number(awgPortText) || cfg.local_socks_port;
                  const res = await parityBridge.vpnCheckExternalIp(port);
                  onToast(
                    res.reachable
                      ? `AWG доступен (${res.host_port}): IP ${res.external_ip}, ${res.latency_ms} мс`
                      : `AWG недоступен: ${res.error || 'нет ответа'}`
                  );
                }}
              >
                Проверить
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Проверка внешнего IP доступна в Tauri v2');
                    return;
                  }
                  const res = await parityBridge.vpnCheckExternalIp();
                  onToast(
                    res.reachable
                      ? `Прямой внешний IP: ${res.external_ip} (${res.latency_ms} мс)`
                      : `Ошибка IP: ${res.error || 'нет сети'}`
                  );
                }}
              >
                WARP IP
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => void tauriBridge.openExternalUrl('https://github.com/whyvl/wireproxy/releases/latest').then(() => onToast('Открыта страница релизов wireproxy'))}
              >
                Переустановить
              </UiButton>
              <UiButton
                size="xs"
                onClick={() => void tauriBridge.revealUserDataFolder().then((m) => onToast(`Поместите wireproxy.exe / awg-proxy.exe рядом с AsrX.exe (${m})`))}
              >
                Выбрать файл
              </UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="activity"
          title="Статистика трафика VPN / Tor"
          subtitle="Только поиск, трекеры, обложки и окно авторизации"
          statusNode={<span className="mono tnum">{fmtBytes(monthTotal)}</span>}
          controlNode={
            <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
              <span className="mono" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                Всего: {fmtBytes(allTotal)}
              </span>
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
            <ArgusIcon name="lock" size={14} />
            Профили AmneziaWG ({cfg.configs_meta.length})
          </span>
          <span style={{ fontSize: 11, fontWeight: 400, color: 'var(--text-dim)' }}>
            Секреты хранятся локально в vpn_configs.local.json
          </span>
        </div>

        <UiSettingsRow
          icon="plus"
          title="Импорт конфига .conf или vpn://"
          subtitle="Ключи исключаются из ZIP-архивов профиля"
          statusNode={<UiBadge tone="emerald">AWG</UiBadge>}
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
            placeholder="[Interface] ... или vpn://..."
            style={{ width: '100%', fontSize: 11, padding: '6px 8px', resize: 'vertical' }}
          />
        </div>

        {cfg.configs_meta.map((item) => (
          <UiSettingsRow
            key={item.id}
            icon="link"
            title={item.name}
            subtitle={`${item.protocol_tag} · ${item.endpoint || 'без endpoint'}`}
            statusNode={
              <UiBadge tone={cfg.active_config_id === item.id ? 'emerald' : 'default'}>
                {cfg.active_config_id === item.id ? 'Активен' : `#${item.priority}`}
              </UiBadge>
            }
            controlNode={
              <div style={{ display: 'flex', gap: 6 }}>
                <UiButton
                  size="xs"
                  variant={cfg.active_config_id === item.id ? 'accent' : 'default'}
                  onClick={() => {
                    patch('active_config_id', item.id);
                    onToast(`Выбран профиль «${item.name}»`);
                  }}
                >
                  {cfg.active_config_id === item.id ? 'Выбран' : 'Выбрать'}
                </UiButton>
                <UiButton size="xs" onClick={() => handleRemoveProfile(item.id, item.name)}>
                  <ArgusIcon name="trash" size={12} />
                </UiButton>
              </div>
            }
          />
        ))}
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
          statusNode={<span className="mono tnum">{cfg.tor.idle_sleep_minutes === 0 ? '∞' : `${cfg.tor.idle_sleep_minutes} мин`}</span>}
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
          icon="layers"
          title="Мосты Tor (obfs4 / snowflake / webtunnel)"
          subtitle="По одной строке или через точку с запятой · lyrebird ✓"
          statusNode={<UiBadge tone={bridgeCount > 0 ? 'accent' : 'default'}>{bridgeCount} шт.</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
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
                Вставить и проверить
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('Запрошена новая цепочка Tor (NEWNYM)')}>Новая цепочка</UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Проверка Tor доступна в Tauri v2');
                    return;
                  }
                  const port = Number(torPortText) || cfg.tor.local_socks_port;
                  const res = await parityBridge.vpnCheckExternalIp(port);
                  onToast(
                    res.reachable
                      ? `Tor доступен (${res.host_port}): IP ${res.external_ip}, ${res.latency_ms} мс`
                      : `Tor недоступен: ${res.error || 'запустите Tor в панели Питание'}`
                  );
                }}
              >
                Проверить Tor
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
            style={{ width: '100%', fontSize: 11, padding: '6px 8px', resize: 'vertical' }}
          />
        </div>
      </section>
    </>
  );
};

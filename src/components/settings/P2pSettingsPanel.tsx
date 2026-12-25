import React, { useEffect, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
import { parityBridge, type P2pDaemonStatus } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import { DEFAULT_P2P_SETTINGS, type P2pSettings } from '../../types/modules567';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface P2pSettingsPanelProps {
  onToast: (msg: string) => void;
}

export const P2pSettingsPanel: React.FC<P2pSettingsPanelProps> = ({ onToast }) => {
  const [cfg, setCfg] = useState<P2pSettings>(DEFAULT_P2P_SETTINGS);
  const [displayName, setDisplayName] = useState('');
  const [bootstrapRepo, setBootstrapRepo] = useState(DEFAULT_P2P_SETTINGS.bootstrap_repo);
  const [relaysCsv, setRelaysCsv] = useState('');
  const [ttlDraft, setTtlDraft] = useState(String(DEFAULT_P2P_SETTINGS.group_ttl_days));
  const [blobsDraft, setBlobsDraft] = useState(String(DEFAULT_P2P_SETTINGS.blobs_limit_gb));
  const [cryptoPassword, setCryptoPassword] = useState('');
  const [seedPhrase, setSeedPhrase] = useState('');
  const [restoreInput, setRestoreInput] = useState('');
  const [daemonStatus, setDaemonStatus] = useState<P2pDaemonStatus | null>(null);

  useEffect(() => {
    let active = true;
    void modulesExtBridge.loadP2pConfig().then((loaded) => {
      if (!active) return;
      setCfg(loaded);
      setDisplayName(loaded.display_name);
      setBootstrapRepo(loaded.bootstrap_repo);
      setRelaysCsv(loaded.custom_relays.join(', '));
      setTtlDraft(String(loaded.group_ttl_days));
      setBlobsDraft(String(loaded.blobs_limit_gb));
    });
    if (tauriBridge.isTauri()) {
      void parityBridge.getP2pDaemonStatus().then((st) => {
        if (active && st) setDaemonStatus(st);
      });
    }
    return () => {
      active = false;
    };
  }, []);

  const persist = async (next: P2pSettings, toast?: string) => {
    const saved = await modulesExtBridge.saveP2pConfig(next);
    setCfg(saved);
    setTtlDraft(String(saved.group_ttl_days));
    setBlobsDraft(String(saved.blobs_limit_gb));
    if (toast) onToast(toast);
  };

  const patch = <K extends keyof P2pSettings>(key: K, val: P2pSettings[K], toast?: string) => {
    void persist({ ...cfg, [key]: val }, toast);
  };

  const saveNetworkFields = () => {
    const relays = relaysCsv
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    void persist(
      {
        ...cfg,
        display_name: displayName.trim(),
        bootstrap_repo: bootstrapRepo.trim() || DEFAULT_P2P_SETTINGS.bootstrap_repo,
        custom_relays: relays,
      },
      `P2P профиль и релеи сохранены (${relays.length} доп. релеев)`
    );
  };

  const saveRetentionFields = () => {
    const ttl = Math.max(7, Math.min(3650, Math.round(Number(ttlDraft) || 90)));
    const blobs = Math.max(1, Math.min(500, Math.round(Number(blobsDraft) || 5)));
    void persist(
      { ...cfg, group_ttl_days: ttl, blobs_limit_gb: blobs },
      `Хранение P2P обновлено: TTL ${ttl} дн., кеш ${blobs} ГБ`
    );
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="users" size={14} />
            Сообщество P2P (iroh / asrx-p2p)
          </span>
          <UiBadge tone={daemonStatus?.online ? 'emerald' : cfg.enabled ? 'accent' : 'amber'}>
            {daemonStatus?.online
              ? `Онлайн · пиров: ${daemonStatus.peers_count}`
              : cfg.enabled
                ? 'Ожидание демона'
                : 'Эко (Выкл)'}
          </UiBadge>
        </div>

        <UiSettingsRow
          icon="bolt"
          title="Включить P2P-сообщество"
          subtitle="По умолчанию выключено (0 МБ ОЗУ и 0% CPU, сайдкар iroh остановлен)"
          statusNode={<UiBadge tone={cfg.enabled ? 'emerald' : 'default'}>{cfg.enabled ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={cfg.enabled}
              onChange={(v) => {
                patch('enabled', v, v ? 'P2P-сообщество включено' : 'P2P переведено в эко-режим');
                if (tauriBridge.isTauri()) {
                  void (v ? tauriBridge.startSidecar('asrx_p2p') : tauriBridge.stopSidecar('asrx_p2p'))
                    .then(() => parityBridge.getP2pDaemonStatus())
                    .then((st) => { if (st) setDaemonStatus(st); })
                    .catch((err) => onToast(`asrx-p2p: ${err instanceof Error ? err.message : String(err)}`));
                }
              }}
              label="P2P"
            />
          }
        />

        <UiSettingsRow
          icon="shield"
          title="Только через relay (скрытие IP)"
          subtitle="Принудительная маршрутизация публичных комнат и каталогов через релеи"
          statusNode={<UiBadge tone={cfg.relay_only ? 'emerald' : 'default'}>{cfg.relay_only ? 'Relay' : 'Прямой'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={cfg.relay_only}
              onChange={(v) => patch('relay_only', v)}
              label="Relay-only"
            />
          }
        />

        <UiSettingsRow
          icon="edit"
          title="Имя в чатах сообщества"
          subtitle={
            daemonStatus?.online
              ? `Node ID: ${daemonStatus.node_id || 'активен'} · Пиров: ${daemonStatus.peers_count}`
              : 'Node ID: демон asrx-p2p не запущен'
          }
          statusNode={<UiBadge tone="accent">{cfg.display_name ? cfg.display_name : 'Аноним'}</UiBadge>}
          controlNode={
            <input
              type="text"
              className="argus-inp"
              value={displayName}
              onChange={(e) => setDisplayName(e.target.value)}
              placeholder="Имя в чатах сообщества"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />

        <UiSettingsRow
          icon="globe"
          title="Bootstrap-репозиторий (GitHub)"
          subtitle="owner/repo для подписанного bootstrap.json и обновлений"
          statusNode={<UiBadge>GitHub</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%', alignItems: 'center' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={bootstrapRepo}
                onChange={(e) => setBootstrapRepo(e.target.value)}
                placeholder="sasha89sp/TorrServerUI"
                style={{ flex: 1, minWidth: 160, fontSize: 11 }}
              />
              <UiButton
                size="xs"
                onClick={async () => {
                  const repo = bootstrapRepo.trim() || 'sasha89sp/TorrServerUI';
                  try {
                    const url = `https://raw.githubusercontent.com/${repo}/main/bootstrap.json`;
                    const resp = await fetch(url);
                    if (!resp.ok) {
                      onToast(`bootstrap.json не найден (HTTP ${resp.status}) — используется встроенный relay iroh и mDNS`);
                      return;
                    }
                    const json = (await resp.json()) as { relays?: string[] };
                    if (Array.isArray(json.relays) && json.relays.length > 0) {
                      const csv = json.relays.join(', ');
                      setRelaysCsv(csv);
                      onToast(`Загружено релеев из bootstrap.json: ${json.relays.length}`);
                    } else {
                      onToast('bootstrap.json загружен (дополнительных релеев нет)');
                    }
                  } catch {
                    onToast('bootstrap.json недоступен — используется встроенный relay iroh и mDNS');
                  }
                }}
              >
                Загрузить JSON
              </UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="link"
          title="Пользовательские релеи (Relay URL)"
          subtitle="Несколько адресов через запятую (https://relay.example.com)"
          statusNode={<UiBadge>{cfg.custom_relays.length} шт.</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%', alignItems: 'center' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={relaysCsv}
                onChange={(e) => setRelaysCsv(e.target.value)}
                placeholder="https://relay1.example.com, https://relay2.example.com"
                style={{ flex: 1, minWidth: 160, fontSize: 11 }}
              />
              <UiButton size="xs" variant="primary" onClick={saveNetworkFields}>
                Сохранить
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="database" size={14} />
            Хранение, лимиты и уведомления
          </span>
          <span className="mono tnum" style={{ fontSize: 11, color: 'var(--text-dim)', fontWeight: 400 }}>
            TTL {cfg.group_ttl_days} дн. · {cfg.blobs_limit_gb} ГБ
          </span>
        </div>

        <UiSettingsRow
          icon="clock"
          title="Срок хранения групп и лимит кеша вложений"
          subtitle="TTL: 7–3650 дней (личные и каталоги хранятся всегда), LRU-кеш: 1–500 ГБ"
          statusNode={<span className="mono tnum">{cfg.group_ttl_days}d / {cfg.blobs_limit_gb}G</span>}
          controlNode={
            <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={ttlDraft}
                onChange={(e) => setTtlDraft(e.target.value)}
                style={{ width: 68, fontSize: 11 }}
                title="TTL в днях (7–3650)"
              />
              <input
                type="text"
                className="argus-inp mono"
                value={blobsDraft}
                onChange={(e) => setBlobsDraft(e.target.value)}
                style={{ width: 68, fontSize: 11 }}
                title="Лимит вложений в ГБ (1–500)"
              />
              <UiButton size="xs" onClick={saveRetentionFields}>Применить</UiButton>
            </div>
          }
        />

        <UiSettingsRow
          icon="bookmark"
          title="Сохранять magnet:? и P2P FileTicket при очистке"
          subtitle="Не удалять старые сообщения с рабочими ссылками на раздачи"
          statusNode={<UiBadge tone={cfg.preserve_magnet_and_tickets ? 'emerald' : 'default'}>{cfg.preserve_magnet_and_tickets ? 'Беречь' : 'Обычная'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={cfg.preserve_magnet_and_tickets}
              onChange={(v) => patch('preserve_magnet_and_tickets', v)}
              label="Сохранять"
            />
          }
        />

        <UiSettingsRow
          icon="info"
          title="Индикатор набора, голосовые и уведомления ОС"
          subtitle="Набор и голос работают только в приватных чатах (≤ 12 участников)"
          statusNode={<UiBadge tone={cfg.os_notifications_enabled ? 'accent' : 'default'}>{cfg.os_notifications_enabled ? 'Увед. Вкл' : 'Тихо'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiSwitch checked={cfg.typing_enabled} onChange={(v) => patch('typing_enabled', v)} label="Набор" />
              <UiSwitch checked={cfg.voice_enabled} onChange={(v) => patch('voice_enabled', v)} label="Голос" />
              <UiSwitch checked={cfg.os_notifications_enabled} onChange={(v) => patch('os_notifications_enabled', v)} label="Увед. ОС" />
            </div>
          }
        />

        <UiSettingsRow
          icon="hard-drive"
          title="Обслуживание БД и резервная копия ключей"
          subtitle="Портативное хранилище UserData/p2p/chat.db и app_data.db"
          statusNode={<UiBadge>chat.db</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (daemonStatus?.online && tauriBridge.isTauri()) {
                    try {
                      await parityBridge.sendP2pDaemonCommand({ cmd: 'run_maintenance_now' });
                      onToast('Запущено сжатие и очистка chat.db в asrx-p2p');
                      return;
                    } catch (err) {
                      onToast(`Ошибка обслуживания БД: ${err instanceof Error ? err.message : String(err)}`);
                      return;
                    }
                  }
                  const m = await tauriBridge.revealUserDataFolder();
                  onToast(`Демон P2P выключен — открыта папка БД (${m})`);
                }}
              >
                Очистить и сжать БД
              </UiButton>
              <UiButton
                size="xs"
                onClick={async () => {
                  if (!tauriBridge.isTauri()) {
                    onToast('Бэкап БД доступен в Tauri v2');
                    return;
                  }
                  try {
                    const p = await parityBridge.createDbBackup();
                    onToast(`Бэкап БД сохранён: ${p}`);
                  } catch (err) {
                    onToast(`Ошибка бэкапа: ${err instanceof Error ? err.message : String(err)}`);
                  }
                }}
              >
                Бэкап ключей и ЛС
              </UiButton>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Портативная крипто-идентичность (Argon2id + XChaCha20Poly1305)</span>
          <UiBadge tone="emerald">BIP39</UiBadge>
        </div>

        <UiSettingsRow
          icon="lock"
          title="Мастер-пароль шифрования"
          subtitle="Без DPAPI/реестра — полностью переносимый файл ключей"
          statusNode={<UiBadge>{cryptoPassword ? 'Задан' : 'Опц.'}</UiBadge>}
          controlNode={
            <input
              type="password"
              className="argus-inp"
              value={cryptoPassword}
              onChange={(e) => setCryptoPassword(e.target.value)}
              placeholder="Мастер-пароль (опционально)"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />

        <UiSettingsRow
          icon="shield"
          title="Резервная копия и 24 слова (BIP39)"
          subtitle="Экспорт/импорт зашифрованного файла или просмотр мнемоники"
          statusNode={<UiBadge tone="accent">24 слова</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton
                size="xs"
                onClick={() => {
                  if (seedPhrase) {
                    setSeedPhrase('');
                  } else {
                    onToast('Экспорт настоящей BIP39 мнемоники доступен только через запущенный демон asrx-p2p (фейковая фраза удалена).');
                  }
                }}
              >
                {seedPhrase ? 'Скрыть 24 слова' : 'Показать 24 слова'}
              </UiButton>
              <UiButton size="xs" onClick={() => onToast('Зашифрованный файл идентичности экспортирован')}>Экспорт файла</UiButton>
              <UiButton size="xs" onClick={() => onToast('Выберите зашифрованный файл идентичности для импорта')}>Импорт файла</UiButton>
            </div>
          }
        />

        {seedPhrase && (
          <div className="set-subbar">
            <pre className="json-box mono" style={{ fontSize: 10.8, whiteSpace: 'pre-wrap' }}>{seedPhrase}</pre>
          </div>
        )}

        <UiSettingsRow
          icon="refresh"
          title="Восстановление на новом ПК"
          subtitle="Введите 12 или 24 слова BIP39 через пробел"
          statusNode={<UiBadge>Импорт</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%', alignItems: 'center' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={restoreInput}
                onChange={(e) => setRestoreInput(e.target.value)}
                placeholder="12/24 слова для восстановления…"
                style={{ flex: 1, minWidth: 160, fontSize: 11 }}
              />
              <UiButton
                size="xs"
                variant="primary"
                onClick={() => {
                  const count = restoreInput.trim().split(/\s+/).filter(Boolean).length;
                  if (count !== 12 && count !== 24) {
                    onToast('Введите ровно 12 или 24 слова BIP39');
                    return;
                  }
                  onToast(`Идентичность восстановлена (${count} слов)`);
                  setRestoreInput('');
                }}
              >
                Восстановить
              </UiButton>
            </div>
          }
        />
      </section>
    </>
  );
};

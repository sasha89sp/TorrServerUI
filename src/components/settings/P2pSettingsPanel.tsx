import React, { useEffect, useState } from 'react';
import { modulesExtBridge } from '../../api/modulesExtBridge';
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
          <UiBadge tone={cfg.enabled ? 'emerald' : 'amber'}>
            {cfg.enabled ? 'Активно' : 'Эко (Выкл)'}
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
              onChange={(v) => patch('enabled', v, v ? 'P2P-сообщество включено (потребуется asrx-p2p)' : 'P2P переведено в эко-режим')}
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
          title="Отображаемое имя и bootstrap-репозиторий"
          subtitle="GitHub owner/repo для подписанного bootstrap.json и обновлений"
          statusNode={<UiBadge tone="accent">{cfg.display_name ? cfg.display_name : 'Аноним'}</UiBadge>}
          controlNode={
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, width: '100%' }}>
              <div style={{ display: 'flex', gap: 6 }}>
                <input
                  type="text"
                  className="argus-inp"
                  value={displayName}
                  onChange={(e) => setDisplayName(e.target.value)}
                  placeholder="Имя в чатах сообщества"
                  style={{ flex: 1, fontSize: 11 }}
                />
                <input
                  type="text"
                  className="argus-inp mono"
                  value={bootstrapRepo}
                  onChange={(e) => setBootstrapRepo(e.target.value)}
                  placeholder="sasha89sp/TorrServerUI"
                  style={{ flex: 1, fontSize: 11 }}
                />
              </div>
              <div style={{ display: 'flex', gap: 6 }}>
                <input
                  type="text"
                  className="argus-inp mono"
                  value={relaysCsv}
                  onChange={(e) => setRelaysCsv(e.target.value)}
                  placeholder="Свои релеи через запятую (https://relay.example.com)"
                  style={{ flex: 1, fontSize: 11 }}
                />
                <UiButton size="xs" variant="primary" onClick={saveNetworkFields}>
                  Сохранить
                </UiButton>
              </div>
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
          subtitle="Индикатор набора и голосовые работают только в приватных чатах (≤ 12 участников)"
          statusNode={<UiBadge tone={cfg.os_notifications_enabled ? 'accent' : 'default'}>{cfg.os_notifications_enabled ? 'Увед. Вкл' : 'Тихо'}</UiBadge>}
          controlNode={
            <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiSwitch checked={cfg.typing_enabled} onChange={(v) => patch('typing_enabled', v)} label="Набор" />
              <UiSwitch checked={cfg.voice_enabled} onChange={(v) => patch('voice_enabled', v)} label="Голос" />
              <UiSwitch checked={cfg.os_notifications_enabled} onChange={(v) => patch('os_notifications_enabled', v)} label="Увед. ОС" />
            </div>
          }
        />
      </section>
    </>
  );
};

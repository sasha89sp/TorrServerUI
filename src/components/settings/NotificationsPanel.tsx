import React, { useEffect, useMemo, useState } from 'react';
import type { AppNotificationItem, NotificationPrefs } from '../../types/argus';
import {
  clearNotifications,
  loadNotificationPrefs,
  loadNotifications,
  markAllNotificationsRead,
  saveNotificationPrefs,
  subscribeNotifications,
} from '../../utils/notificationStore';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface NotificationsPanelProps {
  onToast: (msg: string) => void;
}

type FilterKind = 'all' | 'vpn' | 'warn_err' | 'f9' | 'system';

export const NotificationsPanel: React.FC<NotificationsPanelProps> = ({ onToast }) => {
  const [prefs, setPrefs] = useState<NotificationPrefs>(() => loadNotificationPrefs());
  const [items, setItems] = useState<AppNotificationItem[]>(() => loadNotifications());
  const [filter, setFilter] = useState<FilterKind>('all');

  useEffect(() => {
    const sync = () => {
      setItems(loadNotifications());
      setPrefs(loadNotificationPrefs());
    };
    const unsub = subscribeNotifications(sync);
    markAllNotificationsRead();
    return unsub;
  }, []);

  const patchPrefs = <K extends keyof NotificationPrefs>(key: K, val: NotificationPrefs[K]) => {
    const next = saveNotificationPrefs({ ...prefs, [key]: val });
    setPrefs(next);
  };

  const unreadCount = useMemo(() => items.filter((i) => !i.read).length, [items]);

  const filtered = useMemo(() => {
    return items.filter((item) => {
      if (filter === 'vpn') {
        const m = item.module.toLowerCase();
        return m.includes('vpn') || m.includes('tor') || m.includes('прокси');
      }
      if (filter === 'warn_err') {
        return item.level === 'warn' || item.level === 'error';
      }
      if (filter === 'f9') {
        return item.module.toLowerCase().includes('скриншот') || item.title.includes('F9');
      }
      if (filter === 'system') {
        const m = item.module.toLowerCase();
        return !m.includes('vpn') && !m.includes('tor') && !m.includes('скриншот');
      }
      return true;
    });
  }, [items, filter]);

  const levelTone = (level: AppNotificationItem['level']) => {
    if (level === 'ok') return 'emerald';
    if (level === 'warn') return 'amber';
    if (level === 'error') return 'rose';
    return 'accent';
  };

  const levelLabel = (level: AppNotificationItem['level']) => {
    if (level === 'ok') return 'OK';
    if (level === 'warn') return 'Внимание';
    if (level === 'error') return 'Ошибка';
    return 'Инфо';
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="bell" size={14} />
            Уведомления — параметры всплывающих карточек и журнала
          </span>
          <UiBadge tone={prefs.show_popups ? 'emerald' : 'default'}>
            {prefs.show_popups ? 'Включены' : 'Тихий режим'}
          </UiBadge>
        </div>

        <UiSettingsRow
          icon="bell"
          title="Всплывающие уведомления в правом нижнем углу"
          subtitle="Показывает карточки друг над другом без перекрытия; важные события всегда дублируются в журнал ниже"
          statusNode={<UiBadge tone={prefs.show_popups ? 'emerald' : 'default'}>{prefs.show_popups ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={prefs.show_popups}
              onChange={(v) => patchPrefs('show_popups', v)}
              label="Показывать"
            />
          }
        />

        <UiSettingsRow
          icon="shield"
          title="Уведомления VPN / перебора профилей / Win Прокси"
          subtitle="Оповещает при переключении профиля #1→#2, отключении Win Прокси и переходе на обычный интернет"
          statusNode={<UiBadge tone={prefs.vpn_alerts ? 'emerald' : 'default'}>{prefs.vpn_alerts ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={prefs.vpn_alerts}
              onChange={(v) => patchPrefs('vpn_alerts', v)}
              label="VPN-алерты"
            />
          }
        />

        <UiSettingsRow
          icon="clock"
          title="Длительность показа карточки"
          subtitle="Через сколько секунд всплывающее уведомление автоматически скрывается"
          statusNode={<span className="mono tnum">{prefs.popup_duration_sec} с</span>}
          controlNode={
            <UiSelect
              value={String(prefs.popup_duration_sec)}
              options={[
                { value: '2', label: '2 секунды' },
                { value: '4', label: '4 секунды (по умолч.)' },
                { value: '6', label: '6 секунд' },
                { value: '10', label: '10 секунд' },
              ]}
              onChange={(v) => patchPrefs('popup_duration_sec', Number(v))}
            />
          }
        />

        <UiSettingsRow
          icon="layers"
          title="Максимум одновременных карточек в стопке"
          subtitle="Новые уведомления аккуратно выстраиваются сверху без перекрытия предыдущих"
          statusNode={<span className="mono tnum">{prefs.max_visible_popups} шт.</span>}
          controlNode={
            <UiSelect
              value={String(prefs.max_visible_popups)}
              options={[
                { value: '3', label: 'До 3 карточек' },
                { value: '5', label: 'До 5 карточек (по умолч.)' },
                { value: '7', label: 'До 7 карточек' },
              ]}
              onChange={(v) => patchPrefs('max_visible_popups', Number(v))}
            />
          }
        />

        <UiSettingsRow
          icon="activity"
          title="Сохранять в журнал только важные события"
          subtitle="VPN/Tor, ошибки, предупреждения, F9-скриншоты, обновления, загрузки и бэкапы (без мелких тостов копирования)"
          statusNode={<UiBadge tone={prefs.important_only ? 'accent' : 'default'}>{prefs.important_only ? 'Важные' : 'Все'}</UiBadge>}
          controlNode={
            <UiSwitch
              checked={prefs.important_only}
              onChange={(v) => patchPrefs('important_only', v)}
              label="Важные"
            />
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="info" size={14} />
            Журнал важных уведомлений ({items.length})
            {unreadCount > 0 && <UiBadge tone="accent">Новых: {unreadCount}</UiBadge>}
          </span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <UiButton
              size="xs"
              onClick={() => {
                markAllNotificationsRead();
                onToast('Все уведомления отмечены прочитанными');
              }}
            >
              Отметить прочитанными
            </UiButton>
            <UiButton
              size="xs"
              onClick={() => {
                const txt = filtered
                  .map(
                    (x) =>
                      `[${new Date(x.timestamp_ms).toLocaleString('ru-RU')}] [${x.level.toUpperCase()}] [${x.module}] ${x.title}: ${x.message}`
                  )
                  .join('\n');
                navigator.clipboard?.writeText(txt).catch(() => undefined);
                onToast(`Скопировано уведомлений: ${filtered.length}`);
              }}
            >
              Копировать
            </UiButton>
            <UiButton
              size="xs"
              variant="rose"
              onClick={() => {
                clearNotifications();
                onToast('Журнал уведомлений очищен');
              }}
            >
              Очистить
            </UiButton>
          </div>
        </div>

        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', padding: '8px 12px', borderBottom: '1px solid var(--border)' }}>
          {([
            ['all', `Все (${items.length})`],
            ['vpn', 'VPN / Прокси / Tor'],
            ['warn_err', 'Предупреждения и ошибки'],
            ['f9', 'Скриншоты F9'],
            ['system', 'Прочее / Система'],
          ] as const).map(([id, label]) => (
            <UiButton key={id} size="xs" variant={filter === id ? 'accent' : 'default'} onClick={() => setFilter(id)}>
              {label}
            </UiButton>
          ))}
        </div>

        <div style={{ maxHeight: 420, overflowY: 'auto' }}>
          {filtered.length === 0 ? (
            <div style={{ padding: '24px 16px', textAlign: 'center', fontSize: 12, color: 'var(--text-muted)' }}>
              Важных уведомлений пока нет. Здесь автоматически собираются события VPN (отказ, переключение #1→#2, отключение Win Прокси), ошибки загрузок, обновления и скриншоты F9.
            </div>
          ) : (
            filtered.map((item) => (
              <div
                key={item.id}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                  padding: '9px 14px',
                  borderBottom: '1px solid var(--border-soft)',
                  background: item.read ? undefined : 'rgba(var(--accent-rgb), 0.04)',
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                  <span className="mono tnum" style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>
                    {new Date(item.timestamp_ms).toLocaleString('ru-RU')}
                  </span>
                  <UiBadge tone={levelTone(item.level)}>{levelLabel(item.level)}</UiBadge>
                  <UiBadge>{item.module}</UiBadge>
                  <strong style={{ fontSize: 12 }}>{item.title}</strong>
                </div>
                <div style={{ fontSize: 11.6, color: 'var(--text-muted)', lineHeight: 1.4 }}>{item.message}</div>
              </div>
            ))
          )}
        </div>
      </section>
    </>
  );
};

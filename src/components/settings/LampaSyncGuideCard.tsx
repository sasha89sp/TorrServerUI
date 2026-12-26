import React, { useCallback, useEffect, useState } from 'react';
import { parityBridge, type TvClientRecord } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface LampaSyncGuideCardProps {
  baseUrl: string;
  pluginUrl: string;
  onToast: (msg: string) => void;
}

function formatAgo(unixSec: number): string {
  if (!unixSec) return '—';
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
  if (diff < 60) return 'только что';
  if (diff < 3600) return `${Math.floor(diff / 60)} мин назад`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} ч назад`;
  return `${Math.floor(diff / 86400)} дн назад`;
}

export const LampaSyncGuideCard: React.FC<LampaSyncGuideCardProps> = ({
  baseUrl,
  pluginUrl,
  onToast,
}) => {
  const [open, setOpen] = useState(false);
  const [clients, setClients] = useState<TvClientRecord[]>([]);
  const [loading, setLoading] = useState(false);

  const loadClients = useCallback(async (manual = false) => {
    if (!tauriBridge.isTauri()) return;
    setLoading(true);
    try {
      const list = await parityBridge.getLampaTvClients();
      setClients(Array.isArray(list) ? list : []);
      if (manual) {
        logUiAction('Smart TV', 'ok', 'Обновлён список ТВ-клиентов Lampa', `Найдено: ${list.length}`);
      }
    } catch {
      // keep previous list
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open) void loadClients(false);
  }, [open, loadClients]);

  const copyText = (label: string, value: string) => {
    if (navigator.clipboard) void navigator.clipboard.writeText(value);
    logUiAction('Smart TV', 'ok', `Скопирован ${label}`, value);
    onToast(`${label} скопирован: ${value}`);
  };

  const withPluginCount = clients.filter((c) => c.has_plugin).length;

  return (
    <div
      style={{
        borderTop: '1px solid var(--border-soft)',
        background: 'var(--bg-input)',
        fontSize: 11.2,
        color: 'var(--text-muted)',
        lineHeight: 1.5,
      }}
    >
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        style={{
          width: '100%',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
          padding: '9px 14px',
          background: 'transparent',
          border: 'none',
          color: 'var(--text)',
          cursor: 'pointer',
          fontSize: 11.6,
          fontWeight: 600,
          textAlign: 'left',
          flexWrap: 'wrap',
        }}
      >
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
          <ArgusIcon name={open ? 'chevron-down' : 'chevron-right'} size={13} />
          Как работает синхронизация ТВ (Samsung / Android TV / ПК)
        </span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          {clients.length > 0 && (
            <UiBadge tone={withPluginCount > 0 ? 'emerald' : 'accent'}>
              {clients.length} устр.{withPluginCount > 0 ? ` · ${withPluginCount} с плаг.` : ''}
            </UiBadge>
          )}
          <UiBadge>{open ? 'Свернуть' : 'Инструкция'}</UiBadge>
        </span>
      </button>

      {open && (
        <div style={{ padding: '0 14px 12px', display: 'flex', flexDirection: 'column', gap: 10 }}>
          <div style={{ overflowX: 'auto', border: '1px solid var(--border)', borderRadius: 6 }}>
            <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 11 }}>
              <thead>
                <tr style={{ background: 'var(--bg-surface)', color: 'var(--text)' }}>
                  <th style={{ textAlign: 'left', padding: '6px 8px', borderBottom: '1px solid var(--border)' }}>Функция</th>
                  <th style={{ textAlign: 'left', padding: '6px 8px', borderBottom: '1px solid var(--border)' }}>Без плагина</th>
                  <th style={{ textAlign: 'left', padding: '6px 8px', borderBottom: '1px solid var(--border)' }}>С плагином lampa-sync.js</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--text)' }}>Галочки просмотренных серий (/viewed)</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--emerald)' }}>Да (Samsung ↔ Android TV)</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--emerald)' }}>Да + авто на ≥90%</td>
                </tr>
                <tr>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--text)' }}>Последняя открытая серия</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--emerald)' }}>Да (по имени файла /stream)</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--emerald)' }}>Да (S1E3 / 2x05)</td>
                </tr>
                <tr>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--text)' }}>Точные секунды паузы (MM:SS)</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--text-dim)' }}>Нет (знает только плеер ТВ)</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--emerald)' }}>Да (двусторонне)</td>
                </tr>
                <tr>
                  <td style={{ padding: '5px 8px', color: 'var(--text)' }}>Автопродолжение с другого ТВ / ПК</td>
                  <td style={{ padding: '5px 8px', color: 'var(--text-dim)' }}>Нет</td>
                  <td style={{ padding: '5px 8px', color: 'var(--emerald)' }}>Да (по настройке «Автопродолжение»)</td>
                </tr>
              </tbody>
            </table>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            <div>
              <strong style={{ color: 'var(--text)' }}>Шаг 1 — Без плагина (работает сразу):</strong>{' '}
              в Lampa откройте <em>Настройки → TorrServer</em> и укажите адрес сервера{' '}
              <span className="mono" style={{ color: 'var(--text)' }}>{baseUrl}</span>.
              {' '}Так сразу синхронизируются галочки просмотренных серий (<span className="mono">/viewed</span>) между Samsung TV, Android TV и AsrX.
            </div>
            <div>
              <strong style={{ color: 'var(--text)' }}>Шаг 2 — С плагином (точные секунды и автопродолжение):</strong>{' '}
              в Lampa на каждом ТВ откройте <em>Настройки → Расширения → Добавить плагин</em> и вставьте{' '}
              <span className="mono" style={{ color: 'var(--text)' }}>{pluginUrl}</span>, затем перезапустите Lampa.
            </div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', paddingTop: 2 }}>
              <UiButton size="xs" onClick={() => copyText('Адрес сервера', baseUrl)}>
                <ArgusIcon name="copy" size={11} />
                Копировать адрес Lampa
              </UiButton>
              <UiButton size="xs" onClick={() => copyText('URL плагина', pluginUrl)}>
                <ArgusIcon name="copy" size={11} />
                Копировать URL плагина
              </UiButton>
              <UiButton size="xs" onClick={() => void loadClients(true)} disabled={loading}>
                <ArgusIcon name="refresh" size={11} />
                {loading ? 'Обновление…' : 'Обновить список ТВ'}
              </UiButton>
            </div>
          </div>

          <div
            style={{
              border: '1px solid var(--border)',
              borderRadius: 6,
              padding: '7px 10px',
              background: 'var(--bg-surface)',
              display: 'flex',
              flexDirection: 'column',
              gap: 5,
            }}
          >
            <div style={{ fontWeight: 600, color: 'var(--text)', fontSize: 11 }}>
              Подключавшиеся устройства
            </div>
            {clients.length === 0 ? (
              <div style={{ color: 'var(--text-dim)', fontSize: 10.8 }}>
                {tauriBridge.isTauri()
                  ? 'Пока никто не подключался. Откройте Lampa на Samsung или Android TV и нажмите «Обновить список ТВ».'
                  : 'Список живых ТВ-клиентов доступен в приложении AsrX (Tauri v2).'}
              </div>
            ) : (
              clients.map((c) => (
                <div
                  key={c.client_key}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    flexWrap: 'wrap',
                    padding: '3px 0',
                    borderTop: '1px solid var(--border-soft)',
                  }}
                >
                  <span style={{ color: 'var(--text)', minWidth: 0 }}>
                    {c.label}{' '}
                    <span style={{ color: 'var(--text-dim)', fontSize: 10.4 }}>· {formatAgo(c.last_seen)}</span>
                  </span>
                  <UiBadge tone={c.has_plugin ? 'emerald' : 'default'}>
                    {c.has_plugin ? 'С плагином' : 'Без плагина'}
                  </UiBadge>
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  );
};

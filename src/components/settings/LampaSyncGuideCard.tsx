import React, { useCallback, useEffect, useState } from 'react';
import {
  parityBridge,
  type TvAdbStatus,
  type TvClientRecord,
} from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';
import { QrCodeSvg } from './QrCodeSvg';

interface LampaSyncGuideCardProps {
  baseUrl: string;
  pluginUrl: string;
  shortPluginUrl?: string;
  setupPageUrl?: string;
  msxUrl?: string;
  defaultTvIp?: string;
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
  shortPluginUrl,
  setupPageUrl,
  msxUrl,
  defaultTvIp,
  onToast,
}) => {
  const [open, setOpen] = useState(false);
  const [clients, setClients] = useState<TvClientRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [qrKind, setQrKind] = useState<'go' | 'short' | 'msx'>('go');

  const [adbIp, setAdbIp] = useState(defaultTvIp || '');
  const [adbStatus, setAdbStatus] = useState<TvAdbStatus | null>(null);
  const [adbBusy, setAdbBusy] = useState(false);
  const [adbFeedback, setAdbFeedback] = useState<string>('');

  const effShort = shortPluginUrl || `${baseUrl.replace(/\/$/, '')}/s`;
  const effSetup = setupPageUrl || `${baseUrl.replace(/\/$/, '')}/go`;
  const effMsx = msxUrl || `${baseUrl.replace(/\/$/, '')}/msx/start.json`;
  const qrValue = qrKind === 'go' ? effSetup : qrKind === 'short' ? effShort : effMsx;

  useEffect(() => {
    if (defaultTvIp && !adbIp) {
      setAdbIp(defaultTvIp);
    }
  }, [defaultTvIp, adbIp]);

  const loadClients = useCallback(async (manual = false) => {
    if (!tauriBridge.isTauri()) return;
    setLoading(true);
    try {
      const list = await parityBridge.getLampaTvClients();
      setClients(Array.isArray(list) ? list : []);
      if (!adbIp && Array.isArray(list) && list.length > 0 && list[0].ip) {
        setAdbIp(list[0].ip);
      }
      if (manual) {
        logUiAction('Smart TV', 'ok', 'Обновлён список ТВ-клиентов Lampa', `Найдено: ${list.length}`);
      }
    } catch {
      // keep previous list
    } finally {
      setLoading(false);
    }
  }, [adbIp]);

  const checkAdb = useCallback(async (ipOverride?: string) => {
    if (!tauriBridge.isTauri()) return;
    const ipVal = (ipOverride ?? adbIp).trim();
    try {
      const st = await parityBridge.tvAdbStatus(ipVal);
      setAdbStatus(st);
    } catch {
      // ignore
    }
  }, [adbIp]);

  useEffect(() => {
    if (open) {
      void loadClients(false);
      void checkAdb();
    }
  }, [open, loadClients, checkAdb]);

  const copyText = (label: string, value: string) => {
    if (navigator.clipboard) void navigator.clipboard.writeText(value);
    logUiAction('Smart TV', 'ok', `Скопирован ${label}`, value);
    onToast(`${label} скопирован: ${value}`);
  };

  const handleInstallAdb = async () => {
    setAdbBusy(true);
    setAdbFeedback('Скачиваю официальный Google platform-tools (~6 МБ)…');
    try {
      const res = await parityBridge.tvAdbInstallTools();
      setAdbFeedback(res.message);
      onToast(res.message);
      await checkAdb();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setAdbFeedback(msg);
      onToast(`ADB: ${msg}`);
    } finally {
      setAdbBusy(false);
    }
  };

  const handleAdbAction = async (
    action: 'connect' | 'send_text' | 'open_url' | 'grant_bubbleupnp',
    payload?: string
  ) => {
    const ipVal = adbIp.trim();
    if (!ipVal) {
      setAdbFeedback('Укажите IP-адрес ТВ (например 192.168.1.51)');
      return;
    }
    setAdbBusy(true);
    try {
      const res = await parityBridge.tvAdbRunAction(ipVal, action, payload);
      setAdbFeedback(res.message);
      onToast(res.message);
      await checkAdb(ipVal);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setAdbFeedback(msg);
      onToast(msg);
    } finally {
      setAdbBusy(false);
    }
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
          Синхронизация Lampa ТВ v1.8.7 · QR и быстрая установка (без пульта)
        </span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          {clients.length > 0 && (
            <UiBadge tone={withPluginCount > 0 ? 'emerald' : 'accent'}>
              {clients.length} устр.{withPluginCount > 0 ? ` · ${withPluginCount} с плаг.` : ''}
            </UiBadge>
          )}
          <UiBadge>{open ? 'Свернуть' : 'Открыть'}</UiBadge>
        </span>
      </button>

      {open && (
        <div style={{ padding: '0 14px 12px', display: 'flex', flexDirection: 'column', gap: 10 }}>
          {/* Capabilities table */}
          <div style={{ overflowX: 'auto', border: '1px solid var(--border)', borderRadius: 6 }}>
            <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 11 }}>
              <thead>
                <tr style={{ background: 'var(--bg-surface)', color: 'var(--text)' }}>
                  <th style={{ textAlign: 'left', padding: '6px 8px', borderBottom: '1px solid var(--border)' }}>Функция</th>
                  <th style={{ textAlign: 'left', padding: '6px 8px', borderBottom: '1px solid var(--border)' }}>Без плагина (:8091)</th>
                  <th style={{ textAlign: 'left', padding: '6px 8px', borderBottom: '1px solid var(--border)' }}>С плагином /s (v1.8.7)</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--text)' }}>Галочки серий и прогресс в списке Lampa</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--emerald)' }}>Галочки (/viewed) + ~% потока VLC</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--emerald)' }}>Галочки + Lampa.Timeline + кросс-релизы</td>
                </tr>
                <tr>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--text)' }}>Точные секунды паузы (MM:SS) и автопродолжение</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--text-dim)' }}>Нет (только ~% при чтении потока)</td>
                  <td style={{ padding: '5px 8px', borderBottom: '1px solid var(--border-soft)', color: 'var(--emerald)' }}>Да (встроенный + внешний Vimu / MX / VLC)</td>
                </tr>
                <tr>
                  <td style={{ padding: '5px 8px', color: 'var(--text)' }}>Если ПК с AsrX был выключен</td>
                  <td style={{ padding: '5px 8px', color: 'var(--text-dim)' }}>—</td>
                  <td style={{ padding: '5px 8px', color: 'var(--emerald)' }}>Офлайн-очередь на ТВ + автоотправка</td>
                </tr>
              </tbody>
            </table>
          </div>

          {/* QR + Zero-typing onboarding */}
          <div
            style={{
              display: 'flex',
              gap: 12,
              flexWrap: 'wrap',
              alignItems: 'center',
              border: '1px solid var(--border)',
              borderRadius: 6,
              padding: 10,
              background: 'var(--bg-surface)',
            }}
          >
            <QrCodeSvg value={qrValue} size={108} title={qrValue} />
            <div style={{ flex: '1 1 240px', minWidth: 0, display: 'flex', flexDirection: 'column', gap: 6 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                <strong style={{ color: 'var(--text)', fontSize: 11.4 }}>
                  Подключение с телефона (0 букв с пульта):
                </strong>
                <div style={{ display: 'inline-flex', gap: 4, flexWrap: 'wrap' }}>
                  {[
                    ['go', 'Мастер /go'],
                    ['short', 'Плагин /s'],
                    ['msx', 'MSX (без плагина)'],
                  ].map(([k, lbl]) => (
                    <UiButton
                      key={k}
                      size="xs"
                      variant={qrKind === k ? 'primary' : 'default'}
                      onClick={() => setQrKind(k as 'go' | 'short' | 'msx')}
                    >
                      {lbl}
                    </UiButton>
                  ))}
                </div>
              </div>
              <div>
                1. Наведите камеру телефона на QR — откроется <span className="mono" style={{ color: 'var(--text)' }}>{qrValue}</span>.<br />
                2. Скопируйте короткую ссылку <span className="mono" style={{ color: 'var(--accent)' }}>{effShort}</span> и вставьте её на ТВ через приложение пульта («Google TV» для Яндекс ТВ или «SmartThings» для Samsung) в <em>Настройки → Расширения</em>. Добавляется 1 раз, дальше обновляется сам. <strong>После добавления плагина на Android ТВ (APK) обязательно полностью закройте Lampa</strong> (смахнуть или «Остановить», не кнопкой «Домой») и откройте заново.
              </div>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                <UiButton size="xs" variant="primary" onClick={() => copyText('Короткий URL плагина (/s)', effShort)}>
                  <ArgusIcon name="copy" size={11} />
                  Копировать /s
                </UiButton>
                <UiButton size="xs" onClick={() => copyText('URL Lampa (:8091)', baseUrl)}>
                  <ArgusIcon name="copy" size={11} />
                  Адрес :8091
                </UiButton>
                <UiButton size="xs" onClick={() => copyText('Страница /go', effSetup)}>
                  <ArgusIcon name="copy" size={11} />
                  Мастер /go
                </UiButton>
                <UiButton size="xs" onClick={() => copyText('Полный URL плагина', pluginUrl)}>
                  <ArgusIcon name="copy" size={11} />
                  Полный .js
                </UiButton>
              </div>
            </div>
          </div>

          {/* Wi-Fi ADB 1-click sender for Yandex TV / Android TV */}
          <div
            style={{
              border: '1px solid var(--border)',
              borderRadius: 6,
              padding: '8px 10px',
              background: 'var(--bg-surface)',
              display: 'flex',
              flexDirection: 'column',
              gap: 6,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
              <span style={{ fontWeight: 600, color: 'var(--text)', fontSize: 11.2 }}>
                Яндекс ТВ / Android TV — вставка ссылки и настройка с ПК по Wi-Fi (ADB)
              </span>
              {adbStatus && (
                <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
                  <UiBadge tone={adbStatus.adb_found ? 'emerald' : 'amber'}>
                    {adbStatus.adb_found ? `ADB: ${adbStatus.adb_source}` : 'ADB не установлен'}
                  </UiBadge>
                  {adbStatus.tv_ip && (
                    <UiBadge tone={adbStatus.port_5555_open ? 'emerald' : 'default'}>
                      {adbStatus.port_5555_open ? ':5555 открыт' : ':5555 закрыт'}
                    </UiBadge>
                  )}
                </div>
              )}
            </div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={adbIp}
                onChange={(e) => setAdbIp(e.target.value)}
                placeholder="IP ТВ (напр. 192.168.1.51)"
                style={{ width: 156, height: 26, fontSize: 11 }}
              />
              <UiButton size="xs" disabled={adbBusy} onClick={() => void checkAdb()}>
                Проверить ADB
              </UiButton>
              {adbStatus && !adbStatus.adb_found && (
                <UiButton size="xs" variant="primary" disabled={adbBusy} onClick={() => void handleInstallAdb()}>
                  Скачать ADB (~6 МБ)
                </UiButton>
              )}
              <UiButton
                size="xs"
                variant="primary"
                disabled={adbBusy || !adbIp.trim()}
                onClick={() => void handleAdbAction('send_text', effShort)}
                title="Откройте поле «Добавить плагин» в Lampa на ТВ и нажмите — текст вставится сам"
              >
                Вставить /s на экран ТВ
              </UiButton>
              <UiButton
                size="xs"
                disabled={adbBusy || !adbIp.trim()}
                onClick={() => void handleAdbAction('open_url', effSetup)}
                title="Открыть страницу быстрого копирования /go в браузере ТВ"
              >
                Открыть /go на ТВ
              </UiButton>
              <UiButton
                size="xs"
                disabled={adbBusy || !adbIp.trim()}
                onClick={() => void handleAdbAction('grant_bubbleupnp')}
                title="Выдать BubbleUPnP разрешение «Показывать поверх других приложений» по ADB"
              >
                Разрешить BubbleUPnP
              </UiButton>
            </div>
            {(adbFeedback || adbStatus?.hint) && (
              <div style={{ fontSize: 10.6, color: adbFeedback ? 'var(--text)' : 'var(--text-dim)' }}>
                {adbFeedback || adbStatus?.hint}
              </div>
            )}
          </div>

          {/* Connected TVs list */}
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
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
              <span style={{ fontWeight: 600, color: 'var(--text)', fontSize: 11 }}>
                Подключавшиеся устройства и последний просмотр
              </span>
              <UiButton size="xs" onClick={() => void loadClients(true)} disabled={loading}>
                <ArgusIcon name="refresh" size={11} />
                {loading ? 'Обновление…' : 'Обновить'}
              </UiButton>
            </div>
            {clients.length === 0 ? (
              <div style={{ color: 'var(--text-dim)', fontSize: 10.8 }}>
                {tauriBridge.isTauri()
                  ? 'Пока никто не подключался. Откройте Lampa на Samsung или Яндекс ТВ и нажмите «Обновить».'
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
                    padding: '4px 0',
                    borderTop: '1px solid var(--border-soft)',
                  }}
                >
                  <div style={{ minWidth: 0, display: 'flex', flexDirection: 'column' }}>
                    <span style={{ color: 'var(--text)' }}>
                      {c.label}{' '}
                      <span style={{ color: 'var(--text-dim)', fontSize: 10.4 }}>· {formatAgo(c.last_seen)}</span>
                    </span>
                    {(c.last_title || c.last_resume) && (
                      <span style={{ fontSize: 10.4, color: 'var(--accent)' }}>
                        {[c.last_title, c.last_resume].filter(Boolean).join(' · ')}
                      </span>
                    )}
                    {!c.has_plugin && (
                      <span style={{ fontSize: 10.1, color: 'var(--amber)' }}>
                        Плагин /s с этого IP ещё не загружался: после добавления /s в Android APK полностью закройте Lampa (смахнуть / «Остановить») и откройте заново (если Lampa открыта по https://, используйте http://lampa.mx). Прогресс потока VLC пишется по байтам (~%).
                      </span>
                    )}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    {c.ip && (
                      <UiButton
                        size="xs"
                        onClick={() => {
                          setAdbIp(c.ip);
                          void checkAdb(c.ip);
                        }}
                        title="Подставить IP в ADB-панель выше"
                      >
                        IP → ADB
                      </UiButton>
                    )}
                    <UiBadge tone={c.has_plugin ? 'emerald' : 'amber'}>
                      {c.has_plugin ? 'С плагином' : 'Без плагина'}
                    </UiBadge>
                  </div>
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  );
};

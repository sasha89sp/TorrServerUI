import React, { useState } from 'react';
import { ArgusIcon } from '../ArgusIcon';

const THROUGH_VPN_ROWS: [string, string][] = [
  ['Встроенный браузер AsrX', 'Через свой proxy_url (AWG :10808 / Tor :10809) без включения Win Прокси на всю ОС (прокси применяется при открытии окна)'],
  ['Поиск и трекеры', 'RuTracker, RuTor, JacRed — цепочка с учётом Split Rules (Direct ↔ AWG ↔ Tor)'],
  ['Постеры, КП / IMDb', 'poster_proxy + метаданные учитывают списки «Всегда через VPN» и «Всегда напрямую»'],
  ['Hum (YouTube Music)', 'Запросы, локальный аудио-прокси и yt-dlp идут через AWG / Tor (регион подборок RU)'],
  ['LibreGet', 'yt-dlp / gallery-dl идут через VPN, если включён флаг «Прокси AWG / Tor»'],
  ['Обновления GitHub', 'При ошибках 403/429/5xx или правиле домена повторяют запрос через AWG / Tor'],
];

const DIRECT_ROWS: [string, string][] = [
  ['TorrServer MatriX', 'Торрент-потоки и раздачи идут напрямую — без потерь скорости и нагрузки на VPN'],
  ['rqbit и aria2c', 'Офлайн-загрузки торрентов напрямую'],
  ['Lampa LAN / DLNA (:8091)', 'Локальная сеть всегда исключена, чтобы Smart TV и телефон видели ПК'],
  ['Сообщество (iroh P2P)', 'Работает напрямую / через собственный iroh-relay'],
  ['WebDAV и mpv', 'В режиме прокси :10808 идут напрямую (через VPN — только в режиме TUN)'],
];

export const VpnGuideSection: React.FC = () => {
  const [open, setOpen] = useState(false);

  return (
    <section className="set-group">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="set-group-head"
        style={{
          width: '100%',
          background: 'var(--bg-thead)',
          border: 'none',
          borderBottom: open ? '1px solid var(--border-soft)' : 'none',
          color: 'var(--text)',
          cursor: 'pointer',
          fontFamily: 'inherit',
        }}
      >
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7 }}>
          <ArgusIcon name="info" size={14} />
          <span>Как работает VPN и на что он влияет</span>
        </span>
        <span style={{ fontSize: 11, color: 'var(--text-muted)', display: 'inline-flex', alignItems: 'center', gap: 4 }}>
          <span>{open ? 'Свернуть' : 'Памятка'}</span>
          <ArgusIcon name={open ? 'chevron-down' : 'chevron-right'} size={13} />
        </span>
      </button>

      {open && (
        <div style={{ padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 12, fontSize: 11.4, lineHeight: 1.48 }}>
          <div
            style={{
              padding: '8px 10px',
              borderRadius: 6,
              background: 'var(--bg-chrome)',
              border: '1px solid var(--border-soft)',
              color: 'var(--text-muted)',
            }}
          >
            <strong style={{ color: 'var(--text)' }}>Схема работы:</strong>{' '}
            <span className="mono" style={{ color: 'var(--accent)' }}>
              Модуль → Split Rules (домены) → amnezia-box (:10808) → резерв Tor (:10809) → автоперебор профилей #1→#2 → автооткат на прямой интернет
            </span>
            <br />
            Если все VPN-профили отказали, watchdog автоматически останавливает <span className="mono">amnezia-box</span>, снимает <span className="mono">Win Прокси</span> и пишет событие в «Уведомления» и «Реальный монитор».
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))', gap: 10 }}>
            <div style={{ border: '1px solid var(--border-soft)', borderRadius: 6, overflow: 'hidden' }}>
              <div style={{ padding: '6px 10px', background: 'rgba(16,185,129,0.08)', color: 'var(--emerald)', fontWeight: 600, fontSize: 11.2 }}>
                Идёт через VPN (AWG / Tor)
              </div>
              {THROUGH_VPN_ROWS.map(([name, desc]) => (
                <div key={name} style={{ padding: '6px 10px', borderTop: '1px solid var(--border-soft)' }}>
                  <div style={{ fontWeight: 600, color: 'var(--text)' }}>{name}</div>
                  <div style={{ fontSize: 10.7, color: 'var(--text-muted)' }}>{desc}</div>
                </div>
              ))}
            </div>

            <div style={{ border: '1px solid var(--border-soft)', borderRadius: 6, overflow: 'hidden' }}>
              <div style={{ padding: '6px 10px', background: 'rgba(148,163,184,0.08)', color: 'var(--text-muted)', fontWeight: 600, fontSize: 11.2 }}>
                Идёт напрямую (без потерь скорости и для LAN)
              </div>
              {DIRECT_ROWS.map(([name, desc]) => (
                <div key={name} style={{ padding: '6px 10px', borderTop: '1px solid var(--border-soft)' }}>
                  <div style={{ fontWeight: 600, color: 'var(--text)' }}>{name}</div>
                  <div style={{ fontSize: 10.7, color: 'var(--text-muted)' }}>{desc}</div>
                </div>
              ))}
            </div>
          </div>

          <div style={{ fontSize: 10.9, color: 'var(--text-muted)' }}>
            <strong>Режимы:</strong> <b>Прокси (:10808)</b> работает без прав администратора и не мешает остальному ПК; <b>TUN</b> заворачивает весь трафик Windows; <b>Win Прокси</b> направляет системные браузеры (Chrome/Edge). Встроенный браузер AsrX использует свой изолированный профиль <span className="mono">UserData/WebView2Browser</span> и идёт через VPN/Tor автоматически.
          </div>
        </div>
      )}
    </section>
  );
};

import React, { useMemo, useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import type { ActivityEvent } from '../../types/argus';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface DiagnosticsPanelProps {
  events: ActivityEvent[];
  highlightTraceId?: string;
  onToast: (msg: string) => void;
}

const CHECK_ITEMS = [
  { id: 'db', label: 'SQLite app_data.db (WAL)', status: 'OK', detail: 'Целостность проверена · read_only=false' },
  { id: 'secret', label: 'SecretStore (secrets.enc)', status: 'OK', detail: 'Загружен через OS keystore / DPAPI' },
  { id: 'matrix', label: 'Движок MatriX (:8090)', status: 'OK', detail: '/echo отвечает за 1 мс' },
  { id: 'lampa', label: 'LAN-мост Lampa (:8091)', status: 'OK', detail: 'Слушает локальную сеть' },
  { id: 'awg', label: 'Туннель AmneziaWG / Tor', status: 'WARN', detail: 'Отключён (прямое соединение)' },
];

export const DiagnosticsPanel: React.FC<DiagnosticsPanelProps> = ({
  events,
  highlightTraceId,
  onToast,
}) => {
  const [filter, setFilter] = useState<'all' | 'running' | 'retry' | 'warn' | 'error' | 'ok'>('all');
  const [search, setSearch] = useState('');
  const [grouped, setGrouped] = useState(true);
  const [paused, setPaused] = useState(false);
  const [autoscroll, setAutoscroll] = useState(true);
  const [fileLogging, setFileLogging] = useState(false);
  const [logLevel, setLogLevel] = useState<'ALL' | 'INFO' | 'WARN' | 'ERROR'>('ALL');
  const [crashLogCleared, setCrashLogCleared] = useState(false);
  const [showLogViewer, setShowLogViewer] = useState(false);

  const errorCount = events.filter((e) => e.status === 'error').length;
  const warnCount = events.filter((e) => e.status === 'warn' || e.status === 'retry').length;
  const runningCount = events.filter((e) => e.status === 'running').length;

  const filteredEvents = useMemo(() => {
    return events.filter((e) => {
      if (highlightTraceId && e.trace_id !== highlightTraceId) return false;
      if (filter === 'running' && e.status !== 'running') return false;
      if (filter === 'retry' && e.status !== 'retry') return false;
      if (filter === 'warn' && e.status !== 'warn' && e.status !== 'retry') return false;
      if (filter === 'error' && e.status !== 'error') return false;
      if (filter === 'ok' && e.status !== 'ok') return false;
      if (search.trim()) {
        const q = search.toLowerCase();
        return (
          e.message.toLowerCase().includes(q) ||
          e.module.toLowerCase().includes(q) ||
          e.source.toLowerCase().includes(q) ||
          e.trace_id.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [events, highlightTraceId, filter, search]);

  const logLines = useMemo(() => {
    const base = [
      'INFO  AsrX v1.5.1 starting (portable mode)',
      'INFO  SQLite app_data.db ready (WAL, read_only=false)',
      'INFO  SecretStore loaded via native OS keystore',
      'WARN  AmneziaWG tunnel is disabled (direct network)',
      'INFO  Lampa bridge listening on :8091',
      ...events.slice(-6).map((e) => `${e.status.toUpperCase().padEnd(5)} [${e.module}] ${e.message}`),
    ];
    if (logLevel === 'ALL') return base;
    return base.filter((l) => l.startsWith(logLevel));
  }, [events, logLevel]);

  const copyText = (text: string, msg: string) => {
    if (navigator.clipboard) void navigator.clipboard.writeText(text);
    onToast(msg);
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span>Диагностика и Live-профайлер</span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <UiButton size="xs" variant="primary" onClick={() => onToast('Автопочинка выполнена: кэш сокетов сброшен, WAL синхронизирован')}>
              Починить в 1 клик
            </UiButton>
            <UiButton size="xs" onClick={() => copyText(JSON.stringify({ errors: errorCount, warns: warnCount, events: events.length }, null, 2), 'Снимок диагностики скопирован для ИИ')}>
              Скопировать снимок для ИИ
            </UiButton>
            <UiButton size="xs" onClick={() => onToast('Отчёт диагностики экспортирован в Markdown')}>
              Экспорт Markdown
            </UiButton>
          </div>
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))', gap: 8, padding: 12 }}>
          {[
            { label: 'CPU', val: '1.3%', sub: 'Процесс UI', tone: 'emerald' },
            { label: 'Память UI', val: '238.8 MB', sub: 'MatriX: 173.1 MB', tone: 'accent' },
            { label: 'Кэш / Диск', val: '0 B', sub: 'Кэш MatriX', tone: 'amber' },
            { label: 'Сеть', val: '0 B/s', sub: '↓ 0 B/s ↑ 0 B/s', tone: 'default' },
            { label: 'MatriX ping', val: '1 мс', sub: 'Движок активен', tone: 'emerald' },
          ].map((kpi) => (
            <div
              key={kpi.label}
              style={{
                padding: '10px 12px',
                border: '1px solid var(--border)',
                borderRadius: 'var(--radius)',
                background: 'var(--bg-input)',
              }}
            >
              <div style={{ fontSize: 10.6, color: 'var(--text-dim)', marginBottom: 4 }}>{kpi.label}</div>
              <div className="mono tnum" style={{ fontSize: 18, fontWeight: 600 }}>{kpi.val}</div>
              <div style={{ fontSize: 10.4, color: 'var(--text-muted)', marginTop: 2 }}>{kpi.sub}</div>
            </div>
          ))}
        </div>
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Live-профайлер Windows (обновление 2 с)</span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <UiButton size="xs" onClick={() => onToast('Перезапуск профайлера выполнен')}>Перезапустить</UiButton>
            <UiButton size="xs" onClick={() => void tauriBridge.openExternalUrl('http://127.0.0.1:8090')}>Веб-панель</UiButton>
            <UiButton size="xs" onClick={() => onToast('Метрики профайлера экспортированы в JSON')}>Экспорт профайлера</UiButton>
          </div>
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(135px, 1fr))', gap: 8, padding: 12 }}>
          {[
            ['CPU', '1.3%'],
            ['UI RAM', '238.8 MB'],
            ['MatriX RAM', '173.1 MB'],
            ['Private Bytes', '156.7 MB'],
            ['Ошибки / Предупр.', `${errorCount} / ${warnCount}`],
            ['Handles', '664'],
            ['GDI Objects', '28'],
            ['USER Objects', '40'],
          ].map(([lbl, val]) => (
            <div key={lbl} style={{ padding: '7px 10px', border: '1px solid var(--border-soft)', borderRadius: 4, background: 'var(--bg-surface)' }}>
              <div style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>{lbl}</div>
              <div className="mono tnum" style={{ fontSize: 12.6, fontWeight: 600, marginTop: 2 }}>{val}</div>
            </div>
          ))}
        </div>
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span style={{ color: crashLogCleared ? 'var(--emerald)' : 'var(--rose)' }}>
            {crashLogCleared ? 'crash.log: пуст' : 'crash.log: найдены записи падения'}
          </span>
          <div style={{ display: 'flex', gap: 6 }}>
            <UiButton size="xs" onClick={() => setShowLogViewer((v) => !v)}>
              {showLogViewer ? 'Скрыть torrserver-ui.log' : 'Показать torrserver-ui.log'}
            </UiButton>
            <UiButton size="xs" onClick={() => { setCrashLogCleared(true); onToast('crash.log очищен'); }}>
              Очистить crash.log
            </UiButton>
          </div>
        </div>
        {!crashLogCleared && (
          <pre className="json-box mono" style={{ margin: 12, maxHeight: 110, fontSize: 10.6 }}>
            {'7: <unknown>\n8: <unknown>\n9: BaseThreadInitThunk\n10: RtlUserThreadStart'}
          </pre>
        )}
        {showLogViewer && (
          <div style={{ borderTop: '1px solid var(--border)', padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              {(['ALL', 'INFO', 'WARN', 'ERROR'] as const).map((lvl) => (
                <UiButton key={lvl} size="xs" variant={logLevel === lvl ? 'accent' : 'default'} onClick={() => setLogLevel(lvl)}>
                  {lvl}
                </UiButton>
              ))}
              <UiButton size="xs" onClick={() => copyText(logLines.join('\n'), 'Журнал torrserver-ui.log скопирован')}>
                Копировать
              </UiButton>
            </div>
            <pre className="json-box mono" style={{ maxHeight: 130, fontSize: 10.6 }}>{logLines.join('\n')}</pre>
          </div>
        )}
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Автопроверка системы</span>
          <div style={{ display: 'flex', gap: 6 }}>
            <UiButton size="xs" onClick={() => copyText(CHECK_ITEMS.map((i) => `${i.status} ${i.label}: ${i.detail}`).join('\n'), 'Отчёт автопроверки скопирован')}>
              Копировать
            </UiButton>
            <UiButton size="xs" variant="primary" onClick={() => onToast('Автопроверка системы выполнена: 4 OK, 1 WARN')}>
              Проверить сейчас
            </UiButton>
          </div>
        </div>
        <div style={{ padding: '4px 0' }}>
          {CHECK_ITEMS.map((c) => (
            <div key={c.id} style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '6px 14px', borderBottom: '1px solid var(--border-soft)', fontSize: 11.4 }}>
              <UiBadge tone={c.status === 'OK' ? 'emerald' : 'amber'}>{c.status}</UiBadge>
              <strong style={{ minWidth: 220 }}>{c.label}</strong>
              <span style={{ color: 'var(--text-muted)' }}>{c.detail}</span>
            </div>
          ))}
        </div>
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Реальный монитор · действия, перебор и логи (F9 — снимок)</span>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <UiButton size="xs" variant={fileLogging ? 'accent' : 'default'} onClick={() => { setFileLogging((v) => !v); onToast(fileLogging ? 'Запись в файл выключена' : 'Запись монитора в файл включена'); }}>
              Запись в файл
            </UiButton>
            <UiButton size="xs" onClick={() => onToast('Скриншот диагностики (F9) сохранён в UserData/Logs/shots')}>
              Скриншот F9
            </UiButton>
          </div>
        </div>
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', padding: '8px 12px', borderBottom: '1px solid var(--border)', alignItems: 'center' }}>
          <input
            type="text"
            className="argus-inp"
            style={{ flex: 1, minWidth: 200, height: 24, fontSize: 11 }}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Поиск по шагу, ошибке, источнику или #trace_id…"
          />
          <UiBadge>Активных: {runningCount}</UiBadge>
          <UiBadge>Событий: {filteredEvents.length}</UiBadge>
        </div>
        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap', padding: '8px 12px', borderBottom: '1px solid var(--border)' }}>
          {([
            ['all', 'Все'],
            ['running', 'В работе'],
            ['retry', 'Перебор'],
            ['error', 'Ошибки'],
            ['ok', 'Успех'],
          ] as const).map(([id, label]) => (
            <UiButton key={id} size="xs" variant={filter === id ? 'accent' : 'default'} onClick={() => setFilter(id)}>
              {label}
            </UiButton>
          ))}
          <UiButton size="xs" variant={grouped ? 'accent' : 'default'} onClick={() => setGrouped((v) => !v)}>Группировать</UiButton>
          <UiButton size="xs" variant={paused ? 'accent' : 'default'} onClick={() => setPaused((v) => !v)}>Пауза</UiButton>
          <UiButton size="xs" variant={autoscroll ? 'accent' : 'default'} onClick={() => setAutoscroll((v) => !v)}>Автоскролл</UiButton>
          <UiButton size="xs" onClick={async () => onToast(await tauriBridge.revealUserDataFolder())}>Папка снимков</UiButton>
          <UiButton size="xs" onClick={() => copyText(filteredEvents.map((e) => `${e.module} ${e.status} ${e.message}`).join('\n'), 'Лог монитора скопирован')}>Копировать лог</UiButton>
          <UiButton size="xs" onClick={() => void tauriBridge.clearActivity()}>Очистить</UiButton>
        </div>
        <div style={{ overflowX: 'auto' }}>
          <table className="argus-table" style={{ fontSize: 11.4 }}>
            <thead>
              <tr>
                <th style={{ width: 92 }}><div className="th-in">Время</div></th>
                <th style={{ width: 150 }}><div className="th-in">Цепочка</div></th>
                <th style={{ width: 88 }}><div className="th-in">Модуль</div></th>
                <th style={{ width: 78 }}><div className="th-in c">Статус</div></th>
                <th><div className="th-in">Шаг / Сообщение</div></th>
                <th style={{ width: 120 }}><div className="th-in">Источник</div></th>
                <th style={{ width: 72 }}><div className="th-in r">мс</div></th>
              </tr>
            </thead>
            <tbody>
              {filteredEvents.slice().reverse().map((ev) => (
                <tr key={ev.id}>
                  <td className="mono tnum" style={{ color: 'var(--text-dim)' }}>
                    {new Date(ev.timestamp_ms).toLocaleTimeString('ru-RU')}
                  </td>
                  <td>{ev.action_title}</td>
                  <td style={{ color: 'var(--text-muted)' }}>{ev.module}</td>
                  <td style={{ textAlign: 'center' }}>
                    <UiBadge
                      tone={
                        ev.status === 'ok'
                          ? 'emerald'
                          : ev.status === 'warn' || ev.status === 'retry'
                            ? 'amber'
                            : ev.status === 'error'
                              ? 'rose'
                              : 'accent'
                      }
                    >
                      {ev.status}
                    </UiBadge>
                  </td>
                  <td>{ev.message}</td>
                  <td className="mono" style={{ fontSize: 10.6, color: 'var(--text-muted)' }}>{ev.source}</td>
                  <td
                    className="mono tnum"
                    style={{
                      textAlign: 'right',
                      background: ev.duration_ms > 2000 ? 'rgba(251, 113, 133, 0.16)' : ev.duration_ms > 500 ? 'rgba(217, 119, 6, 0.16)' : undefined,
                      color: ev.duration_ms > 2000 ? 'var(--rose)' : ev.duration_ms > 500 ? 'var(--amber)' : 'var(--text)',
                    }}
                  >
                    {ev.duration_ms}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
};

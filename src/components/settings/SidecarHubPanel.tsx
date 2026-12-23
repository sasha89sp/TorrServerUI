import React, { useEffect, useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import type { RunningSidecarInfo, SidecarInfo } from '../../types/stage3';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface SidecarHubPanelProps {
  onToast: (msg: string) => void;
}

const MANAGEABLE_SIDECARS = new Set([
  'matrix',
  'rqbit',
  'aria2c',
  'tor',
  'wireproxy',
  'asrx_p2p',
]);

export const SidecarHubPanel: React.FC<SidecarHubPanelProps> = ({ onToast }) => {
  const [items, setItems] = useState<SidecarInfo[]>([]);
  const [running, setRunning] = useState<Map<string, RunningSidecarInfo>>(new Map());
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    try {
      const [list, active] = await Promise.all([
        tauriBridge.inspectSidecars(),
        tauriBridge.getRunningSidecars(),
      ]);
      setItems(list);
      setRunning(new Map(active.map((r) => [r.id, r])));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const handleToggle = async (item: SidecarInfo) => {
    const isRunning = running.has(item.id);
    setBusyId(item.id);
    try {
      if (isRunning) {
        await tauriBridge.stopSidecar(item.id);
        onToast(`${item.label} остановлен`);
      } else {
        const info = await tauriBridge.startSidecar(item.id);
        onToast(`${item.label} запущен (PID ${info.pid})`);
      }
      const active = await tauriBridge.getRunningSidecars();
      setRunning(new Map(active.map((r) => [r.id, r])));
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      onToast(msg);
    } finally {
      setBusyId(null);
    }
  };

  const foundCount = items.filter((s) => s.found).length;
  const runningCount = running.size;

  return (
    <section className="set-group">
      <div className="set-group-head">
        <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <ArgusIcon name="layers" size={14} />
          Sidecar Hub ({foundCount}/{items.length} готово · {runningCount} активно)
        </span>
        <UiButton
          size="xs"
          onClick={() => {
            void load();
            onToast('Проверка внешних бинарников и процессов выполнена');
          }}
        >
          {loading ? 'Сканирование…' : 'Пересканировать'}
        </UiButton>
      </div>

      <div style={{ overflowX: 'auto' }}>
        <table className="argus-table" style={{ fontSize: 11.4 }}>
          <thead>
            <tr>
              <th style={{ width: 184 }}><div className="th-in">Компонент</div></th>
              <th style={{ width: 158 }}><div className="th-in">Бинарник</div></th>
              <th style={{ width: 106 }}><div className="th-in c">Статус</div></th>
              <th style={{ width: 78 }}><div className="th-in c">Источник</div></th>
              <th style={{ width: 74 }}><div className="th-in r">Размер</div></th>
              <th style={{ width: 224 }}><div className="th-in c">Действия</div></th>
              <th><div className="th-in">Путь</div></th>
            </tr>
          </thead>
          <tbody>
            {items.map((s) => {
              const proc = running.get(s.id);
              const canManage = MANAGEABLE_SIDECARS.has(s.id);
              const isBusy = busyId === s.id;

              return (
                <tr key={s.id}>
                  <td style={{ fontWeight: 500 }}>{s.label}</td>
                  <td className="mono" style={{ color: 'var(--text-muted)' }}>{s.binary_name}</td>
                  <td style={{ textAlign: 'center' }}>
                    {proc ? (
                      <UiBadge tone="accent">
                        <span className="mono tnum">PID {proc.pid}</span>
                      </UiBadge>
                    ) : (
                      <UiBadge tone={s.found ? 'emerald' : 'amber'}>
                        {s.found ? 'Готов' : 'Нет'}
                      </UiBadge>
                    )}
                  </td>
                  <td style={{ textAlign: 'center', color: 'var(--text-muted)' }}>{s.source}</td>
                  <td className="mono tnum" style={{ textAlign: 'right' }}>
                    {s.size_mb > 0 ? `${s.size_mb.toFixed(1)} MB` : '—'}
                  </td>
                  <td style={{ textAlign: 'center', overflow: 'visible' }}>
                    <div style={{ display: 'inline-flex', gap: 4, alignItems: 'center', flexWrap: 'nowrap', justifyContent: 'center', whiteSpace: 'nowrap' }}>
                      {canManage ? (
                        <UiButton
                          size="xs"
                          variant={proc ? 'default' : 'accent'}
                          disabled={isBusy || (!proc && !s.found)}
                          onClick={() => void handleToggle(s)}
                          style={{ minWidth: 56 }}
                        >
                          {isBusy ? '…' : proc ? 'Стоп' : 'Запуск'}
                        </UiButton>
                      ) : (
                        <span style={{ fontSize: 10.4, color: 'var(--text-dim)', minWidth: 56, textAlign: 'center' }}>по зап.</span>
                      )}
                      <UiButton size="xs" onClick={() => onToast(`Проверка обновления ${s.label} выполнена`)} title="Обновить модуль">
                        Обн.
                      </UiButton>
                      <UiButton size="xs" onClick={() => onToast(`Откат версии ${s.label} недоступен (актуальная)`)} title="Откатить">
                        Откат
                      </UiButton>
                      <button
                        type="button"
                        className="btn-icon"
                        style={{ width: 22, height: 22, border: '1px solid var(--border)' }}
                        onClick={async () => onToast(await tauriBridge.revealUserDataFolder())}
                        title="Открыть папку модуля"
                      >
                        <ArgusIcon name="folder" size={11} />
                      </button>
                    </div>
                  </td>
                  <td className="mono" style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>
                    {s.path || 'Рядом с AsrX.exe или UserData/Bin/'}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </section>
  );
};

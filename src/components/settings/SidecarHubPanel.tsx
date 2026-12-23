import React, { useEffect, useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import type { SidecarInfo } from '../../types/stage3';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface SidecarHubPanelProps {
  onToast: (msg: string) => void;
}

export const SidecarHubPanel: React.FC<SidecarHubPanelProps> = ({ onToast }) => {
  const [items, setItems] = useState<SidecarInfo[]>([]);
  const [loading, setLoading] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      const list = await tauriBridge.inspectSidecars();
      setItems(list);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const foundCount = items.filter((s) => s.found).length;

  return (
    <section className="set-group">
      <div className="set-group-head">
        <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <ArgusIcon name="layers" size={14} />
          Sidecar Hub ({foundCount}/{items.length})
        </span>
        <UiButton
          size="xs"
          onClick={() => {
            void load();
            onToast('Проверка внешних бинарников выполнена');
          }}
        >
          {loading ? 'Сканирование…' : 'Пересканировать'}
        </UiButton>
      </div>

      <div style={{ overflowX: 'auto' }}>
        <table className="argus-table" style={{ fontSize: 11.4 }}>
          <thead>
            <tr>
              <th style={{ width: 210 }}><div className="th-in">Компонент</div></th>
              <th style={{ width: 170 }}><div className="th-in">Бинарник</div></th>
              <th style={{ width: 100 }}><div className="th-in c">Статус</div></th>
              <th style={{ width: 96 }}><div className="th-in c">Источник</div></th>
              <th style={{ width: 84 }}><div className="th-in r">Размер</div></th>
              <th><div className="th-in">Путь</div></th>
            </tr>
          </thead>
          <tbody>
            {items.map((s) => (
              <tr key={s.id}>
                <td style={{ fontWeight: 500 }}>{s.label}</td>
                <td className="mono" style={{ color: 'var(--text-muted)' }}>{s.binary_name}</td>
                <td style={{ textAlign: 'center' }}>
                  <UiBadge tone={s.found ? 'emerald' : 'amber'}>
                    {s.found ? 'Готов' : 'Нет'}
                  </UiBadge>
                </td>
                <td style={{ textAlign: 'center', color: 'var(--text-muted)' }}>{s.source}</td>
                <td className="mono tnum" style={{ textAlign: 'right' }}>
                  {s.size_mb > 0 ? `${s.size_mb.toFixed(1)} MB` : '—'}
                </td>
                <td className="mono" style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>
                  {s.path || 'Рядом с AsrX.exe или UserData/Bin/'}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
};

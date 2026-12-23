import React, { useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import type { MediaRow } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';

export type DlInspectorTab = 'file' | 'tv' | 'engine' | 'space';

interface DownloadsInspectorTabsProps {
  tab: DlInspectorTab;
  row: MediaRow;
  selectedFiles: Set<string>;
  onToggleFile: (f: string) => void;
  onRowAction: (actionId: string, row: MediaRow) => void;
  onToast: (msg: string) => void;
}

export const DownloadsInspectorTabs: React.FC<DownloadsInspectorTabsProps> = ({
  tab,
  row,
  selectedFiles,
  onToggleFile,
  onRowAction,
  onToast,
}) => {
  const [orderMode, setOrderMode] = useState('sequential');
  const [tvDevice, setTvDevice] = useState('auto');
  const [lanBridge, setLanBridge] = useState(true);
  const [showOffline, setShowOffline] = useState(true);
  const [syncViewed, setSyncViewed] = useState(true);
  const [dlnaEnabled, setDlnaEnabled] = useState(true);
  const [engine, setEngine] = useState('hybrid');
  const [threads, setThreads] = useState('2');
  const [speedLimit, setSpeedLimit] = useState('0');
  const [seeding, setSeeding] = useState(false);
  const [autoPause, setAutoPause] = useState(true);
  const [wakeLock, setWakeLock] = useState(false);
  const [catFolders, setCatFolders] = useState(true);
  const [quietMode, setQuietMode] = useState(false);
  const [onDone, setOnDone] = useState('nothing');

  if (tab === 'file') {
    return (
      <div className="z6-block" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6 }}>
          <UiBadge tone="accent">Приоритет #1</UiBadge>
          <UiBadge tone="emerald">BLAKE3: OK</UiBadge>
        </div>

        <UiButton size="xs" variant="primary" onClick={() => onToast(`Запуск следующей серии: ${row.title}`)}>
          <ArgusIcon name="play" size={11} /> Запустить след. серию
        </UiButton>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          {row.files.map((f) => {
            const checked = selectedFiles.has(f);
            return (
              <button
                key={f}
                type="button"
                onClick={() => onToggleFile(f)}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  width: '100%',
                  textAlign: 'left',
                  fontSize: 10.6,
                  padding: '5px 7px',
                  borderRadius: 4,
                  background: checked ? 'rgba(var(--accent-rgb), 0.12)' : 'var(--bg-input)',
                  border: `1px solid ${checked ? 'rgba(var(--accent-rgb), 0.45)' : 'var(--border-soft)'}`,
                  color: 'var(--text)',
                  cursor: 'pointer',
                }}
              >
                <ArgusIcon name={checked ? 'check-square' : 'square'} size={12} />
                <span className="mono" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1 }}>
                  {f}
                </span>
              </button>
            );
          })}
        </div>

        <UiSelect
          compact
          value={orderMode}
          onChange={setOrderMode}
          options={[
            { value: 'sequential', label: 'По порядку (для стриминга)' },
            { value: 'rarest', label: 'Сначала редкие куски' },
            { value: 'largest', label: 'Сначала крупные файлы' },
          ]}
        />

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5 }}>
          <UiButton size="xs" onClick={() => onToast(`Проверка BLAKE3 запущена: ${row.title}`)}>Проверить BLAKE3</UiButton>
          <UiButton size="xs" onClick={() => onToast(`Поднято на #1 в очереди: ${row.title}`)}>▲ #1 в очереди</UiButton>
          <UiButton size="xs" onClick={() => onRowAction('act_copy_magnet', row)}>Magnet</UiButton>
          <UiButton size="xs" onClick={() => onToast(`LAN HTTP: http://192.168.1.82:8091/dl/${row.infohash.slice(0, 8)}`)}>LAN HTTP</UiButton>
          <UiButton size="xs" onClick={async () => onToast(await tauriBridge.revealUserDataFolder())}>Показать в папке</UiButton>
          <UiButton size="xs" onClick={() => onToast(`Отправлено в Сообщество P2P: ${row.title}`)}>В Сообщество</UiButton>
        </div>

        <UiButton size="xs" onClick={() => onRowAction('act_delete_disk', row)}>
          <ArgusIcon name="trash" size={11} /> Удалить загрузку…
        </UiButton>
      </div>
    );
  }

  if (tab === 'tv') {
    return (
      <div className="z6-block" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <div style={{ fontSize: 11, color: 'var(--text-dim)' }}>DLNA Телевизор</div>
        <div style={{ display: 'flex', gap: 5 }}>
          <UiSelect
            compact
            value={tvDevice}
            onChange={setTvDevice}
            style={{ flex: 1 }}
            options={[
              { value: 'auto', label: 'Автовыбор ТВ в сети' },
              { value: 'lg', label: 'LG OLED (192.168.1.44)' },
              { value: 'samsung', label: 'Samsung TV (192.168.1.51)' },
            ]}
          />
          <UiButton size="xs" onClick={() => onToast('Поиск DLNA ТВ в сети завершён')}>Найти ТВ</UiButton>
        </div>

        <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 11.2, cursor: 'pointer' }}>
          <UiSwitch checked={lanBridge} onChange={setLanBridge} label="Включить LAN-мост" />
        </label>
        <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 11.2, cursor: 'pointer' }}>
          <UiSwitch checked={showOffline} onChange={setShowOffline} label="Показывать офлайн-файлы" />
        </label>
        <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 11.2, cursor: 'pointer' }}>
          <UiSwitch checked={syncViewed} onChange={setSyncViewed} label="Синхронизация просмотренных серий" />
        </label>
        <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 11.2, cursor: 'pointer' }}>
          <UiSwitch checked={dlnaEnabled} onChange={setDlnaEnabled} label="Встроенный DLNA/UPnP-сервер" />
        </label>

        <input type="text" className="argus-inp mono" readOnly value="http://192.168.1.82:8091" style={{ fontSize: 10.6 }} />
        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
          {[
            ['Lampa URL', 'http://192.168.1.82:8091'],
            ['Плагин', 'http://192.168.1.82:8091/lampa-sync.js'],
            ['Все M3U', 'http://192.168.1.82:8091/all.m3u'],
            ['Офлайн M3U', 'http://192.168.1.82:8091/offline.m3u'],
            ['MSX', 'http://192.168.1.82:8091/msx/start.json'],
          ].map(([label, url]) => (
            <UiButton
              key={label}
              size="xs"
              onClick={() => {
                if (navigator.clipboard) void navigator.clipboard.writeText(url);
                onToast(`${label} скопирован`);
              }}
            >
              {label}
            </UiButton>
          ))}
        </div>
      </div>
    );
  }

  if (tab === 'engine') {
    return (
      <div className="z6-block" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <UiSelect
          compact
          value={engine}
          onChange={setEngine}
          options={[
            { value: 'librqbit', label: 'librqbit' },
            { value: 'aria2c', label: 'aria2c' },
            { value: 'hybrid', label: 'Гибрид (rqbit + aria2c)' },
            { value: 'matrix', label: 'MatriX' },
          ]}
        />
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
          <div>
            <div style={{ fontSize: 10.2, color: 'var(--text-dim)', marginBottom: 3 }}>Потоки</div>
            <UiSelect compact value={threads} onChange={setThreads} options={['1', '2', '3', '4'].map((v) => ({ value: v, label: `${v}` }))} />
          </div>
          <div>
            <div style={{ fontSize: 10.2, color: 'var(--text-dim)', marginBottom: 3 }}>Лимит</div>
            <UiSelect compact value={speedLimit} onChange={setSpeedLimit} options={[{ value: '0', label: '∞' }, { value: '5', label: '5 МБ/с' }, { value: '10', label: '10 МБ/с' }]} />
          </div>
        </div>
        <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
          <UiButton size="xs" onClick={() => onToast('Скачивание aria2c…')}>Скачать</UiButton>
          <UiButton size="xs" onClick={() => onToast('Укажите aria2c.exe')}>Указать</UiButton>
          <UiButton size="xs" onClick={() => onToast('aria2c найден')}>Найти aria2c</UiButton>
        </div>
        <UiSwitch checked={seeding} onChange={setSeeding} label="Помогать раздаче (Ratio 2.0)" />
        <UiSwitch checked={autoPause} onChange={setAutoPause} label="Автопауза при стриме" />
        <UiSwitch checked={wakeLock} onChange={setWakeLock} label="Wake Lock (не усыплять)" />
        <UiSwitch checked={catFolders} onChange={setCatFolders} label="Сортировать по папкам категорий" />
        <UiSwitch checked={quietMode} onChange={setQuietMode} label="Тихий режим днём" />
        <UiSelect
          compact
          value={onDone}
          onChange={setOnDone}
          options={[
            { value: 'nothing', label: 'По завершении: Ничего' },
            { value: 'stop_seed', label: 'Остановить раздачу' },
            { value: 'sleep', label: 'Перевести ПК в сон' },
          ]}
        />
        <div style={{ display: 'flex', gap: 5 }}>
          <UiButton size="xs" style={{ flex: 1 }} onClick={async () => onToast(await tauriBridge.revealUserDataFolder())}>Открыть папку</UiButton>
          <UiButton size="xs" style={{ flex: 1 }} onClick={() => onToast('Выберите папку загрузок')}>Выбрать…</UiButton>
        </div>
      </div>
    );
  }

  return (
    <div className="z6-block" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
      <table className="z6-kv tnum">
        <tbody>
          <tr><td>Скачано</td><td className="mono">48.2 ГБ</td></tr>
          <tr><td>Отдано</td><td className="mono">19.4 ГБ</td></tr>
          <tr><td>Ratio</td><td className="mono">0.40</td></tr>
          <tr><td>Свободно</td><td className="mono" style={{ color: 'var(--emerald)' }}>142.8 ГБ</td></tr>
          <tr><td>Занято AsrX</td><td className="mono">20.1 ГБ</td></tr>
        </tbody>
      </table>
      <div style={{ display: 'flex', gap: 5 }}>
        <UiButton size="xs" style={{ flex: 1 }} onClick={() => onToast('Статистика места обновлена')}>Обновить</UiButton>
        <UiButton size="xs" style={{ flex: 1 }} onClick={() => onToast('Просмотренные файлы очищены')}>Очистить просм.</UiButton>
      </div>
      {[
        ['Фильмы и сериалы', '18.4 ГБ', 'Удалить просм.'],
        ['Музыка', '1.2 ГБ', 'Открыть папку'],
        ['Временный кэш и бэкапы', '412 МБ', 'Очистить кэш'],
        ['P2P-чаты (chat.db)', '2.4 МБ', 'Сжать WAL'],
        ['Кэш вложений P2P (blobs)', '78.6 МБ', 'Очистить P2P'],
      ].map(([title, size, action]) => (
        <div key={title} style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, padding: '5px 7px', border: '1px solid var(--border-soft)', borderRadius: 4, background: 'var(--bg-input)', fontSize: 10.6 }}>
          <div style={{ minWidth: 0 }}>
            <div style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{title}</div>
            <div className="mono" style={{ color: 'var(--text-dim)', fontSize: 10 }}>{size}</div>
          </div>
          <UiButton size="xs" onClick={() => onToast(`${action}: выполнено`)}>{action}</UiButton>
        </div>
      ))}
    </div>
  );
};

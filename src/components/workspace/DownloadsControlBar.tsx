import React from 'react';
import type { LiveTelemetry } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export type DlFilterKey = 'all' | 'active' | 'seeding' | 'done' | 'watched';

interface DownloadsControlBarProps {
  activeFilter: DlFilterKey;
  counts: Record<DlFilterKey, number>;
  selectedCount: number;
  ecoMode: boolean;
  telemetry: LiveTelemetry;
  engineLabel: string;
  onSelectFilter: (f: DlFilterKey) => void;
  onToggleEco: () => void;
  onOpenAddMagnet: () => void;
  onResumeAll: () => void;
  onPauseAll: () => void;
  onOpenFolder: () => void;
  onClearWatched: () => void;
  onBulkStart: () => void;
  onBulkPause: () => void;
  onBulkVerify: () => void;
  onBulkDelete: () => void;
  onClearSelection: () => void;
  onOpenEngineSettings: () => void;
  onOpenStorageSettings: () => void;
}

function fmtSpeed(bps: number): string {
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} МБ/с`;
  if (bps >= 1_000) return `${Math.round(bps / 1_000)} КБ/с`;
  return `${bps} Б/с`;
}

const FILTER_CHIPS: { key: DlFilterKey; label: string }[] = [
  { key: 'all', label: 'Все' },
  { key: 'active', label: 'Активные' },
  { key: 'seeding', label: 'Раздаются' },
  { key: 'done', label: 'Готовые' },
  { key: 'watched', label: 'Просм.' },
];

export const DownloadsControlBar: React.FC<DownloadsControlBarProps> = ({
  activeFilter,
  counts,
  selectedCount,
  ecoMode,
  telemetry,
  engineLabel,
  onSelectFilter,
  onToggleEco,
  onOpenAddMagnet,
  onResumeAll,
  onPauseAll,
  onOpenFolder,
  onClearWatched,
  onBulkStart,
  onBulkPause,
  onBulkVerify,
  onBulkDelete,
  onClearSelection,
  onOpenEngineSettings,
  onOpenStorageSettings,
}) => {
  return (
    <div
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '7px 12px',
        display: 'flex',
        flexDirection: 'column',
        gap: 7,
        flexShrink: 0,
      }}
    >
      {/* Row 1: Engine status chips + Disk + Eco + Magnet CTA */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
          <button
            type="button"
            className="argus-btn xs accent"
            onClick={onOpenEngineSettings}
            title="Открыть настройки движка загрузок и сидирования"
          >
            <ArgusIcon name="layers" size={12} />
            <span>
              {engineLabel}
              {counts.active > 0 && telemetry.dl_bps > 0 ? ` • ↓ ${fmtSpeed(telemetry.dl_bps)}` : ''}
            </span>
          </button>

          <button
            type="button"
            className="argus-btn xs"
            onClick={onOpenStorageSettings}
            title="Свободное место на диске и управление хранилищем"
          >
            <ArgusIcon name="hard-drive" size={12} />
            <span className="tnum" style={{ color: 'var(--emerald)' }}>
              Свободно: {telemetry.free_disk_gb.toFixed(1)} ГБ
            </span>
          </button>

          <button
            type="button"
            className={`argus-btn xs${ecoMode ? ' active' : ''}`}
            onClick={onToggleEco}
            title="Эко-контракт: авто-выгрузка неактивных движков при простое"
          >
            <ArgusIcon name="bolt" size={12} />
            <span>{ecoMode ? 'Эко: 0 Вт' : 'Эко'}</span>
          </button>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <UiButton variant="primary" size="xs" onClick={onOpenAddMagnet}>
            <ArgusIcon name="plus" size={12} />
            Magnet / .torrent
          </UiButton>
          <UiButton size="xs" onClick={onOpenEngineSettings} title="Параметры движка">
            <ArgusIcon name="sliders" size={12} />
          </UiButton>
          <UiButton size="xs" onClick={onOpenStorageSettings} title="Папки и очистка">
            <ArgusIcon name="folder" size={12} />
          </UiButton>
        </div>
      </div>

      {/* Row 2: Queue filter chips + Bulk or Global actions */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          {FILTER_CHIPS.map((c) => {
            const active = activeFilter === c.key;
            return (
              <button
                key={c.key}
                type="button"
                className={`argus-btn xs${active ? ' accent' : ''}`}
                onClick={() => onSelectFilter(c.key)}
              >
                <span>{c.label}</span>
                <span className="mono tnum" style={{ opacity: 0.72, fontSize: 10 }}>
                  ({counts[c.key]})
                </span>
              </button>
            );
          })}
        </div>

        {selectedCount > 0 ? (
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
            <UiBadge tone="accent">Выбрано: {selectedCount}</UiBadge>
            <UiButton size="xs" onClick={onBulkStart}>
              <ArgusIcon name="play" size={11} /> Старт
            </UiButton>
            <UiButton size="xs" onClick={onBulkPause}>
              <ArgusIcon name="pause" size={11} /> Пауза
            </UiButton>
            <UiButton size="xs" onClick={onBulkVerify}>
              <ArgusIcon name="check-square" size={11} /> BLAKE3
            </UiButton>
            <UiButton size="xs" onClick={onBulkDelete}>
              <ArgusIcon name="trash" size={11} /> Удалить
            </UiButton>
            <UiButton size="xs" onClick={onClearSelection}>
              Снять
            </UiButton>
          </div>
        ) : (
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
            <UiButton size="xs" onClick={onResumeAll} title="Возобновить все загрузки">
              <ArgusIcon name="play" size={11} /> Все
            </UiButton>
            <UiButton size="xs" onClick={onPauseAll} title="Приостановить все загрузки">
              <ArgusIcon name="pause" size={11} /> Все
            </UiButton>
            <UiButton size="xs" onClick={onOpenFolder} title="Открыть папку загрузок">
              <ArgusIcon name="folder" size={11} /> Папка
            </UiButton>
            {counts.watched > 0 && (
              <UiButton size="xs" onClick={onClearWatched} title="Удалить завершённые просмотренные файлы">
                <ArgusIcon name="trash" size={11} /> Очистить просм.
              </UiButton>
            )}
          </div>
        )}
      </div>
    </div>
  );
};

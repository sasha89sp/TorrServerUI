import React from 'react';
import type { LiveTelemetry } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export type ReleaseFilterKey = 'all' | 'fav' | '4k' | 'series' | 'cached' | 'done';

interface ReleasesControlBarProps {
  activeFilter: ReleaseFilterKey;
  counts: Record<ReleaseFilterKey, number>;
  selectedCount: number;
  clipboardMonitor: boolean;
  telemetry: LiveTelemetry;
  speedHistory: number[];
  onSelectFilter: (f: ReleaseFilterKey) => void;
  onToggleClipboard: () => void;
  onOpenAddTorrent: () => void;
  onDropRamCache: () => void;
  onExportM3uAll: () => void;
  onExportJson: () => void;
  onBulkPlay: () => void;
  onBulkFavorite: () => void;
  onBulkCopyMagnet: () => void;
  onBulkDelete: () => void;
  onClearSelection: () => void;
}

function fmtSpeed(bps: number): string {
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} МБ/с`;
  if (bps >= 1_000) return `${Math.round(bps / 1_000)} КБ/с`;
  return `${bps} Б/с`;
}

function fmtCache(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} ГБ`;
  return `${Math.round(bytes / (1024 * 1024))} МБ`;
}

const RELEASE_CHIPS: { key: ReleaseFilterKey; label: string }[] = [
  { key: 'all', label: 'Все' },
  { key: 'fav', label: 'Избранное' },
  { key: '4k', label: '4K HDR' },
  { key: 'series', label: 'Сериалы' },
  { key: 'cached', label: 'В кэше' },
  { key: 'done', label: 'Готовые' },
];

export const ReleasesControlBar: React.FC<ReleasesControlBarProps> = ({
  activeFilter,
  counts,
  selectedCount,
  clipboardMonitor,
  telemetry,
  speedHistory,
  onSelectFilter,
  onToggleClipboard,
  onOpenAddTorrent,
  onDropRamCache,
  onExportM3uAll,
  onExportJson,
  onBulkPlay,
  onBulkFavorite,
  onBulkCopyMagnet,
  onBulkDelete,
  onClearSelection,
}) => {
  const maxSpd = Math.max(1, ...speedHistory);

  return (
    <div
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '7px 12px',
        display: 'flex',
        flexDirection: 'column',
        gap: 7,
      }}
    >
      {/* Row 1: Telemetry + Sparkline + Batch Export Controls */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
          <div style={{ display: 'flex', alignItems: 'flex-end', gap: 2, height: 18, padding: '0 2px' }} title="История скорости загрузки">
            {speedHistory.map((v, idx) => (
              <span
                key={idx}
                style={{
                  width: 3,
                  height: `${Math.max(16, Math.round((v / maxSpd) * 100))}%`,
                  borderRadius: 1,
                  background: v > 0 ? 'var(--emerald)' : 'var(--border)',
                  opacity: v > 0 ? 0.55 + 0.45 * (idx / Math.max(1, speedHistory.length - 1)) : 0.45,
                }}
              />
            ))}
          </div>

          <span className="mono tnum" style={{ fontSize: 11, color: 'var(--emerald)' }}>
            ↓ {fmtSpeed(telemetry.dl_bps)}
          </span>
          <span className="mono tnum" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
            ↑ {fmtSpeed(telemetry.ul_bps)}
          </span>
          <span className="mono tnum" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
            Кэш: {fmtCache(telemetry.cache_bytes)}
          </span>
          <span className="mono tnum" style={{ fontSize: 11, color: telemetry.online ? 'var(--emerald)' : 'var(--rose)' }}>
            Ping: {telemetry.ping_ms} ms
          </span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <UiButton variant="primary" size="xs" onClick={onOpenAddTorrent}>
            <ArgusIcon name="plus" size={12} /> Добавить
          </UiButton>
          <button
            type="button"
            className={`argus-btn xs${clipboardMonitor ? ' active' : ''}`}
            onClick={onToggleClipboard}
            title="Отслеживать magnet-ссылки в буфере обмена"
          >
            <ArgusIcon name="copy" size={11} />
            <span>Буфер: {clipboardMonitor ? 'Вкл' : 'Выкл'}</span>
          </button>
          <UiButton size="xs" onClick={onDropRamCache} title="Освободить буфер RAM MatriX">
            <ArgusIcon name="refresh" size={11} /> Сброс кэша
          </UiButton>
          <UiButton size="xs" onClick={onExportM3uAll} title="Экспортировать общий M3U-плейлист">
            M3U всех
          </UiButton>
          <UiButton size="xs" onClick={onExportJson} title="Экспорт списка раздач в JSON">
            JSON
          </UiButton>
        </div>
      </div>

      {/* Row 2: Smart playlists chips + Bulk actions when selected */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          {RELEASE_CHIPS.map((c) => {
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

        {selectedCount > 0 && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
            <UiBadge tone="accent">Выбрано: {selectedCount}</UiBadge>
            <UiButton size="xs" onClick={onBulkPlay}>
              <ArgusIcon name="play" size={11} /> Смотреть
            </UiButton>
            <UiButton size="xs" onClick={onBulkFavorite}>
              <ArgusIcon name="star" size={11} /> Избранное
            </UiButton>
            <UiButton size="xs" onClick={onBulkCopyMagnet}>
              <ArgusIcon name="copy" size={11} /> Magnet
            </UiButton>
            <UiButton size="xs" onClick={onBulkDelete}>
              <ArgusIcon name="trash" size={11} /> Удалить
            </UiButton>
            <UiButton size="xs" onClick={onClearSelection}>
              Снять
            </UiButton>
          </div>
        )}
      </div>
    </div>
  );
};

import React from 'react';
import type { LiveTelemetry } from '../../types/argus';
import type { PlaylistRecord } from '../../types/stage3';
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
  onQuickAddMagnet?: (link: string) => void;
  playlistFilter?: string;
  onPlaylistFilterChange?: (pl: string) => void;
  sortMode?: string;
  onSortModeChange?: (mode: string) => void;
  playlists?: PlaylistRecord[];
  playlistLinks?: Record<string, string[]>;
  onOpenPlaylistsManager?: () => void;
  onPickTorrentFile?: () => void;
  onPasteFromClipboard?: () => void;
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
  onQuickAddMagnet,
  playlistFilter,
  onPlaylistFilterChange,
  sortMode: sortModeProp,
  onSortModeChange,
  playlists,
  playlistLinks,
  onOpenPlaylistsManager,
  onPickTorrentFile,
  onPasteFromClipboard,
}) => {
  const maxSpd = Math.max(1, ...speedHistory);
  const [magnetDraft, setMagnetDraft] = React.useState('');
  const [activePlLocal, setActivePlLocal] = React.useState('Все');
  const [sortModeLocal, setSortModeLocal] = React.useState('new');
  const activePl = playlistFilter ?? activePlLocal;
  const setActivePl = onPlaylistFilterChange ?? setActivePlLocal;
  const sortMode = sortModeProp ?? sortModeLocal;
  const setSortMode = onSortModeChange ?? setSortModeLocal;

  const submitQuickMagnet = () => {
    const trimmed = magnetDraft.trim();
    if (!trimmed) {
      onOpenAddTorrent();
      return;
    }
    if (onQuickAddMagnet) {
      onQuickAddMagnet(trimmed);
      setMagnetDraft('');
    } else {
      onOpenAddTorrent();
    }
  };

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
      {/* Row 1: Inline Magnet Quick-Add Bar + Clipboard Monitor + Sort/Import */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
        <input
          type="text"
          className="argus-inp mono"
          value={magnetDraft}
          onChange={(e) => setMagnetDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              submitQuickMagnet();
            }
          }}
          placeholder="magnet:?xt=urn:btih:… или infohash"
          style={{ flex: 1, minWidth: 200, height: 24, fontSize: 11 }}
        />
        <UiButton variant="primary" size="xs" onClick={submitQuickMagnet}>
          <ArgusIcon name="plus" size={12} /> Добавить
        </UiButton>
        <UiButton
          size="xs"
          onClick={() => {
            if (onPasteFromClipboard) {
              onPasteFromClipboard();
              return;
            }
            if (!navigator.clipboard?.readText) {
              onOpenAddTorrent();
              return;
            }
            navigator.clipboard
              .readText()
              .then((text) => {
                const clean = text.trim();
                if (/^magnet:\?|^[0-9a-f]{32,40}$/i.test(clean) && onQuickAddMagnet) {
                  onQuickAddMagnet(clean);
                } else if (clean) {
                  setMagnetDraft(clean);
                } else {
                  onOpenAddTorrent();
                }
              })
              .catch(() => onOpenAddTorrent());
          }}
        >
          Из буфера
        </UiButton>
        <UiButton size="xs" onClick={onPickTorrentFile ?? onOpenAddTorrent}>.torrent</UiButton>
        <button
          type="button"
          className={`argus-btn xs${clipboardMonitor ? ' active' : ''}`}
          onClick={onToggleClipboard}
          title="Отслеживать magnet-ссылки в буфере обмена"
        >
          <ArgusIcon name="copy" size={11} />
          <span>Буфер 1.2с: {clipboardMonitor ? 'Вкл' : 'Выкл'}</span>
        </button>
        <select
          className="argus-inp"
          value={sortMode}
          onChange={(e) => setSortMode(e.target.value)}
          style={{ height: 24, fontSize: 11, padding: '0 6px' }}
        >
          <option value="new">Сорт.: Новые</option>
          <option value="manual">Ручной порядок</option>
          <option value="name">По названию</option>
          <option value="seeds">По сидам</option>
          <option value="size">По размеру</option>
        </select>
        <UiButton size="xs" onClick={onOpenPlaylistsManager ?? onExportJson}>Импорт / JSON</UiButton>
        <UiButton size="xs" onClick={onExportM3uAll}>M3U всех</UiButton>
        <UiButton size="xs" onClick={onDropRamCache}><ArgusIcon name="refresh" size={11} /> Сброс кэша</UiButton>
      </div>

      {/* Row 2: Smart playlist tabs + telemetry + filter chips */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <button
            type="button"
            className={`argus-btn xs${activePl === 'Все' ? ' active' : ''}`}
            onClick={() => setActivePl('Все')}
          >
            Все ({counts.all})
          </button>
          {(playlists && playlists.length > 0
            ? playlists.map((pl) => ({
                id: pl.id,
                name: pl.name,
                cnt: playlistLinks?.[pl.id]?.length ?? pl.count,
              }))
            : [
                { id: 'mine', name: 'Мой', cnt: counts.fav },
                { id: 'shared', name: 'Общее', cnt: Math.max(0, counts.all - counts.fav) },
              ]
          ).map((pl) => (
            <button
              key={pl.id}
              type="button"
              className={`argus-btn xs${activePl === pl.name ? ' active' : ''}`}
              onClick={() => setActivePl(pl.name)}
            >
              {pl.name} ({pl.cnt})
            </button>
          ))}
          <UiButton size="xs" onClick={onOpenPlaylistsManager ?? onOpenAddTorrent}>+ Новый</UiButton>
          <UiButton size="xs" onClick={onExportM3uAll}>Плейлист ↓</UiButton>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
          <div style={{ display: 'flex', alignItems: 'flex-end', gap: 2, height: 16 }} title="История скорости загрузки">
            {speedHistory.slice(-14).map((v, idx) => (
              <span
                key={idx}
                style={{
                  width: 3,
                  height: `${Math.max(16, Math.round((v / maxSpd) * 100))}%`,
                  borderRadius: 1,
                  background: v > 0 ? 'var(--emerald)' : 'var(--border)',
                  opacity: 0.6 + 0.4 * (idx / 14),
                }}
              />
            ))}
          </div>
          <span className="mono tnum" style={{ fontSize: 10.6, color: 'var(--emerald)' }}>↓ {fmtSpeed(telemetry.dl_bps)}</span>
          <span className="mono tnum" style={{ fontSize: 10.6, color: 'var(--text-muted)' }}>↑ {fmtSpeed(telemetry.ul_bps)}</span>
          <span className="mono tnum" style={{ fontSize: 10.6, color: 'var(--text-muted)' }}>Кэш: {fmtCache(telemetry.cache_bytes)}</span>
          <span className="mono tnum" style={{ fontSize: 10.6, color: telemetry.online ? 'var(--emerald)' : 'var(--rose)' }}>{telemetry.ping_ms} мс</span>
        </div>
      </div>

      {/* Row 3: Filter chips + Bulk actions when selected */}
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
            <UiButton size="xs" onClick={onBulkPlay}><ArgusIcon name="play" size={11} /> Смотреть</UiButton>
            <UiButton size="xs" onClick={onBulkFavorite}><ArgusIcon name="star" size={11} /> Избранное</UiButton>
            <UiButton size="xs" onClick={onBulkCopyMagnet}><ArgusIcon name="copy" size={11} /> Magnet</UiButton>
            <UiButton size="xs" onClick={onBulkDelete}><ArgusIcon name="trash" size={11} /> Удалить</UiButton>
            <UiButton size="xs" onClick={onClearSelection}>Снять</UiButton>
          </div>
        )}
      </div>
    </div>
  );
};

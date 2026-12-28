import React from 'react';
import { Play, Pause, Tv, Download, Trash2, FolderOpen } from 'lucide-react';
import type { MediaRow } from '../../types/argus';
import { LitePoster } from './LitePoster';

interface LiteMediaRowProps {
  row: MediaRow;
  playState: 'playing' | 'paused' | 'idle';
  isDownloadItem?: boolean;
  onPlayOrOpen: (row: MediaRow) => void;
  onCastToTv: (row: MediaRow) => void;
  onDownload: (row: MediaRow) => void;
  onToggleDownloadPause?: (row: MediaRow) => void;
  onRevealFolder?: (row: MediaRow) => void;
  onDeleteDownload?: (row: MediaRow) => void;
}

function formatSizeGb(sizeGb: number): string {
  if (!Number.isFinite(sizeGb) || sizeGb <= 0) return '';
  if (sizeGb < 1) return `${Math.round(sizeGb * 1024)} МБ`;
  return `${sizeGb.toFixed(1)} ГБ`;
}

function formatQuality(row: MediaRow): string {
  const parts = [row.quality, row.hdr && row.hdr !== 'SDR' ? row.hdr : '']
    .map((s) => (s || '').trim())
    .filter((s) => s && s !== '—' && s !== '-');
  return parts.join(' ');
}

function seedsBadge(seeds: number): { cls: string; text: string } | null {
  if (!Number.isFinite(seeds) || seeds < 0) return null;
  if (seeds >= 50) return { cls: 'fast', text: `${seeds} сидов · Отлично` };
  if (seeds >= 10) return { cls: 'medium', text: `${seeds} сидов · Средне` };
  if (seeds > 0) return { cls: 'low', text: `${seeds} сидов · Медленно` };
  return null;
}

export const LiteMediaRow: React.FC<LiteMediaRowProps> = ({
  row,
  playState,
  isDownloadItem = false,
  onPlayOrOpen,
  onCastToTv,
  onDownload,
  onToggleDownloadPause,
  onRevealFolder,
  onDeleteDownload,
}) => {
  const qualityText = formatQuality(row);
  const sizeText = formatSizeGb(row.size_gb);
  const seeds = !isDownloadItem ? seedsBadge(row.seeds) : null;
  const pct = Math.max(0, Math.min(100, Math.round(row.progress || 0)));
  const isSeries = row.type === 'Сериал' || (row.files && row.files.length > 1);
  const isPausedDl = row.status === 'Пауза';
  const isPlaying = playState === 'playing';

  return (
    <article
      className={`lite-row${isPlaying ? ' is-playing' : ''}`}
      onClick={() => onPlayOrOpen(row)}
      role="button"
      tabIndex={0}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          onPlayOrOpen(row);
        }
      }}
    >
      <LitePoster
        posterUrl={row.poster_url}
        imdbId={row.imdb_id}
        title={row.title}
        tint={row.poster_tint}
        size="row"
      />

      <div className="lite-row-info">
        <div className="lite-row-title-line">
          <span className="lite-row-title">{row.title}</span>
          {row.year > 1900 && <span className="lite-row-year">{row.year}</span>}
          {isSeries && !isDownloadItem && (
            <span className="lite-badge lite-badge-series">Сериал</span>
          )}
        </div>

        <div className="lite-row-meta">
          {row.kp != null && row.kp > 0 && (
            <span className="lite-badge lite-badge-kp">КП {row.kp.toFixed(1)}</span>
          )}
          {row.imdb != null && row.imdb > 0 && (
            <span className="lite-badge lite-badge-imdb">IMDb {row.imdb.toFixed(1)}</span>
          )}
          {qualityText && <span className="lite-badge lite-badge-quality">{qualityText}</span>}
          {sizeText && <span className="lite-badge lite-badge-size">{sizeText}</span>}
          {seeds && (
            <span className={`lite-seeds ${seeds.cls}`}>
              <span className="lite-seeds-dot" />
              {seeds.text}
            </span>
          )}
          {isDownloadItem && (
            <span className="lite-badge lite-badge-size">
              {pct >= 100 ? 'Готово' : isPausedDl ? `Пауза · ${pct}%` : `Скачивается · ${pct}%`}
              {row.speed_dl_mb > 0.05 ? ` · ${row.speed_dl_mb.toFixed(1)} МБ/с` : ''}
            </span>
          )}
        </div>

        {isDownloadItem && (
          <div className="lite-dl-progress" aria-label={`Загружено ${pct}%`}>
            <div className="lite-dl-progress-fill" style={{ width: `${pct}%` }} />
          </div>
        )}
      </div>

      <div className="lite-row-actions" onClick={(e) => e.stopPropagation()}>
        <button
          type="button"
          className={`lite-btn lite-btn-play${isPlaying ? ' active' : ''}`}
          onClick={() => onPlayOrOpen(row)}
          data-log-action="lite_play_row"
        >
          {isPlaying ? <Pause size={17} /> : <Play size={17} />}
          <span>{isPlaying ? 'Пауза' : isSeries && !isDownloadItem ? 'Серии' : 'Смотреть'}</span>
        </button>

        <button
          type="button"
          className="lite-btn lite-btn-tv"
          onClick={() => onCastToTv(row)}
          data-log-action="lite_cast_tv"
        >
          <Tv size={17} />
          <span>На ТВ</span>
        </button>

        {!isDownloadItem ? (
          <button
            type="button"
            className="lite-btn lite-btn-dl"
            onClick={() => onDownload(row)}
            data-log-action="lite_download_row"
            title="Скачать для просмотра без интернета"
          >
            <Download size={17} />
            <span>Скачать</span>
          </button>
        ) : (
          <>
            {pct < 100 && onToggleDownloadPause && (
              <button
                type="button"
                className="lite-btn lite-btn-dl"
                onClick={() => onToggleDownloadPause(row)}
              >
                {isPausedDl ? <Play size={16} /> : <Pause size={16} />}
                <span>{isPausedDl ? 'Дальше' : 'Пауза'}</span>
              </button>
            )}
            {onRevealFolder && (
              <button
                type="button"
                className="lite-btn lite-btn-icon"
                onClick={() => onRevealFolder(row)}
                title="Открыть папку"
                aria-label="Открыть папку"
              >
                <FolderOpen size={17} />
              </button>
            )}
            {onDeleteDownload && (
              <button
                type="button"
                className="lite-btn lite-btn-icon danger"
                onClick={() => onDeleteDownload(row)}
                title="Удалить"
                aria-label="Удалить загрузку"
              >
                <Trash2 size={17} />
              </button>
            )}
          </>
        )}
      </div>
    </article>
  );
};

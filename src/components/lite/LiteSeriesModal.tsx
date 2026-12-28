import React from 'react';
import { Play, Tv, Download, Clapperboard, X } from 'lucide-react';
import type { MediaRow } from '../../types/argus';
import { LitePoster } from './LitePoster';

interface LiteSeriesModalProps {
  row: MediaRow;
  onClose: () => void;
  onPlayEpisode: (row: MediaRow, fileIndex: number) => void;
  onTrailer: (row: MediaRow) => void;
  onCastToTv: (row: MediaRow) => void;
  onDownload: (row: MediaRow) => void;
}

function cleanEpisodeLabel(raw: string, idx: number): string {
  const base = raw.split(/[\\/]/).pop() || raw;
  const sxe = base.match(/s(\d{1,2})\s*e(\d{1,3})/i);
  if (sxe) return `Сезон ${Number(sxe[1])} · Серия ${Number(sxe[2])}`;
  const ep = base.match(/(?:ep\.?|сери[яи])\s*(\d{1,3})/i);
  if (ep) return `Серия ${Number(ep[1])}`;
  return `Серия ${idx + 1}`;
}

export const LiteSeriesModal: React.FC<LiteSeriesModalProps> = ({
  row,
  onClose,
  onPlayEpisode,
  onTrailer,
  onCastToTv,
  onDownload,
}) => {
  const files = (row.files || []).filter(Boolean);
  const videoFiles = files.filter((f) => /\.(mkv|mp4|avi|mov|m4v|webm|ts)$/i.test(f));
  const list = videoFiles.length > 0 ? videoFiles : files;

  return (
    <div className="lite-modal-overlay" onClick={onClose} role="dialog" aria-modal="true">
      <div className="lite-modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="lite-modal-head">
          <div className="lite-modal-hero">
            <LitePoster
              posterUrl={row.poster_url}
              imdbId={row.imdb_id}
              title={row.title}
              tint={row.poster_tint}
              size="large"
            />
            <div className="lite-modal-meta">
              <h2>
                {row.title}
                {row.year > 1900 ? ` (${row.year})` : ''}
              </h2>
              <div className="lite-row-meta">
                {row.kp != null && row.kp > 0 && (
                  <span className="lite-badge lite-badge-kp">Кинопоиск {row.kp.toFixed(1)}</span>
                )}
                {row.imdb != null && row.imdb > 0 && (
                  <span className="lite-badge lite-badge-imdb">IMDb {row.imdb.toFixed(1)}</span>
                )}
                {row.quality && row.quality !== '—' && (
                  <span className="lite-badge lite-badge-quality">{row.quality}</span>
                )}
                {row.size_gb > 0 && (
                  <span className="lite-badge lite-badge-size">{row.size_gb.toFixed(1)} ГБ</span>
                )}
                {row.seeds > 0 && (
                  <span className={`lite-seeds ${row.seeds >= 50 ? 'fast' : row.seeds >= 10 ? 'medium' : 'low'}`}>
                    <span className="lite-seeds-dot" />
                    {row.seeds} сидов
                  </span>
                )}
              </div>
              <p className="lite-modal-desc">
                {row.description?.trim()
                  ? row.description
                  : 'Описание пока не загружено. Вы можете посмотреть трейлер или сразу включить просмотр.'}
              </p>
            </div>
          </div>
          <button type="button" className="lite-modal-close" onClick={onClose} aria-label="Закрыть окно">
            <X size={22} />
          </button>
        </div>

        {list.length > 1 && (
          <>
            <div className="lite-modal-section-title">Выберите серию для просмотра:</div>
            <div className="lite-ep-grid">
              {list.slice(0, 60).map((f, idx) => (
                <button
                  key={`${f}-${idx}`}
                  type="button"
                  className="lite-ep-btn"
                  onClick={() => {
                    onPlayEpisode(row, idx + 1);
                    onClose();
                  }}
                >
                  <span className="lite-ep-name">{cleanEpisodeLabel(f, idx)}</span>
                  <span className="lite-ep-play">
                    <Play size={14} /> Смотреть
                  </span>
                </button>
              ))}
            </div>
          </>
        )}

        <div className="lite-modal-actions">
          <button
            type="button"
            className="lite-btn lite-btn-play lite-btn-lg"
            onClick={() => {
              onPlayEpisode(row, 1);
              onClose();
            }}
          >
            <Play size={18} />
            <span>{list.length > 1 ? 'Смотреть с 1 серии' : 'Смотреть сейчас'}</span>
          </button>
          <button
            type="button"
            className="lite-btn lite-btn-dl lite-btn-lg"
            onClick={() => onTrailer(row)}
          >
            <Clapperboard size={18} />
            <span>Трейлер</span>
          </button>
          <button
            type="button"
            className="lite-btn lite-btn-tv lite-btn-lg"
            onClick={() => {
              onClose();
              onCastToTv(row);
            }}
          >
            <Tv size={18} />
            <span>На телевизор</span>
          </button>
          <button
            type="button"
            className="lite-btn lite-btn-dl lite-btn-lg"
            onClick={() => {
              onDownload(row);
              onClose();
            }}
          >
            <Download size={18} />
            <span>Скачать</span>
          </button>
        </div>
      </div>
    </div>
  );
};

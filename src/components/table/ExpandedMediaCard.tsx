import React, { useEffect, useMemo, useState } from 'react';
import type { MediaRow } from '../../types/argus';
import type { CheckboxShowMode, DateFormatKindV2 } from '../../types/tableV2';
import {
  cleanMediaDescription,
  formatMediaFooterLine,
  resolveCoverClickAction,
} from '../../utils/mediaText';
import { buildPosterCandidates, logPosterLoadFailure } from '../../utils/posterFallback';
import { formatDateV2 } from '../../utils/tableCellValue';
import { ArgusIcon } from '../ArgusIcon';

interface ExpandedMediaCardProps {
  row: MediaRow;
  posterPx: number;
  headerScalePct: number;
  showDesc: boolean;
  dateFormat: DateFormatKindV2;
  checkboxMode: CheckboxShowMode;
  checked: boolean;
  hasAnyChecked: boolean;
  inPlaylist?: boolean;
  isTrashTab?: boolean;
  lanBaseUrl?: string;
  rowPlayState?: 'playing' | 'paused' | 'idle';
  seriesCount?: number;
  seriesExpanded?: boolean;
  onToggleSeries?: (row: MediaRow) => void;
  onToggleCheck: (id: string) => void;
  onRowAction: (actionId: string, row: MediaRow, e: React.MouseEvent) => void;
}

function fmtSizeRu(sizeGb: number): string {
  if (!Number.isFinite(sizeGb) || sizeGb <= 0) return '—';
  return sizeGb < 1 ? `${Math.round(sizeGb * 1024)} МБ` : `${sizeGb.toFixed(1)} ГБ`;
}

export const ExpandedMediaCard: React.FC<ExpandedMediaCardProps> = React.memo(({
  row,
  posterPx,
  headerScalePct,
  showDesc,
  dateFormat,
  checkboxMode,
  checked,
  hasAnyChecked,
  inPlaylist = false,
  isTrashTab = false,
  lanBaseUrl,
  rowPlayState = 'idle',
  seriesCount = 0,
  seriesExpanded = false,
  onToggleSeries,
  onToggleCheck,
  onRowAction,
}) => {
  const coverMeta = resolveCoverClickAction(row, rowPlayState);
  const isAudioRow = coverMeta.kind === 'audio';
  const isVideoClip = coverMeta.kind === 'video';
  const isDownloadRow = row.id.startsWith('rq-') || row.id.startsWith('a2-') || row.id.startsWith('lg') || row.progress > 0 || row.status === 'Загрузка';
  const isPlaying = rowPlayState === 'playing';
  const isPaused = rowPlayState === 'paused';
  const scale = headerScalePct / 100;

  const candidates = useMemo(() => {
    let proxyBase = '';
    if (lanBaseUrl) {
      try {
        const parsed = new URL(lanBaseUrl);
        proxyBase = `http://127.0.0.1:${parsed.port || '8091'}`;
      } catch {
        proxyBase = '';
      }
    }
    return buildPosterCandidates(row.poster_url, row.imdb_id, proxyBase);
  }, [row.poster_url, row.imdb_id, lanBaseUrl]);

  const [candIdx, setCandIdx] = useState(0);
  useEffect(() => {
    setCandIdx(0);
  }, [row.poster_url, row.imdb_id]);
  const activeUrl = candidates[candIdx];

  const posterW = Math.round(posterPx * (isAudioRow ? 1 : 2 / 3));
  const descObj = useMemo(() => cleanMediaDescription(row), [row]);
  const footerLine = useMemo(() => formatMediaFooterLine(row), [row]);

  // Estimate upper block + footer heights so description clamps strictly inside remaining height
  const estUpperH = Math.round(72 * scale);
  const showFooter = Boolean(footerLine && posterPx >= 130);
  const footerReserve = showFooter ? Math.round(18 * Math.min(1.15, scale)) : 2;
  const lineH = Math.round(17 * Math.max(0.9, Math.min(1.15, scale)));
  const availDescH = Math.max(0, posterPx - estUpperH - footerReserve - 10);
  const clampLines = showDesc && availDescH >= lineH ? Math.max(1, Math.min(6, Math.floor(availDescH / lineH))) : 0;

  const showCbAlways = checkboxMode === 'always' || (checkboxMode === 'selection' && hasAnyChecked) || checked;
  const dateStr = formatDateV2(row.date_ts, dateFormat);
  const subtitle = row.not_in_matrix
    ? 'Нет в MatriX · SQLite'
    : isAudioRow
      ? [row.year > 0 ? String(row.year) : '', row.artist || row.studio, row.album].filter(Boolean).join(' · ')
      : [row.year > 1900 ? String(row.year) : '', row.quality && row.quality !== '—' ? row.quality : '', row.hdr && row.hdr !== 'SDR' && row.hdr !== '—' ? row.hdr : '']
          .filter(Boolean)
          .join(' · ') || '—';

  const posterActionId = coverMeta.actionId;
  const posterTooltip = coverMeta.tooltip;

  const seedsCls = row.seeds >= 50 ? 'fast' : row.seeds >= 10 ? 'medium' : 'low';
  const statusLabel = row.id.startsWith('rq-')
    ? (row.progress >= 100 ? 'Готово' : `rqbit ${Math.round(row.progress)}%`)
    : row.id.startsWith('a2-')
      ? (row.progress >= 100 ? 'Готово' : `aria2 ${Math.round(row.progress)}%`)
      : row.id.startsWith('lg')
        ? (row.status || 'LibreGet')
        : row.not_in_matrix
          ? 'SQLite'
          : row.source === 'hum'
            ? 'Hum'
            : 'TorrServer';

  return (
    <div
      className="vt-exp-card"
      style={
        {
          '--exp-poster-h': `${posterPx}px`,
          '--exp-poster-w': `${isVideoClip ? Math.round(posterPx * 1.45) : posterW}px`,
          '--exp-scale': String(scale),
        } as React.CSSProperties
      }
    >
      <div className="vt-exp-poster-col">
        <button
          type="button"
          className="vt-exp-poster-btn"
          title={posterTooltip}
          aria-label={`${posterTooltip}: ${row.title}`}
          style={{
            background: `linear-gradient(145deg, rgba(${row.poster_tint}, 0.92), rgba(15, 23, 42, 0.95))`,
          }}
          onClick={(e) => {
            e.stopPropagation();
            onRowAction(posterActionId, row, e);
          }}
          onDoubleClick={(e) => e.stopPropagation()}
        >
          {activeUrl ? (
            <img
              src={activeUrl}
              alt={row.title}
              loading="lazy"
              referrerPolicy="no-referrer"
              onError={() => {
                if (candIdx + 1 >= candidates.length) {
                  logPosterLoadFailure(row.poster_url || activeUrl, row.title);
                }
                setCandIdx((prev) => prev + 1);
              }}
            />
          ) : (
            <span className="vt-exp-poster-code">{row.poster_code}</span>
          )}
          <span className="vt-exp-poster-overlay" aria-hidden="true">
            <ArgusIcon name={coverMeta.iconKind === 'pause' ? 'pause' : 'play'} size={posterPx >= 130 ? 22 : 17} />
            {posterPx >= 120 && <span>{coverMeta.overlayLabel}</span>}
          </span>
        </button>

        <input
          type="checkbox"
          className={`vt-hover-cb vt-exp-cb${showCbAlways ? ' always' : ''}`}
          checked={checked}
          onChange={() => onToggleCheck(row.id)}
          onClick={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
          aria-label={`Выбрать ${row.title}`}
        />
      </div>

      <div className="vt-exp-body">
        <div className="vt-exp-top">
          <div className="vt-exp-title-row">
            <span className="vt-exp-title" title={row.title}>{row.title}</span>
            {row.type === 'Сериал' && <span className="vt-exp-tag accent">Сериал</span>}
            {row.watched && <span className="vt-exp-tag emerald">Просм.</span>}
            {inPlaylist && !row.in_lib && <span className="vt-exp-tag">Плейлист</span>}
          </div>

          <div className="vt-exp-subtitle">{subtitle}</div>

          <div className="vt-exp-meta-bar" onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
            <div className="vt-exp-actions">
              <button
                type="button"
                className={`vt-act-btn${isPlaying || isPaused ? ' active' : ''}`}
                title={isPlaying ? 'Пауза' : isPaused ? 'Продолжить' : 'Смотреть / Играть'}
                onClick={(e) => onRowAction('act_play', row, e)}
              >
                <ArgusIcon name={isPlaying ? 'pause' : 'play'} size={13} />
              </button>
              {seriesCount > 1 && onToggleSeries && (
                <button
                  type="button"
                  className={`vt-exp-series-btn${seriesExpanded ? ' active' : ''}`}
                  title={`Выбрать серию (${seriesCount})`}
                  onClick={() => onToggleSeries(row)}
                >
                  <span>Серии ({seriesCount})</span>
                  <ArgusIcon name={seriesExpanded ? 'chevron-up' : 'chevron-down'} size={11} />
                </button>
              )}
              {!isAudioRow && (
                <button type="button" className="vt-act-btn" title="На ТВ (DLNA)" onClick={(e) => onRowAction('act_tv', row, e)}>
                  <ArgusIcon name="tv" size={13} />
                </button>
              )}
              <button
                type="button"
                className="vt-act-btn"
                title={isTrashTab ? 'Восстановить' : 'Скачать / Загрузить'}
                onClick={(e) => onRowAction(isTrashTab ? 'act_readd' : 'act_download', row, e)}
              >
                <ArgusIcon name={isTrashTab ? 'rotate-ccw' : 'download'} size={13} />
              </button>
              {!isAudioRow && !isVideoClip && (
                <button type="button" className="vt-act-btn" title="Трейлер" onClick={(e) => onRowAction('act_trailer', row, e)}>
                  <ArgusIcon name="film" size={13} />
                </button>
              )}
              <button
                type="button"
                className={`vt-act-btn${(isAudioRow ? row.liked : row.in_lib) ? ' active' : ''}`}
                title={isAudioRow ? 'В избранное (Лайк)' : 'В избранное / Библиотеку'}
                onClick={(e) => onRowAction(isAudioRow ? 'act_like' : 'act_favorite', row, e)}
              >
                <ArgusIcon name={isAudioRow ? 'heart' : 'star'} size={13} />
              </button>
              {isDownloadRow && (
                <button type="button" className="vt-act-btn" title="Открыть папку" onClick={(e) => onRowAction('act_reveal', row, e)}>
                  <ArgusIcon name="folder" size={13} />
                </button>
              )}
            </div>

            <div className="vt-exp-chips">
              {row.tracker && row.tracker !== '—' && (
                <span className="vt-exp-source">{row.tracker}</span>
              )}
              <span className="vt-exp-size tnum">{fmtSizeRu(row.size_gb)}</span>
              {row.kp != null && row.kp > 0 && (
                <span className="vt-exp-rating kp tnum" title="Кинопоиск">{row.kp.toFixed(1)}</span>
              )}
              {row.imdb != null && row.imdb > 0 && (
                <span className="vt-exp-rating imdb tnum" title="IMDb">{row.imdb.toFixed(1)}</span>
              )}
              {row.quality && row.quality !== '—' && (
                <span className="vt-exp-pill">{row.quality}</span>
              )}
              {row.seeds > 0 && (
                <span className={`vt-exp-seeds ${seedsCls} tnum`} title={`Сиды: ${row.seeds}`}>
                  ● {row.seeds}
                </span>
              )}
              {dateStr !== '—' && <span className="vt-exp-muted tnum">{dateStr}</span>}
              {row.resume && row.resume !== '00:00' && row.resume !== '—' && (
                <span className="vt-exp-muted tnum">{row.resume}</span>
              )}
              {row.duration && row.duration !== '—' && isAudioRow && (
                <span className="vt-exp-muted tnum">{row.duration}</span>
              )}
              <span className="vt-exp-pill engine">{statusLabel}</span>
              {(isAudioRow ? row.liked : row.in_lib) && (
                <span className="vt-exp-pill mine">Мой</span>
              )}
            </div>
          </div>
        </div>

        {showDesc && clampLines > 0 && (
          <div className="vt-exp-desc-wrap">
            {!descObj.isPlaceholder && posterPx >= 155 && (
              <div className="vt-exp-desc-label">Описание:</div>
            )}
            <div
              className={`vt-exp-desc${descObj.isPlaceholder ? ' is-placeholder' : ''}`}
              style={{ WebkitLineClamp: clampLines }}
              title={descObj.text}
            >
              {descObj.text}
            </div>
            {showFooter && (
              <div className="vt-exp-footer">{footerLine}</div>
            )}
          </div>
        )}
      </div>
    </div>
  );
});

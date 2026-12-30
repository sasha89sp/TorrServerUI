import React, { useEffect, useMemo, useState } from 'react';
import type { MediaRow } from '../../types/argus';
import {
  cleanMediaDescription,
  formatMediaFooterLine,
  resolveCoverClickAction,
} from '../../utils/mediaText';
import { buildPosterCandidates, logPosterLoadFailure } from '../../utils/posterFallback';
import { ArgusIcon } from '../ArgusIcon';

interface ExpandedPosterCellProps {
  row: MediaRow;
  posterPx: number;
  posterW: number;
  lanBaseUrl?: string;
  rowPlayState?: 'playing' | 'paused' | 'idle';
  onRowAction: (actionId: string, row: MediaRow, e: React.MouseEvent) => void;
  showSeriesBadge?: boolean;
  seriesCount?: number;
  seriesExpanded?: boolean;
  seriesLoading?: boolean;
  onToggleSeries?: (row: MediaRow) => void;
}

export const ExpandedPosterCell: React.FC<ExpandedPosterCellProps> = React.memo(({
  row,
  posterPx,
  posterW,
  lanBaseUrl,
  rowPlayState = 'idle',
  onRowAction,
  showSeriesBadge = false,
  seriesCount = 0,
  seriesExpanded = false,
  seriesLoading = false,
  onToggleSeries,
}) => {
  const coverMeta = resolveCoverClickAction(row, rowPlayState);
  const isPlaying = rowPlayState === 'playing';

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

  return (
    <div
      className="vt-exp-poster-col"
      style={{
        width: posterW,
        height: posterPx,
        position: 'relative',
      }}
    >
      <button
        type="button"
        className={`vt-exp-poster-btn${isPlaying ? ' is-playing' : ''}`}
        title={coverMeta.tooltip}
        aria-label={`${coverMeta.tooltip}: ${row.title}`}
        style={{
          background: `linear-gradient(145deg, rgba(${row.poster_tint}, 0.92), rgba(15, 23, 42, 0.95))`,
        }}
        onClick={(e) => {
          e.stopPropagation();
          onRowAction(coverMeta.actionId, row, e);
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
      {showSeriesBadge && onToggleSeries && (
        <button
          type="button"
          className={`vt-exp-poster-series-badge${seriesExpanded ? ' active' : ''}`}
          title={seriesCount > 1 ? `Выбрать серию (${seriesCount})` : 'Загрузить и выбрать серию'}
          onClick={(e) => {
            e.stopPropagation();
            onToggleSeries(row);
          }}
          onDoubleClick={(e) => e.stopPropagation()}
        >
          <span>{seriesLoading ? '…' : seriesCount > 1 ? `${seriesCount} сер.` : 'Серии'}</span>
          <ArgusIcon name={seriesExpanded ? 'chevron-up' : 'chevron-down'} size={9} />
        </button>
      )}
    </div>
  );
});

interface ExpandedDescPanelProps {
  row: MediaRow;
  descHeightPx: number;
  headerScalePct: number;
  seriesCount?: number;
  isLikelySeries?: boolean;
  seriesExpanded?: boolean;
  seriesLoading?: boolean;
  onToggleSeries?: (row: MediaRow) => void;
  stickyLeftPx?: number;
  maxWidthPx?: number;
}

export const ExpandedDescPanel: React.FC<ExpandedDescPanelProps> = React.memo(({
  row,
  descHeightPx,
  headerScalePct,
  seriesCount = 0,
  isLikelySeries = false,
  seriesExpanded = false,
  seriesLoading = false,
  onToggleSeries,
  stickyLeftPx = 0,
  maxWidthPx,
}) => {
  const scale = headerScalePct / 100;
  const descObj = useMemo(() => cleanMediaDescription(row), [row]);
  const footerLine = useMemo(() => formatMediaFooterLine(row), [row]);

  const availH = Math.max(0, descHeightPx - 12);
  const hasSeriesBtn = (seriesCount > 1 || isLikelySeries) && Boolean(onToggleSeries);
  const showFooter = Boolean((footerLine && descHeightPx >= 64) || hasSeriesBtn);
  const showLabel = !descObj.isPlaceholder && descHeightPx >= 96;
  const footerReserve = showFooter ? 22 : 0;
  const labelReserve = showLabel ? 16 : 0;
  const lineH = Math.round(17 * Math.max(0.9, Math.min(1.12, scale)));
  const availTextH = Math.max(0, availH - footerReserve - labelReserve - 2);
  const clampLines = availTextH >= lineH ? Math.max(1, Math.min(8, Math.floor(availTextH / lineH))) : 1;

  return (
    <div
      className="vt-exp-desc-sticky"
      style={{
        left: stickyLeftPx,
        maxWidth: maxWidthPx && maxWidthPx > 0 ? `${maxWidthPx}px` : undefined,
      }}
    >
      {showLabel && <div className="vt-exp-desc-label">Описание:</div>}
      <div
        className={`vt-exp-desc${descObj.isPlaceholder ? ' is-placeholder' : ''}`}
        style={{ WebkitLineClamp: clampLines }}
        title={descObj.text}
      >
        {descObj.text}
      </div>
      {showFooter && (
        <div className="vt-exp-desc-footrow">
          {footerLine && descHeightPx >= 64 ? (
            <div className="vt-exp-footer">{footerLine}</div>
          ) : (
            <span />
          )}
          {hasSeriesBtn && onToggleSeries && (
            <button
              type="button"
              className={`vt-exp-series-btn${seriesExpanded ? ' active' : ''}`}
              title={
                seriesCount > 1
                  ? `Выбрать серию (${seriesCount})`
                  : 'Подгрузить список серий из MatriX'
              }
              onClick={(e) => {
                e.stopPropagation();
                onToggleSeries(row);
              }}
              onDoubleClick={(e) => e.stopPropagation()}
            >
              <span>
                {seriesLoading
                  ? 'Загрузка…'
                  : seriesCount > 1
                    ? `Серии (${seriesCount})`
                    : 'Серии'}
              </span>
              <ArgusIcon name={seriesExpanded ? 'chevron-up' : 'chevron-down'} size={11} />
            </button>
          )}
        </div>
      )}
    </div>
  );
});

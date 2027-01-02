import React from 'react';
import type { MediaRow } from '../../types/argus';
import type {
  CheckboxShowMode,
  ColumnSpec,
  DateFormatKindV2,
  PlayCellStyle,
} from '../../types/tableV2';
import { isNonMediaTorrentRow, resolveCoverClickAction } from '../../utils/mediaText';
import { buildPosterCandidates, logPosterLoadFailure } from '../../utils/posterFallback';
import { getEpisodeItems, getPlayCellSummary, isLikelySeriesRow } from '../../utils/mediaEpisodes';
import { getCellRawValue } from '../../utils/tableCellValue';
import { ArgusIcon } from '../ArgusIcon';

interface TableCellRendererProps {
  row: MediaRow;
  rowIdx: number;
  spec: ColumnSpec;
  dateFormat: DateFormatKindV2;
  checkboxMode: CheckboxShowMode;
  checked: boolean;
  hasAnyChecked: boolean;
  showSparklines: boolean;
  inPlaylist?: boolean;
  showRowDragGrip?: boolean;
  lanBaseUrl?: string;
  onStartRowDrag?: (e: React.PointerEvent, row: MediaRow) => void;
  onToggleCheck: (id: string) => void;
  onRowAction: (actionId: string, row: MediaRow, e: React.MouseEvent) => void;
  rowPlayState?: 'playing' | 'paused' | 'idle';
  actionIconSize?: number;
  playCellStyle?: PlayCellStyle;
  savedState?: {
    position_secs?: number;
    duration_secs?: number;
    episode_idx?: number;
    episode_label?: string;
  } | null;
  onOpenSeriesPicker?: (row: MediaRow, anchor: { x: number; y: number }) => void;
}

const SPARK_BARS = [3, 7, 5, 11, 8, 13, 10];

const FAILED_POSTER_URLS = new Set<string>();

export const PosterThumb: React.FC<{
  url?: string;
  imdbId?: string;
  title?: string;
  lanBaseUrl?: string;
  code: string;
  tint: string;
  iconKind?: 'trailer' | 'play' | 'pause' | 'download';
  tooltip?: string;
  onPosterClick?: (e: React.MouseEvent) => void;
}> = React.memo(({ url, imdbId, title, lanBaseUrl, code, tint, iconKind = 'trailer', tooltip, onPosterClick }) => {
  const candidates = React.useMemo(() => {
    if (url && FAILED_POSTER_URLS.has(url)) return [];
    let proxyBase = '';
    if (lanBaseUrl) {
      try {
        const parsed = new URL(lanBaseUrl);
        proxyBase = `http://127.0.0.1:${parsed.port || '8091'}`;
      } catch {
        proxyBase = '';
      }
    }
    return buildPosterCandidates(url, imdbId, proxyBase);
  }, [url, imdbId, lanBaseUrl]);
  const [candIdx, setCandIdx] = React.useState(0);
  React.useEffect(() => {
    setCandIdx(0);
  }, [url, imdbId]);
  const activeUrl = candidates[candIdx];
  const inner = activeUrl ? (
    <img
      src={activeUrl}
      alt=""
      loading="lazy"
      referrerPolicy="no-referrer"
      onError={() => {
        if (candIdx + 1 >= candidates.length) {
          if (url) FAILED_POSTER_URLS.add(url);
          if (FAILED_POSTER_URLS.size > 400) {
            FAILED_POSTER_URLS.clear();
          }
          logPosterLoadFailure(url || activeUrl, title);
        }
        setCandIdx((prev) => prev + 1);
      }}
      style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
    />
  ) : (
    code
  );
  const bg = `linear-gradient(145deg, rgba(${tint}, 0.9), rgba(15, 23, 42, 0.95))`;
  if (onPosterClick) {
    const resolvedTooltip =
      tooltip ||
      (iconKind === 'pause'
        ? 'Пауза'
        : iconKind === 'download'
          ? 'Скачать (rqbit)'
          : iconKind === 'play'
            ? 'Слушать'
            : 'Смотреть трейлер');
    return (
      <button
        type="button"
        className="poster-badge is-clickable"
        style={{ background: bg }}
        title={resolvedTooltip}
        aria-label={`${resolvedTooltip}: ${title || ''}`}
        onClick={(e) => {
          e.stopPropagation();
          onPosterClick(e);
        }}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        {inner}
        <span className="poster-badge-overlay" aria-hidden="true">
          <ArgusIcon
            name={iconKind === 'pause' ? 'pause' : iconKind === 'download' ? 'download' : 'play'}
            size={12}
          />
        </span>
      </button>
    );
  }
  return (
    <div
      className="poster-badge"
      style={{
        background: bg,
        overflow: 'hidden',
      }}
    >
      {inner}
    </div>
  );
});

export const TableCellRenderer: React.FC<TableCellRendererProps> = React.memo(({
  row,
  rowIdx,
  spec,
  dateFormat,
  checkboxMode,
  checked,
  hasAnyChecked,
  showSparklines,
  inPlaylist = false,
  showRowDragGrip = false,
  lanBaseUrl,
  onStartRowDrag,
  onToggleCheck,
  onRowAction,
  rowPlayState = 'idle',
  actionIconSize = 13,
  playCellStyle = 'pill',
  savedState,
  onOpenSeriesPicker,
}) => {
  if (spec.id === 'select_cb') {
    const alwaysCls =
      checkboxMode === 'always' || (checkboxMode === 'selection' && hasAnyChecked) ? ' always' : '';
    return (
      <input
        type="checkbox"
        className={`vt-hover-cb${alwaysCls}`}
        checked={checked}
        onChange={() => onToggleCheck(row.id)}
        onClick={(e) => e.stopPropagation()}
        style={{ accentColor: 'var(--accent)', cursor: 'pointer' }}
        aria-label={`Выбрать ${row.title}`}
      />
    );
  }

  if (spec.id === 'poster') {
    const coverMeta = resolveCoverClickAction(row, rowPlayState);
    return (
      <PosterThumb
        url={row.poster_url}
        imdbId={row.imdb_id}
        title={row.title}
        lanBaseUrl={lanBaseUrl}
        code={row.poster_code}
        tint={row.poster_tint}
        iconKind={coverMeta.iconKind}
        tooltip={coverMeta.tooltip}
        onPosterClick={(e) => onRowAction(coverMeta.actionId, row, e)}
      />
    );
  }

  if (spec.dataType === 'action_btn') {
    const isFav = spec.id === 'act_favorite' && row.in_lib;
    const isLiked = spec.id === 'act_like' && row.liked;
    const isWatched = spec.id === 'act_watched' && row.watched;
    const isInPl = spec.id === 'act_add_playlist' && inPlaylist;
    const isPlayAct = spec.id === 'act_play';
    const isPauseAct = spec.id === 'act_pause';
    const isNonMedia = isNonMediaTorrentRow(row);
    const isUnaddedSearchPause = isPauseAct && row.id.startsWith('srch-');
    const isPlayAsDownload = isPlayAct && isNonMedia;
    const isPlayingNow = isPlayAct && !isNonMedia && rowPlayState === 'playing';
    const isPausedNow = isPlayAct && !isNonMedia && rowPlayState === 'paused';
    const isRowPaused =
      isPauseAct &&
      !isUnaddedSearchPause &&
      (row.paused === true || row.status === 'Пауза' || row.status === 'Ошибка');
    const isDanger = spec.id === 'act_delete_disk';
    const isWarn = spec.id === 'act_remove_list';
    const glyph = isPlayAsDownload
      ? 'download'
      : isPlayingNow
        ? 'pause'
        : isRowPaused
          ? 'play'
          : spec.actionGlyph || 'more';
    const title = isPlayAsDownload
      ? 'Скачать (rqbit)'
      : isUnaddedSearchPause
        ? 'Сначала добавьте раздачу в загрузки (кнопка «Скачать»)'
        : isPlayingNow
          ? 'Пауза плеера'
          : isPausedNow
            ? 'Продолжить просмотр'
            : isPauseAct
              ? isRowPaused
                ? 'Продолжить загрузку'
                : 'Пауза загрузки'
              : isInPl
                ? `${spec.label} (в плейлисте · не «Библ.»)`
                : spec.id === 'act_add_playlist'
                  ? 'Добавить в плейлист'
                  : spec.id === 'act_tv'
                    ? 'На ТВ: выбор и проверка'
                    : spec.label;
    const isVideoPlayAct =
      isPlayAct &&
      !isPlayAsDownload &&
      row.type !== 'Трек' &&
      row.type !== 'Альбом' &&
      row.type !== 'Плейлист';
    const playSummary = isVideoPlayAct
      ? getPlayCellSummary(row, savedState?.position_secs, savedState?.episode_idx)
      : null;
    const isActiveStyle =
      isFav || isLiked || isWatched || isInPl || isPlayingNow || isPausedNow || isRowPaused;
    const resolvedTitle =
      isVideoPlayAct && playSummary?.fullLabel
        ? `${title} · ${playSummary.fullLabel}`
        : title;

    const canSplitPlay =
      isVideoPlayAct &&
      !isPlayingNow &&
      !isPausedNow &&
      Boolean(playSummary?.isSeries || playSummary?.hasResume);

    if (canSplitPlay) {
      const showMeta = Boolean(playSummary?.compactLabel) && playCellStyle !== 'icon_only';
      const isPill = playCellStyle === 'pill';
      const caretTitle = playSummary?.isSeries
        ? 'Выбрать серию или запустить сначала'
        : 'Продолжить или запустить сначала';
      const mainTitle = playSummary?.hasResume
        ? `Продолжить с ${playSummary.fullLabel}`
        : resolvedTitle;
      return (
        <div
          className={`vt-play-split${showMeta ? (isPill ? ' has-meta is-pill' : ' has-meta is-stacked') : ''}${isActiveStyle ? ' active' : ''}`}
          onDoubleClick={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            className="vt-play-split-main"
            onClick={(e) => {
              e.stopPropagation();
              onRowAction('act_play', row, e);
            }}
            title={mainTitle}
            aria-label={`${mainTitle}: ${row.title}`}
          >
            <ArgusIcon name={glyph} size={Math.max(10, actionIconSize - (showMeta ? 1 : 2))} />
            {showMeta && (
              <span className="vt-play-split-txt mono tnum">{playSummary?.compactLabel}</span>
            )}
          </button>
          <button
            type="button"
            className="vt-play-split-caret"
            onClick={(e) => {
              e.stopPropagation();
              onRowAction('act_play_menu', row, e);
            }}
            title={caretTitle}
            aria-label={`${caretTitle}: ${row.title}`}
          >
            <span aria-hidden>▾</span>
          </button>
        </div>
      );
    }

    if (isVideoPlayAct && playSummary?.compactLabel && playCellStyle !== 'icon_only') {
      const isPill = playCellStyle === 'pill';
      return (
        <button
          type="button"
          className={`${isPill ? 'vt-play-pill' : 'vt-play-stacked'} has-meta${isActiveStyle ? ' active' : ''}`}
          onClick={(e) => {
            e.stopPropagation();
            onRowAction(spec.id, row, e);
          }}
          onDoubleClick={(e) => e.stopPropagation()}
          title={resolvedTitle}
          aria-label={`${resolvedTitle}: ${row.title}`}
          aria-pressed={isPlayingNow}
        >
          <ArgusIcon name={glyph} size={Math.max(10, actionIconSize - 1)} />
          <span className={`${isPill ? 'vt-play-pill-txt' : 'vt-play-stacked-sub'} mono tnum`}>
            {playSummary.compactLabel}
          </span>
        </button>
      );
    }

    return (
      <button
        type="button"
        className={`vt-act-btn${isDanger ? ' danger' : isWarn ? ' warn' : ''}${isActiveStyle ? ' active' : ''}`}
        disabled={isUnaddedSearchPause}
        style={isUnaddedSearchPause ? { opacity: 0.35, cursor: 'not-allowed' } : undefined}
        onClick={(e) => {
          e.stopPropagation();
          if (isUnaddedSearchPause) return;
          onRowAction(isPlayAsDownload ? 'act_download' : spec.id, row, e);
        }}
        onDoubleClick={(e) => e.stopPropagation()}
        title={resolvedTitle}
        aria-label={isPlayAct || isPauseAct || isDanger || isWarn ? `${resolvedTitle}: ${row.title}` : undefined}
        aria-pressed={isPlayAct && !isNonMedia ? isPlayingNow : isPauseAct && !isUnaddedSearchPause ? isRowPaused : undefined}
      >
        <ArgusIcon name={glyph} size={actionIconSize} />
      </button>
    );
  }

  if (spec.id === 'title') {
    return (
      <div className="vt-title-cell" style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
        {showRowDragGrip && (
          <span
            className="vt-row-grip"
            title="Перетащить строку для ручного порядка"
            onPointerDown={(e) => onStartRowDrag?.(e, row)}
            onClick={(e) => e.stopPropagation()}
            onDoubleClick={(e) => e.stopPropagation()}
          >
            <ArgusIcon name="grip" size={12} />
          </span>
        )}
        <div style={{ minWidth: 0, flex: 1, display: 'flex', flexDirection: 'column', lineHeight: 1.22 }}>
          <span className="vt-title-main" style={{ fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', color: 'var(--text)', display: 'inline-flex', alignItems: 'center', gap: 4 }}>
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{row.title}</span>
            {row.type === 'Трек' &&
              row.stream_url &&
              (row.stream_url.includes('dzcdn.net') || row.stream_url.includes('mzstatic.com')) && (
                <span
                  title="30-секундное превью из чарта"
                  style={{
                    fontSize: 9,
                    lineHeight: 1.35,
                    padding: '0 3px',
                    borderRadius: 3,
                    border: '1px solid rgba(251, 191, 36, 0.45)',
                    color: 'var(--amber)',
                    flexShrink: 0,
                  }}
                >
                  30с
                </span>
              )}
          </span>
          <span className="vt-title-sub" style={{ fontSize: 10.2, color: 'var(--text-dim)', overflow: 'hidden', textOverflow: 'ellipsis' }}>
            {row.not_in_matrix
              ? [row.year > 0 ? String(row.year) : '', row.quality && row.quality !== '—' ? row.quality : '', 'в плейлисте']
                  .filter(Boolean)
                  .join(' · ')
              : row.type === 'Трек'
                ? `${row.year > 0 ? `${row.year} · ` : ''}${row.artist || row.studio}`
                : [row.year > 0 ? String(row.year) : '', row.quality && row.quality !== '—' ? row.quality : ''].filter(Boolean).join(' · ') || '—'}
          </span>
        </div>
      </div>
    );
  }

  if (spec.id === 'season_episodes') {
    const eps = getEpisodeItems(row);
    const isSeries = isLikelySeriesRow(row);
    if (!isSeries && eps.length <= 1) return null;
    const countLabel = eps.length > 1 ? String(eps.length) : '';
    const epTitle =
      eps.length > 1
        ? `Выбрать серию (${eps.length})`
        : 'Загрузить и выбрать серию';
    return (
      <button
        type="button"
        className={`vt-ep-col-btn${eps.length > 1 ? ' has-count' : ''}`}
        onClick={(e) => {
          e.stopPropagation();
          if (onOpenSeriesPicker) {
            const rect = e.currentTarget.getBoundingClientRect();
            onOpenSeriesPicker(row, { x: rect.left, y: rect.bottom });
          } else {
            onRowAction('act_play', row, e);
          }
        }}
        title={epTitle}
        aria-label={`${epTitle}: ${row.title}`}
      >
        <ArgusIcon name="layers" size={12} />
        {countLabel && <span className="tnum mono">{countLabel}</span>}
        <span className="vt-ep-col-caret" aria-hidden>▾</span>
      </button>
    );
  }

  const raw = getCellRawValue(row, rowIdx, spec.id, dateFormat, lanBaseUrl);

  if (spec.dataType === 'bool_icon') {
    const val = Boolean(raw);
    return val ? (
      <span style={{ color: 'var(--emerald)', display: 'inline-flex', justifyContent: 'center' }}>
        <ArgusIcon name="check" size={13} />
      </span>
    ) : (
      <span style={{ color: 'var(--text-dim)' }}>—</span>
    );
  }

  if (spec.dataType === 'rating_stars') {
    const n = Number(raw) || 0;
    return <span style={{ color: n > 0 ? 'var(--amber)' : 'var(--text-dim)' }}>{n > 0 ? `${'★'.repeat(n)}${'☆'.repeat(Math.max(0, 5 - n))}` : '—'}</span>;
  }

  if (spec.id === 'kp' || spec.id === 'imdb') {
    const num = Number(raw);
    return num > 0 ? <span className="tnum mono">{num.toFixed(1)}</span> : <span style={{ color: 'var(--text-dim)' }}>—</span>;
  }

  if (spec.dataType === 'progress_bar') {
    const pct = Math.max(0, Math.min(100, Math.round(Number(raw) || 0)));
    return (
      <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
        <div style={{ flex: 1, height: 4, borderRadius: 2, background: 'var(--track-bg)', overflow: 'hidden' }}>
          <div
            style={{
              width: `${pct}%`,
              height: '100%',
              background: pct >= 100 ? 'var(--emerald)' : 'var(--accent)',
            }}
          />
        </div>
        <span className="tnum mono" style={{ fontSize: 10.5, width: 30, textAlign: 'right' }}>
          {pct}%
        </span>
      </div>
    );
  }

  if (spec.dataType === 'sparkline_speed') {
    const mb = Number(raw) || 0;
    if (mb <= 0) return <span style={{ color: 'var(--text-dim)' }}>—</span>;
    return (
      <div style={{ display: 'inline-flex', alignItems: 'center', justifyContent: 'flex-end', gap: 3 }}>
        {showSparklines && (
          <span className="vt-spark" aria-hidden>
            {SPARK_BARS.map((h, i) => (
              <i key={i} style={{ height: Math.max(2, Math.round((h / 13) * Math.min(14, 4 + mb))) }} />
            ))}
          </span>
        )}
        <span className="tnum mono">{mb.toFixed(1)} МБ/с</span>
      </div>
    );
  }

  if (spec.dataType === 'ratio') {
    const r = Number(raw) || 0;
    return <span className="tnum mono">{r > 0 ? r.toFixed(2) : '—'}</span>;
  }

  if (spec.dataType === 'status' || spec.dataType === 'badge') {
    const text = String(raw);
    if (!text || text === '—') return <span style={{ color: 'var(--text-dim)' }}>—</span>;
    const tone =
      text.includes('Офлайн') || text === 'OK' || text.includes('библиотеке') || text === 'Раздаётся'
        ? 'ok'
        : text === 'Загрузка' || text.includes('кэш')
          ? 'accent'
          : text.includes('Ошиб')
            ? 'err'
            : 'dim';
    return <span className={`argus-badge ${tone}`}>{text}</span>;
  }

  if (typeof raw === 'number') {
    const seedsUnchecked = spec.id === 'seeds' && raw === 0 && !row.seeds_updated_at;
    return (raw === 0 && spec.id !== 'position' && spec.id !== 'queue_pos' && spec.id !== 'seeds') ||
      seedsUnchecked ? (
      <span style={{ color: 'var(--text-dim)' }}>—</span>
    ) : (
      <span className={spec.mono ? 'tnum mono' : 'tnum'}>{String(raw)}</span>
    );
  }

  const str = String(raw);
  if (spec.id === 'resume_pos' && str && str !== '—' && onOpenSeriesPicker) {
    return (
      <button
        type="button"
        className="vt-ep-col-btn has-count"
        onClick={(e) => {
          e.stopPropagation();
          const rect = e.currentTarget.getBoundingClientRect();
          onOpenSeriesPicker(row, { x: rect.left, y: rect.bottom });
        }}
        onDoubleClick={(e) => e.stopPropagation()}
        title={`Открыть выбор позиции / серии: ${str}`}
      >
        <span className="mono tnum">{str}</span>
      </button>
    );
  }
  const peersUnchecked = spec.id === 'peers' && row.seeds === 0 && row.leechers === 0 && !row.seeds_updated_at;
  if (peersUnchecked) return <span style={{ color: 'var(--text-dim)' }}>—</span>;
  return <span className={spec.mono ? 'mono tnum' : ''}>{str || '—'}</span>;
});

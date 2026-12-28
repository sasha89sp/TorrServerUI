import React, { useEffect, useMemo, useState } from 'react';
import { Film, Music, Pause, Play } from 'lucide-react';
import { buildPosterCandidates } from '../../utils/posterFallback';

interface LitePosterProps {
  posterUrl?: string;
  imdbId?: string;
  title: string;
  tint?: string;
  kind?: 'video' | 'audio';
  size?: 'row' | 'square' | 'clip' | 'large';
  trailerAction?: () => void;
  posterAction?: () => void;
  posterActionLabel?: string;
  posterActionTooltip?: string;
  posterActionIcon?: 'play' | 'pause';
}

export const LitePoster: React.FC<LitePosterProps> = ({
  posterUrl,
  imdbId,
  title,
  tint,
  kind = 'video',
  size = 'row',
  trailerAction,
  posterAction,
  posterActionLabel = 'Трейлер',
  posterActionTooltip = 'Смотреть трейлер',
  posterActionIcon = 'play',
}) => {
  const candidates = useMemo(
    () => buildPosterCandidates(posterUrl, imdbId),
    [posterUrl, imdbId]
  );
  const [idx, setIdx] = useState(0);

  useEffect(() => {
    setIdx(0);
  }, [posterUrl, imdbId]);

  const current = candidates[idx];
  const action = posterAction ?? trailerAction;
  const cls = `lite-poster lite-poster-${size}${action ? ' is-clickable' : ''}`;

  const content = current ? (
    <img
      src={current}
      alt={title}
      loading="lazy"
      decoding="async"
      onError={() => setIdx((prev) => prev + 1)}
    />
  ) : kind === 'audio' ? (
    <Music size={22} />
  ) : (
    <Film size={26} />
  );

  if (action) {
    return (
      <button
        type="button"
        className={cls}
        style={{ background: tint || '#1e2430' }}
        onClick={(e) => {
          e.stopPropagation();
          action();
        }}
        title={posterActionTooltip}
        aria-label={`${posterActionTooltip}: ${title}`}
      >
        {content}
        <span className="lite-poster-trailer-overlay" aria-hidden="true">
          {posterActionIcon === 'pause' ? (
            <Pause size={18} fill="currentColor" />
          ) : (
            <Play size={18} fill="currentColor" />
          )}
          {posterActionLabel && <span>{posterActionLabel}</span>}
        </span>
      </button>
    );
  }

  return (
    <div className={cls} style={{ background: tint || '#1e2430' }} aria-hidden={!current}>
      {content}
    </div>
  );
};

import React, { useEffect, useMemo, useState } from 'react';
import { Film, Music, Play } from 'lucide-react';
import { buildPosterCandidates } from '../../utils/posterFallback';

interface LitePosterProps {
  posterUrl?: string;
  imdbId?: string;
  title: string;
  tint?: string;
  kind?: 'video' | 'audio';
  size?: 'row' | 'square' | 'clip' | 'large';
  trailerAction?: () => void;
}

export const LitePoster: React.FC<LitePosterProps> = ({
  posterUrl,
  imdbId,
  title,
  tint,
  kind = 'video',
  size = 'row',
  trailerAction,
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
  const cls = `lite-poster lite-poster-${size}${trailerAction ? ' is-clickable' : ''}`;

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

  if (trailerAction) {
    return (
      <button
        type="button"
        className={cls}
        style={{ background: tint || '#1e2430' }}
        onClick={(e) => {
          e.stopPropagation();
          trailerAction();
        }}
        title="Смотреть трейлер"
        aria-label={`Смотреть трейлер: ${title}`}
      >
        {content}
        <span className="lite-poster-trailer-overlay" aria-hidden="true">
          <Play size={18} fill="currentColor" />
          <span>Трейлер</span>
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

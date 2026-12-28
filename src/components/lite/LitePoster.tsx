import React, { useEffect, useMemo, useState } from 'react';
import { Film, Music } from 'lucide-react';
import { buildPosterCandidates } from '../../utils/posterFallback';

interface LitePosterProps {
  posterUrl?: string;
  imdbId?: string;
  title: string;
  tint?: string;
  kind?: 'video' | 'audio';
  size?: 'row' | 'square' | 'clip' | 'large';
}

export const LitePoster: React.FC<LitePosterProps> = ({
  posterUrl,
  imdbId,
  title,
  tint,
  kind = 'video',
  size = 'row',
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
  const cls = `lite-poster lite-poster-${size}`;

  if (current) {
    return (
      <div className={cls} style={{ background: tint || '#1e2430' }}>
        <img
          src={current}
          alt={title}
          loading="lazy"
          decoding="async"
          onError={() => setIdx((prev) => prev + 1)}
        />
      </div>
    );
  }

  return (
    <div className={cls} style={{ background: tint || '#1e2430' }} aria-hidden="true">
      {kind === 'audio' ? <Music size={22} /> : <Film size={22} />}
    </div>
  );
};

import React from 'react';
import { Menu, Search, X } from 'lucide-react';
import type { LibreGetSearchResult } from '../../types/libreget';
import type { LibreGetQueueItem } from '../../hooks/useLibreGetAudioPlayer';
import type { LiteScaleId } from './LiteSettingsPanel';
import {
  LITE_CLIP_PRESETS,
  LITE_DOWNLOAD_CHIPS,
  LITE_MOVIE_CHIPS,
  LITE_MUSIC_PRESETS,
  LITE_TORRENT_SEARCH_CHIPS,
  type LiteDownloadChip,
  type LiteMovieChip,
  type LiteSection,
  type LiteTorrentSearchChip,
  type LiteTopPreset,
} from './litePresets';

export const LITE_SCALE_KEY = 'asrx.lite.scale.v1';
export const LITE_POSTER_ZOOM_KEY = 'asrx.lite.poster_zoom.v1';

export function readLiteScale(): LiteScaleId {
  try {
    const v = localStorage.getItem(LITE_SCALE_KEY);
    if (v === 'normal' || v === 'large' || v === 'xlarge') return v;
  } catch { /* ignore */ }
  return 'large';
}

export function readLitePosterZoom(): number {
  try {
    const n = Number(localStorage.getItem(LITE_POSTER_ZOOM_KEY));
    if (Number.isFinite(n) && n >= 70 && n <= 200) return n;
  } catch { /* ignore */ }
  return 110;
}

export function clipToQueueItem(c: LibreGetSearchResult): LibreGetQueueItem {
  return {
    id: `${c.provider}-${c.id}`,
    url: c.url,
    title: c.title,
    subtitle: c.uploader || c.provider,
    thumb_url: c.thumbnail,
    provider: c.provider,
    duration_sec: c.duration_sec,
    duration_str: c.duration_str,
  };
}

interface LiteTopBarProps {
  section: Exclude<LiteSection, 'settings'>;
  currentQuery: string;
  activeSearchLabel: string;
  isDownloadSearchActive: boolean;
  movieChip: LiteMovieChip;
  downloadChip: LiteDownloadChip;
  torrentChip: LiteTorrentSearchChip;
  musicPreset: string;
  clipPreset: string;
  onChangeQuery: (value: string) => void;
  onSubmitSearch: (e: React.FormEvent) => void;
  onResetSearch: () => void;
  onOpenMobileMenu: () => void;
  onSelectMovieChip: (chip: LiteMovieChip) => void;
  onSelectDownloadChip: (chip: LiteDownloadChip) => void;
  onSelectTorrentChip: (chip: LiteTorrentSearchChip) => void;
  onSelectMusicPreset: (preset: LiteTopPreset) => void;
  onSelectClipPreset: (preset: LiteTopPreset) => void;
}

export const LiteTopBar: React.FC<LiteTopBarProps> = ({
  section,
  currentQuery,
  activeSearchLabel,
  isDownloadSearchActive,
  movieChip,
  downloadChip,
  torrentChip,
  musicPreset,
  clipPreset,
  onChangeQuery,
  onSubmitSearch,
  onResetSearch,
  onOpenMobileMenu,
  onSelectMovieChip,
  onSelectDownloadChip,
  onSelectTorrentChip,
  onSelectMusicPreset,
  onSelectClipPreset,
}) => {
  const placeholder =
    section === 'music'
      ? 'Найти песню или исполнителя…'
      : section === 'clips'
        ? 'Найти видеоклип, концерт или исполнителя…'
        : section === 'downloads'
          ? 'Найти любой торрент (файлы, программы, книги, фильмы)…'
          : 'Найти фильм или сериал…';

  return (
    <>
      <div className="lite-top-picks" role="region" aria-label="Подборки и фильтры">
        {section === 'movies' && LITE_MOVIE_CHIPS.map((c) => (
          <button
            key={c.id}
            type="button"
            className={`lite-chip${movieChip === c.id ? ' active' : ''}`}
            onClick={() => onSelectMovieChip(c.id)}
          >
            {c.label}
          </button>
        ))}
        {section === 'music' && LITE_MUSIC_PRESETS.map((p) => (
          <button
            key={p.id}
            type="button"
            className={`lite-chip${musicPreset === p.id ? ' active' : ''}`}
            onClick={() => onSelectMusicPreset(p)}
          >
            {p.label}
          </button>
        ))}
        {section === 'clips' && LITE_CLIP_PRESETS.map((p) => (
          <button
            key={p.id}
            type="button"
            className={`lite-chip${clipPreset === p.id ? ' active' : ''}`}
            onClick={() => onSelectClipPreset(p)}
          >
            {p.label}
          </button>
        ))}
        {section === 'downloads' && !isDownloadSearchActive && LITE_DOWNLOAD_CHIPS.map((c) => (
          <button
            key={c.id}
            type="button"
            className={`lite-chip${downloadChip === c.id ? ' active' : ''}`}
            onClick={() => onSelectDownloadChip(c.id)}
          >
            {c.label}
          </button>
        ))}
        {section === 'downloads' && isDownloadSearchActive && LITE_TORRENT_SEARCH_CHIPS.map((c) => (
          <button
            key={c.id}
            type="button"
            className={`lite-chip${torrentChip === c.id ? ' active' : ''}`}
            onClick={() => onSelectTorrentChip(c.id)}
          >
            {c.label}
          </button>
        ))}
      </div>

      <header className="lite-topbar">
        <form className="lite-search-row" onSubmit={onSubmitSearch}>
          <button type="button" className="lite-menu-toggle" onClick={onOpenMobileMenu} aria-label="Открыть меню">
            <Menu size={22} />
          </button>
          <div className="lite-search-wrap">
            <Search size={20} className="lite-search-ico" />
            <input
              type="text"
              className="lite-search-input has-clear"
              value={currentQuery}
              onChange={(e) => onChangeQuery(e.target.value)}
              placeholder={placeholder}
              aria-label="Поиск"
            />
            {(currentQuery || activeSearchLabel) && (
              <button
                type="button"
                className="lite-search-clear"
                onClick={onResetSearch}
                aria-label="Сбросить поиск"
                title="Сбросить поиск"
              >
                <X size={18} />
              </button>
            )}
          </div>
          <button type="submit" className="lite-btn lite-btn-play lite-search-btn">Найти</button>
        </form>
        {activeSearchLabel && (
          <div className="lite-active-search-bar">
            <span>{section === 'downloads' ? 'Поиск по всем торрентам' : 'Результаты'}: <strong>«{activeSearchLabel}»</strong></span>
            <button type="button" className="lite-clear-chip" onClick={onResetSearch}>
              <X size={14} /><span>Сбросить</span>
            </button>
          </div>
        )}
      </header>
    </>
  );
};

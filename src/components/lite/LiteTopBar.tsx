import React, { useEffect, useRef, useState } from 'react';
import { Menu, Search, X, History, Trash2 } from 'lucide-react';
import type { LibreGetSearchResult } from '../../types/libreget';
import type { LibreGetQueueItem } from '../../hooks/useLibreGetAudioPlayer';
import {
  clearSearchHistory,
  getSearchHistory,
  isSearchHistoryEnabled,
  removeSearchHistoryItem,
  SEARCH_HISTORY_EVENT,
} from '../../utils/searchHistoryStore';
import {
  getLiteHistoryScope,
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
  searchBusy?: boolean;
  isDownloadSearchActive: boolean;
  movieChip: LiteMovieChip;
  downloadChip: LiteDownloadChip;
  torrentChip: LiteTorrentSearchChip;
  musicPreset: string;
  clipPreset: string;
  favoriteCounts?: { movies: number; music: number; clips: number };
  onChangeQuery: (value: string) => void;
  onSubmitSearch: (e: React.FormEvent) => void;
  onPickHistoryQuery: (query: string) => void;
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
  searchBusy = false,
  isDownloadSearchActive,
  movieChip,
  downloadChip,
  torrentChip,
  musicPreset,
  clipPreset,
  favoriteCounts,
  onChangeQuery,
  onSubmitSearch,
  onPickHistoryQuery,
  onResetSearch,
  onOpenMobileMenu,
  onSelectMovieChip,
  onSelectDownloadChip,
  onSelectTorrentChip,
  onSelectMusicPreset,
  onSelectClipPreset,
}) => {
  const historyScope = getLiteHistoryScope(section);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [historyEnabled, setHistoryEnabled] = useState(() => isSearchHistoryEnabled());
  const [historyItems, setHistoryItems] = useState<string[]>(() => getSearchHistory(historyScope));

  useEffect(() => {
    const sync = () => {
      setHistoryEnabled(isSearchHistoryEnabled());
      setHistoryItems(getSearchHistory(historyScope));
    };
    sync();
    window.addEventListener(SEARCH_HISTORY_EVENT, sync);
    return () => window.removeEventListener(SEARCH_HISTORY_EVENT, sync);
  }, [historyScope]);

  useEffect(() => {
    if (!historyOpen) return;
    const onDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setHistoryOpen(false);
      }
    };
    document.addEventListener('mousedown', onDown);
    return () => document.removeEventListener('mousedown', onDown);
  }, [historyOpen]);

  const filteredHistory = currentQuery.trim()
    ? historyItems.filter((item) => item.toLowerCase().includes(currentQuery.trim().toLowerCase()))
    : historyItems;

  const placeholder =
    section === 'music'
      ? 'Найти песню или исполнителя…'
      : section === 'clips'
        ? 'Найти видеоклип, концерт или исполнителя…'
        : section === 'downloads'
          ? 'Найти любой торрент (файлы, программы, книги, фильмы)…'
          : 'Найти фильм или сериал…';

  const favLabel = (base: string, count?: number) => (count && count > 0 ? `${base} · ${count}` : base);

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
            {c.id === 'fav' ? favLabel(c.label, favoriteCounts?.movies) : c.label}
          </button>
        ))}
        {section === 'music' && LITE_MUSIC_PRESETS.map((p) => (
          <button
            key={p.id}
            type="button"
            className={`lite-chip${musicPreset === p.id ? ' active' : ''}`}
            onClick={() => onSelectMusicPreset(p)}
          >
            {p.id === 'fav' ? favLabel(p.label, favoriteCounts?.music) : p.label}
          </button>
        ))}
        {section === 'clips' && LITE_CLIP_PRESETS.map((p) => (
          <button
            key={p.id}
            type="button"
            className={`lite-chip${clipPreset === p.id ? ' active' : ''}`}
            onClick={() => onSelectClipPreset(p)}
          >
            {p.id === 'fav' ? favLabel(p.label, favoriteCounts?.clips) : p.label}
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
        <form
          className="lite-search-row"
          onSubmit={(e) => {
            setHistoryOpen(false);
            onSubmitSearch(e);
          }}
        >
          <button type="button" className="lite-menu-toggle" onClick={onOpenMobileMenu} aria-label="Открыть меню">
            <Menu size={22} />
          </button>
          <div className="lite-search-wrap" ref={wrapRef}>
            <Search size={20} className="lite-search-ico" />
            <input
              type="text"
              className="lite-search-input has-clear"
              value={currentQuery}
              onFocus={() => setHistoryOpen(true)}
              onChange={(e) => onChangeQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape') setHistoryOpen(false);
              }}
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
            {historyOpen && historyEnabled && filteredHistory.length > 0 && (
              <div className="lite-search-history" role="listbox" aria-label="Недавние запросы">
                <div className="lite-search-history-head">
                  <span><History size={13} /> Недавние запросы</span>
                  <button
                    type="button"
                    className="lite-history-clear-btn"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => clearSearchHistory(historyScope)}
                  >
                    <Trash2 size={12} /> Очистить
                  </button>
                </div>
                {filteredHistory.map((item) => (
                  <div key={item} className="lite-search-history-row">
                    <button
                      type="button"
                      className="lite-search-history-item"
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => {
                        setHistoryOpen(false);
                        onPickHistoryQuery(item);
                      }}
                    >
                      {item}
                    </button>
                    <button
                      type="button"
                      className="lite-search-history-del"
                      aria-label={`Удалить «${item}»`}
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => removeSearchHistoryItem(historyScope, item)}
                    >
                      <X size={14} />
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
          <button type="submit" className="lite-btn lite-btn-play lite-search-btn" disabled={searchBusy}>
            {searchBusy ? 'Ищем…' : 'Найти'}
          </button>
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

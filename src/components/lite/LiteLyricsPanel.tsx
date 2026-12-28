import React, { useEffect, useState } from 'react';
import { X, FileText, RefreshCw } from 'lucide-react';
import type { HumLyricsPayload, HumTrack } from '../../types/hum';
import { humBridge } from '../../api/humBridge';
import { logUiAction } from '../../utils/activityLogger';
import { LitePoster } from './LitePoster';

interface LiteLyricsPanelProps {
  track: HumTrack;
  progressSec: number;
  isActivePlayingTrack: boolean;
  onSeek: (sec: number) => void;
  onClose: () => void;
}

export const LiteLyricsPanel: React.FC<LiteLyricsPanelProps> = ({
  track,
  progressSec,
  isActivePlayingTrack,
  onSeek,
  onClose,
}) => {
  const [payload, setPayload] = useState<HumLyricsPayload | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const fetchLyrics = async (force = false) => {
    setLoading(true);
    setError(null);
    try {
      const res = await humBridge.getLyrics(track, force);
      setPayload(res);
      logUiAction('Лайт-режим', 'ok', 'Открыт текст песни', `${track.artist} — ${track.title} (${res.source || 'LRCLIB'})`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setError(`Не удалось загрузить текст: ${msg}`);
      logUiAction('Лайт-режим', 'error', 'Ошибка загрузки текста песни', msg);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void fetchLyrics(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [track.video_id]);

  const progressMs = progressSec * 1000;
  let activeLineIdx = -1;
  if (isActivePlayingTrack && payload?.synced && payload.lines.length > 0) {
    for (let i = 0; i < payload.lines.length; i += 1) {
      if (payload.lines[i].time_ms <= progressMs + 300) activeLineIdx = i;
      else break;
    }
  }

  return (
    <aside className="lite-lyrics-panel" aria-label="Текст песни">
      <div className="lite-lyrics-head">
        <div className="lite-lyrics-track">
          <LitePoster posterUrl={track.cover_url} title={track.title} kind="audio" size="square" />
          <div className="lite-lyrics-meta">
            <strong>{track.title}</strong>
            <span>{track.artist || 'Неизвестный исполнитель'}</span>
          </div>
        </div>
        <div className="lite-lyrics-head-btns">
          <button
            type="button"
            className="lite-btn lite-btn-icon lite-btn-sm"
            onClick={() => void fetchLyrics(true)}
            title="Обновить текст"
            aria-label="Обновить текст"
          >
            <RefreshCw size={15} />
          </button>
          <button
            type="button"
            className="lite-btn lite-btn-icon lite-btn-sm"
            onClick={onClose}
            title="Закрыть текст"
            aria-label="Закрыть панель текста"
          >
            <X size={17} />
          </button>
        </div>
      </div>

      <div className="lite-lyrics-body">
        {loading && (
          <div className="lite-lyrics-state">
            <FileText size={26} />
            <span>Ищем текст песни…</span>
          </div>
        )}
        {!loading && error && (
          <div className="lite-lyrics-state">
            <span>{error}</span>
            <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" onClick={() => void fetchLyrics(true)}>
              Повторить
            </button>
          </div>
        )}
        {!loading && !error && payload?.synced && payload.lines.length > 0 && (
          <div className="lite-lyrics-lines">
            {payload.lines.map((line, idx) => (
              <button
                key={`${line.time_ms}-${idx}`}
                type="button"
                className={`lite-lyric-line${idx === activeLineIdx ? ' active' : ''}`}
                onClick={() => isActivePlayingTrack && onSeek(line.time_ms / 1000)}
                title={isActivePlayingTrack ? 'Перемотать к этой строке' : undefined}
              >
                {line.text || '♪'}
              </button>
            ))}
          </div>
        )}
        {!loading && !error && (!payload?.synced || !payload.lines.length) && payload?.plain_lyrics && (
          <pre className="lite-lyrics-plain">{payload.plain_lyrics}</pre>
        )}
        {!loading && !error && !payload?.lines?.length && !payload?.plain_lyrics && (
          <div className="lite-lyrics-state">
            <FileText size={26} />
            <span>Для этого трека текст пока не найден.</span>
          </div>
        )}
      </div>

      {payload?.source && (
        <div className="lite-lyrics-foot">Источник: {payload.source}</div>
      )}
    </aside>
  );
};

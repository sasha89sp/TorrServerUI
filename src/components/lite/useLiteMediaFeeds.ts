import { useCallback, useEffect, useRef, useState } from 'react';
import type { HumTrack } from '../../types/hum';
import type { LibreGetSearchResult, LibreGetTask } from '../../types/libreget';
import { HUM_LIBRARY_EVENT, humBridge } from '../../api/humBridge';
import { libregetBridge } from '../../api/libregetBridge';
import { logUiAction } from '../../utils/activityLogger';
import {
  LITE_CLIP_PRESETS,
  LITE_MUSIC_PRESETS,
  type LiteSection,
  type LiteTopPreset,
} from './litePresets';

interface UseLiteMediaFeedsArgs {
  section: LiteSection;
  onCastUrlToTv: (url: string, title: string, posterUrl?: string) => Promise<void>;
  onToast: (msg: string) => void;
}

export function useLiteMediaFeeds({
  section,
  onCastUrlToTv,
  onToast,
}: UseLiteMediaFeedsArgs) {
  const [musicTracks, setMusicTracks] = useState<HumTrack[]>([]);
  const [musicBusy, setMusicBusy] = useState(false);
  const [musicError, setMusicError] = useState<string | null>(null);
  const [musicPreset, setMusicPreset] = useState<string>('hits');

  const [clips, setClips] = useState<LibreGetSearchResult[]>([]);
  const [clipTasks, setClipTasks] = useState<LibreGetTask[]>([]);
  const [clipsBusy, setClipsBusy] = useState(false);
  const [clipsError, setClipsError] = useState<string | null>(null);
  const [clipPreset, setClipPreset] = useState<string>('ru_clips');

  const [likedMusicTracks, setLikedMusicTracks] = useState<HumTrack[]>([]);
  const musicReqSeqRef = useRef(0);
  const clipsReqSeqRef = useRef(0);

  const refreshMusicLibrary = useCallback(async () => {
    try {
      const lib = await humBridge.getLibrary();
      const liked = lib.liked || [];
      setLikedMusicTracks(liked);
      const likedIds = new Set(liked.map((t) => t.video_id));
      setMusicTracks((prev) => prev.map((t) => ({ ...t, liked: likedIds.has(t.video_id) })));
    } catch {
      // ignore non-critical library refresh errors
    }
  }, []);

  useEffect(() => {
    void refreshMusicLibrary();
    const onChanged = () => void refreshMusicLibrary();
    window.addEventListener(HUM_LIBRARY_EVENT, onChanged);
    return () => window.removeEventListener(HUM_LIBRARY_EVENT, onChanged);
  }, [refreshMusicLibrary]);

  const loadMusicPreset = useCallback(async (preset: LiteTopPreset, customQuery?: string, force = false) => {
    const reqId = ++musicReqSeqRef.current;
    const isHome = Boolean(preset.isHome && !customQuery?.trim());
    setMusicError(null);
    setMusicPreset(preset.id);
    setMusicBusy(true);
    try {
      const res = isHome
        ? await humBridge.homePicks(force)
        : await humBridge.search((customQuery ?? preset.query).trim(), 'songs');
      if (reqId !== musicReqSeqRef.current) return;
      const tracks = res.tracks || [];
      setMusicTracks(tracks);
      if (!tracks.length) {
        setMusicError('По этому запросу треки не найдены.');
      }
      logUiAction('Лайт-режим', 'ok', 'Загружена музыка Hum', `${preset.label}: ${tracks.length}`);
    } catch (err) {
      if (reqId !== musicReqSeqRef.current) return;
      const msg = err instanceof Error ? err.message : String(err);
      setMusicError(`Не удалось загрузить музыку: ${msg}`);
      logUiAction('Лайт-режим', 'error', 'Ошибка загрузки Hum', msg);
    } finally {
      if (reqId === musicReqSeqRef.current) setMusicBusy(false);
    }
  }, []);

  const loadClipTasks = useCallback(async () => {
    try {
      const list = await libregetBridge.listTasks();
      setClipTasks(list);
    } catch {
      // ignore non-critical task refresh errors
    }
  }, []);

  const loadClipsPreset = useCallback(async (preset: LiteTopPreset, customQuery?: string) => {
    const reqId = ++clipsReqSeqRef.current;
    setClipsBusy(true);
    setClipsError(null);
    setClipPreset(preset.id);
    const q = (customQuery ?? preset.query).trim();
    try {
      const res = await libregetBridge.searchMedia(q, 'auto', 20);
      if (reqId !== clipsReqSeqRef.current) return;
      setClips(res || []);
      if (!res?.length) {
        setClipsError('Видеоклипы не найдены. Попробуйте другое название или включите VPN.');
      }
      logUiAction('Лайт-режим', 'ok', 'Загружены видеоклипы', `${q}: ${res?.length || 0}`);
    } catch (err) {
      if (reqId !== clipsReqSeqRef.current) return;
      const msg = err instanceof Error ? err.message : String(err);
      setClipsError(`Не удалось загрузить видеоклипы: ${msg}`);
      logUiAction('Лайт-режим', 'error', 'Ошибка загрузки видеоклипов', msg);
    } finally {
      if (reqId === clipsReqSeqRef.current) setClipsBusy(false);
    }
  }, []);

  useEffect(() => {
    if (section !== 'clips' && section !== 'downloads') return;
    void loadClipTasks();
    const unsub = libregetBridge.subscribeProgress((task) => {
      setClipTasks((prev) => {
        const idx = prev.findIndex((t) => t.id === task.id);
        if (idx === -1) return [task, ...prev];
        const copy = [...prev];
        copy[idx] = task;
        return copy;
      });
    });
    return unsub;
  }, [section, loadClipTasks]);

  const ensureSectionLoaded = useCallback(
    (next: LiteSection) => {
      if (next === 'music' && musicTracks.length === 0 && !musicBusy) {
        const def = LITE_MUSIC_PRESETS.find((p) => p.isHome) || LITE_MUSIC_PRESETS[0];
        void loadMusicPreset(def);
      }
      if (next === 'clips' && clips.length === 0 && !clipsBusy) {
        void loadClipsPreset(LITE_CLIP_PRESETS[0]);
        void loadClipTasks();
      }
      if (next === 'downloads') {
        void loadClipTasks();
      }
    },
    [musicTracks.length, musicBusy, clips.length, clipsBusy, loadMusicPreset, loadClipsPreset, loadClipTasks]
  );

  const handlePlayClip = useCallback(
    async (clip: LibreGetSearchResult, localTask?: LibreGetTask) => {
      try {
        if (localTask?.status === 'done' && localTask.file_path) {
          logUiAction('Лайт-режим', 'ok', 'Воспроизведение скачанного клипа', clip.title);
          await libregetBridge.playFile(localTask.file_path);
          return;
        }
        logUiAction('Лайт-режим', 'ok', 'Открытие клипа в браузере', clip.title);
        await libregetBridge.openInAppBrowser(clip.url, clip.title);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        onToast(msg);
        logUiAction('Лайт-режим', 'error', 'Не удалось открыть клип', msg);
      }
    },
    [onToast]
  );

  const handleCastClip = useCallback(
    async (clip: LibreGetSearchResult, localTask?: LibreGetTask) => {
      try {
        const url =
          localTask?.status === 'done' && localTask.file_path
            ? await libregetBridge.getLanUrl(localTask.file_path)
            : clip.url;
        logUiAction('Лайт-режим', 'ok', 'Передача клипа на ТВ', clip.title);
        await onCastUrlToTv(url, clip.title, clip.thumbnail);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        onToast(`Не удалось передать на ТВ: ${msg}`);
        logUiAction('Лайт-режим', 'error', 'Ошибка передачи клипа на ТВ', msg);
      }
    },
    [onCastUrlToTv, onToast]
  );

  const handleDownloadClip = useCallback(
    async (clip: LibreGetSearchResult) => {
      try {
        const task = await libregetBridge.startDownload({
          url: clip.url,
          title: clip.title,
          tool: 'ytdlp',
          quality: 'best',
          thumb_url: clip.thumbnail,
          extractor: clip.provider,
        });
        setClipTasks((prev) => [task, ...prev.filter((t) => t.id !== task.id)]);
        onToast(`Клип добавлен в загрузку: ${clip.title}`);
        logUiAction('Лайт-режим', 'ok', 'Скачивание клипа запущено', clip.title);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        onToast(`Не удалось скачать клип: ${msg}`);
        logUiAction('Лайт-режим', 'error', 'Ошибка скачивания клипа', msg);
      }
    },
    [onToast]
  );

  return {
    musicTracks,
    likedMusicTracks,
    musicBusy,
    musicError,
    musicPreset,
    clips,
    clipTasks,
    clipsBusy,
    clipsError,
    clipPreset,
    loadMusicPreset,
    loadClipsPreset,
    refreshMusicLibrary,
    ensureSectionLoaded,
    handlePlayClip,
    handleCastClip,
    handleDownloadClip,
  };
}

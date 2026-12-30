import { useEffect, useRef, useState } from 'react';
import {
  parityBridge,
  saveDlnaPosition,
  getSavedDlnaPosition,
  type DlnaAspectMode,
  type DlnaRemoteSession,
} from '../api/parityBridge';
import { logUiAction } from '../utils/activityLogger';

export interface DlnaTrackOpt {
  index: number;
  label: string;
}

export function fmtDlnaTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`
    : `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
}

export function useDlnaRemote(
  session: DlnaRemoteSession,
  onToast: (msg: string) => void,
  onStateChange?: (state: string) => void
) {
  const [posSecs, setPosSecs] = useState(0);
  const [durSecs, setDurSecs] = useState(0);
  const [transportState, setTransportState] = useState('PLAYING');
  const [seeking, setSeeking] = useState<number | null>(null);
  const [volSupported, setVolSupported] = useState(false);
  const [volume, setVolume] = useState(50);
  const [muted, setMuted] = useState(false);
  const [audioTracks, setAudioTracks] = useState<DlnaTrackOpt[]>([]);
  const [subTracks, setSubTracks] = useState<DlnaTrackOpt[]>([]);
  const [selectedAudio, setSelectedAudio] = useState(0);
  const [selectedSub, setSelectedSub] = useState<number | null>(null);
  const [aspectMode, setAspectMode] = useState<DlnaAspectMode>('fit');
  const [busyRemux, setBusyRemux] = useState(false);
  const [resumePromptSec, setResumePromptSec] = useState<number | null>(null);
  const [nextEpPrompt, setNextEpPrompt] = useState(false);
  const lastSavedRef = useRef(0);
  const autoSeekedRef = useRef(false);
  const pollErrCountRef = useRef(0);
  const maxPosSeenRef = useRef(0);
  const wasPlayingRef = useRef(false);

  const mediaKey = session.mediaUrl || session.title;

  const persistDlnaPosition = (pos: number, dur: number, force = false) => {
    const safePos = Math.floor(Math.max(0, pos));
    const safeDur = Math.floor(Math.max(0, dur));
    if (!force && (safePos < 5 || Math.abs(safePos - lastSavedRef.current) < 5)) return;
    if (safePos < 1 && !force) return;
    lastSavedRef.current = safePos;
    saveDlnaPosition(mediaKey, session.title, safePos, safeDur);
    if (session.infohash) {
      void parityBridge
        .saveMediaPosition({
          infohash: session.infohash,
          title: session.title,
          position_secs: safePos,
          duration_secs: safeDur,
          episode_idx: session.isMovie ? 0 : (session.episodeIdx ?? 0),
          episode_label: session.isMovie ? '' : (session.episodeLabel ?? ''),
          is_movie: Boolean(session.isMovie),
          source: 'dlna',
        })
        .then((res) => {
          if (res?.auto_watched) {
            onToast(`Отмечено просмотренным (≥90%): ${session.title}`);
          }
        })
        .catch(() => undefined);
    }
  };

  useEffect(() => {
    setPosSecs(0);
    setDurSecs(0);
    setSelectedAudio(0);
    setSelectedSub(null);
    setAspectMode('fit');
    lastSavedRef.current = 0;
    autoSeekedRef.current = false;
    pollErrCountRef.current = 0;
    maxPosSeenRef.current = 0;
    wasPlayingRef.current = false;
    setNextEpPrompt(false);
    const saved = getSavedDlnaPosition(mediaKey);
    const dbSaved = session.savedPositionSecs && session.savedPositionSecs >= 15 ? session.savedPositionSecs : 0;
    const candidate = dbSaved || (saved && saved.positionSecs >= 15 ? saved.positionSecs : 0);
    setResumePromptSec(candidate >= 15 && !session.autoResume ? candidate : null);

    let cancelled = false;
    void parityBridge
      .tvProbeAudioTracks(session.mediaUrl)
      .then((res) => {
        if (cancelled || !res.ffmpeg_found) return;
        setAudioTracks(
          (res.tracks || []).map((t) => ({
            index: t.index,
            label: `#${t.index + 1} ${t.lang} (${t.codec.split(' ')[0]})`,
          }))
        );
        setSubTracks(
          (res.subtitles || []).map((s) => ({
            index: s.index,
            label: `#${s.index + 1} ${s.lang} (${s.codec.split(' ')[0]})`,
          }))
        );
      })
      .catch(() => undefined);

    if (session.renderingControlUrl) {
      void parityBridge
        .dlnaGetVolume(session.renderingControlUrl)
        .then((v) => {
          if (cancelled || !v.supported) return;
          setVolSupported(true);
          setVolume(v.volume);
          setMuted(v.muted);
        })
        .catch(() => undefined);
    }
    return () => {
      cancelled = true;
    };
  }, [mediaKey, session.autoResume, session.mediaUrl, session.renderingControlUrl, session.savedPositionSecs]);

  useEffect(() => {
    let alive = true;
    const savedLocal = getSavedDlnaPosition(mediaKey);
    const resumeTarget =
      session.savedPositionSecs && session.savedPositionSecs >= 15
        ? session.savedPositionSecs
        : savedLocal && savedLocal.positionSecs >= 15
          ? savedLocal.positionSecs
          : 0;

    const poll = async () => {
      try {
        const p = await parityBridge.dlnaGetPosition(session.controlUrl);
        if (!alive) return;
        pollErrCountRef.current = 0;
        if (seeking === null) setPosSecs(p.rel_time_secs);
        if (p.duration_secs > 0) setDurSecs(p.duration_secs);
        const stUpper = (p.transport_state || '').toUpperCase();
        if (stUpper) {
          setTransportState(stUpper);
          onStateChange?.(stUpper);
        }
        if (p.rel_time_secs > maxPosSeenRef.current) {
          maxPosSeenRef.current = p.rel_time_secs;
        }
        if (stUpper.includes('PLAY')) {
          wasPlayingRef.current = true;
          setNextEpPrompt((prev) => (prev ? false : prev));
        }
        if (
          stUpper.includes('STOP') &&
          wasPlayingRef.current &&
          p.duration_secs > 60 &&
          maxPosSeenRef.current >= Math.max(p.duration_secs * 0.9, p.duration_secs - 35)
        ) {
          const eps = session.episodes || [];
          const curIdx = eps.findIndex((e) => e.rawIdx === session.episodeIdx);
          if (curIdx >= 0 && curIdx + 1 < eps.length) {
            setNextEpPrompt(true);
          }
        }

        if (
          session.autoResume &&
          !autoSeekedRef.current &&
          resumeTarget >= 15 &&
          stUpper.includes('PLAY') &&
          p.rel_time_secs < 10
        ) {
          autoSeekedRef.current = true;
          void parityBridge
            .dlnaSeek(session.controlUrl, resumeTarget)
            .then(() => {
              onToast(`DLNA: продолжено с ${fmtDlnaTime(resumeTarget)}`);
              logUiAction('Smart TV', 'ok', 'DLNA автопродолжение', `${session.title} → ${fmtDlnaTime(resumeTarget)}`);
            })
            .catch((err) => {
              setResumePromptSec(resumeTarget);
              logUiAction(
                'Smart TV',
                'warn',
                'DLNA автоперемотка недоступна',
                `${session.title}: ${err instanceof Error ? err.message : String(err)}`
              );
            });
          return;
        }

        if (stUpper.includes('PAUS')) {
          persistDlnaPosition(p.rel_time_secs, p.duration_secs, p.rel_time_secs >= 5 && p.rel_time_secs !== lastSavedRef.current);
        } else if (p.rel_time_secs >= 5) {
          persistDlnaPosition(p.rel_time_secs, p.duration_secs, false);
        }
      } catch (err) {
        pollErrCountRef.current += 1;
        if (pollErrCountRef.current === 1 || pollErrCountRef.current % 10 === 0) {
          logUiAction(
            'Smart TV',
            'warn',
            'DLNA GetPositionInfo ошибка',
            `${session.title} (#${pollErrCountRef.current}): ${err instanceof Error ? err.message : String(err)}`
          );
        }
      }
    };
    void poll();
    const id = window.setInterval(() => void poll(), 3000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [
    mediaKey,
    onToast,
    seeking,
    session.autoResume,
    session.controlUrl,
    session.episodeIdx,
    session.episodeLabel,
    session.infohash,
    session.isMovie,
    session.savedPositionSecs,
    session.title,
  ]);

  const isPaused = transportState.includes('PAUS');
  const isStopped = transportState.includes('STOP');

  const handleControl = async (action: 'play' | 'pause' | 'stop') => {
    try {
      await parityBridge.controlTv(session.controlUrl, action);
      const nextSt = action === 'play' ? 'PLAYING' : action === 'pause' ? 'PAUSED_PLAYBACK' : 'STOPPED';
      setTransportState(nextSt);
      onStateChange?.(nextSt);
      logUiAction('Smart TV', 'ok', `DLNA пульт: ${action}`, session.title);
      if (action === 'pause' || action === 'stop') {
        persistDlnaPosition(posSecs, durSecs, posSecs >= 5);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (/701|Transition not available/i.test(msg)) {
        try {
          const cur = await parityBridge.dlnaGetPosition(session.controlUrl);
          const realSt = (cur.transport_state || '').toUpperCase();
          if (realSt) {
            setTransportState(realSt);
            onStateChange?.(realSt);
          }
          logUiAction(
            'Smart TV',
            'warn',
            'DLNA переход недоступен — статус ТВ обновлён',
            `${session.title}: action=${action} → state=${realSt || '?'}`
          );
          return;
        } catch {
          // fall through to toast
        }
      }
      onToast(`DLNA ${action}: ${msg}`);
    }
  };

  const applyRemux = async (overrides?: {
    seekSecs?: number;
    audioIdx?: number;
    subIdx?: number | null;
    aspectMode?: DlnaAspectMode;
  }) => {
    const ss = overrides?.seekSecs ?? posSecs;
    const aIdx = overrides?.audioIdx ?? selectedAudio;
    const sIdx = overrides?.subIdx !== undefined ? overrides.subIdx : selectedSub;
    const asp = overrides?.aspectMode ?? aspectMode;
    setBusyRemux(true);
    try {
      await parityBridge.dlnaRecastRemux({
        controlUrl: session.controlUrl,
        mediaUrl: session.mediaUrl,
        title: session.title,
        posterUrl: session.posterUrl,
        seekSecs: ss,
        audioIdx: aIdx,
        subIdx: sIdx,
        aspectMode: asp,
      });
      setTransportState('PLAYING');
      onStateChange?.('PLAYING');
      onToast(`ТВ обновлён (${fmtDlnaTime(ss)} · звук #${aIdx + 1}${sIdx !== null ? ` · субт #${sIdx + 1}` : ''}${asp !== 'fit' ? ` · ${asp}` : ''})`);
    } catch (err) {
      onToast(`Ошибка remux на ТВ: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyRemux(false);
    }
  };

  const handleSeek = async (target: number) => {
    setSeeking(null);
    setPosSecs(target);
    try {
      await parityBridge.dlnaSeek(session.controlUrl, target);
      persistDlnaPosition(target, durSecs, true);
    } catch (err) {
      onToast(`Перемотка ТВ недоступна напрямую — пробую через remux (${fmtDlnaTime(target)})`);
      void applyRemux({ seekSecs: target });
      logUiAction('Smart TV', 'warn', 'DLNA Seek fallback to remux', `${session.title}: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const handleToggleMute = async () => {
    const next = !muted;
    setMuted(next);
    try {
      await parityBridge.dlnaSetMute(session.renderingControlUrl, next);
    } catch {
      // ignore
    }
  };

  const handleCommitVolume = async (nextVol: number) => {
    const clamped = Math.max(0, Math.min(100, Math.round(nextVol)));
    setVolume(clamped);
    try {
      await parityBridge.dlnaSetVolume(session.renderingControlUrl, clamped);
    } catch {
      // ignore
    }
  };

  const handleSelectAudio = (idx: number) => {
    setSelectedAudio(idx);
    void applyRemux({ audioIdx: idx });
  };

  const handleSelectSub = (idx: number | null) => {
    setSelectedSub(idx);
    void applyRemux({ subIdx: idx });
  };

  const handleSelectAspect = (asp: DlnaAspectMode) => {
    setAspectMode(asp);
    void applyRemux({ aspectMode: asp });
  };

  const handleAcceptResume = () => {
    if (resumePromptSec === null) return;
    const target = resumePromptSec;
    setResumePromptSec(null);
    void handleSeek(target);
  };

  const curPos = seeking ?? posSecs;
  const sliderMax = durSecs > 0 ? durSecs : Math.max(curPos + 60, 600);
  const episodes = session.episodes || [];
  const currentEpPos = episodes.findIndex((e) => e.rawIdx === session.episodeIdx);
  const prevEp = currentEpPos > 0 ? episodes[currentEpPos - 1] : null;
  const nextEp = currentEpPos >= 0 && currentEpPos + 1 < episodes.length ? episodes[currentEpPos + 1] : null;

  return {
    posSecs,
    durSecs,
    curPos,
    sliderMax,
    seeking,
    setSeeking,
    isPaused,
    isStopped,
    volSupported,
    volume,
    setVolume,
    muted,
    audioTracks,
    subTracks,
    selectedAudio,
    selectedSub,
    aspectMode,
    busyRemux,
    resumePromptSec,
    nextEpPrompt,
    episodes,
    currentEpPos,
    prevEp,
    nextEp,
    handleControl,
    handleSeek,
    handleToggleMute,
    handleCommitVolume,
    handleSelectAudio,
    handleSelectSub,
    handleSelectAspect,
    handleAcceptResume,
  };
}

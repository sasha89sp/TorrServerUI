import { useEffect, useRef, useState } from 'react';
import {
  getLegacyTvAudioMode,
  getLegacyTvEncoderMode,
  getLegacyTvVideoMode,
  inferDlnaTvFlags,
  parityBridge,
  saveDlnaPosition,
  getSavedDlnaPosition,
  type DlnaAspectMode,
  type DlnaRemoteSession,
  type DlnaVideoStreamInfo,
} from '../api/parityBridge';
import { logUiAction } from '../utils/activityLogger';

export interface DlnaTrackOpt {
  index: number;
  label: string;
  codec?: string;
  summary?: string;
}

function isImageSubCodec(codec?: string): boolean {
  if (!codec) return false;
  const base = codec.trim().toLowerCase().split(/[\s(/]/)[0] || '';
  return ['hdmv_pgs_subtitle', 'pgs', 'pgssub', 'dvd_subtitle', 'vobsub', 'xsub'].includes(base);
}

function isDvbSubCodec(codec?: string): boolean {
  if (!codec) return false;
  const base = codec.trim().toLowerCase().split(/[\s(/]/)[0] || '';
  return base === 'dvb_subtitle' || base === 'dvbsub';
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
  const [volWarning, setVolWarning] = useState<string | null>(null);
  const [volume, setVolume] = useState(50);
  const [muted, setMuted] = useState(false);
  const [audioTracks, setAudioTracks] = useState<DlnaTrackOpt[]>([]);
  const [subTracks, setSubTracks] = useState<DlnaTrackOpt[]>([]);
  const [selectedAudio, setSelectedAudio] = useState(0);
  const [selectedSub, setSelectedSub] = useState<number | null>(null);
  const [aspectMode, setAspectMode] = useState<DlnaAspectMode>('fit');
  const [busyRemux, setBusyRemux] = useState(false);
  const [remuxActive, setRemuxActive] = useState(false);
  const [resumePromptSec, setResumePromptSec] = useState<number | null>(null);
  const [nextEpPrompt, setNextEpPrompt] = useState(false);

  const lastSavedRef = useRef(0);
  const autoSeekedRef = useRef(false);
  const autoResumeAttemptsRef = useRef(0);
  const pollErrCountRef = useRef(0);
  const maxPosSeenRef = useRef(0);
  const wasPlayingRef = useRef(false);
  const remuxActiveRef = useRef(false);
  const remuxOffsetSecsRef = useRef(0);
  const pollPausedUntilRef = useRef(0);
  const pollInflightRef = useRef(false);
  const pollSeqRef = useRef(0);
  const lastEffectivePosRef = useRef(0);
  const lastConfirmedVolRef = useRef(50);
  const lastConfirmedMuteRef = useRef(false);
  const volWarnShownRef = useRef(false);
  const videoInfoRef = useRef<DlnaVideoStreamInfo | null>(null);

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
    setRemuxActive(false);
    setVolWarning(null);
    lastSavedRef.current = 0;
    autoSeekedRef.current = false;
    autoResumeAttemptsRef.current = 0;
    pollErrCountRef.current = 0;
    maxPosSeenRef.current = 0;
    wasPlayingRef.current = false;
    remuxActiveRef.current = false;
    remuxOffsetSecsRef.current = 0;
    pollPausedUntilRef.current = 0;
    lastEffectivePosRef.current = 0;
    volWarnShownRef.current = false;
    setNextEpPrompt(false);
    const saved = getSavedDlnaPosition(mediaKey);
    const dbSaved = session.savedPositionSecs && session.savedPositionSecs >= 15 ? session.savedPositionSecs : 0;
    const candidate = dbSaved || (saved && saved.positionSecs >= 15 ? saved.positionSecs : 0);
    setResumePromptSec(candidate >= 15 && !session.autoResume ? candidate : null);

    videoInfoRef.current = null;
    let cancelled = false;
    void parityBridge
      .tvProbeAudioTracks(session.mediaUrl)
      .then((res) => {
        if (cancelled || !res.ffmpeg_found) return;
        videoInfoRef.current = res.video || null;
        setAudioTracks(
          (res.tracks || []).map((t) => ({
            index: t.index,
            codec: t.codec,
            summary: t.summary,
            label: `#${t.index + 1} ${t.lang} (${t.codec.split(' ')[0]})`,
          }))
        );
        setSubTracks(
          (res.subtitles || []).map((s) => ({
            index: s.index,
            codec: s.codec,
            summary: s.summary,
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
          lastConfirmedVolRef.current = v.volume;
          lastConfirmedMuteRef.current = v.muted;
        })
        .catch((err) => {
          if (!cancelled) {
            logUiAction(
              'Smart TV',
              'skip',
              'DLNA громкость недоступна',
              `${session.tvName}: ${err instanceof Error ? err.message : String(err)}`
            );
          }
        });
    } else {
      setVolSupported(false);
    }
    return () => {
      cancelled = true;
    };
  }, [mediaKey, session.autoResume, session.mediaUrl, session.renderingControlUrl, session.savedPositionSecs, session.tvName]);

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
      if (pollInflightRef.current || Date.now() < pollPausedUntilRef.current) return;
      pollInflightRef.current = true;
      const mySeq = ++pollSeqRef.current;
      try {
        const p = await parityBridge.dlnaGetPosition(session.controlUrl);
        if (!alive || mySeq !== pollSeqRef.current || Date.now() < pollPausedUntilRef.current) return;
        pollErrCountRef.current = 0;

        const effectivePos = remuxActiveRef.current
          ? remuxOffsetSecsRef.current + p.rel_time_secs
          : p.rel_time_secs;

        // Guard against stale regressive replies from Samsung HTTP stack during seeks/buffering.
        const stUpper = (p.transport_state || '').toUpperCase();
        const isFreshRegress =
          stUpper.includes('TRANSITION') ||
          (lastEffectivePosRef.current >= 30 &&
            p.rel_time_secs >= 0 &&
            effectivePos + 20 < lastEffectivePosRef.current &&
            !remuxActiveRef.current);
        if (isFreshRegress) {
          logUiAction(
            'Smart TV',
            'skip',
            'DLNA GetPositionInfo: пропущен откат позиции',
            `${session.title}: ${fmtDlnaTime(lastEffectivePosRef.current)} → ${fmtDlnaTime(effectivePos)} (${stUpper})`
          );
          return;
        }

        lastEffectivePosRef.current = effectivePos;
        if (seeking === null) setPosSecs(effectivePos);
        if (p.duration_secs > 0) setDurSecs(p.duration_secs);
        if (stUpper) {
          setTransportState(stUpper);
          onStateChange?.(stUpper);
        }
        if (effectivePos > maxPosSeenRef.current) {
          maxPosSeenRef.current = effectivePos;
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
          !remuxActiveRef.current &&
          resumeTarget >= 15 &&
          stUpper.includes('PLAY') &&
          p.rel_time_secs < 10
        ) {
          autoResumeAttemptsRef.current += 1;
          const attempt = autoResumeAttemptsRef.current;
          pollPausedUntilRef.current = Date.now() + 2000;
          try {
            await parityBridge.dlnaSeek(session.controlUrl, resumeTarget);
            autoSeekedRef.current = true;
            lastEffectivePosRef.current = resumeTarget;
            setPosSecs(resumeTarget);
            onToast(`DLNA: продолжено с ${fmtDlnaTime(resumeTarget)}`);
            logUiAction('Smart TV', 'ok', 'DLNA автопродолжение', `${session.title} → ${fmtDlnaTime(resumeTarget)} (попытка ${attempt})`);
          } catch (err) {
            const msg = err instanceof Error ? err.message : String(err);
            const is701 = /701|Transition not available/i.test(msg);
            if (is701 && attempt < 3) {
              logUiAction(
                'Smart TV',
                'retry',
                `DLNA автоперемотка: повтор ${attempt}/3`,
                `${session.title}: ТВ ещё буферизует (${msg})`
              );
              pollPausedUntilRef.current = Date.now() + 1600;
            } else {
              autoSeekedRef.current = true;
              setResumePromptSec(resumeTarget);
              logUiAction(
                'Smart TV',
                'warn',
                'DLNA автоперемотка недоступна',
                `${session.title} (попытка ${attempt}): ${msg}`
              );
            }
          }
          return;
        }

        // In remux mode before TV actually ticks forward (>= 5s), avoid overwriting SQLite with offset-only snapshot.
        const minSaveAllowed = remuxActiveRef.current ? p.rel_time_secs >= 5 : effectivePos >= 5;
        if (stUpper.includes('PAUS') && minSaveAllowed) {
          persistDlnaPosition(effectivePos, p.duration_secs, effectivePos !== lastSavedRef.current);
        } else if (minSaveAllowed) {
          persistDlnaPosition(effectivePos, p.duration_secs, false);
        }
      } catch (err) {
        if (!alive) return;
        pollErrCountRef.current += 1;
        if (pollErrCountRef.current === 1 || pollErrCountRef.current % 10 === 0) {
          logUiAction(
            'Smart TV',
            'warn',
            'DLNA GetPositionInfo ошибка',
            `${session.title} (#${pollErrCountRef.current}): ${err instanceof Error ? err.message : String(err)}`
          );
        }
      } finally {
        pollInflightRef.current = false;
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
    pollPausedUntilRef.current = Date.now() + 2000;
    try {
      await parityBridge.controlTv(session.controlUrl, action);
      const nextSt = action === 'play' ? 'PLAYING' : action === 'pause' ? 'PAUSED_PLAYBACK' : 'STOPPED';
      setTransportState(nextSt);
      onStateChange?.(nextSt);
      logUiAction('Smart TV', 'ok', `DLNA пульт: ${action}`, session.title);
      if (action === 'pause' || action === 'stop') {
        persistDlnaPosition(lastEffectivePosRef.current || posSecs, durSecs, (lastEffectivePosRef.current || posSecs) >= 5);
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
    const ss = Math.max(0, Math.floor(overrides?.seekSecs ?? (lastEffectivePosRef.current || posSecs)));
    const aIdx = overrides?.audioIdx ?? selectedAudio;
    const sIdx = overrides?.subIdx !== undefined ? overrides.subIdx : selectedSub;
    const asp = overrides?.aspectMode ?? aspectMode;
    const aTrack = audioTracks.find((t) => t.index === aIdx);
    const sTrack = sIdx !== null ? subTracks.find((t) => t.index === sIdx) : undefined;
    const aCodecHint = aTrack
      ? `${aTrack.codec || ''}${aTrack.summary && /5\.1|7\.1|6 channels|8 channels/i.test(aTrack.summary) ? ' 5.1' : ''}`.trim()
      : undefined;
    const sCodecHint = sTrack?.codec;

    const tvFlags = inferDlnaTvFlags({
      name: session.tvName,
      is_legacy_tv: session.isLegacyTv,
      is_samsung: session.isSamsung,
    });
    const videoMode = getLegacyTvVideoMode();
    const audioMode = getLegacyTvAudioMode();
    const encoderMode = getLegacyTvEncoderMode();
    const vInfo = videoInfoRef.current;
    const videoH264 =
      videoMode === 'always'
        ? Boolean(vInfo?.needs_legacy_transcode)
        : videoMode === 'auto'
          ? Boolean(tvFlags.isLegacyTv && vInfo?.needs_legacy_transcode)
          : false;

    if (videoH264 && vInfo?.is_hdr) {
      onToast('HDR10 → SDR 8-bit без tone-mapping: цвета могут быть чуть блёклыми');
      logUiAction('Smart TV', 'warn', 'DLNA HDR10→SDR без tone-mapping', `${session.title}: ${vInfo.codec} ${vInfo.width}x${vInfo.height}`);
    }

    if (sIdx !== null && isImageSubCodec(sCodecHint) && !isDvbSubCodec(sCodecHint)) {
      onToast(`Субтитры #${sIdx + 1} (${sCodecHint?.split(' ')[0]}) — графические; DLNA на ТВ их не подгрузит как SRT`);
    } else if (sIdx !== null && !tvFlags.isSamsung && !isDvbSubCodec(sCodecHint)) {
      onToast(`Внешние SRT-субтитры (CaptionInfoEx) работают только на Samsung; на ${session.tvName} субтитры скрыты`);
    }

    setBusyRemux(true);
    pollPausedUntilRef.current = Date.now() + 3000;
    pollSeqRef.current += 1;
    try {
      await parityBridge.dlnaRecastRemux({
        controlUrl: session.controlUrl,
        mediaUrl: session.mediaUrl,
        title: session.title,
        posterUrl: session.posterUrl,
        seekSecs: ss,
        audioIdx: aIdx,
        audioCodec: aCodecHint,
        subIdx: sIdx,
        subCodec: sCodecHint,
        aspectMode: asp,
        videoH264,
        audioMode,
        encoderMode,
        isSamsung: tvFlags.isSamsung,
      });
      remuxActiveRef.current = true;
      remuxOffsetSecsRef.current = ss;
      lastEffectivePosRef.current = ss;
      setRemuxActive(true);
      setPosSecs(ss);
      setTransportState('PLAYING');
      onStateChange?.('PLAYING');
      pollPausedUntilRef.current = Date.now() + 2600;
      onToast(
        `ТВ обновлён (${fmtDlnaTime(ss)} · звук #${aIdx + 1}${videoH264 ? ' · H.264 1080p' : ''}${sIdx !== null ? ` · субт #${sIdx + 1}` : ''}${asp !== 'fit' ? ` · ${asp}` : ''})`
      );
    } catch (err) {
      onToast(`Ошибка remux на ТВ: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyRemux(false);
    }
  };

  const handleSeek = async (targetRaw: number) => {
    const target = Math.max(0, Math.floor(targetRaw));
    setSeeking(null);
    setPosSecs(target);
    lastEffectivePosRef.current = target;
    pollPausedUntilRef.current = Date.now() + 2600;
    pollSeqRef.current += 1;

    // MPEG-TS remux stream has DLNA.ORG_OP=00, so native Seek always returns 701.
    if (remuxActiveRef.current) {
      void applyRemux({ seekSecs: target });
      return;
    }

    try {
      await parityBridge.dlnaSeek(session.controlUrl, target);
      persistDlnaPosition(target, durSecs, true);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (/701|Transition not available/i.test(msg)) {
        await new Promise((r) => window.setTimeout(r, 700));
        try {
          await parityBridge.dlnaSeek(session.controlUrl, target);
          persistDlnaPosition(target, durSecs, true);
          return;
        } catch (err2) {
          const msg2 = err2 instanceof Error ? err2.message : String(err2);
          onToast(`Перемотка ТВ недоступна напрямую — пробую через remux (${fmtDlnaTime(target)})`);
          logUiAction('Smart TV', 'warn', 'DLNA Seek fallback to remux', `${session.title}: ${msg2}`);
          void applyRemux({ seekSecs: target });
          return;
        }
      }
      onToast(`Перемотка ТВ недоступна напрямую — пробую через remux (${fmtDlnaTime(target)})`);
      logUiAction('Smart TV', 'warn', 'DLNA Seek fallback to remux', `${session.title}: ${msg}`);
      void applyRemux({ seekSecs: target });
    }
  };

  const handleArcVolumeWarning = (reason: string) => {
    const hint = 'ТВ, похоже, выводит звук через HDMI-ARC / саундбар — громкость регулируется пультом ресивера';
    setVolWarning(hint);
    if (!volWarnShownRef.current) {
      volWarnShownRef.current = true;
      onToast(hint);
    }
    logUiAction('Smart TV', 'warn', 'DLNA громкость не изменилась (HDMI-ARC?)', `${session.tvName}: ${reason}`);
  };

  const handleToggleMute = async () => {
    const prev = muted;
    const next = !prev;
    setMuted(next);
    try {
      await parityBridge.dlnaSetMute(session.renderingControlUrl, next);
      await new Promise((r) => window.setTimeout(r, 420));
      const actual = await parityBridge.dlnaGetVolume(session.renderingControlUrl);
      if (actual.supported && actual.muted !== next) {
        setMuted(actual.muted);
        lastConfirmedMuteRef.current = actual.muted;
        handleArcVolumeWarning(`mute requested=${next}, tv=${actual.muted}`);
      } else if (actual.supported) {
        lastConfirmedMuteRef.current = actual.muted;
        setVolWarning(null);
      }
    } catch (err) {
      setMuted(prev);
      handleArcVolumeWarning(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCommitVolume = async (nextVol: number) => {
    const prev = lastConfirmedVolRef.current;
    const clamped = Math.max(0, Math.min(100, Math.round(nextVol)));
    setVolume(clamped);
    try {
      await parityBridge.dlnaSetVolume(session.renderingControlUrl, clamped);
      await new Promise((r) => window.setTimeout(r, 420));
      const actual = await parityBridge.dlnaGetVolume(session.renderingControlUrl);
      if (actual.supported) {
        setVolume(actual.volume);
        setMuted(actual.muted);
        lastConfirmedVolRef.current = actual.volume;
        lastConfirmedMuteRef.current = actual.muted;
        if (Math.abs(clamped - prev) >= 3 && actual.volume === prev && clamped !== prev) {
          handleArcVolumeWarning(`requested=${clamped}%, tv=${actual.volume}%`);
        } else if (Math.abs(actual.volume - clamped) <= 2) {
          setVolWarning(null);
        }
      }
    } catch (err) {
      setVolume(prev);
      handleArcVolumeWarning(err instanceof Error ? err.message : String(err));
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
    volWarning,
    volume,
    setVolume,
    muted,
    audioTracks,
    subTracks,
    selectedAudio,
    selectedSub,
    aspectMode,
    busyRemux,
    remuxActive,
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


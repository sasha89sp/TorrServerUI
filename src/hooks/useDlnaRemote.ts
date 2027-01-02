import { useEffect, useRef, useState } from 'react';
import {
  getEffectiveDlnaCompat,
  parityBridge,
  rememberDlnaWorkingMode,
  saveDlnaPosition,
  getSavedDlnaPosition,
  type DlnaAspectMode,
  type DlnaRemoteSession,
  type DlnaVideoStreamInfo,
  type TvStreamMode,
} from '../api/parityBridge';
import { detectTvProtocol, tvTransport } from '../api/tvTransport';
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
  onStateChange?: (state: string) => void,
  onRemoteEnded?: (reason: string) => void
) {
  const [posSecs, setPosSecs] = useState(0);
  const [durSecs, setDurSecs] = useState(Math.max(0, Math.floor(session.initialDurationSecs ?? 0)));
  const [transportState, setTransportState] = useState('PLAYING');
  const [seeking, setSeekingState] = useState<number | null>(null);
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
  const [remuxActive, setRemuxActive] = useState(Boolean(session.initialRemuxActive));
  const [resumePromptSec, setResumePromptSec] = useState<number | null>(null);
  const [nextEpPrompt, setNextEpPrompt] = useState(false);

  const lastSavedRef = useRef(0);
  const autoSeekedRef = useRef(false);
  const autoResumeAttemptsRef = useRef(0);
  const pollErrCountRef = useRef(0);
  const maxPosSeenRef = useRef(0);
  const wasPlayingRef = useRef(false);
  const remuxActiveRef = useRef(Boolean(session.initialRemuxActive));
  const remuxOffsetSecsRef = useRef(Math.max(0, Math.floor(session.initialOffsetSecs ?? 0)));
  const pollPausedUntilRef = useRef(0);
  const pollInflightRef = useRef(false);
  const pollSeqRef = useRef(0);
  const seekSeqRef = useRef(0);
  const remuxSeqRef = useRef(0);
  const remuxLockRef = useRef(false);
  const queuedRemuxRef = useRef<{
    seekSecs?: number;
    audioIdx?: number;
    subIdx?: number | null;
    aspectMode?: DlnaAspectMode;
  } | null>(null);
  const regressGuardUntilRef = useRef(0);
  const seekingRef = useRef<number | null>(null);
  const durSecsRef = useRef(Math.max(0, Math.floor(session.initialDurationSecs ?? 0)));
  const lastEffectivePosRef = useRef(0);
  const lastConfirmedVolRef = useRef(50);
  const lastConfirmedMuteRef = useRef(false);
  const lastSetVolRef = useRef<{ val: number; at: number } | null>(null);
  const volWarnShownRef = useRef(false);
  const videoInfoRef = useRef<DlnaVideoStreamInfo | null>(null);
  const remoteEndedSentRef = useRef(false);
  const sawTransitioningRef = useRef(false);
  const silentFallbackDoneRef = useRef(false);
  const hlsFallbackDoneRef = useRef(false);
  const initialStage: 'direct' | 'mpegts' | 'hls' = session.hlsSessionId
    ? 'hls'
    : session.initialRemuxActive
      ? 'mpegts'
      : 'direct';
  const [streamMode, setStreamMode] = useState<'direct' | 'mpegts' | 'hls'>(initialStage);
  const [videoInfo, setVideoInfo] = useState<DlnaVideoStreamInfo | null>(null);
  const [castDetail, setCastDetail] = useState<string>(session.initialCastDetail || '');
  const fallbackStageRef = useRef<'direct' | 'mpegts' | 'hls'>(initialStage);
  const stageStartedAtRef = useRef(session.startedAt || Date.now());
  const stageSawTransRef = useRef(false);
  const stageWasPlayingRef = useRef(false);
  const rememberedModeRef = useRef<'direct' | 'mpegts' | 'hls' | null>(null);
  const sessionStartedAtRef = useRef(session.startedAt || Date.now());
  const tvProto = detectTvProtocol(session.controlUrl, session.protocol);
  const hlsSessionIdRef = useRef<string | undefined>(session.hlsSessionId);
  const applyRemuxRef = useRef<
    (overrides?: {
      seekSecs?: number;
      audioIdx?: number;
      subIdx?: number | null;
      aspectMode?: DlnaAspectMode;
      forceVideoH264?: boolean;
      forceStreamMode?: TvStreamMode;
    }) => Promise<void>
  >(async () => undefined);
  const onToastRef = useRef(onToast);
  const onStateChangeRef = useRef(onStateChange);
  const onRemoteEndedRef = useRef(onRemoteEnded);
  onToastRef.current = onToast;
  onStateChangeRef.current = onStateChange;
  onRemoteEndedRef.current = onRemoteEnded;

  const setSeeking = (val: number | null) => {
    seekingRef.current = val;
    setSeekingState(val);
  };

  // Stable storage key survives dynamic LAN IP changes when infohash is known; fallback uses mediaUrl/title.
  const mediaKey = session.infohash
    ? `${session.infohash.toLowerCase()}:${session.isMovie ? 0 : (session.episodeIdx ?? 0)}`
    : session.mediaUrl || session.title;
  const legacyUrlKey = session.mediaUrl || session.title;
  const sessionKey = `${mediaKey}|${session.mediaUrl}|${session.controlUrl}`;
  const rememberPosition = session.rememberPosition !== false;

  const persistDlnaPosition = (pos: number, dur: number, force = false) => {
    if (!rememberPosition) return;
    const safePos = Math.floor(Math.max(0, pos));
    const safeDur = Math.floor(Math.max(0, dur));
    if (safePos < 5) return;
    if (!force && Math.abs(safePos - lastSavedRef.current) < 5) return;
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
          file_name: session.fileName || '',
          total_episodes: session.totalEpisodes || 0,
          device_label: session.tvName || '',
          pos_updated_at: Date.now(),
          is_exact: true,
          canonical_key: session.canonicalKey || '',
          source: 'dlna',
        })
        .then((res) => {
          if (res?.auto_watched) {
            onToastRef.current(`Отмечено просмотренным (≥90%): ${session.title}`);
          }
        })
        .catch(() => undefined);
    }
  };

  useEffect(() => {
    const initRemux = Boolean(session.initialRemuxActive);
    const initOffset = Math.max(0, Math.floor(session.initialOffsetSecs ?? 0));
    const initDur = Math.max(0, Math.floor(session.initialDurationSecs ?? 0));
    setPosSecs(initOffset);
    setDurSecs(initDur);
    durSecsRef.current = initDur;
    remoteEndedSentRef.current = false;
    sawTransitioningRef.current = false;
    silentFallbackDoneRef.current = false;
    hlsFallbackDoneRef.current = false;
    const initStage: 'direct' | 'mpegts' | 'hls' = session.hlsSessionId
      ? 'hls'
      : initRemux
        ? 'mpegts'
        : 'direct';
    fallbackStageRef.current = initStage;
    setStreamMode(initStage);
    setCastDetail(session.initialCastDetail || '');
    stageStartedAtRef.current = session.startedAt || Date.now();
    stageSawTransRef.current = false;
    stageWasPlayingRef.current = false;
    rememberedModeRef.current = null;
    sessionStartedAtRef.current = session.startedAt || Date.now();
    hlsSessionIdRef.current = session.hlsSessionId;
    setSelectedAudio(0);
    setSelectedSub(null);
    setAspectMode('fit');
    setRemuxActive(initRemux);
    setVolWarning(null);
    setSeeking(null);
    lastSavedRef.current = 0;
    autoSeekedRef.current = initRemux && initOffset >= 5;
    autoResumeAttemptsRef.current = 0;
    pollErrCountRef.current = 0;
    maxPosSeenRef.current = initOffset;
    wasPlayingRef.current = false;
    remuxActiveRef.current = initRemux;
    remuxOffsetSecsRef.current = initOffset;
    pollPausedUntilRef.current = initOffset >= 5 ? Date.now() + 1800 : 0;
    regressGuardUntilRef.current = initOffset >= 5 ? Date.now() + 10000 : 0;
    lastEffectivePosRef.current = initOffset;
    volWarnShownRef.current = false;
    setNextEpPrompt(false);
    queuedRemuxRef.current = null;
    remuxLockRef.current = false;

    if (!rememberPosition) {
      setResumePromptSec(null);
    } else {
      const saved = getSavedDlnaPosition(mediaKey) || (legacyUrlKey !== mediaKey ? getSavedDlnaPosition(legacyUrlKey) : null);
      const dbSaved = session.savedPositionSecs && session.savedPositionSecs >= 5 ? session.savedPositionSecs : 0;
      const candidate = dbSaved || (saved && saved.positionSecs >= 5 ? saved.positionSecs : 0);
      setResumePromptSec(candidate >= 5 && !session.autoResume && !(initRemux && initOffset >= 5) ? candidate : null);
    }

    videoInfoRef.current = null;
    setVideoInfo(null);
    let cancelled = false;
    void parityBridge
      .tvProbeAudioTracks(session.mediaUrl)
      .then((res) => {
        if (cancelled || !res.ffmpeg_found) return;
        videoInfoRef.current = res.video || null;
        setVideoInfo(res.video || null);
        if (res.duration_secs && res.duration_secs > 0 && durSecsRef.current === 0) {
          durSecsRef.current = res.duration_secs;
          setDurSecs(res.duration_secs);
        }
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

    if (session.renderingControlUrl || tvProto === 'cast' || tvProto === 'kodi') {
      void tvTransport
        .getVolume(session.controlUrl, session.renderingControlUrl, tvProto)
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
              `${tvProto.toUpperCase()} громкость недоступна`,
              `${session.tvName}: ${err instanceof Error ? err.message : String(err)}`
            );
          }
        });
    } else {
      setVolSupported(false);
    }
    const flushOnHide = () => {
      if (lastEffectivePosRef.current >= 5 && rememberPosition) {
        persistDlnaPosition(lastEffectivePosRef.current, durSecsRef.current, true);
      }
    };
    const onVisChange = () => {
      if (document.visibilityState === 'hidden') flushOnHide();
    };
    document.addEventListener('visibilitychange', onVisChange);
    window.addEventListener('pagehide', flushOnHide);
    return () => {
      cancelled = true;
      document.removeEventListener('visibilitychange', onVisChange);
      window.removeEventListener('pagehide', flushOnHide);
      flushOnHide();
      if (hlsSessionIdRef.current) {
        void tvTransport.stopHls(hlsSessionIdRef.current);
      }
    };
  }, [
    legacyUrlKey,
    mediaKey,
    rememberPosition,
    session.autoResume,
    session.initialDurationSecs,
    session.initialOffsetSecs,
    session.initialRemuxActive,
    session.mediaUrl,
    session.renderingControlUrl,
    session.savedPositionSecs,
    session.tvName,
    sessionKey,
  ]);

  useEffect(() => {
    let alive = true;
    const savedLocal = rememberPosition
      ? getSavedDlnaPosition(mediaKey) || (legacyUrlKey !== mediaKey ? getSavedDlnaPosition(legacyUrlKey) : null)
      : null;
    const resumeTarget = !rememberPosition
      ? 0
      : session.savedPositionSecs && session.savedPositionSecs >= 5
        ? session.savedPositionSecs
        : savedLocal && savedLocal.positionSecs >= 5
          ? savedLocal.positionSecs
          : 0;

    const poll = async () => {
      if (pollInflightRef.current || Date.now() < pollPausedUntilRef.current) return;
      pollInflightRef.current = true;
      const mySeq = ++pollSeqRef.current;
      try {
        const p = await tvTransport.getPosition(session.controlUrl, tvProto);
        if (!alive || mySeq !== pollSeqRef.current || Date.now() < pollPausedUntilRef.current) return;
        pollErrCountRef.current = 0;
        if (p.castVolume?.supported) {
          setVolSupported(true);
          setVolume(p.castVolume.volume);
          setMuted(p.castVolume.muted);
          lastConfirmedVolRef.current = p.castVolume.volume;
          lastConfirmedMuteRef.current = p.castVolume.muted;
        }

        const effectivePos = remuxActiveRef.current
          ? remuxOffsetSecsRef.current + p.rel_time_secs
          : p.rel_time_secs;

        // Guard against stale regressive replies ONLY during active transitions or a short post-forward-seek window.
        // Outside that window, physical TV remote rewinds must update & persist normally!
        const stUpper = (p.transport_state || '').toUpperCase();
        const guardActive = stUpper.includes('TRANSITION') || Date.now() < regressGuardUntilRef.current;
        const isFreshRegress =
          stUpper.includes('TRANSITION') ||
          (guardActive &&
            lastEffectivePosRef.current >= 30 &&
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
        if (seekingRef.current === null) setPosSecs(effectivePos);
        if (p.duration_secs > 0) {
          durSecsRef.current = p.duration_secs;
          setDurSecs(p.duration_secs);
        }
        if (stUpper) {
          setTransportState(stUpper);
          onStateChangeRef.current?.(stUpper);
        }
        if (effectivePos > maxPosSeenRef.current) {
          maxPosSeenRef.current = effectivePos;
        }
        if (stUpper.includes('TRANSITION')) {
          sawTransitioningRef.current = true;
          stageSawTransRef.current = true;
        }
        if (stUpper.includes('PLAY')) {
          wasPlayingRef.current = true;
          stageWasPlayingRef.current = true;
          setNextEpPrompt((prev) => (prev ? false : prev));
          if (
            tvProto === 'dlna' &&
            p.rel_time_secs >= 5 &&
            rememberedModeRef.current !== fallbackStageRef.current
          ) {
            const winMode = fallbackStageRef.current;
            rememberedModeRef.current = winMode;
            rememberDlnaWorkingMode(session.controlUrl, winMode, {
              infohash: session.infohash,
              isLegacyTv: session.isLegacyTv,
            });
            const scopeLbl =
              winMode !== 'direct' && !session.isLegacyTv && session.infohash
                ? `релиз ${session.infohash.slice(0, 8)}`
                : 'профиль ТВ';
            logUiAction(
              'Smart TV',
              'ok',
              'DLNA рабочий режим запомнен',
              `${session.tvName}: mode=${winMode.toUpperCase()} · ${scopeLbl} (${session.title})`
            );
          }
        }

        const elapsedSinceStage = Date.now() - stageStartedAtRef.current;
        const isSilentStopAtZero =
          tvProto === 'dlna' &&
          !stageWasPlayingRef.current &&
          !remuxLockRef.current &&
          (stUpper.includes('STOP') || stUpper === 'NO_MEDIA_PRESENT') &&
          p.rel_time_secs === 0;

        const fallbackSeekSecs = Math.max(
          0,
          Math.floor(
            lastEffectivePosRef.current >= 5
              ? lastEffectivePosRef.current
              : remuxOffsetSecsRef.current >= 5
                ? remuxOffsetSecsRef.current
                : session.autoResume && resumeTarget >= 5
                  ? resumeTarget
                  : 0
          )
        );

        if (isSilentStopAtZero && fallbackStageRef.current === 'direct' && !silentFallbackDoneRef.current) {
          if (stageSawTransRef.current || elapsedSinceStage >= 3500) {
            silentFallbackDoneRef.current = true;
            const tvCompat = getEffectiveDlnaCompat(session.controlUrl, {
              name: session.tvName,
              is_legacy_tv: session.isLegacyTv,
              is_samsung: session.isSamsung,
            });
            const codecNote = videoInfoRef.current?.summary || videoInfoRef.current?.codec || 'unknown';
            logUiAction(
              'Smart TV',
              'warn',
              'DLNA: ТВ сбросил прямое воспроизведение',
              `${session.tvName} · ${session.title} · state=${stUpper} · pos=0 · codec=${codecNote}`
            );
            if (tvCompat.remuxMode !== 'off' && tvCompat.videoMode !== 'off') {
              onToastRef.current('ТВ не поддержал формат — переключаю на H.264 (MPEG-TS)');
              logUiAction(
                'Smart TV',
                'retry',
                'DLNA автооткат direct → MPEG-TS',
                `${session.tvName}: state=${stUpper} при 00:00 (${codecNote}) · seek=${fallbackSeekSecs}s`
              );
              void applyRemuxRef.current({ seekSecs: fallbackSeekSecs, forceVideoH264: true, forceStreamMode: 'mpegts' });
              return;
            }
            if (tvCompat.streamMode !== 'mpegts' && !hlsFallbackDoneRef.current) {
              hlsFallbackDoneRef.current = true;
              onToastRef.current('ТВ не поддержал прямой поток — пробую HLS (.m3u8)');
              logUiAction(
                'Smart TV',
                'retry',
                'DLNA автооткат direct → HLS',
                `${session.tvName}: state=${stUpper} при 00:00 (${codecNote}) · seek=${fallbackSeekSecs}s`
              );
              void applyRemuxRef.current({ seekSecs: fallbackSeekSecs, forceVideoH264: true, forceStreamMode: 'hls' });
              return;
            }
          }
        } else if (isSilentStopAtZero && fallbackStageRef.current === 'mpegts' && !hlsFallbackDoneRef.current) {
          if (stageSawTransRef.current || elapsedSinceStage >= 5000) {
            const tvCompat = getEffectiveDlnaCompat(session.controlUrl, {
              name: session.tvName,
              is_legacy_tv: session.isLegacyTv,
              is_samsung: session.isSamsung,
            });
            if (tvCompat.streamMode !== 'mpegts') {
              hlsFallbackDoneRef.current = true;
              onToastRef.current('ТВ сбросил MPEG-TS — переключаю на HLS (.m3u8)');
              logUiAction(
                'Smart TV',
                'retry',
                'DLNA автооткат MPEG-TS → HLS',
                `${session.tvName}: ${session.title} · state=${stUpper} при 00:00 · seek=${fallbackSeekSecs}s`
              );
              void applyRemuxRef.current({ seekSecs: fallbackSeekSecs, forceVideoH264: true, forceStreamMode: 'hls' });
              return;
            }
          }
        }

        // Detect when the user exits media playback on the TV remote or switches to another input/app.
        const normalizeUri = (raw: string): string => {
          try {
            return decodeURIComponent(raw || '').replace(/&amp;/gi, '&').toLowerCase();
          } catch {
            return (raw || '').replace(/&amp;/gi, '&').toLowerCase();
          }
        };
        const extractPathQuery = (uri: string): string => {
          try {
            const u = new URL(uri);
            return `${u.pathname}${u.search}`;
          } catch {
            return uri;
          }
        };
        const decodedUri = normalizeUri(p.track_uri || '');
        const ownMediaNorm = normalizeUri(session.mediaUrl || '');
        const ownHash = session.infohash ? session.infohash.toLowerCase() : '';
        const isOurBridge = /\/(tv-remux|offline|stream|play|api\/hls)(\/|\?|$)/.test(decodedUri);
        const samePathQuery = Boolean(decodedUri) && extractPathQuery(decodedUri) === extractPathQuery(ownMediaNorm);
        const uriChangedOutside =
          wasPlayingRef.current &&
          Boolean(decodedUri) &&
          !isOurBridge &&
          (!ownHash || !decodedUri.includes(ownHash)) &&
          decodedUri !== ownMediaNorm &&
          !samePathQuery;
        if (
          !remoteEndedSentRef.current &&
          ((wasPlayingRef.current && stUpper === 'NO_MEDIA_PRESENT') || uriChangedOutside)
        ) {
          remoteEndedSentRef.current = true;
          const reason = uriChangedOutside
            ? 'На ТВ запущен другой источник — пульт закрыт'
            : 'Воспроизведение на ТВ завершено — пульт закрыт';
          logUiAction('Smart TV', 'ok', 'DLNA пульт завершён (ТВ)', `${session.tvName}: state=${stUpper} · uri=${p.track_uri || '-'}`);
          onRemoteEndedRef.current?.(reason);
          return;
        }

        const effectiveDur = p.duration_secs > 0 ? p.duration_secs : durSecsRef.current;
        if (
          stUpper.includes('STOP') &&
          wasPlayingRef.current &&
          effectiveDur > 60 &&
          maxPosSeenRef.current >= Math.max(effectiveDur * 0.9, effectiveDur - 35)
        ) {
          const eps = session.episodes || [];
          const curIdx = eps.findIndex((e) => e.rawIdx === session.episodeIdx);
          if (curIdx >= 0 && curIdx + 1 < eps.length) {
            setNextEpPrompt(true);
          }
        }

        if (
          rememberPosition &&
          session.autoResume &&
          !autoSeekedRef.current &&
          !remuxActiveRef.current &&
          resumeTarget >= 5 &&
          stUpper.includes('PLAY') &&
          p.rel_time_secs < 10
        ) {
          autoResumeAttemptsRef.current += 1;
          const attempt = autoResumeAttemptsRef.current;
          pollPausedUntilRef.current = Date.now() + 2200;
          try {
            await tvTransport.seek(session.controlUrl, resumeTarget, tvProto);
            autoSeekedRef.current = true;
            lastEffectivePosRef.current = resumeTarget;
            regressGuardUntilRef.current = Date.now() + 10000;
            setPosSecs(resumeTarget);
            onToastRef.current(`DLNA: продолжено с ${fmtDlnaTime(resumeTarget)}`);
            logUiAction('Smart TV', 'ok', 'DLNA автопродолжение', `${session.title} → ${fmtDlnaTime(resumeTarget)} (попытка ${attempt})`);
          } catch (err) {
            const msg = err instanceof Error ? err.message : String(err);
            const is701 = /701|Transition not available/i.test(msg);
            const isStoppedReject = /\[state=STOPPED/i.test(msg);
            if (is701 && !isStoppedReject && attempt < 4) {
              logUiAction(
                'Smart TV',
                'retry',
                `DLNA автоперемотка: повтор ${attempt}/4`,
                `${session.title}: ТВ ещё готовит перемотку (${msg})`
              );
              pollPausedUntilRef.current = Date.now() + 1800 + attempt * 900;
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
        const persistDur = p.duration_secs > 0 ? p.duration_secs : durSecsRef.current;
        if (stUpper.includes('PAUS') && minSaveAllowed) {
          persistDlnaPosition(effectivePos, persistDur, effectivePos !== lastSavedRef.current);
        } else if (minSaveAllowed) {
          persistDlnaPosition(effectivePos, persistDur, false);
        }
      } catch (err) {
        if (!alive) return;
        pollErrCountRef.current += 1;
        pollPausedUntilRef.current = Date.now() + Math.min(12000, pollErrCountRef.current * 2000);
        if (pollErrCountRef.current === 1 || pollErrCountRef.current % 5 === 0) {
          logUiAction(
            'Smart TV',
            'warn',
            'DLNA GetPositionInfo ошибка',
            `${session.title} (#${pollErrCountRef.current}): ${err instanceof Error ? err.message : String(err)}`
          );
        }
        if (pollErrCountRef.current >= 5 && !remoteEndedSentRef.current) {
          remoteEndedSentRef.current = true;
          logUiAction('Smart TV', 'warn', 'DLNA пульт закрыт (ТВ недоступен)', `${session.tvName}: ${pollErrCountRef.current} ошибок подряд`);
          onRemoteEndedRef.current?.('ТВ перестал отвечать — пульт закрыт');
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
    legacyUrlKey,
    mediaKey,
    rememberPosition,
    session.autoResume,
    session.controlUrl,
    session.episodeIdx,
    session.episodeLabel,
    session.infohash,
    session.isMovie,
    session.savedPositionSecs,
    session.title,
    sessionKey,
  ]);

  const isPaused = transportState.includes('PAUS');
  const isStopped = transportState.includes('STOP');

  const handleControl = async (action: 'play' | 'pause' | 'stop') => {
    pollPausedUntilRef.current = Date.now() + 2000;
    try {
      await tvTransport.control(session.controlUrl, action, tvProto);
      const nextSt = action === 'play' ? 'PLAYING' : action === 'pause' ? 'PAUSED_PLAYBACK' : 'STOPPED';
      setTransportState(nextSt);
      onStateChangeRef.current?.(nextSt);
      logUiAction('Smart TV', 'ok', `${tvProto.toUpperCase()} пульт: ${action}`, session.title);
      if (action === 'pause' || action === 'stop') {
        const flushPos = Math.max(0, lastEffectivePosRef.current || posSecs);
        persistDlnaPosition(flushPos, durSecsRef.current, flushPos >= 5);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (/701|Transition not available/i.test(msg)) {
        try {
          const cur = await tvTransport.getPosition(session.controlUrl, tvProto);
          const realSt = (cur.transport_state || '').toUpperCase();
          if (realSt) {
            setTransportState(realSt);
            onStateChangeRef.current?.(realSt);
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
      onToastRef.current(`DLNA ${action}: ${msg}`);
    }
  };

  const applyRemux = async (overrides?: {
    seekSecs?: number;
    audioIdx?: number;
    subIdx?: number | null;
    aspectMode?: DlnaAspectMode;
    forceVideoH264?: boolean;
    forceStreamMode?: TvStreamMode;
  }) => {
    if (remuxLockRef.current) {
      queuedRemuxRef.current = {
        ...(queuedRemuxRef.current || {}),
        ...(overrides || {}),
      };
      return;
    }
    remuxLockRef.current = true;
    const myRemuxSeq = ++remuxSeqRef.current;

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

    const tvCompat = getEffectiveDlnaCompat(session.controlUrl, {
      name: session.tvName,
      is_legacy_tv: session.isLegacyTv,
      is_samsung: session.isSamsung,
    });
    const videoMode = tvCompat.videoMode;
    const audioMode = tvCompat.audioMode;
    const encoderMode = tvCompat.encoderMode;
    const vInfo = videoInfoRef.current;
    const videoH264 =
      Boolean(overrides?.forceVideoH264) ||
      (videoMode === 'always'
        ? Boolean(vInfo?.needs_legacy_transcode)
        : videoMode === 'auto'
          ? Boolean(
              vInfo?.needs_universal_h264 ||
                (tvCompat.isLegacyTv && !tvCompat.isSamsung && vInfo?.needs_legacy_transcode)
            )
          : false);

    if (videoH264 && vInfo?.is_hdr) {
      logUiAction('Smart TV', 'ok', 'DLNA HDR10→SDR (проверка tone-mapping)', `${session.title}: ${vInfo.codec} ${vInfo.width}x${vInfo.height}`);
    }

    if (sIdx !== null && isImageSubCodec(sCodecHint) && !isDvbSubCodec(sCodecHint)) {
      onToastRef.current(`Субтитры #${sIdx + 1} (${sCodecHint?.split(' ')[0]}) — графические; DLNA на ТВ их не подгрузит как SRT`);
    } else if (sIdx !== null && !tvCompat.isSamsung && !isDvbSubCodec(sCodecHint)) {
      onToastRef.current(`Внешние SRT-субтитры (CaptionInfoEx) работают только на Samsung; на ${session.tvName} субтитры скрыты`);
    }

    setBusyRemux(true);
    pollPausedUntilRef.current = Date.now() + 3400;
    pollSeqRef.current += 1;
    const effectiveReqStreamMode: TvStreamMode =
      overrides?.forceStreamMode ?? session.streamMode ?? tvCompat.effectiveStreamMode;
    try {
      const prevHls = hlsSessionIdRef.current;
      const recastRes = await tvTransport.recast({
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
        isSamsung: tvCompat.isSamsung,
        isHdr: Boolean(vInfo?.is_hdr),
        protocol: tvProto,
        streamMode: effectiveReqStreamMode,
      });
      if (prevHls && prevHls !== recastRes.hlsSessionId) {
        void tvTransport.stopHls(prevHls);
      }
      hlsSessionIdRef.current = recastRes.hlsSessionId;
      if (myRemuxSeq !== remuxSeqRef.current) return;
      const nextStage: 'mpegts' | 'hls' =
        recastRes.hlsSessionId || effectiveReqStreamMode === 'hls' ? 'hls' : 'mpegts';
      fallbackStageRef.current = nextStage;
      setStreamMode(nextStage);
      if (recastRes.detail) {
        setCastDetail(recastRes.detail);
      }
      stageStartedAtRef.current = Date.now();
      stageSawTransRef.current = false;
      stageWasPlayingRef.current = false;
      rememberedModeRef.current = null;
      remuxActiveRef.current = true;
      remuxOffsetSecsRef.current = ss;
      lastEffectivePosRef.current = ss;
      regressGuardUntilRef.current = Date.now() + 10000;
      setRemuxActive(true);
      setPosSecs(ss);
      setTransportState('PLAYING');
      onStateChangeRef.current?.('PLAYING');
      pollPausedUntilRef.current = Date.now() + 2600;
      if (ss >= 5) {
        persistDlnaPosition(ss, durSecsRef.current, true);
      }
      onToastRef.current(
        `ТВ обновлён (${nextStage === 'hls' ? 'HLS · ' : ''}${fmtDlnaTime(ss)} · звук #${aIdx + 1}${videoH264 ? ' · H.264 1080p' : ''}${sIdx !== null ? ` · субт #${sIdx + 1}` : ''}${asp !== 'fit' ? ` · ${asp}` : ''})`
      );
    } catch (err) {
      onToastRef.current(`Ошибка remux на ТВ: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      remuxLockRef.current = false;
      setBusyRemux(false);
      const pending = queuedRemuxRef.current;
      queuedRemuxRef.current = null;
      if (pending) {
        void applyRemux(pending);
      }
    }
  };
  applyRemuxRef.current = applyRemux;

  const handleSeek = async (targetRaw: number) => {
    const target = Math.max(0, Math.floor(targetRaw));
    const prevEffective = lastEffectivePosRef.current;
    const seq = ++seekSeqRef.current;
    setSeeking(null);
    setPosSecs(target);
    lastEffectivePosRef.current = target;
    // Guard against stale pre-seek echoes only for forward seeks; backward seeks must accept lower positions immediately.
    regressGuardUntilRef.current = target >= prevEffective ? Date.now() + 10000 : 0;
    pollPausedUntilRef.current = Date.now() + 2800;
    pollSeqRef.current += 1;

    // MPEG-TS remux stream has DLNA.ORG_OP=00, so native Seek always returns 701.
    if (remuxActiveRef.current) {
      void applyRemux({ seekSecs: target });
      return;
    }

    try {
      await tvTransport.seek(session.controlUrl, target, tvProto);
      if (seq !== seekSeqRef.current) return;
      persistDlnaPosition(target, durSecsRef.current, true);
    } catch (err) {
      if (seq !== seekSeqRef.current) return;
      const msg = err instanceof Error ? err.message : String(err);
      const is701 = /701|Transition not available/i.test(msg);
      const isSteadyReject = /\[state=(PLAYING|PAUSED|STOPPED)/i.test(msg);
      const remuxAllowed =
        getEffectiveDlnaCompat(session.controlUrl, {
          name: session.tvName,
          is_legacy_tv: session.isLegacyTv,
          is_samsung: session.isSamsung,
        }).remuxMode !== 'off';

      if (is701 && !isSteadyReject) {
        // TV is still TRANSITIONING from a previous scrub — wait briefly instead of corrupting a direct stream into remux.
        await new Promise((r) => window.setTimeout(r, 850));
        if (seq !== seekSeqRef.current) return;
        try {
          await tvTransport.seek(session.controlUrl, target, tvProto);
          if (seq !== seekSeqRef.current) return;
          persistDlnaPosition(target, durSecsRef.current, true);
          return;
        } catch (err2) {
          if (seq !== seekSeqRef.current) return;
          const msg2 = err2 instanceof Error ? err2.message : String(err2);
          const steady2 = /\[state=(PLAYING|PAUSED|STOPPED)/i.test(msg2);
          if (!steady2) {
            onToastRef.current(`ТВ ещё буферизует, повторите перемотку (${fmtDlnaTime(target)})`);
            logUiAction('Smart TV', 'warn', 'DLNA Seek: ТВ ещё в TRANSITIONING', `${session.title}: ${msg2}`);
            return;
          }
          if (!remuxAllowed) {
            onToastRef.current(`Перемотка ТВ недоступна (${msg2})`);
            return;
          }
          onToastRef.current(`Перемотка ТВ недоступна напрямую — пробую через remux (${fmtDlnaTime(target)})`);
          logUiAction('Smart TV', 'warn', 'DLNA Seek fallback to remux', `${session.title}: ${msg2}`);
          void applyRemux({ seekSecs: target });
          return;
        }
      }

      if (!remuxAllowed) {
        onToastRef.current(`Перемотка ТВ недоступна (${msg})`);
        logUiAction('Smart TV', 'warn', 'DLNA Seek ошибка (remux выключен)', `${session.title}: ${msg}`);
        return;
      }
      onToastRef.current(`Перемотка ТВ недоступна напрямую — пробую через remux (${fmtDlnaTime(target)})`);
      logUiAction('Smart TV', 'warn', 'DLNA Seek fallback to remux', `${session.title}: ${msg}`);
      void applyRemux({ seekSecs: target });
    }
  };

  const handleArcVolumeWarning = (reason: string) => {
    const hint = 'ТВ, похоже, выводит звук через HDMI-ARC / саундбар — громкость регулируется пультом ресивера';
    setVolWarning(hint);
    if (!volWarnShownRef.current) {
      volWarnShownRef.current = true;
      onToastRef.current(hint);
    }
    logUiAction('Smart TV', 'warn', 'DLNA громкость не изменилась (HDMI-ARC?)', `${session.tvName}: ${reason}`);
  };

  const handleToggleMute = async () => {
    const prev = muted;
    const next = !prev;
    setMuted(next);
    try {
      await tvTransport.setMute(session.controlUrl, session.renderingControlUrl, next, tvProto);
      await new Promise((r) => window.setTimeout(r, 420));
      const actual = await tvTransport.getVolume(session.controlUrl, session.renderingControlUrl, tvProto);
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
    const now = Date.now();
    if (lastSetVolRef.current && lastSetVolRef.current.val === clamped && now - lastSetVolRef.current.at < 250) {
      return;
    }
    lastSetVolRef.current = { val: clamped, at: now };
    setVolume(clamped);
    try {
      await tvTransport.setVolume(session.controlUrl, session.renderingControlUrl, clamped, tvProto);
      await new Promise((r) => window.setTimeout(r, 420));
      const actual = await tvTransport.getVolume(session.controlUrl, session.renderingControlUrl, tvProto);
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

  const modeBadgeLabel = streamMode === 'hls' ? 'HLS' : streamMode === 'mpegts' ? 'MPEG-TS' : 'Direct';
  const srcPath = (session.fileName || session.mediaUrl || '').split('?')[0];
  const extMatch = srcPath.match(/\.([a-z0-9]{2,5})$/i);
  const extUpper = extMatch ? extMatch[1].toUpperCase() : '';
  const encMatch = castDetail.match(/video=([a-z0-9_+-]+)/i);
  const rawEnc = encMatch?.[1]?.toLowerCase() || '';
  const encShort =
    rawEnc.includes('nvenc')
      ? 'NVENC'
      : rawEnc.includes('qsv')
        ? 'QSV'
        : rawEnc.includes('amf')
          ? 'AMF'
          : rawEnc.includes('libx264')
            ? 'x264'
            : rawEnc === 'copy'
              ? 'copy'
              : '';
  const videoCodecShort = videoInfo?.codec ? videoInfo.codec.toUpperCase() : '';
  const resShort = videoInfo?.height ? `${videoInfo.height}p` : '';
  const formatSubParts =
    streamMode === 'direct'
      ? [extUpper, videoCodecShort, resShort].filter(Boolean)
      : [encShort || 'ffmpeg', resShort].filter(Boolean);
  const formatBadgeText =
    formatSubParts.length > 0 ? `${modeBadgeLabel} · ${formatSubParts.join(' ')}` : modeBadgeLabel;
  const formatBadgeTitle = [
    `Режим потока: ${modeBadgeLabel}`,
    extUpper ? `Контейнер: ${extUpper}` : '',
    videoInfo?.summary ? `Видео: ${videoInfo.summary}` : '',
    castDetail ? `Детали: ${castDetail}` : '',
  ]
    .filter(Boolean)
    .join('\n');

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
    streamMode,
    formatBadgeText,
    formatBadgeTitle,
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

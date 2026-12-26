import React, { useEffect, useRef, useState } from 'react';
import {
  parityBridge,
  saveDlnaPosition,
  getSavedDlnaPosition,
  type DlnaAspectMode,
  type DlnaRemoteSession,
} from '../../api/parityBridge';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

interface DlnaRemoteBarProps {
  session: DlnaRemoteSession;
  onClose: () => void;
  onToast: (msg: string) => void;
}

interface TrackOpt {
  index: number;
  label: string;
}

function fmtTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h > 0
    ? `${h}:${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`
    : `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
}

export const DlnaRemoteBar: React.FC<DlnaRemoteBarProps> = ({ session, onClose, onToast }) => {
  const [posSecs, setPosSecs] = useState(0);
  const [durSecs, setDurSecs] = useState(0);
  const [transportState, setTransportState] = useState('PLAYING');
  const [seeking, setSeeking] = useState<number | null>(null);
  const [volSupported, setVolSupported] = useState(false);
  const [volume, setVolume] = useState(50);
  const [muted, setMuted] = useState(false);
  const [audioTracks, setAudioTracks] = useState<TrackOpt[]>([]);
  const [subTracks, setSubTracks] = useState<TrackOpt[]>([]);
  const [selectedAudio, setSelectedAudio] = useState(0);
  const [selectedSub, setSelectedSub] = useState<number | null>(null);
  const [aspectMode, setAspectMode] = useState<DlnaAspectMode>('fit');
  const [busyRemux, setBusyRemux] = useState(false);
  const [resumePromptSec, setResumePromptSec] = useState<number | null>(null);
  const lastSavedRef = useRef(0);
  const autoSeekedRef = useRef(false);
  const pollErrCountRef = useRef(0);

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
    const saved = getSavedDlnaPosition(mediaKey);
    const dbSaved = session.savedPositionSecs && session.savedPositionSecs >= 15 ? session.savedPositionSecs : 0;
    const candidate = dbSaved || (saved && saved.positionSecs >= 15 ? saved.positionSecs : 0);
    if (candidate >= 15 && !session.autoResume) {
      setResumePromptSec(candidate);
    } else {
      setResumePromptSec(null);
    }

    let cancelled = false;
    void parityBridge
      .tvProbeAudioTracks(session.mediaUrl)
      .then((res) => {
        if (cancelled || !res.ffmpeg_found) return;
        const aList = (res.tracks || []).map((t) => ({
          index: t.index,
          label: `#${t.index + 1} ${t.lang} (${t.codec.split(' ')[0]})`,
        }));
        setAudioTracks(aList);
        const sList = (res.subtitles || []).map((s) => ({
          index: s.index,
          label: `#${s.index + 1} ${s.lang} (${s.codec.split(' ')[0]})`,
        }));
        setSubTracks(sList);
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
        if (stUpper) setTransportState(stUpper);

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
              onToast(`DLNA: продолжено с ${fmtTime(resumeTarget)}`);
              logUiAction('Smart TV', 'ok', 'DLNA автопродолжение', `${session.title} → ${fmtTime(resumeTarget)}`);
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
    const id = window.setInterval(() => {
      void poll();
    }, 3000);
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
      setTransportState(action === 'play' ? 'PLAYING' : action === 'pause' ? 'PAUSED_PLAYBACK' : 'STOPPED');
      logUiAction('Smart TV', 'ok', `DLNA пульт: ${action}`, session.title);
      if (action === 'pause' || action === 'stop') {
        persistDlnaPosition(posSecs, durSecs, posSecs >= 5);
      }
    } catch (err) {
      onToast(`DLNA ${action}: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const handleSeek = async (target: number) => {
    setSeeking(null);
    setPosSecs(target);
    try {
      await parityBridge.dlnaSeek(session.controlUrl, target);
      persistDlnaPosition(target, durSecs, true);
    } catch (err) {
      // Fallback to ffmpeg remux seek if TV rejects REL_TIME Seek
      onToast(`Перемотка ТВ недоступна напрямую — пробую через remux (${fmtTime(target)})`);
      void applyRemux({ seekSecs: target });
      logUiAction('Smart TV', 'warn', 'DLNA Seek fallback to remux', `${session.title}: ${err instanceof Error ? err.message : String(err)}`);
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
      onToast(`ТВ обновлён (${fmtTime(ss)} · звук #${aIdx + 1}${sIdx !== null ? ` · субт #${sIdx + 1}` : ''}${asp !== 'fit' ? ` · ${asp}` : ''})`);
    } catch (err) {
      onToast(`Ошибка remux на ТВ: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyRemux(false);
    }
  };

  const curPos = seeking ?? posSecs;
  const sliderMax = durSecs > 0 ? durSecs : Math.max(curPos + 60, 600);

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: 4,
        padding: '6px 10px',
        background: 'var(--bg-elevated)',
        borderTop: '1px solid rgba(var(--accent-rgb), 0.35)',
        flexShrink: 0,
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 5,
            fontSize: 11,
            fontWeight: 600,
            color: 'var(--accent)',
            whiteSpace: 'nowrap',
          }}
          title={`DLNA пульт: ${session.tvName}`}
        >
          <ArgusIcon name="cast" size={13} />
          ТВ: {session.tvName}
        </span>

        <span
          style={{
            fontSize: 11.4,
            fontWeight: 500,
            color: 'var(--text)',
            maxWidth: 'min(240px, calc(100vw - 180px))',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
          title={session.title}
        >
          {session.title}
        </span>

        {resumePromptSec !== null && posSecs < 10 && (
          <button
            type="button"
            className="argus-btn xs accent"
            onClick={() => {
              const target = resumePromptSec;
              setResumePromptSec(null);
              void handleSeek(target);
            }}
            title="Продолжить с сохранённого места"
          >
            С {fmtTime(resumePromptSec)}
          </button>
        )}

        <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
          <button
            type="button"
            className="argus-btn xs"
            disabled={busyRemux}
            onClick={() => void handleSeek(Math.max(0, curPos - 30))}
            title="Назад 30 сек"
          >
            -30с
          </button>
          <button
            type="button"
            className="argus-btn xs primary"
            disabled={busyRemux}
            onClick={() => void handleControl(isPaused || isStopped ? 'play' : 'pause')}
            title={isPaused || isStopped ? 'Продолжить на ТВ' : 'Пауза на ТВ'}
          >
            <ArgusIcon name={isPaused || isStopped ? 'play' : 'pause'} size={11} />
          </button>
          <button
            type="button"
            className="argus-btn xs"
            disabled={busyRemux}
            onClick={() => void handleControl('stop')}
            title="Стоп на ТВ"
          >
            <ArgusIcon name="square" size={10} />
          </button>
          <button
            type="button"
            className="argus-btn xs"
            disabled={busyRemux}
            onClick={() => void handleSeek(curPos + 30)}
            title="Вперёд 30 сек"
          >
            +30с
          </button>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: '1 1 160px', minWidth: 120 }}>
          <span className="mono tnum" style={{ fontSize: 10.5, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
            {fmtTime(curPos)}
          </span>
          <input
            type="range"
            min={0}
            max={sliderMax}
            value={Math.min(curPos, sliderMax)}
            onChange={(e) => setSeeking(Number(e.target.value))}
            onMouseUp={(e) => void handleSeek(Number((e.target as HTMLInputElement).value))}
            onTouchEnd={(e) => void handleSeek(Number((e.target as HTMLInputElement).value))}
            style={{ flex: 1, minWidth: 60, accentColor: 'var(--accent)' }}
            aria-label="Позиция на телевизоре"
          />
          <span className="mono tnum" style={{ fontSize: 10.5, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
            {durSecs > 0 ? fmtTime(durSecs) : '--:--'}
          </span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <select
            className="argus-inp"
            style={{ height: 22, fontSize: 10.5, padding: '0 4px', maxWidth: 130 }}
            value={selectedAudio}
            disabled={busyRemux}
            onChange={(e) => {
              const idx = Number(e.target.value);
              setSelectedAudio(idx);
              void applyRemux({ audioIdx: idx });
            }}
            title="Аудиодорожка (через ffmpeg remux)"
            aria-label="Аудиодорожка ТВ"
          >
            {audioTracks.length > 0 ? (
              audioTracks.map((t) => (
                <option key={t.index} value={t.index}>
                  Звук: {t.label}
                </option>
              ))
            ) : (
              <>
                <option value={0}>Звук: #1</option>
                <option value={1}>Звук: #2</option>
                <option value={2}>Звук: #3</option>
              </>
            )}
          </select>

          <select
            className="argus-inp"
            style={{ height: 22, fontSize: 10.5, padding: '0 4px', maxWidth: 120 }}
            value={selectedSub === null ? 'off' : String(selectedSub)}
            disabled={busyRemux}
            onChange={(e) => {
              const val = e.target.value === 'off' ? null : Number(e.target.value);
              setSelectedSub(val);
              void applyRemux({ subIdx: val });
            }}
            title="Субтитры (через ffmpeg remux)"
            aria-label="Субтитры ТВ"
          >
            <option value="off">Субт: Выкл</option>
            {subTracks.length > 0 ? (
              subTracks.map((s) => (
                <option key={s.index} value={s.index}>
                  Субт: {s.label}
                </option>
              ))
            ) : (
              <>
                <option value="0">Субт: #1</option>
                <option value="1">Субт: #2</option>
              </>
            )}
          </select>

          <select
            className="argus-inp"
            style={{ height: 22, fontSize: 10.5, padding: '0 4px', maxWidth: 112 }}
            value={aspectMode}
            disabled={busyRemux}
            onChange={(e) => {
              const asp = e.target.value as DlnaAspectMode;
              setAspectMode(asp);
              void applyRemux({ aspectMode: asp });
            }}
            title="Соотношение / размер экрана (через ffmpeg)"
            aria-label="Размер экрана ТВ"
          >
            <option value="fit">Экран: Авто</option>
            <option value="16:9">Экран: 16:9</option>
            <option value="crop_16_9">Экран: Заполнить</option>
            <option value="4:3">Экран: 4:3</option>
          </select>

          {volSupported && (
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
              <button
                type="button"
                className="btn-icon"
                style={{ width: 20, height: 20 }}
                onClick={async () => {
                  const next = !muted;
                  setMuted(next);
                  try {
                    await parityBridge.dlnaSetMute(session.renderingControlUrl, next);
                  } catch {
                    // ignore
                  }
                }}
                title={muted ? 'Включить звук ТВ' : 'Выключить звук ТВ'}
              >
                <ArgusIcon name={muted ? 'volume-x' : 'volume'} size={12} />
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={muted ? 0 : volume}
                onChange={(e) => setVolume(Number(e.target.value))}
                onMouseUp={(e) =>
                  void parityBridge
                    .dlnaSetVolume(session.renderingControlUrl, Number((e.target as HTMLInputElement).value))
                    .catch(() => undefined)
                }
                style={{ width: 52, accentColor: 'var(--accent)' }}
                aria-label="Громкость ТВ"
              />
            </div>
          )}

          <button
            type="button"
            className="btn-icon"
            style={{ width: 22, height: 22 }}
            onClick={onClose}
            title="Скрыть пульт DLNA"
          >
            <ArgusIcon name="x" size={12} />
          </button>
        </div>
      </div>
    </div>
  );
};

import React from 'react';
import { type DlnaAspectMode, type DlnaRemoteSession } from '../../api/parityBridge';
import { fmtDlnaTime, useDlnaRemote } from '../../hooks/useDlnaRemote';
import { ArgusIcon } from '../ArgusIcon';

interface DlnaRemoteBarProps {
  session: DlnaRemoteSession;
  variant?: 'default' | 'lite';
  onClose: () => void;
  onToast: (msg: string) => void;
  onSwitchEpisode?: (rawIdx: number, label: string) => void | Promise<void>;
  onLoadEpisodes?: () => Promise<void> | void;
  onStateChange?: (state: string) => void;
  onRemoteEnded?: (reason: string) => void;
}

function shortEpFileLabel(fileName: string | undefined, fallback: string, shortLabel: string): string {
  const base = (fileName || fallback || '').split(/[\\/]/).pop() || fallback;
  const trimmed = base.replace(/\.(mkv|mp4|avi|mov|m4v|webm|ts|m2ts|wmv|mpg|mpeg)$/i, '');
  const compact = trimmed.length > 36 ? `${trimmed.slice(0, 35)}…` : trimmed;
  return compact && compact !== shortLabel ? `${shortLabel} — ${compact}` : shortLabel || fallback;
}

export const DlnaRemoteBar: React.FC<DlnaRemoteBarProps> = ({
  session,
  variant = 'default',
  onClose,
  onToast,
  onSwitchEpisode,
  onLoadEpisodes,
  onStateChange,
  onRemoteEnded,
}) => {
  const remote = useDlnaRemote(session, onToast, onStateChange, onRemoteEnded);
  const [epLoading, setEpLoading] = React.useState(false);
  const autoLoadedKeyRef = React.useRef('');
  const lastSeekCommitRef = React.useRef<{ at: number; val: number }>({ at: 0, val: -1 });
  const seekTimerRef = React.useRef<number | null>(null);
  React.useEffect(() => {
    return () => {
      if (seekTimerRef.current !== null) {
        window.clearTimeout(seekTimerRef.current);
      }
    };
  }, []);
  const commitSeek = React.useCallback(
    (rawVal: number) => {
      const val = Math.max(0, Math.floor(rawVal));
      const now = Date.now();
      if (now - lastSeekCommitRef.current.at < 160 && lastSeekCommitRef.current.val === val) {
        return;
      }
      if (seekTimerRef.current !== null) {
        window.clearTimeout(seekTimerRef.current);
      }
      // Coalesce rapid slider scrubs / +-30s clicks into one SOAP Seek so older TVs don't return 701/429.
      seekTimerRef.current = window.setTimeout(() => {
        seekTimerRef.current = null;
        lastSeekCommitRef.current = { at: Date.now(), val };
        void remote.handleSeek(val);
      }, 220);
    },
    [remote]
  );
  const showEpArrows = remote.episodes.length > 1 && Boolean(onSwitchEpisode);
  const showEpSelect = Boolean(onSwitchEpisode);
  const epPickerDisabled = remote.busyRemux || !onSwitchEpisode;
  const sessionKey = session.targetKey || session.infohash || session.mediaUrl || '';
  const curRawIdx = session.episodeIdx || remote.episodes[0]?.rawIdx || 1;

  const triggerLoadEpisodes = React.useCallback(
    (force = false) => {
      if (!onLoadEpisodes || epLoading) return;
      if (!force && remote.episodes.length > 1) return;
      setEpLoading(true);
      Promise.resolve(onLoadEpisodes())
        .catch(() => undefined)
        .finally(() => setEpLoading(false));
    },
    [epLoading, onLoadEpisodes, remote.episodes.length]
  );

  // Auto-load episode list from MatriX once per cast session if empty
  React.useEffect(() => {
    if (!sessionKey || autoLoadedKeyRef.current === sessionKey) return;
    if (remote.episodes.length === 0 && onLoadEpisodes) {
      autoLoadedKeyRef.current = sessionKey;
      setEpLoading(true);
      Promise.resolve(onLoadEpisodes())
        .catch(() => undefined)
        .finally(() => setEpLoading(false));
    }
  }, [onLoadEpisodes, remote.episodes.length, sessionKey]);

  const handleEpisodeChange = (val: string) => {
    if (!onSwitchEpisode) return;
    if (val === '__reload__') {
      triggerLoadEpisodes(true);
      return;
    }
    const idx = Number(val);
    if (!Number.isFinite(idx) || idx < 1) return;
    const ep = remote.episodes.find((e) => e.rawIdx === idx);
    const epLabel = ep?.shortLabel || ep?.label || `С${idx}`;
    void onSwitchEpisode(idx, epLabel);
  };

  const renderEpSelect = (className: string, style?: React.CSSProperties) => (
    <select
      className={className}
      style={style}
      value={remote.episodes.length > 0 ? String(curRawIdx) : ''}
      disabled={epPickerDisabled}
      onFocus={() => triggerLoadEpisodes(false)}
      onPointerDown={() => {
        if (remote.episodes.length <= 1) triggerLoadEpisodes(false);
      }}
      onChange={(e) => handleEpisodeChange(e.target.value)}
      title="Выбрать серию / файл для воспроизведения на ТВ"
      aria-label="Серии на ТВ"
    >
      {remote.episodes.length === 0 ? (
        <option value="">
          {epLoading ? 'Серии: загрузка…' : 'Серии: нет списка'}
        </option>
      ) : (
        remote.episodes.map((ep, i) => {
          const epLabel = ep.shortLabel || ep.label || `С${i + 1}`;
          return (
            <option key={`${ep.rawIdx}-${i}`} value={ep.rawIdx}>
              {shortEpFileLabel(ep.fileName, ep.label, epLabel)}
            </option>
          );
        })
      )}
      {onLoadEpisodes && (
        <option value="__reload__">
          {epLoading ? '↻ Обновление…' : '↻ Обновить из MatriX'}
        </option>
      )}
    </select>
  );

  const badgePalette =
    remote.streamMode === 'hls'
      ? { bg: 'rgba(245, 158, 11, 0.14)', border: 'rgba(245, 158, 11, 0.38)', color: 'var(--amber)' }
      : remote.streamMode === 'mpegts'
        ? { bg: 'rgba(var(--accent-rgb), 0.14)', border: 'rgba(var(--accent-rgb), 0.42)', color: 'var(--accent)' }
        : { bg: 'rgba(52, 211, 153, 0.12)', border: 'rgba(52, 211, 153, 0.35)', color: 'var(--emerald)' };

  const formatBadgeEl = (
    <span
      className="mono"
      title={remote.formatBadgeTitle}
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        height: 19,
        padding: '0 6px',
        borderRadius: 999,
        fontSize: 9.8,
        fontWeight: 600,
        letterSpacing: '0.01em',
        background: badgePalette.bg,
        border: `1px solid ${badgePalette.border}`,
        color: badgePalette.color,
        whiteSpace: 'nowrap',
        flexShrink: 0,
      }}
    >
      {remote.formatBadgeText}
    </span>
  );

  if (variant === 'lite') {
    return (
      <section className="lite-dlna-remote" role="region" aria-label="Пульт телевизора">
        <div className="lite-dlna-top">
          <div className="lite-dlna-head">
            <span className="lite-dlna-tv-badge">
              <ArgusIcon name="cast" size={16} />
              <span>ТВ: {session.tvName}</span>
            </span>
            {formatBadgeEl}
            <strong className="lite-dlna-title" title={session.title}>{session.title}</strong>
            {remote.resumePromptSec !== null && remote.posSecs < 10 && (
              <button type="button" className="lite-chip active" onClick={remote.handleAcceptResume} title="Продолжить с сохранённого места">
                С {fmtDlnaTime(remote.resumePromptSec)}
              </button>
            )}
            {remote.nextEpPrompt && remote.nextEp && onSwitchEpisode && (
              <button
                type="button"
                className="lite-chip active"
                onClick={() => void onSwitchEpisode(remote.nextEp!.rawIdx, remote.nextEp!.shortLabel || remote.nextEp!.label)}
                title={`Включить следующую: ${remote.nextEp.label}`}
              >
                След. серия →
              </button>
            )}
          </div>
          <button type="button" className="lite-btn lite-btn-icon lite-btn-sm" onClick={onClose} title="Скрыть пульт телевизора" aria-label="Скрыть пульт телевизора">
            <ArgusIcon name="x" size={17} />
          </button>
        </div>

        <div className="lite-dlna-controls">
          {showEpSelect && (
            <div className="lite-dlna-selects" style={{ gap: 4 }}>
              {showEpArrows && (
                <button
                  type="button"
                  className="lite-btn lite-btn-dl lite-btn-sm"
                  disabled={epPickerDisabled || !remote.prevEp}
                  onClick={() => remote.prevEp && void onSwitchEpisode?.(remote.prevEp.rawIdx, remote.prevEp.shortLabel || remote.prevEp.label)}
                  title="Предыдущая серия"
                  aria-label="Предыдущая серия"
                >
                  ‹
                </button>
              )}
              {renderEpSelect('lite-dlna-select', { maxWidth: 'min(260px, calc(100vw - 120px))' })}
              {showEpArrows && (
                <button
                  type="button"
                  className="lite-btn lite-btn-dl lite-btn-sm"
                  disabled={epPickerDisabled || !remote.nextEp}
                  onClick={() => remote.nextEp && void onSwitchEpisode?.(remote.nextEp.rawIdx, remote.nextEp.shortLabel || remote.nextEp.label)}
                  title="Следующая серия"
                  aria-label="Следующая серия"
                >
                  ›
                </button>
              )}
            </div>
          )}
          <div className="lite-dlna-transport">
            <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" disabled={remote.busyRemux} onClick={() => commitSeek(Math.max(0, remote.curPos - 30))} title="Назад 30 секунд">
              <span>−30с</span>
            </button>
            <button type="button" className="lite-btn lite-btn-play lite-btn-sm" disabled={remote.busyRemux} onClick={() => void remote.handleControl(remote.isPaused || remote.isStopped ? 'play' : 'pause')} title={remote.isPaused || remote.isStopped ? 'Продолжить на ТВ' : 'Пауза на ТВ'}>
              <ArgusIcon name={remote.isPaused || remote.isStopped ? 'play' : 'pause'} size={15} />
              <span>{remote.isPaused || remote.isStopped ? 'Пуск' : 'Пауза'}</span>
            </button>
            <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" disabled={remote.busyRemux} onClick={() => void remote.handleControl('stop')} title="Остановить на ТВ">
              <ArgusIcon name="square" size={13} />
              <span>Стоп</span>
            </button>
            <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" disabled={remote.busyRemux} onClick={() => commitSeek(remote.curPos + 30)} title="Вперёд 30 секунд">
              <span>+30с</span>
            </button>
          </div>

          <div className="lite-dlna-seek">
            <span className="lite-dlna-time">{fmtDlnaTime(remote.curPos)}</span>
            <input
              type="range"
              min={0}
              max={remote.sliderMax}
              value={Math.min(remote.curPos, remote.sliderMax)}
              onChange={(e) => remote.setSeeking(Number(e.target.value))}
              onMouseUp={(e) => commitSeek(Number((e.target as HTMLInputElement).value))}
              onTouchEnd={(e) => commitSeek(Number((e.target as HTMLInputElement).value))}
              onKeyUp={(e) => {
                if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'].includes(e.key)) {
                  commitSeek(Number((e.target as HTMLInputElement).value));
                }
              }}
              aria-label="Позиция на телевизоре"
            />
            <span className="lite-dlna-time muted">{remote.durSecs > 0 ? fmtDlnaTime(remote.durSecs) : '--:--'}</span>
          </div>

          <div className="lite-dlna-selects">
            <select className="lite-dlna-select" value={remote.selectedAudio} disabled={remote.busyRemux} onChange={(e) => remote.handleSelectAudio(Number(e.target.value))} title="Смена дорожки по DLNA перезапускает поток с текущей секунды (на пульте ТВ Samsung меняется мгновенно)" aria-label="Звуковая дорожка ТВ">
              {remote.audioTracks.length > 0 ? remote.audioTracks.map((t) => <option key={t.index} value={t.index}>Звук: {t.label}</option>) : (
                <>
                  <option value={0}>Звук: #1</option>
                  <option value={1}>Звук: #2</option>
                  <option value={2}>Звук: #3</option>
                </>
              )}
            </select>
            <select className="lite-dlna-select" value={remote.selectedSub === null ? 'off' : String(remote.selectedSub)} disabled={remote.busyRemux} onChange={(e) => remote.handleSelectSub(e.target.value === 'off' ? null : Number(e.target.value))} title="Текстовые субтитры (SRT/ASS) передаются как внешний SRT (CaptionInfoEx); при «Выкл» поток идёт с -sn" aria-label="Субтитры ТВ">
              <option value="off">Субтитры: Выкл</option>
              {remote.subTracks.length > 0 ? remote.subTracks.map((s) => <option key={s.index} value={s.index}>Субтитры: {s.label}</option>) : (
                <>
                  <option value="0">Субтитры: #1</option>
                  <option value="1">Субтитры: #2</option>
                </>
              )}
            </select>
            <select className="lite-dlna-select" value={remote.aspectMode} disabled={remote.busyRemux} onChange={(e) => remote.handleSelectAspect(e.target.value as DlnaAspectMode)} aria-label="Размер экрана ТВ">
              <option value="fit">Экран: Авто</option>
              <option value="16:9">Экран: 16:9</option>
              <option value="crop_16_9">Экран: Заполнить</option>
              <option value="4:3">Экран: 4:3</option>
            </select>
            {remote.volSupported && (
              <div className="lite-dlna-vol" title={remote.volWarning || 'Громкость ТВ (при HDMI-ARC/саундбаре может не работать)'}>
                <button type="button" className="lite-btn lite-btn-icon lite-btn-sm" onClick={() => void remote.handleToggleMute()} aria-label={remote.muted ? 'Включить звук ТВ' : 'Выключить звук ТВ'}>
                  <ArgusIcon name={remote.muted ? 'volume-x' : 'volume'} size={15} />
                </button>
                <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" onClick={() => void remote.handleCommitVolume(remote.volume - 10)} aria-label="Сделать тише">−</button>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={remote.muted ? 0 : remote.volume}
                  onChange={(e) => remote.setVolume(Number(e.target.value))}
                  onPointerUp={(e) => void remote.handleCommitVolume(Number((e.target as HTMLInputElement).value))}
                  aria-label="Громкость ТВ"
                />
                <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" onClick={() => void remote.handleCommitVolume(remote.volume + 10)} aria-label="Сделать громче">+</button>
                {remote.volWarning && <span style={{ fontSize: 10, color: 'var(--amber)' }}>ARC</span>}
              </div>
            )}
          </div>
        </div>
      </section>
    );
  }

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

        {formatBadgeEl}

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

        {remote.resumePromptSec !== null && remote.posSecs < 10 && (
          <button
            type="button"
            className="argus-btn xs accent"
            onClick={remote.handleAcceptResume}
            title="Продолжить с сохранённого места"
          >
            С {fmtDlnaTime(remote.resumePromptSec)}
          </button>
        )}

        {remote.nextEpPrompt && remote.nextEp && onSwitchEpisode && (
          <button
            type="button"
            className="argus-btn xs accent"
            onClick={() => void onSwitchEpisode(remote.nextEp!.rawIdx, remote.nextEp!.shortLabel || remote.nextEp!.label)}
            title={`Включить следующую: ${remote.nextEp.label}`}
          >
            След. серия →
          </button>
        )}

        <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
          <button
            type="button"
            className="argus-btn xs"
            disabled={remote.busyRemux}
            onClick={() => commitSeek(Math.max(0, remote.curPos - 30))}
            title="Назад 30 сек"
          >
            -30с
          </button>
          <button
            type="button"
            className="argus-btn xs primary"
            disabled={remote.busyRemux}
            onClick={() => void remote.handleControl(remote.isPaused || remote.isStopped ? 'play' : 'pause')}
            title={remote.isPaused || remote.isStopped ? 'Продолжить на ТВ' : 'Пауза на ТВ'}
          >
            <ArgusIcon name={remote.isPaused || remote.isStopped ? 'play' : 'pause'} size={11} />
          </button>
          <button
            type="button"
            className="argus-btn xs"
            disabled={remote.busyRemux}
            onClick={() => void remote.handleControl('stop')}
            title="Стоп на ТВ"
          >
            <ArgusIcon name="square" size={10} />
          </button>
          <button
            type="button"
            className="argus-btn xs"
            disabled={remote.busyRemux}
            onClick={() => commitSeek(remote.curPos + 30)}
            title="Вперёд 30 сек"
          >
            +30с
          </button>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: '1 1 160px', minWidth: 120 }}>
          <span className="mono tnum" style={{ fontSize: 10.5, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
            {fmtDlnaTime(remote.curPos)}
          </span>
          <input
            type="range"
            min={0}
            max={remote.sliderMax}
            value={Math.min(remote.curPos, remote.sliderMax)}
            onChange={(e) => remote.setSeeking(Number(e.target.value))}
            onMouseUp={(e) => commitSeek(Number((e.target as HTMLInputElement).value))}
            onTouchEnd={(e) => commitSeek(Number((e.target as HTMLInputElement).value))}
            onKeyUp={(e) => {
              if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'].includes(e.key)) {
                commitSeek(Number((e.target as HTMLInputElement).value));
              }
            }}
            style={{ flex: 1, minWidth: 60, accentColor: 'var(--accent)' }}
            aria-label="Позиция на телевизоре"
          />
          <span className="mono tnum" style={{ fontSize: 10.5, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
            {remote.durSecs > 0 ? fmtDlnaTime(remote.durSecs) : '--:--'}
          </span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          {showEpSelect && (
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
              {showEpArrows && (
                <button
                  type="button"
                  className="argus-btn xs"
                  style={{ padding: '0 5px', height: 22 }}
                  disabled={epPickerDisabled || !remote.prevEp}
                  onClick={() => remote.prevEp && void onSwitchEpisode?.(remote.prevEp.rawIdx, remote.prevEp.shortLabel || remote.prevEp.label)}
                  title="Предыдущая серия"
                  aria-label="Предыдущая серия"
                >
                  ‹
                </button>
              )}
              {renderEpSelect('argus-inp', {
                height: 22,
                fontSize: 10.5,
                padding: '0 4px',
                maxWidth: 'min(180px, calc(100vw - 140px))',
              })}
              {showEpArrows && (
                <button
                  type="button"
                  className="argus-btn xs"
                  style={{ padding: '0 5px', height: 22 }}
                  disabled={epPickerDisabled || !remote.nextEp}
                  onClick={() => remote.nextEp && void onSwitchEpisode?.(remote.nextEp.rawIdx, remote.nextEp.shortLabel || remote.nextEp.label)}
                  title="Следующая серия"
                  aria-label="Следующая серия"
                >
                  ›
                </button>
              )}
            </div>
          )}

          <select
            className="argus-inp"
            style={{ height: 22, fontSize: 10.5, padding: '0 4px', maxWidth: 130 }}
            value={remote.selectedAudio}
            disabled={remote.busyRemux}
            onChange={(e) => remote.handleSelectAudio(Number(e.target.value))}
            title="Смена дорожки по DLNA перезапускает поток с текущей секунды (на пульте ТВ Samsung меняется мгновенно)"
            aria-label="Аудиодорожка ТВ"
          >
            {remote.audioTracks.length > 0 ? (
              remote.audioTracks.map((t) => (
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
            value={remote.selectedSub === null ? 'off' : String(remote.selectedSub)}
            disabled={remote.busyRemux}
            onChange={(e) => remote.handleSelectSub(e.target.value === 'off' ? null : Number(e.target.value))}
            title="Текстовые субтитры (SRT/ASS) передаются как внешний SRT (CaptionInfoEx); при «Выкл» поток идёт с -sn"
            aria-label="Субтитры ТВ"
          >
            <option value="off">Субт: Выкл</option>
            {remote.subTracks.length > 0 ? (
              remote.subTracks.map((s) => (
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
            value={remote.aspectMode}
            disabled={remote.busyRemux}
            onChange={(e) => remote.handleSelectAspect(e.target.value as DlnaAspectMode)}
            title="Соотношение / размер экрана (через ffmpeg)"
            aria-label="Размер экрана ТВ"
          >
            <option value="fit">Экран: Авто</option>
            <option value="16:9">Экран: 16:9</option>
            <option value="crop_16_9">Экран: Заполнить</option>
            <option value="4:3">Экран: 4:3</option>
          </select>

          {remote.volSupported && (
            <div
              style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}
              title={remote.volWarning || 'Громкость ТВ (при HDMI-ARC/саундбаре может не регулироваться по DLNA)'}
            >
              <button
                type="button"
                className="btn-icon"
                style={{ width: 20, height: 20 }}
                onClick={() => void remote.handleToggleMute()}
                title={remote.muted ? 'Включить звук ТВ' : 'Выключить звук ТВ'}
              >
                <ArgusIcon name={remote.muted ? 'volume-x' : 'volume'} size={12} />
              </button>
              <button
                type="button"
                className="argus-btn xs"
                style={{ padding: '0 4px', height: 20 }}
                onClick={() => void remote.handleCommitVolume(remote.volume - 5)}
                title="Тише"
                aria-label="Сделать тише"
              >
                −
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={remote.muted ? 0 : remote.volume}
                onChange={(e) => remote.setVolume(Number(e.target.value))}
                onPointerUp={(e) => void remote.handleCommitVolume(Number((e.target as HTMLInputElement).value))}
                style={{ width: 52, accentColor: remote.volWarning ? 'var(--amber)' : 'var(--accent)' }}
                aria-label="Громкость ТВ"
              />
              <button
                type="button"
                className="argus-btn xs"
                style={{ padding: '0 4px', height: 20 }}
                onClick={() => void remote.handleCommitVolume(remote.volume + 5)}
                title="Громче"
                aria-label="Сделать громче"
              >
                +
              </button>
              {remote.volWarning && (
                <span style={{ fontSize: 9.5, color: 'var(--amber)', marginLeft: 2 }}>ARC</span>
              )}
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

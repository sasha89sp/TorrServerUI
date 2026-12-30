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
}

export const DlnaRemoteBar: React.FC<DlnaRemoteBarProps> = ({
  session,
  variant = 'default',
  onClose,
  onToast,
  onSwitchEpisode,
  onLoadEpisodes,
}) => {
  const remote = useDlnaRemote(session, onToast);
  const [epListOpen, setEpListOpen] = React.useState(false);
  const [epLoading, setEpLoading] = React.useState(false);
  const showEpArrows = remote.episodes.length > 1 && Boolean(onSwitchEpisode);
  const showEpToggle = Boolean(onSwitchEpisode);
  const epPickerDisabled = remote.busyRemux || !onSwitchEpisode;

  React.useEffect(() => {
    setEpListOpen(false);
  }, [session.targetKey, session.infohash]);

  const handleToggleEpList = () => {
    const next = !epListOpen;
    setEpListOpen(next);
    if (next && remote.episodes.length <= 1 && onLoadEpisodes && !epLoading) {
      setEpLoading(true);
      Promise.resolve(onLoadEpisodes())
        .catch(() => undefined)
        .finally(() => setEpLoading(false));
    }
  };

  const renderEpPanel = () => {
    if (!epListOpen || !onSwitchEpisode) return null;
    const curRawIdx = session.episodeIdx || remote.episodes[0]?.rawIdx || 1;
    return (
      <div className="dlna-ep-panel" role="region" aria-label="Список серий для ТВ">
        <div className="dlna-ep-panel-head">
          <span>
            Файлы / серии на ТВ: <strong>{remote.episodes.length}</strong>
            {epLoading ? ' · загружаю из MatriX…' : ''}
          </span>
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
            {onLoadEpisodes && (
              <button
                type="button"
                className="argus-btn xs"
                disabled={epLoading}
                onClick={() => {
                  setEpLoading(true);
                  Promise.resolve(onLoadEpisodes())
                    .catch(() => undefined)
                    .finally(() => setEpLoading(false));
                }}
              >
                <ArgusIcon name="refresh" size={11} />
                <span>{epLoading ? 'Обновление…' : 'Обновить из MatriX'}</span>
              </button>
            )}
            <button
              type="button"
              className="btn-icon"
              style={{ width: 20, height: 20 }}
              onClick={() => setEpListOpen(false)}
              title="Свернуть список серий"
            >
              <ArgusIcon name="x" size={12} />
            </button>
          </div>
        </div>
        {remote.episodes.length === 0 ? (
          <div style={{ fontSize: 11, color: 'var(--text-dim)', padding: '4px 2px' }}>
            {epLoading
              ? 'Подгружаю список файлов раздачи из MatriX…'
              : 'Список файлов пока пуст. Нажмите «Обновить из MatriX».'}
          </div>
        ) : (
          <div className="dlna-ep-list">
            {remote.episodes.map((ep, i) => {
              const isCur = ep.rawIdx === curRawIdx;
              const baseName = (ep.fileName || ep.label || '').split(/[\\/]/).pop() || ep.label;
              const epLabel = ep.shortLabel || ep.label || `С${i + 1}`;
              return (
                <button
                  key={`${ep.rawIdx}-${baseName}`}
                  type="button"
                  disabled={epPickerDisabled}
                  className={`dlna-ep-item${isCur ? ' active' : ''}`}
                  title={ep.fileName || ep.label}
                  onClick={() => {
                    void onSwitchEpisode(ep.rawIdx, epLabel);
                    setEpListOpen(false);
                  }}
                >
                  <span className="vt-ep-pop-badge mono">{epLabel}</span>
                  <span className="dlna-ep-item-name">{baseName}</span>
                  {isCur && <span style={{ color: 'var(--accent)', fontSize: 10 }}>●</span>}
                </button>
              );
            })}
          </div>
        )}
      </div>
    );
  };

  if (variant === 'lite') {
    return (
      <section className="lite-dlna-remote" role="region" aria-label="Пульт телевизора">
        <div className="lite-dlna-top">
          <div className="lite-dlna-head">
            <span className="lite-dlna-tv-badge">
              <ArgusIcon name="cast" size={16} />
              <span>ТВ: {session.tvName}</span>
            </span>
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
          {showEpToggle && onSwitchEpisode && (
            <div className="lite-dlna-selects" style={{ gap: 4 }}>
              {showEpArrows && (
                <button
                  type="button"
                  className="lite-btn lite-btn-dl lite-btn-sm"
                  disabled={epPickerDisabled || !remote.prevEp}
                  onClick={() => remote.prevEp && void onSwitchEpisode(remote.prevEp.rawIdx, remote.prevEp.shortLabel || remote.prevEp.label)}
                  title="Предыдущая серия"
                  aria-label="Предыдущая серия"
                >
                  ‹
                </button>
              )}
              <button
                type="button"
                className={`lite-btn lite-btn-sm${epListOpen ? ' lite-btn-play' : ' lite-btn-dl'}`}
                onClick={handleToggleEpList}
                title="Показать список файлов / серий на ТВ"
                aria-expanded={epListOpen}
              >
                <span>
                  {remote.episodes.length > 1
                    ? `Серии (${remote.episodes.length}) ${epListOpen ? '▴' : '▾'}`
                    : `Серии ${epListOpen ? '▴' : '▾'}`}
                </span>
              </button>
              {showEpArrows && (
                <button
                  type="button"
                  className="lite-btn lite-btn-dl lite-btn-sm"
                  disabled={epPickerDisabled || !remote.nextEp}
                  onClick={() => remote.nextEp && void onSwitchEpisode(remote.nextEp.rawIdx, remote.nextEp.shortLabel || remote.nextEp.label)}
                  title="Следующая серия"
                  aria-label="Следующая серия"
                >
                  ›
                </button>
              )}
            </div>
          )}
          <div className="lite-dlna-transport">
            <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" disabled={remote.busyRemux} onClick={() => void remote.handleSeek(Math.max(0, remote.curPos - 30))} title="Назад 30 секунд">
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
            <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" disabled={remote.busyRemux} onClick={() => void remote.handleSeek(remote.curPos + 30)} title="Вперёд 30 секунд">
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
              onMouseUp={(e) => void remote.handleSeek(Number((e.target as HTMLInputElement).value))}
              onTouchEnd={(e) => void remote.handleSeek(Number((e.target as HTMLInputElement).value))}
              aria-label="Позиция на телевизоре"
            />
            <span className="lite-dlna-time muted">{remote.durSecs > 0 ? fmtDlnaTime(remote.durSecs) : '--:--'}</span>
          </div>

          <div className="lite-dlna-selects">
            <select className="lite-dlna-select" value={remote.selectedAudio} disabled={remote.busyRemux} onChange={(e) => remote.handleSelectAudio(Number(e.target.value))} aria-label="Звуковая дорожка ТВ">
              {remote.audioTracks.length > 0 ? remote.audioTracks.map((t) => <option key={t.index} value={t.index}>Звук: {t.label}</option>) : (
                <>
                  <option value={0}>Звук: #1</option>
                  <option value={1}>Звук: #2</option>
                  <option value={2}>Звук: #3</option>
                </>
              )}
            </select>
            <select className="lite-dlna-select" value={remote.selectedSub === null ? 'off' : String(remote.selectedSub)} disabled={remote.busyRemux} onChange={(e) => remote.handleSelectSub(e.target.value === 'off' ? null : Number(e.target.value))} aria-label="Субтитры ТВ">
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
              <div className="lite-dlna-vol">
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
                  onMouseUp={(e) => void remote.handleCommitVolume(Number((e.target as HTMLInputElement).value))}
                  onTouchEnd={(e) => void remote.handleCommitVolume(Number((e.target as HTMLInputElement).value))}
                  aria-label="Громкость ТВ"
                />
                <button type="button" className="lite-btn lite-btn-dl lite-btn-sm" onClick={() => void remote.handleCommitVolume(remote.volume + 10)} aria-label="Сделать громче">+</button>
              </div>
            )}
          </div>
        </div>
        {renderEpPanel()}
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

        {showEpToggle && onSwitchEpisode && (
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
            {showEpArrows && (
              <button
                type="button"
                className="argus-btn xs"
                style={{ padding: '0 5px' }}
                disabled={epPickerDisabled || !remote.prevEp}
                onClick={() => remote.prevEp && void onSwitchEpisode(remote.prevEp.rawIdx, remote.prevEp.shortLabel || remote.prevEp.label)}
                title="Предыдущая серия"
                aria-label="Предыдущая серия"
              >
                ‹
              </button>
            )}
            <button
              type="button"
              className={`argus-btn xs${epListOpen ? ' accent' : ''}`}
              onClick={handleToggleEpList}
              title="Раскрыть список файлов / серий и переключить на ТВ"
              aria-expanded={epListOpen}
            >
              {remote.episodes.length > 1
                ? `${session.episodeLabel || remote.episodes[0]?.shortLabel || 'С1'} · Серии (${remote.episodes.length}) ${epListOpen ? '▴' : '▾'}`
                : `Серии ${epListOpen ? '▴' : '▾'}`}
            </button>
            {showEpArrows && (
              <button
                type="button"
                className="argus-btn xs"
                style={{ padding: '0 5px' }}
                disabled={epPickerDisabled || !remote.nextEp}
                onClick={() => remote.nextEp && void onSwitchEpisode(remote.nextEp.rawIdx, remote.nextEp.shortLabel || remote.nextEp.label)}
                title="Следующая серия"
                aria-label="Следующая серия"
              >
                ›
              </button>
            )}
          </div>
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
            onClick={() => void remote.handleSeek(Math.max(0, remote.curPos - 30))}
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
            onClick={() => void remote.handleSeek(remote.curPos + 30)}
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
            onMouseUp={(e) => void remote.handleSeek(Number((e.target as HTMLInputElement).value))}
            onTouchEnd={(e) => void remote.handleSeek(Number((e.target as HTMLInputElement).value))}
            style={{ flex: 1, minWidth: 60, accentColor: 'var(--accent)' }}
            aria-label="Позиция на телевизоре"
          />
          <span className="mono tnum" style={{ fontSize: 10.5, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
            {remote.durSecs > 0 ? fmtDlnaTime(remote.durSecs) : '--:--'}
          </span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <select
            className="argus-inp"
            style={{ height: 22, fontSize: 10.5, padding: '0 4px', maxWidth: 130 }}
            value={remote.selectedAudio}
            disabled={remote.busyRemux}
            onChange={(e) => remote.handleSelectAudio(Number(e.target.value))}
            title="Аудиодорожка (через ffmpeg remux)"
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
            title="Субтитры (через ffmpeg remux)"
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
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
              <button
                type="button"
                className="btn-icon"
                style={{ width: 20, height: 20 }}
                onClick={() => void remote.handleToggleMute()}
                title={remote.muted ? 'Включить звук ТВ' : 'Выключить звук ТВ'}
              >
                <ArgusIcon name={remote.muted ? 'volume-x' : 'volume'} size={12} />
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={remote.muted ? 0 : remote.volume}
                onChange={(e) => remote.setVolume(Number(e.target.value))}
                onMouseUp={(e) => void remote.handleCommitVolume(Number((e.target as HTMLInputElement).value))}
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
      {renderEpPanel()}
    </div>
  );
};

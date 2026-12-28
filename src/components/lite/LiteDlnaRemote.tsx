import React from 'react';
import {
  Tv,
  Play,
  Pause,
  Square,
  RotateCcw,
  RotateCw,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react';
import type { DlnaAspectMode, DlnaRemoteSession } from '../../api/parityBridge';
import { fmtDlnaTime, useDlnaRemote } from '../../hooks/useDlnaRemote';

interface LiteDlnaRemoteProps {
  session: DlnaRemoteSession;
  onClose: () => void;
  onToast: (msg: string) => void;
}

export const LiteDlnaRemote: React.FC<LiteDlnaRemoteProps> = ({
  session,
  onClose,
  onToast,
}) => {
  const remote = useDlnaRemote(session, onToast);

  return (
    <section className="lite-dlna-remote" role="region" aria-label="Пульт телевизора">
      <div className="lite-dlna-top">
        <div className="lite-dlna-head">
          <span className="lite-dlna-tv-badge">
            <Tv size={16} />
            <span>ТВ: {session.tvName}</span>
          </span>
          <strong className="lite-dlna-title" title={session.title}>{session.title}</strong>
          {remote.resumePromptSec !== null && remote.posSecs < 10 && (
            <button
              type="button"
              className="lite-chip active"
              onClick={remote.handleAcceptResume}
              title="Продолжить с сохранённого места"
            >
              С {fmtDlnaTime(remote.resumePromptSec)}
            </button>
          )}
        </div>

        <button
          type="button"
          className="lite-btn lite-btn-icon lite-btn-sm"
          onClick={onClose}
          title="Скрыть пульт телевизора"
          aria-label="Скрыть пульт телевизора"
        >
          <X size={17} />
        </button>
      </div>

      <div className="lite-dlna-controls">
        <div className="lite-dlna-transport">
          <button
            type="button"
            className="lite-btn lite-btn-dl lite-btn-sm"
            disabled={remote.busyRemux}
            onClick={() => void remote.handleSeek(Math.max(0, remote.curPos - 30))}
            title="Назад 30 секунд"
          >
            <RotateCcw size={15} />
            <span>−30с</span>
          </button>
          <button
            type="button"
            className="lite-btn lite-btn-play lite-btn-sm"
            disabled={remote.busyRemux}
            onClick={() => void remote.handleControl(remote.isPaused || remote.isStopped ? 'play' : 'pause')}
            title={remote.isPaused || remote.isStopped ? 'Продолжить на ТВ' : 'Пауза на ТВ'}
          >
            {remote.isPaused || remote.isStopped ? <Play size={16} /> : <Pause size={16} />}
            <span>{remote.isPaused || remote.isStopped ? 'Пуск' : 'Пауза'}</span>
          </button>
          <button
            type="button"
            className="lite-btn lite-btn-dl lite-btn-sm"
            disabled={remote.busyRemux}
            onClick={() => void remote.handleControl('stop')}
            title="Остановить на ТВ"
          >
            <Square size={14} />
            <span>Стоп</span>
          </button>
          <button
            type="button"
            className="lite-btn lite-btn-dl lite-btn-sm"
            disabled={remote.busyRemux}
            onClick={() => void remote.handleSeek(remote.curPos + 30)}
            title="Вперёд 30 секунд"
          >
            <RotateCw size={15} />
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
          <span className="lite-dlna-time muted">
            {remote.durSecs > 0 ? fmtDlnaTime(remote.durSecs) : '--:--'}
          </span>
        </div>

        <div className="lite-dlna-selects">
          <select
            className="lite-dlna-select"
            value={remote.selectedAudio}
            disabled={remote.busyRemux}
            onChange={(e) => remote.handleSelectAudio(Number(e.target.value))}
            title="Выбор звуковой дорожки (через ffmpeg)"
            aria-label="Звуковая дорожка ТВ"
          >
            {remote.audioTracks.length > 0 ? (
              remote.audioTracks.map((t) => (
                <option key={t.index} value={t.index}>Звук: {t.label}</option>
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
            className="lite-dlna-select"
            value={remote.selectedSub === null ? 'off' : String(remote.selectedSub)}
            disabled={remote.busyRemux}
            onChange={(e) => remote.handleSelectSub(e.target.value === 'off' ? null : Number(e.target.value))}
            title="Выбор субтитров (через ffmpeg)"
            aria-label="Субтитры ТВ"
          >
            <option value="off">Субтитры: Выкл</option>
            {remote.subTracks.length > 0 ? (
              remote.subTracks.map((s) => (
                <option key={s.index} value={s.index}>Субтитры: {s.label}</option>
              ))
            ) : (
              <>
                <option value="0">Субтитры: #1</option>
                <option value="1">Субтитры: #2</option>
              </>
            )}
          </select>

          <select
            className="lite-dlna-select"
            value={remote.aspectMode}
            disabled={remote.busyRemux}
            onChange={(e) => remote.handleSelectAspect(e.target.value as DlnaAspectMode)}
            title="Соотношение сторон экрана (через ffmpeg)"
            aria-label="Размер экрана ТВ"
          >
            <option value="fit">Экран: Авто</option>
            <option value="16:9">Экран: 16:9</option>
            <option value="crop_16_9">Экран: Заполнить</option>
            <option value="4:3">Экран: 4:3</option>
          </select>

          {remote.volSupported && (
            <div className="lite-dlna-vol">
              <button
                type="button"
                className="lite-btn lite-btn-icon lite-btn-sm"
                onClick={() => void remote.handleToggleMute()}
                title={remote.muted ? 'Включить звук ТВ' : 'Выключить звук ТВ'}
                aria-label={remote.muted ? 'Включить звук ТВ' : 'Выключить звук ТВ'}
              >
                {remote.muted ? <VolumeX size={16} /> : <Volume2 size={16} />}
              </button>
              <button
                type="button"
                className="lite-btn lite-btn-dl lite-btn-sm"
                onClick={() => void remote.handleCommitVolume(remote.volume - 10)}
                aria-label="Сделать тише"
                title="Тише"
              >
                −
              </button>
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
              <button
                type="button"
                className="lite-btn lite-btn-dl lite-btn-sm"
                onClick={() => void remote.handleCommitVolume(remote.volume + 10)}
                aria-label="Сделать громче"
                title="Громче"
              >
                +
              </button>
            </div>
          )}
        </div>
      </div>
    </section>
  );
};

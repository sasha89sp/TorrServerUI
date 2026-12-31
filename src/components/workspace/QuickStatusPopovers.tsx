import React, { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { parityBridge } from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import type { ServiceItem } from '../../types/argus';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';
import type { MiniAudioProps } from './SidebarMiniPlayer';

export const POWER_LABELS = ['MatriX', 'Загрузки', 'Tor', 'P2P', 'Lampa', 'AWG'];

function fmtShortTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec || 0));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r < 10 ? '0' : ''}${r}`;
}

function useUpwardPopover(open: boolean, setOpen: (v: boolean) => void, estWidth: number, estHeight: number) {
  const btnRef = useRef<HTMLButtonElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; bottom: number; width: number }>({
    left: 8,
    bottom: 34,
    width: estWidth,
  });

  const updatePos = () => {
    const el = btnRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const width = Math.min(estWidth, window.innerWidth - 16);
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    const bottom = Math.max(30, Math.min(window.innerHeight - estHeight - 16, window.innerHeight - rect.top + 6));
    setPos({ left, bottom, width });
  };

  useEffect(() => {
    if (!open) return;
    updatePos();
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (btnRef.current?.contains(target) || popRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    const onResize = () => setOpen(false);
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onResize);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  return { btnRef, popRef, pos, updatePos };
}

const POPOVER_STYLE: React.CSSProperties = {
  position: 'fixed',
  zIndex: 1200,
  background: 'var(--bg-elevated)',
  border: '1px solid var(--border-modal)',
  borderRadius: 8,
  boxShadow: '0 16px 40px rgba(0, 0, 0, 0.62)',
  padding: 6,
  maxWidth: 'calc(100vw - 16px)',
  maxHeight: 'min(420px, calc(100vh - 56px))',
  overflowY: 'auto',
};

interface BottomServicesWidgetProps {
  services: ServiceItem[];
  onServiceAction: (svc: ServiceItem) => void;
  onRefreshService?: (svc: ServiceItem) => void;
}

export const BottomServicesWidget: React.FC<BottomServicesWidgetProps> = ({
  services,
  onServiceAction,
  onRefreshService,
}) => {
  const [open, setOpen] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const { btnRef, popRef, pos, updatePos } = useUpwardPopover(open, setOpen, 280, 280);

  const okCount = services.filter((s) => s.status === 'ok' || s.status === 'accent').length;
  const hasWarn = services.some((s) => s.status === 'warn');

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        className="sb-chip clickable"
        onClick={() => {
          if (!open) updatePos();
          setOpen((v) => !v);
        }}
        title="Браузер · Службы и LAN-адреса (нажмите, чтобы открыть список)"
        data-log-action="Службы (нижний статус-бар)"
        style={{ gap: 5 }}
      >
        <span className={`status-dot ${hasWarn ? 'amber' : okCount > 0 ? 'emerald' : 'muted'}`} />
        <span className="sb-hide-xs">Службы</span>
        <span className="mono tnum" style={{ color: okCount > 0 ? 'var(--emerald)' : 'var(--text-muted)' }}>
          {okCount}/{services.length}
        </span>
        <ArgusIcon name={open ? 'chevron-down' : 'chevron-up'} size={10} />
      </button>

      {open &&
        createPortal(
          <div
            ref={popRef}
            role="menu"
            style={{ ...POPOVER_STYLE, left: pos.left, bottom: pos.bottom, width: pos.width }}
          >
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                padding: '3px 8px 6px',
                borderBottom: '1px solid var(--border-soft)',
                marginBottom: 4,
                fontSize: 10.5,
                color: 'var(--text-dim)',
                fontWeight: 600,
              }}
            >
              <span>Браузер · Службы</span>
              <span style={{ fontWeight: 400 }}>AWG/Tor</span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
              {services.map((svc) => {
                const isCopied = copiedId === svc.id;
                const showRefresh = svc.id === 'matrix' || svc.id === 'rqbit';
                const triggerCopy = () => {
                  onServiceAction(svc);
                  if (svc.copy_value) {
                    setCopiedId(svc.id);
                    window.setTimeout(() => setCopiedId((cur) => (cur === svc.id ? null : cur)), 1400);
                  }
                };
                return (
                  <div
                    key={svc.id}
                    className="z2-row z-row-item"
                    style={{ padding: '4px 6px', gap: 5, borderRadius: 5 }}
                  >
                    <button
                      type="button"
                      onClick={triggerCopy}
                      title={svc.copy_value ? `Копировать ${svc.copy_value}` : svc.label}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 6,
                        flex: 1,
                        minWidth: 0,
                        background: 'none',
                        border: 'none',
                        color: 'inherit',
                        padding: 0,
                        cursor: 'pointer',
                        textAlign: 'left',
                        fontFamily: 'inherit',
                        fontSize: 11.6,
                      }}
                    >
                      <span
                        className={`status-dot ${
                          svc.status === 'ok'
                            ? 'emerald'
                            : svc.status === 'accent'
                              ? 'accent'
                              : svc.status === 'warn'
                                ? 'amber'
                                : 'muted'
                        }`}
                      />
                      <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {svc.label}
                      </span>
                      <span className="z2-val tnum">{svc.value}</span>
                    </button>
                    <div style={{ width: 38, flexShrink: 0, display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 2 }}>
                      {svc.copy_value && (
                        <button
                          type="button"
                          className="btn-icon"
                          style={{ width: 18, height: 18, color: isCopied ? 'var(--emerald)' : undefined }}
                          onClick={triggerCopy}
                          title={isCopied ? 'Скопировано' : `Копировать ${svc.copy_value}`}
                        >
                          <ArgusIcon name={isCopied ? 'check' : 'copy'} size={10} />
                        </button>
                      )}
                      {showRefresh && (
                        <button
                          type="button"
                          className="btn-icon"
                          style={{ width: 18, height: 18 }}
                          onClick={() => (onRefreshService ? onRefreshService(svc) : onServiceAction(svc))}
                          title="Обновить статус"
                        >
                          <ArgusIcon name="refresh" size={10} />
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>,
          document.body
        )}
    </>
  );
};

interface BottomPowerWidgetProps {
  powerModes: boolean[];
  onTogglePower: (index: number, label: string) => void;
  winProxyOn: boolean;
  winProxyTarget: 'AWG' | 'Tor';
  winProxyPorts?: { awg: number; tor: number };
  onChangeWinProxyOn: (next: boolean) => void;
  onChangeWinProxyTarget: (next: 'AWG' | 'Tor') => void;
  onToast?: (msg: string) => void;
}

export const BottomPowerWidget: React.FC<BottomPowerWidgetProps> = ({
  powerModes,
  onTogglePower,
  winProxyOn,
  winProxyTarget,
  winProxyPorts,
  onChangeWinProxyOn,
  onChangeWinProxyTarget,
  onToast,
}) => {
  const [open, setOpen] = useState(false);
  const { btnRef, popRef, pos, updatePos } = useUpwardPopover(open, setOpen, 272, 160);
  const activeCount = powerModes.filter(Boolean).length;

  const handleToggleWinProxy = async () => {
    const next = !winProxyOn;
    const port = winProxyTarget === 'Tor' ? (winProxyPorts?.tor ?? 10809) : (winProxyPorts?.awg ?? 10808);
    if (tauriBridge.isTauri()) {
      try {
        await parityBridge.setWindowsSystemProxy(next, `127.0.0.1:${port}`);
        onChangeWinProxyOn(next);
        logUiAction('VPN', 'ok', 'Win Прокси (нижний статус-бар)', `${next ? 'вкл' : 'выкл'} (${winProxyTarget}:${port})`);
        onToast?.(
          next
            ? `Системный прокси ОС включён (${winProxyTarget}: 127.0.0.1:${port})`
            : 'Системный прокси ОС выключен'
        );
      } catch (err) {
        onToast?.(`Ошибка Win Прокси: ${err instanceof Error ? err.message : String(err)}`);
      }
      return;
    }
    onChangeWinProxyOn(next);
    onToast?.(`Win Прокси: ${next ? 'Вкл' : 'Выкл'} (${winProxyTarget})`);
  };

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        className="sb-chip clickable"
        onClick={() => {
          if (!open) updatePos();
          setOpen((v) => !v);
        }}
        title={`Питание / ОЗУ: ${activeCount}/6 движков включено (нажмите для управления)`}
        data-log-action="Питание / ОЗУ (нижний статус-бар)"
        style={{ gap: 5 }}
      >
        <ArgusIcon name="sliders" size={12} />
        <span className="sb-hide-xs">Питание</span>
        <span className="mono tnum" style={{ color: activeCount > 0 ? 'var(--emerald)' : 'var(--text-muted)' }}>
          {activeCount}/6
        </span>
        <ArgusIcon name={open ? 'chevron-down' : 'chevron-up'} size={10} />
      </button>

      {open &&
        createPortal(
          <div
            ref={popRef}
            role="menu"
            style={{ ...POPOVER_STYLE, left: pos.left, bottom: pos.bottom, width: pos.width, padding: 8 }}
          >
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                paddingBottom: 6,
                marginBottom: 6,
                borderBottom: '1px solid var(--border-soft)',
                fontSize: 10.5,
                color: 'var(--text-dim)',
                fontWeight: 600,
              }}
            >
              <span>Питание / ОЗУ</span>
              <span className="mono tnum" style={{ color: 'var(--emerald)' }}>{activeCount}/6 вкл</span>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 5, marginBottom: 7 }}>
              {POWER_LABELS.map((lbl, idx) => (
                <button
                  key={lbl}
                  type="button"
                  className={`argus-btn xs${powerModes[idx] ? ' accent' : ''}`}
                  style={{ fontSize: 10.5, padding: '4px 4px', justifyContent: 'center' }}
                  onClick={() => onTogglePower(idx, lbl)}
                >
                  {powerModes[idx] ? '● ' : '○ '}{lbl}
                </button>
              ))}
            </div>
            <div style={{ display: 'flex', gap: 5 }}>
              <button
                type="button"
                className={`argus-btn xs${winProxyOn ? ' primary' : ''}`}
                style={{ flex: 1, fontSize: 10.5, justifyContent: 'center' }}
                onClick={() => void handleToggleWinProxy()}
              >
                Win Прокси: {winProxyOn ? 'Вкл' : 'Выкл'}
              </button>
              <select
                className="argus-inp"
                value={winProxyTarget}
                onChange={(e) => onChangeWinProxyTarget(e.target.value as 'AWG' | 'Tor')}
                style={{ height: 26, fontSize: 10.5, padding: '0 6px', minWidth: 96 }}
                title="Цель и порт системного прокси ОС"
                aria-label="Цель системного прокси ОС"
              >
                <option value="AWG">Amnezia :{winProxyPorts?.awg ?? 10808}</option>
                <option value="Tor">Tor :{winProxyPorts?.tor ?? 10809}</option>
              </select>
            </div>
          </div>,
          document.body
        )}
    </>
  );
};

interface BottomMiniPlayerWidgetProps {
  miniAudio: MiniAudioProps | null;
}

export const BottomMiniPlayerWidget: React.FC<BottomMiniPlayerWidgetProps> = ({ miniAudio }) => {
  const [open, setOpen] = useState(false);
  const { btnRef, popRef, pos, updatePos } = useUpwardPopover(open, setOpen, 286, 170);

  if (!miniAudio) {
    return (
      <div className="sb-chip" style={{ gap: 5, color: 'var(--text-dim)' }} title="Мини-аудиоплеер: выберите трек">
        <ArgusIcon name="music" size={12} />
        <span className="sb-hide-xs">Плеер</span>
      </div>
    );
  }

  const maxDur = Math.max(1, miniAudio.durationSec || 0);
  const curSec = Math.max(0, Math.min(maxDur, miniAudio.progressSec || 0));

  return (
    <>
      <div className="sb-chip" style={{ gap: 2, padding: '0 4px' }}>
        {miniAudio.onPrev && (
          <button
            type="button"
            className="btn-icon"
            style={{ width: 20, height: 20 }}
            onClick={miniAudio.onPrev}
            title="Предыдущий трек"
          >
            <ArgusIcon name="skip-back" size={11} />
          </button>
        )}
        <button
          type="button"
          className="btn-icon"
          style={{ width: 20, height: 20, color: miniAudio.isResolving ? 'var(--amber)' : miniAudio.isPlaying ? 'var(--accent)' : undefined }}
          onClick={miniAudio.onTogglePlay}
          title={miniAudio.isPlaying ? 'Пауза' : 'Воспроизвести'}
        >
          <ArgusIcon name={miniAudio.isResolving ? 'refresh' : miniAudio.isPlaying ? 'pause' : 'play'} size={11} />
        </button>
        {miniAudio.onNext && (
          <button
            type="button"
            className="btn-icon"
            style={{ width: 20, height: 20 }}
            onClick={miniAudio.onNext}
            title="Следующий трек"
          >
            <ArgusIcon name="skip-forward" size={11} />
          </button>
        )}
        <button
          ref={btnRef}
          type="button"
          onClick={() => {
            if (!open) updatePos();
            setOpen((v) => !v);
          }}
          data-log-action="Мини-плеер (нижний статус-бар)"
          title={`${miniAudio.source ? `[${miniAudio.source}] ` : ''}${miniAudio.title} (нажмите, чтобы открыть управление)`}
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 4,
            maxWidth: 138,
            background: 'none',
            border: 'none',
            color: miniAudio.isPlaying ? 'var(--accent)' : 'var(--text)',
            cursor: 'pointer',
            padding: '0 3px',
            fontFamily: 'inherit',
            fontSize: 11,
          }}
        >
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {miniAudio.title}
          </span>
          <ArgusIcon name={open ? 'chevron-down' : 'chevron-up'} size={10} />
        </button>
      </div>

      {open &&
        createPortal(
          <div
            ref={popRef}
            role="dialog"
            aria-label="Мини-аудиоплеер"
            style={{ ...POPOVER_STYLE, left: pos.left, bottom: pos.bottom, width: pos.width, padding: 10 }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 9, marginBottom: 8 }}>
              <button
                type="button"
                onClick={() => {
                  setOpen(false);
                  miniAudio.onOpenSource?.();
                }}
                title="Перейти к источнику"
                style={{
                  width: 38,
                  height: 38,
                  borderRadius: 6,
                  overflow: 'hidden',
                  border: '1px solid var(--border-soft)',
                  background: 'var(--bg-surface)',
                  flexShrink: 0,
                  padding: 0,
                  cursor: 'pointer',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: 'var(--accent)',
                }}
              >
                {miniAudio.coverUrl ? (
                  <img src={miniAudio.coverUrl} alt="" style={{ width: '100%', height: '100%', objectFit: 'cover' }} />
                ) : (
                  <ArgusIcon name="music" size={16} />
                )}
              </button>
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ fontSize: 12, fontWeight: 600, color: 'var(--text)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {miniAudio.title}
                </div>
                <div style={{ fontSize: 10.6, color: 'var(--text-muted)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {[miniAudio.source, miniAudio.subtitle].filter(Boolean).join(' · ') || 'Аудио'}
                </div>
              </div>
              {miniAudio.onToggleLike && (
                <button
                  type="button"
                  className="btn-icon"
                  style={{ width: 24, height: 24, color: miniAudio.liked ? 'var(--rose)' : undefined }}
                  onClick={miniAudio.onToggleLike}
                  title={miniAudio.liked ? 'Убрать из любимого' : 'Нравится'}
                >
                  <ArgusIcon name="heart" size={13} />
                </button>
              )}
            </div>

            {miniAudio.onSeek && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 8 }}>
                <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-dim)', minWidth: 28 }}>
                  {fmtShortTime(curSec)}
                </span>
                <input
                  type="range"
                  min={0}
                  max={maxDur}
                  value={curSec}
                  onChange={(e) => miniAudio.onSeek?.(Number(e.target.value))}
                  aria-label="Перемотка трека"
                  style={{ flex: 1, minWidth: 60, accentColor: 'var(--accent)' }}
                />
                <span className="mono tnum" style={{ fontSize: 10, color: 'var(--text-dim)', minWidth: 28, textAlign: 'right' }}>
                  {fmtShortTime(miniAudio.durationSec)}
                </span>
              </div>
            )}

            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
              <div style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
                {miniAudio.onToggleMute && (
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ width: 24, height: 24, color: miniAudio.muted ? 'var(--amber)' : undefined }}
                    onClick={miniAudio.onToggleMute}
                    title={miniAudio.muted ? 'Включить звук' : 'Без звука'}
                  >
                    <ArgusIcon name={miniAudio.muted ? 'volume-x' : 'volume'} size={13} />
                  </button>
                )}
                {miniAudio.onToggleLyrics && (
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ width: 24, height: 24, color: miniAudio.lyricsOpen ? 'var(--accent)' : undefined }}
                    onClick={miniAudio.onToggleLyrics}
                    title="Текст песни"
                  >
                    <ArgusIcon name="file-text" size={13} />
                  </button>
                )}
              </div>

              <div style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                {miniAudio.onPrev && (
                  <button type="button" className="btn-icon" style={{ width: 26, height: 26 }} onClick={miniAudio.onPrev} title="Предыдущий трек">
                    <ArgusIcon name="skip-back" size={13} />
                  </button>
                )}
                <button
                  type="button"
                  style={{
                    width: 30,
                    height: 30,
                    borderRadius: '50%',
                    border: `1px solid ${miniAudio.isResolving ? 'var(--amber)' : 'rgba(34, 211, 238, 0.8)'}`,
                    background: 'rgba(var(--accent-rgb), 0.16)',
                    color: miniAudio.isResolving ? 'var(--amber)' : 'var(--accent)',
                    display: 'inline-flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    cursor: 'pointer',
                  }}
                  onClick={miniAudio.onTogglePlay}
                  title={miniAudio.isPlaying ? 'Пауза' : 'Воспроизвести'}
                >
                  <ArgusIcon name={miniAudio.isResolving ? 'refresh' : miniAudio.isPlaying ? 'pause' : 'play'} size={13} />
                </button>
                {miniAudio.onNext && (
                  <button type="button" className="btn-icon" style={{ width: 26, height: 26 }} onClick={miniAudio.onNext} title="Следующий трек">
                    <ArgusIcon name="skip-forward" size={13} />
                  </button>
                )}
              </div>

              <button
                type="button"
                className="btn-icon"
                style={{ width: 24, height: 24 }}
                onClick={() => {
                  setOpen(false);
                  miniAudio.onStop();
                }}
                title="Остановить"
              >
                <ArgusIcon name="square" size={11} />
              </button>
            </div>
          </div>,
          document.body
        )}
    </>
  );
};

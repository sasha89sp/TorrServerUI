import React from 'react';
import { Shield, ShieldOff, AlertTriangle, Info, Tv, Download, RefreshCw, X } from 'lucide-react';
import type { ActivityEvent, LiveTelemetry, MediaRow } from '../../types/argus';

export type LiteVpnState = 'on' | 'off' | 'connecting';

interface LiteAlertBarProps {
  vpnState: LiteVpnState;
  vpnLabel: string;
  matrixOnline: boolean;
  isTauri: boolean;
  downloadRows: MediaRow[];
  hasTvSession: boolean;
  events: ActivityEvent[];
  dismissedKey: string | null;
  onDismiss: (key: string) => void;
  onToggleVpn: () => void;
  onRestartMatrix: () => void;
  onOpenDownloads: () => void;
  onOpenTvPicker: () => void;
}

interface AlertBanner {
  key: string;
  tone: 'info' | 'warn' | 'error';
  text: string;
  actionLabel?: string;
  onAction?: () => void;
}

export const LiteAlertBar: React.FC<LiteAlertBarProps> = ({
  vpnState,
  vpnLabel,
  matrixOnline,
  isTauri,
  downloadRows,
  hasTvSession,
  events,
  dismissedKey,
  onDismiss,
  onToggleVpn,
  onRestartMatrix,
  onOpenDownloads,
  onOpenTvPicker,
}) => {
  const activeDl = downloadRows.find(
    (r) => r.status === 'Загрузка' || (r.progress > 0 && r.progress < 100 && r.speed_dl_mb > 0.01)
  );
  const recentError = events
    .slice(0, 12)
    .find(
      (e) =>
        e.status === 'error' &&
        (e.module === 'VPN' || e.module === 'MatriX' || e.module === 'DLNA' || e.module === 'Поиск')
    );

  let alert: AlertBanner | null = null;
  if (isTauri && !matrixOnline) {
    alert = {
      key: 'matrix-offline',
      tone: 'warn',
      text: 'Сервис просмотра сейчас не запущен. Нажмите кнопку, чтобы включить его.',
      actionLabel: 'Включить',
      onAction: onRestartMatrix,
    };
  } else if (vpnState === 'off') {
    alert = {
      key: 'vpn-off',
      tone: 'warn',
      text: 'VPN выключен. Некоторые каталоги и постеры могут не загружаться.',
      actionLabel: 'Включить VPN',
      onAction: onToggleVpn,
    };
  } else if (activeDl) {
    const pct = Math.round(activeDl.progress || 0);
    alert = {
      key: `dl-${activeDl.id}-${Math.floor(pct / 10)}`,
      tone: 'info',
      text: `Скачивается «${activeDl.title}» — ${pct}%`,
      actionLabel: 'Открыть загрузки',
      onAction: onOpenDownloads,
    };
  } else if (recentError && !hasTvSession) {
    alert = {
      key: `err-${recentError.id}`,
      tone: 'error',
      text: `${recentError.action_title}: ${recentError.message}`.slice(0, 130),
    };
  } else if (hasTvSession) {
    alert = {
      key: 'tv-active',
      tone: 'info',
      text: 'Сейчас идёт передача видео на телевизор.',
      actionLabel: 'Выбрать ТВ',
      onAction: onOpenTvPicker,
    };
  }

  const visibleAlert = alert && alert.key !== dismissedKey ? alert : null;

  return (
    <div className="lite-status-bar" role="region" aria-label="Статус VPN и важные уведомления">
      <button
        type="button"
        className={`lite-vpn-pill state-${vpnState}`}
        onClick={onToggleVpn}
        data-log-action="lite_toggle_vpn"
        aria-label={vpnState === 'on' ? 'Выключить VPN' : 'Включить VPN'}
      >
        <span className="lite-vpn-dot" />
        {vpnState === 'on' ? <Shield size={18} /> : <ShieldOff size={18} />}
        <span className="lite-vpn-text">
          {vpnState === 'on'
            ? `VPN: Включён${vpnLabel ? ` (${vpnLabel})` : ''}`
            : vpnState === 'connecting'
              ? 'VPN: Подключение…'
              : 'VPN: Выключен'}
        </span>
        <span className="lite-vpn-action">
          {vpnState === 'on' ? 'Выкл' : 'Вкл'}
        </span>
      </button>

      {visibleAlert ? (
        <div className={`lite-alert tone-${visibleAlert.tone}`} role="status">
          <span className="lite-alert-ico">
            {visibleAlert.tone === 'info' ? (
              <Info size={18} />
            ) : visibleAlert.tone === 'warn' ? (
              <AlertTriangle size={18} />
            ) : (
              <AlertTriangle size={18} />
            )}
          </span>
          <span className="lite-alert-text">{visibleAlert.text}</span>
          {visibleAlert.actionLabel && visibleAlert.onAction && (
            <button
              type="button"
              className="lite-alert-btn"
              onClick={visibleAlert.onAction}
            >
              {visibleAlert.key === 'matrix-offline' ? <RefreshCw size={14} /> : null}
              {visibleAlert.key === 'tv-active' ? <Tv size={14} /> : null}
              {visibleAlert.key.startsWith('dl-') ? <Download size={14} /> : null}
              <span>{visibleAlert.actionLabel}</span>
            </button>
          )}
          <button
            type="button"
            className="lite-alert-close"
            onClick={() => onDismiss(visibleAlert.key)}
            aria-label="Скрыть уведомление"
          >
            <X size={16} />
          </button>
        </div>
      ) : (
        <div className="lite-alert tone-ok" role="status">
          <span className="lite-alert-ico">
            <Info size={18} />
          </span>
          <span className="lite-alert-text">
            {matrixOnline || !isTauri
              ? 'Всё готово к просмотру фильмов и музыки.'
              : 'Подготовка сервиса просмотра…'}
          </span>
        </div>
      )}
    </div>
  );
};

export function deriveLiteVpnState(
  telemetry: LiveTelemetry,
  runningSidecars: string[]
): LiteVpnState {
  if (runningSidecars.includes('amnezia_box') || telemetry.awg_mode === 'on') return 'on';
  if (telemetry.awg_mode === 'auto') return 'connecting';
  return 'off';
}

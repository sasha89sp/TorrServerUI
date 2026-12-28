import React from 'react';
import {
  Shield,
  ShieldOff,
  Server,
  HardDriveDownload,
  Gauge,
  AlertTriangle,
  Info,
  Tv,
  Download,
  RefreshCw,
  HelpCircle,
  Sun,
  Moon,
  X,
} from 'lucide-react';
import type { ActivityEvent, LiveTelemetry, MediaRow } from '../../types/argus';

export type LiteVpnState = 'on' | 'off' | 'connecting';

interface LiteAlertBarProps {
  vpnState: LiteVpnState;
  vpnLabel: string;
  telemetry: LiveTelemetry;
  runningSidecars: string[];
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
  onOpenHelp: () => void;
  isLightTheme?: boolean;
  onToggleTheme?: () => void;
}

interface AlertBanner {
  key: string;
  tone: 'info' | 'warn' | 'error';
  text: string;
  actionLabel?: string;
  onAction?: () => void;
}

function fmtSpeed(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return '0 МБ/с';
  const mb = bps / (1024 * 1024);
  if (mb >= 10) return `${mb.toFixed(0)} МБ/с`;
  if (mb >= 0.1) return `${mb.toFixed(1)} МБ/с`;
  const kb = bps / 1024;
  return `${Math.max(1, Math.round(kb))} КБ/с`;
}

export const LiteAlertBar: React.FC<LiteAlertBarProps> = ({
  vpnState,
  vpnLabel,
  telemetry,
  runningSidecars,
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
  onOpenHelp,
  isLightTheme = false,
  onToggleTheme,
}) => {
  const matrixOnline = telemetry.online;
  const hasRqbit = runningSidecars.includes('rqbit');
  const hasAria2 = runningSidecars.includes('aria2c');
  const engineHint = hasRqbit && hasAria2
    ? 'rqbit + aria2c'
    : hasRqbit
      ? 'rqbit'
      : hasAria2
        ? 'aria2c'
        : 'готов';

  const dlSpeedBps = telemetry.dl_bps || 0;
  const ulSpeedBps = telemetry.ul_bps || 0;
  const freeDiskGb = telemetry.free_disk_gb || 0;
  const lowDisk = isTauri && freeDiskGb > 0 && freeDiskGb < 10;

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
      text: 'Сервис просмотра не запущен. Нажмите, чтобы включить.',
      actionLabel: 'Включить',
      onAction: onRestartMatrix,
    };
  } else if (lowDisk) {
    alert = {
      key: `low-disk-${Math.floor(freeDiskGb)}`,
      tone: 'warn',
      text: `Мало места на диске (${freeDiskGb.toFixed(1)} ГБ). Удалите лишние загрузки.`,
      actionLabel: 'Освободить место',
      onAction: onOpenDownloads,
    };
  } else if (vpnState === 'off') {
    alert = {
      key: 'vpn-off',
      tone: 'warn',
      text: 'VPN выключен. Каталоги и постеры могут не загружаться.',
      actionLabel: 'Включить VPN',
      onAction: onToggleVpn,
    };
  } else if (activeDl) {
    const pct = Math.round(activeDl.progress || 0);
    alert = {
      key: `dl-${activeDl.id}-${Math.floor(pct / 10)}`,
      tone: 'info',
      text: `Скачивается «${activeDl.title}» — ${pct}%`,
      actionLabel: 'Загрузки',
      onAction: onOpenDownloads,
    };
  } else if (recentError && !hasTvSession) {
    alert = {
      key: `err-${recentError.id}`,
      tone: 'error',
      text: `${recentError.action_title}: ${recentError.message}`.slice(0, 120),
    };
  } else if (hasTvSession) {
    alert = {
      key: 'tv-active',
      tone: 'info',
      text: 'Идёт передача видео на телевизор.',
      actionLabel: 'Сменить ТВ',
      onAction: onOpenTvPicker,
    };
  }

  const visibleAlert = alert && alert.key !== dismissedKey ? alert : null;
  const speedTooltip = `Загрузка: ${fmtSpeed(dlSpeedBps)} · Отдача: ${fmtSpeed(ulSpeedBps)}${freeDiskGb > 0 ? ` · Свободно: ${Math.round(freeDiskGb)} ГБ` : ''}`;

  return (
    <div className="lite-status-bar" role="region" aria-label="Статус VPN, скорости и уведомления">
      <button
        type="button"
        className={`lite-vpn-pill state-${vpnState}`}
        onClick={onToggleVpn}
        data-log-action="lite_toggle_vpn"
      >
        <span className="lite-vpn-dot" />
        {vpnState === 'on' ? <Shield size={17} /> : <ShieldOff size={17} />}
        <span className="lite-vpn-text">
          {vpnState === 'on'
            ? `VPN: Включён${vpnLabel ? ` (${vpnLabel})` : ''}`
            : vpnState === 'connecting'
              ? 'VPN: Подключение…'
              : 'VPN: Выключен'}
        </span>
        <span className="lite-vpn-action">{vpnState === 'on' ? 'Выкл' : 'Вкл'}</span>
      </button>

      <button
        type="button"
        className={`lite-engine-pill${matrixOnline || !isTauri ? ' is-ok' : ' is-warn'}`}
        onClick={onRestartMatrix}
        title="Сервис просмотра MatriX — нажмите, чтобы перезапустить"
      >
        <Server size={15} />
        <span>{matrixOnline || !isTauri ? 'Просмотр: Готово' : 'Просмотр: Выкл'}</span>
      </button>

      <button
        type="button"
        className={`lite-engine-pill${hasRqbit || hasAria2 ? ' is-ok' : ''}`}
        onClick={onOpenDownloads}
        title={`Загрузки (движок: ${engineHint}) — открыть раздел «Загрузки»`}
      >
        <HardDriveDownload size={15} />
        <span>{activeDl ? 'Загрузки: Идут' : 'Загрузки: Готово'}</span>
      </button>

      <button
        type="button"
        className={`lite-engine-pill${dlSpeedBps > 1024 ? ' is-ok' : ''}${lowDisk ? ' is-warn' : ''}`}
        onClick={onOpenDownloads}
        title={speedTooltip}
      >
        <Gauge size={15} />
        <span>
          ↓ {fmtSpeed(dlSpeedBps)}
          {ulSpeedBps > 51200 ? ` · ↑ ${fmtSpeed(ulSpeedBps)}` : ''}
          {freeDiskGb > 0 && dlSpeedBps <= 1024 ? ` · Свободно ${Math.round(freeDiskGb)} ГБ` : ''}
        </span>
      </button>

      <div className="lite-status-right">
        <button
          type="button"
          className="lite-engine-pill lite-help-pill"
          onClick={onOpenHelp}
          title="Открыть короткую памятку по программе"
          aria-label="Помощь"
        >
          <HelpCircle size={15} />
          <span>Помощь</span>
        </button>
        {onToggleTheme && (
          <button
            type="button"
            className="lite-engine-pill lite-theme-pill"
            onClick={onToggleTheme}
            title={isLightTheme ? 'Переключить на тёмную тему (синхронно с основным режимом)' : 'Переключить на светлую тему (синхронно с основным режимом)'}
            aria-label={isLightTheme ? 'Включить тёмную тему' : 'Включить светлую тему'}
            data-log-action="lite_toggle_theme"
          >
            {isLightTheme ? <Moon size={15} /> : <Sun size={15} />}
            <span>{isLightTheme ? 'Тёмная' : 'Светлая'}</span>
          </button>
        )}
      </div>

      {visibleAlert ? (
        <div className={`lite-alert tone-${visibleAlert.tone}`} role="status">
          <span className="lite-alert-ico">
            {visibleAlert.tone === 'info' ? <Info size={17} /> : <AlertTriangle size={17} />}
          </span>
          <span className="lite-alert-text">{visibleAlert.text}</span>
          {visibleAlert.actionLabel && visibleAlert.onAction && (
            <button type="button" className="lite-alert-btn" onClick={visibleAlert.onAction}>
              {visibleAlert.key === 'matrix-offline' ? <RefreshCw size={14} /> : null}
              {visibleAlert.key === 'tv-active' ? <Tv size={14} /> : null}
              {visibleAlert.key.startsWith('dl-') || visibleAlert.key.startsWith('low-disk-') ? <Download size={14} /> : null}
              <span>{visibleAlert.actionLabel}</span>
            </button>
          )}
          <button
            type="button"
            className="lite-alert-close"
            onClick={() => onDismiss(visibleAlert.key)}
            aria-label="Скрыть уведомление"
          >
            <X size={15} />
          </button>
        </div>
      ) : null}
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

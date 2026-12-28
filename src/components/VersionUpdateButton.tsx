import React, { useEffect, useRef, useState } from 'react';
import { Download, RefreshCw, Check } from 'lucide-react';
import { tauriBridge } from '../api/tauriBridge';
import type { AppUpdateCheckResult, UpdateProgressEvent } from '../types/stage3';
import { logUiAction } from '../utils/activityLogger';

const DEFAULT_REPO = 'sasha89sp/TorrServerUI';
const UPDATE_CFG_KEY = 'asrx.update_prefs.v1';

interface VersionUpdateButtonProps {
  isTauri: boolean;
  appVersion: string;
  onToast?: (msg: string) => void;
}

type ButtonPhase = 'idle' | 'checking' | 'available' | 'downloading' | 'uptodate' | 'error';

function readUpdatePrefs(): { repo: string; channel: 'rc' | 'stable' } {
  try {
    const raw = localStorage.getItem(UPDATE_CFG_KEY);
    if (raw) {
      const p = JSON.parse(raw) as { repo?: string; channel?: 'rc' | 'stable' };
      return {
        repo: p.repo?.trim() || DEFAULT_REPO,
        channel: p.channel === 'stable' ? 'stable' : 'rc',
      };
    }
  } catch {
    // ignore storage errors
  }
  return { repo: DEFAULT_REPO, channel: 'rc' };
}

export const VersionUpdateButton: React.FC<VersionUpdateButtonProps> = ({
  isTauri,
  appVersion,
  onToast,
}) => {
  const [phase, setPhase] = useState<ButtonPhase>('idle');
  const [updateInfo, setUpdateInfo] = useState<AppUpdateCheckResult | null>(null);
  const [progress, setProgress] = useState<UpdateProgressEvent | null>(null);
  const resetTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const clearTimer = () => {
      if (resetTimerRef.current !== null) {
        window.clearTimeout(resetTimerRef.current);
        resetTimerRef.current = null;
      }
    };
    if (!isTauri) return clearTimer;
    const unsub = tauriBridge.subscribeUpdateProgress((ev) => {
      setProgress(ev);
      if (
        ev.stage === 'downloading' ||
        ev.stage === 'verifying' ||
        ev.stage === 'backup' ||
        ev.stage === 'applying'
      ) {
        setPhase('downloading');
      } else if (ev.stage === 'done') {
        setPhase('uptodate');
        clearTimer();
        resetTimerRef.current = window.setTimeout(() => setPhase('idle'), 5000);
      } else if (ev.stage === 'cancelled') {
        setPhase('idle');
        onToast?.('Загрузка обновления отменена');
        clearTimer();
      } else if (ev.stage === 'error') {
        setPhase('error');
        onToast?.(`Ошибка обновления: ${ev.message}`);
        clearTimer();
        resetTimerRef.current = window.setTimeout(() => setPhase('idle'), 5000);
      }
    });
    return () => {
      clearTimer();
      unsub();
    };
  }, [isTauri, onToast]);

  const handleCancel = async (e: React.MouseEvent) => {
    e.stopPropagation();
    try {
      await tauriBridge.cancelAppUpdate();
      setPhase('idle');
      onToast?.('Загрузка обновления отменена');
    } catch (err) {
      onToast?.(`Не удалось отменить: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const scheduleIdle = (ms = 4000) => {
    if (resetTimerRef.current !== null) window.clearTimeout(resetTimerRef.current);
    resetTimerRef.current = window.setTimeout(() => setPhase('idle'), ms);
  };

  const handleClick = async () => {
    if (phase === 'checking' || phase === 'downloading') return;

    if (phase === 'available' && updateInfo?.asset_url) {
      setPhase('downloading');
      setProgress({
        stage: 'downloading',
        progress_pct: 2,
        downloaded_mb: 0,
        total_mb: updateInfo.asset_size_bytes ? updateInfo.asset_size_bytes / (1024 * 1024) : 0,
        message: `Загрузка ${updateInfo.asset_name}…`,
      });
      logUiAction('Обновление', 'ok', 'Старт загрузки из нижней панели', updateInfo.latest_version);
      try {
        const msg = await tauriBridge.downloadAndInstallUpdate(
          updateInfo.asset_url,
          updateInfo.asset_name,
          updateInfo.checksums_url
        );
        onToast?.(msg);
      } catch (err) {
        setPhase('error');
        onToast?.(`Не удалось обновить: ${err instanceof Error ? err.message : String(err)}`);
        scheduleIdle(5000);
      }
      return;
    }

    if (!isTauri) {
      onToast?.(`Предпросмотр: текущая версия v${appVersion}. Автообновление работает в собранном приложении.`);
      setPhase('uptodate');
      scheduleIdle(3000);
      return;
    }

    const { repo, channel } = readUpdatePrefs();
    setPhase('checking');
    logUiAction('Обновление', 'ok', 'Проверка обновлений из нижней панели', `${repo} (${channel})`);
    try {
      const res = await tauriBridge.checkAppUpdate(repo, channel === 'rc');
      setUpdateInfo(res);
      if (res.error) {
        setPhase('error');
        onToast?.(`Ошибка проверки обновлений: ${res.error}`);
        scheduleIdle(5000);
      } else if (res.has_update) {
        setPhase('available');
        onToast?.(`Доступно обновление ${res.latest_version}. Нажмите на версию ещё раз для установки.`);
      } else {
        setPhase('uptodate');
        const label = res.current_build_number
          ? `v${res.current_version} (#${res.current_build_number})`
          : `v${res.current_version}`;
        onToast?.(`Установлена актуальная версия ${label}`);
        scheduleIdle(4000);
      }
    } catch (err) {
      setPhase('error');
      onToast?.(`Ошибка проверки обновлений: ${err instanceof Error ? err.message : String(err)}`);
      scheduleIdle(5000);
    }
  };

  const pct = Math.max(0, Math.min(100, Math.round(progress?.progress_pct ?? 0)));
  let label = `v${appVersion}`;
  let title = 'Нажмите, чтобы проверить обновления';
  let toneCls = '';
  let icon: React.ReactNode = null;

  if (phase === 'checking') {
    label = 'Проверка…';
    title = 'Проверяем наличие новых версий…';
    icon = <RefreshCw size={11} className="sb-ver-spin" />;
  } else if (phase === 'available' && updateInfo) {
    label = `Обновить ${updateInfo.latest_version}`;
    title = 'Нажмите, чтобы скачать и установить обновление';
    toneCls = ' is-available';
    icon = <Download size={11} />;
  } else if (phase === 'downloading') {
    label = progress?.stage === 'applying' ? 'Установка…' : progress?.stage === 'verifying' ? 'Проверка…' : `Обновление ${pct}%`;
    title = progress?.message || 'Загрузка обновления…';
    toneCls = ' is-downloading';
    icon = <Download size={11} />;
  } else if (phase === 'uptodate') {
    label = `v${appVersion} · Актуально`;
    title = 'Установлена последняя версия';
    toneCls = ' is-ok';
    icon = <Check size={11} />;
  } else if (phase === 'error') {
    label = `v${appVersion} · Ошибка`;
    title = 'Не удалось проверить/загрузить обновление — нажмите для повтора';
    toneCls = ' is-err';
  }

  return (
    <button
      type="button"
      className={`sb-chip clickable sb-hide-xs sb-ver-btn${toneCls}`}
      onClick={() => void handleClick()}
      title={title}
      data-log-action="Проверка/установка обновления из статус-бара"
    >
      {icon}
      <span className="tnum">{label}</span>
      {phase === 'downloading' && (
        <span
          role="button"
          tabIndex={0}
          onClick={(e) => void handleCancel(e)}
          title="Отменить скачивание обновления"
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            marginLeft: 5,
            padding: '0 4px',
            borderRadius: 'var(--radius-sm)',
            background: 'rgba(251, 113, 133, 0.25)',
            color: 'var(--rose)',
            fontSize: '10px',
            fontWeight: 700,
            lineHeight: 1,
            height: '16px',
            cursor: 'pointer',
            zIndex: 2,
          }}
        >
          ✕
        </span>
      )}
      {phase === 'downloading' && (
        <span className="sb-ver-progress" aria-hidden="true">
          <span className="sb-ver-progress-fill" style={{ width: `${Math.max(4, pct)}%` }} />
        </span>
      )}
    </button>
  );
};

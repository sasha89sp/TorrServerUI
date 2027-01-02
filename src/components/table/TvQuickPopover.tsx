import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { MediaRow } from '../../types/argus';
import {
  getCachedDlnaTv,
  getDlnaTvProfile,
  getEffectiveDlnaCompat,
  getPreferredDlnaTv,
  parityBridge,
  setDlnaTvProfile,
  setLegacyTvRemuxMode,
  setPreferredDlnaTv,
  type DlnaSelfCheckReport,
  type DlnaTvDevice,
  type DlnaTvProfile,
} from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

interface TvQuickPopoverProps {
  row: MediaRow;
  anchor: { x: number; y: number };
  onCastToTv: (row: MediaRow, preferredControlUrl?: string) => void;
  onOpenTvSettings: () => void;
  onToast: (msg: string) => void;
  onClose: () => void;
}

const MODE_SHORT: Record<string, string> = {
  direct: 'Direct',
  mpegts: 'MPEG-TS',
  hls: 'HLS',
  auto: 'Direct / авто',
};

function resolveInitialTv(): { url: string; name: string; dev: DlnaTvDevice | null } {
  const prefUrl = getPreferredDlnaTv();
  const cached = prefUrl
    ? getCachedDlnaTv(prefUrl, 0)
    : getCachedDlnaTv(undefined, 0);
  if (cached) {
    const dev: DlnaTvDevice = {
      name: cached.name,
      model: cached.model,
      manufacturer: cached.manufacturer,
      control_url: cached.control_url,
      rendering_control_url: cached.rendering_control_url,
      connection_manager_url: cached.connection_manager_url,
      location: cached.location,
      host_ip: cached.host_ip,
      is_legacy_tv: cached.is_legacy_tv,
      is_samsung: cached.is_samsung,
      protocol: cached.protocol,
      cast_port: cached.cast_port,
    };
    return { url: cached.control_url, name: cached.name || 'Smart TV', dev };
  }
  if (prefUrl) {
    return {
      url: prefUrl,
      name: prefUrl.startsWith('cast://') ? 'Cast ТВ' : 'DLNA ТВ',
      dev: null,
    };
  }
  return { url: '', name: '', dev: null };
}

export const TvQuickPopover: React.FC<TvQuickPopoverProps> = ({
  row,
  anchor,
  onCastToTv,
  onOpenTvSettings,
  onToast,
  onClose,
}) => {
  const ref = useRef<HTMLDivElement | null>(null);
  const initial = useMemo(resolveInitialTv, []);
  const [activeUrl, setActiveUrl] = useState(initial.url);
  const [activeDev, setActiveDev] = useState<DlnaTvDevice | null>(initial.dev);
  const [activeName, setActiveName] = useState(initial.name);
  const [profileTick, setProfileTick] = useState(0);

  const [tvListOpen, setTvListOpen] = useState(!initial.url);
  const [tvs, setTvs] = useState<DlnaTvDevice[]>(initial.dev ? [initial.dev] : []);
  const [scanning, setScanning] = useState(false);
  const [scanError, setScanError] = useState<string | null>(null);
  const [scannedOnce, setScannedOnce] = useState(false);

  const [checking, setChecking] = useState(false);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [report, setReport] = useState<DlnaSelfCheckReport | null>(null);
  const [appliedMode, setAppliedMode] = useState<string | null>(null);

  const [pos, setPos] = useState<{ left: number; top: number }>(() => ({
    left: Math.max(8, Math.min(anchor.x, window.innerWidth - 324)),
    top: Math.max(8, Math.min(anchor.y + 6, window.innerHeight - 240)),
  }));

  const clampPosition = useCallback(() => {
    const el = ref.current;
    const w = el ? el.offsetWidth : 316;
    const h = el ? el.offsetHeight : 220;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let nextLeft = Math.max(8, Math.min(anchor.x, vw - w - 8));
    let nextTop = anchor.y + 6;
    if (nextTop + h > vh - 8) {
      const above = anchor.y - h - 6;
      nextTop = above >= 8 ? above : Math.max(8, vh - h - 8);
    }
    setPos((prev) => (prev.left === nextLeft && prev.top === nextTop ? prev : { left: nextLeft, top: nextTop }));
  }, [anchor.x, anchor.y]);

  useLayoutEffect(() => {
    clampPosition();
  }, [clampPosition, tvListOpen, tvs.length, report, checkError, scanError, scanning, checking]);

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', clampPosition);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', clampPosition);
    };
  }, [clampPosition, onClose]);

  const infohashLow = (row.infohash || '').trim().toLowerCase();
  const modeInfo = useMemo(() => {
    void profileTick;
    const prof = activeUrl ? getDlnaTvProfile(activeUrl) : null;
    const hashMode = infohashLow ? prof?.hashModes?.[infohashLow]?.mode : undefined;
    const compat = getEffectiveDlnaCompat(activeUrl, activeDev, infohashLow);
    const label =
      compat.effectiveStreamMode === 'hls'
        ? 'HLS'
        : compat.effectiveStreamMode === 'mpegts' || compat.remuxMode === 'always'
          ? 'MPEG-TS'
          : 'Direct';
    return { label, isReleaseOverride: Boolean(hashMode), compat };
  }, [activeDev, activeUrl, infohashLow, profileTick]);

  const scanTvs = useCallback(async () => {
    if (!tauriBridge.isTauri()) {
      setScanError('Поиск Smart TV доступен в десктопном/мобильном приложении.');
      setScannedOnce(true);
      return;
    }
    setScanning(true);
    setScanError(null);
    logUiAction('Smart TV', 'ok', 'Быстрый поиск ТВ из поповера', row.title);
    try {
      const found = await parityBridge.discoverAllTvs(2400);
      setTvs(found);
      setScannedOnce(true);
      if (found.length > 0 && !activeUrl) {
        setActiveUrl(found[0].control_url);
        setActiveDev(found[0]);
        setActiveName(found[0].name || 'Smart TV');
        setPreferredDlnaTv(found[0].control_url, found[0]);
      }
      logUiAction('Smart TV', 'ok', `Найдено ТВ: ${found.length}`, found.map((f) => f.name).join(', ') || 'пусто');
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setScanError(msg);
      setScannedOnce(true);
      logUiAction('Smart TV', 'warn', 'Ошибка поиска ТВ из поповера', msg);
    } finally {
      setScanning(false);
    }
  }, [activeUrl, row.title]);

  useEffect(() => {
    if (!initial.url && tauriBridge.isTauri()) {
      void scanTvs();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleToggleTvList = () => {
    const next = !tvListOpen;
    setTvListOpen(next);
    if (next && !scannedOnce && !scanning) {
      void scanTvs();
    }
  };

  const handleSelectTv = (dev: DlnaTvDevice) => {
    setActiveUrl(dev.control_url);
    setActiveDev(dev);
    setActiveName(dev.name || 'Smart TV');
    setPreferredDlnaTv(dev.control_url, dev);
    setReport(null);
    setCheckError(null);
    setAppliedMode(null);
    setProfileTick((v) => v + 1);
    setTvListOpen(false);
    logUiAction('Smart TV', 'ok', 'Выбран ТВ в поповере', `${dev.name} (${dev.host_ip || dev.protocol || 'dlna'})`);
  };

  const handleRunSelfCheck = async () => {
    if (!tauriBridge.isTauri()) {
      setCheckError('Самопроверка DLNA доступна в Tauri-сборке.');
      return;
    }
    setChecking(true);
    setCheckError(null);
    setAppliedMode(null);
    logUiAction('Smart TV', 'ok', 'Запуск «Проверить ТВ» из поповера', activeName || 'авто');
    try {
      const targetUrl = activeUrl && !activeUrl.startsWith('cast://') ? activeUrl : undefined;
      const rep = await parityBridge.dlnaSelfCheck({
        controlUrl: targetUrl,
        connectionManagerUrl: activeDev?.connection_manager_url,
        location: activeDev?.location,
        isLegacyTv: modeInfo.compat.isLegacyTv,
        isSamsung: modeInfo.compat.isSamsung,
      });
      setReport(rep);
      logUiAction(
        'Smart TV',
        rep.bridge_echo_ok && !rep.lan_is_virtual ? 'ok' : 'warn',
        'Результат «Проверить ТВ» (поповер)',
        `lan=${rep.lan_ip} bridge=${rep.bridge_echo_ok ? `${rep.bridge_echo_ms}ms` : 'err'} ffmpeg=${rep.ffmpeg_found} rec=${rep.recommended_mode}`
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setCheckError(msg);
      logUiAction('Smart TV', 'error', 'Ошибка «Проверить ТВ» (поповер)', msg);
    } finally {
      setChecking(false);
    }
  };

  const handleApplyRecommended = (mode: 'direct' | 'mpegts' | 'hls') => {
    if (activeUrl) {
      const prev = getDlnaTvProfile(activeUrl) ?? {};
      const next: DlnaTvProfile = {
        ...prev,
        streamMode: mode === 'hls' ? 'hls' : mode === 'mpegts' ? 'mpegts' : 'auto',
        remuxMode: mode === 'mpegts' ? 'always' : 'auto',
      };
      setDlnaTvProfile(activeUrl, next);
    } else {
      setLegacyTvRemuxMode(mode === 'mpegts' ? 'always' : 'auto');
    }
    setAppliedMode(mode);
    setProfileTick((v) => v + 1);
    const label = MODE_SHORT[mode] || mode;
    onToast(`Режим ТВ применён: ${label}`);
    logUiAction('Smart TV', 'ok', 'Применён рекомендованный режим ТВ', `${activeName || 'общий'} → ${label}`);
  };

  const caps = report?.protocol_caps;
  const capItems = caps?.fetched
    ? [
        { label: 'MKV', ok: caps.supports_mkv },
        { label: 'MP4', ok: caps.supports_mp4 },
        { label: 'TS', ok: caps.supports_mpegts },
        { label: 'HLS', ok: caps.supports_hls },
        { label: 'HEVC', ok: caps.supports_hevc },
        { label: 'AC3', ok: caps.supports_ac3 },
        { label: 'EAC3', ok: caps.supports_eac3 },
        { label: 'DTS', ok: caps.supports_dts },
        { label: 'AAC', ok: caps.supports_aac },
        { label: 'FLAC', ok: caps.supports_flac },
      ]
    : [];
  const recMode: 'direct' | 'mpegts' | 'hls' =
    report?.recommended_mode === 'hls' || report?.recommended_mode === 'mpegts'
      ? report.recommended_mode
      : 'direct';

  return (
    <div
      ref={ref}
      className="vt-ctx-menu"
      style={{
        left: pos.left,
        top: pos.top,
        width: 'min(320px, calc(100vw - 16px))',
        maxHeight: 'calc(100vh - 20px)',
        overflowY: 'auto',
        padding: 9,
        display: 'flex',
        flexDirection: 'column',
        gap: 7,
      }}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.stopPropagation()}
    >
      <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 6 }}>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--text)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {row.title}
          </div>
          <div style={{ fontSize: 10.2, color: 'var(--text-muted)', display: 'flex', alignItems: 'center', gap: 5, marginTop: 1 }}>
            <ArgusIcon name="tv" size={10} />
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {activeName || 'ТВ не выбран (автопоиск)'}
            </span>
          </div>
        </div>
        <button
          type="button"
          className="btn-icon"
          style={{ width: 20, height: 20, flexShrink: 0 }}
          onClick={onClose}
          title="Закрыть"
          aria-label="Закрыть меню ТВ"
        >
          <ArgusIcon name="x" size={12} />
        </button>
      </div>

      <button
        type="button"
        className="btn primary"
        style={{ width: '100%', justifyContent: 'space-between', height: 32, padding: '0 10px' }}
        onClick={() => {
          logUiAction('Smart TV', 'ok', 'Отправка на ТВ из поповера', `${row.title} → ${activeName || 'авто'} (${modeInfo.label})`);
          onCastToTv(row, activeUrl || undefined);
          onClose();
        }}
      >
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          <ArgusIcon name="play" size={12} />
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {activeName ? `Отправить на ${activeName}` : 'Найти и отправить на ТВ'}
          </span>
        </span>
        <span
          className="mono"
          style={{
            fontSize: 9.8,
            padding: '1px 5px',
            borderRadius: 4,
            background: 'rgba(255,255,255,0.12)',
            flexShrink: 0,
          }}
          title={modeInfo.isReleaseOverride ? 'Запомнен режим для этого релиза' : 'Текущий режим отправки на ТВ'}
        >
          {modeInfo.label}{modeInfo.isReleaseOverride ? '*' : ''}
        </span>
      </button>

      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5 }}>
        <button
          type="button"
          className={`btn btn-xs${tvListOpen ? ' active' : ''}`}
          style={{ height: 27, justifyContent: 'center' }}
          onClick={handleToggleTvList}
        >
          <ArgusIcon name="layers" size={11} />
          Другой ТВ
        </button>
        <button
          type="button"
          className={`btn btn-xs${report ? ' active' : ''}`}
          style={{ height: 27, justifyContent: 'center' }}
          disabled={checking}
          onClick={() => void handleRunSelfCheck()}
        >
          <ArgusIcon name="check" size={11} />
          {checking ? 'Проверка…' : 'Проверить ТВ'}
        </button>
      </div>

      {tvListOpen && (
        <div
          style={{
            border: '1px solid var(--border)',
            borderRadius: 6,
            background: 'var(--bg-input)',
            padding: 6,
            display: 'flex',
            flexDirection: 'column',
            gap: 4,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
            <span style={{ fontSize: 10.2, color: 'var(--text-dim)', fontWeight: 600 }}>
              Найденные ТВ в сети
            </span>
            <button
              type="button"
              className="btn-icon"
              style={{ width: 20, height: 20 }}
              disabled={scanning}
              onClick={() => void scanTvs()}
              title="Найти ТВ заново"
              aria-label="Найти ТВ заново"
            >
              <ArgusIcon name="refresh" size={11} />
            </button>
          </div>
          {scanning && (
            <div style={{ fontSize: 10.8, color: 'var(--text-muted)', padding: '3px 2px' }}>
              Поиск DLNA и Chromecast…
            </div>
          )}
          {!scanning && tvs.length === 0 && (
            <div style={{ fontSize: 10.6, color: 'var(--text-dim)', padding: '2px 2px' }}>
              {scanError || 'ТВ не найдены. Проверьте, что ПК и ТВ в одной Wi-Fi/LAN сети.'}
            </div>
          )}
          {tvs.length > 0 && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2, maxHeight: 140, overflowY: 'auto' }}>
              {tvs.map((dev) => {
                const selected = dev.control_url === activeUrl;
                return (
                  <button
                    key={dev.control_url}
                    type="button"
                    className="vt-ctx-item"
                    style={{
                      padding: '5px 6px',
                      borderRadius: 4,
                      background: selected ? 'rgba(var(--accent-rgb), 0.14)' : 'transparent',
                      justifyContent: 'space-between',
                      height: 'auto',
                    }}
                    onClick={() => handleSelectTv(dev)}
                  >
                    <span style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', minWidth: 0, textAlign: 'left' }}>
                      <span style={{ fontSize: 11, color: 'var(--text)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: 215 }}>
                        [{dev.protocol === 'cast' ? 'Cast' : 'DLNA'}] {dev.name}
                      </span>
                      {(dev.host_ip || dev.model) && (
                        <span className="mono" style={{ fontSize: 9.6, color: 'var(--text-dim)' }}>
                          {[dev.host_ip, dev.model].filter(Boolean).join(' · ')}
                        </span>
                      )}
                    </span>
                    {selected && <ArgusIcon name="check" size={12} />}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}

      {checkError && (
        <div style={{ fontSize: 10.5, color: 'var(--rose)', background: 'rgba(251,113,133,0.1)', borderRadius: 5, padding: '5px 7px' }}>
          {checkError}
        </div>
      )}

      {report && (
        <div
          style={{
            border: '1px solid var(--border)',
            borderRadius: 6,
            background: 'var(--bg-input)',
            padding: 7,
            display: 'flex',
            flexDirection: 'column',
            gap: 6,
            fontSize: 10.6,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
            <span style={{ fontWeight: 600, color: 'var(--text)' }}>Результат проверки</span>
            <span style={{ color: report.bridge_echo_ok && !report.lan_is_virtual ? 'var(--emerald)' : 'var(--amber)', fontWeight: 600, fontSize: 10.2 }}>
              {report.bridge_echo_ok && !report.lan_is_virtual ? 'Готово' : 'Есть замечания'}
            </span>
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '3px 8px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', gap: 4 }}>
              <span style={{ color: 'var(--text-dim)' }}>LAN:</span>
              <span className="mono tnum" style={{ color: report.lan_is_virtual ? 'var(--amber)' : 'var(--emerald)' }}>
                {report.lan_ip}
              </span>
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', gap: 4 }}>
              <span style={{ color: 'var(--text-dim)' }}>:8091:</span>
              <span className="mono tnum" style={{ color: report.bridge_echo_ok ? 'var(--emerald)' : 'var(--rose)' }}>
                {report.bridge_echo_ok ? `${report.bridge_echo_ms}мс` : 'нет'}
              </span>
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', gap: 4 }}>
              <span style={{ color: 'var(--text-dim)' }}>ffmpeg:</span>
              <span style={{ color: report.ffmpeg_found ? 'var(--emerald)' : 'var(--amber)' }}>
                {report.ffmpeg_found ? 'найден' : 'нет'}
              </span>
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', gap: 4 }}>
              <span style={{ color: 'var(--text-dim)' }}>ТВ:</span>
              <span style={{ color: !activeUrl ? 'var(--text-dim)' : report.tv_reachable ? 'var(--emerald)' : 'var(--amber)' }}>
                {!activeUrl ? 'не выбран' : report.tv_reachable ? 'на связи' : 'молчит'}
              </span>
            </div>
          </div>

          {capItems.length > 0 && (
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 3 }}>
              {capItems.map((c) => (
                <span
                  key={c.label}
                  className="mono"
                  style={{
                    fontSize: 9.4,
                    padding: '1px 4px',
                    borderRadius: 3,
                    border: `1px solid ${c.ok ? 'rgba(52,211,153,0.35)' : 'var(--border)'}`,
                    color: c.ok ? 'var(--emerald)' : 'var(--text-dim)',
                    background: c.ok ? 'rgba(52,211,153,0.08)' : 'transparent',
                  }}
                >
                  {c.label}
                </span>
              ))}
            </div>
          )}

          {report.recommendations.length > 0 && (
            <div style={{ fontSize: 10.1, color: 'var(--text-muted)', lineHeight: 1.35 }}>
              {report.recommendations.slice(0, 2).join(' · ')}
            </div>
          )}

          <button
            type="button"
            className="btn btn-xs accent"
            style={{ width: '100%', justifyContent: 'center', height: 26 }}
            onClick={() => handleApplyRecommended(recMode)}
          >
            {appliedMode === recMode
              ? `Применено: ${MODE_SHORT[recMode]}`
              : `Применить режим: ${MODE_SHORT[recMode]}`}
          </button>
        </div>
      )}

      <div className="vt-ctx-sep" style={{ margin: '1px 0' }} />

      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
        <button
          type="button"
          className="vt-ctx-item"
          style={{ padding: '3px 6px', fontSize: 10.5, color: 'var(--text-muted)', height: 'auto', width: 'auto' }}
          onClick={() => {
            onClose();
            onOpenTvSettings();
          }}
        >
          <ArgusIcon name="settings" size={11} />
          Настройки ТВ…
        </button>
        <span style={{ fontSize: 9.8, color: 'var(--text-dim)' }}>
          Esc — закрыть
        </span>
      </div>
    </div>
  );
};

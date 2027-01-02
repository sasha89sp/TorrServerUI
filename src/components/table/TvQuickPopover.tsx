import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { MediaRow } from '../../types/argus';
import {
  applyDlnaStreamMode,
  buildCanonicalMediaKey,
  getAllCachedDlnaTvs,
  getCachedDlnaTv,
  getDlnaTvProfile,
  getEffectiveDlnaCompat,
  getPreferredDlnaTv,
  parityBridge,
  saveCachedDlnaTv,
  setPreferredDlnaTv,
  type DlnaSelfCheckReport,
  type DlnaTvDevice,
  type TvStreamMode,
} from '../../api/parityBridge';
import { tauriBridge } from '../../api/tauriBridge';
import { tvTransport } from '../../api/tvTransport';
import {
  formatMediaClock,
  getEpisodeItems,
  isLikelySeriesRow,
  parseSavedEpisodeRawIdx,
} from '../../utils/mediaEpisodes';
import { logUiAction } from '../../utils/activityLogger';
import { ArgusIcon } from '../ArgusIcon';

interface TvQuickPopoverProps {
  row: MediaRow;
  anchor: { x: number; y: number };
  savedEpisodeIdx?: number | null;
  savedPositionSecs?: number | null;
  onLoadFiles?: (row: MediaRow) => Promise<void> | void;
  onCastToTv: (
    row: MediaRow,
    preferredControlUrl?: string,
    fileIdxOverride?: number,
    labelOverride?: string,
    startSecsOverride?: number
  ) => void;
  onOpenTvSettings: () => void;
  onToast: (msg: string) => void;
  onClose: () => void;
}

const MODE_SHORT: Record<string, string> = {
  auto: 'Авто',
  direct: 'Direct',
  mpegts: 'MPEG-TS',
  hls: 'HLS',
};

const MODE_OPTIONS: Array<{ value: TvStreamMode; label: string; title: string }> = [
  { value: 'auto', label: 'Авто', title: 'Автовыбор с откатом: Direct → MPEG-TS → HLS' },
  { value: 'direct', label: 'Direct', title: 'Прямой поток без перекодирования (сброс старого HLS)' },
  { value: 'mpegts', label: 'MPEG-TS', title: 'Совместимый поток MPEG-TS через ffmpeg' },
  { value: 'hls', label: 'HLS', title: 'Резервный режим HLS (.m3u8) для сложных релизов' },
];

const SELF_CHECK_CACHE_TTL_MS = 25_000;
const TV_AUTO_SCAN_TTL_MS = 45_000;
const selfCheckCache = new Map<string, { at: number; report: DlnaSelfCheckReport }>();
let lastTvScanAt = 0;

function formatTvTransportState(reachable: boolean, state?: string): { text: string; color: string } {
  if (!reachable) return { text: 'не отвечает', color: 'var(--amber)' };
  const s = (state || '').trim().toUpperCase();
  if (s === 'TRANSITIONING') return { text: 'переключается…', color: 'var(--amber)' };
  if (s === 'PAUSED_PLAYBACK' || s === 'PAUSED') return { text: 'пауза', color: 'var(--amber)' };
  if (s === 'PLAYING') return { text: 'играет', color: 'var(--emerald)' };
  return { text: 'на связи', color: 'var(--emerald)' };
}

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
      name: prefUrl.startsWith('cast://') ? 'Cast ТВ' : prefUrl.startsWith('kodi://') ? 'Kodi ТВ' : 'DLNA ТВ',
      dev: null,
    };
  }
  return { url: '', name: '', dev: null };
}

export const TvQuickPopover: React.FC<TvQuickPopoverProps> = ({
  row,
  anchor,
  savedEpisodeIdx,
  savedPositionSecs,
  onLoadFiles,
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
  const [tvs, setTvs] = useState<DlnaTvDevice[]>(() => {
    const cachedList = getAllCachedDlnaTvs();
    const mapped: DlnaTvDevice[] = cachedList.map((c) => ({
      name: c.name,
      model: c.model,
      manufacturer: c.manufacturer,
      host_ip: c.host_ip,
      location: c.location,
      control_url: c.control_url,
      rendering_control_url: c.rendering_control_url,
      connection_manager_url: c.connection_manager_url,
      is_legacy_tv: c.is_legacy_tv,
      is_samsung: c.is_samsung,
      protocol: c.protocol,
      cast_port: c.cast_port,
    }));
    if (initial.dev && !mapped.some((d) => d.control_url === initial.dev?.control_url)) {
      mapped.unshift(initial.dev);
    }
    return mapped;
  });
  const [scanning, setScanning] = useState(false);
  const [scanError, setScanError] = useState<string | null>(null);
  const [scannedOnce, setScannedOnce] = useState(false);
  const [manualIp, setManualIp] = useState('');
  const [probingIp, setProbingIp] = useState(false);
  const [probeIpError, setProbeIpError] = useState<string | null>(null);

  const [checking, setChecking] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [report, setReport] = useState<DlnaSelfCheckReport | null>(() => {
    if (!initial.url) return null;
    const hit = selfCheckCache.get(initial.url);
    return hit && Date.now() - hit.at < SELF_CHECK_CACHE_TTL_MS ? hit.report : null;
  });
  const [showReportDetails, setShowReportDetails] = useState(false);
  const [showIpGuide, setShowIpGuide] = useState(false);
  const [appliedMode, setAppliedMode] = useState<string | null>(null);
  const autoCheckedUrlRef = useRef<string>('');

  const episodes = useMemo(() => getEpisodeItems(row), [row]);
  const isSeries = useMemo(
    () => isLikelySeriesRow(row) || episodes.length > 1,
    [row, episodes.length]
  );
  const savedRawIdx = useMemo(
    () => parseSavedEpisodeRawIdx(row.resume, episodes, savedEpisodeIdx ?? null),
    [row.resume, episodes, savedEpisodeIdx]
  );
  const [selectedEpRawIdx, setSelectedEpRawIdx] = useState<number | undefined>(() => {
    if (savedRawIdx) return savedRawIdx;
    return episodes[0]?.rawIdx;
  });
  useEffect(() => {
    if (episodes.length === 0) {
      setSelectedEpRawIdx(undefined);
      return;
    }
    setSelectedEpRawIdx((prev) => {
      if (prev && episodes.some((e) => e.rawIdx === prev)) return prev;
      return savedRawIdx ?? episodes[0]?.rawIdx;
    });
  }, [episodes, savedRawIdx]);
  const selectedEp = useMemo(
    () => (selectedEpRawIdx ? episodes.find((e) => e.rawIdx === selectedEpRawIdx) : undefined) || episodes[0],
    [episodes, selectedEpRawIdx]
  );

  const [epSavedPos, setEpSavedPos] = useState<number>(
    typeof savedPositionSecs === 'number' && savedPositionSecs >= 5 ? Math.floor(savedPositionSecs) : 0
  );
  const [resumeChoice, setResumeChoice] = useState<'resume' | 'start'>('resume');
  const [loadingEps, setLoadingEps] = useState(false);

  useEffect(() => {
    if (!tauriBridge.isTauri()) return;
    let alive = true;
    const hash = (row.infohash || '').trim().toLowerCase();
    const epIdx = isSeries ? (selectedEp?.rawIdx ?? savedEpisodeIdx ?? 1) : 0;
    const epFile = isSeries
      ? selectedEp?.fileName || row.files?.[epIdx - 1] || row.files?.[0] || ''
      : row.files?.[0] || '';
    const canonKey = buildCanonicalMediaKey(row, !isSeries, epIdx, epFile);
    if (!hash && !canonKey) {
      setEpSavedPos(0);
      return;
    }
    void parityBridge
      .getMediaEpisodePosition(hash, epIdx, canonKey)
      .then((res) => {
        if (!alive) return;
        const p = res && res.position_secs >= 5 ? Math.floor(res.position_secs) : 0;
        setEpSavedPos(p);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [row, isSeries, selectedEp?.rawIdx, selectedEp?.fileName, savedEpisodeIdx]);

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
  }, [clampPosition, tvListOpen, tvs.length, report, checkError, scanError, scanning, checking, episodes.length, epSavedPos]);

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
    return {
      label,
      selectedMode: compat.streamMode,
      isReleaseOverride: Boolean(hashMode),
      compat,
    };
  }, [activeDev, activeUrl, infohashLow, profileTick]);

  const scanTvs = useCallback(async (silent = false) => {
    if (!tauriBridge.isTauri()) {
      if (!silent) setScanError('Поиск Smart TV доступен в десктопном/мобильном приложении.');
      setScannedOnce(true);
      return;
    }
    setScanning(true);
    if (!silent) setScanError(null);
    logUiAction(
      'Smart TV',
      'ok',
      silent ? 'Автообновление ТВ (поповер)' : 'Быстрый поиск ТВ из поповера',
      row.title
    );
    try {
      const found = await parityBridge.discoverAllTvs(2400);
      lastTvScanAt = Date.now();
      for (const dev of found) {
        saveCachedDlnaTv(dev);
      }
      const merged: DlnaTvDevice[] = [...found];
      for (const c of getAllCachedDlnaTvs()) {
        if (!merged.some((d) => d.control_url === c.control_url)) {
          merged.push({
            name: c.name,
            model: c.model,
            manufacturer: c.manufacturer,
            host_ip: c.host_ip,
            location: c.location,
            control_url: c.control_url,
            rendering_control_url: c.rendering_control_url,
            connection_manager_url: c.connection_manager_url,
            is_legacy_tv: c.is_legacy_tv,
            is_samsung: c.is_samsung,
            protocol: c.protocol,
            cast_port: c.cast_port,
          });
        }
      }
      setTvs(merged);
      setScannedOnce(true);
      if (found.length > 0 && !activeUrl) {
        setActiveUrl(found[0].control_url);
        setActiveDev(found[0]);
        setActiveName(found[0].name || 'Smart TV');
        setPreferredDlnaTv(found[0].control_url, found[0]);
      }
      logUiAction(
        'Smart TV',
        'ok',
        silent ? `Автообновление ТВ: найдено ${found.length}` : `Найдено ТВ: ${found.length}`,
        found.map((f) => f.name).join(', ') || 'пусто'
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (!silent) setScanError(msg);
      setScannedOnce(true);
      logUiAction('Smart TV', 'warn', silent ? 'Ошибка автообновления ТВ (поповер)' : 'Ошибка поиска ТВ из поповера', msg);
    } finally {
      setScanning(false);
    }
  }, [activeUrl, row.title]);

  useEffect(() => {
    if (!tauriBridge.isTauri()) return;
    if (!initial.url) {
      void scanTvs(false);
    } else if (Date.now() - lastTvScanAt >= TV_AUTO_SCAN_TTL_MS) {
      void scanTvs(true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleToggleTvList = () => {
    const next = !tvListOpen;
    setTvListOpen(next);
    if (next && !scanning && (!scannedOnce || Date.now() - lastTvScanAt >= TV_AUTO_SCAN_TTL_MS)) {
      void scanTvs(false);
    }
  };

  const handleSelectTv = (dev: DlnaTvDevice) => {
    setActiveUrl(dev.control_url);
    setActiveDev(dev);
    setActiveName(dev.name || 'Smart TV');
    saveCachedDlnaTv(dev);
    setPreferredDlnaTv(dev.control_url, dev);
    const hit = selfCheckCache.get(dev.control_url);
    setReport(hit && Date.now() - hit.at < SELF_CHECK_CACHE_TTL_MS ? hit.report : null);
    setShowReportDetails(false);
    setCheckError(null);
    setAppliedMode(null);
    setProbeIpError(null);
    setProfileTick((v) => v + 1);
    setTvListOpen(false);
    logUiAction('Smart TV', 'ok', 'Выбран ТВ в поповере', `${dev.name} (${dev.host_ip || dev.protocol || 'dlna'})`);
  };

  const handleProbeByIp = async () => {
    const ip = manualIp.trim();
    if (!ip) return;
    if (!tauriBridge.isTauri()) {
      setProbeIpError('Подключение по IP доступно в приложении.');
      return;
    }
    setProbingIp(true);
    setProbeIpError(null);
    logUiAction('Smart TV', 'ok', 'Ручная проверка ТВ по IP из поповера', ip);
    try {
      const dev = await parityBridge.probeTvByIp(ip);
      setTvs((prev) => [dev, ...prev.filter((d) => d.control_url !== dev.control_url)]);
      handleSelectTv(dev);
      setManualIp('');
      onToast(`Подключён ТВ: ${dev.name}`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setProbeIpError(msg);
    } finally {
      setProbingIp(false);
    }
  };

  const handleRunSelfCheck = useCallback(async (silent = false, force = false) => {
    if (!tauriBridge.isTauri()) {
      if (!silent) setCheckError('Самопроверка DLNA доступна в Tauri-сборке.');
      return;
    }
    if (!silent) {
      setShowReportDetails((prev) => (report && !force ? !prev : true));
    }
    if (!force && activeUrl) {
      const cached = selfCheckCache.get(activeUrl);
      if (cached && Date.now() - cached.at < SELF_CHECK_CACHE_TTL_MS) {
        setReport(cached.report);
        if (!cached.report.bridge_echo_ok || cached.report.lan_is_virtual || !cached.report.tv_reachable) {
          setShowReportDetails(true);
        }
        return;
      }
    }
    setChecking(true);
    setCheckError(null);
    if (!silent) setAppliedMode(null);
    logUiAction(
      'Smart TV',
      'ok',
      silent ? 'Автопроверка ТВ (поповер)' : 'Запуск «Проверить ТВ» из поповера',
      activeName || 'авто'
    );
    try {
      const targetUrl = activeUrl || undefined;
      const rep = await parityBridge.dlnaSelfCheck({
        controlUrl: targetUrl,
        connectionManagerUrl: activeDev?.connection_manager_url,
        location: activeDev?.location,
        isLegacyTv: modeInfo.compat.isLegacyTv,
        isSamsung: modeInfo.compat.isSamsung,
      });
      if (targetUrl) {
        selfCheckCache.set(targetUrl, { at: Date.now(), report: rep });
      }
      setReport(rep);
      if (!silent || !rep.bridge_echo_ok || rep.lan_is_virtual || !rep.tv_reachable) {
        setShowReportDetails(true);
      }
      logUiAction(
        'Smart TV',
        rep.bridge_echo_ok && !rep.lan_is_virtual ? 'ok' : 'warn',
        silent ? 'Итог автопроверки ТВ (поповер)' : 'Результат «Проверить ТВ» (поповер)',
        `lan=${rep.lan_ip} bridge=${rep.bridge_echo_ok ? `${rep.bridge_echo_ms}ms` : 'err'} ffmpeg=${rep.ffmpeg_found} tv=${rep.tv_transport_state || '-'} rec=${rep.recommended_mode}`
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (!silent) {
        setCheckError(msg);
        setShowReportDetails(true);
      }
      logUiAction('Smart TV', 'error', 'Ошибка «Проверить ТВ» (поповер)', msg);
    } finally {
      setChecking(false);
    }
  }, [activeDev?.connection_manager_url, activeDev?.location, activeName, activeUrl, modeInfo.compat.isLegacyTv, modeInfo.compat.isSamsung, report]);

  useEffect(() => {
    if (!activeUrl || !tauriBridge.isTauri()) return;
    if (autoCheckedUrlRef.current === activeUrl) return;
    autoCheckedUrlRef.current = activeUrl;
    void handleRunSelfCheck(true, false);
  }, [activeUrl, handleRunSelfCheck]);

  const handleStopTv = async () => {
    if (!activeUrl) return;
    if (!tauriBridge.isTauri()) {
      onToast('Остановка ТВ доступна в приложении');
      return;
    }
    setStopping(true);
    try {
      await tvTransport.control(activeUrl, 'stop', activeDev?.protocol);
      onToast('ТВ остановлен');
      logUiAction('Smart TV', 'ok', 'Команда «Стоп ТВ» из поповера', activeName || activeUrl);
      void handleRunSelfCheck(true, true);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      onToast(`Не удалось остановить ТВ: ${msg}`);
      logUiAction('Smart TV', 'warn', 'Ошибка «Стоп ТВ» из поповера', `${activeName || activeUrl}: ${msg}`);
    } finally {
      setStopping(false);
    }
  };

  const handleSelectMode = (mode: TvStreamMode, fromRec = false) => {
    applyDlnaStreamMode(activeUrl, mode, infohashLow);
    setAppliedMode(mode);
    setProfileTick((v) => v + 1);
    const label = MODE_SHORT[mode] || mode;
    onToast(`Режим ТВ: ${label}`);
    logUiAction(
      'Smart TV',
      'ok',
      fromRec ? 'Применён рекомендованный режим ТВ' : 'Выбран режим ТВ в поповере',
      `${activeName || 'общий'} → ${label}${infohashLow ? ` (${infohashLow.slice(0, 8)})` : ''}`
    );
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
          <div style={{ fontSize: 10.2, color: 'var(--text-muted)', display: 'flex', alignItems: 'center', gap: 5, marginTop: 2 }}>
            <ArgusIcon name="tv" size={10} />
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {activeName || 'ТВ не выбран (автопоиск)'}
            </span>
            {activeUrl && (checking || report) && (() => {
              if (checking) {
                return (
                  <span style={{ marginLeft: 'auto', fontSize: 9.8, color: 'var(--amber)', whiteSpace: 'nowrap' }}>
                    ● проверка…
                  </span>
                );
              }
              if (!report) return null;
              const st = formatTvTransportState(report.tv_reachable, report.tv_transport_state);
              return (
                <span style={{ marginLeft: 'auto', fontSize: 9.8, color: st.color, fontWeight: 600, whiteSpace: 'nowrap' }}>
                  ● {st.text}
                </span>
              );
            })()}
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

      {(isSeries || epSavedPos >= 5) && (
        <div
          style={{
            display: 'flex',
            flexDirection: 'column',
            gap: 5,
            padding: '5px 7px',
            borderRadius: 6,
            border: '1px solid var(--border)',
            background: 'var(--bg-input)',
          }}
        >
          {isSeries && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
              {episodes.length > 0 ? (
                <select
                  className="argus-select compact"
                  style={{ flex: 1, minWidth: 0, height: 24, fontSize: 10.6 }}
                  value={selectedEp?.rawIdx ?? episodes[0]?.rawIdx ?? 1}
                  onChange={(e) => {
                    const nextIdx = Number(e.target.value);
                    setSelectedEpRawIdx(nextIdx);
                    setResumeChoice('resume');
                  }}
                  aria-label="Выбор серии для отправки на ТВ"
                >
                  {episodes.map((ep) => {
                    const baseName = ep.fileName.split(/[\\/]/).pop() || ep.fileName;
                    return (
                      <option key={ep.rawIdx} value={ep.rawIdx}>
                        {ep.shortLabel} · {baseName}
                      </option>
                    );
                  })}
                </select>
              ) : (
                <span style={{ flex: 1, fontSize: 10.4, color: 'var(--text-dim)' }}>
                  {loadingEps ? 'Загружаю серии…' : 'Список серий не загружен'}
                </span>
              )}
              {onLoadFiles && episodes.length === 0 && (
                <button
                  type="button"
                  className="argus-btn xs"
                  disabled={loadingEps}
                  style={{ height: 23, padding: '0 6px', fontSize: 10 }}
                  onClick={() => {
                    setLoadingEps(true);
                    void Promise.resolve(onLoadFiles(row)).finally(() => setLoadingEps(false));
                  }}
                  title="Загрузить список серий для выбора"
                >
                  <ArgusIcon name="refresh" size={10} />
                  Серии
                </button>
              )}
            </div>
          )}
          {epSavedPos >= 5 && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-muted)', marginRight: 'auto' }}>
                Старт на ТВ:
              </span>
              <button
                type="button"
                className={`argus-btn xs${resumeChoice === 'resume' ? ' accent' : ''}`}
                style={{
                  height: 22,
                  padding: '0 8px',
                  fontSize: 10.2,
                  fontWeight: resumeChoice === 'resume' ? 600 : 400,
                  boxShadow: resumeChoice === 'resume' ? 'inset 0 0 0 1px var(--accent)' : undefined,
                  opacity: resumeChoice === 'resume' ? 1 : 0.72,
                }}
                onClick={() => setResumeChoice('resume')}
              >
                С {formatMediaClock(epSavedPos)}
              </button>
              <button
                type="button"
                className={`argus-btn xs${resumeChoice === 'start' ? ' accent' : ''}`}
                style={{
                  height: 22,
                  padding: '0 8px',
                  fontSize: 10.2,
                  fontWeight: resumeChoice === 'start' ? 600 : 400,
                  boxShadow: resumeChoice === 'start' ? 'inset 0 0 0 1px var(--accent)' : undefined,
                  opacity: resumeChoice === 'start' ? 1 : 0.72,
                }}
                onClick={() => setResumeChoice('start')}
              >
                Сначала
              </button>
            </div>
          )}
        </div>
      )}

      <button
        type="button"
        className="argus-btn primary"
        aria-label={activeName ? `Отправить на ${activeName} (${modeInfo.label})` : `Найти и отправить на ТВ (${modeInfo.label})`}
        style={{ width: '100%', justifyContent: 'space-between', height: 32, padding: '0 10px' }}
        onClick={() => {
          const epIdx = isSeries ? selectedEp?.rawIdx : undefined;
          const epLabel = isSeries ? selectedEp?.shortLabel : undefined;
          const startOverride = epSavedPos >= 5 ? (resumeChoice === 'start' ? 0 : epSavedPos) : undefined;
          logUiAction(
            'Smart TV',
            'ok',
            'Отправка на ТВ из поповера',
            `${row.title}${epLabel ? ` (${epLabel})` : ''} → ${activeName || 'авто'} (${modeInfo.label}${startOverride === 0 ? ', сначала' : startOverride ? `, с ${formatMediaClock(startOverride)}` : ''})`
          );
          onCastToTv(row, activeUrl || undefined, epIdx, epLabel, startOverride);
          onClose();
        }}
      >
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          <ArgusIcon name="play" size={12} />
          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {activeName ? `Отправить на ${activeName}` : 'Найти и отправить на ТВ'}
          </span>
        </span>
        {' '}
        <span
          className="mono"
          style={{
            fontSize: 9.8,
            padding: '1px 6px',
            borderRadius: 4,
            background: 'rgba(var(--accent-rgb), 0.18)',
            border: '1px solid rgba(var(--accent-rgb), 0.45)',
            color: 'var(--accent)',
            fontWeight: 600,
            flexShrink: 0,
            marginLeft: 6,
          }}
          title={modeInfo.isReleaseOverride ? 'Запомнен режим для этого релиза' : 'Текущий режим отправки на ТВ'}
        >
          {modeInfo.label}{modeInfo.isReleaseOverride ? '*' : ''}
        </span>
      </button>

      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 4 }}>
        <button
          type="button"
          className={`argus-btn xs${tvListOpen ? ' active' : ''}`}
          style={{
            height: 27,
            justifyContent: 'center',
            padding: '0 5px',
            fontSize: 10.4,
            fontWeight: tvListOpen ? 600 : 400,
          }}
          onClick={handleToggleTvList}
          title="Выбрать другой телевизор или подключить по IP"
        >
          <ArgusIcon name="layers" size={11} />
          Другой ТВ
        </button>
        <button
          type="button"
          className={`argus-btn xs${showReportDetails ? ' active' : ''}`}
          style={{
            height: 27,
            justifyContent: 'center',
            padding: '0 5px',
            fontSize: 10.4,
            fontWeight: showReportDetails ? 600 : 400,
          }}
          disabled={checking}
          onClick={() => void handleRunSelfCheck(false, true)}
          title="Проверить связь, LAN и поддерживаемые форматы ТВ"
        >
          <ArgusIcon name="check" size={11} />
          {checking ? 'Тест…' : 'Тест ТВ'}
        </button>
        <button
          type="button"
          className={`argus-btn xs${activeUrl ? ' rose' : ''}`}
          style={{ height: 27, justifyContent: 'center', padding: '0 5px', fontSize: 10.4 }}
          disabled={!activeUrl || stopping}
          onClick={() => void handleStopTv()}
          title="Остановить текущее воспроизведение на ТВ (снимает зависание TRANSITIONING)"
        >
          <ArgusIcon name="stop" size={10} />
          {stopping ? 'Стоп…' : 'Стоп ТВ'}
        </button>
      </div>

      <div
        role="group"
        aria-label="Режим отправки на ТВ"
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(4, minmax(0, 1fr))',
          gap: 3,
          padding: 2,
          borderRadius: 6,
          background: 'var(--bg-input)',
          border: '1px solid var(--border)',
        }}
      >
        {MODE_OPTIONS.map((opt) => {
          const active = modeInfo.selectedMode === opt.value;
          return (
            <button
              key={opt.value}
              type="button"
              className={`argus-btn xs${active ? ' accent' : ''}`}
              title={opt.title}
              style={{
                height: 24,
                padding: '0 3px',
                fontSize: 10.2,
                fontWeight: active ? 600 : 400,
                justifyContent: 'center',
                borderColor: active ? 'var(--accent)' : 'transparent',
                background: active ? 'rgba(var(--accent-rgb), 0.18)' : 'transparent',
                color: active ? 'var(--accent)' : 'var(--text-muted)',
                boxShadow: active ? 'inset 0 0 0 1px rgba(var(--accent-rgb), 0.35)' : undefined,
              }}
              onClick={() => handleSelectMode(opt.value)}
            >
              {opt.label}
            </button>
          );
        })}
      </div>

      {!checking && activeUrl && report && !report.tv_reachable && !tvListOpen && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 6,
            padding: '5px 7px',
            borderRadius: 6,
            background: 'rgba(245,158,11,0.1)',
            border: '1px solid rgba(245,158,11,0.34)',
            fontSize: 10.2,
            color: 'var(--amber)',
          }}
        >
          <span style={{ minWidth: 0 }}>Выбранный ТВ не в сети</span>
          <button
            type="button"
            className="argus-btn xs accent"
            style={{ height: 22, padding: '0 7px', fontSize: 10, flexShrink: 0 }}
            onClick={() => {
              setTvListOpen(true);
              if (!scanning) void scanTvs();
            }}
          >
            Выбрать другой ТВ
          </button>
        </div>
      )}

      {tvListOpen && (
        <div
          style={{
            border: '1px solid var(--border)',
            borderRadius: 6,
            background: 'var(--bg-input)',
            padding: 6,
            display: 'flex',
            flexDirection: 'column',
            gap: 5,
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
                      background: selected ? 'rgba(var(--accent-rgb), 0.16)' : 'transparent',
                      border: selected ? '1px solid rgba(var(--accent-rgb), 0.45)' : '1px solid transparent',
                      justifyContent: 'space-between',
                      height: 'auto',
                    }}
                    onClick={() => handleSelectTv(dev)}
                  >
                    <span style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', minWidth: 0, textAlign: 'left' }}>
                      <span style={{ fontSize: 11, color: selected ? 'var(--accent)' : 'var(--text)', fontWeight: selected ? 600 : 400, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: 215 }}>
                        [{dev.protocol === 'cast' ? 'Cast' : dev.protocol === 'kodi' ? 'Kodi' : 'DLNA'}] {dev.name}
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

          <div style={{ display: 'flex', alignItems: 'center', gap: 4, paddingTop: 2, borderTop: '1px solid var(--border-soft)' }}>
            <input
              type="text"
              className="argus-inp mono"
              value={manualIp}
              onChange={(e) => {
                setManualIp(e.target.value);
                if (probeIpError) setProbeIpError(null);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void handleProbeByIp();
                }
              }}
              placeholder="IP[:порт] (напр. 192.168.1.45)"
              style={{ flex: 1, minWidth: 0, height: 24, fontSize: 10.4, padding: '0 6px' }}
              aria-label="IP-адрес телевизора"
            />
            <button
              type="button"
              className="argus-btn xs accent"
              disabled={probingIp || !manualIp.trim()}
              style={{ height: 24, padding: '0 8px', fontSize: 10.2 }}
              onClick={() => void handleProbeByIp()}
              title="Проверить Chromecast (:8009), DLNA и Kodi (:8080) по указанному IP"
            >
              {probingIp ? '…' : 'По IP'}
            </button>
          </div>
          {probeIpError && (
            <div style={{ fontSize: 10, color: 'var(--amber)', lineHeight: 1.35, padding: '2px 2px 0' }}>
              {probeIpError}
            </div>
          )}
          <div style={{ paddingTop: 2 }}>
            <button
              type="button"
              className="vt-ctx-item"
              style={{ padding: '2px 2px', fontSize: 10, color: 'var(--text-dim)', height: 'auto', width: '100%', justifyContent: 'space-between' }}
              onClick={() => setShowIpGuide((v) => !v)}
            >
              <span>Как подключить ТВ без Лампы?</span>
              <span>{showIpGuide ? '▲' : '▼'}</span>
            </button>
            {showIpGuide && (
              <div style={{ fontSize: 9.8, color: 'var(--text-muted)', lineHeight: 1.4, padding: '4px 5px', borderRadius: 4, background: 'rgba(255,255,255,0.03)', marginTop: 2 }}>
                <div><strong>Kodi</strong>: Службы → Управление → «Разрешить управление по HTTP» (порт <span className="mono">8080</span>, без пароля) или UPnP.</div>
                <div><strong>BubbleUPnP</strong>: открыть на ТВ — появится Local Renderer (DLNA). Важно: разрешить <em>Настройки &gt; Приложения &gt; Доступ приложений &gt; Показывать поверх других приложений</em>.</div>
                <div><strong>AirScreen / CastReceiver</strong>: запустить на ТВ — примет Cast (<span className="mono">:8009</span>).</div>
              </div>
            )}
          </div>
        </div>
      )}

      {checkError && (
        <div style={{ fontSize: 10.5, color: 'var(--rose)', background: 'rgba(251,113,133,0.1)', borderRadius: 5, padding: '5px 7px' }}>
          {checkError}
        </div>
      )}

      {report && showReportDetails && (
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
              {(() => {
                if (!activeUrl) {
                  return <span style={{ color: 'var(--text-dim)' }}>не выбран</span>;
                }
                const st = formatTvTransportState(report.tv_reachable, report.tv_transport_state);
                return <span style={{ color: st.color }}>{st.text}</span>;
              })()}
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
            className="argus-btn xs accent"
            style={{ width: '100%', justifyContent: 'center', height: 26, fontWeight: 600 }}
            onClick={() => handleSelectMode(recMode, true)}
          >
            {appliedMode === recMode
              ? `Применено: ${MODE_SHORT[recMode]}`
              : `Применить режим: ${MODE_SHORT[recMode]}`}
          </button>
        </div>
      )}

      {/bubbleupnp/i.test(activeName) && (
        <div
          style={{
            fontSize: 9.8,
            color: 'var(--amber)',
            background: 'rgba(245,158,11,0.09)',
            border: '1px solid rgba(245,158,11,0.3)',
            borderRadius: 5,
            padding: '5px 7px',
            lineHeight: 1.38,
          }}
        >
          <strong>Памятка BubbleUPnP:</strong> на ТВ должно быть включено{' '}
          <em>Настройки &gt; Приложения &gt; Доступ приложений &gt; Показывать поверх других приложений</em>{' '}
          (иначе ТВ вернёт 501; можно выдать в 1 клик по ADB в «Настройки → Lampa ТВ»).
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

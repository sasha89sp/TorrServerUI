import React, { useEffect, useMemo, useRef, useState } from 'react';
import { computeSummaryChips, formatGb } from '../data/summaryRegistry';
import { headerContextRu } from '../data/tablePresets';
import {
  resolveTopStatusSection,
  type TopStatusConfig,
  type TopStatusSection,
} from '../data/topStatusRegistry';
import type { DesignConfig, LayoutConfig, LiveTelemetry, MediaRow, TabId } from '../types/argus';
import type { TableV2Config } from '../types/tableV2';
import { logUiAction } from '../utils/activityLogger';
import { ArgusIcon } from './ArgusIcon';
import type { LampaSortStatusBadge } from './BottomStatusBar';
import { UiStatusWidget } from './primitives/UiStatusWidget';
import { UiSurface } from './primitives/UiSurface';
import {
  ActivePlaylistWidget,
  type ActivePlaylistControl,
} from './workspace/ActivePlaylistWidget';
import {
  ActiveTopFeedWidget,
  type ActiveTopFeedControl,
} from './workspace/ActiveTopFeedWidget';
import {
  FormatMixTile,
  GaugeTile,
  LampaTvTile,
  MetricTile,
  RatingsTile,
} from './workspace/TopStatusWidgets';
import { ModuleVpnToggle, resolveModuleVpnKeyFromTab } from './workspace/ModuleVpnToggle';
import { SpeedTopTile } from './workspace/SpeedTrafficWidget';
import { ThemeQuickToggle } from './workspace/ThemeQuickToggle';
import { VpnSpeedTopTile } from './workspace/VpnTrafficWidget';

interface HeaderStatusBarProps {
  activeTab: TabId;
  rows: MediaRow[];
  selectedIds: Set<string>;
  tableConfig: TableV2Config;
  telemetry: LiveTelemetry;
  speedHistory: number[];
  ulSpeedHistory?: number[];
  vpnSpeedHistory?: number[];
  ecoMode: boolean;
  design: DesignConfig;
  layout: LayoutConfig;
  topStatusConfig: TopStatusConfig;
  onOpenTopStatusModal: () => void;
  onOpenHeaderModal: () => void;
  onOpenTableModal: () => void;
  onOpenTracePopover: () => void;
  onHideSlot?: () => void;
  forceHidden?: boolean;
  humWidgetNodes?: {
    proxy?: React.ReactNode;
    engine?: React.ReactNode;
    buffer?: React.ReactNode;
  };
  libreGetWidgetNodes?: {
    queue?: React.ReactNode;
    ytdlp?: React.ReactNode;
    bridge?: React.ReactNode;
  };
  editMode: boolean;
  searchFeedMode?: 'top24' | 'query';
  searchQuery?: string;
  onUpdateDesign?: (next: DesignConfig) => void;
  onToast?: (msg: string) => void;
  lampaSortStatus?: LampaSortStatusBadge;
  onOpenLampaSettings?: () => void;
  onOpenVpnSettings?: () => void;
  onToggleAwg?: () => void;
  onOpenEngineSettings?: () => void;
  onOpenDiagnostics?: () => void;
  activePlaylistControl?: ActivePlaylistControl;
  moviesTopControl?: ActiveTopFeedControl;
  downloadsTopControl?: ActiveTopFeedControl;
  libreGetTopControl?: ActiveTopFeedControl;
  onReorderWidgets?: (section: TopStatusSection, nextIds: string[]) => void;
}

const SEMANTIC_TONE: Record<number, 'default' | 'emerald' | 'accent' | 'amber' | 'rose'> = {
  0: 'default',
  1: 'emerald',
  2: 'accent',
  3: 'amber',
  4: 'default',
  5: 'rose',
};

export const HeaderStatusBar: React.FC<HeaderStatusBarProps> = ({
  activeTab,
  rows,
  selectedIds,
  telemetry,
  speedHistory,
  ulSpeedHistory = [],
  vpnSpeedHistory = [],
  ecoMode,
  design,
  layout,
  topStatusConfig,
  onOpenTopStatusModal,
  onOpenHeaderModal,
  onOpenTableModal,
  onOpenTracePopover,
  onHideSlot,
  forceHidden = false,
  humWidgetNodes,
  libreGetWidgetNodes,
  editMode,
  searchFeedMode,
  searchQuery,
  onUpdateDesign,
  onToast,
  lampaSortStatus,
  onOpenLampaSettings,
  onOpenVpnSettings,
  onToggleAwg,
  onOpenEngineSettings,
  onOpenDiagnostics,
  activePlaylistControl,
  moviesTopControl,
  downloadsTopControl,
  libreGetTopControl,
  onReorderWidgets,
}) => {
  const section = resolveTopStatusSection(activeTab) ?? 'settings';
  const vpnModule = resolveModuleVpnKeyFromTab(activeTab) ?? 'movies';

  const barRef = useRef<HTMLDivElement | null>(null);
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [dropTarget, setDropTarget] = useState<{ id: string; side: 'before' | 'after' } | null>(null);
  const dragStateRef = useRef<{
    id: string;
    startX: number;
    active: boolean;
    drop: { id: string; side: 'before' | 'after' } | null;
  } | null>(null);
  const suppressClickUntilRef = useRef(0);

  const stats = useMemo(() => {
    let flacCnt = 0;
    let mp3Cnt = 0;
    let otherCnt = 0;
    let kpSum = 0;
    let kpCnt = 0;
    let imdbSum = 0;
    let imdbCnt = 0;
    let progSum = 0;
    for (const r of rows) {
      const q = (r.quality || '').toUpperCase();
      if (q.includes('FLAC')) flacCnt += 1;
      else if (q.includes('MP3')) mp3Cnt += 1;
      else otherCnt += 1;
      if (r.kp && r.kp > 0) {
        kpSum += r.kp;
        kpCnt += 1;
      }
      if (r.imdb && r.imdb > 0) {
        imdbSum += r.imdb;
        imdbCnt += 1;
      }
      progSum += Math.max(0, Math.min(100, r.progress || 0));
    }
    return {
      flacCnt,
      mp3Cnt,
      otherCnt,
      kpAvg: kpCnt > 0 ? kpSum / kpCnt : null,
      imdbAvg: imdbCnt > 0 ? imdbSum / imdbCnt : null,
      avgProgress: rows.length > 0 ? progSum / rows.length : 0,
    };
  }, [rows]);

  const activeIds = topStatusConfig.perSection[section] ?? [];
  const activeIdsRef = useRef(activeIds);
  activeIdsRef.current = activeIds;
  const sectionRef = useRef(section);
  sectionRef.current = section;
  const onReorderRef = useRef(onReorderWidgets);
  onReorderRef.current = onReorderWidgets;

  const dragCleanupRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    return () => {
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
      dragStateRef.current = null;
    };
  }, []);

  const chipMap = useMemo(() => {
    const computed = computeSummaryChips(
      {
        rows,
        selectedIds,
        freeDiskGb: telemetry.free_disk_gb,
        ecoMode,
        engineProxyLabel: `${telemetry.online ? 'MatriX ON' : 'MatriX OFF'} · ${
          telemetry.tor_on
            ? 'Tor ON'
            : telemetry.awg_mode === 'on'
              ? 'AWG ON'
              : telemetry.awg_mode === 'off'
                ? 'Прямой'
                : 'AWG Auto'
        }`,
        ramCacheMb: telemetry.cache_bytes / (1024 * 1024),
      },
      activeIds
    );
    return new Map(computed.map((c) => [c.key, c]));
  }, [
    rows,
    selectedIds,
    telemetry.free_disk_gb,
    telemetry.online,
    telemetry.tor_on,
    telemetry.awg_mode,
    telemetry.cache_bytes,
    ecoMode,
    activeIds,
  ]);

  if (forceHidden || !layout.zones.header_status.visible) return null;

  const gridMode =
    layout.zones.header_status.grid === 'inherit'
      ? design.grid.mode
      : layout.zones.header_status.grid;

  const ramMb = telemetry.cache_bytes / (1024 * 1024);
  const ramPct = Math.min(100, (ramMb / 128) * 100);
  const diskFree = telemetry.free_disk_gb;
  const diskPct = Math.min(100, (diskFree / Math.max(100, diskFree + 50)) * 100);
  const isCards = topStatusConfig.mode === 'cards';

  const handleWidgetPointerDown = (id: string, e: React.PointerEvent<HTMLDivElement>) => {
    if (!onReorderRef.current) return;
    if (e.pointerType !== 'mouse' || e.button !== 0) return;

    const state = {
      id,
      startX: e.clientX,
      active: false,
      drop: null as { id: string; side: 'before' | 'after' } | null,
    };
    dragStateRef.current = state;

    const onMove = (ev: PointerEvent) => {
      const cur = dragStateRef.current;
      if (!cur) return;
      if (!cur.active) {
        if (Math.abs(ev.clientX - cur.startX) < 6) return;
        cur.active = true;
        setDraggingId(cur.id);
      }
      const container = barRef.current;
      if (!container) return;
      const items = Array.from(container.querySelectorAll<HTMLElement>('[data-top-widget-id]')).filter(
        (el) => el.dataset.topWidgetId !== cur.id
      );
      if (items.length === 0) {
        cur.drop = null;
        setDropTarget(null);
        return;
      }
      let nextDrop: { id: string; side: 'before' | 'after' } = {
        id: items[items.length - 1].dataset.topWidgetId!,
        side: 'after',
      };
      for (const el of items) {
        const rect = el.getBoundingClientRect();
        const midX = rect.left + rect.width / 2;
        if (ev.clientX < midX) {
          nextDrop = { id: el.dataset.topWidgetId!, side: 'before' };
          break;
        }
      }
      cur.drop = nextDrop;
      setDropTarget((prev) =>
        prev && prev.id === nextDrop.id && prev.side === nextDrop.side ? prev : nextDrop
      );
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', cleanup);
      dragCleanupRef.current = null;
      dragStateRef.current = null;
      setDraggingId(null);
      setDropTarget(null);
    };
    dragCleanupRef.current?.();
    dragCleanupRef.current = cleanup;

    const onUp = () => {
      const cur = dragStateRef.current;
      cleanup();
      if (!cur || !cur.active) return;
      suppressClickUntilRef.current = Date.now() + 180;
      if (!cur.drop) return;
      const list = activeIdsRef.current;
      const fromIdx = list.indexOf(cur.id);
      if (fromIdx < 0) return;
      const without = list.filter((x) => x !== cur.id);
      const targetIdx = without.indexOf(cur.drop.id);
      if (targetIdx < 0) return;
      const insertAt = cur.drop.side === 'before' ? targetIdx : targetIdx + 1;
      const next = [...without];
      next.splice(insertAt, 0, cur.id);
      if (next.every((v, i) => v === list[i])) return;
      logUiAction(
        'Виджеты',
        'ok',
        'Переставлен виджет верхнего статус-бара',
        `${sectionRef.current}: ${cur.id} → ${cur.drop.side}:${cur.drop.id} (pos ${insertAt})`
      );
      onReorderRef.current?.(sectionRef.current, next);
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', cleanup);
  };

  const handleWidgetClickCapture = (e: React.MouseEvent<HTMLDivElement>) => {
    if (Date.now() < suppressClickUntilRef.current) {
      e.preventDefault();
      e.stopPropagation();
    }
  };

  const renderWidget = (id: string): React.ReactNode => {
    if (id === 'active_playlist') {
      if (!activePlaylistControl) return null;
      return <ActivePlaylistWidget control={activePlaylistControl} variant={isCards ? 'card' : 'chip'} />;
    }
    if (id === 'movies_top') {
      if (!moviesTopControl) return null;
      return (
        <ActiveTopFeedWidget
          control={moviesTopControl}
          variant={isCards ? 'card' : 'chip'}
          logAction="Топы и подборки фильмов (верхний статус-бар)"
        />
      );
    }
    if (id === 'downloads_top') {
      if (!downloadsTopControl) return null;
      return (
        <ActiveTopFeedWidget
          control={downloadsTopControl}
          variant={isCards ? 'card' : 'chip'}
          logAction="Топы RuTor в оффлайн загрузках (верхний статус-бар)"
        />
      );
    }
    if (id === 'libreget_top') {
      if (!libreGetTopControl) return null;
      return (
        <ActiveTopFeedWidget
          control={libreGetTopControl}
          variant={isCards ? 'card' : 'chip'}
          logAction="Топы и подборки LibreGet (верхний статус-бар)"
        />
      );
    }
    if (id === 'module_vpn') {
      return <ModuleVpnToggle module={vpnModule} variant={isCards ? 'card' : 'chip'} onToast={onToast} />;
    }
    if (id === 'theme_toggle') {
      if (!onUpdateDesign) return null;
      return (
        <ThemeQuickToggle
          design={design}
          variant={isCards ? 'card' : 'chip'}
          onUpdateDesign={onUpdateDesign}
          onToast={onToast}
        />
      );
    }
    if (id === 'context_status') {
      return (
        <UiStatusWidget
          dot
          tone={telemetry.online ? 'emerald' : 'amber'}
          value={headerContextRu(activeTab, rows.length, searchFeedMode, searchQuery)}
          onClick={onOpenTracePopover}
          title="Открыть мини-лог операций"
        />
      );
    }
    if (id === 'hum_proxy') return humWidgetNodes?.proxy ?? null;
    if (id === 'hum_engine') return humWidgetNodes?.engine ?? null;
    if (id === 'hum_buffer') return humWidgetNodes?.buffer ?? null;
    if (id === 'lg_queue') return libreGetWidgetNodes?.queue ?? null;
    if (id === 'lg_ytdlp') return libreGetWidgetNodes?.ytdlp ?? null;
    if (id === 'lg_bridge') return libreGetWidgetNodes?.bridge ?? null;

    if (isCards) {
      if (id === 'speed_chart') {
        return (
          <SpeedTopTile
            telemetry={telemetry}
            speedHistory={speedHistory}
            ulHistory={ulSpeedHistory}
            onOpenEngineSettings={onOpenEngineSettings}
            onOpenDiagnostics={onOpenDiagnostics}
            onToast={onToast}
          />
        );
      }
      if (id === 'vpn_speed_chart') {
        return (
          <VpnSpeedTopTile
            telemetry={telemetry}
            vpnSpeedHistory={vpnSpeedHistory}
            vpnModule={vpnModule}
            onToggleVpn={onToggleAwg}
            onOpenVpnSettings={onOpenVpnSettings}
            onToast={onToast}
          />
        );
      }
      if (id === 'disk_gauge') {
        return <GaugeTile label="Свободно" value={formatGb(diskFree)} pct={diskPct} color="var(--emerald)" />;
      }
      if (id === 'ram_gauge') {
        return <GaugeTile label="Кэш RAM" value={`${ramMb.toFixed(0)} МБ`} pct={ramPct} color="var(--accent)" />;
      }
      if (id === 'progress_bar') {
        return (
          <GaugeTile
            label="Прогресс"
            value={`${Math.round(stats.avgProgress)}%`}
            pct={stats.avgProgress}
            color="var(--accent)"
          />
        );
      }
      if (id === 'format_mix') {
        return <FormatMixTile flacCnt={stats.flacCnt} mp3Cnt={stats.mp3Cnt} otherCnt={stats.otherCnt} />;
      }
      if (id === 'ratings_spark') {
        return <RatingsTile kpAvg={stats.kpAvg} imdbAvg={stats.imdbAvg} />;
      }
      if (id === 'lampa_tv') {
        return (
          <LampaTvTile
            shortValue={lampaSortStatus?.shortValue ?? 'Все · Новые ↓'}
            isFallback={Boolean(lampaSortStatus?.isFallback)}
            detailText={
              lampaSortStatus?.detailText ||
              'Сортировка Lampa TV (:8091): Все раздачи · По дате (новые → старые). Аудио-раздачи скрываются на ТВ автоматически. Нажмите для настроек.'
            }
            onClick={onOpenLampaSettings}
          />
        );
      }
      const c = chipMap.get(id);
      if (!c) return null;
      return <MetricTile label={c.label} value={c.value} tone={SEMANTIC_TONE[c.semantic] || 'default'} />;
    }

    // Slim mode (~26 px)
    if (id === 'speed_chart') {
      return (
        <SpeedTopTile
          telemetry={telemetry}
          speedHistory={speedHistory}
          ulHistory={ulSpeedHistory}
          onOpenEngineSettings={onOpenEngineSettings}
          onOpenDiagnostics={onOpenDiagnostics}
          onToast={onToast}
          slim
        />
      );
    }
    if (id === 'vpn_speed_chart') {
      return (
        <VpnSpeedTopTile
          telemetry={telemetry}
          vpnSpeedHistory={vpnSpeedHistory}
          vpnModule={vpnModule}
          onToggleVpn={onToggleAwg}
          onOpenVpnSettings={onOpenVpnSettings}
          onToast={onToast}
          slim
        />
      );
    }
    if (id === 'disk_gauge') {
      return <UiStatusWidget label="Диск" value={formatGb(diskFree)} tone="emerald" />;
    }
    if (id === 'ram_gauge') {
      return <UiStatusWidget label="Кэш RAM" value={`${ramMb.toFixed(0)} МБ`} tone="accent" />;
    }
    if (id === 'progress_bar') {
      return <UiStatusWidget label="Прогресс" value={`${Math.round(stats.avgProgress)}%`} tone="accent" />;
    }
    if (id === 'format_mix') {
      return <UiStatusWidget label="Форматы" value={`FLAC ${stats.flacCnt} · MP3 ${stats.mp3Cnt}`} />;
    }
    if (id === 'ratings_spark') {
      return (
        <UiStatusWidget
          label="КП / IMDb"
          value={`${stats.kpAvg ? stats.kpAvg.toFixed(1) : '—'} / ${stats.imdbAvg ? stats.imdbAvg.toFixed(1) : '—'}`}
          tone="amber"
        />
      );
    }
    if (id === 'lampa_tv') {
      const val = lampaSortStatus?.shortValue ?? 'Все · Новые ↓';
      const isFb = Boolean(lampaSortStatus?.isFallback);
      const toneColor = isFb ? 'var(--amber)' : 'var(--accent)';
      const tip =
        lampaSortStatus?.detailText ||
        'Сортировка Lampa TV (:8091): Все раздачи · По дате (новые → старые). Аудио-раздачи скрываются на ТВ автоматически. Нажмите для настроек.';
      return (
        <button
          type="button"
          className="sb-chip clickable"
          onClick={onOpenLampaSettings}
          title={tip}
          data-log-action="Статус Lampa TV (верхний статус-бар)"
          style={{ gap: 5 }}
        >
          <span style={{ color: toneColor, display: 'inline-flex', alignItems: 'center' }}>
            <ArgusIcon name="tv" size={12} />
          </span>
          <span>Lampa:</span>
          <strong className="tnum" style={{ color: toneColor }}>
            {val}
          </strong>
        </button>
      );
    }
    const c = chipMap.get(id);
    if (!c) return null;
    return <UiStatusWidget label={c.label} value={c.value} tone={SEMANTIC_TONE[c.semantic] || 'default'} />;
  };

  return (
    <UiSurface
      className={`z4-bar${draggingId ? ' is-reordering-widgets' : ''}`}
      gridMode={gridMode}
      editable={editMode}
      style={
        isCards
          ? {
              height: 64,
              minHeight: 64,
              padding: '6px 10px',
              gap: 6,
              alignItems: 'center',
              overflow: 'hidden',
            }
          : { overflow: 'hidden' }
      }
    >
      <div
        ref={barRef}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          flex: 1,
          minWidth: 0,
          overflowX: 'auto',
          overflowY: 'hidden',
          paddingRight: 6,
          scrollbarWidth: 'none',
        }}
      >
        {topStatusConfig.showHeaderBtn && (
          <button
            type="button"
            className="sb-chip clickable gear-btn"
            onClick={onOpenHeaderModal}
            title="Настроить шапку и панели в Настройках"
          >
            <ArgusIcon name="gear" size={12} />
            <span>Шапка</span>
          </button>
        )}
        {topStatusConfig.showTableBtn && (
          <button
            type="button"
            className="sb-chip clickable gear-btn"
            onClick={onOpenTableModal}
            title="Настроить таблицу в Настройках"
          >
            <ArgusIcon name="table" size={12} />
            <span>Таблица</span>
          </button>
        )}

        {activeIds.map((id) => {
          const node = renderWidget(id);
          if (!node) return null;
          const isDragging = draggingId === id;
          const dropBefore = dropTarget?.id === id && dropTarget.side === 'before';
          const dropAfter = dropTarget?.id === id && dropTarget.side === 'after';
          return (
            <div
              key={id}
              data-top-widget-id={id}
              className={`top-widget-drag-item${isDragging ? ' dragging' : ''}${
                dropBefore ? ' drop-before' : ''
              }${dropAfter ? ' drop-after' : ''}`}
              onPointerDown={(e) => handleWidgetPointerDown(id, e)}
              onClickCapture={handleWidgetClickCapture}
            >
              {node}
            </div>
          );
        })}
      </div>

      <div
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 4,
          flexShrink: 0,
          paddingLeft: 8,
          paddingRight: 2,
          borderLeft: '1px solid var(--border-soft)',
          background: 'var(--bg-thead)',
          zIndex: 4,
        }}
      >
        <button
          type="button"
          className="btn-icon gear-btn"
          style={{ width: 24, height: 24, flexShrink: 0 }}
          onClick={onOpenTopStatusModal}
          title="Настроить статус-бар, графики, шапку и таблицу в Настройках"
        >
          <ArgusIcon name="gear" size={13} />
        </button>
        {onHideSlot && (
          <button
            type="button"
            className="slot-hide-btn"
            style={{ flexShrink: 0 }}
            onClick={onHideSlot}
            title="Скрыть виджеты на этой вкладке"
          >
            Скрыть
          </button>
        )}
      </div>
    </UiSurface>
  );
};

import React, { useMemo } from 'react';
import { computeSummaryChips } from '../data/summaryRegistry';
import { headerContextRu } from '../data/tablePresets';
import type { DesignConfig, LayoutConfig, LiveTelemetry, MediaRow, TabId } from '../types/argus';
import type { TableV2Config } from '../types/tableV2';
import { ArgusIcon } from './ArgusIcon';
import { UiStatusWidget } from './primitives/UiStatusWidget';
import { UiSurface } from './primitives/UiSurface';

interface HeaderStatusBarProps {
  activeTab: TabId;
  rows: MediaRow[];
  selectedIds: Set<string>;
  tableConfig: TableV2Config;
  telemetry: LiveTelemetry;
  ecoMode: boolean;
  design: DesignConfig;
  layout: LayoutConfig;
  onOpenHeaderModal: () => void;
  onOpenTableModal: () => void;
  onOpenTracePopover: () => void;
  editMode: boolean;
  searchFeedMode?: 'top24' | 'query';
  searchQuery?: string;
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
  tableConfig,
  telemetry,
  ecoMode,
  design,
  layout,
  onOpenHeaderModal,
  onOpenTableModal,
  onOpenTracePopover,
  editMode,
  searchFeedMode,
  searchQuery,
}) => {
  const chips = useMemo(() => {
    if (!tableConfig.showSummary) return [];
    return computeSummaryChips(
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
      tableConfig.enabledSummaries
    );
  }, [rows, selectedIds, tableConfig.showSummary, tableConfig.enabledSummaries, telemetry, ecoMode]);

  if (!layout.zones.header_status.visible) return null;
  const gridMode =
    layout.zones.header_status.grid === 'inherit'
      ? design.grid.mode
      : layout.zones.header_status.grid;

  return (
    <UiSurface className="z4-bar" gridMode={gridMode} editable={editMode}>
      <button
        type="button"
        className="sb-chip clickable gear-btn"
        onClick={onOpenHeaderModal}
        title="Настроить шапку (15 виджетов)"
      >
        <ArgusIcon name="gear" size={12} />
        <span>Шапка</span>
      </button>
      <button
        type="button"
        className="sb-chip clickable gear-btn"
        onClick={onOpenTableModal}
        title="Настроить таблицу (138 столбцов и 26 сводок)"
      >
        <ArgusIcon name="table" size={12} />
        <span>Таблица</span>
      </button>

      {chips.map((chip) => (
        <UiStatusWidget
          key={chip.key}
          label={chip.label}
          value={chip.value}
          tone={SEMANTIC_TONE[chip.semantic] || 'default'}
        />
      ))}

      <div style={{ flex: 1, minWidth: 12 }} />
      <UiStatusWidget
        dot
        tone="emerald"
        value={headerContextRu(activeTab, rows.length, searchFeedMode, searchQuery)}
        onClick={onOpenTracePopover}
        title="Открыть мини-лог операций"
      />
    </UiSurface>
  );
};

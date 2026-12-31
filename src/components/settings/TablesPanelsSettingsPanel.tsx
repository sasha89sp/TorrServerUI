import React, { useEffect, useState } from 'react';
import {
  resolveTopStatusSection,
  type TopStatusConfig,
} from '../../data/topStatusRegistry';
import type { LayoutConfig, TabId } from '../../types/argus';
import type { HeaderConfig, PerTabTableStore, TableV2Config } from '../../types/tableV2';
import {
  BottomAndTelemetrySubPanel,
  HeaderConfigSubPanel,
  TopStatusSubPanel,
} from './BarsConfigSubPanel';
import { TablesConfigSubPanel } from './TablesConfigSubPanel';

export type TablesPanelsFocusSub = 'tables' | 'header' | 'top_status' | 'bottom_status';

export interface TablesPanelsFocusRequest {
  sub: TablesPanelsFocusSub;
  tabId?: string;
  nonce: number;
}

interface TablesPanelsSettingsPanelProps {
  activeWorkspaceTab: TabId;
  focusRequest?: TablesPanelsFocusRequest | null;
  layout: LayoutConfig;
  defaultRowHeightPx?: number;
  tableStore: PerTabTableStore;
  perTabScopeMap: Record<string, boolean>;
  headerConfig: HeaderConfig;
  topStatusConfig: TopStatusConfig;
  onUpdateLayout: (next: LayoutConfig) => void;
  onUpdateTableConfig: (tabId: string, next: TableV2Config) => void;
  onToggleTableScope: (tabId: string, perTab: boolean) => void;
  onApplyTableToTabs: (sourceTabId: string, targetTabIds: string[]) => void;
  onUpdateHeaderConfig: (next: HeaderConfig) => void;
  onUpdateTopStatusConfig: (next: TopStatusConfig) => void;
  onToast: (msg: string) => void;
}

export const TablesPanelsSettingsPanel: React.FC<TablesPanelsSettingsPanelProps> = ({
  activeWorkspaceTab,
  focusRequest,
  layout,
  defaultRowHeightPx,
  tableStore,
  perTabScopeMap,
  headerConfig,
  topStatusConfig,
  onUpdateLayout,
  onUpdateTableConfig,
  onToggleTableScope,
  onApplyTableToTabs,
  onUpdateHeaderConfig,
  onUpdateTopStatusConfig,
  onToast,
}) => {
  const [sub, setSub] = useState<TablesPanelsFocusSub>(focusRequest?.sub || 'tables');
  const [selectedTableTab, setSelectedTableTab] = useState<string>(
    focusRequest?.tabId || (activeWorkspaceTab === 'settings' ? 'releases' : activeWorkspaceTab)
  );

  useEffect(() => {
    if (!focusRequest) return;
    setSub(focusRequest.sub);
    if (focusRequest.tabId) setSelectedTableTab(focusRequest.tabId);
  }, [focusRequest]);

  const initialTopSection =
    resolveTopStatusSection((focusRequest?.tabId as TabId) || activeWorkspaceTab) || 'releases';
  const perTabScopeEnabled = perTabScopeMap[selectedTableTab] ?? true;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
      <section className="set-group">
        <div className="set-group-head" style={{ flexWrap: 'wrap', gap: 8 }}>
          <span>Таблицы и панели интерфейса</span>
          <div className="seg-row wrap" style={{ width: 'auto' }}>
            {[
              { id: 'tables' as const, label: 'Таблицы и столбцы' },
              { id: 'top_status' as const, label: 'Виджеты (верх)' },
              { id: 'header' as const, label: 'Поиск и шапка' },
              { id: 'bottom_status' as const, label: 'Нижний статус-бар' },
            ].map((item) => (
              <button
                key={item.id}
                type="button"
                className={`seg-btn${sub === item.id ? ' active' : ''}`}
                style={{ padding: '0 10px', whiteSpace: 'nowrap' }}
                onClick={() => setSub(item.id)}
              >
                {item.label}
              </button>
            ))}
          </div>
        </div>
      </section>

      {sub === 'tables' && (
        <TablesConfigSubPanel
          selectedTabId={selectedTableTab}
          onSelectTabId={setSelectedTableTab}
          tableStore={tableStore}
          perTabScopeEnabled={perTabScopeEnabled}
          defaultRowHeightPx={defaultRowHeightPx}
          onUpdateConfig={onUpdateTableConfig}
          onToggleScope={onToggleTableScope}
          onApplyToTabs={onApplyTableToTabs}
          onOpenTopStatus={() => setSub('top_status')}
          onToast={onToast}
        />
      )}

      {sub === 'top_status' && (
        <TopStatusSubPanel
          initialSection={initialTopSection}
          config={topStatusConfig}
          onUpdateConfig={onUpdateTopStatusConfig}
          onToast={onToast}
        />
      )}

      {sub === 'header' && (
        <HeaderConfigSubPanel
          config={headerConfig}
          onUpdateConfig={onUpdateHeaderConfig}
        />
      )}

      {sub === 'bottom_status' && (
        <BottomAndTelemetrySubPanel
          layout={layout}
          onUpdateLayout={onUpdateLayout}
        />
      )}
    </div>
  );
};

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { tauriBridge } from '../../api/tauriBridge';
import {
  DEFAULT_WORKSPACE_PRESETS,
  NAV_ITEMS,
  ZONE_LABELS,
} from '../../data/argusCatalog';
import type {
  CapsuleStyle,
  DesignConfig,
  GridMode,
  LayoutConfig,
  NavModuleItemConfig,
  SettingsTabId,
  TabId,
  WorkspacePreset,
  ZoneId,
} from '../../types/argus';
import type { ProfileSnapshotMeta } from '../../types/stage3';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface LayoutConstructorPanelProps {
  design: DesignConfig;
  layout: LayoutConfig;
  snapshotsMeta: ProfileSnapshotMeta[];
  onUpdateLayout: (next: LayoutConfig) => void;
  onOpenZoneModal: (zone: ZoneId) => void;
  onOpenSettingsSubTab: (tab: SettingsTabId) => void;
  onSaveSnapshot: () => Promise<void> | void;
  onRestoreSnapshotById: (id: string, label: string) => Promise<void> | void;
  onDeleteSnapshotById: (id: string, label: string) => Promise<void> | void;
  onRefreshSnapshots: () => Promise<void> | void;
  onExportZip: () => Promise<void> | void;
  onRevealUserData: () => Promise<void> | void;
  onRescueReset: () => void;
  onSetSidebarCollapsed?: (collapsed: boolean) => void;
  onToast: (msg: string) => void;
}

const ZONE_ICONS: Record<ZoneId, string> = {
  left_nav: 'layout',
  quick_settings: 'sliders',
  header: 'search',
  header_status: 'activity',
  table: 'table',
  inspector: 'eye',
  bottom_status: 'monitor',
};

const GRID_LABELS: Record<GridMode | 'inherit', string> = {
  inherit: 'По умолчанию',
  none: 'Без сетки',
  rows_only: 'Строки',
  full: 'Полная',
};

const CAPSULE_LABELS: Record<CapsuleStyle | 'off' | 'inherit', string> = {
  inherit: 'По умолчанию',
  off: 'Выкл',
  outline: 'Контур',
  soft: 'Мягкие',
  pill: 'Пилюли',
};

const LOCKED_VISIBLE_ZONES = new Set<ZoneId>(['left_nav', 'header', 'table']);

function pluralPresets(n: number): string {
  const mod100 = n % 100;
  const mod10 = n % 10;
  if (mod100 >= 11 && mod100 <= 14) return `${n} пресетов`;
  if (mod10 === 1) return `${n} пресет`;
  if (mod10 >= 2 && mod10 <= 4) return `${n} пресета`;
  return `${n} пресетов`;
}

function fmtBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} МБ`;
  return `${Math.max(1, Math.round(bytes / 1024))} КБ`;
}

function normalizeNavOrder(navOrder?: NavModuleItemConfig[]): NavModuleItemConfig[] {
  const validIds = new Set<TabId>(NAV_ITEMS.map((i) => i.id));
  const seen = new Set<TabId>();
  const out: NavModuleItemConfig[] = [];
  if (navOrder) {
    for (const item of navOrder) {
      if (!validIds.has(item.id) || seen.has(item.id)) continue;
      seen.add(item.id);
      out.push({ id: item.id, visible: item.id === 'settings' ? true : item.visible });
    }
  }
  for (const item of NAV_ITEMS) {
    if (!seen.has(item.id)) out.push({ id: item.id, visible: true });
  }
  return out;
}

export const LayoutConstructorPanel: React.FC<LayoutConstructorPanelProps> = ({
  design,
  layout,
  snapshotsMeta,
  onUpdateLayout,
  onOpenZoneModal,
  onOpenSettingsSubTab,
  onSaveSnapshot,
  onRestoreSnapshotById,
  onDeleteSnapshotById,
  onRefreshSnapshots,
  onExportZip,
  onRevealUserData,
  onRescueReset,
  onSetSidebarCollapsed,
  onToast,
}) => {
  const [newPresetName, setNewPresetName] = useState('');
  const [actionsOpen, setActionsOpen] = useState(false);
  const actionsRef = useRef<HTMLDivElement | null>(null);

  const [openMenuOrder, setOpenMenuOrder] = useState(false);
  const [openExtModules, setOpenExtModules] = useState(false);
  const [openSnapshots, setOpenSnapshots] = useState(false);
  const [openJson, setOpenJson] = useState(false);

  const [busySnapshot, setBusySnapshot] = useState(false);
  const [busyScan, setBusyScan] = useState(false);
  const [busyZip, setBusyZip] = useState(false);
  const [extModules, setExtModules] = useState<{ name: string; path: string; size_bytes: number }[]>([]);
  const [extScanned, setExtScanned] = useState(false);
  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const [overIdx, setOverIdx] = useState<number | null>(null);

  useEffect(() => {
    if (!actionsOpen) return;
    const onDocClick = (e: MouseEvent) => {
      if (actionsRef.current && !actionsRef.current.contains(e.target as Node)) {
        setActionsOpen(false);
      }
    };
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  }, [actionsOpen]);

  const presets: WorkspacePreset[] =
    layout.workspace_presets && layout.workspace_presets.length > 0
      ? layout.workspace_presets
      : DEFAULT_WORKSPACE_PRESETS;
  const activePresetId = layout.active_workspace_preset_id || 'split';
  const navOrder = useMemo(() => normalizeNavOrder(layout.nav_order), [layout.nav_order]);
  const navLabelById = useMemo(
    () => new Map(NAV_ITEMS.map((item) => [item.id, item])),
    []
  );
  const zoneKeys = Object.keys(ZONE_LABELS) as ZoneId[];

  const applyPreset = (preset: WorkspacePreset) => {
    const nextZones = { ...layout.zones };
    for (const id of zoneKeys) {
      if (typeof preset.zones[id] === 'boolean') {
        nextZones[id] = { ...nextZones[id], visible: preset.zones[id] };
      }
    }
    onUpdateLayout({
      ...layout,
      zones: nextZones,
      header_rows: preset.header_rows ?? layout.header_rows,
      active_workspace_preset_id: preset.id,
    });
    if (typeof preset.nav_collapsed === 'boolean' && onSetSidebarCollapsed) {
      onSetSidebarCollapsed(preset.nav_collapsed);
    }
    onToast(`Применён пресет «${preset.label}»`);
  };

  const handleSaveNewPreset = () => {
    const label = newPresetName.trim();
    if (!label) return;
    const zonesSnap = {} as Record<ZoneId, boolean>;
    for (const id of zoneKeys) zonesSnap[id] = layout.zones[id].visible;
    const created: WorkspacePreset = {
      id: `preset_${Date.now()}`,
      label,
      zones: zonesSnap,
      header_rows: layout.header_rows,
    };
    onUpdateLayout({
      ...layout,
      workspace_presets: [...presets, created],
      active_workspace_preset_id: created.id,
    });
    setNewPresetName('');
    onToast(`Пресет «${label}» сохранён в layout.json`);
  };

  const handleDeletePreset = (id: string, label: string) => {
    if (presets.length <= 1) return;
    const next = presets.filter((p) => p.id !== id);
    onUpdateLayout({
      ...layout,
      workspace_presets: next,
      active_workspace_preset_id: activePresetId === id ? next[0]?.id : activePresetId,
    });
    onToast(`Пресет «${label}» удалён`);
  };

  const reorderNav = (from: number, to: number) => {
    if (from === to || from < 0 || to < 0 || from >= navOrder.length || to >= navOrder.length) return;
    const next = [...navOrder];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    onUpdateLayout({ ...layout, nav_order: next });
    onToast('Порядок левого меню обновлён');
  };

  const toggleNavVisible = (id: TabId, visible: boolean) => {
    if (id === 'settings') return;
    const next = navOrder.map((m) => (m.id === id ? { ...m, visible } : m));
    onUpdateLayout({ ...layout, nav_order: next });
    const title = navLabelById.get(id)?.label || id;
    onToast(`Пункт «${title}» ${visible ? 'показан' : 'скрыт'} в меню`);
  };

  const handleScanModules = async () => {
    setBusyScan(true);
    try {
      const found = await tauriBridge.scanUserModules();
      setExtModules(found);
      setExtScanned(true);
      onToast(
        found.length > 0
          ? `Найдено внешних модулей: ${found.length}`
          : 'Внешние модули в UserData/modules/ не обнаружены'
      );
    } catch (err) {
      onToast(`Ошибка сканирования: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyScan(false);
    }
  };

  const handleSaveSnapClick = async () => {
    setBusySnapshot(true);
    try {
      await onSaveSnapshot();
    } finally {
      setBusySnapshot(false);
    }
  };

  const handleExportZipClick = async () => {
    setActionsOpen(false);
    setBusyZip(true);
    try {
      await onExportZip();
    } finally {
      setBusyZip(false);
    }
  };

  const handleCopyJson = () => {
    const raw = JSON.stringify(design, null, 2);
    navigator.clipboard
      ?.writeText(raw)
      .then(() => onToast('design.json скопирован в буфер обмена'))
      .catch(() => onToast('Не удалось скопировать JSON'));
  };

  const handleConfirmRescue = () => {
    setActionsOpen(false);
    if (!window.confirm('Сбросить дизайн и раскладку всех 7 зон к заводским значениям (Ctrl+Shift+R)?')) {
      return;
    }
    onRescueReset();
  };

  const renderAccordionHead = (
    title: string,
    isOpen: boolean,
    toggle: () => void,
    rightNode?: React.ReactNode
  ) => (
    <div
      className="set-group-head"
      style={{ cursor: 'pointer', userSelect: 'none' }}
      onClick={toggle}
    >
      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
        <ArgusIcon name={isOpen ? 'chevron-down' : 'chevron-right'} size={13} />
        <span>{title}</span>
      </span>
      <div onClick={(e) => e.stopPropagation()} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
        {rightNode}
      </div>
    </div>
  );

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span>Раскладка и зоны Argus</span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <UiButton size="xs" variant="primary" disabled={busySnapshot} onClick={() => void handleSaveSnapClick()}>
              {busySnapshot ? 'Сохранение…' : 'Сохранить снимок'}
            </UiButton>
            <div ref={actionsRef} style={{ position: 'relative' }}>
              <UiButton size="xs" disabled={busyZip} onClick={() => setActionsOpen((v) => !v)}>
                <span>{busyZip ? 'Архивация…' : 'Действия'}</span>
                <ArgusIcon name="chevron-down" size={11} />
              </UiButton>
              {actionsOpen && (
                <div
                  className="vt-ctx-menu"
                  style={{
                    position: 'absolute',
                    right: 0,
                    top: 'calc(100% + 4px)',
                    minWidth: 224,
                    zIndex: 60,
                  }}
                >
                  <button type="button" className="vt-ctx-item" onClick={() => void handleExportZipClick()}>
                    <ArgusIcon name="download" size={13} />
                    <span>Экспорт профиля (.zip)</span>
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setActionsOpen(false);
                      void onRevealUserData();
                    }}
                  >
                    <ArgusIcon name="folder" size={13} />
                    <span>Открыть папку UserData</span>
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setActionsOpen(false);
                      onOpenSettingsSubTab('storage');
                    }}
                  >
                    <ArgusIcon name="hard-drive" size={13} />
                    <span>Перейти в «Хранилище»</span>
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setActionsOpen(false);
                      handleCopyJson();
                    }}
                  >
                    <ArgusIcon name="copy" size={13} />
                    <span>Копировать design.json</span>
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    style={{ color: 'var(--rose)' }}
                    onClick={handleConfirmRescue}
                  >
                    <ArgusIcon name="refresh" size={13} />
                    <span>Сброс раскладки (Ctrl+Shift+R)</span>
                  </button>
                </div>
              )}
            </div>
          </div>
        </div>
        <UiSettingsRow
          icon="layout"
          title="Пресеты компоновки (layout.json)"
          subtitle="Мгновенно переключают видимость зон, рядов шапки и свёрнутость меню"
          statusNode={<UiBadge tone="accent">{pluralPresets(presets.length)}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8, width: '100%' }}>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                {presets.map((p) => {
                  const isActive = p.id === activePresetId;
                  return (
                    <div
                      key={p.id}
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 2,
                        padding: '2px 4px',
                        border: `1px solid ${isActive ? 'var(--accent)' : 'var(--border)'}`,
                        borderRadius: 5,
                        background: 'var(--bg-input)',
                      }}
                    >
                      <UiButton
                        size="xs"
                        variant={isActive ? 'primary' : 'default'}
                        onClick={() => applyPreset(p)}
                      >
                        {isActive ? `✓ ${p.label}` : p.label}
                      </UiButton>
                      {presets.length > 1 && (
                        <button
                          type="button"
                          style={{
                            background: 'none',
                            border: 'none',
                            color: 'var(--text-dim)',
                            cursor: 'pointer',
                            fontSize: 13,
                            padding: '0 4px',
                          }}
                          onClick={() => handleDeletePreset(p.id, p.label)}
                          title="Удалить пресет"
                        >
                          ×
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
              <div style={{ display: 'flex', gap: 6 }}>
                <input
                  type="text"
                  className="argus-inp"
                  value={newPresetName}
                  onChange={(e) => setNewPresetName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && newPresetName.trim()) {
                      e.preventDefault();
                      handleSaveNewPreset();
                    }
                  }}
                  placeholder="Название нового пресета…"
                  style={{ flex: 1, maxWidth: 260, height: 26 }}
                />
                <UiButton
                  size="xs"
                  variant="accent"
                  disabled={!newPresetName.trim()}
                  onClick={handleSaveNewPreset}
                >
                  Сохранить пресет
                </UiButton>
              </div>
            </div>
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>7 зон интерфейса Argus</span>
          <UiBadge tone="default">
            {zoneKeys.filter((id) => layout.zones[id].visible).length}/{zoneKeys.length} вкл.
          </UiBadge>
        </div>
        {zoneKeys.map((id) => {
          const z = layout.zones[id];
          const locked = LOCKED_VISIBLE_ZONES.has(id);
          const subtitle = `Сетка: ${GRID_LABELS[z.grid]} · Капсулы: ${CAPSULE_LABELS[z.capsules]} · Область: ${z.scope === 'tab' ? 'Своя' : 'Общая'}`;
          return (
            <UiSettingsRow
              key={id}
              icon={ZONE_ICONS[id]}
              title={ZONE_LABELS[id]}
              subtitle={subtitle}
              statusNode={<UiBadge tone={z.visible ? 'emerald' : 'default'}>{z.visible ? 'Вкл' : 'Скрыта'}</UiBadge>}
              controlNode={
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  {!locked && (
                    <UiSwitch
                      checked={z.visible}
                      onChange={(v) =>
                        onUpdateLayout({
                          ...layout,
                          zones: { ...layout.zones, [id]: { ...z, visible: v } },
                        })
                      }
                      label={z.visible ? 'Вкл' : 'Выкл'}
                    />
                  )}
                  <UiButton size="xs" onClick={() => onOpenZoneModal(id)}>
                    Настроить
                  </UiButton>
                </div>
              }
            />
          );
        })}
      </section>

      <section className="set-group">
        {renderAccordionHead(
          `Порядок и видимость левого меню (${navOrder.length})`,
          openMenuOrder,
          () => setOpenMenuOrder((v) => !v),
          <>
            <span style={{ fontSize: 10.6, color: 'var(--text-dim)' }}>Перетаскивайте строки</span>
            <UiButton
              size="xs"
              onClick={() => {
                onUpdateLayout({ ...layout, nav_order: undefined });
                onToast('Порядок меню сброшен к стандартному');
              }}
            >
              Сброс
            </UiButton>
          </>
        )}
        {openMenuOrder && (
          <div style={{ padding: 10, display: 'flex', flexDirection: 'column', gap: 4 }}>
            {navOrder.map((m, idx) => {
              const meta = navLabelById.get(m.id);
              if (!meta) return null;
              const isSettings = m.id === 'settings';
              return (
                <div
                  key={m.id}
                  draggable
                  className={`dnd-row${dragIdx === idx ? ' dragging' : ''}${overIdx === idx && dragIdx !== idx ? ' drag-over' : ''}`}
                  onDragStart={(e) => {
                    setDragIdx(idx);
                    e.dataTransfer.effectAllowed = 'move';
                    e.dataTransfer.setData('text/plain', String(idx));
                  }}
                  onDragOver={(e) => {
                    e.preventDefault();
                    e.dataTransfer.dropEffect = 'move';
                    if (overIdx !== idx) setOverIdx(idx);
                  }}
                  onDragLeave={() => {
                    if (overIdx === idx) setOverIdx(null);
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    const from = dragIdx ?? Number(e.dataTransfer.getData('text/plain'));
                    if (!Number.isNaN(from)) reorderNav(from, idx);
                    setDragIdx(null);
                    setOverIdx(null);
                  }}
                  onDragEnd={() => {
                    setDragIdx(null);
                    setOverIdx(null);
                  }}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    padding: '6px 10px',
                    borderRadius: 4,
                    background: 'var(--bg-input)',
                    border: '1px solid var(--border-soft)',
                    fontSize: 11.6,
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                    <span className="dnd-grip" title="Перетащить для изменения порядка">
                      <ArgusIcon name="grip" size={14} />
                    </span>
                    <span className="mono tnum" style={{ color: 'var(--text-dim)', width: 18 }}>
                      {idx + 1}.
                    </span>
                    <ArgusIcon name={meta.icon} size={14} />
                    <strong style={{ opacity: m.visible ? 1 : 0.45 }}>{meta.label}</strong>
                    {isSettings && <UiBadge tone="accent">Обязательный</UiBadge>}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <UiSwitch
                      checked={isSettings ? true : m.visible}
                      disabled={isSettings}
                      onChange={(v) => toggleNavVisible(m.id, v)}
                      label={m.visible || isSettings ? 'Видим' : 'Скрыт'}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <section className="set-group">
        {renderAccordionHead(
          'Внешние модули (UserData/modules/)',
          openExtModules,
          () => setOpenExtModules((v) => !v),
          <>
            <UiButton
              size="xs"
              disabled={busyScan}
              onClick={() => {
                setOpenExtModules(true);
                void handleScanModules();
              }}
            >
              {busyScan ? 'Сканирование…' : 'Сканировать'}
            </UiButton>
            <UiButton size="xs" onClick={() => void onRevealUserData()}>
              Папка
            </UiButton>
          </>
        )}
        {openExtModules && (
          <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 6, fontSize: 11.4, color: 'var(--text-muted)' }}>
            {extModules.length === 0 ? (
              <span>
                {extScanned
                  ? 'В каталоге UserData/modules/ исполняемые модули не найдены.'
                  : 'Нажмите «Сканировать», чтобы проверить реальные файлы в UserData/modules/.'}
              </span>
            ) : (
              extModules.map((mod) => (
                <div
                  key={mod.path}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    padding: '6px 10px',
                    borderRadius: 4,
                    background: 'var(--bg-input)',
                    border: '1px solid var(--border-soft)',
                  }}
                >
                  <span className="mono" style={{ color: 'var(--text)' }}>{mod.name}</span>
                  <UiBadge tone="emerald">{fmtBytes(mod.size_bytes)}</UiBadge>
                </div>
              ))
            )}
          </div>
        )}
      </section>

      <section className="set-group">
        {renderAccordionHead(
          `Автоснимки профиля (${snapshotsMeta.length}/5)`,
          openSnapshots,
          () => setOpenSnapshots((v) => !v),
          <UiButton
            size="xs"
            onClick={() => {
              setOpenSnapshots(true);
              void onRefreshSnapshots();
            }}
          >
            Обновить
          </UiButton>
        )}
        {openSnapshots && (
          <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 6 }}>
            {snapshotsMeta.length === 0 ? (
              <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
                Снимков пока нет. Нажмите «Сохранить снимок» в верхней панели, чтобы создать точку отката (UserData/Backups/argus_snapshots).
              </div>
            ) : (
              snapshotsMeta.map((snap) => (
                <div
                  key={snap.id}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    padding: '6px 10px',
                    borderRadius: 4,
                    background: 'var(--bg-input)',
                    border: '1px solid var(--border-soft)',
                  }}
                >
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0 }}>
                    <span style={{ fontSize: 11.6, color: 'var(--text)' }}>{snap.label}</span>
                    <span style={{ fontSize: 10.4, color: 'var(--text-dim)' }}>
                      {snap.created_at > 0 ? new Date(snap.created_at).toLocaleString('ru-RU') : '—'} · {fmtBytes(snap.size_bytes)}
                    </span>
                  </div>
                  <div style={{ display: 'flex', gap: 5 }}>
                    <UiButton size="xs" onClick={() => void onRestoreSnapshotById(snap.id, snap.label)}>
                      Откатить
                    </UiButton>
                    <UiButton
                      size="xs"
                      variant="rose"
                      onClick={() => {
                        if (!window.confirm(`Удалить снимок «${snap.label}»?`)) return;
                        void onDeleteSnapshotById(snap.id, snap.label);
                      }}
                    >
                      Удалить
                    </UiButton>
                  </div>
                </div>
              ))
            )}
          </div>
        )}
      </section>

      <section className="set-group">
        {renderAccordionHead(
          'Активный профиль (design.json v2)',
          openJson,
          () => setOpenJson((v) => !v),
          <UiButton size="xs" onClick={handleCopyJson}>
            Копировать JSON
          </UiButton>
        )}
        {openJson && (
          <div style={{ padding: 12 }}>
            <pre className="json-box">{JSON.stringify(design, null, 2)}</pre>
          </div>
        )}
      </section>
    </>
  );
};

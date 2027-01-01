import React, { useState } from 'react';
import {
  HEADER_WIDGET_CATALOG,
  PLACEMENT_LABELS,
  buildHeaderPreset,
} from '../../data/headerRegistry';
import {
  DEFAULT_SECTION_WIDGETS,
  TOP_SECTION_LABELS,
  TOP_STATUS_CATALOG,
  type TopStatusConfig,
  type TopStatusSection,
} from '../../data/topStatusRegistry';
import type {
  BottomStatusWidgetId,
  DateFormatKind,
  LayoutConfig,
  TelemetryBarPosition,
  TelemetryWidgetId,
} from '../../types/argus';
import type { HeaderConfig, HeaderPresetKind, WidgetPlacement } from '../../types/tableV2';
import { DEFAULT_BOTTOM_WIDGETS } from '../BottomStatusBar';
import { DEFAULT_TELEMETRY_WIDGETS } from '../TelemetryStripBar';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

const ALL_TOP_SECTIONS: TopStatusSection[] = [
  'search',
  'releases',
  'offline_downloads',
  'my_wave',
  'hum',
  'libreget',
  'history',
  'trash',
  'settings',
];

const BOTTOM_WIDGET_META: { id: BottomStatusWidgetId; label: string }[] = [
  { id: 'online', label: 'Статус сервера / Preview' },
  { id: 'awg', label: 'amnezia-box (VPN)' },
  { id: 'tor', label: 'Tor' },
  { id: 'webdav', label: 'WebDAV ревизия' },
  { id: 'lampa_tv', label: 'Lampa TV (статус сортировки)' },
  { id: 'services', label: 'Браузер · Службы (меню)' },
  { id: 'power', label: 'Питание / ОЗУ и Win Прокси (меню)' },
  { id: 'mini_player', label: 'Мини-аудиоплеер' },
  { id: 'speed_spark', label: 'Скорость и пинг (компакт)' },
  { id: 'vpn_speed', label: 'Скорость и трафик VPN (amnezia-box)' },
  { id: 'activity', label: 'Лента активности' },
  { id: 'cpu_ram', label: 'CPU / RAM / Ping' },
  { id: 'profile', label: 'Пресет раскладки (Основной / Лайт / …)' },
  { id: 'version', label: 'Версия приложения' },
];

const TELEMETRY_WIDGET_META: { id: TelemetryWidgetId; label: string }[] = [
  { id: 'spark', label: 'Спарклайн скорости' },
  { id: 'dl', label: 'Скорость загрузки (↓)' },
  { id: 'ul', label: 'Скорость отдачи (↑)' },
  { id: 'cache', label: 'Кэш RAM' },
  { id: 'ping', label: 'Пинг (мс)' },
];

interface HeaderConfigSubPanelProps {
  config: HeaderConfig;
  onUpdateConfig: (next: HeaderConfig) => void;
}

export const HeaderConfigSubPanel: React.FC<HeaderConfigSubPanelProps> = ({
  config,
  onUpdateConfig,
}) => {
  const [dragWidgetId, setDragWidgetId] = useState<string | null>(null);
  const [overWidgetId, setOverWidgetId] = useState<string | null>(null);

  const reorderWidget = (fromId: string, toId: string) => {
    if (fromId === toId) return;
    const sorted = [...config.widgets].sort((a, b) => a.order - b.order);
    const fromIdx = sorted.findIndex((w) => w.id === fromId);
    const toIdx = sorted.findIndex((w) => w.id === toId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [item] = sorted.splice(fromIdx, 1);
    sorted.splice(toIdx, 0, item);
    onUpdateConfig({
      ...config,
      widgets: sorted.map((w, i) => ({ ...w, order: (i + 1) * 10 })),
    });
  };

  return (
    <section className="set-group">
      <div className="set-group-head">
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7 }}>
          <ArgusIcon name="search" size={14} />
          <span>Поиск и командные панели ({HEADER_WIDGET_CATALOG.length} виджетов)</span>
        </span>
      </div>
      <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 10 }}>
        <div
          style={{
            padding: '7px 10px',
            borderRadius: 6,
            background: 'rgba(var(--accent-rgb), 0.08)',
            border: '1px solid rgba(var(--accent-rgb), 0.24)',
            fontSize: 11.2,
            color: 'var(--text-muted)',
          }}
        >
          Если виджеты «Ряд 1» не видны на рабочей вкладке, проверьте верхнюю полосу{' '}
          <strong style={{ color: 'var(--text)' }}>«Скрытые панели: + Команды 1»</strong> и нажмите на неё.
        </div>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
          <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>Пресет панелей шапки</span>
          <div className="seg-row wrap" style={{ width: 'auto' }}>
            {([
              { id: 'compact' as HeaderPresetKind, label: 'Компакт (1 строка)' },
              { id: 'standard' as HeaderPresetKind, label: 'Стандарт (2 строки)' },
              { id: 'power' as HeaderPresetKind, label: 'Расшир. (3 строки)' },
            ]).map((p) => (
              <button
                key={p.id}
                type="button"
                style={{ padding: '0 9px', whiteSpace: 'nowrap' }}
                className={`seg-btn${config.preset === p.id ? ' active' : ''}`}
                onClick={() => onUpdateConfig(buildHeaderPreset(p.id))}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
          <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>
            Ширина единого поиска: <strong className="tnum mono">{config.searchWidthPx} px</strong>
          </span>
          <input
            type="range"
            min={220}
            max={680}
            value={config.searchWidthPx}
            onChange={(e) => onUpdateConfig({ ...config, searchWidthPx: Number(e.target.value) })}
            style={{ width: 'min(260px, 100%)', flex: '0 1 260px', accentColor: 'var(--accent)' }}
          />
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(160px, 1fr))', gap: 6 }}>
          <label className="v2-sum-card">
            <input
              type="checkbox"
              checked={config.syncSearchPosition}
              onChange={() => onUpdateConfig({ ...config, syncSearchPosition: !config.syncSearchPosition })}
              style={{ accentColor: 'var(--accent)' }}
            />
            <span>Фиксир. ось поиска</span>
          </label>
          <label className="v2-sum-card">
            <input
              type="checkbox"
              checked={config.showRow3}
              onChange={() => onUpdateConfig({ ...config, showRow3: !config.showRow3 })}
              style={{ accentColor: 'var(--accent)' }}
            />
            <span>Показать Ряд 3</span>
          </label>
          <label className="v2-sum-card">
            <input
              type="checkbox"
              checked={config.showMiniPlayerSlot}
              onChange={() => onUpdateConfig({ ...config, showMiniPlayerSlot: !config.showMiniPlayerSlot })}
              style={{ accentColor: 'var(--accent)' }}
            />
            <span>Мини-плеер (Музыка)</span>
          </label>
        </div>

        <div className="v2-modal-list" style={{ maxHeight: 380, overflowY: 'auto' }}>
          {[...config.widgets]
            .sort((a, b) => a.order - b.order)
            .map((w) => {
              const spec = HEADER_WIDGET_CATALOG.find((s) => s.id === w.id);
              if (!spec) return null;
              return (
                <div
                  key={w.id}
                  draggable
                  className={`v2-col-row dnd-row${dragWidgetId === w.id ? ' dragging' : ''}${overWidgetId === w.id && dragWidgetId !== w.id ? ' drag-over' : ''}`}
                  onDragStart={(e) => {
                    setDragWidgetId(w.id);
                    e.dataTransfer.effectAllowed = 'move';
                    e.dataTransfer.setData('text/plain', w.id);
                  }}
                  onDragOver={(e) => {
                    e.preventDefault();
                    e.dataTransfer.dropEffect = 'move';
                    if (overWidgetId !== w.id) setOverWidgetId(w.id);
                  }}
                  onDragLeave={() => {
                    if (overWidgetId === w.id) setOverWidgetId(null);
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    const from = dragWidgetId ?? e.dataTransfer.getData('text/plain');
                    if (from) reorderWidget(from, w.id);
                    setDragWidgetId(null);
                    setOverWidgetId(null);
                  }}
                  onDragEnd={() => {
                    setDragWidgetId(null);
                    setOverWidgetId(null);
                  }}
                >
                  <span className="dnd-grip" title="Перетащить для изменения порядка">
                    <ArgusIcon name="grip" size={13} />
                  </span>
                  <input
                    type="checkbox"
                    checked={w.visible}
                    onChange={() =>
                      onUpdateConfig({
                        ...config,
                        widgets: config.widgets.map((it) =>
                          it.id === w.id ? { ...it, visible: !it.visible } : it
                        ),
                      })
                    }
                    style={{ accentColor: 'var(--accent)' }}
                  />
                  <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {spec.label}
                  </span>
                  <span
                    className="argus-badge dim"
                    style={{ fontSize: 9.8, maxWidth: 110, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
                    title={spec.relevantTabs.length === 0 ? 'Работает на всех вкладках' : `Вкладки: ${spec.relevantTabs.join(', ')}`}
                  >
                    {spec.relevantTabs.length === 0
                      ? 'Везде'
                      : spec.relevantTabs.includes('releases') && !spec.relevantTabs.includes('search')
                        ? 'Фильмы'
                        : spec.relevantTabs.includes('search') && !spec.relevantTabs.includes('releases')
                          ? 'Поиск'
                          : spec.relevantTabs.includes('music') && !spec.relevantTabs.includes('releases')
                            ? 'Музыка'
                            : 'Медиа'}
                  </span>
                  <span className="argus-badge dim">{spec.group}</span>
                  <select
                    className="argus-select"
                    style={{ height: 24, fontSize: 11, width: 146 }}
                    value={w.placement}
                    onChange={(e) =>
                      onUpdateConfig({
                        ...config,
                        widgets: config.widgets.map((it) =>
                          it.id === w.id ? { ...it, placement: e.target.value as WidgetPlacement } : it
                        ),
                      })
                    }
                  >
                    {(Object.keys(PLACEMENT_LABELS) as WidgetPlacement[]).map((plc) => (
                      <option key={plc} value={plc}>{PLACEMENT_LABELS[plc]}</option>
                    ))}
                  </select>
                </div>
              );
            })}
        </div>
      </div>
    </section>
  );
};

interface TopStatusSubPanelProps {
  initialSection: TopStatusSection;
  config: TopStatusConfig;
  onUpdateConfig: (next: TopStatusConfig) => void;
  onToast: (msg: string) => void;
}

export const TopStatusSubPanel: React.FC<TopStatusSubPanelProps> = ({
  initialSection,
  config,
  onUpdateConfig,
  onToast,
}) => {
  const [section, setSection] = useState<TopStatusSection>(initialSection);
  const [dragId, setDragId] = useState<string | null>(null);

  const activeList = config.perSection[section] || [];
  const activeSet = new Set(activeList);
  const orderedAll = [
    ...activeList
      .map((id) => TOP_STATUS_CATALOG.find((w) => w.id === id))
      .filter((x): x is NonNullable<typeof x> => Boolean(x)),
    ...TOP_STATUS_CATALOG.filter((w) => !activeSet.has(w.id)),
  ];

  const setList = (nextList: string[]) => {
    onUpdateConfig({
      ...config,
      perSection: { ...config.perSection, [section]: nextList },
    });
  };

  const toggleWidget = (id: string) => {
    if (activeSet.has(id)) {
      if (activeList.length <= 1) return;
      setList(activeList.filter((x) => x !== id));
    } else {
      setList([...activeList, id]);
    }
  };

  const moveActive = (id: string, dir: -1 | 1) => {
    const idx = activeList.indexOf(id);
    if (idx < 0) return;
    const nextIdx = idx + dir;
    if (nextIdx < 0 || nextIdx >= activeList.length) return;
    const copy = [...activeList];
    const [item] = copy.splice(idx, 1);
    copy.splice(nextIdx, 0, item);
    setList(copy);
  };

  const reorderDrop = (fromId: string, toId: string) => {
    if (fromId === toId) return;
    const fi = activeList.indexOf(fromId);
    const ti = activeList.indexOf(toId);
    if (fi < 0 || ti < 0) return;
    const copy = [...activeList];
    const [item] = copy.splice(fi, 1);
    copy.splice(ti, 0, item);
    setList(copy);
  };

  return (
    <section className="set-group">
      <div className="set-group-head" style={{ flexWrap: 'wrap', gap: 8 }}>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7 }}>
          <ArgusIcon name="activity" size={14} />
          <span>Верхняя полоса виджетов (Слот 1)</span>
        </span>
        <div className="seg-row" style={{ width: 'auto' }}>
          <button
            type="button"
            className={`seg-btn${config.mode === 'cards' ? ' active' : ''}`}
            style={{ padding: '0 9px' }}
            onClick={() => onUpdateConfig({ ...config, mode: 'cards' })}
          >
            Карточки (64 px)
          </button>
          <button
            type="button"
            className={`seg-btn${config.mode === 'slim' ? ' active' : ''}`}
            style={{ padding: '0 9px' }}
            onClick={() => onUpdateConfig({ ...config, mode: 'slim' })}
          >
            Тонкий (26 px)
          </button>
        </div>
      </div>

      <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 10 }}>
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between' }}>
          <div className="seg-row wrap" style={{ width: 'auto' }}>
            {ALL_TOP_SECTIONS.map((sec) => (
              <button
                key={sec}
                type="button"
                className={`seg-btn${section === sec ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => setSection(sec)}
              >
                {TOP_SECTION_LABELS[sec]}
              </button>
            ))}
          </div>
          <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
            <UiButton
              size="xs"
              onClick={() => {
                setList([...DEFAULT_SECTION_WIDGETS[section]]);
                onToast(`Виджеты раздела «${TOP_SECTION_LABELS[section]}» сброшены`);
              }}
            >
              Сброс
            </UiButton>
            <UiButton
              size="xs"
              onClick={() => {
                const nextSections = { ...config.perSection };
                for (const s of ALL_TOP_SECTIONS) nextSections[s] = [...activeList];
                onUpdateConfig({ ...config, perSection: nextSections });
                onToast(`Набор виджетов применён ко всем ${ALL_TOP_SECTIONS.length} разделам`);
              }}
            >
              Ко всем
            </UiButton>
          </div>
        </div>

        <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', fontSize: 11.5, color: 'var(--text-muted)' }}>
          <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, cursor: 'pointer' }}>
            <input
              type="checkbox"
              checked={config.showHeaderBtn}
              onChange={() => onUpdateConfig({ ...config, showHeaderBtn: !config.showHeaderBtn })}
              style={{ accentColor: 'var(--accent)' }}
            />
            <span>Кнопка «Шапка» на полосе</span>
          </label>
          <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, cursor: 'pointer' }}>
            <input
              type="checkbox"
              checked={config.showTableBtn}
              onChange={() => onUpdateConfig({ ...config, showTableBtn: !config.showTableBtn })}
              style={{ accentColor: 'var(--accent)' }}
            />
            <span>Кнопка «Таблица» на полосе</span>
          </label>
        </div>

        <div className="v2-modal-list" style={{ maxHeight: 340, overflowY: 'auto' }}>
          {orderedAll.map((w) => {
            const enabled = activeSet.has(w.id);
            const idx = activeList.indexOf(w.id);
            return (
              <div
                key={w.id}
                draggable={enabled}
                className="v2-col-row dnd-row"
                onDragStart={() => setDragId(w.id)}
                onDragOver={(e) => {
                  if (enabled) e.preventDefault();
                }}
                onDrop={() => {
                  if (dragId && enabled) reorderDrop(dragId, w.id);
                  setDragId(null);
                }}
                onDragEnd={() => setDragId(null)}
              >
                <input
                  type="checkbox"
                  checked={enabled}
                  onChange={() => toggleWidget(w.id)}
                  style={{ accentColor: 'var(--accent)' }}
                />
                <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {w.label}
                </span>
                {w.isChart && <UiBadge tone="accent">График</UiBadge>}
                {enabled && (
                  <div style={{ display: 'inline-flex', gap: 2 }}>
                    <button
                      type="button"
                      className="btn-icon"
                      style={{ width: 22, height: 22 }}
                      disabled={idx === 0}
                      onClick={() => moveActive(w.id, -1)}
                      title="Влево / выше"
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      className="btn-icon"
                      style={{ width: 22, height: 22 }}
                      disabled={idx === activeList.length - 1}
                      onClick={() => moveActive(w.id, 1)}
                      title="Вправо / ниже"
                    >
                      ↓
                    </button>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>
    </section>
  );
};

interface BottomAndTelemetrySubPanelProps {
  layout: LayoutConfig;
  onUpdateLayout: (next: LayoutConfig) => void;
}

export const BottomAndTelemetrySubPanel: React.FC<BottomAndTelemetrySubPanelProps> = ({
  layout,
  onUpdateLayout,
}) => {
  const [dragId, setDragId] = useState<BottomStatusWidgetId | null>(null);
  const [overId, setOverId] = useState<BottomStatusWidgetId | null>(null);

  const activeBottom: BottomStatusWidgetId[] =
    layout.bottom_status_widgets && layout.bottom_status_widgets.length > 0
      ? layout.bottom_status_widgets
      : DEFAULT_BOTTOM_WIDGETS;
  const orderedMeta = [
    ...activeBottom
      .map((id) => BOTTOM_WIDGET_META.find((m) => m.id === id))
      .filter((m): m is { id: BottomStatusWidgetId; label: string } => Boolean(m)),
    ...BOTTOM_WIDGET_META.filter((m) => !activeBottom.includes(m.id)),
  ];

  const activeTelemetry: TelemetryWidgetId[] =
    layout.telemetry_bar_widgets && layout.telemetry_bar_widgets.length > 0
      ? layout.telemetry_bar_widgets
      : DEFAULT_TELEMETRY_WIDGETS;
  const telPos: TelemetryBarPosition = layout.telemetry_bar_position ?? 'above_table';

  const toggleBottomWidget = (id: BottomStatusWidgetId) => {
    const has = activeBottom.includes(id);
    if (has && activeBottom.length === 1) return;
    onUpdateLayout({
      ...layout,
      bottom_status_widgets: has ? activeBottom.filter((w) => w !== id) : [...activeBottom, id],
    });
  };

  const reorderBottom = (fromId: BottomStatusWidgetId, toId: BottomStatusWidgetId) => {
    if (fromId === toId) return;
    const baseOrder = orderedMeta.map((m) => m.id);
    const fromIdx = baseOrder.indexOf(fromId);
    const toIdx = baseOrder.indexOf(toId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [item] = baseOrder.splice(fromIdx, 1);
    baseOrder.splice(toIdx, 0, item);
    onUpdateLayout({
      ...layout,
      bottom_status_widgets: baseOrder.filter((id) => activeBottom.includes(id)),
    });
  };

  const toggleTelemetryWidget = (id: TelemetryWidgetId) => {
    const has = activeTelemetry.includes(id);
    if (has && activeTelemetry.length === 1) return;
    onUpdateLayout({
      ...layout,
      telemetry_bar_widgets: has
        ? activeTelemetry.filter((w) => w !== id)
        : [...activeTelemetry, id],
    });
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7 }}>
            <ArgusIcon name="activity" size={14} />
            <span>Полоса скорости (телеметрия)</span>
          </span>
          <div className="seg-row" style={{ width: 'auto' }}>
            {([
              { id: 'above_table' as const, label: 'Над таблицей' },
              { id: 'above_bottom' as const, label: 'Над статус-баром' },
              { id: 'hidden' as const, label: 'Скрыть' },
            ]).map((p) => (
              <button
                key={p.id}
                type="button"
                className={`seg-btn${telPos === p.id ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => onUpdateLayout({ ...layout, telemetry_bar_position: p.id })}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>
        <div style={{ padding: 12, display: 'flex', flexWrap: 'wrap', gap: 8 }}>
          {TELEMETRY_WIDGET_META.map((m) => (
            <label key={m.id} className="v2-sum-card">
              <input
                type="checkbox"
                checked={activeTelemetry.includes(m.id)}
                onChange={() => toggleTelemetryWidget(m.id)}
                style={{ accentColor: 'var(--accent)' }}
              />
              <span>{m.label}</span>
            </label>
          ))}
        </div>
      </section>

      <section className="set-group">
        <div className="set-group-head" style={{ flexWrap: 'wrap', gap: 8 }}>
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 7 }}>
            <ArgusIcon name="monitor" size={14} />
            <span>Нижний статус-бар ({activeBottom.length} / {BOTTOM_WIDGET_META.length})</span>
          </span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
            <select
              className="argus-select compact"
              value={layout.date_format}
              onChange={(e) => onUpdateLayout({ ...layout, date_format: e.target.value as DateFormatKind })}
              aria-label="Формат дат в интерфейсе"
            >
              <option value="dd.mm.yy">Дата: ДД.ММ.ГГ</option>
              <option value="dd_mon_yy">Дата: ДД мес ГГ</option>
              <option value="relative">Дата: Относительно</option>
            </select>
          </div>
        </div>
        <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 4 }}>
          {orderedMeta.map((m) => (
            <div
              key={m.id}
              draggable
              className={`v2-col-row dnd-row${dragId === m.id ? ' dragging' : ''}${overId === m.id && dragId !== m.id ? ' drag-over' : ''}`}
              onDragStart={(e) => {
                setDragId(m.id);
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('text/plain', m.id);
              }}
              onDragOver={(e) => {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'move';
                if (overId !== m.id) setOverId(m.id);
              }}
              onDragLeave={() => {
                if (overId === m.id) setOverId(null);
              }}
              onDrop={(e) => {
                e.preventDefault();
                const from = dragId ?? (e.dataTransfer.getData('text/plain') as BottomStatusWidgetId);
                if (from) reorderBottom(from, m.id);
                setDragId(null);
                setOverId(null);
              }}
              onDragEnd={() => {
                setDragId(null);
                setOverId(null);
              }}
            >
              <span className="dnd-grip" title="Перетащить для изменения порядка">
                <ArgusIcon name="grip" size={12} />
              </span>
              <input
                type="checkbox"
                checked={activeBottom.includes(m.id)}
                onChange={() => toggleBottomWidget(m.id)}
                style={{ accentColor: 'var(--accent)', cursor: 'pointer' }}
              />
              <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis' }}>
                {m.label}
              </span>
            </div>
          ))}
        </div>
      </section>
    </>
  );
};

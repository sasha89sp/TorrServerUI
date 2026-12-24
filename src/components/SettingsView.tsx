import React, { Suspense, lazy, useEffect, useRef, useState } from 'react';
import { parityBridge } from '../api/parityBridge';
import { getBrowserOpenMode, setBrowserOpenMode, tauriBridge, type BrowserOpenMode } from '../api/tauriBridge';
import { ARGUS_THEMES, SETTINGS_TABS } from '../data/argusCatalog';
import { DEFAULT_BOTTOM_WIDGETS } from './BottomStatusBar';
import type {
  ActivityEvent,
  AppSettingsSplit,
  BottomStatusWidgetId,
  DesignConfig,
  DeviceProfileId,
  LayoutConfig,
  SettingsTabId,
  ThemeId,
  ZoneId,
} from '../types/argus';
import type { ProfileSnapshotMeta } from '../types/stage3';
import { ArgusIcon } from './ArgusIcon';
import { IconStudioSection } from './IconStudioSection';
import { UiBadge } from './primitives/UiBadge';
import { UiButton, UiSelect, UiSlider, UiSwitch } from './primitives/UiControl';
import { UiSettingsRow } from './primitives/UiSettingsRow';
import { UiSurface } from './primitives/UiSurface';

const AboutUpdatesPanel = lazy(() => import('./settings/AboutUpdatesPanel').then((m) => ({ default: m.AboutUpdatesPanel })));
const DiagnosticsPanel = lazy(() => import('./settings/DiagnosticsPanel').then((m) => ({ default: m.DiagnosticsPanel })));
const DownloadsLampaPanel = lazy(() => import('./settings/DownloadsLampaPanel').then((m) => ({ default: m.DownloadsLampaPanel })));
const LayoutConstructorPanel = lazy(() => import('./settings/LayoutConstructorPanel').then((m) => ({ default: m.LayoutConstructorPanel })));
const MatrixPlayersPanel = lazy(() => import('./settings/MatrixPlayersPanel').then((m) => ({ default: m.MatrixPlayersPanel })));
const MetadataSettingsPanel = lazy(() => import('./settings/MetadataSettingsPanel').then((m) => ({ default: m.MetadataSettingsPanel })));
const MusicSettingsPanel = lazy(() => import('./settings/MusicSettingsPanel').then((m) => ({ default: m.MusicSettingsPanel })));
const P2pSettingsPanel = lazy(() => import('./settings/P2pSettingsPanel').then((m) => ({ default: m.P2pSettingsPanel })));
const SearchSettingsPanel = lazy(() => import('./settings/SearchSettingsPanel').then((m) => ({ default: m.SearchSettingsPanel })));
const SidecarHubPanel = lazy(() => import('./settings/SidecarHubPanel').then((m) => ({ default: m.SidecarHubPanel })));
const StorageBackupPanel = lazy(() => import('./settings/StorageBackupPanel').then((m) => ({ default: m.StorageBackupPanel })));
const VpnTorSettingsPanel = lazy(() => import('./settings/VpnTorSettingsPanel').then((m) => ({ default: m.VpnTorSettingsPanel })));
const WebDavSyncPanel = lazy(() => import('./settings/WebDavSyncPanel').then((m) => ({ default: m.WebDavSyncPanel })));

interface SettingsViewProps {
  isTauri?: boolean;
  activeSubTab: SettingsTabId;
  onSelectSubTab: (id: SettingsTabId) => void;
  design: DesignConfig;
  layout: LayoutConfig;
  settings: AppSettingsSplit;
  events: ActivityEvent[];
  highlightTraceId?: string;
  onUpdateDesign: (next: DesignConfig) => void;
  onUpdateLayout: (next: LayoutConfig) => void;
  onUpdateSettings: (next: AppSettingsSplit) => void;
  onSelectProfile?: (profile: DeviceProfileId) => void;
  onReplaySplash: () => void;
  onToast: (msg: string) => void;
  snapshotsMeta?: ProfileSnapshotMeta[];
  onOpenZoneModal?: (zone: ZoneId) => void;
  onSaveSnapshot?: () => Promise<void> | void;
  onRestoreSnapshotById?: (id: string, label: string) => Promise<void> | void;
  onDeleteSnapshotById?: (id: string, label: string) => Promise<void> | void;
  onRefreshSnapshots?: () => Promise<void> | void;
  onExportZip?: () => Promise<void> | void;
  onRevealUserData?: () => Promise<void> | void;
  onRescueReset?: () => void;
  onSetSidebarCollapsed?: (collapsed: boolean) => void;
}

const ICON_PRESETS = [
  { id: 'classic', label: 'Классика Argus', style: 'classic_blue' as const, mode: 'swarm' as const },
  { id: 'nobg', label: 'Без подложки', style: 'nobg_blue_x' as const, mode: 'swarm' as const },
  { id: 'scatter', label: 'Интерактивная россыпь', style: 'classic_blue' as const, mode: 'scatter_hover' as const },
  { id: 'tetris', label: 'Тетрис-старт', style: 'argus_dark' as const, mode: 'tetris' as const },
  { id: 'static', label: 'Строгая статика', style: 'nobg_white_x' as const, mode: 'off' as const },
];

export const SettingsView: React.FC<SettingsViewProps> = ({
  isTauri = false,
  activeSubTab,
  onSelectSubTab,
  design,
  layout,
  settings,
  events,
  highlightTraceId,
  onUpdateDesign,
  onUpdateLayout,
  onUpdateSettings,
  onSelectProfile,
  onReplaySplash,
  onToast,
  snapshotsMeta = [],
  onOpenZoneModal,
  onSaveSnapshot,
  onRestoreSnapshotById,
  onDeleteSnapshotById,
  onRefreshSnapshots,
  onExportZip,
  onRevealUserData,
  onRescueReset,
  onSetSidebarCollapsed,
}) => {
  const [query, setQuery] = useState('');
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const scrollWrapRef = useRef<HTMLDivElement | null>(null);
  const OS_PREFS_KEY = 'asrx.os_prefs.v1';
  const loadOsPrefs = () => {
    try {
      const raw = localStorage.getItem(OS_PREFS_KEY);
      if (raw) return JSON.parse(raw) as Partial<{ aboveNormal: boolean; wakeLock: boolean; osNotif: boolean; lanRefreshWake: boolean }>;
    } catch { /* ignore */ }
    return {};
  };
  const [aboveNormal, setAboveNormal] = useState(() => loadOsPrefs().aboveNormal ?? true);
  const [wakeLock, setWakeLock] = useState(() => loadOsPrefs().wakeLock ?? false);
  const [osNotif, setOsNotif] = useState(() => loadOsPrefs().osNotif ?? true);
  const [lanRefreshWake, setLanRefreshWake] = useState(() => loadOsPrefs().lanRefreshWake ?? true);
  const [browserMode, setBrowserMode] = useState<BrowserOpenMode>(() => getBrowserOpenMode());

  useEffect(() => {
    try {
      localStorage.setItem(OS_PREFS_KEY, JSON.stringify({ aboveNormal, wakeLock, osNotif, lanRefreshWake }));
    } catch { /* ignore */ }
  }, [aboveNormal, wakeLock, osNotif, lanRefreshWake]);

  const bottomWidgets: BottomStatusWidgetId[] =
    layout.bottom_status_widgets && layout.bottom_status_widgets.length > 0
      ? layout.bottom_status_widgets
      : DEFAULT_BOTTOM_WIDGETS;
  const sbActivity = bottomWidgets.includes('activity');
  const sbTelemetry = bottomWidgets.includes('cpu_ram');
  const sbModes = bottomWidgets.includes('profile');
  const sbLite = layout.show_lite_in_statusbar !== false;
  const toggleBottomWidget = (id: BottomStatusWidgetId, enabled: boolean) => {
    const next = enabled
      ? bottomWidgets.includes(id)
        ? bottomWidgets
        : [...bottomWidgets, id]
      : bottomWidgets.filter((w) => w !== id);
    onUpdateLayout({ ...layout, bottom_status_widgets: next });
  };
  const setSbActivity = (v: boolean) => toggleBottomWidget('activity', v);
  const setSbTelemetry = (v: boolean) => toggleBottomWidget('cpu_ram', v);
  const setSbModes = (v: boolean) => toggleBottomWidget('profile', v);
  const setSbLite = (v: boolean) => onUpdateLayout({ ...layout, show_lite_in_statusbar: v });

  const capClass = design.capsules.enabled ? `set-cap-${design.capsules.style}` : 'set-cap-off';
  const patchPortable = <K extends keyof AppSettingsSplit['portable']>(key: K, val: AppSettingsSplit['portable'][K]) => {
    onUpdateSettings({ ...settings, portable: { ...settings.portable, [key]: val } });
  };
  const patchDec = <K extends keyof DesignConfig['decorators']>(key: K, val: DesignConfig['decorators'][K]) => {
    onUpdateDesign({ ...design, decorators: { ...design.decorators, [key]: val } });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    const root = scrollWrapRef.current;
    if (!root) return;
    const q = query.trim().toLowerCase();
    const rows = root.querySelectorAll<HTMLElement>('.set-row, .ui-set-row');
    rows.forEach((el) => {
      if (!q) {
        el.style.display = '';
      } else {
        const text = (el.textContent || '').toLowerCase();
        el.style.display = text.includes(q) ? '' : 'none';
      }
    });
  }, [query, activeSubTab]);

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
      <div className="settings-topbar">
        <div className="settings-head-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <strong style={{ fontSize: 13.5 }}>Настройки</strong>
            <span style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>Единый табличный стандарт · 3 колонки</span>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <input
              ref={searchInputRef}
              type="text"
              className="argus-inp"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Поиск параметров (Ctrl+F)"
              style={{ width: 220, height: 26 }}
            />
            <UiButton
              size="xs"
              onClick={() => onUpdateDesign({ ...design, capsules: { ...design.capsules, enabled: !design.capsules.enabled } })}
            >
              Капсулы: {design.capsules.enabled ? 'Вкл' : 'Выкл'}
            </UiButton>
          </div>
        </div>
        <div className="settings-tabs-row">
          {SETTINGS_TABS.map((t) => (
            <button key={t.id} type="button" className={`set-tab${activeSubTab === t.id ? ' active' : ''}`} onClick={() => onSelectSubTab(t.id)}>
              <ArgusIcon name={t.icon} size={13} />
              <span>{t.label}</span>
            </button>
          ))}
        </div>
      </div>

      <div ref={scrollWrapRef} style={{ flex: 1, display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      <UiSurface className={`settings-scroll ${capClass}`} gridMode={design.grid.mode}>
      <Suspense fallback={<div style={{ padding: 18, color: 'var(--text-muted)', fontSize: 12 }}>Загрузка раздела…</div>}>
        {activeSubTab === 'appearance' && (
          <>
            <section className="set-group">
              <div className="set-group-head">
                <span>Язык и внешний вид</span>
                <UiBadge tone="accent">Режим B · Argus</UiBadge>
              </div>
              <UiSettingsRow
                icon="globe"
                title="Язык интерфейса"
                subtitle="Переносимая секция portable в settings.json"
                statusNode={<UiBadge>{settings.portable.language === 'ru' ? 'Русский' : 'English'}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={settings.portable.language}
                    options={[{ value: 'ru', label: 'Русский (RU)' }, { value: 'en', label: 'English (EN)' }]}
                    onChange={(v) => patchPortable('language', v as 'ru' | 'en')}
                  />
                }
              />
              <UiSettingsRow
                icon="sparkles"
                title="Тема оформления"
                subtitle="6 встроенных палитр Argus"
                statusNode={<UiBadge tone="accent">{ARGUS_THEMES[design.theme].name}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={design.theme}
                    options={Object.values(ARGUS_THEMES).map((t) => ({ value: t.id, label: t.name }))}
                    onChange={(v) => onUpdateDesign({ ...design, theme: v as ThemeId })}
                  />
                }
              />
              <UiSettingsRow
                icon="bolt"
                title="Режим Лайт (минимум ОЗУ и эффектов)"
                subtitle="Отключает тяжелые фоны, свечения и анимации для слабых ПК/ТВ"
                statusNode={<UiBadge tone={layout.active_device_profile === 'lite' ? 'amber' : 'default'}>{layout.active_device_profile === 'lite' ? 'Лайт' : 'Стандарт'}</UiBadge>}
                controlNode={
                  <UiSwitch
                    checked={layout.active_device_profile === 'lite'}
                    onChange={(v) => {
                      if (onSelectProfile) {
                        onSelectProfile(v ? 'lite' : 'desktop');
                      } else {
                        onUpdateLayout({ ...layout, active_device_profile: v ? 'lite' : 'desktop' });
                      }
                    }}
                    label="Лайт"
                  />
                }
              />
              <UiSettingsRow
                icon="layout"
                title="Положение навигации"
                subtitle="Боковое меню (Зона 1) или верхняя полоса"
                statusNode={<UiBadge>{layout.nav_position === 'left' ? 'Сбоку' : 'Сверху'}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={layout.nav_position}
                    options={[{ value: 'left', label: 'Сбоку (Зона 1)' }, { value: 'top', label: 'Сверху' }]}
                    onChange={(v) => onUpdateLayout({ ...layout, nav_position: v as 'left' | 'top' })}
                  />
                }
              />
              <UiSettingsRow
                icon="sliders"
                title="Размер шрифта"
                subtitle="Глобальный масштаб интерфейса"
                statusNode={<span className="tnum mono">{design.sizes.font_px} px</span>}
                controlNode={
                  <UiSlider value={design.sizes.font_px} min={10} max={22} unit="px" onChange={(v) => onUpdateDesign({ ...design, sizes: { ...design.sizes, font_px: v } })} />
                }
              />
              <UiSettingsRow
                icon="wrench"
                title="Панель разработчика (Argus Studio)"
                subtitle="Верхняя полоса конструктора, ширины окна и стресс-теста (Ctrl+Shift+D)"
                statusNode={
                  <UiBadge tone={(layout.show_dev_toolbar ?? !isTauri) ? 'accent' : 'default'}>
                    {(layout.show_dev_toolbar ?? !isTauri) ? 'Видна' : 'Скрыта'}
                  </UiBadge>
                }
                controlNode={
                  <UiSwitch
                    checked={layout.show_dev_toolbar ?? !isTauri}
                    onChange={(v) => {
                      onUpdateLayout({ ...layout, show_dev_toolbar: v });
                      onToast(v ? 'Панель Argus Studio показана' : 'Панель Argus Studio скрыта');
                    }}
                    label="Показать"
                  />
                }
              />
            </section>

            <section className="set-group">
              <div className="set-group-head"><span>Декораторы таблиц Argus</span></div>
              <UiSettingsRow
                icon="sparkles"
                title="Ambient Poster Tint"
                subtitle="Мягкий оттенок инспектора по палитре постера"
                statusNode={<UiBadge tone={design.decorators.ambient_poster_tint ? 'emerald' : 'default'}>{design.decorators.ambient_poster_tint ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.ambient_poster_tint} onChange={(v) => patchDec('ambient_poster_tint', v)} label="Tint" />}
              />
              <UiSettingsRow
                icon="activity"
                title="Active Row Pulse"
                subtitle="Плавная подсветка активных загрузок и стримов"
                statusNode={<UiBadge tone={design.decorators.active_row_pulse ? 'emerald' : 'default'}>{design.decorators.active_row_pulse ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.active_row_pulse} onChange={(v) => patchDec('active_row_pulse', v)} label="Pulse" />}
              />
              <UiSettingsRow
                icon="bolt"
                title="Cell Sparklines"
                subtitle="Мини-графики скорости внутри ячеек таблицы"
                statusNode={<UiBadge tone={design.decorators.cell_sparklines ? 'emerald' : 'default'}>{design.decorators.cell_sparklines ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.cell_sparklines} onChange={(v) => patchDec('cell_sparklines', v)} label="Spark" />}
              />
              <UiSettingsRow
                icon="gear"
                title="Скрыть кнопки «⚙» в зонах"
                subtitle="Режим чистого экрана без шестерёнок конструктора"
                statusNode={<UiBadge tone={design.hide_gear_buttons ? 'amber' : 'default'}>{design.hide_gear_buttons ? 'Скрыты' : 'Видны'}</UiBadge>}
                controlNode={<UiSwitch checked={design.hide_gear_buttons} onChange={(v) => onUpdateDesign({ ...design, hide_gear_buttons: v })} label="Скрыть" />}
              />
              <UiSettingsRow
                icon="zap"
                title="Тепловая подсветка (Heatmaps)"
                subtitle="Цветовой градиент сидов, пиров и задержек в мс"
                statusNode={<UiBadge tone={design.decorators.heatmaps ? 'emerald' : 'default'}>{design.decorators.heatmaps ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.heatmaps} onChange={(v) => patchDec('heatmaps', v)} label="Heatmap" />}
              />
              <UiSettingsRow
                icon="minus"
                title="Линия прогресса 2 px"
                subtitle="Тонкая полоса загрузки внизу строки таблицы"
                statusNode={<UiBadge tone={design.decorators.progress_underline ? 'emerald' : 'default'}>{design.decorators.progress_underline ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={design.decorators.progress_underline} onChange={(v) => patchDec('progress_underline', v)} label="2 px" />}
              />
            </section>
          </>
        )}

        {activeSubTab === 'animations' && (
          <>
            <IconStudioSection design={design} onChangeIcon={(icon_system) => onUpdateDesign({ ...design, icon_system })} onToast={onToast} />
            <section className="set-group">
              <div className="set-group-head"><span>Пресеты иконки и анимации интерфейса</span></div>
              <UiSettingsRow
                icon="layers"
                title="5 пресетов иконки AsrX"
                subtitle="Быстрое переключение стиля и поведения монолитной иконки"
                statusNode={<UiBadge tone="accent">5 пресетов</UiBadge>}
                wide
                controlNode={
                  <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
                    {ICON_PRESETS.map((p) => (
                      <UiButton
                        key={p.id}
                        size="xs"
                        onClick={() => {
                          onUpdateDesign({
                            ...design,
                            icon_system: {
                              ...design.icon_system,
                              header: {
                                ...design.icon_system.header,
                                style: p.style,
                                idle_mode: p.mode === 'scatter_hover' ? 'scatter_hover' : 'static',
                              },
                              splash: {
                                ...design.icon_system.splash,
                                style: p.style,
                                mode: p.mode === 'scatter_hover' ? 'swarm' : p.mode,
                              },
                              os_icon: {
                                ...design.icon_system.os_icon,
                                taskbar_style: p.style,
                                tray_style: p.style,
                              },
                            },
                          });
                          void tauriBridge.applyOsIcon(
                            p.style,
                            p.style,
                            design.icon_system.grid_size,
                            design.icon_system.seam_opacity_pct
                          );
                          onToast(`Применён пресет иконки: ${p.label}`);
                        }}
                      >
                        {p.label}
                      </UiButton>
                    ))}
                  </div>
                }
              />
              <UiSettingsRow
                icon="sparkles"
                title="Уровень движения"
                subtitle="Плавность переходов и эффектов"
                statusNode={<UiBadge>{design.decorators.motion_level}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={design.decorators.motion_level}
                    options={[{ value: 'off', label: 'Выключено' }, { value: 'subtle', label: 'Сдержанный' }, { value: 'fluent', label: 'Fluent' }]}
                    onChange={(v) => patchDec('motion_level', v as DesignConfig['decorators']['motion_level'])}
                  />
                }
              />
              <UiSettingsRow
                icon="play"
                title="Повторить заставку запуска"
                subtitle="Проверка Splash-экрана и сборки кубиков"
                statusNode={<UiBadge tone="accent">Splash</UiBadge>}
                controlNode={<UiButton variant="primary" onClick={onReplaySplash}>▶ Показать заставку</UiButton>}
              />
            </section>
            <section className="set-group">
              <div className="set-group-head"><span>Видимость элементов статус-бара</span></div>
              <UiSettingsRow icon="activity" title="Индикатор действий" subtitle="Активные фоновые задачи в нижней полосе" statusNode={<UiBadge tone={sbActivity ? 'emerald' : 'default'}>{sbActivity ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbActivity} onChange={setSbActivity} label="Вкл" />} />
              <UiSettingsRow icon="monitor" title="Телеметрия CPU / RAM / Ping" subtitle="Живые метрики процесса и движка MatriX" statusNode={<UiBadge tone={sbTelemetry ? 'emerald' : 'default'}>{sbTelemetry ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbTelemetry} onChange={setSbTelemetry} label="Вкл" />} />
              <UiSettingsRow icon="layout" title="Переключатель режимов (ПК / Планш. / ТВ)" subtitle="Быстрая смена профиля раскладки" statusNode={<UiBadge tone={sbModes ? 'emerald' : 'default'}>{sbModes ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbModes} onChange={setSbModes} label="Вкл" />} />
              <UiSettingsRow icon="bolt" title="Кнопка «Простой (Лайт) режим»" subtitle="Переключение облегчённого режима в статус-баре" statusNode={<UiBadge tone={sbLite ? 'emerald' : 'default'}>{sbLite ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={sbLite} onChange={setSbLite} label="Вкл" />} />
            </section>
          </>
        )}

        {activeSubTab === 'diagnostics' && <DiagnosticsPanel events={events} highlightTraceId={highlightTraceId} onToast={onToast} />}
        {activeSubTab === 'about' && <AboutUpdatesPanel design={design} onToast={onToast} />}

        {activeSubTab === 'system' && (
          <>
            <SidecarHubPanel onToast={onToast} />
            <section className="set-group">
              <div className="set-group-head"><span>Система и ОС</span></div>
              <UiSettingsRow
                icon="bolt"
                title="Автозапуск Windows (HKCU\...\Run)"
                subtitle="Запись в реестре текущего пользователя (без прав администратора)"
                statusNode={<UiBadge tone={settings.portable.autostart === 'off' ? 'default' : 'emerald'}>{settings.portable.autostart}</UiBadge>}
                controlNode={
                  <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                    <UiSelect
                      value={settings.portable.autostart}
                      options={[
                        { value: 'off', label: 'Выключен' },
                        { value: 'normal', label: 'Обычный запуск' },
                        { value: 'minimized', label: 'Свёрнуто в трей' },
                      ]}
                      onChange={(v) => {
                        const mode = v as AppSettingsSplit['portable']['autostart'];
                        patchPortable('autostart', mode);
                        if (tauriBridge.isTauri()) {
                          void parityBridge
                            .setWindowsAutostart(mode)
                            .then(() => onToast(`Автозапуск Windows обновлён: ${mode}`))
                            .catch((err) =>
                              onToast(`Ошибка автозапуска: ${err instanceof Error ? err.message : String(err)}`)
                            );
                        }
                      }}
                    />
                    <UiButton
                      size="xs"
                      onClick={() => {
                        if (tauriBridge.isTauri()) {
                          void parityBridge
                            .setWindowsAutostart(settings.portable.autostart)
                            .then(() => onToast('Автозапуск Windows проверен и обновлён'))
                            .catch((err) =>
                              onToast(`Ошибка автозапуска: ${err instanceof Error ? err.message : String(err)}`)
                            );
                          return;
                        }
                        onToast('Ярлык автозапуска .lnk проверен и обновлён');
                      }}
                    >
                      Исправить
                    </UiButton>
                  </div>
                }
              />
              <UiSettingsRow icon="zap" title="Приоритет процесса ABOVE_NORMAL" subtitle="Снижает заикания видеопотока при нагрузке на CPU" statusNode={<UiBadge tone={aboveNormal ? 'emerald' : 'default'}>{aboveNormal ? 'ABOVE_NORMAL' : 'NORMAL'}</UiBadge>} controlNode={<UiSwitch checked={aboveNormal} onChange={setAboveNormal} label="Вкл" />} />
              <UiSettingsRow icon="refresh" title="Обновлять LAN IP после пробуждения" subtitle="Перепривязывает адреса Lampa и MatriX после сна" statusNode={<UiBadge tone={lanRefreshWake ? 'emerald' : 'default'}>{lanRefreshWake ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={lanRefreshWake} onChange={setLanRefreshWake} label="Вкл" />} />
              <UiSettingsRow icon="shield" title="Wake Lock (не усыплять ПК)" subtitle="Удерживает систему во время загрузок и стримов" statusNode={<UiBadge tone={wakeLock ? 'amber' : 'default'}>{wakeLock ? 'Активен' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={wakeLock} onChange={setWakeLock} label="Вкл" />} />
              <UiSettingsRow icon="info" title="Системные уведомления ОС" subtitle="Уведомления о завершении загрузок и новых ЛС P2P" statusNode={<UiBadge tone={osNotif ? 'emerald' : 'default'}>{osNotif ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={osNotif} onChange={setOsNotif} label="Вкл" />} />
              <UiSettingsRow icon="monitor" title="Сворачивать в трей при закрытии" subtitle="Оставляет раздачи и службы активными" statusNode={<UiBadge tone={settings.portable.minimize_to_tray ? 'emerald' : 'default'}>{settings.portable.minimize_to_tray ? 'Вкл' : 'Выкл'}</UiBadge>} controlNode={<UiSwitch checked={settings.portable.minimize_to_tray} onChange={(v) => patchPortable('minimize_to_tray', v)} label="Вкл" />} />
              <UiSettingsRow
                icon="play"
                title="Режим видеоплеера"
                subtitle="Встроенный libmpv или внешний .exe"
                statusNode={<UiBadge tone="accent">{settings.portable.player_mode}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={settings.portable.player_mode}
                    options={[
                      { value: 'embedded_mpv', label: 'Встроенный libmpv' },
                      { value: 'external_exe', label: 'Внешний (.exe)' },
                      { value: 'system_default', label: 'Системный' },
                    ]}
                    onChange={(v) => patchPortable('player_mode', v as AppSettingsSplit['portable']['player_mode'])}
                  />
                }
              />
              <UiSettingsRow
                icon="globe"
                title="Открытие ссылок и трейлеров"
                subtitle="Где открывать трейлеры, MatriX Web и веб-страницы"
                statusNode={<UiBadge tone={browserMode === 'internal' ? 'emerald' : 'default'}>{browserMode === 'internal' ? 'Встроенный' : 'Внешний'}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={browserMode}
                    options={[
                      { value: 'internal', label: 'Встроенный браузер (WebView)' },
                      { value: 'external', label: 'Внешний браузер (Chrome / ОС)' },
                    ]}
                    onChange={(v) => {
                      const next = v === 'external' ? 'external' : 'internal';
                      setBrowserMode(next);
                      setBrowserOpenMode(next);
                      onToast(
                        next === 'internal'
                          ? 'Ссылки и трейлеры теперь открываются во встроенном браузере AsrX'
                          : 'Ссылки и трейлеры теперь открываются во внешнем браузере'
                      );
                    }}
                  />
                }
              />
              <UiSettingsRow icon="bolt" title="Режим Эко" subtitle="Снижение фоновой активности CPU и сети" statusNode={<UiBadge tone={settings.portable.eco_mode ? 'amber' : 'default'}>{settings.portable.eco_mode ? 'Эко' : 'Стандарт'}</UiBadge>} controlNode={<UiSwitch checked={settings.portable.eco_mode} onChange={(v) => patchPortable('eco_mode', v)} label="Эко" />} />
            </section>
          </>
        )}

        {activeSubTab === 'layout' && (
          <LayoutConstructorPanel
            design={design}
            layout={layout}
            snapshotsMeta={snapshotsMeta}
            onUpdateLayout={onUpdateLayout}
            onOpenZoneModal={onOpenZoneModal ?? (() => undefined)}
            onOpenSettingsSubTab={onSelectSubTab}
            onSaveSnapshot={onSaveSnapshot ?? (() => undefined)}
            onRestoreSnapshotById={onRestoreSnapshotById ?? (() => undefined)}
            onDeleteSnapshotById={onDeleteSnapshotById ?? (() => undefined)}
            onRefreshSnapshots={onRefreshSnapshots ?? (() => undefined)}
            onExportZip={onExportZip ?? (() => undefined)}
            onRevealUserData={onRevealUserData ?? (() => undefined)}
            onRescueReset={onRescueReset ?? (() => undefined)}
            onSetSidebarCollapsed={onSetSidebarCollapsed}
            onToast={onToast}
          />
        )}

        {activeSubTab === 'matrix' && (
          <MatrixPlayersPanel
            onUrlChange={(url) => onUpdateSettings({ ...settings, device_local: { ...settings.device_local, torrserver_url: url } })}
            onToast={onToast}
          />
        )}
        {activeSubTab === 'webdav' && <WebDavSyncPanel onToast={onToast} />}
        {activeSubTab === 'storage' && <StorageBackupPanel userdataPath={settings.device_local.userdata_path} onToast={onToast} />}
        {activeSubTab === 'search_cfg' && <SearchSettingsPanel onToast={onToast} />}
        {activeSubTab === 'metadata' && <MetadataSettingsPanel onToast={onToast} />}
        {activeSubTab === 'downloads' && <DownloadsLampaPanel onToast={onToast} />}
        {activeSubTab === 'vpn' && <VpnTorSettingsPanel onToast={onToast} />}
        {activeSubTab === 'music' && <MusicSettingsPanel onToast={onToast} />}
        {activeSubTab === 'p2p' && <P2pSettingsPanel onToast={onToast} />}
      </Suspense>
      </UiSurface>
      </div>
    </div>
  );
};

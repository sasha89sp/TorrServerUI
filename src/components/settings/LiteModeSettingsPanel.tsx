import React, { useEffect, useState } from 'react';
import { modulesBridge } from '../../api/modulesBridge';
import { tauriBridge } from '../../api/tauriBridge';
import { NAV_ITEMS } from '../../data/argusCatalog';
import { defaultTableV2ForTab } from '../../data/tablePresets';
import type {
  CenterSlotKey,
  DeviceProfileId,
  LayoutConfig,
  LeftBlockKey,
  NavModuleItemConfig,
  SettingsTabId,
  TabId,
} from '../../types/argus';
import type { PlayerSettingsConfig } from '../../types/modules234';
import type { PerTabTableStore, RowViewMode, TableV2Config } from '../../types/tableV2';
import { logUiAction } from '../../utils/activityLogger';
import {
  getNavDisplayLabel,
  LITE_MEDIA_TABS,
  readLiteProtectExit,
  saveLiteProtectExit,
} from '../../utils/liteModePreset';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';

interface LiteModeSettingsPanelProps {
  layout: LayoutConfig;
  tableStore?: PerTabTableStore;
  onUpdateLayout: (next: LayoutConfig) => void;
  onSelectProfile?: (profile: DeviceProfileId) => void;
  onResetLiteLayout?: () => void;
  onUpdateTableConfig?: (tabId: string, next: TableV2Config) => void;
  onOpenSettingsSubTab?: (id: SettingsTabId) => void;
  onToast: (msg: string) => void;
}

const SLOT_LABELS: { key: CenterSlotKey; label: string }[] = [
  { key: 'widgets', label: 'Виджеты' },
  { key: 'search', label: 'Поиск' },
  { key: 'quick_1', label: 'Команды 1' },
  { key: 'quick_2', label: 'Фильтры / Команды 2' },
  { key: 'playlists', label: 'Плейлисты' },
  { key: 'albums', label: 'Альбомы' },
];

const MEDIA_TAB_META: { id: 'releases' | 'hum' | 'libreget' | 'offline_downloads'; label: string }[] = [
  { id: 'releases', label: 'Фильмы' },
  { id: 'hum', label: 'Музыка' },
  { id: 'libreget', label: 'Видеоклипы' },
  { id: 'offline_downloads', label: 'Загрузки' },
];

function normalizeNavOrder(navOrder?: NavModuleItemConfig[]): NavModuleItemConfig[] {
  const validIds = new Set<TabId>(NAV_ITEMS.map((i) => i.id));
  const seen = new Set<TabId>();
  const out: NavModuleItemConfig[] = [];
  if (navOrder) {
    for (const item of navOrder) {
      if (!validIds.has(item.id) || seen.has(item.id)) continue;
      seen.add(item.id);
      out.push({ id: item.id, visible: item.id === 'settings' ? true : Boolean(item.visible) });
    }
  }
  for (const item of NAV_ITEMS) {
    if (!seen.has(item.id)) out.push({ id: item.id, visible: true });
  }
  return out;
}

export const LiteModeSettingsPanel: React.FC<LiteModeSettingsPanelProps> = ({
  layout,
  tableStore,
  onUpdateLayout,
  onSelectProfile,
  onResetLiteLayout,
  onUpdateTableConfig,
  onOpenSettingsSubTab,
  onToast,
}) => {
  const isLite = layout.active_device_profile === 'lite';
  const [protectExit, setProtectExit] = useState<boolean>(() => readLiteProtectExit());
  const [playerCfg, setPlayerCfg] = useState<PlayerSettingsConfig | null>(null);
  const [savingPlayer, setSavingPlayer] = useState(false);
  const [detectedPlayers, setDetectedPlayers] = useState<{ name: string; path: string; kind: string }[]>([]);
  const [slotTab, setSlotTab] = useState<'releases' | 'hum' | 'libreget' | 'offline_downloads'>('releases');
  const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform || navigator.userAgent);

  useEffect(() => {
    void modulesBridge.loadPlayer().then(setPlayerCfg).catch(() => undefined);
    void tauriBridge
      .detectExternalPlayers()
      .then((arr) => {
        if (Array.isArray(arr)) setDetectedPlayers(arr);
      })
      .catch(() => undefined);
  }, []);

  const navOrder = normalizeNavOrder(layout.nav_order);
  const navLabelById = new Map(NAV_ITEMS.map((it) => [it.id, it.label]));

  const toggleLeftBlock = (block: LeftBlockKey, visible: boolean) => {
    onUpdateLayout({
      ...layout,
      left_blocks: { ...(layout.left_blocks || {}), [block]: visible },
    });
    logUiAction('Лайт-режим', 'ok', 'Блок левой панели', `${block} → ${visible ? 'вкл' : 'выкл'}`);
  };

  const toggleNavSection = (id: TabId, visible: boolean) => {
    if (id === 'settings') return;
    const nextOrder = navOrder.map((it) => (it.id === id ? { ...it, visible } : it));
    onUpdateLayout({ ...layout, nav_order: nextOrder });
    logUiAction('Лайт-режим', 'ok', 'Раздел бокового меню', `${id} → ${visible ? 'показать' : 'скрыть'}`);
  };

  const toggleCenterSlot = (tab: TabId, slot: CenterSlotKey, visible: boolean) => {
    const prevOv = layout.tab_overrides[tab] || {};
    const nextSlots: Partial<Record<CenterSlotKey, boolean>> = {
      ...(prevOv.center_slots || {}),
      [slot]: visible,
    };
    onUpdateLayout({
      ...layout,
      tab_overrides: {
        ...layout.tab_overrides,
        [tab]: { ...prevOv, center_slots: nextSlots },
      },
    });
    logUiAction('Лайт-режим', 'ok', 'Панель вкладки', `${tab}.${slot} → ${visible ? 'показать' : 'скрыть'}`);
  };

  const setTabRowViewMode = (tab: TabId, mode: RowViewMode) => {
    if (!onUpdateTableConfig) return;
    const baseCfg = tableStore?.perTab[tab] || defaultTableV2ForTab(tab);
    onUpdateTableConfig(tab, { ...baseCfg, rowViewMode: mode });
    logUiAction('Лайт-режим', 'ok', 'Вид строк таблицы', `${tab} → ${mode}`);
    onToast(mode === 'expanded_poster' ? 'Включён расширенный вид с постерами' : 'Включён компактный вид строк');
  };

  const setEmbedded = async (embedded: boolean) => {
    if (!playerCfg) return;
    setSavingPlayer(true);
    try {
      const next = { ...playerCfg, use_embedded_player: embedded };
      await modulesBridge.savePlayer(next);
      setPlayerCfg(next);
      window.dispatchEvent(
        new CustomEvent('asrx:player-settings-changed', {
          detail: { cfg: next, playerMode: embedded ? 'embedded_mpv' : 'external_exe' },
        })
      );
      logUiAction('Лайт-режим', 'ok', 'Изменён плеер', embedded ? 'Встроенный' : 'Внешний');
      onToast(
        embedded
          ? 'Видео будет открываться во встроенном плеере'
          : 'Видео будет открываться во внешнем плеере'
      );
    } catch (err) {
      onToast(`Не удалось сохранить настройку: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSavingPlayer(false);
    }
  };

  const setCustomPlayer = async (customPath: string) => {
    if (!playerCfg) return;
    setSavingPlayer(true);
    try {
      const next = { ...playerCfg, use_embedded_player: false, custom_exe_path: customPath };
      await modulesBridge.savePlayer(next);
      setPlayerCfg(next);
      window.dispatchEvent(
        new CustomEvent('asrx:player-settings-changed', {
          detail: { cfg: next, playerMode: 'external_exe', customPath },
        })
      );
      logUiAction('Лайт-режим', 'ok', 'Выбран внешний плеер', customPath || 'Авто');
      onToast(customPath ? `Выбран плеер: ${customPath}` : 'Внешний плеер: автовыбор (VLC / IINA)');
    } catch (err) {
      onToast(`Ошибка сохранения: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSavingPlayer(false);
    }
  };

  const activeSlots = layout.tab_overrides[slotTab]?.center_slots || {};
  const activeTabCfg = tableStore?.perTab[slotTab] || defaultTableV2ForTab(slotTab);
  const activeRowMode: RowViewMode = activeTabCfg.rowViewMode ?? 'compact';

  return (
    <>
      <section className="settings-section">
        <h4 className="settings-section-title">Режим Лайт</h4>
        <UiSettingsRow
          icon="sparkles"
          title="Включить Лайт-режим"
          subtitle="Упрощённое меню из 5 разделов, без правого инспектора и с расширенными таблицами. Настройки обоих режимов сохраняются независимо."
          statusNode={
            <UiBadge tone={isLite ? 'emerald' : 'default'}>
              {isLite ? 'Активен' : 'Основной'}
            </UiBadge>
          }
          controlNode={
            <UiSwitch
              checked={isLite}
              onChange={(on) => onSelectProfile?.(on ? 'lite' : 'desktop')}
              label="Лайт-режим"
            />
          }
        />
        <UiSettingsRow
          icon="shield"
          title="Защита выхода из Лайт-режима"
          subtitle="Спрашивать подтверждение перед переключением из Лайт-режима в основной"
          statusNode={
            <UiBadge tone={protectExit ? 'amber' : 'default'}>
              {protectExit ? 'Защита вкл.' : 'Без вопроса'}
            </UiBadge>
          }
          controlNode={
            <UiSwitch
              checked={protectExit}
              onChange={(v) => {
                setProtectExit(v);
                saveLiteProtectExit(v);
                logUiAction('Лайт-режим', 'ok', 'Защита выхода', v ? 'Вкл' : 'Выкл');
                onToast(v ? 'Подтверждение выхода включено' : 'Подтверждение выхода выключено');
              }}
              label="Защита выхода"
            />
          }
        />
        <UiSettingsRow
          icon="refresh"
          title="Сбросить Лайт к стандарту"
          subtitle="Вернёт 5 разделов (Фильмы, Музыка, Видеоклипы, Загрузки, Настройки), мини-плеер, нужные панели и расширенные таблицы."
          statusNode={<UiBadge>Пресет</UiBadge>}
          controlNode={
            <UiButton
              size="xs"
              variant="accent"
              onClick={() => onResetLiteLayout?.()}
            >
              <ArgusIcon name="refresh" size={13} />
              <span>Сбросить</span>
            </UiButton>
          }
        />
      </section>

      <section className="settings-section">
        <h4 className="settings-section-title">Быстрый выбор плеера</h4>
        <UiSettingsRow
          icon="play"
          title="Чем открывать фильмы"
          subtitle="Встроенный плеер запускается сразу. Внешний — через VLC, IINA или выбранный файл."
          statusNode={
            <UiBadge tone={playerCfg?.use_embedded_player !== false ? 'emerald' : 'accent'}>
              {playerCfg?.use_embedded_player !== false ? 'Встроенный' : 'Внешний'}
            </UiBadge>
          }
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <UiButton
                size="xs"
                variant={playerCfg?.use_embedded_player !== false ? 'accent' : 'default'}
                disabled={savingPlayer || !playerCfg}
                onClick={() => void setEmbedded(true)}
              >
                Встроенный
              </UiButton>
              <UiButton
                size="xs"
                variant={playerCfg?.use_embedded_player === false ? 'accent' : 'default'}
                disabled={savingPlayer || !playerCfg}
                onClick={() => void setEmbedded(false)}
              >
                Внешний
              </UiButton>
            </div>
          }
        />
        {playerCfg?.use_embedded_player === false && (
          <div style={{ padding: '8px 12px 12px', display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              Внешний плеер (с автоматическим отслеживанием позиции):
            </div>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
              <UiButton
                size="xs"
                variant={!playerCfg.custom_exe_path.trim() ? 'accent' : 'default'}
                disabled={savingPlayer}
                onClick={() => void setCustomPlayer('')}
                title="Автоматический запуск найденного VLC или IINA"
              >
                Авто
              </UiButton>
              {detectedPlayers.map((dp) => (
                <UiButton
                  key={dp.path}
                  size="xs"
                  variant={playerCfg.custom_exe_path === dp.path ? 'accent' : 'default'}
                  disabled={savingPlayer}
                  onClick={() => void setCustomPlayer(dp.path)}
                  title={dp.path}
                >
                  {dp.name}
                </UiButton>
              ))}
              <UiButton
                size="xs"
                disabled={savingPlayer}
                onClick={() => {
                  void tauriBridge
                    .pickExternalPlayer(isMac)
                    .then((picked) => {
                      if (picked) void setCustomPlayer(picked);
                    })
                    .catch((err) => onToast(`Ошибка выбора: ${err instanceof Error ? err.message : String(err)}`));
                }}
              >
                {isMac ? 'Выбрать .app' : 'Выбрать .exe'}
              </UiButton>
            </div>
            {playerCfg.custom_exe_path.trim() && (
              <div style={{ fontSize: 11, color: 'var(--text-dim)', wordBreak: 'break-all' }}>
                Текущий путь: <span className="mono">{playerCfg.custom_exe_path}</span>
              </div>
            )}
          </div>
        )}
      </section>

      <section className="settings-section">
        <h4 className="settings-section-title">Быстрый конструктор экрана</h4>
        <UiSettingsRow
          icon="layout"
          title="Левая панель · Блоки"
          subtitle="Какие блоки отображать в боковом меню"
          statusNode={<UiBadge>Меню</UiBadge>}
          controlNode={
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              {(
                [
                  { key: 'nav', label: 'Разделы' },
                  { key: 'audio', label: 'Мини-плеер' },
                  { key: 'quick_panel', label: 'Быстрая панель' },
                ] as { key: LeftBlockKey; label: string }[]
              ).map((b) => {
                const on = layout.left_blocks?.[b.key] !== false && (b.key !== 'quick_panel' || layout.zones.quick_settings.visible);
                return (
                  <UiButton
                    key={b.key}
                    size="xs"
                    variant={on ? 'accent' : 'default'}
                    onClick={() => {
                      if (b.key === 'quick_panel') {
                        const nextOn = !on;
                        onUpdateLayout({
                          ...layout,
                          zones: {
                            ...layout.zones,
                            quick_settings: { ...layout.zones.quick_settings, visible: nextOn },
                          },
                          left_blocks: { ...(layout.left_blocks || {}), quick_panel: nextOn },
                        });
                        logUiAction('Лайт-режим', 'ok', 'Быстрая панель слева', nextOn ? 'вкл' : 'выкл');
                      } else {
                        toggleLeftBlock(b.key, layout.left_blocks?.[b.key] === false);
                      }
                    }}
                  >
                    {b.label}
                  </UiButton>
                );
              })}
            </div>
          }
        />
        <UiSettingsRow
          icon="columns"
          title="Правый инспектор на медиа-вкладках"
          subtitle="В настройках правое меню разделов всегда остаётся доступным"
          statusNode={
            <UiBadge tone={layout.zones.inspector.visible ? 'emerald' : 'default'}>
              {layout.zones.inspector.visible ? 'Видим' : 'Скрыт'}
            </UiBadge>
          }
          controlNode={
            <UiSwitch
              checked={layout.zones.inspector.visible}
              onChange={(v) => {
                onUpdateLayout({
                  ...layout,
                  zones: {
                    ...layout.zones,
                    inspector: { ...layout.zones.inspector, visible: v },
                  },
                });
                logUiAction('Лайт-режим', 'ok', 'Правый инспектор', v ? 'показать' : 'скрыть');
              }}
              label="Правый инспектор"
            />
          }
        />

        <div style={{ padding: '10px 12px', borderTop: '1px solid var(--border-soft)' }}>
          <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 8 }}>Видимые разделы бокового меню</div>
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(170px, 1fr))',
              gap: 6,
            }}
          >
            {navOrder.map((it) => {
              const rawLabel = navLabelById.get(it.id) || it.id;
              const displayLabel = getNavDisplayLabel(it.id, rawLabel, isLite);
              const locked = it.id === 'settings';
              return (
                <label
                  key={it.id}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 7,
                    padding: '6px 9px',
                    borderRadius: 6,
                    border: '1px solid var(--border-soft)',
                    background: it.visible ? 'var(--bg-elevated)' : 'transparent',
                    fontSize: 12,
                    cursor: locked ? 'default' : 'pointer',
                    opacity: locked ? 0.72 : 1,
                  }}
                >
                  <input
                    type="checkbox"
                    checked={locked ? true : it.visible}
                    disabled={locked}
                    onChange={(e) => toggleNavSection(it.id, e.target.checked)}
                  />
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {displayLabel}
                  </span>
                </label>
              );
            })}
          </div>
        </div>

        <div style={{ padding: '10px 12px', borderTop: '1px solid var(--border-soft)' }}>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 8,
              flexWrap: 'wrap',
              marginBottom: 8,
            }}
          >
            <span style={{ fontSize: 12, fontWeight: 600 }}>Панели внутри вкладок</span>
            <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
              {MEDIA_TAB_META.map((m) => (
                <UiButton
                  key={m.id}
                  size="xs"
                  variant={slotTab === m.id ? 'accent' : 'default'}
                  onClick={() => setSlotTab(m.id)}
                >
                  {m.label}
                </UiButton>
              ))}
            </div>
          </div>

          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(175px, 1fr))',
              gap: 6,
              marginBottom: 10,
            }}
          >
            {SLOT_LABELS.map((sl) => {
              const checked = activeSlots[sl.key] !== false;
              const isDlQuick2 = slotTab === 'offline_downloads' && sl.key === 'quick_2';
              const label = isDlQuick2 ? 'Активные / Готовые / Добавить' : sl.label;
              return (
                <label
                  key={sl.key}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 7,
                    padding: '6px 9px',
                    borderRadius: 6,
                    border: '1px solid var(--border-soft)',
                    background: checked ? 'var(--bg-elevated)' : 'transparent',
                    fontSize: 12,
                    cursor: 'pointer',
                  }}
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={(e) => toggleCenterSlot(slotTab, sl.key, e.target.checked)}
                  />
                  <span>{label}</span>
                </label>
              );
            })}
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <span style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>Вид строк ({MEDIA_TAB_META.find((m) => m.id === slotTab)?.label}):</span>
            <UiButton
              size="xs"
              variant={activeRowMode === 'expanded_poster' ? 'accent' : 'default'}
              disabled={!onUpdateTableConfig || !LITE_MEDIA_TABS.includes(slotTab)}
              onClick={() => setTabRowViewMode(slotTab, 'expanded_poster')}
            >
              Расширенный
            </UiButton>
            <UiButton
              size="xs"
              variant={activeRowMode !== 'expanded_poster' ? 'accent' : 'default'}
              disabled={!onUpdateTableConfig || !LITE_MEDIA_TABS.includes(slotTab)}
              onClick={() => setTabRowViewMode(slotTab, 'compact')}
            >
              Компактный
            </UiButton>
            <div style={{ marginLeft: 'auto', display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <UiButton size="xs" onClick={() => onOpenSettingsSubTab?.('layout')}>
                Раскладка →
              </UiButton>
              <UiButton size="xs" onClick={() => onOpenSettingsSubTab?.('tables_panels')}>
                Таблицы и панели →
              </UiButton>
            </div>
          </div>
        </div>
      </section>
    </>
  );
};

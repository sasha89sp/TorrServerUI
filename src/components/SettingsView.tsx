import React, { useMemo, useState } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import { ARGUS_THEMES, SETTINGS_TABS } from '../data/argusCatalog';
import type {
  ActivityEvent,
  AppSettingsSplit,
  DesignConfig,
  LayoutConfig,
  SettingsTabId,
  ThemeId,
} from '../types/argus';
import type { MatrixProbeResult, WebDavProbeResult } from '../types/stage3';
import { ArgusIcon } from './ArgusIcon';
import { AsrxIconCanvas } from './AsrxIconCanvas';
import { IconStudioSection } from './IconStudioSection';
import { UiBadge } from './primitives/UiBadge';
import { UiButton, UiSelect, UiSlider, UiSwitch } from './primitives/UiControl';
import { UiSettingsRow } from './primitives/UiSettingsRow';
import { UiSurface } from './primitives/UiSurface';
import { SidecarHubPanel } from './settings/SidecarHubPanel';

interface SettingsViewProps {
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
  onReplaySplash: () => void;
  onToast: (msg: string) => void;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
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
  onReplaySplash,
  onToast,
}) => {
  const [query, setQuery] = useState('');
  const [aboutReplay, setAboutReplay] = useState(0);
  const [monitorFilter, setMonitorFilter] = useState<'all' | 'warn' | 'error'>('all');
  const [matrixUrl, setMatrixUrl] = useState(settings.device_local.torrserver_url || 'http://127.0.0.1:8090');
  const [matrixProbe, setMatrixProbe] = useState<MatrixProbeResult | null>(null);
  const [webdavUrl, setWebdavUrl] = useState('');
  const [webdavStatus, setWebdavStatus] = useState<WebDavProbeResult | null>(null);

  const capClass = design.capsules.enabled ? `set-cap-${design.capsules.style}` : 'set-cap-off';

  const patchPortable = <K extends keyof AppSettingsSplit['portable']>(
    key: K,
    val: AppSettingsSplit['portable'][K]
  ) => {
    onUpdateSettings({
      ...settings,
      portable: { ...settings.portable, [key]: val },
    });
  };

  const filteredEvents = useMemo(() => {
    return events.filter((e) => {
      if (highlightTraceId && e.trace_id !== highlightTraceId) return false;
      if (monitorFilter === 'warn' && e.status !== 'warn' && e.status !== 'retry') return false;
      if (monitorFilter === 'error' && e.status !== 'error') return false;
      if (query.trim()) {
        const q = query.toLowerCase();
        return (
          e.message.toLowerCase().includes(q) ||
          e.module.toLowerCase().includes(q) ||
          e.source.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [events, highlightTraceId, monitorFilter, query]);

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
      <div className="settings-topbar">
        <div className="settings-head-row">
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <strong style={{ fontSize: 13.5 }}>Настройки</strong>
            <span style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>
              Единый табличный стандарт · 3 колонки
            </span>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <input
              type="text"
              className="argus-inp"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Поиск по всем настройкам…"
              style={{ width: 220, height: 26 }}
            />
            <UiButton
              size="xs"
              onClick={() =>
                onUpdateDesign({
                  ...design,
                  capsules: { ...design.capsules, enabled: !design.capsules.enabled },
                })
              }
            >
              Капсулы: {design.capsules.enabled ? 'Вкл' : 'Выкл'}
            </UiButton>
          </div>
        </div>
        <div className="settings-tabs-row">
          {SETTINGS_TABS.map((t) => (
            <button
              key={t.id}
              type="button"
              className={`set-tab${activeSubTab === t.id ? ' active' : ''}`}
              onClick={() => onSelectSubTab(t.id)}
            >
              <ArgusIcon name={t.icon} size={13} />
              <span>{t.label}</span>
            </button>
          ))}
        </div>
      </div>

      <UiSurface
        className={`settings-scroll ${capClass}`}
        gridMode={design.grid.mode}
      >
        {activeSubTab === 'appearance' && (
          <section className="set-group">
            <div className="set-group-head">
              <span>Язык и внешний вид</span>
              <span style={{ fontWeight: 400, color: 'var(--text-dim)', fontSize: 11 }}>Режим B</span>
            </div>
            <UiSettingsRow
              icon="globe"
              title="Язык интерфейса"
              subtitle="Переносимая секция portable в settings.json"
              statusNode={<UiBadge>{settings.portable.language === 'ru' ? 'Русский' : 'English'}</UiBadge>}
              controlNode={
                <UiSelect
                  value={settings.portable.language}
                  options={[
                    { value: 'ru', label: 'Русский (RU)' },
                    { value: 'en', label: 'English (EN)' },
                  ]}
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
              icon="layout"
              title="Положение навигации"
              subtitle="Боковое меню (Зона 1) или верхняя полоса"
              statusNode={<UiBadge>{layout.nav_position === 'left' ? 'Сбоку' : 'Сверху'}</UiBadge>}
              controlNode={
                <UiSelect
                  value={layout.nav_position}
                  options={[
                    { value: 'left', label: 'Сбоку (Зона 1)' },
                    { value: 'top', label: 'Сверху' },
                  ]}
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
                <UiSlider
                  value={design.sizes.font_px}
                  min={10}
                  max={22}
                  unit="px"
                  onChange={(v) => onUpdateDesign({ ...design, sizes: { ...design.sizes, font_px: v } })}
                />
              }
            />
          </section>
        )}

        {activeSubTab === 'animations' && (
          <>
            <IconStudioSection
              design={design}
              onChangeIcon={(icon_system) => onUpdateDesign({ ...design, icon_system })}
              onToast={onToast}
            />
            <section className="set-group">
              <div className="set-group-head"><span>Анимации интерфейса</span></div>
              <UiSettingsRow
                icon="sparkles"
                title="Уровень движения"
                subtitle="Плавность переходов и эффектов"
                statusNode={<UiBadge>{design.decorators.motion_level}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={design.decorators.motion_level}
                    options={[
                      { value: 'off', label: 'Выключено' },
                      { value: 'subtle', label: 'Сдержанный' },
                      { value: 'fluent', label: 'Fluent' },
                    ]}
                    onChange={(v) =>
                      onUpdateDesign({
                        ...design,
                        decorators: { ...design.decorators, motion_level: v as DesignConfig['decorators']['motion_level'] },
                      })
                    }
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
          </>
        )}

        {activeSubTab === 'diagnostics' && (
          <section className="set-group">
            <div className="set-group-head">
              <span>Реальный монитор активности ({filteredEvents.length})</span>
              <div style={{ display: 'flex', gap: 6 }}>
                <UiButton size="xs" variant={monitorFilter === 'all' ? 'accent' : 'default'} onClick={() => setMonitorFilter('all')}>Все</UiButton>
                <UiButton size="xs" variant={monitorFilter === 'warn' ? 'accent' : 'default'} onClick={() => setMonitorFilter('warn')}>Предупр.</UiButton>
                <UiButton size="xs" variant={monitorFilter === 'error' ? 'accent' : 'default'} onClick={() => setMonitorFilter('error')}>Ошибки</UiButton>
                <UiButton size="xs" onClick={() => tauriBridge.clearActivity()}>Очистить</UiButton>
              </div>
            </div>
            <div style={{ overflowX: 'auto' }}>
              <table className="argus-table" style={{ fontSize: 11.4 }}>
                <thead>
                  <tr>
                    <th style={{ width: 92 }}><div className="th-in">Время</div></th>
                    <th style={{ width: 150 }}><div className="th-in">Цепочка</div></th>
                    <th style={{ width: 88 }}><div className="th-in">Модуль</div></th>
                    <th style={{ width: 78 }}><div className="th-in c">Статус</div></th>
                    <th><div className="th-in">Шаг / Сообщение</div></th>
                    <th style={{ width: 120 }}><div className="th-in">Источник</div></th>
                    <th style={{ width: 72 }}><div className="th-in r">мс</div></th>
                  </tr>
                </thead>
                <tbody>
                  {filteredEvents.slice().reverse().map((ev) => (
                    <tr key={ev.id}>
                      <td className="mono tnum" style={{ color: 'var(--text-dim)' }}>
                        {new Date(ev.timestamp_ms).toLocaleTimeString('ru-RU')}
                      </td>
                      <td>{ev.action_title}</td>
                      <td style={{ color: 'var(--text-muted)' }}>{ev.module}</td>
                      <td style={{ textAlign: 'center' }}>
                        <UiBadge
                          tone={
                            ev.status === 'ok'
                              ? 'emerald'
                              : ev.status === 'warn' || ev.status === 'retry'
                                ? 'amber'
                                : ev.status === 'error'
                                  ? 'rose'
                                  : 'accent'
                          }
                        >
                          {ev.status}
                        </UiBadge>
                      </td>
                      <td>{ev.message}</td>
                      <td className="mono" style={{ fontSize: 10.6, color: 'var(--text-muted)' }}>{ev.source}</td>
                      <td
                        className="mono tnum"
                        style={{
                          textAlign: 'right',
                          background:
                            ev.duration_ms > 2000
                              ? 'rgba(251, 113, 133, 0.16)'
                              : ev.duration_ms > 500
                                ? 'rgba(217, 119, 6, 0.16)'
                                : undefined,
                          color:
                            ev.duration_ms > 2000
                              ? 'var(--rose)'
                              : ev.duration_ms > 500
                                ? 'var(--amber)'
                                : 'var(--text)',
                        }}
                      >
                        {ev.duration_ms}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>
        )}

        {activeSubTab === 'about' && (
          <section className="set-group">
            <div className="set-group-head"><span>О программе AsrX</span><span className="tnum mono">v1.5.0</span></div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 20, padding: 20 }}>
              <div onClick={() => setAboutReplay((n) => n + 1)} style={{ cursor: 'pointer' }} title="Кликните для сборки">
                <AsrxIconCanvas
                  size={96}
                  styleId={design.icon_system.header.style}
                  mode="swarm"
                  gridSize={design.icon_system.grid_size}
                  seamOpacityPct={design.icon_system.seam_opacity_pct}
                  enabled={design.icon_system.enabled}
                  glow
                  replayKey={aboutReplay}
                />
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                <div style={{ fontSize: 20, fontWeight: 700 }}>AsrX (TorrServerUI)</div>
                <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
                  Параллельная миграция Rust + Tauri v2 · Этап 3 (живые IPC, SQLite WAL, MatriX, Sidecar Hub, JacRed, WebDAV).
                </div>
                <div style={{ fontSize: 11.2, color: 'var(--text-dim)' }}>
                  Ядро: TorrServer / MatriX · librqbit · aria2c · libmpv · AmneziaWG / Tor · WebDAV E2EE · SQLite WAL.
                </div>
              </div>
            </div>
          </section>
        )}

        {activeSubTab === 'system' && (
          <>
            <SidecarHubPanel onToast={onToast} />
            <section className="set-group">
              <div className="set-group-head"><span>Поведение системы</span></div>
              <UiSettingsRow
                icon="monitor"
                title="Сворачивать в трей при закрытии"
                subtitle="Оставляет раздачи и службы активными"
                statusNode={<UiBadge tone={settings.portable.minimize_to_tray ? 'emerald' : 'default'}>{settings.portable.minimize_to_tray ? 'Вкл' : 'Выкл'}</UiBadge>}
                controlNode={<UiSwitch checked={settings.portable.minimize_to_tray} onChange={(v) => patchPortable('minimize_to_tray', v)} label="Вкл" />}
              />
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
                icon="bolt"
                title="Режим Эко"
                subtitle="Снижение фоновой активности CPU и сети"
                statusNode={<UiBadge tone={settings.portable.eco_mode ? 'amber' : 'default'}>{settings.portable.eco_mode ? 'Эко' : 'Стандарт'}</UiBadge>}
                controlNode={<UiSwitch checked={settings.portable.eco_mode} onChange={(v) => patchPortable('eco_mode', v)} label="Эко" />}
              />
            </section>
          </>
        )}

        {activeSubTab === 'matrix' && (
          <section className="set-group">
            <div className="set-group-head"><span>Движок TorrServer MatriX</span></div>
            <UiSettingsRow
              icon="server"
              title="Адрес сервера MatriX"
              subtitle="Локальный или удалённый HTTP API"
              statusNode={<UiBadge tone={matrixProbe?.online ? 'emerald' : matrixProbe ? 'rose' : 'default'}>{matrixProbe ? (matrixProbe.online ? `${matrixProbe.ping_ms} мс` : 'Offline') : '—'}</UiBadge>}
              controlNode={
                <div style={{ display: 'flex', gap: 6, width: '100%' }}>
                  <input
                    type="text"
                    className="argus-inp mono"
                    style={{ flex: 1, fontSize: 11 }}
                    value={matrixUrl}
                    onChange={(e) => {
                      setMatrixUrl(e.target.value);
                      onUpdateSettings({
                        ...settings,
                        device_local: { ...settings.device_local, torrserver_url: e.target.value },
                      });
                    }}
                  />
                  <UiButton
                    variant="primary"
                    size="xs"
                    onClick={async () => {
                      const res = await tauriBridge.probeMatrix(matrixUrl);
                      setMatrixProbe(res);
                      onToast(res.online ? `MatriX Online: ${res.version} (${res.ping_ms} мс)` : `MatriX недоступен: ${res.error || 'ошибка'}`);
                    }}
                  >
                    Проверить
                  </UiButton>
                </div>
              }
            />
          </section>
        )}

        {activeSubTab === 'webdav' && (
          <section className="set-group">
            <div className="set-group-head"><span>Синхронизация WebDAV</span></div>
            <UiSettingsRow
              icon="globe"
              title="URL сервера WebDAV"
              subtitle="Проверка PROPFIND с задержкой ответа"
              statusNode={<UiBadge tone={webdavStatus?.ok ? 'emerald' : webdavStatus ? 'rose' : 'default'}>{webdavStatus ? `HTTP ${webdavStatus.status_code}` : '—'}</UiBadge>}
              controlNode={
                <div style={{ display: 'flex', gap: 6, width: '100%' }}>
                  <input
                    type="text"
                    className="argus-inp mono"
                    style={{ flex: 1, fontSize: 11 }}
                    value={webdavUrl}
                    placeholder="https://webdav.example.com/AsrX"
                    onChange={(e) => setWebdavUrl(e.target.value)}
                  />
                  <UiButton
                    variant="primary"
                    size="xs"
                    onClick={async () => {
                      const res = await tauriBridge.probeWebDav(webdavUrl);
                      setWebdavStatus(res);
                      onToast(res.message);
                    }}
                  >
                    Тест
                  </UiButton>
                </div>
              }
            />
          </section>
        )}

        {activeSubTab === 'storage' && (
          <section className="set-group">
            <div className="set-group-head"><span>Хранилище и резервные копии</span></div>
            <UiSettingsRow
              icon="folder"
              title="Портативная папка данных (UserData)"
              subtitle="Рядом с исполняемым файлом AsrX.exe"
              statusNode={<UiBadge tone="emerald">Portable</UiBadge>}
              controlNode={
                <div style={{ display: 'flex', gap: 6, width: '100%' }}>
                  <input
                    type="text"
                    className="argus-inp mono"
                    value={settings.device_local.userdata_path}
                    readOnly
                    style={{ flex: 1, fontSize: 11 }}
                  />
                  <UiButton
                    size="xs"
                    onClick={async () => {
                      const res = await tauriBridge.revealUserDataFolder();
                      onToast(res);
                    }}
                  >
                    Открыть
                  </UiButton>
                </div>
              }
            />
            <UiSettingsRow
              icon="download"
              title="Экспорт профиля (.zip)"
              subtitle="design.json + layout.json + settings.json + table_v2_tabs.json + header_config.json"
              statusNode={<UiBadge tone="accent">ZIP</UiBadge>}
              controlNode={
                <UiButton
                  variant="primary"
                  size="xs"
                  onClick={async () => {
                    const res = await tauriBridge.exportProfileArchiveZip();
                    onToast(`Архив сохранён: ${res.files_count} файл(ов), ${Math.round(res.size_bytes / 1024)} КБ`);
                  }}
                >
                  Создать архив
                </UiButton>
              }
            />
          </section>
        )}

        {activeSubTab !== 'appearance' &&
          activeSubTab !== 'animations' &&
          activeSubTab !== 'diagnostics' &&
          activeSubTab !== 'about' &&
          activeSubTab !== 'system' &&
          activeSubTab !== 'matrix' &&
          activeSubTab !== 'webdav' &&
          activeSubTab !== 'storage' && (
            <section className="set-group">
              <div className="set-group-head">
                <span>{SETTINGS_TABS.find((t) => t.id === activeSubTab)?.label}</span>
                <span style={{ fontWeight: 400, color: 'var(--text-dim)', fontSize: 11 }}>
                  portable / device_local
                </span>
              </div>
              <UiSettingsRow
                icon="shield"
                title="Прокси / Маршрутизация"
                subtitle="Перенос в Tauri WebviewWindow и фоновые клиенты"
                statusNode={<UiBadge>{settings.portable.proxy_mode}</UiBadge>}
                controlNode={
                  <UiSelect
                    value={settings.portable.proxy_mode}
                    options={[
                      { value: 'direct', label: 'Напрямую' },
                      { value: 'auto', label: 'Авто (AWG/Tor)' },
                      { value: 'amneziawg', label: 'AmneziaWG' },
                      { value: 'tor', label: 'Tor' },
                    ]}
                    onChange={(v) => patchPortable('proxy_mode', v as AppSettingsSplit['portable']['proxy_mode'])}
                  />
                }
              />
              <UiSettingsRow
                icon="bolt"
                title="Режим Эко"
                subtitle="Снижение фоновой активности CPU и сети"
                statusNode={<UiBadge tone={settings.portable.eco_mode ? 'amber' : 'default'}>{settings.portable.eco_mode ? 'Эко' : 'Стандарт'}</UiBadge>}
                controlNode={<UiSwitch checked={settings.portable.eco_mode} onChange={(v) => patchPortable('eco_mode', v)} label="Эко" />}
              />
            </section>
          )}
      </UiSurface>
    </div>
  );
};

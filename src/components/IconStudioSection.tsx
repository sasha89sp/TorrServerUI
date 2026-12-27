import React, { useRef, useState } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import type { DesignConfig, IconStyleId, IconSystemConfig } from '../types/argus';
import { logUiAction } from '../utils/activityLogger';
import { buildCubes, exportIconPNG512, exportIconSVG } from '../utils/asrxIconMath';
import { AsrxIconCanvas } from './AsrxIconCanvas';
import { UiBadge } from './primitives/UiBadge';
import { UiButton, UiSelect, UiSlider, UiSwitch } from './primitives/UiControl';
import { UiSettingsRow } from './primitives/UiSettingsRow';

interface IconStudioSectionProps {
  design: DesignConfig;
  onChangeIcon: (next: IconSystemConfig) => void;
  onToast: (msg: string) => void;
}

const STYLE_OPTIONS: { value: IconStyleId; label: string }[] = [
  { value: 'classic_blue', label: 'Классика с подложкой' },
  { value: 'argus_dark', label: 'Argus Dark с подложкой' },
  { value: 'nobg_white_x', label: 'Без подложки (Белый X)' },
  { value: 'nobg_blue_x', label: 'Без подложки (Синий X)' },
];

const SPLASH_ACTIVE_MODE_OPTIONS: {
  value: Exclude<IconSystemConfig['splash']['mode'], 'off'>;
  label: string;
}[] = [
  { value: 'tetris', label: 'Тетрис (по умолчанию)' },
  { value: 'swarm', label: 'Слёт (Swarm)' },
  { value: 'vortex', label: 'Вихрь (Vortex)' },
  { value: 'random', label: 'Случайный' },
];

const SPLASH_MODE_LABELS: Record<string, string> = {
  tetris: 'Тетрис',
  swarm: 'Слёт',
  vortex: 'Вихрь',
  random: 'Случайно',
  off: 'Выкл',
};

export const IconStudioSection: React.FC<IconStudioSectionProps> = ({
  design,
  onChangeIcon,
  onToast,
}) => {
  const ic = design.icon_system;
  const [stageHovered, setStageHovered] = useState(false);
  const [headerHovered, setHeaderHovered] = useState(false);
  const [replayKey, setReplayKey] = useState(0);
  const [previewMode, setPreviewMode] = useState<'swarm' | 'tetris' | 'vortex' | 'live' | 'scatter_hover'>('swarm');
  const lastActiveSplashModeRef = useRef<Exclude<IconSystemConfig['splash']['mode'], 'off'>>(
    ic.splash.mode !== 'off' ? ic.splash.mode : 'tetris'
  );
  if (ic.splash.mode !== 'off') {
    lastActiveSplashModeRef.current = ic.splash.mode;
  }
  const splashEnabled = ic.splash.mode !== 'off';

  const cubeCount = buildCubes(ic.grid_size).length;

  const patch = (partial: Partial<IconSystemConfig>) => {
    const next = { ...ic, ...partial };
    onChangeIcon(next);
  };

  const applyOs = async (taskbarStyle: IconStyleId, trayStyle: IconStyleId) => {
    await tauriBridge.applyOsIcon(taskbarStyle, trayStyle, ic.grid_size, ic.seam_opacity_pct);
    onToast('Стиль системной иконки применён');
  };

  const applyPreset = (id: string) => {
    let next = structuredClone(ic);
    if (id === 'classic') {
      next = {
        ...next,
        enabled: true, grid_size: 18, seam_opacity_pct: 35,
        splash: { style: 'argus_dark', mode: 'swarm', glow_on_complete: true },
        header: { style: 'argus_dark', idle_mode: 'static', hover_click_mode: 'live', active_task_live: true },
        os_icon: { taskbar_style: 'argus_dark', tray_style: 'argus_dark', sync_with_header: false },
      };
    } else if (id === 'airy') {
      next = {
        ...next,
        enabled: true, grid_size: 18, seam_opacity_pct: 35,
        splash: { style: 'nobg_white_x', mode: 'vortex', glow_on_complete: true },
        header: { style: 'nobg_white_x', idle_mode: 'static', hover_click_mode: 'live', active_task_live: true },
        os_icon: { taskbar_style: 'nobg_white_x', tray_style: 'nobg_white_x', sync_with_header: false },
      };
    } else if (id === 'scatter') {
      next = {
        ...next,
        enabled: true, grid_size: 18, seam_opacity_pct: 40,
        splash: { style: 'nobg_blue_x', mode: 'swarm', glow_on_complete: true },
        header: { style: 'classic_blue', idle_mode: 'scatter_hover', hover_click_mode: 'swarm', active_task_live: true },
      };
    } else if (id === 'static') {
      next = {
        ...next,
        enabled: false,
        splash: { ...next.splash, mode: 'off', glow_on_complete: false },
        header: { ...next.header, idle_mode: 'static', hover_click_mode: 'off', active_task_live: false },
      };
    }
    onChangeIcon(next);
    setReplayKey((n) => n + 1);
    void tauriBridge.applyOsIcon(
      next.os_icon.taskbar_style,
      next.os_icon.tray_style,
      next.grid_size,
      next.seam_opacity_pct
    );
    onToast('Пресет иконки применён');
  };

  return (
    <section className="set-group">
      <div className="set-group-head">
        <span>Иконка и логотип AsrX (Canvas · 0.0% CPU в простое)</span>
        <span className="tnum mono" style={{ fontSize: 10.8, color: 'var(--text-muted)', fontWeight: 400 }}>
          {ic.grid_size}×{ic.grid_size} · {cubeCount} кубов
        </span>
      </div>

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'auto 1fr',
          gap: 16,
          padding: 14,
          borderBottom: '1px solid var(--border-soft)',
          background: 'rgba(0,0,0,0.14)',
          alignItems: 'center',
        }}
      >
        <div
          onMouseEnter={() => setStageHovered(true)}
          onMouseLeave={() => setStageHovered(false)}
          onClick={() => setReplayKey((n) => n + 1)}
          style={{
            width: 108,
            height: 108,
            borderRadius: 6,
            border: '1px solid var(--border)',
            background: 'var(--bg-table)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            cursor: 'pointer',
          }}
          title="Клик — перезапуск · Hover — тест россыпи"
        >
          <AsrxIconCanvas
            size={88}
            styleId={ic.header.style}
            mode={previewMode}
            gridSize={ic.grid_size}
            seamOpacityPct={ic.seam_opacity_pct}
            enabled={ic.enabled && design.decorators.motion_level !== 'off'}
            glow={ic.splash.glow_on_complete}
            hovered={stageHovered}
            replayKey={replayKey}
          />
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 8, minWidth: 0 }}>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
            {[
              { id: 'swarm' as const, lbl: 'Слёт' },
              { id: 'tetris' as const, lbl: 'Тетрис' },
              { id: 'vortex' as const, lbl: 'Вихрь' },
              { id: 'live' as const, lbl: 'Живой' },
              { id: 'scatter_hover' as const, lbl: 'Россыпь (Hover)' },
            ].map((m) => (
              <UiButton
                key={m.id}
                size="xs"
                variant={previewMode === m.id ? 'accent' : 'default'}
                onClick={() => {
                  setPreviewMode(m.id);
                  setReplayKey((n) => n + 1);
                }}
              >
                {m.lbl}
              </UiButton>
            ))}
          </div>

          <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 8 }}>
            <div
              onMouseEnter={() => setHeaderHovered(true)}
              onMouseLeave={() => setHeaderHovered(false)}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                padding: '3px 8px',
                borderRadius: 4,
                border: '1px solid var(--border)',
                background: 'var(--bg-input)',
              }}
              title="Мини-превью логотипа в шапке (32×32)"
            >
              <AsrxIconCanvas
                size={24}
                styleId={ic.header.style}
                mode={ic.header.idle_mode === 'scatter_hover' ? 'scatter_hover' : 'off'}
                gridSize={ic.grid_size}
                seamOpacityPct={ic.seam_opacity_pct}
                enabled={ic.enabled}
                hovered={headerHovered}
              />
              <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>Шапка 32 px</span>
            </div>
            <UiButton size="xs" variant="primary" onClick={() => setReplayKey((n) => n + 1)}>
              ▶ Проверить
            </UiButton>
            <UiButton size="xs" onClick={() => { exportIconSVG(ic.header.style, ic.grid_size, ic.seam_opacity_pct); onToast('Скачан SVG'); }}>
              SVG
            </UiButton>
            <UiButton size="xs" onClick={() => { exportIconPNG512(ic.header.style, ic.grid_size, ic.seam_opacity_pct); onToast('Скачан PNG 512 px'); }}>
              PNG 512
            </UiButton>
          </div>

          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
            <span style={{ fontSize: 11, color: 'var(--text-dim)', alignSelf: 'center' }}>Пресеты:</span>
            <UiButton size="xs" onClick={() => applyPreset('classic')}>Классика Argus</UiButton>
            <UiButton size="xs" onClick={() => applyPreset('airy')}>Без подложки</UiButton>
            <UiButton size="xs" onClick={() => applyPreset('scatter')}>Россыпь</UiButton>
            <UiButton size="xs" onClick={() => applyPreset('static')}>Статика</UiButton>
          </div>
        </div>
      </div>

      <UiSettingsRow
        icon="sparkles"
        title="Анимации кубиков"
        subtitle="Цикл rAF останавливается сразу после сборки"
        statusNode={<UiBadge tone={ic.enabled ? 'emerald' : 'default'}>{ic.enabled ? 'Вкл' : 'Статика'}</UiBadge>}
        controlNode={<UiSwitch checked={ic.enabled} onChange={(v) => patch({ enabled: v })} label={ic.enabled ? 'Вкл' : 'Выкл'} />}
      />
      <UiSettingsRow
        icon="layout"
        title="Заставка запуска (Splash)"
        subtitle={
          splashEnabled
            ? 'Бесрамочная сборка логотипа до открытия главного окна'
            : 'Отключена — при запуске сразу открывается главное окно'
        }
        statusNode={
          <UiBadge tone={splashEnabled ? 'emerald' : 'default'}>
            {splashEnabled ? `Вкл · ${SPLASH_MODE_LABELS[ic.splash.mode] ?? ic.splash.mode}` : 'Выкл'}
          </UiBadge>
        }
        controlNode={
          <UiSwitch
            checked={splashEnabled}
            onChange={(enabled) => {
              const nextMode: IconSystemConfig['splash']['mode'] = enabled
                ? lastActiveSplashModeRef.current
                : 'off';
              patch({
                splash: {
                  ...ic.splash,
                  mode: nextMode,
                },
              });
              logUiAction(
                'Заставка',
                'ok',
                'Переключатель заставки запуска',
                enabled
                  ? `Заставка запуска включена (mode=${nextMode})`
                  : 'Заставка запуска отключена (мгновенный старт)',
                { source: 'IconStudioSection', details: `splash.mode=${nextMode}` }
              );
              onToast(enabled ? 'Заставка запуска включена' : 'Заставка запуска отключена');
            }}
            label={splashEnabled ? 'Вкл' : 'Выкл'}
          />
        }
      />
      <UiSettingsRow
        icon="play"
        title="Режим анимации заставки"
        subtitle={
          splashEnabled
            ? 'Эффект сборки кубиков до показа интерфейса'
            : 'Выберите режим, чтобы снова включить заставку'
        }
        statusNode={
          <UiBadge tone={splashEnabled ? 'accent' : 'default'}>
            {SPLASH_MODE_LABELS[ic.splash.mode] ?? ic.splash.mode}
          </UiBadge>
        }
        controlNode={
          <UiSelect
            value={splashEnabled ? ic.splash.mode : lastActiveSplashModeRef.current}
            options={SPLASH_ACTIVE_MODE_OPTIONS}
            onChange={(v) => {
              const nextMode = v as Exclude<IconSystemConfig['splash']['mode'], 'off'>;
              lastActiveSplashModeRef.current = nextMode;
              patch({
                splash: {
                  ...ic.splash,
                  mode: nextMode,
                },
              });
              logUiAction(
                'Заставка',
                'ok',
                'Режим заставки запуска',
                `Выбран режим: ${SPLASH_MODE_LABELS[nextMode] ?? nextMode}`,
                { source: 'IconStudioSection', details: `splash.mode=${nextMode}` }
              );
            }}
          />
        }
      />
      <UiSettingsRow
        icon="sparkles"
        title="Стиль логотипа заставки"
        subtitle="Оформление парящих кубиков при старте"
        statusNode={<UiBadge>{ic.splash.glow_on_complete ? 'Свечение' : 'Обычный'}</UiBadge>}
        controlNode={
          <UiSelect
            value={ic.splash.style}
            options={STYLE_OPTIONS}
            onChange={(v) => patch({ splash: { ...ic.splash, style: v as IconStyleId } })}
          />
        }
      />
      <UiSettingsRow
        icon="monitor"
        title="Логотип в шапке (Зона 1)"
        subtitle="Палитра логотипа внутри интерфейса"
        statusNode={<UiBadge>{ic.header.idle_mode === 'scatter_hover' ? 'Россыпь' : 'Статика'}</UiBadge>}
        controlNode={
          <UiSelect
            value={ic.header.style}
            options={STYLE_OPTIONS}
            onChange={(v) => patch({ header: { ...ic.header, style: v as IconStyleId } })}
          />
        }
      />
      <UiSettingsRow
        icon="shield"
        title="Иконка панели задач / Dock"
        subtitle="Обновляется через apply_os_icon без перезапуска"
        statusNode={<UiBadge tone="accent">{ic.os_icon.taskbar_style}</UiBadge>}
        controlNode={
          <UiSelect
            value={ic.os_icon.taskbar_style}
            options={STYLE_OPTIONS}
            onChange={(v) => {
              const s = v as IconStyleId;
              patch({ os_icon: { ...ic.os_icon, taskbar_style: s } });
              void applyOs(s, ic.os_icon.tray_style);
            }}
          />
        }
      />
      <UiSettingsRow
        icon="sliders"
        title="Плотность сетки"
        subtitle="Количество микрокубиков в монолите X + Play"
        statusNode={<span className="tnum mono">{ic.grid_size}×{ic.grid_size}</span>}
        controlNode={
          <div className="seg-row">
            {([14, 18, 24] as const).map((n) => (
              <button
                key={n}
                type="button"
                className={`seg-btn${ic.grid_size === n ? ' active' : ''}`}
                onClick={() => patch({ grid_size: n })}
              >
                {n}×{n}
              </button>
            ))}
          </div>
        }
      />
      <UiSettingsRow
        icon="eye"
        title="Яркость швов кубиков"
        subtitle="Выраженность граней и микро-фасок"
        statusNode={<span className="tnum mono">{ic.seam_opacity_pct}%</span>}
        controlNode={
          <UiSlider
            value={ic.seam_opacity_pct}
            min={0}
            max={100}
            unit="%"
            onChange={(v) => patch({ seam_opacity_pct: v })}
          />
        }
      />
    </section>
  );
};

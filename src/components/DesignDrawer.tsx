import React, { useState } from 'react';
import { ARGUS_ACCENTS, ARGUS_THEMES } from '../data/argusCatalog';
import type { DesignConfig, LayoutConfig, ThemeId } from '../types/argus';
import { logUiAction } from '../utils/activityLogger';
import { ArgusIcon } from './ArgusIcon';
import { UiButton, UiSlider, UiSwitch } from './primitives/UiControl';

interface DesignDrawerProps {
  design: DesignConfig;
  layout: LayoutConfig;
  onUpdateDesign: (next: DesignConfig) => void;
  onUpdateLayout: (next: LayoutConfig) => void;
  onSaveSnapshot: () => void;
  onRescueReset: () => void;
  onClose: () => void;
}

export const DesignDrawer: React.FC<DesignDrawerProps> = ({
  design,
  layout,
  onUpdateDesign,
  onUpdateLayout,
  onSaveSnapshot,
  onRescueReset,
  onClose,
}) => {
  const [showJson, setShowJson] = useState(false);

  const setSize = (key: keyof DesignConfig['sizes'], val: number) => {
    onUpdateDesign({ ...design, sizes: { ...design.sizes, [key]: val } });
  };

  return (
    <aside className="design-drawer">
      <div className="drawer-head">
        <strong style={{ fontSize: 12.6 }}>Студия дизайна Argus</strong>
        <div style={{ display: 'flex', gap: 4 }}>
          <UiButton size="xs" onClick={() => setShowJson((v) => !v)}>
            {showJson ? 'Ползунки' : 'JSON'}
          </UiButton>
          <button type="button" className="btn-icon" onClick={onClose}>
            <ArgusIcon name="x" size={14} />
          </button>
        </div>
      </div>

      <div className="drawer-body">
        {showJson ? (
          <pre className="json-box">{JSON.stringify(design, null, 2)}</pre>
        ) : (
          <>
            <div>
              <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 6 }}>6 встроенных тем</div>
              <div className="theme-grid">
                {(Object.keys(ARGUS_THEMES) as ThemeId[]).map((id) => {
                  const t = ARGUS_THEMES[id];
                  return (
                    <button
                      key={id}
                      type="button"
                      className={`theme-card${design.theme === id ? ' active' : ''}`}
                      onClick={() => onUpdateDesign({ ...design, theme: id })}
                    >
                      <div style={{ display: 'flex', gap: 4 }}>
                        <span style={{ width: 11, height: 11, borderRadius: 99, background: t.base, border: '1px solid rgba(255,255,255,0.2)' }} />
                        <span style={{ width: 11, height: 11, borderRadius: 99, background: t.table, border: '1px solid rgba(255,255,255,0.2)' }} />
                      </div>
                      <span style={{ fontSize: 11.4 }}>{t.name}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div>
              <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 6 }}>Акцентный цвет</div>
              <div style={{ display: 'flex', gap: 8 }}>
                {ARGUS_ACCENTS.map((a) => (
                  <button
                    key={a.id}
                    type="button"
                    title={a.label}
                    onClick={() => onUpdateDesign({ ...design, accent: a.hex })}
                    style={{
                      width: 22,
                      height: 22,
                      borderRadius: 999,
                      background: a.hex,
                      border: design.accent === a.hex ? '2px solid var(--text)' : '2px solid transparent',
                      cursor: 'pointer',
                    }}
                  />
                ))}
              </div>
            </div>

            <div>
              <div style={{ fontSize: 11, color: 'var(--text-dim)', marginBottom: 5 }}>Сетка</div>
              <div className="seg-row">
                {([
                  { id: 'none', lbl: 'Нет' },
                  { id: 'rows_only', lbl: 'Строки' },
                  { id: 'full', lbl: 'Полная' },
                ] as const).map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    className={`seg-btn${design.grid.mode === m.id ? ' active' : ''}`}
                    onClick={() => onUpdateDesign({ ...design, grid: { ...design.grid, mode: m.id } })}
                  >
                    {m.lbl}
                  </button>
                ))}
              </div>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <div style={{ fontSize: 11, color: 'var(--text-dim)' }}>Непрерывные размеры (px / %)</div>
              <UiSlider value={design.sizes.table_row_px} min={24} max={84} unit="px" onChange={(v) => setSize('table_row_px', v)} />
              <div style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: -5 }}>Высота строк таблицы</div>
              <UiSlider value={design.sizes.poster_px} min={18} max={72} unit="px" onChange={(v) => setSize('poster_px', v)} />
              <div style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: -5 }}>Размер постера в таблице</div>
              <UiSlider value={design.sizes.font_px} min={10} max={22} unit="px" onChange={(v) => setSize('font_px', v)} />
              <div style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: -5 }}>Базовый шрифт</div>
              <UiSlider value={design.sizes.left_nav_px} min={160} max={320} unit="px" onChange={(v) => setSize('left_nav_px', v)} />
              <div style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: -5 }}>Ширина левого меню</div>
              <UiSlider value={design.sizes.search_px} min={220} max={640} unit="px" onChange={(v) => setSize('search_px', v)} />
              <div style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: -5 }}>Ширина поиска (ось Зоны 3)</div>
              <UiSlider value={design.grid.opacity_pct} min={0} max={30} unit="%" onChange={(v) => onUpdateDesign({ ...design, grid: { ...design.grid, opacity_pct: v } })} />
              <div style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: -5 }}>Яркость сетки</div>
              <UiSlider value={design.decorators.mica_glow_pct} min={0} max={100} unit="%" onChange={(v) => onUpdateDesign({ ...design, decorators: { ...design.decorators, mica_glow_pct: v } })} />
              <div style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: -5 }}>Верхний блик Mica</div>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, paddingTop: 6, borderTop: '1px solid var(--border-soft)' }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.6 }}>
                <span>Навигация сверху</span>
                <UiSwitch
                  checked={layout.nav_position === 'top'}
                  onChange={(v) => onUpdateLayout({ ...layout, nav_position: v ? 'top' : 'left' })}
                />
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.6 }}>
                <span>Тепловые подсветки</span>
                <UiSwitch
                  checked={design.decorators.heatmaps}
                  onChange={(v) => onUpdateDesign({ ...design, decorators: { ...design.decorators, heatmaps: v } })}
                />
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.6 }}>
                <span>Полоска прогресса 2 px</span>
                <UiSwitch
                  checked={design.decorators.progress_underline}
                  onChange={(v) => onUpdateDesign({ ...design, decorators: { ...design.decorators, progress_underline: v } })}
                />
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.6 }}>
                <span>Скрыть кнопки «⚙»</span>
                <UiSwitch
                  checked={design.hide_gear_buttons}
                  onChange={(v) => onUpdateDesign({ ...design, hide_gear_buttons: v })}
                />
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.6 }} title="Боковые панели и шапка чуть темнее, тонкая рамка рабочей зоны">
                <span>Контраст таблицы и боковых зон</span>
                <UiSwitch
                  checked={Boolean(design.decorators.panel_depth_contrast)}
                  onChange={(v) => {
                    onUpdateDesign({ ...design, decorators: { ...design.decorators, panel_depth_contrast: v } });
                    logUiAction('Дизайн', 'ok', 'Переключён стиль интерфейса', `panel_depth_contrast → ${v ? 'вкл' : 'выкл'}`);
                  }}
                />
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.6 }} title="Лёгкий акцентный тинт заголовков колонок таблицы">
                <span>Акцентный тинт заголовка</span>
                <UiSwitch
                  checked={Boolean(design.decorators.accent_thead_tint)}
                  onChange={(v) => {
                    onUpdateDesign({ ...design, decorators: { ...design.decorators, accent_thead_tint: v } });
                    logUiAction('Дизайн', 'ok', 'Переключён стиль интерфейса', `accent_thead_tint → ${v ? 'вкл' : 'выкл'}`);
                  }}
                />
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.6 }} title="Акцентное разделение и подсветка карточек в развёрнутом режиме">
                <span>Акцентная подсветка карточек</span>
                <UiSwitch
                  checked={Boolean(design.decorators.expanded_card_accent)}
                  onChange={(v) => {
                    onUpdateDesign({ ...design, decorators: { ...design.decorators, expanded_card_accent: v } });
                    logUiAction('Дизайн', 'ok', 'Переключён стиль интерфейса', `expanded_card_accent → ${v ? 'вкл' : 'выкл'}`);
                  }}
                />
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.6 }} title="Матовые микро-пилюли для высоких КП/IMDb, сидов, 4K/1080p и HDR">
                <span>Матовые пилюли рейтингов</span>
                <UiSwitch
                  checked={Boolean(design.decorators.soft_metric_pills)}
                  onChange={(v) => {
                    onUpdateDesign({ ...design, decorators: { ...design.decorators, soft_metric_pills: v } });
                    logUiAction('Дизайн', 'ok', 'Переключён стиль интерфейса', `soft_metric_pills → ${v ? 'вкл' : 'выкл'}`);
                  }}
                />
              </div>
            </div>

            <div style={{ display: 'flex', gap: 6, paddingTop: 6 }}>
              <UiButton variant="primary" style={{ flex: 1 }} onClick={onSaveSnapshot}>
                Снимок профиля
              </UiButton>
              <UiButton variant="rose" onClick={onRescueReset} title="Ctrl+Shift+R">
                Сброс
              </UiButton>
            </div>
          </>
        )}
      </div>
    </aside>
  );
};

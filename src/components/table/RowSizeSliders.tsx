import React from 'react';
import type { RowViewMode } from '../../types/tableV2';
import { logUiAction } from '../../utils/activityLogger';
import {
  clampExpandedHeaderScalePct,
  clampExpandedIconScalePct,
  clampExpandedPosterPx,
  DEFAULT_EXPANDED_HEADER_SCALE_PCT,
  DEFAULT_EXPANDED_ICON_SCALE_PCT,
  DEFAULT_EXPANDED_POSTER_PX,
} from '../../utils/mediaText';
import { UiSlider } from '../primitives/UiControl';

interface RowSizeSlidersProps {
  rowHeightPx: number;
  defaultRowHeightPx?: number;
  isCustomHeight: boolean;
  widthScalePct: number;
  onChangeRowHeight: (px: number) => void;
  onResetRowHeight: () => void;
  onChangeWidthScale: (pct: number) => void;
  onResetWidthScale: () => void;
  rowViewMode?: RowViewMode;
  expandedPosterPx?: number;
  expandedHeaderScalePct?: number;
  expandedIconScalePct?: number;
  expandedShowDesc?: boolean;
  onChangeRowViewMode?: (mode: RowViewMode) => void;
  onChangeExpandedPosterPx?: (px: number) => void;
  onChangeExpandedHeaderScalePct?: (pct: number) => void;
  onChangeExpandedIconScalePct?: (pct: number) => void;
  onChangeExpandedShowDesc?: (show: boolean) => void;
  descCheckboxLabel?: string;
  hideWidthScale?: boolean;
  scopeLabel?: string;
  compact?: boolean;
}

export const RowSizeSliders: React.FC<RowSizeSlidersProps> = ({
  rowHeightPx,
  defaultRowHeightPx = 38,
  isCustomHeight,
  widthScalePct,
  onChangeRowHeight,
  onResetRowHeight,
  onChangeWidthScale,
  onResetWidthScale,
  rowViewMode = 'compact',
  expandedPosterPx = DEFAULT_EXPANDED_POSTER_PX,
  expandedHeaderScalePct = DEFAULT_EXPANDED_HEADER_SCALE_PCT,
  expandedIconScalePct = DEFAULT_EXPANDED_ICON_SCALE_PCT,
  expandedShowDesc = true,
  onChangeRowViewMode,
  onChangeExpandedPosterPx,
  onChangeExpandedHeaderScalePct,
  onChangeExpandedIconScalePct,
  onChangeExpandedShowDesc,
  descCheckboxLabel = 'Показывать описание фильма (2–3 строки)',
  hideWidthScale = false,
  scopeLabel,
  compact = false,
}) => {
  const isCustomScale = widthScalePct !== 100;
  const safePosterPx = clampExpandedPosterPx(expandedPosterPx);
  const safeScalePct = clampExpandedHeaderScalePct(expandedHeaderScalePct);
  const safeIconScalePct = clampExpandedIconScalePct(expandedIconScalePct);
  const scaledTitlePx = Math.round((14 * safeScalePct) / 100);
  const scaledIconPx = Math.round((13 * safeIconScalePct) / 100);
  const showModeBlock = Boolean(onChangeRowViewMode);
  const isExpanded = rowViewMode === 'expanded_poster';

  const switchMode = (nextMode: RowViewMode) => {
    if (nextMode !== rowViewMode) {
      logUiAction(
        'Таблица',
        'ok',
        'Изменён вид строк',
        `${nextMode === 'expanded_poster' ? 'Расширенный с постером' : 'Компактный'}${scopeLabel ? ` · ${scopeLabel}` : ''}`
      );
    }
    onChangeRowViewMode?.(nextMode);
  };

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        gap: compact ? 8 : 12,
        padding: compact ? '8px 10px' : '12px 14px',
        borderRadius: 8,
        background: 'var(--bg-chrome)',
        border: '1px solid var(--border-soft)',
      }}
    >
      {showModeBlock && (
        <div
          style={{
            display: 'flex',
            flexDirection: 'column',
            gap: compact ? 7 : 9,
            paddingBottom: isExpanded && compact ? 0 : compact ? 6 : 8,
            borderBottom: isExpanded && hideWidthScale ? 'none' : '1px solid var(--border-soft)',
          }}
        >
          <div
            style={{
              fontSize: 10.8,
              fontWeight: 600,
              letterSpacing: '0.04em',
              textTransform: 'uppercase',
              color: 'var(--text-muted)',
            }}
          >
            Настройки отображения строки{scopeLabel ? ` · ${scopeLabel}` : ''}
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <span style={{ fontSize: 11.6, color: 'var(--text-muted)', minWidth: 52 }}>Режим:</span>
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <button
                type="button"
                className={`argus-btn xs${!isExpanded ? ' accent' : ''}`}
                style={{
                  height: 26,
                  padding: '0 10px',
                  fontSize: 11.5,
                  borderRadius: 6,
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 6,
                }}
                onClick={() => switchMode('compact')}
              >
                <span
                  style={{
                    width: 8,
                    height: 8,
                    borderRadius: 999,
                    border: `2px solid ${!isExpanded ? 'var(--accent)' : 'var(--text-dim)'}`,
                    background: !isExpanded ? 'var(--accent)' : 'transparent',
                  }}
                />
                <span>Компактный</span>
              </button>
              <button
                type="button"
                className={`argus-btn xs${isExpanded ? ' accent' : ''}`}
                style={{
                  height: 26,
                  padding: '0 10px',
                  fontSize: 11.5,
                  borderRadius: 6,
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 6,
                }}
                onClick={() => switchMode('expanded_poster')}
              >
                <span
                  style={{
                    width: 8,
                    height: 8,
                    borderRadius: 999,
                    border: `2px solid ${isExpanded ? 'var(--accent)' : 'var(--text-dim)'}`,
                    background: isExpanded ? 'var(--accent)' : 'transparent',
                  }}
                />
                <span>Расширенный с постером (новый вид)</span>
              </button>
            </div>
          </div>

          {isExpanded && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8, marginTop: 2 }}>
              <div
                style={{
                  display: 'flex',
                  flexWrap: 'wrap',
                  alignItems: 'center',
                  gap: '6px 10px',
                }}
              >
                <span style={{ fontSize: 11.6, color: 'var(--text-muted)', flex: '1 1 160px', maxWidth: 210 }}>
                  Размер постера:
                </span>
                <div style={{ flex: '2 1 150px', minWidth: 130 }}>
                  <UiSlider
                    value={safePosterPx}
                    min={100}
                    max={240}
                    step={5}
                    unit="px"
                    onChange={(v) => onChangeExpandedPosterPx?.(clampExpandedPosterPx(v))}
                  />
                </div>
                <span style={{ fontSize: 10.6, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
                  (высота строки подстраивается)
                </span>
              </div>

              <div
                style={{
                  display: 'flex',
                  flexWrap: 'wrap',
                  alignItems: 'center',
                  gap: '6px 10px',
                }}
              >
                <span style={{ fontSize: 11.6, color: 'var(--text-muted)', flex: '1 1 160px', maxWidth: 210 }}>
                  Масштаб текста верхней строки:
                </span>
                <div style={{ flex: '2 1 150px', minWidth: 130 }}>
                  <UiSlider
                    value={safeScalePct}
                    min={80}
                    max={130}
                    step={5}
                    unit="%"
                    onChange={(v) => onChangeExpandedHeaderScalePct?.(clampExpandedHeaderScalePct(v))}
                  />
                </div>
                <span className="tnum" style={{ fontSize: 11, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
                  {safeScalePct}% ({scaledTitlePx} px)
                </span>
              </div>

              {onChangeExpandedIconScalePct && (
                <div
                  style={{
                    display: 'flex',
                    flexWrap: 'wrap',
                    alignItems: 'center',
                    gap: '6px 10px',
                  }}
                >
                  <span style={{ fontSize: 11.6, color: 'var(--text-muted)', flex: '1 1 160px', maxWidth: 210 }}>
                    Размер значков действий:
                  </span>
                  <div style={{ flex: '2 1 150px', minWidth: 130 }}>
                    <UiSlider
                      value={safeIconScalePct}
                      min={80}
                      max={200}
                      step={5}
                      unit="%"
                      onChange={(v) => onChangeExpandedIconScalePct(clampExpandedIconScalePct(v))}
                    />
                  </div>
                  <span className="tnum" style={{ fontSize: 11, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
                    {safeIconScalePct}% ({scaledIconPx} px)
                  </span>
                </div>
              )}

              <label
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 7,
                  fontSize: 11.6,
                  color: 'var(--text)',
                  cursor: 'pointer',
                  userSelect: 'none',
                }}
              >
                <input
                  type="checkbox"
                  checked={expandedShowDesc}
                  onChange={(e) => onChangeExpandedShowDesc?.(e.target.checked)}
                  style={{ accentColor: 'var(--accent)', cursor: 'pointer' }}
                />
                <span>{descCheckboxLabel}</span>
              </label>

              <div style={{ fontSize: 10.4, color: 'var(--text-dim)' }}>
                Постер занимает всю высоту строки слева; верхняя 1/3 — колонки и значки строго по таблице, нижние 2/3 — описание.
              </div>
            </div>
          )}
        </div>
      )}

      {(!isExpanded || !hideWidthScale) && (
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: compact
              ? 'repeat(auto-fit, minmax(190px, 1fr))'
              : 'repeat(auto-fit, minmax(220px, 1fr))',
            gap: compact ? 8 : 12,
          }}
        >
          {!isExpanded && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                <span style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>
                  Высота (толщина) строк{scopeLabel ? ` · ${scopeLabel}` : ''}
                </span>
                {isCustomHeight && (
                  <button
                    type="button"
                    className="argus-btn xs"
                    style={{ height: 18, padding: '0 6px', fontSize: 10 }}
                    onClick={onResetRowHeight}
                    title={`Сбросить к общему (${defaultRowHeightPx} px)`}
                  >
                    Сброс
                  </button>
                )}
              </div>
              <UiSlider
                value={rowHeightPx}
                min={24}
                max={84}
                step={1}
                unit="px"
                onChange={onChangeRowHeight}
              />
              {!compact && (
                <span style={{ fontSize: 10, color: 'var(--text-dim)' }}>
                  {isCustomHeight
                    ? `Своя высота для раздела (общая: ${defaultRowHeightPx} px)`
                    : `Общая из темы (${defaultRowHeightPx} px) — сдвиньте, чтобы запомнить отдельно`}
                </span>
              )}
            </div>
          )}

          {!hideWidthScale && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                <span style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>
                  Масштаб ширины таблицы
                </span>
                {isCustomScale && (
                  <button
                    type="button"
                    className="argus-btn xs"
                    style={{ height: 18, padding: '0 6px', fontSize: 10 }}
                    onClick={onResetWidthScale}
                    title="Сбросить масштаб к 100%"
                  >
                    100%
                  </button>
                )}
              </div>
              <UiSlider
                value={widthScalePct}
                min={60}
                max={180}
                step={5}
                unit="%"
                onChange={onChangeWidthScale}
              />
              {!compact && (
                <span style={{ fontSize: 10, color: 'var(--text-dim)' }}>
                  Пропорционально растягивает или сужает колонки этого раздела
                </span>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
};

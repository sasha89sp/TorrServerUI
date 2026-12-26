import React from 'react';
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
  scopeLabel,
  compact = false,
}) => {
  const isCustomScale = widthScalePct !== 100;

  return (
    <div
      style={{
        display: 'grid',
        gridTemplateColumns: compact
          ? 'repeat(auto-fit, minmax(190px, 1fr))'
          : 'repeat(auto-fit, minmax(220px, 1fr))',
        gap: compact ? 8 : 12,
        padding: compact ? '6px 8px' : '10px 12px',
        borderRadius: 6,
        background: 'var(--bg-chrome)',
        border: '1px solid var(--border-soft)',
      }}
    >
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
    </div>
  );
};

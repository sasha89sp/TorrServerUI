import React from 'react';

interface UiButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: 'default' | 'primary' | 'accent' | 'rose';
  size?: 'normal' | 'xs';
}

export const UiButton: React.FC<UiButtonProps> = ({
  variant = 'default',
  size = 'normal',
  className = '',
  children,
  ...rest
}) => {
  const cls = [
    'argus-btn',
    variant !== 'default' ? variant : '',
    size === 'xs' ? 'xs' : '',
    className,
  ]
    .filter(Boolean)
    .join(' ');
  return (
    <button type="button" className={cls} {...rest}>
      {children}
    </button>
  );
};

interface UiSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: string;
  title?: string;
  disabled?: boolean;
}

export const UiSwitch: React.FC<UiSwitchProps> = ({ checked, onChange, label, title, disabled }) => (
  <div
    className="cap-switch-box"
    title={title}
    style={disabled ? { opacity: 0.5, pointerEvents: 'none' } : undefined}
  >
    {label && <span style={{ fontSize: 11.2, color: 'var(--text-muted)' }}>{label}</span>}
    <label className="argus-switch">
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(e) => {
          if (!disabled) onChange(e.target.checked);
        }}
      />
      <span className="argus-slider" />
    </label>
  </div>
);

interface UiSelectProps {
  value: string;
  options: { value: string; label: string }[];
  onChange: (value: string) => void;
  compact?: boolean;
  style?: React.CSSProperties;
}

export const UiSelect: React.FC<UiSelectProps> = ({
  value,
  options,
  onChange,
  compact,
  style,
}) => (
  <select
    className={`argus-select${compact ? ' compact' : ''}`}
    value={value}
    onChange={(e) => onChange(e.target.value)}
    style={style}
  >
    {options.map((opt) => (
      <option key={opt.value} value={opt.value}>
        {opt.label}
      </option>
    ))}
  </select>
);

interface UiSliderProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (val: number) => void;
  unit?: string;
}

export const UiSlider: React.FC<UiSliderProps> = ({
  value,
  min,
  max,
  step = 1,
  onChange,
  unit = '',
}) => (
  <div style={{ display: 'flex', alignItems: 'center', gap: 8, width: '100%' }}>
    <input
      type="range"
      min={min}
      max={max}
      step={step}
      value={value}
      onChange={(e) => onChange(Number(e.target.value))}
      style={{ flex: 1, accentColor: 'var(--accent)', cursor: 'pointer' }}
    />
    <span className="tnum mono" style={{ fontSize: 10.8, color: 'var(--text-muted)', minWidth: 42, textAlign: 'right' }}>
      {value}
      {unit}
    </span>
  </div>
);

import React from 'react';

interface UiStatusWidgetProps {
  label?: string;
  value: string;
  tone?: 'default' | 'emerald' | 'accent' | 'amber' | 'rose';
  dot?: boolean;
  pulse?: boolean;
  onClick?: () => void;
  title?: string;
  className?: string;
}

export const UiStatusWidget: React.FC<UiStatusWidgetProps> = ({
  label,
  value,
  tone = 'default',
  dot = false,
  pulse = false,
  onClick,
  title,
  className = '',
}) => {
  const colorVar =
    tone === 'emerald'
      ? 'var(--emerald)'
      : tone === 'accent'
        ? 'var(--accent)'
        : tone === 'amber'
          ? 'var(--amber)'
          : tone === 'rose'
            ? 'var(--rose)'
            : 'var(--text)';
  const content = (
    <>
      {dot && (
        <span
          className={`status-dot ${tone === 'default' ? 'muted' : tone}${pulse ? ' pulse' : ''}`}
        />
      )}
      {label && <span>{label}:</span>}
      <strong className="tnum" style={{ color: colorVar }}>
        {value}
      </strong>
    </>
  );
  if (onClick) {
    return (
      <button
        type="button"
        className={`sb-chip clickable ${className}`}
        onClick={onClick}
        title={title}
      >
        {content}
      </button>
    );
  }
  return (
    <div className={`sb-chip ${className}`} title={title}>
      {content}
    </div>
  );
};

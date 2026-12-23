import React from 'react';

interface UiBadgeProps {
  tone?: 'default' | 'emerald' | 'accent' | 'amber' | 'rose';
  dot?: boolean;
  pulse?: boolean;
  children: React.ReactNode;
}

export const UiBadge: React.FC<UiBadgeProps> = ({
  tone = 'default',
  dot = false,
  pulse = false,
  children,
}) => (
  <span className={`ui-badge${tone !== 'default' ? ` ${tone}` : ''}`}>
    {dot && (
      <span
        className={`status-dot ${tone === 'default' ? 'muted' : tone}${pulse ? ' pulse' : ''}`}
      />
    )}
    <span>{children}</span>
  </span>
);

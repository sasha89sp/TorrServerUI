import React from 'react';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export interface PlaybackLaunchStatus {
  phase: 'searching' | 'matrix' | 'hls' | 'playing' | 'error';
  text: string;
  detail?: string;
}

interface PlaybackLaunchStatusBarProps {
  status: PlaybackLaunchStatus | null;
  onCancel?: () => void;
}

export const PlaybackLaunchStatusBar: React.FC<PlaybackLaunchStatusBarProps> = ({
  status,
  onCancel,
}) => {
  if (!status) return null;
  const tone =
    status.phase === 'playing'
      ? 'emerald'
      : status.phase === 'error'
        ? 'rose'
        : 'accent';

  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 8,
        minHeight: 28,
        padding: '3px 12px',
        background: 'var(--bg-elevated, #20232a)',
        borderTop: '1px solid var(--border, #2a2f38)',
        fontSize: 11.4,
        flexShrink: 0,
        flexWrap: 'wrap',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
        <ArgusIcon name={status.phase === 'error' ? 'info' : 'play'} size={12} />
        <UiBadge tone={tone}>
          {status.phase === 'playing' ? 'Старт' : status.phase === 'error' ? 'Ошибка' : 'Запуск'}
        </UiBadge>
        <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
          {status.text}
        </span>
        {status.detail && (
          <span style={{ opacity: 0.68, fontSize: 10.8, whiteSpace: 'nowrap' }}>
            {status.detail}
          </span>
        )}
      </div>
      {onCancel && status.phase !== 'playing' && (
        <UiButton size="xs" onClick={onCancel}>
          {status.phase === 'error' ? 'Скрыть' : 'Отмена'}
        </UiButton>
      )}
    </div>
  );
};

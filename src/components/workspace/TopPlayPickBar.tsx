import React from 'react';
import type { MediaRow } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export interface TopPlayPickPrompt {
  mode: 'ask' | 'played';
  query: string;
  picked: MediaRow;
  reason: string;
  candidatesCount: number;
}

interface TopPlayPickBarProps {
  prompt: TopPlayPickPrompt;
  onPlayPicked: () => void;
  onShowAll: () => void;
  onDismiss: () => void;
}

export const TopPlayPickBar: React.FC<TopPlayPickBarProps> = ({
  prompt,
  onPlayPicked,
  onShowAll,
  onDismiss,
}) => (
  <div
    style={{
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      gap: 8,
      padding: '4px 10px',
      background: 'rgba(52, 211, 153, 0.08)',
      borderTop: '1px solid var(--border-soft, rgba(255,255,255,0.08))',
      fontSize: 11.4,
      flexWrap: 'wrap',
    }}
  >
    <div style={{ display: 'flex', alignItems: 'center', gap: 7, minWidth: 0, flex: '1 1 200px' }}>
      <UiBadge tone={prompt.mode === 'played' ? 'emerald' : 'accent'}>
        {prompt.mode === 'played' ? 'Автовыбор' : 'Лучшая раздача'}
      </UiBadge>
      <span
        style={{
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          whiteSpace: 'nowrap',
          fontWeight: 500,
        }}
        title={prompt.picked.title}
      >
        {prompt.picked.title}
      </span>
      <span style={{ opacity: 0.72, fontSize: 10.8, whiteSpace: 'nowrap' }}>
        {prompt.reason}
      </span>
    </div>
    <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
      {prompt.mode === 'ask' && (
        <UiButton size="xs" variant="primary" onClick={onPlayPicked}>
          <ArgusIcon name="play" size={11} />
          <span>Смотреть</span>
        </UiButton>
      )}
      <UiButton size="xs" onClick={onShowAll}>
        {prompt.mode === 'played' ? `Другой вариант (${prompt.candidatesCount})` : `Все варианты (${prompt.candidatesCount})`}
      </UiButton>
      <UiButton size="xs" onClick={onDismiss} title="Закрыть">
        ×
      </UiButton>
    </div>
  </div>
);

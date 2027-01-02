import React from 'react';
import type { SmartInputMatch } from '../../utils/smartInputRouter';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

interface SmartInputActionBarProps {
  match: SmartInputMatch;
  busy?: boolean;
  onPlay?: () => void;
  onSendToTv?: () => void;
  onDownload?: () => void;
  onDismiss: () => void;
}

export const SmartInputActionBar: React.FC<SmartInputActionBarProps> = ({
  match,
  busy = false,
  onPlay,
  onSendToTv,
  onDownload,
  onDismiss,
}) => {
  const shortText = match.raw.length > 64 ? `${match.raw.slice(0, 61)}…` : match.raw;
  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 8,
        padding: '4px 10px',
        background: 'rgba(34, 211, 238, 0.08)',
        borderTop: '1px solid var(--border-soft, rgba(255,255,255,0.08))',
        fontSize: 11.4,
        flexWrap: 'wrap',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 7, minWidth: 0, flex: '1 1 180px' }}>
        <UiBadge tone={match.badgeTone}>{match.badgeLabel}</UiBadge>
        <span
          className="mono"
          style={{
            fontSize: 10.8,
            color: 'var(--text-muted)',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
          title={match.raw}
        >
          {shortText}
        </span>
      </div>
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
        {match.canPlayDirect && onPlay && (
          <UiButton size="xs" variant="primary" disabled={busy} onClick={onPlay}>
            <ArgusIcon name="play" size={11} />
            <span>Смотреть</span>
          </UiButton>
        )}
        {match.canSendToTv && onSendToTv && (
          <UiButton size="xs" disabled={busy} onClick={onSendToTv}>
            <ArgusIcon name="tv" size={11} />
            <span>На ТВ</span>
          </UiButton>
        )}
        {onDownload && (
          <UiButton size="xs" disabled={busy} onClick={onDownload}>
            <ArgusIcon name="download" size={11} />
            <span>{match.downloadLabel}</span>
          </UiButton>
        )}
        <UiButton size="xs" onClick={onDismiss} title="Закрыть">
          ×
        </UiButton>
      </div>
    </div>
  );
};

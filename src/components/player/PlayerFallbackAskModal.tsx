import React from 'react';
import { ArgusIcon } from '../ArgusIcon';
import { UiButton } from '../primitives/UiControl';

interface PlayerFallbackAskModalProps {
  title: string;
  errorText: string;
  onUseBuiltinHls: () => void;
  onPickExternal: () => void;
  onClose: () => void;
}

export const PlayerFallbackAskModal: React.FC<PlayerFallbackAskModalProps> = ({
  title,
  errorText,
  onUseBuiltinHls,
  onPickExternal,
  onClose,
}) => (
  <div
    style={{
      position: 'fixed',
      inset: 0,
      zIndex: 1210,
      background: 'rgba(6, 8, 12, 0.72)',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      padding: 12,
    }}
    onClick={(e) => {
      if (e.target === e.currentTarget) onClose();
    }}
  >
    <div
      style={{
        width: 'min(440px, 100%)',
        background: 'var(--bg-surface, #151820)',
        border: '1px solid var(--border, #2a2f38)',
        borderRadius: 10,
        padding: '14px 16px',
        display: 'flex',
        flexDirection: 'column',
        gap: 10,
        boxShadow: '0 20px 56px rgba(0,0,0,0.6)',
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 13, fontWeight: 600 }}>
        <ArgusIcon name="play" size={14} />
        <span>Внешний плеер не запустился</span>
      </div>
      <div style={{ fontSize: 11.8, color: 'var(--text-muted)', lineHeight: 1.45 }}>
        Для <strong style={{ color: 'var(--text)' }}>{title}</strong> не удалось открыть mpv / VLC.
        {errorText ? ` (${errorText})` : ''} Можно смотреть прямо в окне через встроенный HLS-плеер.
      </div>
      <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', justifyContent: 'flex-end' }}>
        <UiButton size="xs" variant="primary" onClick={onUseBuiltinHls}>
          Смотреть здесь (HLS)
        </UiButton>
        <UiButton size="xs" onClick={onPickExternal}>
          Указать плеер…
        </UiButton>
        <UiButton size="xs" onClick={onClose}>
          Закрыть
        </UiButton>
      </div>
    </div>
  </div>
);

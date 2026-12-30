import React, { useEffect } from 'react';
import type { MediaRow } from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';

export interface PendingDeleteRequest {
  actionId: 'act_remove_list' | 'act_delete_disk';
  row: MediaRow;
  title: string;
  description: string;
  confirmLabel: string;
  variant: 'warn' | 'danger';
  mode:
    | 'trash_forever'
    | 'favorite_remove'
    | 'history_remove'
    | 'playlist_only'
    | 'rqbit_forget'
    | 'rqbit_delete'
    | 'aria2_remove'
    | 'matrix_delete'
    | 'list_remove';
  activePlId?: string;
  activePlName?: string;
}

interface ConfirmDeleteModalProps {
  request: PendingDeleteRequest;
  onConfirm: () => void;
  onCancel: () => void;
}

export const ConfirmDeleteModal: React.FC<ConfirmDeleteModalProps> = ({
  request,
  onConfirm,
  onCancel,
}) => {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onCancel();
      } else if (e.key === 'Enter') {
        e.preventDefault();
        onConfirm();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onCancel, onConfirm]);

  const isDanger = request.variant === 'danger';

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={request.title}
      onClick={onCancel}
    >
      <div
        className="v2-modal"
        style={{
          width: 'min(440px, calc(100vw - 28px))',
          maxHeight: 'none',
          padding: 0,
          overflow: 'hidden',
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            padding: '12px 14px',
            borderBottom: '1px solid var(--border)',
          }}
        >
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              width: 26,
              height: 26,
              borderRadius: 6,
              background: isDanger ? 'rgba(251,113,133,0.14)' : 'rgba(245,158,11,0.14)',
              color: isDanger ? 'var(--rose)' : 'var(--amber)',
              flexShrink: 0,
            }}
          >
            <ArgusIcon name={isDanger ? 'trash' : 'minus'} size={14} />
          </span>
          <div style={{ fontWeight: 600, fontSize: 13.5, flex: 1, minWidth: 0 }}>
            {request.title}
          </div>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 24, height: 24 }}
            onClick={onCancel}
            aria-label="Отмена"
            title="Закрыть (Esc)"
          >
            <ArgusIcon name="x" size={13} />
          </button>
        </div>

        <div style={{ padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 8 }}>
          <div
            style={{
              fontWeight: 500,
              fontSize: 12.6,
              color: 'var(--text)',
              wordBreak: 'break-word',
            }}
          >
            «{request.row.title}»
          </div>
          <div style={{ fontSize: 12, color: 'var(--text-muted)', lineHeight: 1.45 }}>
            {request.description}
          </div>
        </div>

        <div
          style={{
            display: 'flex',
            justifyContent: 'flex-end',
            gap: 8,
            padding: '10px 14px',
            borderTop: '1px solid var(--border-soft)',
            background: 'var(--bg-thead)',
          }}
        >
          <button
            type="button"
            className="argus-btn sm"
            onClick={onCancel}
          >
            Отмена
          </button>
          <button
            type="button"
            className={`argus-btn sm ${isDanger ? 'rose' : 'primary'}`}
            onClick={onConfirm}
            autoFocus
          >
            <ArgusIcon name={isDanger ? 'trash' : 'minus'} size={12} />
            <span>{request.confirmLabel}</span>
          </button>
        </div>
      </div>
    </div>
  );
};

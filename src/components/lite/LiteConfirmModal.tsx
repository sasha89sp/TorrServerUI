import React from 'react';
import { AlertTriangle, X } from 'lucide-react';

interface LiteConfirmModalProps {
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

export const LiteConfirmModal: React.FC<LiteConfirmModalProps> = ({
  title,
  message,
  confirmLabel = 'Подтвердить',
  cancelLabel = 'Отмена',
  danger = false,
  onConfirm,
  onCancel,
}) => (
  <div className="lite-modal-overlay" role="dialog" aria-modal="true" aria-label={title} onClick={onCancel}>
    <div className="lite-modal-card lite-modal-narrow" onClick={(e) => e.stopPropagation()}>
      <div className="lite-modal-head">
        <h2 className="lite-tv-modal-title">
          <AlertTriangle size={22} />
          <span>{title}</span>
        </h2>
        <button type="button" className="lite-modal-close" onClick={onCancel} aria-label="Закрыть">
          <X size={20} />
        </button>
      </div>
      <p className="lite-modal-desc">{message}</p>
      <div className="lite-modal-actions">
        <button type="button" className="lite-btn lite-btn-dl lite-btn-lg" onClick={onCancel}>
          {cancelLabel}
        </button>
        <button
          type="button"
          className={`lite-btn lite-btn-lg ${danger ? 'lite-btn-danger' : 'lite-btn-play'}`}
          onClick={onConfirm}
        >
          {confirmLabel}
        </button>
      </div>
    </div>
  </div>
);

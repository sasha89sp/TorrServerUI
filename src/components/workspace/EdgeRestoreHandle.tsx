import React, { useRef } from 'react';
import { ArgusIcon } from '../ArgusIcon';

interface EdgeRestoreHandleProps {
  /** Which screen edge the handle sits on. */
  edge: 'right' | 'left';
  panelLabel?: string;
  onOpen: () => void;
}

export const EdgeRestoreHandle: React.FC<EdgeRestoreHandleProps> = ({
  edge,
  panelLabel = 'правую панель',
  onOpen,
}) => {
  const dragRef = useRef<{ startX: number; triggered: boolean } | null>(null);

  const handlePointerDown = (e: React.PointerEvent<HTMLButtonElement>) => {
    dragRef.current = { startX: e.clientX, triggered: false };
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);

    const onMove = (ev: PointerEvent) => {
      const cur = dragRef.current;
      if (!cur || cur.triggered) return;
      const inward = edge === 'right' ? cur.startX - ev.clientX : ev.clientX - cur.startX;
      if (inward >= 18) {
        cur.triggered = true;
        onOpen();
      }
    };

    const cleanup = () => {
      el.releasePointerCapture(e.pointerId);
      el.removeEventListener('pointermove', onMove);
      el.removeEventListener('pointerup', onUp);
      el.removeEventListener('pointercancel', cleanup);
      dragRef.current = null;
    };

    const onUp = () => {
      const cur = dragRef.current;
      cleanup();
      if (cur && !cur.triggered) {
        onOpen();
      }
    };

    el.addEventListener('pointermove', onMove);
    el.addEventListener('pointerup', onUp);
    el.addEventListener('pointercancel', cleanup);
  };

  return (
    <button
      type="button"
      className={`edge-restore-handle${edge === 'left' ? ' on-left' : ''}`}
      onPointerDown={handlePointerDown}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          onOpen();
        }
      }}
      title={`Нажмите или потяните к центру, чтобы открыть ${panelLabel}`}
      aria-label={`Открыть ${panelLabel}`}
      data-log-action={`Язычок возврата (${panelLabel})`}
    >
      <ArgusIcon name={edge === 'right' ? 'chevron-left' : 'chevron-right'} size={13} />
    </button>
  );
};

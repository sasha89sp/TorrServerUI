import React, { useRef, useState } from 'react';

interface PanelSplitterProps {
  /** Called continuously during mouse/touch drag with cumulative deltaX since drag start. */
  onResizeDelta: (deltaX: number, initialWidth: number) => void;
  /** Called once when drag finishes so the parent can persist settings. */
  onResizeCommit?: (finalWidth: number) => void;
  onDoubleClick?: () => void;
  getInitialWidth: () => number;
  side: 'left' | 'right';
  title?: string;
}

export const PanelSplitter: React.FC<PanelSplitterProps> = ({
  onResizeDelta,
  onResizeCommit,
  onDoubleClick,
  getInitialWidth,
  side,
  title = 'Потяните, чтобы изменить ширину панели',
}) => {
  const [dragging, setDragging] = useState(false);
  const startXRef = useRef(0);
  const initWRef = useRef(0);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    startXRef.current = e.clientX;
    initWRef.current = getInitialWidth();
    setDragging(true);
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);

    const onMove = (ev: PointerEvent) => {
      const rawDelta = ev.clientX - startXRef.current;
      const directed = side === 'left' ? rawDelta : -rawDelta;
      onResizeDelta(directed, initWRef.current);
    };

    const onUp = (ev: PointerEvent) => {
      target.releasePointerCapture(ev.pointerId);
      setDragging(false);
      target.removeEventListener('pointermove', onMove);
      target.removeEventListener('pointerup', onUp);
      target.removeEventListener('pointercancel', onUp);
      if (onResizeCommit) {
        const rawDelta = ev.clientX - startXRef.current;
        const directed = side === 'left' ? rawDelta : -rawDelta;
        onResizeCommit(initWRef.current + directed);
      }
    };

    target.addEventListener('pointermove', onMove);
    target.addEventListener('pointerup', onUp);
    target.addEventListener('pointercancel', onUp);
  };

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      className={`panel-splitter${dragging ? ' dragging' : ''}`}
      onPointerDown={handlePointerDown}
      onDoubleClick={onDoubleClick}
      title={title}
    />
  );
};

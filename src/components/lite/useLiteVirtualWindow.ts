import { useEffect, useState } from 'react';

interface UseLiteVirtualWindowArgs {
  scrollRef: React.RefObject<HTMLDivElement | null>;
  itemCount: number;
  estimatedRowHeight: number;
  enabled: boolean;
  overscan?: number;
}

export interface LiteVirtualWindow {
  startIndex: number;
  endIndex: number;
  topSpacerPx: number;
  bottomSpacerPx: number;
}

/**
 * Lightweight fixed-estimate vertical windowing for Lite Mode tables.
 * Dramatically cuts mounted DOM rows and decoded poster images on long lists (170+ items).
 */
export function useLiteVirtualWindow({
  scrollRef,
  itemCount,
  estimatedRowHeight,
  enabled,
  overscan = 6,
}: UseLiteVirtualWindowArgs): LiteVirtualWindow {
  const [viewport, setViewport] = useState<{ scrollTop: number; height: number }>({
    scrollTop: 0,
    height: 900,
  });

  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !enabled) return;

    let rafId = 0;
    const sync = () => {
      rafId = 0;
      setViewport((prev) => {
        const nextTop = el.scrollTop;
        const nextH = el.clientHeight || 900;
        if (Math.abs(prev.scrollTop - nextTop) < 16 && Math.abs(prev.height - nextH) < 16) {
          return prev;
        }
        return { scrollTop: nextTop, height: nextH };
      });
    };
    const schedule = () => {
      if (!rafId) rafId = window.requestAnimationFrame(sync);
    };

    sync();
    el.addEventListener('scroll', schedule, { passive: true });
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(schedule) : null;
    if (ro) ro.observe(el);
    return () => {
      el.removeEventListener('scroll', schedule);
      ro?.disconnect();
      if (rafId) window.cancelAnimationFrame(rafId);
    };
  }, [scrollRef, enabled, itemCount]);

  if (!enabled || itemCount <= 28) {
    return {
      startIndex: 0,
      endIndex: itemCount,
      topSpacerPx: 0,
      bottomSpacerPx: 0,
    };
  }

  const rowH = Math.max(48, estimatedRowHeight);
  const rawStart = Math.floor(viewport.scrollTop / rowH);
  const visibleCount = Math.ceil(viewport.height / rowH);
  const startIndex = Math.max(0, rawStart - overscan);
  const endIndex = Math.min(itemCount, rawStart + visibleCount + overscan);

  return {
    startIndex,
    endIndex,
    topSpacerPx: startIndex * rowH,
    bottomSpacerPx: Math.max(0, (itemCount - endIndex) * rowH),
  };
}

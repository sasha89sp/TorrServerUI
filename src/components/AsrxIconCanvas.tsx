import React, { useEffect, useRef } from 'react';
import type { IconAnimMode, IconStyleId } from '../types/argus';
import { renderIconFrame } from '../utils/asrxIconMath';

interface AsrxIconCanvasProps {
  size: number;
  styleId: IconStyleId;
  mode: IconAnimMode;
  gridSize: 14 | 18 | 24;
  seamOpacityPct: number;
  enabled: boolean;
  glow?: boolean;
  replayKey?: number;
  hovered?: boolean;
  activeTaskLive?: boolean;
  staticPad?: boolean;
  className?: string;
  title?: string;
  onClick?: () => void;
  onProgress?: (pct: number) => void;
  progress?: number;
}

/**
 * Single-<canvas> micro-cube renderer implementing strict 0.0% CPU in idle:
 * stops requestAnimationFrame immediately once assembly finishes, scatter_hover
 * settles, tab is hidden (document.hidden), or animations/lite mode are off.
 */
export const AsrxIconCanvas: React.FC<AsrxIconCanvasProps> = ({
  size,
  styleId,
  mode,
  gridSize,
  seamOpacityPct,
  enabled,
  glow = false,
  replayKey = 0,
  hovered = false,
  activeTaskLive = false,
  className,
  title,
  onClick,
  onProgress,
  progress,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const rafRef = useRef<number | null>(null);
  const hoverLerpRef = useRef<number>(hovered ? 1 : 0);
  const progressCbRef = useRef(onProgress);
  progressCbRef.current = onProgress;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(size * dpr);
    canvas.height = Math.round(size * dpr);
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const stopLoop = () => {
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
    };

    const resolvedMode: IconAnimMode =
      mode === 'random'
        ? (['swarm', 'tetris', 'vortex'] as const)[Math.abs(replayKey) % 3]
        : mode;

    const animAllowed = enabled && resolvedMode !== 'off';
    const needsContinuousLive =
      animAllowed && (resolvedMode === 'live' || (activeTaskLive && hovered));

    if (typeof progress === 'number' && Number.isFinite(progress)) {
      const clamped = Math.max(0, Math.min(100, progress));
      if (clamped >= 100) {
        renderIconFrame(ctx, size, styleId, 'off', gridSize, seamOpacityPct, 0, 1, glow, false);
      } else {
        const mappedT = (clamped / 100) * 1.32;
        const drawMode: IconAnimMode = resolvedMode === 'off' ? 'tetris' : resolvedMode;
        renderIconFrame(ctx, size, styleId, drawMode, gridSize, seamOpacityPct, mappedT, 1, glow, true);
      }
      progressCbRef.current?.(Math.round(clamped));
      return;
    }

    const isPaused = () =>
      document.hidden || document.documentElement.classList.contains('asrx-webview-sleeping');

    if (!animAllowed || isPaused()) {
      renderIconFrame(ctx, size, styleId, 'off', gridSize, seamOpacityPct, 0, 1, glow, false);
      progressCbRef.current?.(100);
      return;
    }

    let startNow = performance.now();
    let lastNow = startNow;

    const tick = (now: number) => {
      if (isPaused()) {
        stopLoop();
        return;
      }
      const dt = Math.min(0.05, Math.max(0.001, (now - lastNow) / 1000));
      lastNow = now;
      const elapsed = (now - startNow) / 1000;

      if (resolvedMode === 'scatter_hover') {
        const target = hovered ? 1 : 0;
        const speed = hovered ? 9.5 : 5.5;
        hoverLerpRef.current += (target - hoverLerpRef.current) * Math.min(1, dt * speed);
        if (Math.abs(target - hoverLerpRef.current) < 0.003) {
          hoverLerpRef.current = target;
        }
        const pct = renderIconFrame(
          ctx, size, styleId, 'scatter_hover', gridSize, seamOpacityPct, elapsed, hoverLerpRef.current, glow, true
        );
        progressCbRef.current?.(pct);
        if (hoverLerpRef.current !== target) {
          rafRef.current = requestAnimationFrame(tick);
        } else {
          rafRef.current = null; // 0.0% CPU at rest
        }
        return;
      }

      if (needsContinuousLive) {
        renderIconFrame(ctx, size, styleId, 'live', gridSize, seamOpacityPct, elapsed, 1, glow, true);
        progressCbRef.current?.(100);
        rafRef.current = requestAnimationFrame(tick);
        return;
      }

      // One-shot assembly: swarm / tetris / vortex
      const pct = renderIconFrame(
        ctx, size, styleId, resolvedMode, gridSize, seamOpacityPct, elapsed, 1, glow, true
      );
      progressCbRef.current?.(pct);
      if (elapsed < 1.38) {
        rafRef.current = requestAnimationFrame(tick);
      } else {
        // Render final crisp static frame and completely stop rAF
        renderIconFrame(ctx, size, styleId, 'off', gridSize, seamOpacityPct, 0, 1, glow, false);
        progressCbRef.current?.(100);
        rafRef.current = null;
      }
    };

    const onVisibility = () => {
      if (isPaused()) {
        stopLoop();
      } else if (needsContinuousLive) {
        startNow = performance.now();
        lastNow = startNow;
        rafRef.current = requestAnimationFrame(tick);
      }
    };
    document.addEventListener('visibilitychange', onVisibility);
    window.addEventListener('asrx:webview-sleep', onVisibility);
    rafRef.current = requestAnimationFrame(tick);

    return () => {
      document.removeEventListener('visibilitychange', onVisibility);
      window.removeEventListener('asrx:webview-sleep', onVisibility);
      stopLoop();
    };
  }, [size, styleId, mode, gridSize, seamOpacityPct, enabled, glow, replayKey, hovered, activeTaskLive, progress]);

  return (
    <canvas
      ref={canvasRef}
      width={size}
      height={size}
      style={{ width: size, height: size, display: 'block', flexShrink: 0 }}
      className={className}
      title={title}
      onClick={onClick}
    />
  );
};

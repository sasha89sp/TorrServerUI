import React, { useEffect, useRef, useState } from 'react';
import type { DesignConfig } from '../types/argus';
import { AsrxIconCanvas } from './AsrxIconCanvas';

interface SplashScreenProps {
  design: DesignConfig;
  loadProgress?: number;
  onFinish: () => void;
}

/**
 * Minimal startup splash: displays ONLY the AsrX app icon assembling in Tetris mode.
 * Assembly speed directly tracks the real app loading progress (0 -> 100%).
 */
export const SplashScreen: React.FC<SplashScreenProps> = ({
  design,
  loadProgress,
  onFinish,
}) => {
  const ic = design.icon_system;
  const [visualPct, setVisualPct] = useState(0);
  const targetRef = useRef<number>(typeof loadProgress === 'number' ? loadProgress : 100);
  const doneRef = useRef(false);
  const finishRef = useRef(onFinish);
  finishRef.current = onFinish;

  useEffect(() => {
    targetRef.current = typeof loadProgress === 'number' ? loadProgress : 100;
  }, [loadProgress]);

  useEffect(() => {
    let rafId = 0;
    let last = performance.now();
    let current = 0;

    const step = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.004, (now - last) / 1000));
      last = now;
      const target = targetRef.current;

      if (current < target) {
        // Chase real boot progress smoothly; fast boot finishes quickly without artificial clutter
        const gap = target - current;
        const speed = Math.max(72, gap * 5.2);
        current = Math.min(target, current + speed * dt);
        setVisualPct(current);
      }

      if (current >= 99.6 && target >= 100) {
        setVisualPct(100);
        if (!doneRef.current) {
          doneRef.current = true;
          window.setTimeout(() => finishRef.current(), 180);
        }
        return;
      }

      rafId = requestAnimationFrame(step);
    };

    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  }, []);

  const splashStyle =
    ic.splash.style === 'classic_blue'
      ? 'nobg_white_x'
      : ic.splash.style === 'argus_dark'
        ? 'nobg_blue_x'
        : ic.splash.style;

  return (
    <div className="splash-overlay" onClick={onFinish}>
      <AsrxIconCanvas
        size={132}
        styleId={splashStyle}
        mode="tetris"
        gridSize={ic.grid_size}
        seamOpacityPct={ic.seam_opacity_pct}
        enabled
        glow={ic.splash.glow_on_complete}
        progress={visualPct}
      />
    </div>
  );
};

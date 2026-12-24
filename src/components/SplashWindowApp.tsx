import React, { useEffect, useRef, useState } from 'react';
import { tauriBridge } from '../api/tauriBridge';
import { DEFAULT_DESIGN } from '../data/argusCatalog';
import type { DesignConfig } from '../types/argus';
import { AsrxIconCanvas } from './AsrxIconCanvas';

/**
 * Dedicated frameless transparent splash window (`/?splash=1`).
 * Displays ONLY the floating Tetris AsrX icon whose assembly speed matches real boot progress,
 * then fades out and triggers `finish_splash_transition` to reveal the main window smoothly.
 */
export const SplashWindowApp: React.FC = () => {
  const [design, setDesign] = useState<DesignConfig>(DEFAULT_DESIGN);
  const [visualPct, setVisualPct] = useState(8);
  const [fading, setFading] = useState(false);
  const targetRef = useRef(10);
  const doneRef = useRef(false);

  useEffect(() => {
    void tauriBridge.loadDesign().then((d) => setDesign(d)).catch(() => undefined);
    void tauriBridge.getBootProgress().then((p) => {
      if (p > targetRef.current) targetRef.current = p;
    });
    const unsub = tauriBridge.subscribeBootProgress((p) => {
      if (p > targetRef.current) targetRef.current = p;
    });
    return () => unsub();
  }, []);

  useEffect(() => {
    let rafId = 0;
    let last = performance.now();
    let current = 8;

    const step = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.004, (now - last) / 1000));
      last = now;
      const target = targetRef.current;

      if (current < target) {
        const gap = target - current;
        // Fast boot -> fast catchup; slower boot -> smooth steady assembly
        const speed = Math.max(48, gap * 4.8);
        current = Math.min(target, current + speed * dt);
        setVisualPct(current);
      }

      if (current >= 99.6 && target >= 100) {
        setVisualPct(100);
        if (!doneRef.current) {
          doneRef.current = true;
          setFading(true);
          window.setTimeout(() => {
            void tauriBridge.finishSplashTransition();
          }, 220);
        }
        return;
      }

      rafId = requestAnimationFrame(step);
    };

    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  }, []);

  const ic = design.icon_system;
  // Always keep splash floating with no rectangular card background (white X + blue Play).
  const splashStyle =
    ic.splash.style === 'classic_blue'
      ? 'nobg_white_x'
      : ic.splash.style === 'argus_dark'
        ? 'nobg_blue_x'
        : ic.splash.style;

  return (
    <div
      onClick={() => void tauriBridge.finishSplashTransition()}
      style={{
        width: '100vw',
        height: '100vh',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        background: 'transparent',
        opacity: fading ? 0 : 1,
        transform: fading ? 'scale(1.06)' : 'scale(1)',
        transition: 'opacity 0.22s ease, transform 0.22s ease',
        userSelect: 'none',
        cursor: 'default',
      }}
    >
      <AsrxIconCanvas
        size={156}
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

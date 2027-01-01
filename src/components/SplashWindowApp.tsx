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
  const [visualPct, setVisualPct] = useState(12);
  const [fading, setFading] = useState(false);
  const targetRef = useRef(12);
  const doneRef = useRef(false);

  useEffect(() => {
    void tauriBridge
      .loadDesign()
      .then((d) => {
        setDesign(d);
        const splashOff =
          d.decorators.motion_level === 'off' ||
          !d.icon_system.enabled ||
          d.icon_system.splash.mode === 'off';
        if (splashOff && !doneRef.current) {
          doneRef.current = true;
          void tauriBridge.finishSplashTransition();
        }
      })
      .catch(() => undefined);
    void tauriBridge.getBootProgress().then((p) => {
      if (p > targetRef.current) targetRef.current = p;
    });
    const unsub = tauriBridge.subscribeBootProgress((p) => {
      if (p > targetRef.current) targetRef.current = p;
    });
    const pollId = window.setInterval(() => {
      if (doneRef.current || targetRef.current >= 100) {
        window.clearInterval(pollId);
        return;
      }
      void tauriBridge.getBootProgress().then((p) => {
        if (p > targetRef.current) targetRef.current = p;
        if (p >= 100) window.clearInterval(pollId);
      });
    }, 250);
    return () => {
      window.clearInterval(pollId);
      unsub();
    };
  }, []);

  useEffect(() => {
    let rafId = 0;
    let last = performance.now();
    let current = 12;

    const step = (now: number) => {
      if (doneRef.current) return;
      const dt = Math.min(0.05, Math.max(0.004, (now - last) / 1000));
      last = now;
      const target = targetRef.current;

      if (current < target) {
        const gap = target - current;
        const speed = Math.max(125, gap * 7.5);
        current = Math.min(target, current + speed * dt);
        setVisualPct(current);
      }

      if (current >= 99.5 && target >= 100) {
        setVisualPct(100);
        if (!doneRef.current) {
          doneRef.current = true;
          setFading(true);
          window.setTimeout(() => {
            void tauriBridge.finishSplashTransition();
          }, 160);
        }
        return;
      }

      rafId = requestAnimationFrame(step);
    };

    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  }, []);

  const ic = design.icon_system;
  const splashMode = ic.splash.mode === 'off' ? 'tetris' : ic.splash.mode;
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
        transform: fading ? 'scale(1.05)' : 'scale(1)',
        transition: 'opacity 0.16s ease, transform 0.16s ease',
        userSelect: 'none',
        cursor: 'default',
      }}
    >
      <AsrxIconCanvas
        size={156}
        styleId={splashStyle}
        mode={splashMode}
        gridSize={ic.grid_size}
        seamOpacityPct={ic.seam_opacity_pct}
        enabled
        glow={ic.splash.glow_on_complete}
        progress={visualPct}
      />
    </div>
  );
};

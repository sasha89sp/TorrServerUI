import React, { useEffect, useState } from 'react';
import type { DesignConfig } from '../types/argus';
import { AsrxIconCanvas } from './AsrxIconCanvas';

interface SplashScreenProps {
  design: DesignConfig;
  onFinish: () => void;
}

export const SplashScreen: React.FC<SplashScreenProps> = ({ design, onFinish }) => {
  const [pct, setPct] = useState(0);
  const ic = design.icon_system;

  useEffect(() => {
    const t = window.setTimeout(onFinish, 1450);
    return () => window.clearTimeout(t);
  }, [onFinish]);

  return (
    <div className="splash-overlay" onClick={onFinish} title="Кликните, чтобы пропустить заставку">
      <div className="splash-card" onClick={(e) => e.stopPropagation()}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 18 }}>
          <AsrxIconCanvas
            size={84}
            styleId={ic.splash.style}
            mode={ic.splash.mode}
            gridSize={ic.grid_size}
            seamOpacityPct={ic.seam_opacity_pct}
            enabled={ic.enabled && design.decorators.motion_level !== 'off'}
            glow={ic.splash.glow_on_complete}
            onProgress={setPct}
          />
          <div>
            <div style={{ fontSize: 24, fontWeight: 700, letterSpacing: '-0.02em', color: '#f8fafc', lineHeight: 1.1 }}>
              AsrX
            </div>
            <div style={{ fontSize: 11.5, color: '#949ba8', marginTop: 5 }}>
              {pct >= 100 ? 'Готово к работе · Argus Standard' : 'Сборка модульного ядра Argus…'}
            </div>
          </div>
        </div>
        <div className="splash-track">
          <div className="splash-fill" style={{ width: `${pct}%` }} />
        </div>
        <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10.6, color: '#6e6e77' }} className="tnum">
          <span>TorrServer MatriX · librqbit · Tauri v2</span>
          <span>{pct}%</span>
        </div>
      </div>
    </div>
  );
};

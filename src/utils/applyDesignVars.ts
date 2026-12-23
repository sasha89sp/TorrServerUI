import { ARGUS_ACCENTS, ARGUS_THEMES } from '../data/argusCatalog';
import type { DesignConfig } from '../types/argus';
import { normalizeDesignConfig } from './normalizeConfig';

function hexToRgbTuple(hex: string): string {
  const found = ARGUS_ACCENTS.find((a) => a.hex.toLowerCase() === hex.toLowerCase());
  if (found) return found.rgb;
  const clean = hex.replace('#', '');
  if (clean.length === 6) {
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    if (!Number.isNaN(r) && !Number.isNaN(g) && !Number.isNaN(b)) {
      return `${r}, ${g}, ${b}`;
    }
  }
  return '34, 211, 238';
}

export function applyDesignToDocument(rawDesign: DesignConfig): void {
  const design = normalizeDesignConfig(rawDesign);
  const root = document.documentElement;
  const theme = ARGUS_THEMES[design.theme] || ARGUS_THEMES.argus_graphite;
  root.style.setProperty('--bg-base', theme.base);
  root.style.setProperty('--bg-chrome', theme.chrome);
  root.style.setProperty('--bg-table', theme.table);
  root.style.setProperty('--bg-thead', theme.thead);
  root.style.setProperty('--bg-surface', theme.surf);
  root.style.setProperty('--bg-elevated', theme.elev);
  root.style.setProperty('--bg-row-alt', theme.alt);
  root.style.setProperty('--bg-row-hover', theme.hover);
  root.style.setProperty('--bg-selected', theme.sel);
  root.style.setProperty('--bg-input', theme.inp);
  root.style.setProperty('--bg-icon-box', theme.ico);
  root.style.setProperty('--border', theme.border);
  root.style.setProperty('--border-th', theme.light ? '#d5dbe5' : '#2c2c30');
  root.style.setProperty('--border-modal', theme.light ? '#cbd5e1' : '#38383d');
  root.style.setProperty('--border-soft', theme.light ? 'rgba(15, 23, 42, 0.08)' : 'rgba(255, 255, 255, 0.07)');
  root.style.setProperty('--text', theme.text);
  root.style.setProperty('--text-muted', theme.muted);
  root.style.setProperty('--text-dim', theme.dim);

  root.style.setProperty('--accent', design.accent);
  root.style.setProperty('--accent-rgb', hexToRgbTuple(design.accent));
  root.style.setProperty('--grid-alpha', (design.grid.opacity_pct / 100).toFixed(3));
  root.style.setProperty('--border-row', theme.light ? `rgba(15, 23, 42, ${(design.grid.opacity_pct / 100).toFixed(3)})` : `rgba(255, 255, 255, ${(design.grid.opacity_pct / 100).toFixed(3)})`);
  root.style.setProperty('--mica-alpha', (design.decorators.mica_glow_pct / 100).toFixed(2));

  const s = design.sizes;
  root.style.setProperty('--base-font', `${s.font_px}px`);
  root.style.setProperty('--row-h', `${s.table_row_px}px`);
  root.style.setProperty('--set-row-h', `${s.settings_row_px}px`);
  root.style.setProperty('--poster-size', `${s.poster_px}px`);
  root.style.setProperty('--radius', `${s.radius_px}px`);
  root.style.setProperty('--left-w', `${s.left_nav_px}px`);
  root.style.setProperty('--right-w', `${s.inspector_px}px`);
  root.style.setProperty('--search-w', `${s.search_px}px`);
  root.style.setProperty('--header-r1-h', `${s.header_r1_px}px`);
  root.style.setProperty('--header-r2-h', `${s.header_r2_px}px`);
  root.style.setProperty('--z4-h', `${s.header_sb_px}px`);
  root.style.setProperty('--z7-h', `${s.bottom_sb_px}px`);
  root.style.setProperty('--set-col2-w', `${s.settings_col2_px}px`);
  root.style.setProperty('--set-col3-w', `${s.settings_col3_px}px`);
  root.style.setProperty('--capsule-h', `${design.capsules.height_px}px`);
  root.style.setProperty('--capsule-w', `${design.capsules.width_px}px`);
}

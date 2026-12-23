/**
 * Exact monolithic X + Play micro-cube geometry, 4 palettes, easings,
 * and SVG/PNG exports ported 1:1 from asrx_icon_studio.html v2.0.
 */
import type { IconAnimMode, IconStyleId } from '../types/argus';

export interface IconPalette {
  short: string;
  label: string;
  hasBg: boolean;
  bgTop: string;
  bgMid: string;
  bgBot: string;
  bgBorder: string;
  xBase: [number, number, number];
  seamDark: string;
  seamLight: string;
  playColor: string;
  glowColor: string;
}

export const ICON_PALETTES: Record<IconStyleId, IconPalette> = {
  classic_blue: {
    short: 'С подложкой',
    label: 'Классика с подложкой',
    hasBg: true,
    bgTop: '#2563eb',
    bgMid: '#1d4ed8',
    bgBot: '#1e40af',
    bgBorder: 'rgba(147, 197, 253, 0.35)',
    xBase: [246, 250, 255],
    seamDark: 'rgba(15, 23, 42, ',
    seamLight: 'rgba(255, 255, 255, ',
    playColor: '#2563eb',
    glowColor: 'rgba(37, 99, 235, 0.35)',
  },
  argus_dark: {
    short: 'Argus Dark',
    label: 'Argus Dark с подложкой',
    hasBg: true,
    bgTop: '#202228',
    bgMid: '#1c1c1e',
    bgBot: '#15161a',
    bgBorder: 'rgba(34, 211, 238, 0.42)',
    xBase: [56, 152, 248],
    seamDark: 'rgba(8, 15, 32, ',
    seamLight: 'rgba(186, 230, 253, ',
    playColor: '#ffffff',
    glowColor: 'rgba(34, 211, 238, 0.28)',
  },
  nobg_white_x: {
    short: 'Без подложки',
    label: 'Без подложки (Белый X)',
    hasBg: false,
    bgTop: 'transparent',
    bgMid: 'transparent',
    bgBot: 'transparent',
    bgBorder: 'transparent',
    xBase: [246, 250, 255],
    seamDark: 'rgba(15, 23, 42, ',
    seamLight: 'rgba(255, 255, 255, ',
    playColor: '#2563eb',
    glowColor: 'rgba(37, 99, 235, 0.42)',
  },
  nobg_blue_x: {
    short: 'Без подложки',
    label: 'Без подложки (Синий X)',
    hasBg: false,
    bgTop: 'transparent',
    bgMid: 'transparent',
    bgBot: 'transparent',
    bgBorder: 'transparent',
    xBase: [52, 128, 246],
    seamDark: 'rgba(10, 20, 48, ',
    seamLight: 'rgba(191, 219, 254, ',
    playColor: '#ffffff',
    glowColor: 'rgba(56, 189, 248, 0.38)',
  },
};

export interface IconCube {
  r: number;
  c: number;
  tx: number;
  ty: number;
  w: number;
  lumDelta: number;
  sx: number;
  sy: number;
  sRot: number;
  swarmDelay: number;
  tetrisDelay: number;
  vAngle: number;
  vDist: number;
  vortexDelay: number;
  restX: number;
  restY: number;
  restRot: number;
  driftPhase: number;
  glintPhase: number;
}

export function isInsidePlay(nx: number, ny: number): boolean {
  const x1 = 0.435, y1 = 0.388, x2 = 0.435, y2 = 0.612, x3 = 0.618, y3 = 0.500;
  const d1 = (nx - x2) * (y1 - y2) - (x1 - x2) * (ny - y2);
  const d2 = (nx - x3) * (y2 - y3) - (x2 - x3) * (ny - y3);
  const d3 = (nx - x1) * (y3 - y1) - (x3 - x1) * (ny - y1);
  return !(((d1 < 0) || (d2 < 0) || (d3 < 0)) && ((d1 > 0) || (d2 > 0) || (d3 > 0)));
}

export function isInsideMonolithicX(nx: number, ny: number): boolean {
  const pad = 0.155;
  if (nx < pad || nx > 1 - pad || ny < pad || ny > 1 - pad) return false;
  const dx = nx - 0.5;
  const dy = ny - 0.5;
  const d1 = Math.abs(dx - dy) * 0.70710678;
  const d2 = Math.abs(dx + dy) * 0.70710678;
  return d1 <= 0.132 || d2 <= 0.132;
}

export function hash2(r: number, c: number, seed = 1): number {
  const n = Math.sin(r * 127.1 + c * 311.7 + seed * 74.7) * 43758.5453;
  return n - Math.floor(n);
}

const cubeCache = new Map<number, IconCube[]>();

export function buildCubes(density: number): IconCube[] {
  const hit = cubeCache.get(density);
  if (hit) return hit;
  const pad = 0.14;
  const span = 1 - pad * 2;
  const cell = span / density;
  const list: IconCube[] = [];
  for (let r = 0; r < density; r++) {
    for (let c = 0; c < density; c++) {
      const nx = pad + (c + 0.5) * cell;
      const ny = pad + (r + 0.5) * cell;
      if (isInsideMonolithicX(nx, ny) && !isInsidePlay(nx, ny)) {
        const angle = Math.atan2(ny - 0.5, nx - 0.5) + (hash2(r, c, 7) - 0.5) * 0.65;
        const dist = 0.75 + hash2(r, c, 11) * 0.5;
        list.push({
          r, c,
          tx: pad + c * cell,
          ty: pad + r * cell,
          w: cell,
          lumDelta: (hash2(r, c, 3) - 0.5) * 0.08,
          sx: 0.5 + Math.cos(angle) * dist,
          sy: 0.5 + Math.sin(angle) * dist,
          sRot: (hash2(r, c, 19) - 0.5) * Math.PI * 1.3,
          swarmDelay: hash2(r, c, 23) * 0.40,
          tetrisDelay: ((density - 1 - r) / density) * 0.60 + (c % 3) * 0.05,
          vAngle: angle + Math.PI * 1.85,
          vDist: 0.52 + hash2(r, c, 29) * 0.42,
          vortexDelay: (1 - Math.hypot(nx - 0.5, ny - 0.5) * 1.5) * 0.22 + hash2(r, c, 31) * 0.18,
          restX: 0.12 + hash2(r, c, 61) * (0.76 - cell),
          restY: 0.14 + hash2(r, c, 67) * (0.74 - cell),
          restRot: (hash2(r, c, 73) - 0.5) * 1.4,
          driftPhase: hash2(r, c, 83) * Math.PI * 2,
          glintPhase: hash2(r, c, 41) * Math.PI * 2,
        });
      }
    }
  }
  cubeCache.set(density, list);
  return list;
}

export function easeOutBack(t: number): number {
  const c1 = 1.65;
  const c3 = c1 + 1;
  return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
}

export function easeOutCubic(t: number): number {
  return 1 - Math.pow(1 - t, 3);
}

export function easeOutBounceLite(t: number): number {
  if (t < 0.78) return (t / 0.78) * (t / 0.78);
  const u = (t - 0.78) / 0.22;
  return 1 - Math.sin(u * Math.PI) * 0.06;
}

function roundRectPath(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function drawBg(ctx: CanvasRenderingContext2D, ox: number, oy: number, size: number, pal: IconPalette, alpha = 1) {
  if (!pal.hasBg || alpha <= 0.01) return;
  ctx.save();
  ctx.globalAlpha = alpha;
  roundRectPath(ctx, ox, oy, size, size, size * 0.22);
  const grad = ctx.createLinearGradient(ox, oy, ox + size * 0.6, oy + size);
  grad.addColorStop(0, pal.bgTop);
  grad.addColorStop(0.55, pal.bgMid);
  grad.addColorStop(1, pal.bgBot);
  ctx.fillStyle = grad;
  ctx.fill();
  ctx.lineWidth = Math.max(1, size * 0.01);
  ctx.strokeStyle = pal.bgBorder;
  ctx.stroke();
  ctx.restore();
}

function drawSoftGlow(ctx: CanvasRenderingContext2D, ox: number, oy: number, size: number, pal: IconPalette, strength: number) {
  if (strength <= 0.01) return;
  ctx.save();
  const g = ctx.createRadialGradient(ox + size * 0.5, oy + size * 0.5, size * 0.08, ox + size * 0.5, oy + size * 0.5, size * 0.62);
  g.addColorStop(0, pal.glowColor);
  g.addColorStop(1, 'rgba(0,0,0,0)');
  ctx.globalAlpha = strength;
  ctx.fillStyle = g;
  ctx.fillRect(ox - size * 0.2, oy - size * 0.2, size * 1.4, size * 1.4);
  ctx.restore();
}

function drawPlay(ctx: CanvasRenderingContext2D, ox: number, oy: number, size: number, pal: IconPalette, scale = 1, alpha = 1) {
  if (alpha <= 0.01 || scale <= 0.01) return;
  ctx.save();
  ctx.translate(ox + size * 0.505, oy + size * 0.5);
  ctx.scale(scale, scale);
  ctx.globalAlpha = alpha;
  ctx.beginPath();
  ctx.moveTo((0.435 - 0.505) * size, (0.388 - 0.5) * size);
  ctx.lineTo((0.618 - 0.505) * size, 0);
  ctx.lineTo((0.435 - 0.505) * size, (0.612 - 0.5) * size);
  ctx.closePath();
  ctx.lineJoin = 'round';
  ctx.lineWidth = Math.max(1, size * 0.018);
  ctx.fillStyle = pal.playColor;
  ctx.strokeStyle = pal.playColor;
  ctx.fill();
  ctx.stroke();
  ctx.restore();
}

function drawCube(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  pal: IconPalette,
  lumDelta: number,
  seamStr: number,
  glint = 0
) {
  const [br, bg, bb] = pal.xBase;
  const mult = 1 + lumDelta * (0.35 + seamStr * 0.65);
  const r = Math.min(255, Math.max(0, Math.round(br * mult + glint * 70)));
  const g = Math.min(255, Math.max(0, Math.round(bg * mult + glint * 75)));
  const b = Math.min(255, Math.max(0, Math.round(bb * mult + glint * 90)));
  const ov = seamStr < 0.05 ? 0.5 : 0.22;
  ctx.fillStyle = `rgb(${r},${g},${b})`;
  ctx.fillRect(x, y, w + ov, w + ov);
  if (seamStr > 0.02 && w >= 1.8) {
    ctx.strokeStyle = `${pal.seamDark}${(seamStr * 0.25).toFixed(3)})`;
    ctx.lineWidth = Math.max(0.5, Math.min(1.1, w * 0.08));
    ctx.strokeRect(x + 0.35, y + 0.35, w - 0.7, w - 0.7);
    ctx.fillStyle = `${pal.seamLight}${(seamStr * 0.34).toFixed(3)})`;
    ctx.fillRect(x + 0.4, y + 0.4, w - 0.8, Math.max(0.6, w * 0.1));
  }
}

export function renderIconFrame(
  ctx: CanvasRenderingContext2D,
  canvasSize: number,
  styleKey: IconStyleId,
  mode: IconAnimMode,
  density: number,
  seamPct: number,
  tSec: number,
  hoverLerp: number,
  useGlow: boolean,
  animAllowed: boolean
): number {
  ctx.clearRect(0, 0, canvasSize, canvasSize);
  const pal = ICON_PALETTES[styleKey] || ICON_PALETTES.classic_blue;
  const cubes = buildCubes(density);
  const iconSize = canvasSize * (pal.hasBg ? 0.76 : 0.82);
  const ox = (canvasSize - iconSize) / 2;
  const oy = (canvasSize - iconSize) / 2;
  const seamStr = seamPct / 100;

  if (!animAllowed || mode === 'off') {
    if (useGlow && !pal.hasBg) drawSoftGlow(ctx, ox, oy, iconSize, pal, 0.55);
    drawBg(ctx, ox, oy, iconSize, pal, 1);
    for (const cb of cubes) {
      drawCube(ctx, ox + cb.tx * iconSize, oy + cb.ty * iconSize, cb.w * iconSize, pal, cb.lumDelta, seamStr, 0);
    }
    drawPlay(ctx, ox, oy, iconSize, pal, 1, 1);
    return 100;
  }

  if (mode === 'scatter_hover') {
    const p = easeOutCubic(Math.min(1, Math.max(0, hoverLerp)));
    if (useGlow && !pal.hasBg && p > 0.2) drawSoftGlow(ctx, ox, oy, iconSize, pal, p * 0.7);
    drawBg(ctx, ox, oy, iconSize, pal, 0.45 + 0.55 * p);
    for (const cb of cubes) {
      const rx = ox + cb.restX * iconSize;
      const ry = oy + cb.restY * iconSize;
      const tx = ox + cb.tx * iconSize;
      const ty = oy + cb.ty * iconSize;
      const cx = rx + (tx - rx) * p;
      const cy = ry + (ty - ry) * p;
      const cw = cb.w * iconSize;
      const rot = cb.restRot * (1 - p);
      const glint = p > 0.8 && p < 0.99 ? (1 - Math.abs(p - 0.9) / 0.1) * 0.65 : 0;
      ctx.save();
      ctx.translate(cx + cw * 0.5, cy + cw * 0.5);
      if (Math.abs(rot) > 0.005) ctx.rotate(rot);
      drawCube(ctx, -cw * 0.5, -cw * 0.5, cw, pal, cb.lumDelta, seamStr, glint);
      ctx.restore();
    }
    drawPlay(ctx, ox, oy, iconSize, pal, 0.5 + 0.5 * easeOutBack(Math.max(0, (p - 0.35) / 0.65)), Math.max(0, (p - 0.25) / 0.75));
    return Math.round(p * 100);
  }

  if (mode === 'live') {
    if (useGlow && !pal.hasBg) drawSoftGlow(ctx, ox, oy, iconSize, pal, 0.5 + 0.2 * Math.sin(tSec * 2));
    drawBg(ctx, ox, oy, iconSize, pal, 1);
    for (const cb of cubes) {
      const diag = (cb.r + cb.c) / (density * 2);
      const wave = Math.sin(tSec * 2.4 - diag * 5.2);
      let glint = wave > 0.78 ? (wave - 0.78) * 2.4 : 0;
      const mg = Math.sin(tSec * 2.8 + cb.glintPhase);
      if (mg > 0.92) glint = Math.max(glint, (mg - 0.92) * 3.5);
      drawCube(ctx, ox + cb.tx * iconSize, oy + cb.ty * iconSize, cb.w * iconSize, pal, cb.lumDelta, seamStr, glint);
    }
    drawPlay(ctx, ox, oy, iconSize, pal, 1, 1);
    return 100;
  }

  const localT = Math.min(tSec, 2.4);
  const glowP = Math.max(0, Math.min(1, (localT - 0.85) / 0.5));
  if (useGlow && !pal.hasBg) drawSoftGlow(ctx, ox, oy, iconSize, pal, glowP * 0.75);
  drawBg(ctx, ox, oy, iconSize, pal, Math.min(1, localT / 0.35));

  for (const cb of cubes) {
    let cx = ox + cb.tx * iconSize;
    let cy = oy + cb.ty * iconSize;
    const cw = cb.w * iconSize;
    let rot = 0, scale = 1, alpha = 1, glint = 0;

    if (mode === 'swarm' || mode === 'random') {
      const p = Math.max(0, Math.min(1, (localT - cb.swarmDelay) / 0.72));
      const ep = easeOutBack(p);
      cx = ox + cb.sx * iconSize + (cx - (ox + cb.sx * iconSize)) * ep;
      cy = oy + cb.sy * iconSize + (cy - (oy + cb.sy * iconSize)) * ep;
      scale = 0.25 + 0.75 * easeOutCubic(p);
      rot = cb.sRot * (1 - easeOutCubic(p));
      alpha = Math.min(1, p * 2.8);
      if (p > 0.82 && p < 1.0) glint = (1 - Math.abs(p - 0.91) / 0.09) * 0.8;
    } else if (mode === 'tetris') {
      const p = Math.max(0, Math.min(1, (localT - cb.tetrisDelay) / 0.45));
      const ep = easeOutBounceLite(p);
      const startY = oy - iconSize * 0.55 - (density - cb.r) * cw * 0.25;
      cy = startY + (cy - startY) * ep;
      alpha = Math.min(1, p * 3.0);
      if (p > 0.78 && p < 0.98) glint = (1 - Math.abs(p - 0.88) / 0.1) * 0.75;
    } else if (mode === 'vortex') {
      const p = Math.max(0, Math.min(1, (localT - cb.vortexDelay) / 0.80));
      const ep = easeOutCubic(p);
      const targetA = Math.atan2(cb.ty + cb.w * 0.5 - 0.5, cb.tx + cb.w * 0.5 - 0.5);
      const targetD = Math.hypot(cb.tx + cb.w * 0.5 - 0.5, cb.ty + cb.w * 0.5 - 0.5);
      const curA = cb.vAngle * (1 - ep) + targetA * ep;
      const curD = cb.vDist * (1 - ep) + targetD * ep;
      cx = ox + (0.5 + Math.cos(curA) * curD) * iconSize - cw * 0.5;
      cy = oy + (0.5 + Math.sin(curA) * curD) * iconSize - cw * 0.5;
      scale = 0.35 + 0.65 * ep;
      alpha = Math.min(1, p * 2.5);
      if (p > 0.85 && p < 1.0) glint = (1 - Math.abs(p - 0.92) / 0.08) * 0.8;
    }

    if (alpha > 0.01) {
      ctx.save();
      ctx.globalAlpha = alpha;
      if (rot !== 0 || scale !== 1) {
        ctx.translate(cx + cw * 0.5, cy + cw * 0.5);
        ctx.rotate(rot);
        ctx.scale(scale, scale);
        drawCube(ctx, -cw * 0.5, -cw * 0.5, cw, pal, cb.lumDelta, seamStr, glint);
      } else {
        drawCube(ctx, cx, cy, cw, pal, cb.lumDelta, seamStr, glint);
      }
      ctx.restore();
    }
  }

  const pp = Math.max(0, Math.min(1, (localT - 0.85) / 0.32));
  drawPlay(ctx, ox, oy, iconSize, pal, easeOutBack(pp), Math.min(1, pp * 2));
  return Math.min(100, Math.round((Math.min(localT, 1.32) / 1.32) * 100));
}

export function exportIconSVG(styleKey: IconStyleId, density: number, seamPct: number): void {
  const pal = ICON_PALETTES[styleKey];
  const cubes = buildCubes(density);
  const size = 512, pad = 20, s = size - pad * 2, r = Math.round(s * 0.22), seamStr = seamPct / 100;
  const bgSvg = pal.hasBg
    ? `<defs><linearGradient id="bg" x1="0" y1="0" x2="0.6" y2="1"><stop offset="0%" stop-color="${pal.bgTop}"/><stop offset="55%" stop-color="${pal.bgMid}"/><stop offset="100%" stop-color="${pal.bgBot}"/></linearGradient></defs><rect x="${pad}" y="${pad}" width="${s}" height="${s}" rx="${r}" fill="url(#bg)" stroke="${pal.bgBorder}" stroke-width="3"/>`
    : '';
  const [br, bg, bb] = pal.xBase;
  const rects = cubes
    .map((cb) => {
      const m = 1 + cb.lumDelta * (0.35 + seamStr * 0.65);
      const x = (pad + cb.tx * s).toFixed(2);
      const y = (pad + cb.ty * s).toFixed(2);
      const w = (cb.w * s + (seamStr < 0.05 ? 0.6 : 0.2)).toFixed(2);
      const st = seamStr > 0.02 ? ` stroke="${pal.seamDark}${(seamStr * 0.25).toFixed(2)})" stroke-width="1"` : '';
      return `<rect x="${x}" y="${y}" width="${w}" height="${w}" fill="rgb(${Math.min(255, Math.round(br * m))},${Math.min(255, Math.round(bg * m))},${Math.min(255, Math.round(bb * m))})"${st}/>`;
    })
    .join('\n');
  const px1 = (pad + 0.435 * s).toFixed(1), py1 = (pad + 0.388 * s).toFixed(1);
  const px2 = (pad + 0.435 * s).toFixed(1), py2 = (pad + 0.612 * s).toFixed(1);
  const px3 = (pad + 0.618 * s).toFixed(1), py3 = (pad + 0.500 * s).toFixed(1);
  const doc = `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">${bgSvg}<g>${rects}</g><polygon points="${px1},${py1} ${px3},${py3} ${px2},${py2}" fill="${pal.playColor}" stroke="${pal.playColor}" stroke-width="8" stroke-linejoin="round"/></svg>`;
  const blob = new Blob([doc], { type: 'image/svg+xml;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = `asrx-${styleKey}-${density}x${density}.svg`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function exportIconPNG512(styleKey: IconStyleId, density: number, seamPct: number): void {
  const off = document.createElement('canvas');
  off.width = 512;
  off.height = 512;
  const ctx = off.getContext('2d');
  if (!ctx) return;
  renderIconFrame(ctx, 512, styleKey, 'off', density, seamPct, 0, 1, false, false);
  off.toBlob((blob) => {
    if (!blob) return;
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `asrx-${styleKey}-${density}x${density}-512px.png`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }, 'image/png');
}

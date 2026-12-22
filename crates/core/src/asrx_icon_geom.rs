//! Exact monolithic X + Play micro-cube geometry, palettes, easings, and static frame cache
//! ported faithfully from `asrx_icon_studio.html` v2.0 (zero external dependencies).

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

use crate::icon_config::IconStyle;

#[derive(Debug, Clone, Copy)]
pub struct IconPalette {
    pub has_bg: bool,
    pub bg_top: [u8; 3],
    pub bg_mid: [u8; 3],
    pub bg_bot: [u8; 3],
    pub bg_border: [u8; 4],
    pub x_base: [f64; 3],
    pub seam_dark: [u8; 3],
    pub seam_light: [u8; 3],
    pub play_color: [u8; 3],
    pub glow_color: [u8; 4],
}

pub fn palette_for(style: IconStyle) -> IconPalette {
    match style {
        IconStyle::ClassicBlue => IconPalette {
            has_bg: true,
            bg_top: [37, 99, 235],    // #2563eb
            bg_mid: [29, 78, 216],    // #1d4ed8
            bg_bot: [30, 64, 175],    // #1e40af
            bg_border: [147, 197, 253, 89], // rgba(147,197,253,0.35)
            x_base: [246.0, 250.0, 255.0],
            seam_dark: [15, 23, 42],
            seam_light: [255, 255, 255],
            play_color: [37, 99, 235], // #2563eb
            glow_color: [37, 99, 235, 89],
        },
        IconStyle::ArgusDark => IconPalette {
            has_bg: true,
            bg_top: [32, 34, 40],     // #202228
            bg_mid: [28, 28, 30],     // #1c1c1e
            bg_bot: [21, 22, 26],     // #15161a
            bg_border: [34, 211, 238, 107], // rgba(34,211,238,0.42)
            x_base: [56.0, 152.0, 248.0],
            seam_dark: [8, 15, 32],
            seam_light: [186, 230, 253],
            play_color: [255, 255, 255],
            glow_color: [34, 211, 238, 71],
        },
        IconStyle::NoBgWhiteX => IconPalette {
            has_bg: false,
            bg_top: [0, 0, 0],
            bg_mid: [0, 0, 0],
            bg_bot: [0, 0, 0],
            bg_border: [0, 0, 0, 0],
            x_base: [246.0, 250.0, 255.0],
            seam_dark: [15, 23, 42],
            seam_light: [255, 255, 255],
            play_color: [37, 99, 235], // #2563eb
            glow_color: [37, 99, 235, 107],
        },
        IconStyle::NoBgBlueX => IconPalette {
            has_bg: false,
            bg_top: [0, 0, 0],
            bg_mid: [0, 0, 0],
            bg_bot: [0, 0, 0],
            bg_border: [0, 0, 0, 0],
            x_base: [52.0, 128.0, 246.0],
            seam_dark: [10, 20, 48],
            seam_light: [191, 219, 254],
            play_color: [255, 255, 255],
            glow_color: [56, 189, 248, 97],
        },
    }
}

#[derive(Debug, Clone, Copy)]
pub struct IconCube {
    pub r: u16,
    pub c: u16,
    pub tx: f64,
    pub ty: f64,
    pub w: f64,
    pub lum_delta: f64,
    // Swarm
    pub sx: f64,
    pub sy: f64,
    pub s_rot: f64,
    pub swarm_delay: f64,
    // Tetris
    pub tetris_delay: f64,
    // Vortex
    pub v_angle: f64,
    pub v_dist: f64,
    pub vortex_delay: f64,
    pub target_angle: f64,
    pub target_dist: f64,
    // Scatter Hover
    pub rest_x: f64,
    pub rest_y: f64,
    pub rest_rot: f64,
    pub drift_phase: f64,
    pub glint_phase: f64,
}

#[inline]
pub fn is_inside_play(nx: f64, ny: f64) -> bool {
    let (x1, y1) = (0.435, 0.388);
    let (x2, y2) = (0.435, 0.612);
    let (x3, y3) = (0.618, 0.500);
    let d1 = (nx - x2) * (y1 - y2) - (x1 - x2) * (ny - y2);
    let d2 = (nx - x3) * (y2 - y3) - (x2 - x3) * (ny - y3);
    let d3 = (nx - x1) * (y3 - y1) - (x3 - x1) * (ny - y1);
    !(((d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0)) && ((d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0)))
}

#[inline]
pub fn is_inside_monolithic_x(nx: f64, ny: f64) -> bool {
    let pad = 0.155;
    if nx < pad || nx > 1.0 - pad || ny < pad || ny > 1.0 - pad {
        return false;
    }
    let dx = nx - 0.5;
    let dy = ny - 0.5;
    let d1 = (dx - dy).abs() * 0.707_106_78;
    let d2 = (dx + dy).abs() * 0.707_106_78;
    d1 <= 0.132 || d2 <= 0.132
}

#[inline]
pub fn hash2(r: u16, c: u16, seed: f64) -> f64 {
    let n = ((r as f64) * 127.1 + (c as f64) * 311.7 + seed * 74.7).sin() * 43_758.5453;
    n.rem_euclid(1.0)
}

pub fn build_cubes(density: u16) -> Vec<IconCube> {
    let n = density.max(1) as usize;
    let nf = n as f64;
    let pad = 0.14;
    let span = 1.0 - pad * 2.0;
    let cell = span / nf;
    let mut list = Vec::with_capacity(n * n / 2);

    for r in 0..n {
        for c in 0..n {
            let ru = r as u16;
            let cu = c as u16;
            let nx = pad + (c as f64 + 0.5) * cell;
            let ny = pad + (r as f64 + 0.5) * cell;
            if is_inside_monolithic_x(nx, ny) && !is_inside_play(nx, ny) {
                let tx = pad + (c as f64) * cell;
                let ty = pad + (r as f64) * cell;
                let angle = (ny - 0.5).atan2(nx - 0.5) + (hash2(ru, cu, 7.0) - 0.5) * 0.65;
                let dist = 0.75 + hash2(ru, cu, 11.0) * 0.5;
                let rest_x = 0.12 + hash2(ru, cu, 61.0) * (0.76 - cell);
                let rest_y = 0.14 + hash2(ru, cu, 67.0) * (0.74 - cell);
                let rest_rot = (hash2(ru, cu, 73.0) - 0.5) * 1.4;
                let tcx = tx + cell * 0.5 - 0.5;
                let tcy = ty + cell * 0.5 - 0.5;
                list.push(IconCube {
                    r: ru,
                    c: cu,
                    tx,
                    ty,
                    w: cell,
                    lum_delta: (hash2(ru, cu, 3.0) - 0.5) * 0.08,
                    sx: 0.5 + angle.cos() * dist,
                    sy: 0.5 + angle.sin() * dist,
                    s_rot: (hash2(ru, cu, 19.0) - 0.5) * PI * 1.3,
                    swarm_delay: hash2(ru, cu, 23.0) * 0.40,
                    tetris_delay: ((nf - 1.0 - r as f64) / nf) * 0.60 + ((c % 3) as f64) * 0.05,
                    v_angle: angle + PI * 1.85,
                    v_dist: 0.52 + hash2(ru, cu, 29.0) * 0.42,
                    vortex_delay: (1.0 - (nx - 0.5).hypot(ny - 0.5) * 1.5) * 0.22
                        + hash2(ru, cu, 31.0) * 0.18,
                    target_angle: tcy.atan2(tcx),
                    target_dist: tcx.hypot(tcy),
                    rest_x,
                    rest_y,
                    rest_rot,
                    drift_phase: hash2(ru, cu, 83.0) * PI * 2.0,
                    glint_phase: hash2(ru, cu, 41.0) * PI * 2.0,
                });
            }
        }
    }
    list
}

#[inline]
pub fn ease_out_back(t: f64) -> f64 {
    let c1 = 1.65;
    let c3 = c1 + 1.0;
    let u = t - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

#[inline]
pub fn ease_out_cubic(t: f64) -> f64 {
    let u = 1.0 - t;
    1.0 - u * u * u
}

#[inline]
pub fn ease_out_bounce_lite(t: f64) -> f64 {
    if t < 0.78 {
        let u = t / 0.78;
        u * u
    } else {
        let u = (t - 0.78) / 0.22;
        1.0 - (u * PI).sin() * 0.06
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StaticCacheKey {
    pub style: IconStyle,
    pub grid_size: u16,
    pub seam_opacity_pct: u8,
    pub px_size: u32,
    pub animated_padding: bool,
}

static CUBE_CACHE: OnceLock<Mutex<HashMap<u16, Arc<Vec<IconCube>>>>> = OnceLock::new();
static STATIC_RGBA_CACHE: OnceLock<Mutex<HashMap<StaticCacheKey, Arc<Vec<u8>>>>> = OnceLock::new();

pub fn cached_cubes(grid_size: u16) -> Arc<Vec<IconCube>> {
    let n = crate::icon_config::IconSystemConfig::normalize_grid_size(grid_size);
    let cache = CUBE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&n) {
            return Arc::clone(hit);
        }
    }
    let built = Arc::new(build_cubes(n));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(n, Arc::clone(&built));
    }
    built
}

pub fn get_or_build_static_rgba<F>(key: StaticCacheKey, builder: F) -> Arc<Vec<u8>>
where
    F: FnOnce() -> Vec<u8>,
{
    let cache = STATIC_RGBA_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return Arc::clone(hit);
        }
    }
    let rendered = Arc::new(builder());
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert(key, Arc::clone(&rendered));
    }
    rendered
}

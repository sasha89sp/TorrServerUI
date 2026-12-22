//! Unified pure-Rust RGBA software renderer for the AsrX monolithic X + Play icon
//! and all 5 micro-cube animation modes (`swarm`, `tetris`, `vortex`, `live`, `scatter_hover`).
//! Shared identically across Slint UI (`SharedPixelBuffer`) and native OS taskbar/Dock/tray icons.

#[path = "asrx_icon_canvas.rs"]
mod canvas;

use std::sync::Arc;

use canvas::RgbaCanvas;
use crate::asrx_icon_geom::{
    cached_cubes, ease_out_back, ease_out_bounce_lite, ease_out_cubic, get_or_build_static_rgba,
    palette_for, IconCube, StaticCacheKey,
};
use crate::icon_config::{IconAnimMode, IconStyle, IconSystemConfig};

/// Renders and caches a static icon frame (`pad = 0.04 * px_size`, matching OS icons & PNG export).
pub fn render_static_icon_rgba(
    px_size: u32,
    style: IconStyle,
    grid_size: u16,
    seam_opacity_pct: u8,
) -> Arc<Vec<u8>> {
    let key = StaticCacheKey {
        style,
        grid_size: IconSystemConfig::normalize_grid_size(grid_size),
        seam_opacity_pct: seam_opacity_pct.min(100),
        px_size: px_size.max(1),
        animated_padding: false,
    };
    get_or_build_static_rgba(key, || {
        let s = key.px_size as f64;
        let pad = s * 0.04;
        let icon_size = s - pad * 2.0;
        let cubes = cached_cubes(key.grid_size);
        let pal = palette_for(key.style);
        let seam_str = key.seam_opacity_pct as f64 / 100.0;
        let mut cv = RgbaCanvas::new(key.px_size);
        cv.draw_bg(pad, pad, icon_size, &pal, 1.0);
        for cb in cubes.iter() {
            let cw = cb.w * icon_size;
            cv.draw_cube_transformed(
                pad + cb.tx * icon_size + cw * 0.5,
                pad + cb.ty * icon_size + cw * 0.5,
                cw,
                0.0,
                1.0,
                1.0,
                &pal,
                cb.lum_delta,
                seam_str,
                0.0,
            );
        }
        cv.draw_play(pad, pad, icon_size, &pal, 1.0, 1.0);
        cv.px
    })
}

/// Renders and caches the settled static frame with animated-canvas padding (`0.76` bg / `0.82` nobg)
/// so transitioning from the final animation frame to idle static (`0.0% CPU`) has zero jump.
pub fn render_settled_slot_rgba(
    px_size: u32,
    style: IconStyle,
    grid_size: u16,
    seam_opacity_pct: u8,
    use_glow: bool,
) -> Arc<Vec<u8>> {
    let key = StaticCacheKey {
        style,
        grid_size: IconSystemConfig::normalize_grid_size(grid_size),
        seam_opacity_pct: seam_opacity_pct.min(100),
        px_size: px_size.max(1),
        animated_padding: true,
    };
    if !use_glow || style.has_bg() {
        return get_or_build_static_rgba(key, || {
            let cubes = cached_cubes(key.grid_size);
            render_animated_icon_frame(
                key.px_size,
                key.style,
                IconAnimMode::Off,
                0.0,
                1.0,
                false,
                false,
                &cubes,
                key.grid_size,
                key.seam_opacity_pct,
            )
            .0
        });
    }
    let cubes = cached_cubes(key.grid_size);
    Arc::new(
        render_animated_icon_frame(
            key.px_size,
            key.style,
            IconAnimMode::Off,
            0.0,
            1.0,
            true,
            false,
            &cubes,
            key.grid_size,
            key.seam_opacity_pct,
        )
        .0,
    )
}

/// Renders one animation frame matching `renderIconFrame` from `asrx_icon_studio.html` v2.0.
/// Returns `(rgba_pixels, progress_0_to_100)`.
#[allow(clippy::too_many_arguments)]
pub fn render_animated_icon_frame(
    px_size: u32,
    style: IconStyle,
    mode: IconAnimMode,
    t_sec: f64,
    hover_lerp: f64,
    use_glow: bool,
    anim_allowed: bool,
    cubes: &[IconCube],
    grid_size: u16,
    seam_opacity_pct: u8,
) -> (Vec<u8>, u8) {
    let s = px_size.max(1) as f64;
    let pal = palette_for(style);
    let icon_size = s * if pal.has_bg { 0.76 } else { 0.82 };
    let ox = (s - icon_size) * 0.5;
    let oy = (s - icon_size) * 0.5;
    let seam_str = seam_opacity_pct.min(100) as f64 / 100.0;
    let mut cv = RgbaCanvas::new(px_size);

    if !anim_allowed || mode == IconAnimMode::Off {
        if use_glow && !pal.has_bg {
            cv.draw_soft_glow(ox, oy, icon_size, &pal, 0.55);
        }
        cv.draw_bg(ox, oy, icon_size, &pal, 1.0);
        for cb in cubes {
            let cw = cb.w * icon_size;
            cv.draw_cube_transformed(
                ox + cb.tx * icon_size + cw * 0.5,
                oy + cb.ty * icon_size + cw * 0.5,
                cw,
                0.0,
                1.0,
                1.0,
                &pal,
                cb.lum_delta,
                seam_str,
                0.0,
            );
        }
        cv.draw_play(ox, oy, icon_size, &pal, 1.0, 1.0);
        return (cv.px, 100);
    }

    if mode == IconAnimMode::ScatterHover {
        let p = ease_out_cubic(hover_lerp.clamp(0.0, 1.0));
        if use_glow && !pal.has_bg && p > 0.2 {
            cv.draw_soft_glow(ox, oy, icon_size, &pal, p * 0.7);
        }
        cv.draw_bg(ox, oy, icon_size, &pal, 0.45 + 0.55 * p);
        for cb in cubes {
            let drift_x = (t_sec * 1.1 + cb.drift_phase).sin() * 0.008 * (1.0 - p);
            let drift_y = (t_sec * 0.9 + cb.drift_phase).cos() * 0.008 * (1.0 - p);
            let rx = ox + (cb.rest_x + drift_x) * icon_size;
            let ry = oy + (cb.rest_y + drift_y) * icon_size;
            let tx = ox + cb.tx * icon_size;
            let ty = oy + cb.ty * icon_size;
            let cw = cb.w * icon_size;
            let cx = rx + (tx - rx) * p + cw * 0.5;
            let cy = ry + (ty - ry) * p + cw * 0.5;
            let rot = cb.rest_rot * (1.0 - p);
            let glint = if p > 0.8 && p < 0.99 {
                (1.0 - (p - 0.9).abs() / 0.1) * 0.65
            } else {
                0.0
            };
            cv.draw_cube_transformed(cx, cy, cw, rot, 1.0, 1.0, &pal, cb.lum_delta, seam_str, glint);
        }
        let play_s = 0.5 + 0.5 * ease_out_back(((p - 0.35) / 0.65).max(0.0));
        let play_a = ((p - 0.25) / 0.75).max(0.0);
        cv.draw_play(ox, oy, icon_size, &pal, play_s, play_a);
        return (cv.px, (p * 100.0).round().clamp(0.0, 100.0) as u8);
    }

    if mode == IconAnimMode::Live {
        if use_glow && !pal.has_bg {
            cv.draw_soft_glow(ox, oy, icon_size, &pal, 0.5 + 0.2 * (t_sec * 2.0).sin());
        }
        cv.draw_bg(ox, oy, icon_size, &pal, 1.0);
        let denom = (grid_size.max(1) as f64) * 2.0;
        for cb in cubes {
            let diag = (cb.r + cb.c) as f64 / denom;
            let wave = (t_sec * 2.4 - diag * 5.2).sin();
            let mut glint = if wave > 0.78 { (wave - 0.78) * 2.4 } else { 0.0 };
            let mg = (t_sec * 2.8 + cb.glint_phase).sin();
            if mg > 0.92 {
                glint = glint.max((mg - 0.92) * 3.5);
            }
            let cw = cb.w * icon_size;
            cv.draw_cube_transformed(
                ox + cb.tx * icon_size + cw * 0.5,
                oy + cb.ty * icon_size + cw * 0.5,
                cw,
                0.0,
                1.0,
                1.0,
                &pal,
                cb.lum_delta,
                seam_str,
                glint,
            );
        }
        cv.draw_play(ox, oy, icon_size, &pal, 1.0, 1.0);
        return (cv.px, 100);
    }

    // Swarm / Tetris / Vortex assembly (~1.32s)
    let local_t = t_sec.clamp(0.0, 2.4);
    let glow_p = ((local_t - 0.85) / 0.5).clamp(0.0, 1.0);
    if use_glow && !pal.has_bg {
        cv.draw_soft_glow(ox, oy, icon_size, &pal, glow_p * 0.75);
    }
    cv.draw_bg(ox, oy, icon_size, &pal, (local_t / 0.35).min(1.0));
    let nf = grid_size.max(1) as f64;

    for cb in cubes {
        let mut cx = ox + cb.tx * icon_size;
        let mut cy = oy + cb.ty * icon_size;
        let cw = cb.w * icon_size;
        let mut rot = 0.0;
        let mut scale = 1.0;
        let mut alpha = 1.0;
        let mut glint = 0.0;

        match mode {
            IconAnimMode::Swarm | IconAnimMode::Random => {
                let p = ((local_t - cb.swarm_delay) / 0.72).clamp(0.0, 1.0);
                let ep = ease_out_back(p);
                let sx = ox + cb.sx * icon_size;
                let sy = oy + cb.sy * icon_size;
                cx = sx + (cx - sx) * ep;
                cy = sy + (cy - sy) * ep;
                scale = 0.25 + 0.75 * ease_out_cubic(p);
                rot = cb.s_rot * (1.0 - ease_out_cubic(p));
                alpha = (p * 2.8).min(1.0);
                if p > 0.82 && p < 1.0 {
                    glint = (1.0 - (p - 0.91).abs() / 0.09) * 0.8;
                }
            }
            IconAnimMode::Tetris => {
                let p = ((local_t - cb.tetris_delay) / 0.45).clamp(0.0, 1.0);
                let ep = ease_out_bounce_lite(p);
                let start_y = oy - icon_size * 0.55 - (nf - cb.r as f64) * cw * 0.25;
                cy = start_y + (cy - start_y) * ep;
                alpha = (p * 3.0).min(1.0);
                if p > 0.78 && p < 0.98 {
                    glint = (1.0 - (p - 0.88).abs() / 0.1) * 0.75;
                }
            }
            IconAnimMode::Vortex => {
                let p = ((local_t - cb.vortex_delay) / 0.80).clamp(0.0, 1.0);
                let ep = ease_out_cubic(p);
                let cur_a = cb.v_angle * (1.0 - ep) + cb.target_angle * ep;
                let cur_d = cb.v_dist * (1.0 - ep) + cb.target_dist * ep;
                cx = ox + (0.5 + cur_a.cos() * cur_d) * icon_size - cw * 0.5;
                cy = oy + (0.5 + cur_a.sin() * cur_d) * icon_size - cw * 0.5;
                scale = 0.35 + 0.65 * ep;
                alpha = (p * 2.5).min(1.0);
                if p > 0.85 && p < 1.0 {
                    glint = (1.0 - (p - 0.92).abs() / 0.08) * 0.8;
                }
            }
            _ => {}
        }

        if alpha > 0.01 {
            cv.draw_cube_transformed(cx + cw * 0.5, cy + cw * 0.5, cw, rot, scale, alpha, &pal, cb.lum_delta, seam_str, glint);
        }
    }

    let pp = ((local_t - 0.85) / 0.32).clamp(0.0, 1.0);
    cv.draw_play(ox, oy, icon_size, &pal, ease_out_back(pp), (pp * 2.0).min(1.0));
    let pct = ((local_t.min(1.32) / 1.32) * 100.0).round().clamp(0.0, 100.0) as u8;
    (cv.px, pct)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_counts_and_styles_render_correctly() {
        assert!(!cached_cubes(14).is_empty() && !cached_cubes(18).is_empty());
        assert!(cached_cubes(24).len() > cached_cubes(18).len());
        for style in IconStyle::ALL {
            let rgba = render_static_icon_rgba(64, style, 18, 35);
            assert_eq!(rgba.len(), 64 * 64 * 4);
            assert!(rgba[(32 * 64 + 32) * 4 + 3] > 200, "center opaque for {style:?}");
            let corner_a = rgba[(8 * 64 + 8) * 4 + 3];
            if style.has_bg() { assert!(corner_a > 200); } else { assert_eq!(corner_a, 0); }
        }
    }

    #[test]
    fn animations_progress_to_complete() {
        let cubes = cached_cubes(14);
        let (_, p0) = render_animated_icon_frame(48, IconStyle::NoBgWhiteX, IconAnimMode::Swarm, 0.0, 0.0, true, true, &cubes, 14, 35);
        let (_, p1) = render_animated_icon_frame(48, IconStyle::NoBgWhiteX, IconAnimMode::Swarm, 1.4, 0.0, true, true, &cubes, 14, 35);
        assert_eq!((p0, p1), (0, 100));
    }
}

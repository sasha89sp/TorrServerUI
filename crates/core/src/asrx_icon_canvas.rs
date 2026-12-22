//! Low-level straight-alpha RGBA software rasterizer and SDF helpers for `asrx_icon_render.rs`.

use crate::asrx_icon_geom::IconPalette;

pub(super) struct RgbaCanvas {
    pub(super) size: usize,
    pub(super) px: Vec<u8>,
}

impl RgbaCanvas {
    pub(super) fn new(size: u32) -> Self {
        let s = size.max(1) as usize;
        Self {
            size: s,
            px: vec![0u8; s * s * 4],
        }
    }

    #[inline]
    fn blend_px(&mut self, x: i32, y: i32, sr: f64, sg: f64, sb: f64, sa: f64) {
        if sa <= 0.002 || x < 0 || y < 0 {
            return;
        }
        let xu = x as usize;
        let yu = y as usize;
        if xu >= self.size || yu >= self.size {
            return;
        }
        let sa = sa.clamp(0.0, 1.0);
        let idx = (yu * self.size + xu) * 4;
        let dr = self.px[idx] as f64 / 255.0;
        let dg = self.px[idx + 1] as f64 / 255.0;
        let db = self.px[idx + 2] as f64 / 255.0;
        let da = self.px[idx + 3] as f64 / 255.0;

        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            return;
        }
        let sr_n = sr.clamp(0.0, 255.0) / 255.0;
        let sg_n = sg.clamp(0.0, 255.0) / 255.0;
        let sb_n = sb.clamp(0.0, 255.0) / 255.0;

        let inv = (1.0 - sa) * da;
        self.px[idx] = (((sr_n * sa + dr * inv) / out_a) * 255.0).round().clamp(0.0, 255.0) as u8;
        self.px[idx + 1] = (((sg_n * sa + dg * inv) / out_a) * 255.0).round().clamp(0.0, 255.0) as u8;
        self.px[idx + 2] = (((sb_n * sa + db * inv) / out_a) * 255.0).round().clamp(0.0, 255.0) as u8;
        self.px[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    pub(super) fn draw_soft_glow(&mut self, ox: f64, oy: f64, size: f64, pal: &IconPalette, strength: f64) {
        if strength <= 0.01 {
            return;
        }
        let cx = ox + size * 0.5;
        let cy = oy + size * 0.5;
        let r0 = size * 0.08;
        let r1 = size * 0.62;
        let min_x = (ox - size * 0.2).floor().max(0.0) as i32;
        let max_x = ((ox + size * 1.2).ceil() as i32).min(self.size as i32 - 1);
        let min_y = (oy - size * 0.2).floor().max(0.0) as i32;
        let max_y = ((oy + size * 1.2).ceil() as i32).min(self.size as i32 - 1);
        let base_a = (pal.glow_color[3] as f64 / 255.0) * strength;
        let [gr, gg, gb, _] = pal.glow_color;

        for y in min_y..=max_y {
            let dy = (y as f64 + 0.5) - cy;
            for x in min_x..=max_x {
                let dx = (x as f64 + 0.5) - cx;
                let dist = dx.hypot(dy);
                if dist >= r1 {
                    continue;
                }
                let t = ((dist - r0) / (r1 - r0)).clamp(0.0, 1.0);
                let a = base_a * (1.0 - t);
                if a > 0.002 {
                    self.blend_px(x, y, gr as f64, gg as f64, gb as f64, a);
                }
            }
        }
    }

    pub(super) fn draw_bg(&mut self, ox: f64, oy: f64, size: f64, pal: &IconPalette, alpha: f64) {
        if !pal.has_bg || alpha <= 0.01 {
            return;
        }
        let rad = size * 0.22;
        let half = size * 0.5;
        let cx = ox + half;
        let cy = oy + half;
        let stroke_w = (size * 0.01).max(1.0);
        let half_sw = stroke_w * 0.5;
        let grad_dx = 0.6 * size;
        let grad_dy = size;
        let grad_len2 = grad_dx * grad_dx + grad_dy * grad_dy;
        let border_base_a = pal.bg_border[3] as f64 / 255.0;

        let min_x = (ox - stroke_w - 1.5).floor().max(0.0) as i32;
        let max_x = ((ox + size + stroke_w + 1.5).ceil() as i32).min(self.size as i32 - 1);
        let min_y = (oy - stroke_w - 1.5).floor().max(0.0) as i32;
        let max_y = ((oy + size + stroke_w + 1.5).ceil() as i32).min(self.size as i32 - 1);

        for y in min_y..=max_y {
            let py = y as f64 + 0.5;
            for x in min_x..=max_x {
                let px = x as f64 + 0.5;
                let sd = sdf_round_rect(px - cx, py - cy, half, half, rad);
                let fill_cov = (0.5 - sd).clamp(0.0, 1.0);
                if fill_cov > 0.002 {
                    let t = (((px - ox) * grad_dx + (py - oy) * grad_dy) / grad_len2).clamp(0.0, 1.0);
                    let [r, g, b] = sample_grad3(pal.bg_top, pal.bg_mid, pal.bg_bot, t);
                    self.blend_px(x, y, r, g, b, fill_cov * alpha);
                }
                let stroke_cov = (0.5 + half_sw - sd.abs()).clamp(0.0, 1.0);
                if stroke_cov > 0.002 && border_base_a > 0.0 {
                    self.blend_px(
                        x,
                        y,
                        pal.bg_border[0] as f64,
                        pal.bg_border[1] as f64,
                        pal.bg_border[2] as f64,
                        stroke_cov * border_base_a * alpha,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_cube_transformed(
        &mut self,
        center_x: f64,
        center_y: f64,
        w: f64,
        rot: f64,
        scale: f64,
        alpha: f64,
        pal: &IconPalette,
        lum_delta: f64,
        seam_str: f64,
        glint: f64,
    ) {
        if alpha <= 0.01 || scale <= 0.01 {
            return;
        }
        let sw = w * scale;
        let mult = 1.0 + lum_delta * (0.35 + seam_str * 0.65);
        let cr = (pal.x_base[0] * mult + glint * 70.0).clamp(0.0, 255.0);
        let cg = (pal.x_base[1] * mult + glint * 75.0).clamp(0.0, 255.0);
        let cb = (pal.x_base[2] * mult + glint * 90.0).clamp(0.0, 255.0);

        let ov = if seam_str < 0.05 { 0.5 } else { 0.22 };
        let fill_half = (w + ov) * 0.5;
        let fill_off = ov * 0.5;
        let draw_seam = seam_str > 0.02 && w >= 1.8;
        let seam_lw = (w * 0.08).clamp(0.5, 1.1);
        let bevel_h = (w * 0.1).max(0.6);

        let dark_a = seam_str * 0.25 * alpha;
        let light_a = seam_str * 0.34 * alpha;

        // Fast axis-aligned path for static/live/tetris cubes
        if rot.abs() <= 0.005 {
            let x0 = center_x - sw * 0.5;
            let y0 = center_y - sw * 0.5;
            let fx1 = x0 + (w + ov) * scale;
            let fy1 = y0 + (w + ov) * scale;
            let min_x = (x0 - 0.8).floor().max(0.0) as i32;
            let max_x = ((fx1 + 0.8).ceil() as i32).min(self.size as i32 - 1);
            let min_y = (y0 - 0.8).floor().max(0.0) as i32;
            let max_y = ((fy1 + 0.8).ceil() as i32).min(self.size as i32 - 1);

            for y in min_y..=max_y {
                let py = y as f64 + 0.5;
                let cov_y = (py - y0 + 0.5).min(fy1 - py + 0.5).clamp(0.0, 1.0);
                if cov_y <= 0.002 {
                    continue;
                }
                let ly = (py - y0) / scale;
                for x in min_x..=max_x {
                    let px = x as f64 + 0.5;
                    let cov_x = (px - x0 + 0.5).min(fx1 - px + 0.5).clamp(0.0, 1.0);
                    let cov = cov_x * cov_y;
                    if cov <= 0.002 {
                        continue;
                    }
                    self.blend_px(x, y, cr, cg, cb, cov * alpha);
                    if draw_seam {
                        let lx = (px - x0) / scale;
                        if lx >= 0.4 && lx <= w - 0.4 && ly >= 0.4 && ly <= 0.4 + bevel_h {
                            self.blend_px(
                                x,
                                y,
                                pal.seam_light[0] as f64,
                                pal.seam_light[1] as f64,
                                pal.seam_light[2] as f64,
                                light_a * cov,
                            );
                        }
                        let sd = sdf_rect_border(lx - w * 0.5, ly - w * 0.5, (w - 0.7) * 0.5, (w - 0.7) * 0.5);
                        if sd <= seam_lw * 0.5 + 0.5 {
                            let s_cov = ((seam_lw * 0.5 + 0.5 - sd) / 1.0).clamp(0.0, 1.0);
                            if s_cov > 0.002 {
                                self.blend_px(
                                    x,
                                    y,
                                    pal.seam_dark[0] as f64,
                                    pal.seam_dark[1] as f64,
                                    pal.seam_dark[2] as f64,
                                    dark_a * s_cov,
                                );
                            }
                        }
                    }
                }
            }
            return;
        }

        // Rotated & scaled path for swarm / vortex / scatter_hover
        let (sin_r, cos_r) = (-rot).sin_cos();
        let inv_s = 1.0 / scale;
        let bound = (fill_half + 1.0) * scale * std::f64::consts::SQRT_2;
        let min_x = (center_x - bound).floor().max(0.0) as i32;
        let max_x = ((center_x + bound).ceil() as i32).min(self.size as i32 - 1);
        let min_y = (center_y - bound).floor().max(0.0) as i32;
        let max_y = ((center_y + bound).ceil() as i32).min(self.size as i32 - 1);
        let aa = 0.6 / scale;

        for y in min_y..=max_y {
            let dy = (y as f64 + 0.5) - center_y;
            for x in min_x..=max_x {
                let dx = (x as f64 + 0.5) - center_x;
                let lx = (dx * cos_r - dy * sin_r) * inv_s;
                let ly = (dx * sin_r + dy * cos_r) * inv_s;
                let qx = (lx - fill_off).abs() - fill_half;
                let qy = (ly - fill_off).abs() - fill_half;
                let sd = qx.max(qy);
                let cov = ((0.5 * aa - sd) / aa).clamp(0.0, 1.0);
                if cov <= 0.002 {
                    continue;
                }
                self.blend_px(x, y, cr, cg, cb, cov * alpha);
                if draw_seam {
                    let hx = w * 0.5;
                    if lx >= -hx + 0.4 && lx <= hx - 0.4 && ly >= -hx + 0.4 && ly <= -hx + 0.4 + bevel_h {
                        self.blend_px(
                            x,
                            y,
                            pal.seam_light[0] as f64,
                            pal.seam_light[1] as f64,
                            pal.seam_light[2] as f64,
                            light_a * cov,
                        );
                    }
                    let bsd = sdf_rect_border(lx, ly, (w - 0.7) * 0.5, (w - 0.7) * 0.5);
                    if bsd <= seam_lw * 0.5 + 0.4 * aa {
                        let s_cov = ((seam_lw * 0.5 + 0.4 * aa - bsd) / (0.8 * aa)).clamp(0.0, 1.0);
                        if s_cov > 0.002 {
                            self.blend_px(
                                x,
                                y,
                                pal.seam_dark[0] as f64,
                                pal.seam_dark[1] as f64,
                                pal.seam_dark[2] as f64,
                                dark_a * s_cov,
                            );
                        }
                    }
                }
            }
        }
    }

    pub(super) fn draw_play(&mut self, ox: f64, oy: f64, size: f64, pal: &IconPalette, scale: f64, alpha: f64) {
        if alpha <= 0.01 || scale <= 0.01 {
            return;
        }
        let cx = ox + size * 0.505;
        let cy = oy + size * 0.500;
        let p1 = (cx + (0.435 - 0.505) * size * scale, cy + (0.388 - 0.500) * size * scale);
        let p2 = (cx + (0.435 - 0.505) * size * scale, cy + (0.612 - 0.500) * size * scale);
        let p3 = (cx + (0.618 - 0.505) * size * scale, cy);
        // Rounded stroke join around the Play triangle (`lineWidth = max(1, size * 0.018)`).
        let half_join = (size * 0.018).max(1.0) * 0.5 * scale;
        let pad = half_join + 2.0;
        let min_x = (p1.0.min(p2.0).min(p3.0) - pad).floor().max(0.0) as i32;
        let max_x = ((p1.0.max(p2.0).max(p3.0) + pad).ceil() as i32).min(self.size as i32 - 1);
        let min_y = (p1.1.min(p2.1).min(p3.1) - pad).floor().max(0.0) as i32;
        let max_y = ((p1.1.max(p2.1).max(p3.1) + pad).ceil() as i32).min(self.size as i32 - 1);
        let [pr, pg, pb] = pal.play_color;

        for y in min_y..=max_y {
            let py = y as f64 + 0.5;
            for x in min_x..=max_x {
                let px = x as f64 + 0.5;
                let sd = sdf_triangle(px, py, p1, p3, p2) - half_join;
                let cov = (0.5 - sd).clamp(0.0, 1.0);
                if cov > 0.002 {
                    self.blend_px(x, y, pr as f64, pg as f64, pb as f64, cov * alpha);
                }
            }
        }
    }
}

#[inline]
fn sample_grad3(top: [u8; 3], mid: [u8; 3], bot: [u8; 3], t: f64) -> [f64; 3] {
    if t <= 0.55 {
        let u = t / 0.55;
        [
            top[0] as f64 + (mid[0] as f64 - top[0] as f64) * u,
            top[1] as f64 + (mid[1] as f64 - top[1] as f64) * u,
            top[2] as f64 + (mid[2] as f64 - top[2] as f64) * u,
        ]
    } else {
        let u = (t - 0.55) / 0.45;
        [
            mid[0] as f64 + (bot[0] as f64 - mid[0] as f64) * u,
            mid[1] as f64 + (bot[1] as f64 - mid[1] as f64) * u,
            mid[2] as f64 + (bot[2] as f64 - mid[2] as f64) * u,
        ]
    }
}

#[inline]
fn sdf_round_rect(px: f64, py: f64, hx: f64, hy: f64, r: f64) -> f64 {
    let qx = px.abs() - hx + r;
    let qy = py.abs() - hy + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

#[inline]
fn sdf_rect_border(px: f64, py: f64, hx: f64, hy: f64) -> f64 {
    let qx = px.abs() - hx;
    let qy = py.abs() - hy;
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    (outside + inside).abs()
}

#[inline]
fn sdf_triangle(px: f64, py: f64, a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    let e0 = (b.0 - a.0, b.1 - a.1);
    let e1 = (c.0 - b.0, c.1 - b.1);
    let e2 = (a.0 - c.0, a.1 - c.1);
    let v0 = (px - a.0, py - a.1);
    let v1 = (px - b.0, py - b.1);
    let v2 = (px - c.0, py - c.1);

    let d0 = {
        let t = ((v0.0 * e0.0 + v0.1 * e0.1) / (e0.0 * e0.0 + e0.1 * e0.1)).clamp(0.0, 1.0);
        (v0.0 - e0.0 * t).hypot(v0.1 - e0.1 * t)
    };
    let d1 = {
        let t = ((v1.0 * e1.0 + v1.1 * e1.1) / (e1.0 * e1.0 + e1.1 * e1.1)).clamp(0.0, 1.0);
        (v1.0 - e1.0 * t).hypot(v1.1 - e1.1 * t)
    };
    let d2 = {
        let t = ((v2.0 * e2.0 + v2.1 * e2.1) / (e2.0 * e2.0 + e2.1 * e2.1)).clamp(0.0, 1.0);
        (v2.0 - e2.0 * t).hypot(v2.1 - e2.1 * t)
    };
    let dist = d0.min(d1).min(d2);
    let s = (e0.0 * e2.1 - e0.1 * e2.0).signum();
    let i0 = s * (v0.0 * e0.1 - v0.1 * e0.0);
    let i1 = s * (v1.0 * e1.1 - v1.1 * e1.0);
    let i2 = s * (v2.0 * e2.1 - v2.1 * e2.0);
    if i0 >= 0.0 && i1 >= 0.0 && i2 >= 0.0 {
        -dist
    } else {
        dist
    }
}

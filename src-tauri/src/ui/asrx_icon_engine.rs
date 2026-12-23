//! Pure-Rust AsrX monolithic X + Play icon adapter over `torrserver_core::asrx_icon_render`.

use std::sync::Arc;

use torrserver_core::asrx_icon_render::render_static_icon_rgba;
use torrserver_core::icon_config::{IconStyle, IconSystemConfig};

pub fn parse_icon_style(raw: &str) -> IconStyle {
    serde_json::from_value(serde_json::Value::String(raw.trim().to_string()))
        .unwrap_or(IconStyle::ClassicBlue)
}

pub fn render_cached_icon(
    px_size: u32,
    style: IconStyle,
    grid_size: u16,
    seam_opacity_pct: u8,
) -> Arc<Vec<u8>> {
    let clamped_grid = IconSystemConfig::normalize_grid_size(grid_size);
    let clamped_seam = seam_opacity_pct.min(100);
    render_static_icon_rgba(px_size.max(16), style, clamped_grid, clamped_seam)
}

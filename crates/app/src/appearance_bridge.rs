//! Bridge between `AppSettings.ui` (`UiAppearanceSettings`), `Theme` tokens,
//! `AppearanceState` callbacks, live 24-point sparkline ring buffers, and
//! searchable Settings category filtering.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use torrserver_core::{
    format_bytes, AnimationMode, AppSettings, MonoFontPreset, NavPosition, ThemeMode,
    UiAppearanceSettings, UiFontPreset,
};
use torrserver_platform::detect_system_appearance;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{AppearanceState, MainWindow, SearchState, Theme};

use crate::ui_sync::apply_theme;
use crate::viewmodel::AppController;

const SPARK_LEN: usize = 24;

struct SparklineBuffers {
    cpu: VecDeque<f32>,
    ram: VecDeque<f32>,
    disk: VecDeque<f32>,
    net: VecDeque<f32>,
    matrix: VecDeque<f32>,
    last_sig: u64,
}

impl SparklineBuffers {
    fn new() -> Self {
        let zeros = VecDeque::from(vec![0.02_f32; SPARK_LEN]);
        Self {
            cpu: zeros.clone(),
            ram: zeros.clone(),
            disk: zeros.clone(),
            net: zeros.clone(),
            matrix: zeros,
            last_sig: 0,
        }
    }

    fn push(buf: &mut VecDeque<f32>, val: f32) {
        if buf.len() >= SPARK_LEN {
            buf.pop_front();
        }
        buf.push_back(val.clamp(0.02, 1.0));
    }

    fn peak_norm(buf: &VecDeque<f32>, raw: f32, floor_max: f32) -> f32 {
        let max_seen = buf.iter().copied().fold(floor_max, f32::max);
        (raw / max_seen.max(1.0)).clamp(0.02, 1.0)
    }
}

fn spark_state() -> &'static Mutex<SparklineBuffers> {
    static STATE: OnceLock<Mutex<SparklineBuffers>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(SparklineBuffers::new()))
}

/// Syncs `UiAppearanceSettings` into both `Theme` tokens and `AppearanceState` properties.
pub fn sync_appearance_state_to_ui(ui: &MainWindow, settings: &AppSettings) {
    let u = settings.ui.clone().normalized();
    let theme = ui.global::<Theme>();
    theme.set_font_base(u.base_font_size as f32);
    theme.set_font_family_ui(SharedString::from(u.ui_font_preset.slint_family()));
    theme.set_font_family_mono(SharedString::from(u.mono_font_preset.slint_family()));
    theme.set_anim_mode(u.animation_mode.as_index());
    theme.set_compact_density(u.compact_density);

    let ap = ui.global::<AppearanceState>();
    ap.set_nav_position(u.nav_position.as_index());
    ap.set_animation_mode(u.animation_mode.as_index());
    ap.set_base_font_size(u.base_font_size as i32);
    ap.set_base_font_size_text(SharedString::from(u.base_font_size.to_string()));
    ap.set_compact_density(u.compact_density);
    ap.set_ui_font_preset(u.ui_font_preset.as_index());
    ap.set_mono_font_preset(u.mono_font_preset.as_index());
    ap.set_show_sparklines_diag(u.show_sparklines_diag);
    ap.set_show_sparklines_torrents(u.show_sparklines_torrents);
    ap.set_show_top_search_bar(u.show_top_search_bar);
    ap.set_show_status_bar(u.show_status_bar);
    ap.set_show_status_activity(u.show_status_activity);
    ap.set_show_status_telemetry(u.show_status_telemetry);
    ap.set_show_status_mode_switcher(u.show_status_mode_switcher);
    ap.set_heat_tint_metrics(u.heat_tint_metrics);
    ap.set_show_sidebar_badges(u.show_sidebar_badges);
}

fn format_bps(bps: u64) -> String {
    if bps == 0 {
        "0 B/s".to_string()
    } else {
        format!("{}/s", format_bytes(bps))
    }
}

/// Pushes one live telemetry sample into the 24-point sparkline ring buffers and updates
/// `AppearanceState` only when at least one sparkline strip is enabled and values changed.
#[allow(clippy::too_many_arguments)]
pub fn push_sparkline_tick(
    ui: &MainWindow,
    enabled: bool,
    cpu_pct: f32,
    ui_ram_bytes: u64,
    matrix_ram_bytes: u64,
    cache_bytes: u64,
    down_bps: u64,
    up_bps: u64,
    ping_ms: u32,
    engine_online: bool,
) {
    if !enabled {
        return;
    }

    let sig = (cpu_pct.to_bits() as u64)
        ^ ui_ram_bytes.rotate_left(7)
        ^ matrix_ram_bytes.rotate_left(13)
        ^ cache_bytes.rotate_left(19)
        ^ down_bps.rotate_left(23)
        ^ up_bps.rotate_left(29)
        ^ (ping_ms as u64).rotate_left(37)
        ^ (engine_online as u64);

    let (cpu_v, ram_v, disk_v, net_v, mx_v, net_max_bps, disk_max_bytes, mx_max_ms) = {
        let Ok(mut b) = spark_state().lock() else {
            return;
        };
        let cpu_norm = (cpu_pct / 100.0).clamp(0.02, 1.0);
        SparklineBuffers::push(&mut b.cpu, cpu_norm);

        let ram_mb = (ui_ram_bytes as f32) / (1024.0 * 1024.0);
        let ram_norm = SparklineBuffers::peak_norm(&b.ram, ram_mb, 256.0);
        SparklineBuffers::push(&mut b.ram, ram_norm);

        let cache_mb = (cache_bytes as f32) / (1024.0 * 1024.0);
        let disk_norm = SparklineBuffers::peak_norm(&b.disk, cache_mb, 128.0);
        SparklineBuffers::push(&mut b.disk, disk_norm);

        let total_bps = down_bps.saturating_add(up_bps);
        let net_kbps = (total_bps as f32) / 1024.0;
        let net_norm = SparklineBuffers::peak_norm(&b.net, net_kbps, 512.0);
        SparklineBuffers::push(&mut b.net, net_norm);

        let mx_norm = if engine_online {
            ((ping_ms as f32) / 250.0).clamp(0.06, 1.0)
        } else {
            0.02
        };
        SparklineBuffers::push(&mut b.matrix, mx_norm);

        if b.last_sig == sig && b.cpu.len() == SPARK_LEN {
            return;
        }
        b.last_sig = sig;

        let net_max = (total_bps.max(512 * 1024)) as u64;
        let disk_max = (cache_bytes.max(128 * 1024 * 1024)) as u64;
        let mx_max = ping_ms.max(100);
        (
            b.cpu.iter().copied().collect::<Vec<_>>(),
            b.ram.iter().copied().collect::<Vec<_>>(),
            b.disk.iter().copied().collect::<Vec<_>>(),
            b.net.iter().copied().collect::<Vec<_>>(),
            b.matrix.iter().copied().collect::<Vec<_>>(),
            net_max,
            disk_max,
            mx_max,
        )
    };

    let ap = ui.global::<AppearanceState>();
    ap.set_spark_cpu(ModelRc::new(VecModel::from(cpu_v)));
    ap.set_spark_ram(ModelRc::new(VecModel::from(ram_v)));
    ap.set_spark_disk(ModelRc::new(VecModel::from(disk_v)));
    ap.set_spark_net(ModelRc::new(VecModel::from(net_v)));
    ap.set_spark_matrix(ModelRc::new(VecModel::from(mx_v)));

    ap.set_spark_cpu_value(SharedString::from(format!("{cpu_pct:.1}%")));
    ap.set_spark_cpu_sub(SharedString::from("Процесс UI"));
    ap.set_spark_cpu_max(SharedString::from("100%"));

    ap.set_spark_ram_value(SharedString::from(format_bytes(ui_ram_bytes)));
    let mx_ram_sub = if matrix_ram_bytes > 0 {
        format!("MatriX: {}", format_bytes(matrix_ram_bytes))
    } else {
        "MatriX: внешн./выкл".to_string()
    };
    ap.set_spark_ram_sub(SharedString::from(mx_ram_sub));
    ap.set_spark_ram_max(SharedString::from("ОЗУ"));

    ap.set_spark_disk_value(SharedString::from(format_bytes(cache_bytes)));
    ap.set_spark_disk_sub(SharedString::from("Кэш MatriX"));
    ap.set_spark_disk_max(SharedString::from(format_bytes(disk_max_bytes)));

    let total_bps = down_bps.saturating_add(up_bps);
    ap.set_spark_net_value(SharedString::from(format_bps(total_bps)));
    ap.set_spark_net_sub(SharedString::from(format!(
        "↓ {}  ↑ {}",
        format_bps(down_bps),
        format_bps(up_bps)
    )));
    ap.set_spark_net_max(SharedString::from(format_bps(net_max_bps)));

    ap.set_spark_matrix_value(SharedString::from(if engine_online {
        format!("{ping_ms} мс")
    } else {
        "Offline".to_string()
    }));
    ap.set_spark_matrix_sub(SharedString::from(if engine_online {
        "Движок активен"
    } else {
        "Нет соединения"
    }));
    ap.set_spark_matrix_max(SharedString::from(format!("{mx_max_ms} мс")));
}

fn category_visible_mask(query: &str) -> Vec<bool> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![true; 14];
    }
    let defs: [&str; 14] = [
        "язык и внешний вид тема шрифт размер цвет акцент навигация theme font accent dark light top side",
        "движок matrix torrserver порт кэш адрес обновление engine cache port",
        "поиск и трекер jacred rutor rutracker серии search tracker",
        "метаданные постеры рейтинги кинопоиск imdb metadata poster rating",
        "загрузки и lampa aria2c папка downloads lampa lan",
        "vpn tor amneziawg onion мосты bridge proxy socks",
        "плейлисты и webdav синхронизация облако playlist sync webdav",
        "хранилище и бэкапы база sqlite резервная копия диск storage backup",
        "музыка моя волна audius archive drivemusic youtube music audio",
        "сообщество p2p чат комната asrx-p2p relay community chat",
        "система и автозапуск трей плеер mpv vlc приоритет бинарники модули sidecar ffmpeg rqbit sha256 откат os system tray player",
        "анимации и производительность графики спарклайны бейджи статус-бар индикатор действий тепловая fps sparkline motion",
        "диагностика онлайн монитор лог f9 скриншот профайлер crash ошибка автопроверка diagnostics monitor log",
        "о программе обновление версия инструкция чек-лист qa лицензия changelog about update",
    ];
    defs.iter().map(|hay| hay.contains(&q)).collect()
}

fn apply_ui_update<F>(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>, mutate: F)
where
    F: FnOnce(&mut UiAppearanceSettings),
{
    let next = ctrl.mutate_settings(|s| mutate(&mut s.ui));
    if let Some(win) = weak.upgrade() {
        sync_appearance_state_to_ui(&win, &next);
    }
}

pub fn wire_appearance_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ap = ui.global::<AppearanceState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_set_nav_position(move |idx| apply_ui_update(&c, &w, |u| u.nav_position = NavPosition::from_index(idx)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_set_animation_mode(move |idx| apply_ui_update(&c, &w, |u| u.animation_mode = AnimationMode::from_index(idx)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_set_base_font_size(move |sz| apply_ui_update(&c, &w, |u| u.base_font_size = sz.clamp(11, 20) as u8));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_compact_density(move || apply_ui_update(&c, &w, |u| u.compact_density = !u.compact_density));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_set_ui_font_preset(move |idx| apply_ui_update(&c, &w, |u| u.ui_font_preset = UiFontPreset::from_index(idx)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_set_mono_font_preset(move |idx| apply_ui_update(&c, &w, |u| u.mono_font_preset = MonoFontPreset::from_index(idx)));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_sparklines_diag(move || apply_ui_update(&c, &w, |u| u.show_sparklines_diag = !u.show_sparklines_diag));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_sparklines_torrents(move || apply_ui_update(&c, &w, |u| u.show_sparklines_torrents = !u.show_sparklines_torrents));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_top_search_bar(move || apply_ui_update(&c, &w, |u| u.show_top_search_bar = !u.show_top_search_bar));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_status_bar(move || apply_ui_update(&c, &w, |u| u.show_status_bar = !u.show_status_bar));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_status_activity(move || apply_ui_update(&c, &w, |u| u.show_status_activity = !u.show_status_activity));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_status_telemetry(move || apply_ui_update(&c, &w, |u| u.show_status_telemetry = !u.show_status_telemetry));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_status_mode_switcher(move || apply_ui_update(&c, &w, |u| u.show_status_mode_switcher = !u.show_status_mode_switcher));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_heat_tint(move || apply_ui_update(&c, &w, |u| u.heat_tint_metrics = !u.heat_tint_metrics));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_toggle_sidebar_badges(move || apply_ui_update(&c, &w, |u| u.show_sidebar_badges = !u.show_sidebar_badges));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ap.on_reset_appearance(move || {
            let next = c.mutate_settings(|s| {
                s.theme = ThemeMode::Dark;
                s.use_system_accent = false;
                s.accent_color = "#4CC2FF".to_string();
                s.ui = UiAppearanceSettings::default();
            });
            let appearance = detect_system_appearance();
            if let Some(win) = w.upgrade() {
                win.set_theme_mode(0);
                win.set_use_system_accent(false);
                win.set_accent_color(SharedString::from("#4CC2FF"));
                apply_theme(&win, &next, &appearance, c.os_ctx.hwnd());
            }
        });
    }
    {
        let w = ui.as_weak();
        ap.on_top_search_submitted(move |raw_q| {
            let q = raw_q.trim().to_string();
            if let Some(win) = w.upgrade() {
                win.set_active_tab(1);
                let ss = win.global::<SearchState>();
                ss.set_query(SharedString::from(q.as_str()));
                if !q.is_empty() {
                    ss.invoke_submit_search(SharedString::from(q.as_str()));
                }
            }
        });
    }
    {
        let w = ui.as_weak();
        ap.on_filter_settings_changed(move |q| {
            if let Some(win) = w.upgrade() {
                let mask = category_visible_mask(q.as_str());
                win.global::<AppearanceState>()
                    .set_settings_cat_visible(ModelRc::new(VecModel::from(mask)));
            }
        });
    }
}

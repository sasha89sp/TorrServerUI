//! Command dispatch and UI model projection helpers for the embedded `libmpv` player.

use std::path::PathBuf;
use std::rc::Rc;

use torrserver_core::{
    eq_preset_gains, format_bytes, format_player_time, PlayerBookmark, PlayerPlaylistEntry,
    PlayerTrackKind,
};
use torrserver_platform::EmbeddedPlayerSession;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    EmbeddedPlayerState, MainWindow, PlayerBookmarkRow, PlayerChapterRow, PlayerDeviceRow,
    PlayerPlaylistRow, PlayerTrackRow,
};

pub(crate) enum PlayerCmd {
    TogglePlay,
    SeekTo(f64),
    SeekRel(f64),
    FrameStep(i32),
    SetSpeed(f64),
    SetVolume(f64),
    ToggleMute,
    LoadUrl { url: String, title: String, file_id: i32 },
    SetAudioTrack(i64),
    AddExternalAudio(String),
    SetAudioDelayMs(f64),
    ToggleEq,
    ApplyEqPreset(i32),
    SetEqBand(usize, f32),
    ToggleNormalize,
    SetStereoMode(i32),
    SetAudioDevice(String),
    SetSubTrack(i64),
    SetSecondarySub(i64),
    AddExternalSub(String),
    SetSubDelayMs(f64),
    SetSubScale(f64),
    SetSubPos(i32),
    SetSubBox(bool),
    SetAspectPreset(i32),
    SetVideoZoom(f64),
    SetVideoPanscan(f64),
    SetRotate(i32),
    ToggleHflip,
    SetColorEq(i32, i32),
    ResetVideoFilters,
    SetDeinterlace(bool),
    ToggleDenoise,
    ToggleSharpen,
    SetHwdec(bool),
    SetChapter(i32),
    SetFullscreen(bool),
    SetOntop(bool),
    SetBorderless(bool),
    Screenshot(PathBuf),
    Close,
}

pub(crate) struct LocalUiToggles {
    pub paused: bool,
    pub muted: bool,
    pub secondary_sub_id: i64,
    pub eq_preset: i32,
    pub sub_box: bool,
    pub rotate_deg: i32,
    pub deinterlace: bool,
    pub hwdec: bool,
}

impl Default for LocalUiToggles {
    fn default() -> Self {
        Self {
            paused: false,
            muted: false,
            secondary_sub_id: 0,
            eq_preset: 0,
            sub_box: false,
            rotate_deg: 0,
            deinterlace: false,
            hwdec: true,
        }
    }
}

pub(crate) fn apply_player_cmd(
    session: &mut EmbeddedPlayerSession,
    st: &mut LocalUiToggles,
    cmd: PlayerCmd,
) -> Option<String> {
    match cmd {
        PlayerCmd::TogglePlay => {
            st.paused = !st.paused;
            session.set_paused(st.paused);
        }
        PlayerCmd::SeekTo(secs) => session.seek_abs(secs),
        PlayerCmd::SeekRel(delta) => session.seek_rel(delta),
        PlayerCmd::FrameStep(dir) => {
            st.paused = true;
            if dir < 0 {
                session.frame_back_step();
            } else {
                session.frame_step();
            }
        }
        PlayerCmd::SetSpeed(sp) => session.set_speed(sp),
        PlayerCmd::SetVolume(vol) => session.set_volume(vol),
        PlayerCmd::ToggleMute => {
            st.muted = !st.muted;
            session.set_muted(st.muted);
        }
        PlayerCmd::LoadUrl { url, .. } => {
            let _ = session.load_media(&url);
            st.paused = false;
            session.set_paused(false);
        }
        PlayerCmd::SetAudioTrack(id) => session.set_audio_track(id),
        PlayerCmd::AddExternalAudio(path) => session.add_external_audio(&path),
        PlayerCmd::SetAudioDelayMs(ms) => session.set_audio_delay(ms / 1000.0),
        PlayerCmd::ToggleEq => {
            session.af_state.eq_enabled = !session.af_state.eq_enabled;
            session.apply_audio_filters();
        }
        PlayerCmd::ApplyEqPreset(idx) => {
            st.eq_preset = idx;
            session.af_state.eq_gains_db = eq_preset_gains(idx);
            session.af_state.eq_enabled = idx != 0;
            session.apply_audio_filters();
        }
        PlayerCmd::SetEqBand(band, gain) => {
            if band < 10 {
                session.af_state.eq_gains_db[band] = gain.clamp(-12.0, 12.0);
                session.af_state.eq_enabled = true;
                session.apply_audio_filters();
            }
        }
        PlayerCmd::ToggleNormalize => {
            session.af_state.normalize = !session.af_state.normalize;
            session.apply_audio_filters();
        }
        PlayerCmd::SetStereoMode(mode) => {
            session.af_state.stereo_mode = mode;
            session.apply_audio_filters();
        }
        PlayerCmd::SetAudioDevice(name) => session.set_audio_device(&name),
        PlayerCmd::SetSubTrack(id) => session.set_sub_track(id),
        PlayerCmd::SetSecondarySub(id) => {
            st.secondary_sub_id = id;
            session.set_secondary_sub(id);
        }
        PlayerCmd::AddExternalSub(path) => session.add_external_sub(&path),
        PlayerCmd::SetSubDelayMs(ms) => session.set_sub_delay(ms / 1000.0),
        PlayerCmd::SetSubScale(scale) => session.set_sub_scale(scale),
        PlayerCmd::SetSubPos(pos) => session.set_sub_pos(pos),
        PlayerCmd::SetSubBox(boxed) => {
            st.sub_box = boxed;
            session.set_sub_box(boxed);
        }
        PlayerCmd::SetAspectPreset(idx) => session.set_aspect_preset(idx),
        PlayerCmd::SetVideoZoom(z) => session.set_zoom(z),
        PlayerCmd::SetVideoPanscan(p) => session.set_panscan(p),
        PlayerCmd::SetRotate(deg) => {
            st.rotate_deg = deg.rem_euclid(360);
            session.set_rotate(st.rotate_deg);
        }
        PlayerCmd::ToggleHflip => {
            session.vf_state.hflip = !session.vf_state.hflip;
            session.apply_video_filters();
        }
        PlayerCmd::SetColorEq(idx, val) => {
            let prop = match idx {
                1 => "contrast",
                2 => "saturation",
                3 => "gamma",
                _ => "brightness",
            };
            session.set_eq_color(prop, val);
        }
        PlayerCmd::ResetVideoFilters => {
            st.rotate_deg = 0;
            st.deinterlace = false;
            session.vf_state.hflip = false;
            session.vf_state.denoise = false;
            session.vf_state.sharpen = false;
            session.set_aspect_preset(0);
            session.set_zoom(0.0);
            session.set_panscan(0.0);
            session.set_rotate(0);
            session.set_deinterlace(false);
            for prop in ["brightness", "contrast", "saturation", "gamma"] {
                session.set_eq_color(prop, 0);
            }
            session.apply_video_filters();
        }
        PlayerCmd::SetDeinterlace(on) => {
            st.deinterlace = on;
            session.set_deinterlace(on);
        }
        PlayerCmd::ToggleDenoise => {
            session.vf_state.denoise = !session.vf_state.denoise;
            session.apply_video_filters();
        }
        PlayerCmd::ToggleSharpen => {
            session.vf_state.sharpen = !session.vf_state.sharpen;
            session.apply_video_filters();
        }
        PlayerCmd::SetHwdec(on) => {
            st.hwdec = on;
            session.set_hwdec(on);
        }
        PlayerCmd::SetChapter(idx) => session.set_chapter(idx),
        PlayerCmd::SetFullscreen(on) => session.set_fullscreen(on),
        PlayerCmd::SetOntop(on) => session.set_ontop(on),
        PlayerCmd::SetBorderless(on) => session.set_borderless(on),
        PlayerCmd::Screenshot(path) => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let p_str = path.display().to_string();
            return match session.screenshot_to_file(&p_str) {
                Ok(()) => Some(format!("Скриншот сохранён: {p_str}")),
                Err(e) => Some(format!("Ошибка скриншота: {e}")),
            };
        }
        PlayerCmd::Close => {}
    }
    None
}

pub(crate) fn push_tracks_chapters_devices(
    weak: &slint::Weak<MainWindow>,
    session: &EmbeddedPlayerSession,
    secondary_sub_id: i64,
) {
    let tracks = session.query_tracks();
    let chapters = session.query_chapters();
    let devices = session.query_audio_devices();

    let audio_rows: Vec<PlayerTrackRow> = tracks
        .iter()
        .filter(|t| t.kind == PlayerTrackKind::Audio)
        .map(|t| PlayerTrackRow {
            id: t.id as i32,
            label: SharedString::from(t.display_label()),
            selected: t.selected,
            secondary_selected: false,
        })
        .collect();
    let sub_rows: Vec<PlayerTrackRow> = tracks
        .iter()
        .filter(|t| t.kind == PlayerTrackKind::Sub)
        .map(|t| PlayerTrackRow {
            id: t.id as i32,
            label: SharedString::from(t.display_label()),
            selected: t.selected,
            secondary_selected: t.id == secondary_sub_id && secondary_sub_id > 0,
        })
        .collect();
    let chapter_rows: Vec<PlayerChapterRow> = chapters
        .into_iter()
        .map(|c| PlayerChapterRow {
            index: c.index,
            title: SharedString::from(c.title),
            time_text: SharedString::from(format_player_time(c.time_secs as u64)),
            time_secs: c.time_secs as f32,
        })
        .collect();
    let dev_rows: Vec<PlayerDeviceRow> = devices
        .into_iter()
        .map(|d| PlayerDeviceRow {
            name: SharedString::from(d.name),
            description: SharedString::from(d.description),
        })
        .collect();

    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_audio_tracks(ModelRc::from(Rc::new(VecModel::from(audio_rows))));
            st.set_sub_tracks(ModelRc::from(Rc::new(VecModel::from(sub_rows))));
            st.set_chapters(ModelRc::from(Rc::new(VecModel::from(chapter_rows))));
            st.set_audio_devices(ModelRc::from(Rc::new(VecModel::from(dev_rows))));
        }
    });
}

pub(crate) fn push_stats_and_cache(
    weak: &slint::Weak<MainWindow>,
    session: &EmbeddedPlayerSession,
    dur_secs: f64,
) {
    let snap = session.query_stats();
    let (cache_start, cache_end) = if dur_secs > 1.0 {
        if let Some(first) = snap.seekable_ranges.first() {
            (
                (first.start_secs / dur_secs).clamp(0.0, 1.0) as f32,
                (first.end_secs / dur_secs).clamp(0.0, 1.0) as f32,
            )
        } else {
            (0.0, 0.0)
        }
    } else {
        (0.0, 0.0)
    };
    let cache_badge = if snap.cache_forward_secs >= 0.5 && snap.raw_input_rate_bps > 0 {
        format!(
            "Кеш {:.0} с • {}/с",
            snap.cache_forward_secs,
            format_bytes(snap.raw_input_rate_bps)
        )
    } else {
        String::new()
    };
    let res_fps = if snap.width > 0 && snap.height > 0 {
        format!("{}×{} @ {:.2} fps", snap.width, snap.height, snap.fps)
    } else {
        "—".to_string()
    };
    let bitrate = format!(
        "{} / {}",
        if snap.video_bitrate_bps > 0 {
            format!("{:.1} Мбит/с", snap.video_bitrate_bps as f64 / 1_000_000.0)
        } else {
            "—".to_string()
        },
        if snap.audio_bitrate_bps > 0 {
            format!("{:.0} кбит/с", snap.audio_bitrate_bps as f64 / 1000.0)
        } else {
            "—".to_string()
        }
    );
    let cache_txt = format!(
        "{} ({:.1} с) • {}%",
        format_bytes(snap.cache_used_bytes),
        snap.cache_forward_secs,
        snap.cache_buffering_pct
    );
    let drops_txt = format!("{} / {}", snap.dropped_vo_frames, snap.dropped_decoder_frames);
    let audio_txt = if snap.audio_codec.is_empty() {
        "—".to_string()
    } else {
        format!(
            "{} {} {} Гц",
            snap.audio_codec.to_uppercase(),
            snap.audio_channels,
            snap.audio_sample_rate
        )
    };
    let hw_txt = if snap.hwdec_current.is_empty() {
        "software".to_string()
    } else {
        snap.hwdec_current
    };
    let vcodec = if snap.video_codec.is_empty() {
        "—".to_string()
    } else {
        snap.video_codec.to_uppercase()
    };

    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            let st = win.global::<EmbeddedPlayerState>();
            st.set_paused_for_cache(snap.paused_for_cache);
            st.set_cache_pct(snap.cache_buffering_pct as i32);
            st.set_cache_bar_start(cache_start);
            st.set_cache_bar_end(cache_end);
            st.set_cache_badge(SharedString::from(cache_badge));
            st.set_stat_video(SharedString::from(vcodec));
            st.set_stat_audio(SharedString::from(audio_txt));
            st.set_stat_res_fps(SharedString::from(res_fps));
            st.set_stat_bitrate(SharedString::from(bitrate));
            st.set_stat_hwdec(SharedString::from(hw_txt));
            st.set_stat_cache(SharedString::from(cache_txt));
            st.set_stat_drops(SharedString::from(drops_txt));
        }
    });
}

pub(crate) fn push_bookmarks_to_ui(weak: &slint::Weak<MainWindow>, list: Vec<PlayerBookmark>) {
    let rows: Vec<PlayerBookmarkRow> = list
        .into_iter()
        .map(|b| PlayerBookmarkRow {
            id: b.id as i32,
            label: SharedString::from(b.label),
            time_text: SharedString::from(format_player_time(b.position_secs)),
            position_secs: b.position_secs as f32,
        })
        .collect();
    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            win.global::<EmbeddedPlayerState>()
                .set_bookmarks(ModelRc::from(Rc::new(VecModel::from(rows))));
        }
    });
}

pub(crate) fn push_playlist_to_ui(
    weak: &slint::Weak<MainWindow>,
    items: &[PlayerPlaylistEntry],
    active_file_id: i32,
    filter: &str,
) {
    let q = filter.trim().to_lowercase();
    let rows: Vec<PlayerPlaylistRow> = items
        .iter()
        .filter(|e| q.is_empty() || e.title.to_lowercase().contains(&q))
        .map(|e| PlayerPlaylistRow {
            file_id: e.file_id,
            title: SharedString::from(e.title.clone()),
            watched: e.watched,
            active: e.file_id == active_file_id,
            ready_hint: SharedString::from(e.ready_hint.clone()),
        })
        .collect();
    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            win.global::<EmbeddedPlayerState>()
                .set_playlist(ModelRc::from(Rc::new(VecModel::from(rows))));
        }
    });
}

//! Cross-platform `libmpv` player session supporting both Hardware GPU (`vo=gpu` + `wid` / native
//! window) and Adaptive Software RGBA rendering (`MPV_RENDER_API_TYPE_SW` + dirty callback).

use std::ffi::{c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use torrserver_core::{
    PlayerAudioDevice, PlayerChapterInfo, PlayerRenderMode, PlayerStatsSnapshot, PlayerTrackInfo,
};

use crate::embedded_player_ffi::{
    LibMpvApi, MpvHandle, MpvRenderContext, MpvRenderParam, MPV_FORMAT_DOUBLE, MPV_FORMAT_FLAG,
    MPV_FORMAT_INT64, MPV_RENDER_PARAM_API_TYPE, MPV_RENDER_PARAM_SW_FORMAT,
    MPV_RENDER_PARAM_SW_POINTER, MPV_RENDER_PARAM_SW_SIZE, MPV_RENDER_PARAM_SW_STRIDE,
    MPV_RENDER_UPDATE_FRAME,
};
use crate::embedded_player_filters::{aspect_preset_value, AudioFilterState, VideoFilterState};
use crate::embedded_player_queries::{
    apply_demuxer_cache_json, parse_audio_devices, parse_chapter_list, parse_track_list,
};

pub use crate::embedded_player_ffi::{
    create_video_child_hwnd, destroy_video_child_hwnd, get_parent_client_size,
    position_video_child_hwnd, probe_libmpv_library,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedRenderBackend {
    /// Zero-copy native hardware GPU (`vo=gpu`, D3D11/Vulkan/Metal/OpenGL).
    HardwareGpu,
    /// Adaptive RGBA buffer rendered inside Slint window (Android / fallback).
    Software,
}

impl EmbeddedRenderBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::HardwareGpu => "GPU",
            Self::Software => "SW",
        }
    }
}

pub struct EmbeddedOpenOptions<'a> {
    pub target: &'a str,
    pub media_title: Option<&'a str>,
    pub start_secs: Option<u64>,
    pub render_mode: PlayerRenderMode,
    /// Optional parent `HWND` (Windows) for embedding zero-copy `vo=gpu` child surface.
    pub parent_hwnd: isize,
    /// Optional child `HWND` pre-created on the UI thread (avoids cross-thread Win32 deadlock).
    pub precreated_child_hwnd: isize,
    pub volume_boost_max: u32,
    pub auth_header: Option<&'a str>,
}

unsafe extern "C" fn on_mpv_render_update(ctx: *mut c_void) {
    if !ctx.is_null() {
        let flag = &*(ctx as *const AtomicBool);
        flag.store(true, Ordering::Release);
    }
}

pub struct EmbeddedPlayerSession {
    api: LibMpvApi,
    handle: *mut MpvHandle,
    render_ctx: *mut MpvRenderContext,
    child_hwnd: isize,
    owns_child_hwnd: bool,
    backend: EmbeddedRenderBackend,
    dirty_flag: Box<AtomicBool>,
    pub af_state: AudioFilterState,
    pub vf_state: VideoFilterState,
}

unsafe impl Send for EmbeddedPlayerSession {}

impl EmbeddedPlayerSession {
    pub fn open(opts: EmbeddedOpenOptions<'_>) -> Result<Self, String> {
        let api = LibMpvApi::load()?;
        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err("Не удалось создать экземпляр libmpv".to_string());
        }

        let want_gpu = match opts.render_mode {
            PlayerRenderMode::HardwareGpu => true,
            PlayerRenderMode::Software => false,
            PlayerRenderMode::Auto => !cfg!(target_os = "android"),
        };

        let mut backend = if want_gpu {
            EmbeddedRenderBackend::HardwareGpu
        } else {
            EmbeddedRenderBackend::Software
        };

        let mut child_hwnd = 0;
        let mut owns_child_hwnd = false;
        if backend == EmbeddedRenderBackend::HardwareGpu {
            if opts.precreated_child_hwnd != 0 {
                child_hwnd = opts.precreated_child_hwnd;
                owns_child_hwnd = false;
            } else if opts.parent_hwnd != 0 {
                child_hwnd = create_video_child_hwnd(opts.parent_hwnd, 0, 44, 800, 450);
                owns_child_hwnd = child_hwnd != 0;
                if child_hwnd == 0 {
                    backend = EmbeddedRenderBackend::Software;
                }
            }
        }

        let mut session = Self {
            api,
            handle,
            render_ctx: ptr::null_mut(),
            child_hwnd,
            owns_child_hwnd,
            backend,
            dirty_flag: Box::new(AtomicBool::new(true)),
            af_state: AudioFilterState::default(),
            vf_state: VideoFilterState::default(),
        };

        session.apply_common_options(opts.media_title, opts.start_secs, opts.volume_boost_max);
        if let Some(auth) = opts.auth_header.map(str::trim).filter(|s| !s.is_empty()) {
            session.set_option("http-header-fields", &format!("Authorization: {auth}"));
        }

        if session.backend == EmbeddedRenderBackend::HardwareGpu {
            session.set_option("vo", "gpu");
            session.set_option("gpu-context", "auto");
            session.set_option("osd-level", "1");
            session.set_option("keepaspect", "yes");
            session.set_option("video-unscaled", "no");
            if session.child_hwnd != 0 {
                session.set_option("osc", "no");
                session.set_option("input-default-bindings", "no");
                session.set_option("input-vo-keyboard", "no");
                session.set_option("wid", &session.child_hwnd.to_string());
            } else {
                session.set_option("osc", "yes");
                session.set_option("input-default-bindings", "yes");
                session.set_option("input-vo-keyboard", "yes");
                session.set_option("title", opts.media_title.unwrap_or("AsrX MPV"));
                session.set_option("keep-open", "no");
                session.set_option("force-window", "yes");
            }
        } else {
            session.set_option("vo", "libmpv");
        }

        let init_rc = unsafe { (session.api.mpv_initialize)(session.handle) };
        if init_rc < 0 {
            return Err(format!(
                "Ошибка инициализации libmpv: {}",
                session.api.error_text(init_rc)
            ));
        }

        if session.backend == EmbeddedRenderBackend::Software {
            session.init_sw_render_context()?;
        }

        session.load_media(opts.target)?;
        Ok(session)
    }

    fn apply_common_options(
        &mut self,
        media_title: Option<&str>,
        start_secs: Option<u64>,
        volume_boost_max: u32,
    ) {
        self.set_option("hwdec", "auto-safe");
        self.set_option("terminal", "no");
        self.set_option("msg-level", "all=warn");
        self.set_option("keep-open", "no");
        self.set_option("cache", "yes");
        self.set_option("demuxer-max-bytes", "128MiB");
        self.set_option("demuxer-max-back-bytes", "64MiB");
        self.set_option("network-timeout", "20");
        self.set_option("sub-auto", "fuzzy");
        self.set_option("audio-file-auto", "fuzzy");
        self.set_option("audio-display", "no");
        self.set_option("cursor-autohide", "1500");
        self.set_option("cursor-autohide-fs-only", "no");
        self.set_option("volume-max", &volume_boost_max.clamp(100, 200).to_string());
        self.set_option("demuxer-lavf-o", "reconnect=1,reconnect_streamed=1,reconnect_delay_max=4");
        self.set_option("stream-lavf-o", "reconnect=1");
        if let Some(title) = media_title.filter(|t| !t.trim().is_empty()) {
            self.set_option("force-media-title", title);
        }
        if let Some(secs) = start_secs.filter(|s| *s >= 5) {
            self.set_option("start", &format!("+{secs}"));
        }
    }

    fn init_sw_render_context(&mut self) -> Result<(), String> {
        let sw_api = CString::new("sw").map_err(|e| e.to_string())?;
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_API_TYPE,
                data: sw_api.as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                param_type: 0,
                data: ptr::null_mut(),
            },
        ];
        let mut render_ctx: *mut MpvRenderContext = ptr::null_mut();
        let rc = unsafe {
            (self.api.mpv_render_context_create)(
                &mut render_ctx,
                self.handle,
                params.as_mut_ptr(),
            )
        };
        if rc < 0 || render_ctx.is_null() {
            return Err(format!(
                "Не удалось создать программный рендер libmpv: {}",
                self.api.error_text(rc)
            ));
        }
        self.render_ctx = render_ctx;
        if let Some(set_cb) = self.api.mpv_render_context_set_update_callback {
            let ptr = (&*self.dirty_flag as *const AtomicBool) as *mut c_void;
            unsafe { set_cb(self.render_ctx, Some(on_mpv_render_update), ptr) };
        }
        Ok(())
    }

    pub fn backend(&self) -> EmbeddedRenderBackend {
        self.backend
    }

    pub fn loaded_library(&self) -> &str {
        &self.api.loaded_from
    }

    pub fn child_hwnd(&self) -> isize {
        self.child_hwnd
    }

    /// Transfers ownership of the child `HWND` so the caller can destroy it on the UI thread.
    pub fn take_child_hwnd(&mut self) -> isize {
        let h = self.child_hwnd;
        self.child_hwnd = 0;
        h
    }

    pub fn update_gpu_viewport(&self, x: i32, y: i32, w: i32, h: i32, visible: bool) {
        if self.child_hwnd != 0 {
            position_video_child_hwnd(self.child_hwnd, x, y, w, h, visible);
        }
    }

    pub fn has_new_sw_frame(&self) -> bool {
        if self.render_ctx.is_null() {
            return false;
        }
        if !self.dirty_flag.swap(false, Ordering::AcqRel) {
            return false;
        }
        if let Some(update) = self.api.mpv_render_context_update {
            return unsafe { update(self.render_ctx) & MPV_RENDER_UPDATE_FRAME != 0 };
        }
        true
    }

    pub fn render_rgba(&mut self, width: u32, height: u32, out_rgba: &mut Vec<u8>) -> bool {
        if self.render_ctx.is_null() || width == 0 || height == 0 {
            return false;
        }
        let stride = (width as usize).saturating_mul(4);
        let needed = stride.saturating_mul(height as usize);
        if out_rgba.len() != needed {
            out_rgba.resize(needed, 0);
        }
        let mut size: [c_int; 2] = [width as c_int, height as c_int];
        let fmt = b"rgba\0";
        let mut stride_val: usize = stride;
        let mut params = [
            MpvRenderParam { param_type: MPV_RENDER_PARAM_SW_SIZE, data: size.as_mut_ptr() as *mut c_void },
            MpvRenderParam { param_type: MPV_RENDER_PARAM_SW_FORMAT, data: fmt.as_ptr() as *mut c_void },
            MpvRenderParam { param_type: MPV_RENDER_PARAM_SW_STRIDE, data: (&mut stride_val as *mut usize) as *mut c_void },
            MpvRenderParam { param_type: MPV_RENDER_PARAM_SW_POINTER, data: out_rgba.as_mut_ptr() as *mut c_void },
            MpvRenderParam { param_type: 0, data: ptr::null_mut() },
        ];
        unsafe { (self.api.mpv_render_context_render)(self.render_ctx, params.as_mut_ptr()) >= 0 }
    }

    pub fn load_media(&mut self, target: &str) -> Result<(), String> {
        self.command(&["loadfile", target, "replace"])
    }

    pub fn command(&mut self, args: &[&str]) -> Result<(), String> {
        let cargs: Vec<CString> = args
            .iter()
            .map(|a| CString::new(*a).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const std::ffi::c_char> = cargs.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(ptr::null());
        let rc = unsafe { (self.api.mpv_command)(self.handle, ptrs.as_ptr()) };
        if rc < 0 {
            Err(format!("mpv command error: {}", self.api.error_text(rc)))
        } else {
            Ok(())
        }
    }

    pub fn set_paused(&mut self, paused: bool) { self.set_property("pause", if paused { "yes" } else { "no" }); }
    pub fn is_paused(&self) -> bool { self.get_flag("pause").unwrap_or(false) }
    pub fn is_eof(&self) -> bool { self.get_flag("eof-reached").unwrap_or(false) }
    pub fn seek_abs(&mut self, secs: f64) { let _ = self.command(&["seek", &format!("{:.1}", secs.max(0.0)), "absolute"]); }
    pub fn seek_rel(&mut self, delta: f64) { let _ = self.command(&["seek", &format!("{delta:.1}"), "relative"]); }
    pub fn frame_step(&mut self) { let _ = self.command(&["frame-step"]); }
    pub fn frame_back_step(&mut self) { let _ = self.command(&["frame-back-step"]); }
    pub fn set_speed(&mut self, speed: f64) { self.set_property("speed", &format!("{:.2}", speed.clamp(0.25, 4.0))); }
    pub fn set_volume(&mut self, pct: f64) { self.set_property("volume", &format!("{:.0}", pct.clamp(0.0, 200.0))); }
    pub fn set_muted(&mut self, muted: bool) { self.set_property("mute", if muted { "yes" } else { "no" }); }
    pub fn set_audio_track(&mut self, id: i64) { self.set_property("aid", &if id <= 0 { "no".to_string() } else { id.to_string() }); }
    pub fn add_external_audio(&mut self, path: &str) { let _ = self.command(&["audio-add", path, "select"]); }
    pub fn set_audio_delay(&mut self, secs: f64) { self.set_property("audio-delay", &format!("{secs:.3}")); }
    pub fn set_audio_device(&mut self, name: &str) { self.set_property("audio-device", if name.is_empty() { "auto" } else { name }); }
    pub fn set_sub_track(&mut self, id: i64) { self.set_property("sid", &if id <= 0 { "no".to_string() } else { id.to_string() }); }
    pub fn set_secondary_sub(&mut self, id: i64) { self.set_property("secondary-sid", &if id <= 0 { "no".to_string() } else { id.to_string() }); }
    pub fn add_external_sub(&mut self, path: &str) { let _ = self.command(&["sub-add", path, "select"]); }
    pub fn set_sub_delay(&mut self, secs: f64) { self.set_property("sub-delay", &format!("{secs:.3}")); }
    pub fn set_sub_scale(&mut self, scale: f64) { self.set_property("sub-scale", &format!("{:.2}", scale.clamp(0.4, 3.0))); }
    pub fn set_sub_pos(&mut self, pos: i32) { self.set_property("sub-pos", &pos.clamp(0, 100).to_string()); }
    pub fn set_sub_box(&mut self, boxed: bool) {
        self.set_property("sub-border-style", if boxed { "opaque-box" } else { "outline-and-shadow" });
    }
    pub fn set_chapter(&mut self, index: i32) { self.set_property("chapter", &index.max(0).to_string()); }
    pub fn set_aspect_preset(&mut self, idx: i32) { self.set_property("video-aspect-override", aspect_preset_value(idx)); }
    pub fn set_zoom(&mut self, zoom: f64) { self.set_property("video-zoom", &format!("{:.2}", zoom.clamp(-1.0, 2.0))); }
    pub fn set_panscan(&mut self, val: f64) { self.set_property("panscan", &format!("{:.2}", val.clamp(0.0, 1.0))); }
    pub fn set_rotate(&mut self, deg: i32) { self.set_property("video-rotate", &(deg.rem_euclid(360)).to_string()); }
    pub fn set_eq_color(&mut self, prop: &str, val: i32) { self.set_property(prop, &val.clamp(-100, 100).to_string()); }
    pub fn set_deinterlace(&mut self, enabled: bool) { self.set_property("deinterlace", if enabled { "yes" } else { "no" }); }
    pub fn set_hwdec(&mut self, enabled: bool) { self.set_property("hwdec", if enabled { "auto-safe" } else { "no" }); }
    pub fn set_fullscreen(&mut self, on: bool) { self.set_property("fullscreen", if on { "yes" } else { "no" }); }
    pub fn set_ontop(&mut self, on: bool) { self.set_property("ontop", if on { "yes" } else { "no" }); }
    pub fn set_borderless(&mut self, on: bool) { self.set_property("border", if on { "no" } else { "yes" }); }
    pub fn screenshot_to_file(&mut self, path: &str) -> Result<(), String> { self.command(&["screenshot-to-file", path, "subtitles"]) }
    pub fn apply_audio_filters(&mut self) { let f = self.af_state.build_mpv_af(); self.set_property("af", &f); }
    pub fn apply_video_filters(&mut self) { let f = self.vf_state.build_mpv_vf(); self.set_property("vf", &f); }

    pub fn position_and_duration(&self) -> (f64, f64) {
        (self.get_double("time-pos").unwrap_or(0.0).max(0.0), self.get_double("duration").unwrap_or(0.0).max(0.0))
    }

    pub fn query_tracks(&self) -> Vec<PlayerTrackInfo> {
        self.get_string("track-list").map(|j| parse_track_list(&j)).unwrap_or_default()
    }

    pub fn query_chapters(&self) -> Vec<PlayerChapterInfo> {
        self.get_string("chapter-list").map(|j| parse_chapter_list(&j)).unwrap_or_default()
    }

    pub fn query_audio_devices(&self) -> Vec<PlayerAudioDevice> {
        self.get_string("audio-device-list").map(|j| parse_audio_devices(&j)).unwrap_or_default()
    }

    pub fn query_stats(&self) -> PlayerStatsSnapshot {
        let mut s = PlayerStatsSnapshot {
            video_codec: self.get_string("video-codec").unwrap_or_default(),
            audio_codec: self.get_string("audio-codec-name").unwrap_or_default(),
            width: self.get_int64("width").unwrap_or(0).max(0) as u32,
            height: self.get_int64("height").unwrap_or(0).max(0) as u32,
            fps: self.get_double("estimated-vf-fps").unwrap_or(0.0).max(0.0),
            video_bitrate_bps: self.get_double("video-bitrate").unwrap_or(0.0).max(0.0) as u64,
            audio_bitrate_bps: self.get_double("audio-bitrate").unwrap_or(0.0).max(0.0) as u64,
            audio_channels: self.get_string("audio-params/channels").unwrap_or_default(),
            audio_sample_rate: self.get_int64("audio-params/samplerate").unwrap_or(0).max(0) as u32,
            hwdec_current: self.get_string("hwdec-current").unwrap_or_default(),
            dropped_vo_frames: self.get_int64("frame-drop-count").unwrap_or(0).max(0) as u64,
            dropped_decoder_frames: self.get_int64("decoder-frame-drop-count").unwrap_or(0).max(0) as u64,
            cache_buffering_pct: self.get_int64("cache-buffering-state").unwrap_or(100).clamp(0, 100) as u32,
            paused_for_cache: self.get_flag("paused-for-cache").unwrap_or(false),
            ..Default::default()
        };
        if let Some(json) = self.get_string("demuxer-cache-state") {
            apply_demuxer_cache_json(&mut s, &json);
        }
        s
    }

    fn set_option(&mut self, key: &str, val: &str) {
        if let (Ok(k), Ok(v)) = (CString::new(key), CString::new(val)) {
            unsafe { (self.api.mpv_set_option_string)(self.handle, k.as_ptr(), v.as_ptr()) };
        }
    }

    fn set_property(&mut self, key: &str, val: &str) {
        if let (Ok(k), Ok(v)) = (CString::new(key), CString::new(val)) {
            unsafe { (self.api.mpv_set_property_string)(self.handle, k.as_ptr(), v.as_ptr()) };
        }
    }

    fn get_string(&self, key: &str) -> Option<String> {
        let k = CString::new(key).ok()?;
        let ptr = unsafe { (self.api.mpv_get_property_string)(self.handle, k.as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
        unsafe { (self.api.mpv_free)(ptr as *mut c_void) };
        Some(s)
    }

    fn get_double(&self, key: &str) -> Option<f64> {
        let k = CString::new(key).ok()?;
        let mut out: f64 = 0.0;
        let rc = unsafe { (self.api.mpv_get_property)(self.handle, k.as_ptr(), MPV_FORMAT_DOUBLE, (&mut out as *mut f64) as *mut c_void) };
        (rc >= 0).then_some(out)
    }

    fn get_int64(&self, key: &str) -> Option<i64> {
        let k = CString::new(key).ok()?;
        let mut out: i64 = 0;
        let rc = unsafe { (self.api.mpv_get_property)(self.handle, k.as_ptr(), MPV_FORMAT_INT64, (&mut out as *mut i64) as *mut c_void) };
        (rc >= 0).then_some(out)
    }

    fn get_flag(&self, key: &str) -> Option<bool> {
        let k = CString::new(key).ok()?;
        let mut out: c_int = 0;
        let rc = unsafe { (self.api.mpv_get_property)(self.handle, k.as_ptr(), MPV_FORMAT_FLAG, (&mut out as *mut c_int) as *mut c_void) };
        (rc >= 0).then_some(out != 0)
    }

    /// Drains pending libmpv events without blocking; returns `true` when the user closed
    /// the standalone window (OS `×`, `q`, Alt+F4) or libmpv requested shutdown.
    pub fn poll_shutdown_requested(&self) -> bool {
        if self.handle.is_null() {
            return true;
        }
        let Some(wait_ev) = self.api.mpv_wait_event else {
            return false;
        };
        let mut shutdown = false;
        for _ in 0..32 {
            let ev_ptr = unsafe { wait_ev(self.handle, 0.0) };
            if ev_ptr.is_null() {
                break;
            }
            let event_id = unsafe { (*ev_ptr).event_id };
            if event_id == crate::embedded_player_ffi::MPV_EVENT_NONE {
                break;
            }
            if event_id == crate::embedded_player_ffi::MPV_EVENT_SHUTDOWN {
                shutdown = true;
                break;
            }
        }
        shutdown
    }
}

impl Drop for EmbeddedPlayerSession {
    fn drop(&mut self) {
        if !self.render_ctx.is_null() {
            if let Some(set_cb) = self.api.mpv_render_context_set_update_callback {
                unsafe { set_cb(self.render_ctx, None, ptr::null_mut()) };
            }
            unsafe { (self.api.mpv_render_context_free)(self.render_ctx) };
            self.render_ctx = ptr::null_mut();
        }
        if !self.handle.is_null() {
            unsafe { (self.api.mpv_terminate_destroy)(self.handle) };
            self.handle = ptr::null_mut();
        }
        if self.owns_child_hwnd && self.child_hwnd != 0 {
            destroy_video_child_hwnd(self.child_hwnd);
            self.child_hwnd = 0;
        }
    }
}

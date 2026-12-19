//! Cross-platform embedded `libmpv` video player session using software RGBA rendering.
//!
//! Renders frames into an RGBA8 pixel buffer so Slint UI can display the video directly
//! inside its window with alpha-blended OSD controls across Windows, macOS, Linux, and Android.

use std::ffi::{c_int, c_void, CString};
use std::ptr;

use crate::embedded_player_ffi::{
    LibMpvApi, MpvHandle, MpvRenderContext, MpvRenderParam, MPV_FORMAT_DOUBLE, MPV_FORMAT_FLAG,
    MPV_RENDER_PARAM_API_TYPE, MPV_RENDER_PARAM_SW_FORMAT, MPV_RENDER_PARAM_SW_POINTER,
    MPV_RENDER_PARAM_SW_SIZE, MPV_RENDER_PARAM_SW_STRIDE,
};

pub use crate::embedded_player_ffi::probe_libmpv_library;

pub struct EmbeddedPlayerSession {
    api: LibMpvApi,
    handle: *mut MpvHandle,
    render_ctx: *mut MpvRenderContext,
}

unsafe impl Send for EmbeddedPlayerSession {}

impl EmbeddedPlayerSession {
    /// Creates and initializes a `libmpv` playback session targeting the given URL or local file.
    pub fn open(target: &str, media_title: Option<&str>, start_secs: Option<u64>) -> Result<Self, String> {
        let api = LibMpvApi::load()?;
        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err("Не удалось создать экземпляр libmpv".to_string());
        }

        let mut session = Self {
            api,
            handle,
            render_ctx: ptr::null_mut(),
        };

        session.set_option("vo", "libmpv");
        session.set_option("hwdec", "auto-safe");
        session.set_option("terminal", "no");
        session.set_option("msg-level", "all=warn");
        session.set_option("keep-open", "no");
        session.set_option("cache", "yes");
        session.set_option("demuxer-max-bytes", "64MiB");
        session.set_option("audio-display", "no");
        if let Some(title) = media_title.filter(|t| !t.trim().is_empty()) {
            session.set_option("force-media-title", title);
        }
        if let Some(secs) = start_secs.filter(|s| *s >= 5) {
            session.set_option("start", &format!("+{secs}"));
        }

        let init_rc = unsafe { (session.api.mpv_initialize)(session.handle) };
        if init_rc < 0 {
            return Err(format!(
                "Ошибка инициализации libmpv: {}",
                session.api.error_text(init_rc)
            ));
        }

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
            (session.api.mpv_render_context_create)(
                &mut render_ctx,
                session.handle,
                params.as_mut_ptr(),
            )
        };
        if rc < 0 || render_ctx.is_null() {
            return Err(format!(
                "Не удалось создать программный рендер libmpv: {}",
                session.api.error_text(rc)
            ));
        }
        session.render_ctx = render_ctx;

        session.load_media(target)?;
        Ok(session)
    }

    pub fn loaded_library(&self) -> &str {
        &self.api.loaded_from
    }

    pub fn load_media(&mut self, target: &str) -> Result<(), String> {
        let cmd = CString::new("loadfile").map_err(|e| e.to_string())?;
        let url = CString::new(target).map_err(|e| e.to_string())?;
        let replace = CString::new("replace").map_err(|e| e.to_string())?;
        let argv = [cmd.as_ptr(), url.as_ptr(), replace.as_ptr(), ptr::null()];
        let rc = unsafe { (self.api.mpv_command)(self.handle, argv.as_ptr()) };
        if rc < 0 {
            return Err(format!(
                "libmpv не смог открыть поток: {}",
                self.api.error_text(rc)
            ));
        }
        Ok(())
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
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr() as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_FORMAT,
                data: fmt.as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_STRIDE,
                data: (&mut stride_val as *mut usize) as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_POINTER,
                data: out_rgba.as_mut_ptr() as *mut c_void,
            },
            MpvRenderParam {
                param_type: 0,
                data: ptr::null_mut(),
            },
        ];
        let rc = unsafe { (self.api.mpv_render_context_render)(self.render_ctx, params.as_mut_ptr()) };
        rc >= 0
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.set_property("pause", if paused { "yes" } else { "no" });
    }

    pub fn is_paused(&self) -> bool {
        self.get_flag("pause").unwrap_or(false)
    }

    pub fn is_eof(&self) -> bool {
        self.get_flag("eof-reached").unwrap_or(false)
    }

    pub fn seek_abs(&mut self, secs: f64) {
        let clamped = secs.max(0.0);
        let s = format!("{clamped:.1}");
        if let (Ok(cmd), Ok(pos), Ok(mode)) = (
            CString::new("seek"),
            CString::new(s),
            CString::new("absolute"),
        ) {
            let argv = [cmd.as_ptr(), pos.as_ptr(), mode.as_ptr(), ptr::null()];
            unsafe {
                (self.api.mpv_command)(self.handle, argv.as_ptr());
            }
        }
    }

    pub fn seek_rel(&mut self, delta: f64) {
        let s = format!("{delta:.1}");
        if let (Ok(cmd), Ok(pos), Ok(mode)) = (
            CString::new("seek"),
            CString::new(s),
            CString::new("relative"),
        ) {
            let argv = [cmd.as_ptr(), pos.as_ptr(), mode.as_ptr(), ptr::null()];
            unsafe {
                (self.api.mpv_command)(self.handle, argv.as_ptr());
            }
        }
    }

    pub fn set_volume(&mut self, pct: f64) {
        let v = pct.clamp(0.0, 150.0);
        self.set_property("volume", &format!("{v:.0}"));
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.set_property("mute", if muted { "yes" } else { "no" });
    }

    pub fn position_and_duration(&self) -> (f64, f64) {
        let pos = self.get_double("time-pos").unwrap_or(0.0).max(0.0);
        let dur = self.get_double("duration").unwrap_or(0.0).max(0.0);
        (pos, dur)
    }

    fn set_option(&mut self, key: &str, val: &str) {
        if let (Ok(k), Ok(v)) = (CString::new(key), CString::new(val)) {
            unsafe {
                (self.api.mpv_set_option_string)(self.handle, k.as_ptr(), v.as_ptr());
            }
        }
    }

    fn set_property(&mut self, key: &str, val: &str) {
        if let (Ok(k), Ok(v)) = (CString::new(key), CString::new(val)) {
            unsafe {
                (self.api.mpv_set_property_string)(self.handle, k.as_ptr(), v.as_ptr());
            }
        }
    }

    fn get_double(&self, key: &str) -> Option<f64> {
        let k = CString::new(key).ok()?;
        let mut out: f64 = 0.0;
        let rc = unsafe {
            (self.api.mpv_get_property)(
                self.handle,
                k.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut out as *mut f64) as *mut c_void,
            )
        };
        if rc >= 0 {
            Some(out)
        } else {
            None
        }
    }

    fn get_flag(&self, key: &str) -> Option<bool> {
        let k = CString::new(key).ok()?;
        let mut out: c_int = 0;
        let rc = unsafe {
            (self.api.mpv_get_property)(
                self.handle,
                k.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut out as *mut c_int) as *mut c_void,
            )
        };
        if rc >= 0 {
            Some(out != 0)
        } else {
            None
        }
    }
}

impl Drop for EmbeddedPlayerSession {
    fn drop(&mut self) {
        if !self.render_ctx.is_null() {
            unsafe {
                (self.api.mpv_render_context_free)(self.render_ctx);
            }
            self.render_ctx = ptr::null_mut();
        }
        if !self.handle.is_null() {
            unsafe {
                (self.api.mpv_terminate_destroy)(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}

use std::path::PathBuf;
use std::sync::OnceLock;

static ANDROID_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

#[cfg(target_os = "android")]
mod jni_impl {
    use jni::objects::{GlobalRef, JByteArray, JObject, JString, JValue};
    use jni::JavaVM;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    struct AndroidContext {
        vm: JavaVM,
        activity: GlobalRef,
    }

    static ANDROID_CTX: Mutex<Option<Arc<AndroidContext>>> = Mutex::new(None);

    fn current_ctx() -> Option<Arc<AndroidContext>> {
        ANDROID_CTX.lock().ok().and_then(|g| g.clone())
    }

    pub fn init(
        vm_ptr: *mut std::ffi::c_void,
        activity_ptr: *mut std::ffi::c_void,
        internal_data_dir: Option<PathBuf>,
    ) {
        if let Some(dir) = internal_data_dir {
            let _ = super::ANDROID_DATA_DIR.set(dir);
        }
        if vm_ptr.is_null() || activity_ptr.is_null() {
            super::android_log_error("init_android_runtime: null JavaVM or Activity pointer");
            return;
        }
        let Ok(vm) = (unsafe { JavaVM::from_raw(vm_ptr as *mut jni::sys::JavaVM) }) else {
            super::android_log_error("init_android_runtime: JavaVM::from_raw failed");
            return;
        };
        let (activity_res, files_dir_opt) = {
            let mut env_opt = vm.attach_current_thread().ok();
            let res = match env_opt.as_ref() {
                Some(env) => {
                    let raw_activity =
                        unsafe { JObject::from_raw(activity_ptr as jni::sys::jobject) };
                    env.new_global_ref(&raw_activity)
                }
                None => {
                    super::android_log_error("init_android_runtime: attach_current_thread failed");
                    return;
                }
            };
            let files_dir = match (&res, env_opt.as_mut()) {
                (Ok(activity), Some(env)) if super::ANDROID_DATA_DIR.get().is_none() => {
                    query_files_dir(env, activity)
                }
                _ => None,
            };
            (res, files_dir)
        };
        match activity_res {
            Ok(activity) => {
                if let Some(files_dir) = files_dir_opt {
                    super::android_log_info(&format!(
                        "init_android_runtime: getFilesDir fallback -> {}",
                        files_dir.display()
                    ));
                    let _ = super::ANDROID_DATA_DIR.set(files_dir);
                }
                if let Ok(mut guard) = ANDROID_CTX.lock() {
                    *guard = Some(Arc::new(AndroidContext { vm, activity }));
                }
                super::android_log_info("init_android_runtime: JNI Activity bridge ready");
            }
            Err(err) => {
                super::android_log_error(&format!(
                    "init_android_runtime: new_global_ref failed: {err}"
                ));
            }
        }
    }

    fn query_files_dir(env: &mut jni::JNIEnv<'_>, activity: &GlobalRef) -> Option<PathBuf> {
        let file_obj = env
            .call_method(activity, "getFilesDir", "()Ljava/io/File;", &[])
            .ok()?
            .l()
            .ok()?;
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return None;
        }
        if file_obj.is_null() {
            return None;
        }
        let path_obj = env
            .call_method(&file_obj, "getAbsolutePath", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return None;
        }
        if path_obj.is_null() {
            return None;
        }
        let jstr = JString::from(path_obj);
        let path_str: String = env.get_string(&jstr).ok()?.into();
        let trimmed = path_str.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    }

    pub fn show_fatal_startup_error(title: &str, details: &str) -> bool {
        let Some(ctx) = current_ctx() else {
            return false;
        };
        let Ok(mut env) = ctx.vm.attach_current_thread() else {
            return false;
        };
        let Ok(j_title) = env.new_string(title) else {
            return false;
        };
        let Ok(j_details) = env.new_string(details) else {
            return false;
        };
        let res = env.call_method(
            &ctx.activity,
            "showFatalStartupError",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&j_title), JValue::Object(&j_details)],
        );
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return false;
        }
        res.is_ok()
    }

    pub fn open_video_intent(url: &str, title: &str) -> Result<(), String> {
        let ctx = current_ctx()
            .ok_or_else(|| "Android JNI context is not initialized".to_string())?;
        let mut env = ctx
            .vm
            .attach_current_thread()
            .map_err(|e| format!("Android JNI attach failed: {e}"))?;
        let j_url = env
            .new_string(url)
            .map_err(|e| format!("JNI new_string(url) failed: {e}"))?;
        let j_title = env
            .new_string(title)
            .map_err(|e| format!("JNI new_string(title) failed: {e}"))?;
        let res = env
            .call_method(
                &ctx.activity,
                "openVideoIntent",
                "(Ljava/lang/String;Ljava/lang/String;)Z",
                &[JValue::Object(&j_url), JValue::Object(&j_title)],
            )
            .and_then(|v| v.z());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        match res {
            Ok(true) => Ok(()),
            Ok(false) => Err("Не найден установленный Android-видеоплеер (Vimu / MX / VLC / Nova)".to_string()),
            Err(e) => Err(format!("Android video Intent error: {e}")),
        }
    }

    pub fn open_browser_url(url: &str) -> Result<(), String> {
        let ctx = current_ctx()
            .ok_or_else(|| "Android JNI context is not initialized".to_string())?;
        let mut env = ctx
            .vm
            .attach_current_thread()
            .map_err(|e| format!("Android JNI attach failed: {e}"))?;
        let j_url = env
            .new_string(url)
            .map_err(|e| format!("JNI new_string(url) failed: {e}"))?;
        let res = env
            .call_method(
                &ctx.activity,
                "openBrowserUrl",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&j_url)],
            )
            .and_then(|v| v.z());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        match res {
            Ok(true) => Ok(()),
            Ok(false) => Err("Android browser Intent failed".to_string()),
            Err(e) => Err(format!("Android browser Intent error: {e}")),
        }
    }

    pub fn open_in_app_url(url: &str, title: &str) -> Result<(), String> {
        let ctx = current_ctx()
            .ok_or_else(|| "Android JNI context is not initialized".to_string())?;
        let mut env = ctx.vm.attach_current_thread()
            .map_err(|e| format!("Android JNI attach failed: {e}"))?;
        let j_url = env.new_string(url).map_err(|e| format!("JNI new_string failed: {e}"))?;
        let j_title = env.new_string(title).map_err(|e| format!("JNI new_string failed: {e}"))?;
        let res = env.call_method(
            &ctx.activity, "openInAppUrl", "(Ljava/lang/String;Ljava/lang/String;)Z",
            &[JValue::Object(&j_url), JValue::Object(&j_title)],
        ).and_then(|v| v.z());
        if env.exception_check().unwrap_or(false) { let _ = env.exception_clear(); }
        match res {
            Ok(true) => Ok(()),
            Ok(false) => Err("Не удалось открыть встроенный просмотрщик Android".to_string()),
            Err(e) => Err(format!("Android WebViewActivity JNI error: {e}")),
        }
    }

    pub fn install_apk_from_path(apk_path: &str) -> Result<(), String> {
        let ctx = current_ctx()
            .ok_or_else(|| "Android JNI context is not initialized".to_string())?;
        let mut env = ctx.vm.attach_current_thread()
            .map_err(|e| format!("Android JNI attach failed: {e}"))?;
        let j_path = env.new_string(apk_path).map_err(|e| format!("JNI new_string failed: {e}"))?;
        let res = env.call_method(
            &ctx.activity, "installApkFromPath", "(Ljava/lang/String;)Z",
            &[JValue::Object(&j_path)],
        ).and_then(|v| v.z());
        if env.exception_check().unwrap_or(false) { let _ = env.exception_clear(); }
        match res {
            Ok(true) => Ok(()),
            Ok(false) => Err("Не удалось запустить установщик APK (проверьте разрешение на установку из этого источника).".to_string()),
            Err(e) => Err(format!("Android APK installer JNI error: {e}")),
        }
    }

    pub fn set_foreground_service(active: bool, reason: &str) -> bool {
        let Some(ctx) = current_ctx() else {
            return false;
        };
        let Ok(mut env) = ctx.vm.attach_current_thread() else {
            return false;
        };
        let Ok(j_reason) = env.new_string(reason) else {
            return false;
        };
        let res = env
            .call_method(
                &ctx.activity,
                "setForegroundService",
                "(ZLjava/lang/String;)Z",
                &[JValue::Bool(u8::from(active)), JValue::Object(&j_reason)],
            )
            .and_then(|v| v.z());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        res.unwrap_or(false)
    }

    pub fn get_clipboard_text() -> Option<String> {
        let ctx = current_ctx()?;
        let mut env = ctx.vm.attach_current_thread().ok()?;
        let obj = env
            .call_method(&ctx.activity, "getClipboardText", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return None;
        }
        if obj.is_null() {
            return None;
        }
        let jstr = JString::from(obj);
        let text: String = env.get_string(&jstr).ok()?.into();
        if text.is_empty() { None } else { Some(text) }
    }

    pub fn set_clipboard_text(text: &str) -> Result<(), String> {
        let ctx = current_ctx()
            .ok_or_else(|| "Android JNI context is not initialized".to_string())?;
        let mut env = ctx
            .vm
            .attach_current_thread()
            .map_err(|e| format!("Android JNI attach failed: {e}"))?;
        let j_text = env
            .new_string(text)
            .map_err(|e| format!("JNI new_string failed: {e}"))?;
        let res = env
            .call_method(
                &ctx.activity,
                "setClipboardText",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&j_text)],
            )
            .and_then(|v| v.z());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        match res {
            Ok(true) => Ok(()),
            Ok(false) => Err("Android ClipboardManager write failed".to_string()),
            Err(e) => Err(format!("Android clipboard JNI error: {e}")),
        }
    }

    pub fn keystore_protect(data: &[u8]) -> Result<Vec<u8>, String> {
        call_byte_array_method("protectSecret", data)
    }

    pub fn keystore_unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        call_byte_array_method("unprotectSecret", data)
    }

    fn call_byte_array_method(method: &str, data: &[u8]) -> Result<Vec<u8>, String> {
        let ctx = current_ctx()
            .ok_or_else(|| "Android JNI context is not initialized".to_string())?;
        let mut env = ctx
            .vm
            .attach_current_thread()
            .map_err(|e| format!("Android JNI attach failed: {e}"))?;
        let j_in = env
            .byte_array_from_slice(data)
            .map_err(|e| format!("JNI byte_array_from_slice failed: {e}"))?;
        let res = env
            .call_method(&ctx.activity, method, "([B)[B", &[JValue::Object(&j_in)])
            .and_then(|v| v.l());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        let out_obj = res.map_err(|e| format!("Android Keystore {method} JNI failed: {e}"))?;
        if out_obj.is_null() {
            return Err(format!("Android Keystore {method} returned null"));
        }
        let j_arr = JByteArray::from(out_obj);
        env.convert_byte_array(&j_arr)
            .map_err(|e| format!("JNI convert_byte_array failed: {e}"))
    }
}

/// Initializes the Android JNI runtime bridge from `slint::android::AndroidApp` pointers.
pub fn init_android_runtime(
    vm_ptr: *mut std::ffi::c_void,
    activity_ptr: *mut std::ffi::c_void,
    internal_data_dir: Option<PathBuf>,
) {
    #[cfg(target_os = "android")]
    jni_impl::init(vm_ptr, activity_ptr, internal_data_dir);
    #[cfg(not(target_os = "android"))]
    {
        let _ = (vm_ptr, activity_ptr);
        if let Some(dir) = internal_data_dir {
            let _ = ANDROID_DATA_DIR.set(dir);
        }
    }
}

pub fn android_internal_data_dir() -> Option<PathBuf> {
    ANDROID_DATA_DIR.get().cloned()
}

#[cfg(target_os = "android")]
pub fn open_video_intent(url: &str, title: &str) -> Result<(), String> {
    jni_impl::open_video_intent(url, title)
}

#[cfg(target_os = "android")]
pub fn open_browser_url(url: &str) -> Result<(), String> {
    jni_impl::open_browser_url(url)
}

#[cfg(target_os = "android")]
pub fn set_foreground_service_jni(active: bool, reason: &str) -> bool {
    jni_impl::set_foreground_service(active, reason)
}

#[cfg(target_os = "android")]
pub fn get_clipboard_text_jni() -> Option<String> {
    jni_impl::get_clipboard_text()
}

#[cfg(target_os = "android")]
pub fn set_clipboard_text_jni(text: &str) -> Result<(), String> {
    jni_impl::set_clipboard_text(text)
}

#[cfg(target_os = "android")]
pub fn android_keystore_protect(data: &[u8]) -> Result<Vec<u8>, String> {
    jni_impl::keystore_protect(data)
}

#[cfg(target_os = "android")]
pub fn android_keystore_unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    jni_impl::keystore_unprotect(data)
}

pub fn open_in_app_url(url: &str, title: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        jni_impl::open_in_app_url(url, title)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (url, title);
        Err("Android WebViewActivity is only supported on Android".to_string())
    }
}

pub fn install_apk_from_path(apk_path: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        jni_impl::install_apk_from_path(apk_path)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = apk_path;
        Err("APK installation is only supported on Android".to_string())
    }
}

/// Displays a dedicated Android diagnostic screen when startup fails before the Slint window opens.
pub fn show_android_startup_error(title: &str, details: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::show_fatal_startup_error(title, details)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (title, details);
        false
    }
}

#[cfg(target_os = "android")]
mod logcat {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int};

    const ANDROID_LOG_INFO: c_int = 4;
    const ANDROID_LOG_WARN: c_int = 5;
    const ANDROID_LOG_ERROR: c_int = 6;

    #[link(name = "log")]
    extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    fn write_log(prio: c_int, msg: &str) {
        let tag = CString::new("AsrX").unwrap_or_default();
        let sanitized = msg.replace('\0', " ");
        for chunk in sanitized.as_bytes().chunks(3500) {
            let line = String::from_utf8_lossy(chunk);
            if let Ok(c_msg) = CString::new(line.as_ref()) {
                unsafe {
                    __android_log_write(prio, tag.as_ptr(), c_msg.as_ptr());
                }
            }
        }
    }

    pub fn info(msg: &str) {
        write_log(ANDROID_LOG_INFO, msg);
    }

    pub fn warn(msg: &str) {
        write_log(ANDROID_LOG_WARN, msg);
    }

    pub fn error(msg: &str) {
        write_log(ANDROID_LOG_ERROR, msg);
    }
}

pub fn android_log_info(message: &str) {
    #[cfg(target_os = "android")]
    logcat::info(message);
    #[cfg(not(target_os = "android"))]
    let _ = message;
}

pub fn android_log_warn(message: &str) {
    #[cfg(target_os = "android")]
    logcat::warn(message);
    #[cfg(not(target_os = "android"))]
    let _ = message;
}

pub fn android_log_error(message: &str) {
    #[cfg(target_os = "android")]
    logcat::error(message);
    #[cfg(not(target_os = "android"))]
    let _ = message;
}

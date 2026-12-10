use std::path::PathBuf;
use std::sync::OnceLock;

static ANDROID_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

#[cfg(target_os = "android")]
mod jni_impl {
    use jni::objects::{GlobalRef, JByteArray, JObject, JString, JValue};
    use jni::JavaVM;
    use std::path::PathBuf;
    use std::sync::OnceLock;

    struct AndroidContext {
        vm: JavaVM,
        activity: GlobalRef,
    }

    static ANDROID_CTX: OnceLock<AndroidContext> = OnceLock::new();

    pub fn init(
        vm_ptr: *mut std::ffi::c_void,
        activity_ptr: *mut std::ffi::c_void,
        internal_data_dir: Option<PathBuf>,
    ) {
        if let Some(dir) = internal_data_dir {
            let _ = super::ANDROID_DATA_DIR.set(dir);
        }
        if vm_ptr.is_null() || activity_ptr.is_null() {
            return;
        }
        let Ok(vm) = (unsafe { JavaVM::from_raw(vm_ptr as *mut jni::sys::JavaVM) }) else {
            return;
        };
        let activity_res = {
            let Ok(env) = vm.attach_current_thread() else {
                return;
            };
            let raw_activity = unsafe { JObject::from_raw(activity_ptr as jni::sys::jobject) };
            env.new_global_ref(&raw_activity)
        };
        if let Ok(activity) = activity_res {
            let _ = ANDROID_CTX.set(AndroidContext { vm, activity });
        }
    }

    pub fn open_video_intent(url: &str, title: &str) -> Result<(), String> {
        let ctx = ANDROID_CTX
            .get()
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
        let ctx = ANDROID_CTX
            .get()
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

    pub fn set_foreground_service(active: bool, reason: &str) -> bool {
        let Some(ctx) = ANDROID_CTX.get() else {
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
        let ctx = ANDROID_CTX.get()?;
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
        let ctx = ANDROID_CTX
            .get()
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
        let ctx = ANDROID_CTX
            .get()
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

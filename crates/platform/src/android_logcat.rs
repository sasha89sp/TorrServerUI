#[cfg(target_os = "android")]
mod logcat {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int};

    #[link(name = "log")]
    extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    pub fn write(prio: c_int, msg: &str) {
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
}

pub fn android_log_info(message: &str) {
    #[cfg(target_os = "android")]
    logcat::write(4, message);
    #[cfg(not(target_os = "android"))]
    let _ = message;
}

pub fn android_log_warn(message: &str) {
    #[cfg(target_os = "android")]
    logcat::write(5, message);
    #[cfg(not(target_os = "android"))]
    let _ = message;
}

pub fn android_log_error(message: &str) {
    #[cfg(target_os = "android")]
    logcat::write(6, message);
    #[cfg(not(target_os = "android"))]
    let _ = message;
}

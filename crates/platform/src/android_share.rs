#[cfg(target_os = "android")]
use jni::objects::JValue;

/// Opens the native OS share chooser on Android (`Intent.ACTION_SEND`), returning `false` on desktop
/// or if the Android Activity bridge is unavailable so the UI can fall back to `ShareModal`.
pub fn try_native_share(title: &str, text: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        let title_owned = title.to_string();
        let text_owned = text.to_string();
        crate::android_bridge::with_android_activity(|env, activity| {
            let j_title = env.new_string(&title_owned).ok()?;
            let j_text = env.new_string(&text_owned).ok()?;
            let ok = env
                .call_method(
                    activity,
                    "shareText",
                    "(Ljava/lang/String;Ljava/lang/String;)Z",
                    &[JValue::Object(&j_title), JValue::Object(&j_text)],
                )
                .and_then(|v| v.z())
                .unwrap_or(false);
            Some(ok)
        })
        .unwrap_or(false)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (title, text);
        false
    }
}

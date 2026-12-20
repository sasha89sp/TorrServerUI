#[cfg(target_os = "android")]
use jni::objects::JValue;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tracks whether the built-in AndroidX Media3 (ExoPlayer) Activity should be used by default
/// when launching video/audio playback on Android.
static PREFER_BUILTIN_ANDROID_PLAYER: AtomicBool = AtomicBool::new(true);

pub fn set_prefer_builtin_android_player(enabled: bool) {
    PREFER_BUILTIN_ANDROID_PLAYER.store(enabled, Ordering::Relaxed);
}

pub fn prefer_builtin_android_player() -> bool {
    PREFER_BUILTIN_ANDROID_PLAYER.load(Ordering::Relaxed)
}

/// Launches the built-in AndroidX Media3 (ExoPlayer) fullscreen video/audio player Activity.
/// Falls back to external `ACTION_VIEW` video intent chooser if `ExoPlayerActivity` fails.
pub fn open_builtin_video_player(url: &str, title: &str, start_secs: u64) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let url_owned = url.to_string();
        let title_owned = title.to_string();
        let start_ms_secs = start_secs as i64;
        let launched = crate::android_bridge::with_android_activity(|env, activity| {
            let j_url = env.new_string(&url_owned).ok()?;
            let j_title = env.new_string(&title_owned).ok()?;
            let ok = env
                .call_method(
                    activity,
                    "openBuiltinVideoPlayer",
                    "(Ljava/lang/String;Ljava/lang/String;J)Z",
                    &[
                        JValue::Object(&j_url),
                        JValue::Object(&j_title),
                        JValue::Long(start_ms_secs),
                    ],
                )
                .and_then(|v| v.z())
                .unwrap_or(false);
            Some(ok)
        })
        .unwrap_or(false);

        if launched {
            return Ok(());
        }
        crate::android_bridge::open_video_intent(url, title)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (url, title, start_secs);
        Err("Встроенный ExoPlayer (Media3) доступен только на Android".to_string())
    }
}

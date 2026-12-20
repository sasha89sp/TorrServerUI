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
    open_builtin_video_player_tracked(url, title, start_secs).map(|_| ())
}

/// Launches the built-in AndroidX Media3 (ExoPlayer) Activity and returns `Ok(true)` if
/// built-in ExoPlayer started (enabling position tracking) or `Ok(false)` on external fallback.
pub fn open_builtin_video_player_tracked(
    url: &str,
    title: &str,
    start_secs: u64,
) -> Result<bool, String> {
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
            let is_builtin = poll_builtin_video_status(url)
                .map(|(active, _)| active)
                .unwrap_or(false);
            return Ok(is_builtin);
        }
        crate::android_bridge::open_video_intent(url, title)?;
        Ok(false)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (url, title, start_secs);
        Err("Встроенный ExoPlayer (Media3) доступен только на Android".to_string())
    }
}

/// Polls `(active, Option<(position_secs, duration_secs)>)` from `ExoPlayerActivity` via JNI.
pub fn poll_builtin_video_status(expected_url: &str) -> Option<(bool, Option<(u64, u64)>)> {
    #[cfg(target_os = "android")]
    {
        let line = crate::android_bridge::with_android_activity(|env, activity| {
            let obj = env
                .call_method(activity, "videoGetStatus", "()Ljava/lang/String;", &[])
                .and_then(|v| v.l())
                .ok()?;
            if obj.is_null() {
                return None;
            }
            let jstr = jni::objects::JString::from(obj);
            env.get_string(&jstr)
                .ok()
                .map(|s| s.to_string_lossy().into_owned())
        })?;
        parse_builtin_status_line(&line, expected_url)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = expected_url;
        None
    }
}

#[cfg(any(target_os = "android", test))]
fn parse_builtin_status_line(line: &str, expected_url: &str) -> Option<(bool, Option<(u64, u64)>)> {
    let mut parts = line.splitn(4, '|');
    let active = parts.next()?.trim() == "1";
    let pos_ms = parts.next()?.trim().parse::<u64>().ok()?;
    let dur_ms = parts.next()?.trim().parse::<u64>().ok()?;
    let stream_url = parts.next()?.trim();
    if stream_url.is_empty() || stream_url != expected_url.trim() {
        return Some((false, None));
    }
    let pos_secs = pos_ms / 1000;
    let dur_secs = dur_ms / 1000;
    let sample = if pos_secs > 0 || dur_secs > 0 {
        Some((pos_secs, dur_secs))
    } else {
        None
    };
    Some((active, sample))
}

#[cfg(test)]
mod tests {
    use super::parse_builtin_status_line;

    #[test]
    fn parses_active_and_latched_exoplayer_status() {
        let u = "http://127.0.0.1:8090/stream/ep.mkv?link=abc&index=1&play";
        let line = format!("1|125400|2700000|{u}");
        assert_eq!(parse_builtin_status_line(&line, u), Some((true, Some((125, 2700)))));
        let closed = format!("0|980000|2700000|{u}");
        assert_eq!(parse_builtin_status_line(&closed, u), Some((false, Some((980, 2700)))));
        assert_eq!(
            parse_builtin_status_line("1|50000|100000|http://other", u),
            Some((false, None))
        );
    }
}

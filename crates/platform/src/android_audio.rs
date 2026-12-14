#[cfg(target_os = "android")]
use jni::objects::{JString, JValue};

use crate::audio_player::{AudioPlaybackState, AudioSnapshot};

#[cfg(target_os = "android")]
pub fn android_music_play(url_or_path: &str, volume: f32) -> Result<(), String> {
    let target = url_or_path.to_string();
    let vol = volume.clamp(0.0, 1.0);
    let ok = crate::android_bridge::with_android_activity(move |env, activity| {
        let j_url = env.new_string(&target).ok()?;
        let res = env
            .call_method(
                activity,
                "musicPlayUrl",
                "(Ljava/lang/String;F)Z",
                &[JValue::Object(&j_url), JValue::Float(vol)],
            )
            .ok()?
            .z()
            .ok()?;
        Some(res)
    })
    .unwrap_or(false);
    if ok {
        Ok(())
    } else {
        Err("Не удалось запустить Android MediaPlayer".to_string())
    }
}

#[cfg(target_os = "android")]
pub fn android_music_pause() {
    let _ = crate::android_bridge::with_android_activity(|env, activity| {
        let _ = env.call_method(activity, "musicPause", "()V", &[]);
        Some(())
    });
}

#[cfg(target_os = "android")]
pub fn android_music_resume() {
    let _ = crate::android_bridge::with_android_activity(|env, activity| {
        let _ = env.call_method(activity, "musicResume", "()V", &[]);
        Some(())
    });
}

#[cfg(target_os = "android")]
pub fn android_music_stop() {
    let _ = crate::android_bridge::with_android_activity(|env, activity| {
        let _ = env.call_method(activity, "musicStop", "()V", &[]);
        Some(())
    });
}

#[cfg(target_os = "android")]
pub fn android_music_set_volume(volume: f32) {
    let vol = volume.clamp(0.0, 1.0);
    let _ = crate::android_bridge::with_android_activity(move |env, activity| {
        let _ = env.call_method(activity, "musicSetVolume", "(F)V", &[JValue::Float(vol)]);
        Some(())
    });
}

#[cfg(target_os = "android")]
pub fn android_music_seek(position_ms: u64) {
    let pos = position_ms.min(i64::MAX as u64) as i64;
    let _ = crate::android_bridge::with_android_activity(move |env, activity| {
        let _ = env.call_method(activity, "musicSeek", "(J)V", &[JValue::Long(pos)]);
        Some(())
    });
}

#[cfg(target_os = "android")]
pub fn android_music_snapshot() -> AudioSnapshot {
    let raw = crate::android_bridge::with_android_activity(|env, activity| {
        let obj = env
            .call_method(activity, "musicGetStatus", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        if obj.is_null() {
            return None;
        }
        let jstr = JString::from(obj);
        let text: String = env.get_string(&jstr).ok()?.into();
        Some(text)
    })
    .unwrap_or_else(|| "0|0|0|".to_string());

    let mut parts = raw.splitn(4, '|');
    let code = parts.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
    let pos_ms = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let dur_ms = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let err = parts.next().unwrap_or("").trim().to_string();
    let state = AudioPlaybackState::from_code(code);
    AudioSnapshot {
        state,
        position_ms: pos_ms,
        duration_ms: dur_ms,
        error: if err.is_empty() { None } else { Some(err) },
    }
}

#[cfg(target_os = "android")]
pub fn android_music_set_metadata(title: &str, artist: &str, duration_ms: u64) {
    let t = title.to_string();
    let a = artist.to_string();
    let dur = duration_ms.min(i64::MAX as u64) as i64;
    let _ = crate::android_bridge::with_android_activity(move |env, activity| {
        let j_t = env.new_string(&t).ok()?;
        let j_a = env.new_string(&a).ok()?;
        let _ = env.call_method(
            activity,
            "musicSetMetadata",
            "(Ljava/lang/String;Ljava/lang/String;J)V",
            &[JValue::Object(&j_t), JValue::Object(&j_a), JValue::Long(dur)],
        );
        Some(())
    });
}

#[cfg(target_os = "android")]
pub fn android_music_poll_action() -> Option<String> {
    crate::android_bridge::with_android_activity(|env, activity| {
        let obj = env
            .call_method(activity, "musicPollAction", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        if obj.is_null() {
            return None;
        }
        let jstr = JString::from(obj);
        let text: String = env.get_string(&jstr).ok()?.into();
        if text.trim().is_empty() {
            None
        } else {
            Some(text)
        }
    })
}


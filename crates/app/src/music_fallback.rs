//! Strict same-track multi-provider fallback chain for explicit user clicks
//! (Top Chart / Search / Library). Never jumps to an unrelated Wave track.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use torrserver_core::{
    clean_music_search_query, music_track_match_score, strip_track_noise, ActivityStatus,
    MusicSearchFormat, MusicTrack,
};
use torrserver_infra::{search_direct_music_tracks_with_settings, trace_step};

use crate::viewmodel::AppController;
use crate::vpn_failover::ensure_music_vpn_or_tor_proxy;

#[derive(Default)]
struct FallbackAttemptState {
    track_key: String,
    tried_providers: HashSet<String>,
    tried_urls: HashSet<String>,
}

fn attempt_state() -> &'static Mutex<FallbackAttemptState> {
    static STATE: OnceLock<Mutex<FallbackAttemptState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(FallbackAttemptState::default()))
}

fn track_attempt_key(track: &MusicTrack) -> String {
    format!(
        "{}|{}",
        track.artist.trim().to_lowercase(),
        track.title.trim().to_lowercase()
    )
}

/// Resets tried-provider tracking when the user explicitly selects a track.
pub(crate) fn reset_fallback_attempts(track: &MusicTrack) {
    if let Ok(mut st) = attempt_state().lock() {
        st.track_key = track_attempt_key(track);
        st.tried_providers.clear();
        st.tried_urls.clear();
        if !track.source_provider.trim().is_empty() {
            st.tried_providers.insert(track.source_provider.trim().to_lowercase());
        }
        if !track.stream_url.trim().is_empty() {
            st.tried_urls.insert(track.stream_url.trim().to_string());
        }
    }
}

fn short_provider_reason(raw: &str) -> String {
    let s = raw.trim();
    let low = s.to_ascii_lowercase();
    if low.contains("timed out") || low.contains("timeout") {
        return "таймаут".to_string();
    }
    if low.contains("error sending request") || low.contains("dns") || low.contains("connect") {
        return "нет связи".to_string();
    }
    if let Some(idx) = s.find("http") {
        let head = s[..idx].trim().trim_end_matches(':').trim_end_matches('(').trim();
        if !head.is_empty() {
            return head.chars().take(48).collect();
        }
    }
    let clean: String = s.chars().take(48).collect();
    if s.chars().count() > 48 { format!("{clean}…") } else { clean }
}

/// Formats a concise localized error listing checked providers without dumping raw URLs.
pub(crate) fn format_provider_error_summary(
    artist: &str,
    title: &str,
    failed: &[(&'static str, String)],
    extra_reason: Option<&str>,
) -> String {
    let mut parts: Vec<String> = failed
        .iter()
        .take(5)
        .map(|(p, r)| format!("{p}: {}", short_provider_reason(r)))
        .collect();
    if let Some(ex) = extra_reason.filter(|s| !s.trim().is_empty()) {
        parts.insert(0, short_provider_reason(ex));
    }
    let detail = if parts.is_empty() {
        "поток не найден".to_string()
    } else {
        parts.join(", ")
    };
    format!("Не найден «{artist} — {title}» ({detail})")
}

/// Searches all enabled providers for an exact same-track alternative (score > 0),
/// skipping already-failed providers and stream URLs.
pub(crate) async fn find_same_track_alternative(
    ctrl: &Arc<AppController>,
    failed_track: &MusicTrack,
    reason: &str,
) -> Result<MusicTrack, String> {
    let key = track_attempt_key(failed_track);
    let (tried_provs, tried_urls) = {
        let mut st = attempt_state().lock().unwrap_or_else(|e| e.into_inner());
        if st.track_key != key {
            st.track_key = key;
            st.tried_providers.clear();
            st.tried_urls.clear();
        }
        if !failed_track.source_provider.trim().is_empty() {
            st.tried_providers.insert(failed_track.source_provider.trim().to_lowercase());
        }
        if !failed_track.stream_url.trim().is_empty() {
            st.tried_urls.insert(failed_track.stream_url.trim().to_string());
        }
        if st.tried_providers.len() >= 8 {
            return Err(format_provider_error_summary(
                &failed_track.artist,
                &failed_track.title,
                &[],
                Some(reason),
            ));
        }
        (st.tried_providers.clone(), st.tried_urls.clone())
    };

    let music_cfg = ctrl.settings.lock().map(|s| s.music.clone()).unwrap_or_default();
    let proxy = ensure_music_vpn_or_tor_proxy(ctrl).await;
    let ytdlp = ctrl.music.active_ytdlp_path(music_cfg.ytdlp_enabled);
    let primary_q = clean_music_search_query(&failed_track.artist, &failed_track.title);
    let alt_q = format!(
        "{} {}",
        strip_track_noise(&failed_track.title),
        strip_track_noise(&failed_track.artist)
    )
    .trim()
    .to_string();
    let mut queries = vec![primary_q.clone()];
    if !alt_q.is_empty() && alt_q.to_lowercase() != primary_q.to_lowercase() {
        queries.push(alt_q);
    }

    trace_step(
        "Музыка",
        ActivityStatus::Retry,
        format!("Резервный поиск «{} — {}»", failed_track.artist, failed_track.title),
        &failed_track.source_provider,
        reason,
    );
    ctrl.logger.info(format!(
        "Music fallback start: «{} — {}» (failed_provider={}, reason={reason}, proxy={}, ytdlp={})",
        failed_track.artist,
        failed_track.title,
        failed_track.source_provider,
        proxy.as_deref().unwrap_or("none"),
        ytdlp.is_some()
    ));

    let mut last_failed: Vec<(&'static str, String)> = Vec::new();
    let mut best: Option<MusicTrack> = None;

    for query in queries {
        let outcome = search_direct_music_tracks_with_settings(
            &query,
            MusicSearchFormat::Any,
            proxy.as_deref(),
            ytdlp.as_deref(),
            16,
            &music_cfg.providers,
        )
        .await;
        let ok_notes = outcome.provider_notes.join(", ");
        let err_notes = outcome
            .failed_providers
            .iter()
            .map(|(p, r)| format!("{p}={}", short_provider_reason(r)))
            .collect::<Vec<_>>()
            .join(", ");
        ctrl.logger.info(format!(
            "Music fallback query «{query}»: total={}, ok=[{ok_notes}], failed=[{err_notes}]",
            outcome.tracks.len()
        ));
        last_failed = outcome.failed_providers;

        let candidate = outcome
            .tracks
            .into_iter()
            .filter(|t| {
                let prov_low = t.source_provider.trim().to_lowercase();
                let same_url = !t.stream_url.trim().is_empty() && tried_urls.contains(t.stream_url.trim());
                !same_url && (prov_low.is_empty() || !tried_provs.contains(&prov_low))
            })
            .filter_map(|t| {
                let score = music_track_match_score(
                    &t.title,
                    &t.artist,
                    &t.file_name,
                    &failed_track.title,
                    &failed_track.artist,
                );
                (score > 0).then_some((score + music_cfg.providers.priority_bonus(&t.source_provider), t))
            })
            .max_by_key(|(s, _)| *s)
            .map(|(_, t)| t);

        if candidate.is_some() {
            best = candidate;
            break;
        }
    }

    if let Some(mut alt) = best {
        if alt.cover_url.is_empty() && !failed_track.cover_url.is_empty() {
            alt.cover_url = failed_track.cover_url.clone();
        }
        if let Ok(mut st) = attempt_state().lock() {
            if !alt.source_provider.trim().is_empty() {
                st.tried_providers.insert(alt.source_provider.trim().to_lowercase());
            }
            if !alt.stream_url.trim().is_empty() {
                st.tried_urls.insert(alt.stream_url.trim().to_string());
            }
        }
        ctrl.logger.info(format!(
            "Music fallback match: «{} — {}» via {}",
            alt.artist, alt.title, alt.source_provider
        ));
        trace_step("Музыка", ActivityStatus::Success, format!("Найден резервный источник: {}", alt.source_provider), &alt.source_provider, "");
        alt.reason_label = format!("Резерв • {}", alt.source_provider);
        Ok(alt)
    } else {
        let summary = format_provider_error_summary(
            &failed_track.artist,
            &failed_track.title,
            &last_failed,
            Some(reason),
        );
        trace_step("Музыка", ActivityStatus::Error, "Все резервные источники перебраны", "Fallback", &summary);
        ctrl.logger.warn(format!("Music fallback exhausted: {summary}"));
        Err(summary)
    }
}

/// Handles resolve/buffer/stall/playback errors: auto-skips ONLY in Wave auto-mode;
/// for explicit user clicks tries same-track fallback providers and shows a detailed error on failure.
pub(crate) fn handle_track_playback_failure(
    ctrl: &Arc<AppController>,
    weak: &torrserver_ui::slint::Weak<torrserver_ui::MainWindow>,
    track: &MusicTrack,
    reason: &str,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'static>> {
    use std::sync::atomic::Ordering;
    use crate::music_bridge::push_music_ui_async;
    use crate::music_wave::{play_next_wave_track, start_playing_track_inner};
    use crate::stage8_helpers::show_toast;

    let ctrl = Arc::clone(ctrl);
    let weak = weak.clone();
    let track = track.clone();
    let reason = reason.to_string();

    Box::pin(async move {
        if ctrl.music.is_wave_auto.load(Ordering::SeqCst) {
            ctrl.music.mark_loading(false);
            ctrl.music.set_status(format!("{reason} — переключаю…"));
            push_music_ui_async(&ctrl, &weak);
            play_next_wave_track(&ctrl, weak, false);
            return;
        }

        ctrl.music.set_status(format!(
            "Источник «{}» не ответил — ищем резерв для «{} — {}»…",
            track.source_provider, track.artist, track.title
        ));
        push_music_ui_async(&ctrl, &weak);

        match find_same_track_alternative(&ctrl, &track, &reason).await {
            Ok(alt) => {
                let gen = ctrl.music.bump_generation();
                ctrl.music.player.stop();
                ctrl.music.mark_loading(true);
                show_toast(
                    &ctrl.runtime,
                    &weak,
                    format!("Резервный источник: {}", alt.source_provider),
                );
                let c_bg = Arc::clone(&ctrl);
                let w_bg = weak.clone();
                ctrl.runtime.spawn(async move {
                    start_playing_track_inner(&c_bg, w_bg, alt, gen, false).await;
                });
            }
            Err(detailed_err) => {
                ctrl.music.mark_loading(false);
                ctrl.music.set_status(detailed_err.clone());
                push_music_ui_async(&ctrl, &weak);
                show_toast(&ctrl.runtime, &weak, detailed_err);
            }
        }
    })
}

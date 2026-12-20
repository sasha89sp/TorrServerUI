//! Family chat, media markers, message search/pagination, and initial settings sync
//! for the standalone `asrx-p2p` sidecar UI bridge.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use torrserver_platform::{
    is_voice_recording, pick_any_file, start_voice_recording, stop_voice_recording, AudioSource,
    MAX_VOICE_RECORD_SECS,
};
use torrserver_ui::slint::{self, ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, P2pState};

use super::dispatch_cmd_async;
use crate::stage8_helpers::{show_toast, SendWeakMainWindow};
use crate::viewmodel::AppController;

const MAX_INLINE_IMAGE_BYTES: usize = 160 * 1024;
const IMG_MARKER_PREFIX: &str = "asrx-img:v1:";
const REACT_MARKER_PREFIX: &str = "asrx-react:v1:";

/// Pushes current `settings.p2p` runtime options into a freshly started `asrx-p2p` daemon.
pub(crate) fn sync_settings_to_sidecar(ctrl: &AppController) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.p2p.clone())
        .unwrap_or_default();
    if !cfg.custom_relays.is_empty() {
        let _ = ctrl.p2p.send_command_json(&json!({
            "cmd": "update_relays",
            "data": cfg.custom_relays,
        }));
    }
    let limit_bytes = (cfg.blobs_limit_gb.max(1) as u64) * 1024 * 1024 * 1024;
    let _ = ctrl.p2p.send_command_json(&json!({
        "cmd": "update_retention_policy",
        "data": {
            "group_default_ttl_days": cfg.group_ttl_days.max(7),
            "preserve_magnet_and_tickets": cfg.preserve_magnet_and_tickets,
            "attachment_cache_limit_bytes": limit_bytes,
            "vacuum_interval_secs": 86400,
            "last_vacuum_at": cfg.last_vacuum_at,
        }
    }));
    let _ = ctrl.p2p.send_command_json(&json!({
        "cmd": "set_chat_extras_enabled",
        "data": {
            "typing_enabled": cfg.typing_enabled,
            "voice_enabled": cfg.voice_enabled,
        }
    }));
}

pub(crate) fn wire_family_and_history_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_load_more_messages(move |room_id| {
            let rid = room_id.trim().to_string();
            if rid.is_empty() {
                return;
            }
            dispatch_cmd_async(
                &c,
                &w,
                json!({ "cmd": "select_chat", "data": { "chat_id": rid, "limit": 200, "before_hlc": null } }),
            );
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_search_messages(move |query| {
            let q = query.trim().to_string();
            let active_room = w
                .upgrade()
                .map(|win| win.global::<P2pState>().get_active_room_id().to_string())
                .unwrap_or_default();
            if q.is_empty() {
                if !active_room.is_empty() {
                    dispatch_cmd_async(
                        &c,
                        &w,
                        json!({ "cmd": "select_chat", "data": { "chat_id": active_room, "limit": 80, "before_hlc": null } }),
                    );
                }
                return;
            }
            let chat_opt = (!active_room.is_empty()).then_some(active_room);
            dispatch_cmd_async(
                &c,
                &w,
                json!({ "cmd": "search_messages", "data": { "request_id": 1, "chat_id": chat_opt, "query": q } }),
            );
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_send_typing(move |chat_id, is_typing| {
            let cid = chat_id.trim().to_string();
            if cid.is_empty() {
                return;
            }
            let enabled = c.settings.lock().map(|g| g.p2p.typing_enabled).unwrap_or(true);
            if !enabled || !c.p2p.is_running() {
                return;
            }
            dispatch_cmd_async(
                &c,
                &w,
                json!({ "cmd": "send_typing", "data": { "chat_id": cid, "is_typing": is_typing } }),
            );
        });
    }

    wire_voice_callbacks(ctrl, ui);
    wire_image_and_reaction_callbacks(ctrl, ui);
    wire_extras_toggles(ctrl, ui);
}

fn wire_voice_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_send_voice_note(move |chat_id| {
        let cid = chat_id.trim().to_string();
        if cid.is_empty() {
            return;
        }
        let voice_on = c.settings.lock().map(|g| g.p2p.voice_enabled).unwrap_or(true);
        if !voice_on {
            show_toast(&c.runtime, &w, "Голосовые сообщения отключены в настройках P2P.");
            return;
        }
        if is_voice_recording() {
            let c_stop = Arc::clone(&c);
            let w_stop = SendWeakMainWindow(w.clone());
            c.runtime.spawn_blocking(move || {
                let res = stop_voice_recording();
                clear_recording_ui(&w_stop);
                match res {
                    Ok(note) => {
                        let w_plain = w_stop.0.clone();
                        dispatch_cmd_async(
                            &c_stop,
                            &w_plain,
                            json!({
                                "cmd": "send_voice_note",
                                "data": {
                                    "chat_id": cid,
                                    "file_path": note.path,
                                    "duration_secs": note.duration_secs,
                                }
                            }),
                        );
                    }
                    Err(e) => show_toast(&c_stop.runtime, &w_stop, e),
                }
            });
            return;
        }
        let voice_dir = c.storage.paths.downloads_dir.join("voice_notes");
        match start_voice_recording(&voice_dir) {
            Ok(_) => {
                if let Some(win) = w.upgrade() {
                    let ps = win.global::<P2pState>();
                    ps.set_voice_recording(true);
                    ps.set_voice_recording_label(SharedString::from("■ 0:00"));
                }
                let c_tick = Arc::clone(&c);
                let w_tick = SendWeakMainWindow(w.clone());
                c.runtime.spawn(async move {
                    let mut secs = 0u32;
                    loop {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                        if !is_voice_recording() {
                            break;
                        }
                        secs = secs.saturating_add(1);
                        if secs >= MAX_VOICE_RECORD_SECS {
                            let c_end = Arc::clone(&c_tick);
                            let w_end = w_tick.clone();
                            let cid_end = cid.clone();
                            let _ = c_tick.runtime.spawn_blocking(move || {
                                let res = stop_voice_recording();
                                clear_recording_ui(&w_end);
                                if let Ok(note) = res {
                                    let w_plain = w_end.0.clone();
                                    dispatch_cmd_async(
                                        &c_end,
                                        &w_plain,
                                        json!({
                                            "cmd": "send_voice_note",
                                            "data": {
                                                "chat_id": cid_end,
                                                "file_path": note.path,
                                                "duration_secs": note.duration_secs,
                                            }
                                        }),
                                    );
                                }
                            });
                            break;
                        }
                        let label = format!("■ {}:{:02}", secs / 60, secs % 60);
                        let w_ui = w_tick.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w_ui.upgrade() {
                                win.global::<P2pState>()
                                    .set_voice_recording_label(SharedString::from(label));
                            }
                        });
                    }
                });
                show_toast(&c.runtime, &w, "Запись голосового… нажмите ■ для отправки.");
            }
            Err(mic_err) => {
                show_toast(&c.runtime, &w, format!("{mic_err} Открываю выбор аудиофайла…"));
                let c_bg = Arc::clone(&c);
                let w_bg = SendWeakMainWindow(w.clone());
                c.runtime.spawn_blocking(move || {
                    let Some(path) = pick_any_file() else { return };
                    let ext = path
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if !matches!(ext.as_str(), "wav" | "ogg" | "opus" | "m4a" | "aac" | "mp3" | "flac") {
                        show_toast(&c_bg.runtime, &w_bg, "Выберите аудиофайл (.ogg, .m4a, .mp3, .wav, .opus).");
                        return;
                    }
                    let est_secs = std::fs::metadata(&path)
                        .map(|m| ((m.len() / 16_000).max(1).min(300)) as u32)
                        .unwrap_or(5);
                    let w_plain = w_bg.0.clone();
                    dispatch_cmd_async(
                        &c_bg,
                        &w_plain,
                        json!({
                            "cmd": "send_voice_note",
                            "data": { "chat_id": cid, "file_path": path, "duration_secs": est_secs }
                        }),
                    );
                });
            }
        }
    });

    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_play_voice_note(move |raw_path| {
        let p_str = raw_path.trim().to_string();
        if p_str.is_empty() {
            show_toast(&c.runtime, &w, "Аудиофайл голосового ещё не скачан.");
            return;
        }
        let path = PathBuf::from(&p_str);
        if !path.is_file() {
            show_toast(&c.runtime, &w, "Локальный файл голосового сообщения не найден.");
            return;
        }
        let vol = c.music.effective_volume();
        if let Err(err) = c.music.player.play(AudioSource::File(path), vol) {
            show_toast(&c.runtime, &w, format!("Ошибка воспроизведения: {err}"));
        } else {
            show_toast(&c.runtime, &w, "Воспроизведение голосового сообщения…");
        }
    });
}

fn wire_image_and_reaction_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_send_image_message(move |chat_id| {
        let cid = chat_id.trim().to_string();
        if cid.is_empty() {
            return;
        }
        let c_bg = Arc::clone(&c);
        let w_bg = SendWeakMainWindow(w.clone());
        c.runtime.spawn_blocking(move || {
            let Some(path) = pick_any_file() else { return };
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp") {
                show_toast(&c_bg.runtime, &w_bg, "Выберите изображение (.png, .jpg, .webp, .gif, .bmp).");
                return;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                show_toast(&c_bg.runtime, &w_bg, "Не удалось прочитать файл изображения.");
                return;
            };
            if bytes.is_empty() || bytes.len() > MAX_INLINE_IMAGE_BYTES {
                show_toast(&c_bg.runtime, &w_bg, "Фото должно быть не пустым и до 160 КБ (иначе отправьте билетом файла).");
                return;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("photo.png");
            let clean = sanitize_media_name(name);
            let marker = format!("{IMG_MARKER_PREFIX}{clean}:{}", encode_base64url_nopad(&bytes));
            let w_plain = w_bg.0.clone();
            dispatch_cmd_async(
                &c_bg,
                &w_plain,
                json!({ "cmd": "send_message", "data": { "chat_id": cid, "text": marker, "recipient_peer_id": null } }),
            );
        });
    });

    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_reaction(move |chat_id, msg_id, emoji| {
        let (cid, mid, em) = (chat_id.trim().to_string(), msg_id.trim().to_string(), emoji.trim().to_string());
        if cid.is_empty() || mid.is_empty() || em.is_empty() {
            return;
        }
        let self_id = w
            .upgrade()
            .map(|win| win.global::<P2pState>().get_endpoint_id_full().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "local".to_string());
        let reactions_text = c
            .p2p
            .ui_cache()
            .lock()
            .map(|mut cache| {
                cache.record_reaction(&mid, &self_id, &em);
                cache.format_reactions(&mid)
            })
            .unwrap_or_default();
        if let Some(win) = w.upgrade() {
            let ps = win.global::<P2pState>();
            let m = ps.get_messages();
            let mut list: Vec<_> = (0..m.row_count()).filter_map(|i| m.row_data(i)).collect();
            for row in &mut list {
                if row.msg_id.as_str() == mid {
                    row.reactions_text = SharedString::from(reactions_text.as_str());
                }
            }
            ps.set_messages(ModelRc::new(VecModel::from(list)));
        }
        let marker = format!("{REACT_MARKER_PREFIX}{mid}:{em}");
        dispatch_cmd_async(
            &c,
            &w,
            json!({ "cmd": "send_message", "data": { "chat_id": cid, "text": marker, "recipient_peer_id": null } }),
        );
    });

    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_open_image_preview(move |raw_path, title| {
        let p_str = raw_path.trim().to_string();
        if p_str.is_empty() {
            return;
        }
        match Image::load_from_path(Path::new(&p_str)) {
            Ok(img) => {
                if let Some(win) = w.upgrade() {
                    let ps = win.global::<P2pState>();
                    ps.set_image_preview_image(img);
                    ps.set_image_preview_title(title);
                    ps.set_image_preview_open(true);
                }
            }
            Err(_) => show_toast(&c.runtime, &w, "Не удалось открыть превью изображения."),
        }
    });
}

fn wire_extras_toggles(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_typing_enabled(move || {
        let next = c.mutate_settings(|s| s.p2p.typing_enabled = !s.p2p.typing_enabled);
        if let Some(win) = w.upgrade() {
            let ps = win.global::<P2pState>();
            ps.set_typing_enabled(next.p2p.typing_enabled);
            if !next.p2p.typing_enabled {
                ps.set_typing_banner(SharedString::from(""));
            }
        }
        if c.p2p.is_running() {
            dispatch_cmd_async(
                &c,
                &w,
                json!({
                    "cmd": "set_chat_extras_enabled",
                    "data": { "typing_enabled": next.p2p.typing_enabled, "voice_enabled": next.p2p.voice_enabled }
                }),
            );
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_voice_enabled(move || {
        let next = c.mutate_settings(|s| s.p2p.voice_enabled = !s.p2p.voice_enabled);
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_voice_enabled(next.p2p.voice_enabled);
        }
        if c.p2p.is_running() {
            dispatch_cmd_async(
                &c,
                &w,
                json!({
                    "cmd": "set_chat_extras_enabled",
                    "data": { "typing_enabled": next.p2p.typing_enabled, "voice_enabled": next.p2p.voice_enabled }
                }),
            );
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_os_notifications(move || {
        let next = c.mutate_settings(|s| s.p2p.os_notifications_enabled = !s.p2p.os_notifications_enabled);
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_os_notifications_enabled(next.p2p.os_notifications_enabled);
        }
    });
}

fn clear_recording_ui(weak: &SendWeakMainWindow) {
    let w_ui = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            let ps = win.global::<P2pState>();
            ps.set_voice_recording(false);
            ps.set_voice_recording_label(SharedString::from(""));
        }
    });
}

fn sanitize_media_name(raw: &str) -> String {
    let base = Path::new(raw.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("photo.png");
    let clean: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .take(64)
        .collect();
    if clean.is_empty() { "photo.png".to_string() } else { clean }
}

fn encode_base64url_nopad(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        }
    }
    out
}

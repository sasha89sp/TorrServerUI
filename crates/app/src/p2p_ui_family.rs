//! UI bindings for family-friendly E2EE private chat extras:
//! 1-click `ContactTicket` (`asrx-contact://v1/`), typing indicator, voice notes,
//! and optional toggles strictly scoped to small private/DM chats (<= 12 peers).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use asrx_p2p::{
    encode_p2p_image_marker, encode_p2p_reaction_marker, is_small_private_room, P2pUiCommand,
    RoomType, MAX_INLINE_IMAGE_BYTES, SMALL_PRIVATE_MAX_PEERS,
};
use torrserver_platform::{
    is_voice_recording, pick_any_file, start_voice_recording, stop_voice_recording, AudioSource,
    MAX_VOICE_RECORD_SECS,
};
use torrserver_ui::slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, P2pState};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn sync_family_settings(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let s = ctrl.settings.lock().map(|g| g.p2p.clone()).unwrap_or_default();
    let p = ui.global::<P2pState>();
    p.set_typing_enabled(s.typing_enabled);
    p.set_voice_enabled(s.voice_enabled);
    p.set_os_notifications_enabled(s.os_notifications_enabled);
    let _ = ctrl.p2p.send_cmd(P2pUiCommand::SetChatExtrasEnabled {
        typing_enabled: s.typing_enabled,
        voice_enabled: s.voice_enabled,
    });
    update_active_room_small_private(ctrl, ui, p.get_active_room_id().as_str());
}

pub fn is_room_small_private(ctrl: &Arc<AppController>, room_id: &str) -> bool {
    let (rtype, peers_est) = ctrl
        .p2p
        .ui_cache
        .lock()
        .map(|cache| {
            let rt = cache
                .rooms
                .iter()
                .find(|r| r.room_id == room_id)
                .map(|r| r.room_type)
                .unwrap_or_else(|| {
                    if room_id.starts_with("dm:") || room_id.starts_with("direct:") {
                        RoomType::Direct1to1
                    } else if room_id.starts_with("catalog:") {
                        RoomType::CatalogRoom
                    } else {
                        RoomType::PrivateGroup
                    }
                });
            (rt, cache.online_peers_count.max(1) as usize)
        })
        .unwrap_or((RoomType::PrivateGroup, 1));
    is_small_private_room(room_id, rtype, peers_est)
}

pub fn update_active_room_small_private(ctrl: &Arc<AppController>, ui: &MainWindow, room_id: &str) {
    let allowed = is_room_small_private(ctrl, room_id);
    ui.global::<P2pState>().set_active_room_is_small_private(allowed);
}

pub fn schedule_typing_clear(
    ctrl: &Arc<AppController>,
    weak: &crate::stage8_helpers::SendWeakMainWindow,
    chat_id: String,
    peer_id: String,
) {
    let weak_cb = weak.clone();
    ctrl.runtime.spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let _ = torrserver_ui::slint::invoke_from_event_loop(move || {
            let Some(win) = weak_cb.upgrade() else {
                return;
            };
            let p = win.global::<P2pState>();
            if p.get_active_room_id().as_str() == chat_id && !peer_id.is_empty() {
                p.set_typing_banner(SharedString::from(""));
            }
        });
    });
}

pub fn wire_p2p_family_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();

    {
        let c = Arc::clone(ctrl);
        p.on_create_contact_ticket(move || {
            let _ = c.p2p.send_cmd(P2pUiCommand::CreateContactTicket);
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_add_contact_ticket(move |raw| {
            let ticket = raw.trim().to_string();
            if ticket.is_empty() {
                return;
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::AddContactTicket { ticket });
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_contact_ticket_input(SharedString::from(""));
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_send_typing(move |chat_id, is_typing| {
            let cid = chat_id.trim().to_string();
            if cid.is_empty() || !is_room_small_private(&c, &cid) {
                return;
            }
            let enabled = c.settings.lock().map(|g| g.p2p.typing_enabled).unwrap_or(true);
            if !enabled {
                return;
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::SendTyping {
                chat_id: cid,
                is_typing,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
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
            if !is_room_small_private(&c, &cid) {
                show_toast(
                    &c.runtime,
                    &w,
                    format!(
                        "Голосовые доступны только в личных и небольших чатах (≤ {SMALL_PRIVATE_MAX_PEERS} уч.)."
                    ),
                );
                return;
            }
            if is_voice_recording() {
                let c_stop = Arc::clone(&c);
                let w_stop = crate::stage8_helpers::SendWeakMainWindow(w.clone());
                let cid_stop = cid.clone();
                c.runtime.spawn_blocking(move || {
                    let res = stop_voice_recording();
                    let w_ui = w_stop.clone();
                    let _ = torrserver_ui::slint::invoke_from_event_loop(move || {
                        if let Some(win) = w_ui.upgrade() {
                            let ps = win.global::<P2pState>();
                            ps.set_voice_recording(false);
                            ps.set_voice_recording_label(SharedString::from(""));
                        }
                    });
                    match res {
                        Ok(note) => {
                            let _ = c_stop.p2p.send_cmd(P2pUiCommand::SendVoiceNote {
                                chat_id: cid_stop,
                                file_path: note.path,
                                duration_secs: note.duration_secs,
                            });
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
                    let w_tick = crate::stage8_helpers::SendWeakMainWindow(w.clone());
                    let cid_tick = cid.clone();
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
                                let cid_end = cid_tick.clone();
                                let _ = c_tick.runtime.spawn_blocking(move || {
                                    let res = stop_voice_recording();
                                    let w_ui = w_end.clone();
                                    let _ = torrserver_ui::slint::invoke_from_event_loop(move || {
                                        if let Some(win) = w_ui.upgrade() {
                                            let ps = win.global::<P2pState>();
                                            ps.set_voice_recording(false);
                                            ps.set_voice_recording_label(SharedString::from(""));
                                        }
                                    });
                                    if let Ok(note) = res {
                                        let _ = c_end.p2p.send_cmd(P2pUiCommand::SendVoiceNote {
                                            chat_id: cid_end,
                                            file_path: note.path,
                                            duration_secs: note.duration_secs,
                                        });
                                    }
                                });
                                break;
                            }
                            let label = format!("■ {}:{:02}", secs / 60, secs % 60);
                            let w_ui = w_tick.clone();
                            let _ = torrserver_ui::slint::invoke_from_event_loop(move || {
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
                    show_toast(
                        &c.runtime,
                        &w,
                        format!("{mic_err} Открываю выбор аудиофайла…"),
                    );
                    let c_bg = Arc::clone(&c);
                    let w_bg = crate::stage8_helpers::SendWeakMainWindow(w.clone());
                    c.runtime.spawn_blocking(move || {
                        let Some(path) = pick_any_file() else {
                            return;
                        };
                        let ext = path
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if !matches!(
                            ext.as_str(),
                            "wav" | "ogg" | "opus" | "m4a" | "aac" | "mp3" | "flac"
                        ) {
                            show_toast(
                                &c_bg.runtime,
                                &w_bg,
                                "Выберите аудиофайл (.ogg, .m4a, .mp3, .wav, .opus).",
                            );
                            return;
                        }
                        let est_secs = std::fs::metadata(&path)
                            .map(|m| ((m.len() / 16_000).max(1).min(300)) as u32)
                            .unwrap_or(5);
                        let _ = c_bg.p2p.send_cmd(P2pUiCommand::SendVoiceNote {
                            chat_id: cid,
                            file_path: path,
                            duration_secs: est_secs,
                        });
                    });
                }
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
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

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_toggle_typing_enabled(move || {
            let next = c.mutate_settings(|s| {
                s.p2p.typing_enabled = !s.p2p.typing_enabled;
            });
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_typing_enabled(next.p2p.typing_enabled);
                if !next.p2p.typing_enabled {
                    ps.set_typing_banner(SharedString::from(""));
                }
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::SetChatExtrasEnabled {
                typing_enabled: next.p2p.typing_enabled,
                voice_enabled: next.p2p.voice_enabled,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_toggle_voice_enabled(move || {
            let next = c.mutate_settings(|s| {
                s.p2p.voice_enabled = !s.p2p.voice_enabled;
            });
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_voice_enabled(next.p2p.voice_enabled);
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::SetChatExtrasEnabled {
                typing_enabled: next.p2p.typing_enabled,
                voice_enabled: next.p2p.voice_enabled,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_toggle_os_notifications(move || {
            let next = c.mutate_settings(|s| {
                s.p2p.os_notifications_enabled = !s.p2p.os_notifications_enabled;
            });
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>()
                    .set_os_notifications_enabled(next.p2p.os_notifications_enabled);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_send_image_message(move |chat_id| {
            let cid = chat_id.trim().to_string();
            if cid.is_empty() {
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = crate::stage8_helpers::SendWeakMainWindow(w.clone());
            c.runtime.spawn_blocking(move || {
                let Some(path) = pick_any_file() else {
                    return;
                };
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !matches!(
                    ext.as_str(),
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
                ) {
                    show_toast(
                        &c_bg.runtime,
                        &w_bg,
                        "Выберите изображение (.png, .jpg, .webp, .gif, .bmp).",
                    );
                    return;
                }
                let Ok(bytes) = std::fs::read(&path) else {
                    show_toast(&c_bg.runtime, &w_bg, "Не удалось прочитать файл изображения.");
                    return;
                };
                if bytes.len() > MAX_INLINE_IMAGE_BYTES {
                    show_toast(
                        &c_bg.runtime,
                        &w_bg,
                        "Фото больше 160 КБ — отправьте его через билет файла (скрепка).",
                    );
                    return;
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("photo.png");
                match encode_p2p_image_marker(name, &bytes) {
                    Ok(marker) => {
                        let _ = c_bg.p2p.send_cmd(P2pUiCommand::SendMessage {
                            chat_id: cid,
                            text: marker,
                            recipient_peer_id: None,
                        });
                    }
                    Err(e) => show_toast(&c_bg.runtime, &w_bg, e),
                }
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_toggle_reaction(move |chat_id, msg_id, emoji| {
            let cid = chat_id.trim().to_string();
            let mid = msg_id.trim().to_string();
            let em = emoji.trim().to_string();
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
                .ui_cache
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
            let _ = c.p2p.send_cmd(P2pUiCommand::SendMessage {
                chat_id: cid,
                text: encode_p2p_reaction_marker(&mid, &em),
                recipient_peer_id: None,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_open_image_preview(move |raw_path, title| {
            let p_str = raw_path.trim().to_string();
            if p_str.is_empty() {
                return;
            }
            match Image::load_from_path(std::path::Path::new(&p_str)) {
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
}

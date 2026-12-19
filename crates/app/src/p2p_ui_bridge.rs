use std::sync::Arc;

use asrx_p2p::{
    IdentityExportMode, IdentityImportSource, P2pUiCommand, P2pUiSink, RetentionPolicy,
};
use torrserver_platform::pick_identity_backup_file;
use torrserver_ui::slint::{self, ComponentHandle};
use torrserver_ui::{MainWindow, P2pState};

use crate::p2p_ui_community::{non_empty_opt, wire_p2p_community_callbacks};
use crate::p2p_ui_sink::{sync_p2p_settings_to_ui, SlintP2pSink};
use crate::p2p_updater_host::check_cold_start_bootstrap_async;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn build_p2p_sink(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) -> Arc<dyn P2pUiSink> {
    Arc::new(SlintP2pSink {
        weak: crate::stage8_helpers::SendWeakMainWindow(weak),
        ctrl: Arc::clone(ctrl),
    })
}

pub fn sync_and_wire_p2p(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_p2p_settings_to_ui(ctrl, ui);
    crate::p2p_ui_family::sync_family_settings(ctrl, ui);
    wire_p2p_settings_callbacks(ctrl, ui);
    wire_p2p_community_callbacks(ctrl, ui);
    crate::p2p_ui_family::wire_p2p_family_callbacks(ctrl, ui);
    crate::p2p_ui_prefs::wire_p2p_prefs_callbacks(ctrl, ui);
}

fn wire_p2p_settings_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_toggle_enabled(move || {
            let next = c.mutate_settings(|s| {
                s.p2p.enabled = !s.p2p.enabled;
            });
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_enabled(next.p2p.enabled);
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::SetEnabled(next.p2p.enabled));
            if next.p2p.enabled {
                check_cold_start_bootstrap_async(&c, w.clone());
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_toggle_relay_only(move || {
            let next = c.mutate_settings(|s| {
                s.p2p.relay_only = !s.p2p.relay_only;
            });
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_relay_only(next.p2p.relay_only);
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::SetRelayOnly(next.p2p.relay_only));
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_save_network_settings(move |relays_raw, repo_raw| {
            let relays: Vec<String> = relays_raw
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let repo = repo_raw.trim().to_string();
            let next = c.mutate_settings(|s| {
                s.p2p.custom_relays = relays.clone();
                if !repo.is_empty() {
                    s.p2p.bootstrap_repo = repo;
                }
            });
            sync_if_open(&c, &w);
            let _ = c.p2p.send_cmd(P2pUiCommand::UpdateRelays(next.p2p.custom_relays));
            show_toast(&c.runtime, &w, "Сетевые настройки P2P сохранены.");
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_save_retention_settings(move |ttl_days, blobs_gb, preserve| {
            let next = c.mutate_settings(|s| {
                s.p2p.group_ttl_days = (ttl_days.max(7)) as u32;
                s.p2p.blobs_limit_gb = (blobs_gb.max(1)) as u32;
                s.p2p.preserve_magnet_and_tickets = preserve;
            });
            sync_if_open(&c, &w);
            let _ = c.p2p.send_cmd(P2pUiCommand::UpdateRetentionPolicy(
                RetentionPolicy::from_settings(
                    next.p2p.group_ttl_days,
                    next.p2p.blobs_limit_gb,
                    next.p2p.preserve_magnet_and_tickets,
                    next.p2p.last_vacuum_at,
                ),
            ));
            show_toast(&c.runtime, &w, "Правила очистки P2P применены.");
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_run_maintenance_now(move || {
            let _ = c.p2p.send_cmd(P2pUiCommand::RunMaintenanceNow);
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_run_important_backup(move || {
            let _ = c.p2p.send_cmd(P2pUiCommand::RunImportantBackup);
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_check_bootstrap_now(move || {
            check_cold_start_bootstrap_async(&c, w.clone());
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_export_identity_words(move |pass| {
            let pass_opt = non_empty_opt(&pass);
            let _ = c.p2p.send_cmd(P2pUiCommand::ExportIdentity {
                mode: IdentityExportMode::Bip39Words24,
                out_path: None,
                passphrase: pass_opt,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_export_identity_file(move |pass| {
            let out_path = c.p2p.paths().exports_dir.join("asrx_identity_backup.enc");
            let _ = c.p2p.send_cmd(P2pUiCommand::ExportIdentity {
                mode: IdentityExportMode::EncryptedFile,
                out_path: Some(out_path),
                passphrase: non_empty_opt(&pass),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_import_identity_words(move |words, pass| {
            let trimmed = words.trim().to_string();
            if trimmed.is_empty() {
                return;
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::ImportIdentity {
                source: IdentityImportSource::Bip39Phrase(trimmed),
                passphrase: non_empty_opt(&pass),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_import_identity_file(move |pass| {
            let c_bg = Arc::clone(&c);
            let pass_opt = non_empty_opt(&pass);
            c.runtime.spawn_blocking(move || {
                if let Some(path) = pick_identity_backup_file() {
                    let _ = c_bg.p2p.send_cmd(P2pUiCommand::ImportIdentity {
                        source: IdentityImportSource::EncryptedFile(path),
                        passphrase: pass_opt,
                    });
                }
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_resolve_device_conflict(move || {
            let _ = c.p2p.send_cmd(P2pUiCommand::ResolveDeviceConflictRegenerate);
        });
    }
}

fn sync_if_open(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    if let Some(win) = weak.upgrade() {
        sync_p2p_settings_to_ui(ctrl, &win);
    }
}

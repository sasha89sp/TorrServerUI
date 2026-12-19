use std::fs;
use std::path::PathBuf;

use chrono::Utc;

use crate::error::P2pResult;
use crate::network::IdentityVault;
use crate::storage::{HistoryStore, IndexSearchQuery, TorrentIndexStorage};
use crate::ui_bridge::commands::{IdentityExportMode, IdentityImportSource, P2pUiEvent};
use crate::ui_bridge::worker_state::WorkerState;

pub(crate) fn handle_search_and_bookmarks(
    st: &mut WorkerState,
    request_id: u64,
    chat_id: Option<String>,
    query: String,
) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    let items = db.search_messages_fts(chat_id.as_deref(), &query, 100)?;
    st.sink
        .emit(P2pUiEvent::SearchResults { request_id, items });
    Ok(())
}

pub(crate) fn handle_search_offline_index(
    st: &mut WorkerState,
    request_id: u64,
    query: IndexSearchQuery,
) -> P2pResult<()> {
    let Some(idx) = st.ensure_index_db_if_present() else {
        st.sink.emit(P2pUiEvent::OfflineSearchResults {
            request_id,
            items: Vec::new(),
        });
        return Ok(());
    };
    let items = idx.search_fts(&query)?;
    st.sink.emit(P2pUiEvent::OfflineSearchResults {
        request_id,
        items,
    });
    Ok(())
}

pub(crate) fn handle_identity_export(
    st: &mut WorkerState,
    mode: IdentityExportMode,
    out_path: Option<PathBuf>,
    passphrase: Option<String>,
) -> P2pResult<()> {
    let id = st.ensure_identity()?;
    match mode {
        IdentityExportMode::Bip39Words24 => {
            let phrase = id.export_bip39_24_words()?;
            if let Some(p) = out_path {
                if let Some(parent) = p.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                fs::write(&p, &phrase)?;
                st.sink.emit(P2pUiEvent::IdentityExported {
                    summary: "Seed-фраза (24 слова BIP39) сохранена".into(),
                    path: Some(p.display().to_string()),
                });
            } else {
                st.sink.emit(P2pUiEvent::IdentityExported {
                    summary: phrase,
                    path: None,
                });
            }
        }
        IdentityExportMode::EncryptedFile => {
            let p = out_path.unwrap_or_else(|| {
                st.cfg
                    .paths
                    .exports_dir
                    .join("asrx_identity_backup.axid")
            });
            let pass = passphrase.unwrap_or_else(|| "asrx-portable-backup".into());
            id.export_encrypted_backup_file(&p, &pass)?;
            st.sink.emit(P2pUiEvent::IdentityExported {
                summary: "Зашифрованный бэкап ключа создан (Argon2id + XChaCha20Poly1305)".into(),
                path: Some(p.display().to_string()),
            });
        }
    }
    Ok(())
}

pub(crate) fn handle_identity_import(
    st: &mut WorkerState,
    source: IdentityImportSource,
    passphrase: Option<String>,
) -> P2pResult<()> {
    let now_ts = Utc::now().timestamp();
    let restored = match source {
        IdentityImportSource::Bip39Phrase(phrase) => {
            IdentityVault::restore_from_bip39(&phrase, now_ts)?
        }
        IdentityImportSource::EncryptedFile(path) => {
            let pass = passphrase.unwrap_or_default();
            IdentityVault::import_encrypted_backup_file(&path, &pass)?
        }
    };
    let mk = st.ensure_master_key()?;
    restored
        .vault
        .save_to_disk(&st.cfg.paths.device_identity, None, Some(&mk))?;
    let ep_short = restored
        .vault
        .endpoint_id()
        .to_string()
        .chars()
        .take(12)
        .collect();
    let warning = restored.warnings.first().map(|w| match w {
        crate::network::IdentityWarning::MultiDeviceEndpointConflict { message, .. } => {
            message.clone()
        }
    });
    st.identity = Some(restored.vault);
    st.sink.emit(P2pUiEvent::IdentityImported {
        endpoint_id_short: ep_short,
        conflict_warning: warning,
    });
    st.emit_status();
    Ok(())
}

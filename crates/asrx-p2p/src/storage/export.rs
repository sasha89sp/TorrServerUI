use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use chrono::Utc;
use rusqlite::params;

use crate::crypto::{MasterStorageKey, RoomKeyCipher};
use crate::error::{P2pError, P2pResult};
use crate::storage::history::{collect_rows, map_message_row};
use crate::storage::{ChatDb, ExportService, HistoryStore, ImportantAutoBackup};

const IMPORTANT_BACKUP_AAD: &[u8] = b"asrx-p2p-important-backup-v1";

impl ExportService for ChatDb {
    fn export_history_jsonl(
        &self,
        chat_id: Option<&str>,
        out_path: &Path,
        prune_after: bool,
    ) -> P2pResult<usize> {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let messages = {
            let conn = self.lock_conn()?;
            if let Some(cid) = chat_id {
                let mut stmt = conn.prepare(
                    "SELECT id, chat_id, sender_id, hlc, content, status, is_read, is_pinned, edited_at, is_deleted
                     FROM messages
                     WHERE chat_id = ?1
                     ORDER BY hlc ASC, id ASC",
                )?;
                let rows = stmt.query_map(params![cid], map_message_row)?;
                collect_rows(rows)?
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, chat_id, sender_id, hlc, content, status, is_read, is_pinned, edited_at, is_deleted
                     FROM messages
                     ORDER BY chat_id ASC, hlc ASC, id ASC",
                )?;
                let rows = stmt.query_map([], map_message_row)?;
                collect_rows(rows)?
            }
        };

        let tmp_path = out_path.with_extension("jsonl.tmp");
        {
            let file = File::create(&tmp_path)?;
            let mut writer = BufWriter::new(file);
            for msg in &messages {
                let line =
                    serde_json::to_string(msg).map_err(|e| P2pError::Codec(e.to_string()))?;
                writeln!(writer, "{line}")?;
            }
            writer.flush()?;
        }
        fs::rename(&tmp_path, out_path)?;

        if prune_after {
            let conn = self.lock_conn()?;
            // Preserve pinned messages when pruning exported history.
            if let Some(cid) = chat_id {
                conn.execute(
                    "DELETE FROM messages WHERE chat_id = ?1 AND is_pinned = 0",
                    params![cid],
                )?;
            } else {
                conn.execute("DELETE FROM messages WHERE is_pinned = 0", [])?;
            }
        }
        Ok(messages.len())
    }

    fn export_important_encrypted(
        &self,
        out_path: &Path,
        master: &MasterStorageKey,
    ) -> P2pResult<()> {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let payload = ImportantAutoBackup {
            created_at: Utc::now().timestamp(),
            rooms: self.list_all_rooms()?,
            peers: self.list_all_peers()?,
            pinned_messages: self.list_pinned_messages()?,
            bookmarks: self.list_bookmarks(None, 500)?,
        };
        let raw = postcard::to_allocvec(&payload).map_err(|e| P2pError::Codec(e.to_string()))?;
        let compressed = zstd::stream::encode_all(raw.as_slice(), 3)?;
        let encrypted =
            RoomKeyCipher::encrypt_portable_blob(master, IMPORTANT_BACKUP_AAD, &compressed)?;

        let tmp_path = out_path.with_extension("enc.tmp");
        fs::write(&tmp_path, &encrypted)?;
        fs::rename(&tmp_path, out_path)?;
        Ok(())
    }

    fn import_important_encrypted(
        &self,
        in_path: &Path,
        master: &MasterStorageKey,
    ) -> P2pResult<ImportantAutoBackup> {
        let encrypted = fs::read(in_path)?;
        let compressed =
            RoomKeyCipher::decrypt_portable_blob(master, IMPORTANT_BACKUP_AAD, &encrypted)?;
        let raw = zstd::stream::decode_all(compressed.as_slice())?;
        let backup: ImportantAutoBackup =
            postcard::from_bytes(&raw).map_err(|e| P2pError::Codec(e.to_string()))?;

        for room in &backup.rooms {
            self.upsert_room(room)?;
        }
        for peer in &backup.peers {
            self.upsert_peer(peer)?;
        }
        for msg in &backup.pinned_messages {
            let _ = self.upsert_message(msg)?;
        }
        let conn = self.lock_conn()?;
        for bm in &backup.bookmarks {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO bookmarks
                    (id, source_chat_id, title, magnet_uri, file_ticket, url, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    bm.id,
                    bm.source_chat_id,
                    bm.title,
                    bm.magnet_uri,
                    bm.file_ticket,
                    bm.url,
                    bm.created_at,
                ],
            );
        }
        Ok(backup)
    }
}

use std::fs;
use std::path::Path;
use torrserver_core::HistoryStore;

pub fn load_history(path: &Path) -> HistoryStore {
    let Ok(raw) = fs::read_to_string(path) else {
        return HistoryStore::default();
    };
    serde_json::from_str::<HistoryStore>(&raw).unwrap_or_default()
}

pub fn save_history_atomic(
    path: &Path,
    store: &HistoryStore,
    read_only: bool,
) -> Result<(), String> {
    if read_only {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create history dir failed: {e}"))?;
    }
    let body =
        serde_json::to_string_pretty(store).map_err(|e| format!("Serialize history.json: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body.as_bytes()).map_err(|e| format!("Write history tmp failed: {e}"))?;
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path).map_err(|e| format!("Rename history.json failed: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn roundtrips_history_json_atomically() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tsui_hist_{stamp}"));
        let path = dir.join("history.json");

        let mut store = HistoryStore::default();
        store.record_watch("abc123", "Test Movie", "magnet:?xt=urn:btih:abc123", "RuTor", "", 1024, 42);
        save_history_atomic(&path, &store, false).expect("save history");

        let loaded = load_history(&path);
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].title, "Test Movie");
        let _ = fs::remove_dir_all(&dir);
    }
}

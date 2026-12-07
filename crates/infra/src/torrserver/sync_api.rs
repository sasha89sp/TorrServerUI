use serde_json::{json, Value};

use crate::torrserver::client::{TorrServerClient, TorrServerError};

impl TorrServerClient {
    /// Updates torrent title, poster URL, and optional Lampa/custom `data` JSON inside MatriX
    /// so LAN clients such as Lampa immediately receive resolved posters and descriptions.
    pub async fn set_torrent_metadata(
        &self,
        hash: &str,
        title: Option<&str>,
        poster: Option<&str>,
        data: Option<&str>,
    ) -> Result<(), TorrServerError> {
        let mut payload = json!({
            "action": "set",
            "hash": hash,
            "save_to_db": true
        });
        if let Some(obj) = payload.as_object_mut() {
            if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
                obj.insert("title".to_string(), json!(t));
            }
            if let Some(p) = poster.filter(|s| !s.trim().is_empty()) {
                obj.insert("poster".to_string(), json!(p));
            }
            if let Some(d) = data.filter(|s| !s.trim().is_empty()) {
                obj.insert("data".to_string(), json!(d));
            }
        }
        let url = format!("{}/torrents", self.base_url);
        let resp = self
            .with_auth(self.http.post(&url).json(&payload))
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(TorrServerError::Status(status.as_u16(), msg));
        }
        Ok(())
    }

    /// Marks an episode/file index as viewed on TorrServer MatriX (`/viewed`).
    pub async fn mark_file_viewed(
        &self,
        hash: &str,
        file_index: i32,
    ) -> Result<(), TorrServerError> {
        self.viewed_action("set", hash, Some(file_index)).await
    }

    /// Removes a viewed mark for a file index on TorrServer MatriX (`/viewed`).
    pub async fn remove_file_viewed(
        &self,
        hash: &str,
        file_index: i32,
    ) -> Result<(), TorrServerError> {
        self.viewed_action("rem", hash, Some(file_index)).await
    }

    /// Lists file indices marked as viewed on TorrServer MatriX (`/viewed`) for a given hash.
    pub async fn list_viewed(&self, hash: &str) -> Result<Vec<i32>, TorrServerError> {
        let url = format!("{}/viewed", self.base_url);
        let payload = json!({
            "action": "list",
            "hash": hash
        });
        let resp = self
            .with_auth(self.http.post(&url).json(&payload))
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(TorrServerError::Status(status.as_u16(), body));
        }
        let trimmed = body.trim();
        if trimmed.is_empty() || trimmed == "null" {
            return Ok(Vec::new());
        }
        let val: Value = serde_json::from_str(trimmed)?;
        let Some(arr) = val.as_array() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for item in arr {
            let item_hash = item
                .get("hash")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if !item_hash.is_empty() && !item_hash.eq_ignore_ascii_case(hash) {
                continue;
            }
            if let Some(idx) = item.get("file_index").and_then(parse_json_file_index) {
                out.push(idx);
            }
        }
        Ok(out)
    }

    /// Lists all viewed `(hash_lowercase, file_index)` pairs stored inside MatriX (`/viewed`).
    pub async fn list_all_viewed(&self) -> Result<Vec<(String, i32)>, TorrServerError> {
        let url = format!("{}/viewed", self.base_url);
        let payload = json!({ "action": "list" });
        let resp = self
            .with_auth(self.http.post(&url).json(&payload))
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(TorrServerError::Status(status.as_u16(), body));
        }
        let trimmed = body.trim();
        if trimmed.is_empty() || trimmed == "null" {
            return Ok(Vec::new());
        }
        let val: Value = serde_json::from_str(trimmed)?;
        let Some(arr) = val.as_array() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for item in arr {
            let hash = item
                .get("hash")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if hash.is_empty() {
                continue;
            }
            if let Some(idx) = item.get("file_index").and_then(parse_json_file_index) {
                out.push((hash, idx));
            }
        }
        Ok(out)
    }

    async fn viewed_action(
        &self,
        action: &str,
        hash: &str,
        file_index: Option<i32>,
    ) -> Result<(), TorrServerError> {
        let url = format!("{}/viewed", self.base_url);
        let mut payload = json!({
            "action": action,
            "hash": hash
        });
        if let (Some(idx), Some(obj)) = (file_index, payload.as_object_mut()) {
            obj.insert("file_index".to_string(), json!(idx.max(1)));
        }
        let resp = self
            .with_auth(self.http.post(&url).json(&payload))
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(TorrServerError::Status(status.as_u16(), msg));
        }
        Ok(())
    }
}

fn parse_json_file_index(val: &Value) -> Option<i32> {
    let raw = match val {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }?;
    if raw >= 0 {
        Some((raw as i32).max(1))
    } else {
        None
    }
}


//! Portable built-in browser vault: SQLite bookmarks, master-password encrypted logins
//! (`UserData/browser_vault.enc` reusing `smart_prefs` crypto), and Netscape cookies saver
//! (`UserData/cookies/<domain>.txt`). No plaintext passwords are ever written to disk.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::backend::db_media_pos::{ensure_browser_bookmarks_table, BrowserBookmark};
use crate::backend::smart_prefs::{keystream_xor, master_password_key};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedLoginEntry {
    pub domain: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultEnvelope {
    version: u32,
    salt: String,
    cipher: String,
    mac: String,
    updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct VaultPlaintext {
    entries: Vec<SavedLoginEntry>,
}

struct UnlockedVaultState {
    salt: Vec<u8>,
    key: Vec<u8>,
    entries: Vec<SavedLoginEntry>,
}

static SESSION_VAULT: OnceLock<Mutex<Option<UnlockedVaultState>>> = OnceLock::new();

fn session_vault() -> &'static Mutex<Option<UnlockedVaultState>> {
    SESSION_VAULT.get_or_init(|| Mutex::new(None))
}

fn vault_path(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("browser_vault.enc")
}

pub fn normalize_domain(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .collect()
}

fn compute_mac(key: &[u8], cipher: &[u8]) -> Vec<u8> {
    let mut h = Sha256::new();
    h.update(key);
    h.update(cipher);
    h.finalize().to_vec()
}

fn persist_envelope(userdata_dir: &Path, salt: &[u8], key: &[u8], entries: &[SavedLoginEntry]) -> Result<(), String> {
    let now = Utc::now().timestamp();
    let plain = serde_json::to_vec(&VaultPlaintext { entries: entries.to_vec() })
        .map_err(|e| format!("vault serialize: {e}"))?;
    let cipher = keystream_xor(&plain, key, salt);
    let mac = compute_mac(key, &cipher);
    let env = VaultEnvelope {
        version: 1,
        salt: B64.encode(salt),
        cipher: B64.encode(&cipher),
        mac: B64.encode(&mac),
        updated_at: now,
    };
    let bytes = serde_json::to_vec_pretty(&env).map_err(|e| format!("vault envelope: {e}"))?;
    let p = vault_path(userdata_dir);
    let tmp = p.with_extension("enc.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("write browser_vault.enc.tmp: {e}"))?;
    if p.exists() {
        let _ = fs::remove_file(&p);
    }
    fs::rename(&tmp, &p).map_err(|e| format!("rename browser_vault.enc: {e}"))
}

pub fn vault_status(userdata_dir: &Path) -> (bool, bool) {
    let exists = vault_path(userdata_dir).exists();
    let unlocked = session_vault().lock().map(|g| g.is_some()).unwrap_or(false);
    (exists, unlocked)
}

pub fn unlock_or_init_vault(userdata_dir: &Path, password: &str) -> Result<usize, String> {
    let pw = password.trim();
    if pw.len() < 4 {
        return Err("Мастер-пароль должен содержать минимум 4 символа".to_string());
    }
    let p = vault_path(userdata_dir);
    if !p.exists() {
        let now = Utc::now().timestamp();
        let salt = Sha256::digest(format!("asrx-browser-vault|{now}|{}", userdata_dir.display()).as_bytes()).to_vec();
        let key = master_password_key(pw, &salt);
        let entries: Vec<SavedLoginEntry> = Vec::new();
        persist_envelope(userdata_dir, &salt, &key, &entries)?;
        if let Ok(mut guard) = session_vault().lock() {
            *guard = Some(UnlockedVaultState { salt, key, entries });
        }
        return Ok(0);
    }
    let raw = fs::read_to_string(&p).map_err(|e| format!("read browser_vault.enc: {e}"))?;
    let env: VaultEnvelope = serde_json::from_str(&raw).map_err(|e| format!("parse browser_vault.enc: {e}"))?;
    let salt = B64.decode(&env.salt).map_err(|_| "Повреждённый salt в browser_vault.enc".to_string())?;
    let cipher = B64.decode(&env.cipher).map_err(|_| "Повреждённый cipher в browser_vault.enc".to_string())?;
    let expected_mac = B64.decode(&env.mac).map_err(|_| "Повреждённый mac в browser_vault.enc".to_string())?;
    let key = master_password_key(pw, &salt);
    let actual_mac = compute_mac(&key, &cipher);
    let mac_mismatch = actual_mac.len() != expected_mac.len()
        || actual_mac.iter().zip(expected_mac.iter()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) != 0;
    if mac_mismatch {
        return Err("Неверный мастер-пароль".to_string());
    }
    let plain = keystream_xor(&cipher, &key, &salt);
    let parsed: VaultPlaintext = serde_json::from_slice(&plain)
        .map_err(|_| "Не удалось расшифровать хранилище паролей".to_string())?;
    let count = parsed.entries.len();
    if let Ok(mut guard) = session_vault().lock() {
        *guard = Some(UnlockedVaultState { salt, key, entries: parsed.entries });
    }
    Ok(count)
}

pub fn list_logins_for_domain(domain: &str) -> Vec<SavedLoginEntry> {
    let dom = normalize_domain(domain);
    let Ok(guard) = session_vault().lock() else {
        return Vec::new();
    };
    let Some(st) = guard.as_ref() else {
        return Vec::new();
    };
    st.entries
        .iter()
        .filter(|e| dom.is_empty() || e.domain == dom || dom.ends_with(&format!(".{}", e.domain)) || e.domain.ends_with(&format!(".{dom}")))
        .cloned()
        .collect()
}

pub fn save_login(userdata_dir: &Path, domain: &str, username: &str, password: &str) -> Result<usize, String> {
    let dom = normalize_domain(domain);
    let user = username.trim();
    if dom.is_empty() || user.is_empty() || password.is_empty() {
        return Err("Укажите домен, логин и пароль".to_string());
    }
    let mut guard = session_vault().lock().map_err(|_| "vault lock poisoned".to_string())?;
    let Some(st) = guard.as_mut() else {
        return Err("Сначала разблокируйте хранилище мастер-паролем".to_string());
    };
    let now = Utc::now().timestamp();
    if let Some(existing) = st.entries.iter_mut().find(|e| e.domain == dom && e.username == user) {
        existing.password = password.to_string();
        existing.updated_at = now;
    } else {
        st.entries.push(SavedLoginEntry {
            domain: dom,
            username: user.to_string(),
            password: password.to_string(),
            updated_at: now,
        });
    }
    persist_envelope(userdata_dir, &st.salt, &st.key, &st.entries)?;
    Ok(st.entries.len())
}

pub fn delete_login(userdata_dir: &Path, domain: &str, username: &str) -> Result<usize, String> {
    let dom = normalize_domain(domain);
    let mut guard = session_vault().lock().map_err(|_| "vault lock poisoned".to_string())?;
    let Some(st) = guard.as_mut() else {
        return Err("Хранилище закрыто".to_string());
    };
    st.entries.retain(|e| !(e.domain == dom && e.username == username.trim()));
    persist_envelope(userdata_dir, &st.salt, &st.key, &st.entries)?;
    Ok(st.entries.len())
}

pub fn save_cookies_file(userdata_dir: &Path, domain: &str, raw_cookies: &str) -> Result<(PathBuf, usize), String> {
    let dom = normalize_domain(domain);
    if dom.is_empty() {
        return Err("Некорректный домен для cookies".to_string());
    }
    let dir = userdata_dir.join("cookies");
    fs::create_dir_all(&dir).map_err(|e| format!("create cookies dir: {e}"))?;
    let target = dir.join(format!("{dom}.txt"));
    let trimmed = raw_cookies.trim();
    if trimmed.is_empty() {
        return Err("Браузер не вернул доступных cookies (часть может быть HttpOnly)".to_string());
    }
    let exp = Utc::now().timestamp() + 180 * 86400;
    let mut lines = vec!["# Netscape HTTP Cookie File".to_string()];
    let mut count = 0usize;
    if trimmed.contains('\t') {
        for ln in trimmed.lines() {
            let l = ln.trim();
            if !l.is_empty() && !l.starts_with('#') {
                lines.push(l.to_string());
                count += 1;
            }
        }
    } else {
        for pair in trimmed.split(';') {
            if let Some((k, v)) = pair.trim().split_once('=') {
                let name = k.trim();
                let val = v.trim();
                if !name.is_empty() {
                    lines.push(format!(".{dom}\tTRUE\t/\tTRUE\t{exp}\t{name}\t{val}"));
                    count += 1;
                }
            }
        }
    }
    if count == 0 {
        return Err("Не найдено ни одной пары cookie=value".to_string());
    }
    fs::write(&target, lines.join("\n")).map_err(|e| format!("write cookies file: {e}"))?;
    Ok((target, count))
}

fn open_bookmarks_db(userdata_dir: &Path) -> Result<rusqlite::Connection, String> {
    let conn = rusqlite::Connection::open(userdata_dir.join("app_data.db"))
        .map_err(|e| format!("open db failed: {e}"))?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 5000;");
    ensure_browser_bookmarks_table(&conn)?;
    Ok(conn)
}

pub fn list_bookmarks(userdata_dir: &Path) -> Vec<BrowserBookmark> {
    let Ok(conn) = open_bookmarks_db(userdata_dir) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT id, url, title, created_at FROM asrx_browser_bookmarks ORDER BY created_at DESC LIMIT 200",
    ) else {
        return Vec::new();
    };
    stmt.query_map([], |r| {
        Ok(BrowserBookmark { id: r.get(0)?, url: r.get(1)?, title: r.get(2)?, created_at: r.get(3)? })
    })
    .map(|it| it.flatten().collect())
    .unwrap_or_default()
}

pub fn toggle_bookmark(userdata_dir: &Path, url: &str, title: &str) -> Result<(bool, Vec<BrowserBookmark>), String> {
    let u = url.trim();
    if !u.starts_with("http://") && !u.starts_with("https://") {
        return Err("Разрешены только http/https закладки".to_string());
    }
    let conn = open_bookmarks_db(userdata_dir)?;
    let exists: i64 = conn
        .query_row("SELECT COUNT(1) FROM asrx_browser_bookmarks WHERE url = ?1", rusqlite::params![u], |r| r.get(0))
        .unwrap_or(0);
    let added = if exists > 0 {
        conn.execute("DELETE FROM asrx_browser_bookmarks WHERE url = ?1", rusqlite::params![u])
            .map_err(|e| format!("delete bookmark: {e}"))?;
        false
    } else {
        let t = if title.trim().is_empty() { u } else { title.trim() };
        conn.execute(
            "INSERT INTO asrx_browser_bookmarks(url, title, created_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(url) DO UPDATE SET title = excluded.title, created_at = excluded.created_at",
            rusqlite::params![u, t, Utc::now().timestamp()],
        )
        .map_err(|e| format!("insert bookmark: {e}"))?;
        true
    };
    Ok((added, list_bookmarks(userdata_dir)))
}

pub fn delete_bookmark(userdata_dir: &Path, url: &str) -> Result<Vec<BrowserBookmark>, String> {
    let conn = open_bookmarks_db(userdata_dir)?;
    conn.execute("DELETE FROM asrx_browser_bookmarks WHERE url = ?1", rusqlite::params![url.trim()])
        .map_err(|e| format!("delete bookmark: {e}"))?;
    Ok(list_bookmarks(userdata_dir))
}

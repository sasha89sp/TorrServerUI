//! Block 3 of the 4-block profile: logical split of `settings.json` into
//! `"portable"` (behavior, language, search, audio, player preferences) and
//! `"device_local"` (local paths, proxy URLs, device_id, window geometry, secret mode).
//! Maintains full backward compatibility with legacy flat `settings.json`.

use serde_json::{Map, Value};

use crate::settings::{AppSettings, SETTINGS_SCHEMA_VERSION};

const TOP_LEVEL_DEVICE_LOCAL: &[&str] = &[
    "device_id",
    "secret_store_mode",
    "window",
    "autostart_mode",
    "high_priority_mode",
];

fn extract_nested_key(
    portable: &mut Map<String, Value>,
    device_local: &mut Map<String, Value>,
    section: &str,
    field: &str,
) {
    let val = portable
        .get_mut(section)
        .and_then(Value::as_object_mut)
        .and_then(|obj| obj.remove(field));
    if let Some(v) = val {
        let local_sec = device_local
            .entry(section.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(obj) = local_sec.as_object_mut() {
            obj.insert(field.to_string(), v);
        }
    }
}

fn merge_object_into(target: &mut Map<String, Value>, source: Map<String, Value>) {
    for (k, v) in source {
        match (target.get_mut(&k), v) {
            (Some(Value::Object(existing)), Value::Object(incoming)) => {
                merge_object_into(existing, incoming);
            }
            (_, other) => {
                target.insert(k, other);
            }
        }
    }
}

/// Converts an `AppSettings` into a v2 JSON document separated into `"portable"`
/// and `"device_local"` sections while preserving every field and `extra` key.
pub fn settings_to_split_json(settings: &AppSettings) -> Result<Value, serde_json::Error> {
    let flat = serde_json::to_value(settings)?;
    let Value::Object(mut all) = flat else {
        return Ok(flat);
    };
    let schema_version = all
        .remove("schema_version")
        .unwrap_or_else(|| Value::Number(SETTINGS_SCHEMA_VERSION.into()));
    let revision = all.remove("revision").unwrap_or_else(|| Value::Number(1u64.into()));
    let updated_at = all.remove("updated_at").unwrap_or_else(|| Value::Number(0i64.into()));

    let mut device_local = Map::new();
    for key in TOP_LEVEL_DEVICE_LOCAL {
        if let Some(val) = all.remove(*key) {
            device_local.insert((*key).to_string(), val);
        }
    }

    extract_nested_key(&mut all, &mut device_local, "engine", "custom_binary_path");
    extract_nested_key(&mut all, &mut device_local, "engine", "basic_auth_user");
    extract_nested_key(&mut all, &mut device_local, "player", "custom_exe_path");
    extract_nested_key(&mut all, &mut device_local, "search", "rutracker_proxy");

    let mut root = Map::new();
    root.insert("schema_version".to_string(), schema_version);
    root.insert("revision".to_string(), revision);
    root.insert("updated_at".to_string(), updated_at);
    root.insert("portable".to_string(), Value::Object(all));
    root.insert("device_local".to_string(), Value::Object(device_local));
    Ok(Value::Object(root))
}

/// Loads `AppSettings` seamlessly from either split (`portable` + `device_local`)
/// or legacy flat `settings.json` format.
pub fn settings_from_json_compat(raw: Value) -> Result<AppSettings, serde_json::Error> {
    let is_split = raw
        .as_object()
        .map(|o| o.contains_key("portable") || o.contains_key("device_local"))
        .unwrap_or(false);

    if !is_split {
        let mut s: AppSettings = serde_json::from_value(raw)?;
        s.schema_version = SETTINGS_SCHEMA_VERSION;
        s.engine = s.engine.normalized();
        return Ok(s);
    }

    let Value::Object(mut outer) = raw else {
        return Ok(AppSettings::default());
    };
    let mut merged = Map::new();
    for meta_key in ["schema_version", "revision", "updated_at"] {
        if let Some(v) = outer.remove(meta_key) {
            merged.insert(meta_key.to_string(), v);
        }
    }
    if let Some(Value::Object(portable)) = outer.remove("portable") {
        merge_object_into(&mut merged, portable);
    }
    if let Some(Value::Object(local)) = outer.remove("device_local") {
        merge_object_into(&mut merged, local);
    }
    for (k, v) in outer {
        merged.entry(k).or_insert(v);
    }

    let mut s: AppSettings = serde_json::from_value(Value::Object(merged))?;
    s.schema_version = SETTINGS_SCHEMA_VERSION;
    s.engine = s.engine.normalized();
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_json_roundtrips_nested_local_and_portable_fields() {
        let mut s = AppSettings::default();
        s.language = crate::settings::Language::En;
        s.engine.custom_binary_path = "C:\\Tools\\TorrServer.exe".to_string();
        s.engine.port = 9091;
        s.player.custom_exe_path = "C:\\Tools\\mpv.exe".to_string();
        s.search.rutracker_proxy = "socks5h://127.0.0.1:9050".to_string();
        s.extra.insert("keep_extra".into(), Value::String("ok".into()));

        let split = settings_to_split_json(&s).unwrap();
        assert!(split["portable"].is_object());
        assert!(split["device_local"].is_object());
        assert_eq!(split["device_local"]["engine"]["custom_binary_path"], "C:\\Tools\\TorrServer.exe");
        assert_eq!(split["portable"]["engine"]["port"], 9091);

        let restored = settings_from_json_compat(split).unwrap();
        assert_eq!(restored.language, crate::settings::Language::En);
        assert_eq!(restored.engine.custom_binary_path, "C:\\Tools\\TorrServer.exe");
        assert_eq!(restored.engine.port, 9091);
        assert_eq!(restored.player.custom_exe_path, "C:\\Tools\\mpv.exe");
        assert_eq!(restored.search.rutracker_proxy, "socks5h://127.0.0.1:9050");
        assert_eq!(restored.extra.get("keep_extra").and_then(Value::as_str), Some("ok"));
    }

    #[test]
    fn legacy_flat_json_loads_without_data_loss() {
        let flat = serde_json::json!({
            "schema_version": 2,
            "device_id": "legacy-dev",
            "engine": { "port": 8123 }
        });
        let restored = settings_from_json_compat(flat).unwrap();
        assert_eq!(restored.device_id, "legacy-dev");
        assert_eq!(restored.engine.port, 8123);
    }
}

use super::*;

#[test]
fn preserves_unknown_extra_fields_on_roundtrip() {
    let raw = r#"{
        "schema_version": 2,
        "revision": 5,
        "device_id": "dev-1",
        "theme": "dark",
        "future_feature_flag": true,
        "nested_unknown": {"x": 42}
    }"#;
    let parsed: AppSettings = serde_json::from_str(raw).expect("parse settings");
    assert_eq!(parsed.revision, 5);
    assert_eq!(parsed.extra.get("future_feature_flag"), Some(&Value::Bool(true)));
    let serialized = serde_json::to_string(&parsed).expect("serialize settings");
    assert!(serialized.contains("future_feature_flag"));
    assert!(serialized.contains("nested_unknown"));
}

#[test]
fn rejects_newer_schema_version() {
    assert!(validate_schema_version(2).is_ok());
    assert!(matches!(
        validate_schema_version(3),
        Err(SettingsVersionError::NewerSchema { found: 3, supported: 2 })
    ));
}

#[test]
fn merges_by_revision_without_relying_on_clocks() {
    let mut local = AppSettings::default();
    local.revision = 10;
    local.updated_at = 100;
    local.device_id = "dev-a".into();

    let mut remote = local.clone();
    remote.revision = 11;
    remote.updated_at = 50; // Older clock, higher revision wins!
    remote.device_id = "dev-b".into();

    assert!(matches!(
        merge_settings(&local, &remote),
        SettingsMergeResult::UseRemote(_)
    ));
}

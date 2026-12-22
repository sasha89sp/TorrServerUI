use super::*;

#[test]
fn tab_override_serializes_only_diffs() {
    let mut layout = LayoutConfig::default();
    let mut desired = ZoneState::default();
    desired.visible = false;
    layout.set_tab_zone_override_diff("search", ZoneId::Inspector, &desired);

    let tab_json = serde_json::to_value(&layout.tabs["search"]).unwrap();
    let ov = tab_json["zone_overrides"]["inspector"].as_object().unwrap();
    assert_eq!(ov.len(), 1);
    assert_eq!(ov.get("visible").and_then(Value::as_bool), Some(false));

    // Reverting back to global removes the override cleanly.
    layout.set_tab_zone_override_diff("search", ZoneId::Inspector, &ZoneState::default());
    assert!(!layout.tabs.contains_key("search"));
}

#[test]
fn three_level_cascade_and_new_item_migration_flag() {
    let design = DesignConfig::default();
    let mut layout = LayoutConfig::default();
    layout
        .device_profiles
        .entry("desktop".into())
        .or_default()
        .zones
        .insert(
            "inspector".into(),
            ZoneState {
                visible: false,
                width_px: Some(320),
                ..ZoneState::default()
            },
        );
    layout
        .tabs
        .entry("torrents".into())
        .or_default()
        .zone_overrides
        .insert(
            "inspector".into(),
            ZoneOverride {
                visible: Some(true),
                ..ZoneOverride::default()
            },
        );

    let search_view = layout.resolve_for_tab("search", &design);
    assert!(!search_view.zones[&ZoneId::Inspector].visible);
    assert_eq!(search_view.zones[&ZoneId::Inspector].width_px, Some(320));

    let tor_view = layout.resolve_for_tab("torrents", &design);
    assert!(tor_view.zones[&ZoneId::Inspector].visible);
    assert_eq!(tor_view.zones[&ZoneId::Inspector].width_px, Some(320));

    let extended_catalog = &[
        FACTORY_ZONE_CATALOG[0],
        FactoryCatalogItem {
            id: "future_widget_v2",
            zone: ZoneId::Header,
            label_ru: "Новое виджет",
            default_visible: true,
            introduced_in: "1.6.0",
        },
    ];
    let migrated_view = layout.resolve_for_tab_with_catalog("search", &design, extended_catalog);
    assert!(migrated_view.has_new_items);
    let new_it = migrated_view.zones[&ZoneId::Header]
        .items
        .iter()
        .find(|i| i.id == "future_widget_v2")
        .unwrap();
    assert!(new_it.is_new);
    assert!(new_it.visible);
}

#[test]
fn rescue_unhides_every_zone_without_wiping_widths() {
    let mut layout = LayoutConfig::default();
    layout
        .device_profiles
        .entry("desktop".into())
        .or_default()
        .zones
        .insert(
            "left_nav".into(),
            ZoneState {
                visible: false,
                width_px: Some(250),
                ..ZoneState::default()
            },
        );
    layout
        .tabs
        .entry("music".into())
        .or_default()
        .zone_overrides
        .insert(
            "bottom_status".into(),
            ZoneOverride {
                visible: Some(false),
                ..ZoneOverride::default()
            },
        );
    layout.rescue_all_hidden();
    assert!(layout.device_profiles["desktop"].zones["left_nav"].visible);
    assert_eq!(
        layout.device_profiles["desktop"].zones["left_nav"].width_px,
        Some(250)
    );
    assert!(!layout.tabs.contains_key("music"));
}

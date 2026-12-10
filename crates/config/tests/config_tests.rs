//! Tests for the dng-config crate.

use dng_config::{Settings, SettingsValue, Layer, LayerId, LayerSource};

#[test]
fn strip_jsonc_comments_removes_line_comments() {
    let input = r#"{
        // This is a comment
        "key": "value"
    }"#;
    let output = dng_config::strip_jsonc_comments(input);
    assert!(!output.contains("// This is a comment"));
    assert!(output.contains("\"key\": \"value\""));
}

#[test]
fn strip_jsonc_comments_removes_block_comments() {
    let input = r#"{
        /* This is a
           block comment */
        "key": "value"
    }"#;
    let output = dng_config::strip_jsonc_comments(input);
    assert!(!output.contains("block comment"));
    assert!(output.contains("\"key\": \"value\""));
}

#[test]
fn strip_jsonc_comments_preserves_strings() {
    let input = r#"{
        "key": "value // not a comment"
    }"#;
    let output = dng_config::strip_jsonc_comments(input);
    assert!(output.contains("// not a comment"));
}

#[test]
fn strip_jsonc_comments_preserves_urls() {
    let input = r#"{
        "key": "http://example.com/path"
    }"#;
    let output = dng_config::strip_jsonc_comments(input);
    assert!(output.contains("http://example.com/path"));
}

#[test]
fn settings_value_roundtrip() {
    let v = SettingsValue::String("hello".into());
    let json = v.into_json();
    assert_eq!(json, serde_json::json!("hello"));

    let v = SettingsValue::Integer(42);
    let json = v.into_json();
    assert_eq!(json, serde_json::json!(42));

    let v = SettingsValue::Bool(true);
    let json = v.into_json();
    assert_eq!(json, serde_json::json!(true));
}

#[test]
fn settings_get_set() {
    let mut s = Settings::new();
    s.set("editor.fontSize".into(), SettingsValue::Integer(14));
    s.set("editor.fontFamily".into(), SettingsValue::String("JetBrains Mono".into()));

    assert_eq!(
        s.get("editor.fontSize"),
        Some(&SettingsValue::Integer(14))
    );
    assert_eq!(
        s.get("editor.fontFamily"),
        Some(&SettingsValue::String("JetBrains Mono".into()))
    );
    assert_eq!(s.get("nonexistent.key"), None);
}

#[test]
fn settings_merge() {
    let mut base = Settings::new();
    base.set("a".into(), SettingsValue::Integer(1));
    base.set("b".into(), SettingsValue::Integer(2));

    let override_ = Settings::new();
    let mut merged = base.clone();
    merged.merge(&override_);
    assert_eq!(merged.get("a"), Some(&SettingsValue::Integer(1)));
    assert_eq!(merged.get("b"), Some(&SettingsValue::Integer(2)));

    let mut override2 = Settings::new();
    override2.set("b".into(), SettingsValue::Integer(99));
    override2.set("c".into(), SettingsValue::String("new".into()));
    let mut merged2 = base.clone();
    merged2.merge(&override2);
    assert_eq!(merged2.get("a"), Some(&SettingsValue::Integer(1)));
    assert_eq!(merged2.get("b"), Some(&SettingsValue::Integer(99)));
    assert_eq!(merged2.get("c"), Some(&SettingsValue::String("new".into())));
}

#[test]
fn layer_create_and_set() {
    let mut layer = Layer::new(LayerId::Defaults, LayerSource::Builtin);
    layer.set("editor.tabSize".into(), SettingsValue::Integer(4));
    layer.set("editor.insertSpaces".into(), SettingsValue::Bool(true));

    assert_eq!(
        layer.get("editor.tabSize"),
        Some(&SettingsValue::Integer(4))
    );
    assert_eq!(
        layer.get("editor.insertSpaces"),
        Some(&SettingsValue::Bool(true))
    );
    assert_eq!(layer.get("nonexistent"), None);
}

#[test]
fn settings_default_is_empty() {
    let s = Settings::new();
    assert!(s.data().is_empty());
    assert!(!s.contains_key("anything"));
}

use super::super::paths::{manifest_slug, plugin_object_key};
use super::super::DEFAULT_PLUGINS_PREFIX;

#[test]
fn manifest_slug_accepts_safe_names() {
    for name in ["sample", "my-plugin", "my_plugin", "v1.2.3", "a"] {
        assert_eq!(manifest_slug(name).ok(), Some(name));
    }
}

#[test]
fn manifest_slug_rejects_traversal_and_absolute_payloads() {
    for name in [
        "../start",
        "..",
        "a/../b",
        "a/b",
        "a\\b",
        "C:\\windows\\system32",
        "/etc/passwd",
        "a\0b",
        "",
        ".hidden",
        "with space",
    ] {
        assert!(manifest_slug(name).is_err(), "must reject {name:?}");
    }
}

#[test]
fn plugin_object_key_is_confined_to_plugins_prefix() {
    let key = plugin_object_key("botbucket", "sample").expect("valid slug");
    assert_eq!(key, format!("{DEFAULT_PLUGINS_PREFIX}/sample.json"));
    assert!(key.starts_with(&format!("{DEFAULT_PLUGINS_PREFIX}/")));
    assert!(!key.contains(".."));

    for name in ["../start", "/etc/passwd", "a\\b", "a\0b"] {
        assert!(
            plugin_object_key("botbucket", name).is_err(),
            "must not build a key from {name:?}"
        );
    }
    assert!(plugin_object_key("", "sample").is_err());
}

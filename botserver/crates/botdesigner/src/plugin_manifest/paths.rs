//! #2832 — path confinement for server-owned plugin manifest objects.
//!
//! `PluginStateEntry` does not carry the Drive source key, so the toggle/remove
//! sinks rebuild it from the manifest name. That is only safe after reducing
//! the name to a strict slug: without this check a signed manifest named
//! `"../start"` made the sink write or delete an object outside the
//! server-owned `plugins/` prefix.

use super::DEFAULT_PLUGINS_PREFIX;

/// Rejects `..`, `/`, `\` and NUL explicitly, then enforces an ASCII allowlist
/// so no other separator, control character or absolute-path marker survives.
pub(super) fn manifest_slug(name: &str) -> Result<&str, String> {
    if name.is_empty() {
        return Err("Plugin manifest name is empty".to_string());
    }
    if name.len() > 128 {
        return Err("Plugin manifest name is too long".to_string());
    }
    for forbidden in ["..", "/", "\\", "\0"] {
        if name.contains(forbidden) {
            return Err(format!(
                "Plugin manifest name contains forbidden sequence {forbidden:?}"
            ));
        }
    }
    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() {
        return Err("Plugin manifest name must start with a letter or digit".to_string());
    }
    if !bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err("Plugin manifest name contains invalid characters".to_string());
    }
    Ok(name)
}

/// Builds the Drive object key from the **server-owned** bucket and a strictly
/// validated manifest slug. The bucket argument must come from
/// `state.bucket_name` (server config, never the query string); the returned
/// key is always confined to `{DEFAULT_PLUGINS_PREFIX}/<slug>.json`.
pub(super) fn plugin_object_key(bucket: &str, name: &str) -> Result<String, String> {
    if bucket.is_empty() {
        return Err("Drive bucket is empty".to_string());
    }
    let slug = manifest_slug(name)?;
    Ok(format!("{DEFAULT_PLUGINS_PREFIX}/{slug}.json"))
}

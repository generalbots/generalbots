use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::*;
use crate::plugin_manifest::{load_manifests_from_drive_with_key, parse_manifest, PluginManifest};

fn drive_store() -> Arc<Mutex<HashMap<String, String>>> {
    Arc::new(Mutex::new(HashMap::new()))
}

fn stub_load(
    store: &Arc<Mutex<HashMap<String, String>>>,
) -> impl Fn(&str, &str) -> Result<String, String> + Send + Sync {
    let store = Arc::clone(store);
    move |bucket: &str, key: &str| -> Result<String, String> {
        let map = store.lock().map_err(|_| "stub drive poisoned".to_string())?;
        if key.ends_with('/') {
            let prefix = format!("{bucket}/{key}");
            let mut names: Vec<String> = map
                .keys()
                .filter_map(|stored| stored.strip_prefix(&prefix).map(str::to_string))
                .filter(|name| !name.is_empty() && !name.contains('/'))
                .collect();
            names.sort();
            return Ok(names.join("\n"));
        }
        map.get(&format!("{bucket}/{key}"))
            .cloned()
            .ok_or_else(|| format!("missing object {key}"))
    }
}

fn stub_write(
    store: &Arc<Mutex<HashMap<String, String>>>,
) -> impl Fn(&str, &str, &[u8], &str) -> Result<(), String> + Send + Sync {
    let store = Arc::clone(store);
    move |bucket: &str, key: &str, data: &[u8], _content_type: &str| -> Result<(), String> {
        let text = String::from_utf8(data.to_vec()).map_err(|_| "not utf8".to_string())?;
        let mut map = store.lock().map_err(|_| "stub drive poisoned".to_string())?;
        map.insert(format!("{bucket}/{key}"), text);
        Ok(())
    }
}

fn verify_fixture(document: &str, expected_enabled: bool) -> Result<PluginManifest, String> {
    let manifest = parse_manifest(document)?;
    assert_eq!(manifest.enabled, expected_enabled);
    let canonical = manifest.canonical_json_without_signature()?;
    let signature = match manifest.signature.as_deref() {
        Some(signature) => signature,
        None => return Err("fixture manifest has no signature".to_string()),
    };
    botcorepkg::plugin::verify_manifest_signature_with_hex_key(
        &canonical,
        signature,
        TEST_PLUGIN_SIGNING_KEY_HEX,
    )
    .map_err(|error| error.to_string())?;
    Ok(manifest)
}

#[test]
fn committed_fixtures_verify_and_cover_enabled_disabled_and_invalid() -> Result<(), String> {
    let enabled = verify_fixture(SAMPLE_ENABLED_FIXTURE, true)?;
    let disabled = verify_fixture(SAMPLE_DISABLED_FIXTURE, false)?;
    assert_eq!(enabled.name, "sample-crm");
    assert_eq!(disabled.name, "sample-notes");
    assert_eq!(enabled.functions.len(), 1);
    assert_eq!(disabled.functions.len(), 1);

    let invalid = parse_manifest(SAMPLE_INVALID_FIXTURE)?;
    let canonical = invalid.canonical_json_without_signature()?;
    let signature = match invalid.signature.as_deref() {
        Some(signature) => signature,
        None => return Err("invalid fixture has no signature".to_string()),
    };
    assert!(
        botcorepkg::plugin::verify_manifest_signature_with_hex_key(
            &canonical,
            signature,
            TEST_PLUGIN_SIGNING_KEY_HEX,
        )
        .is_err(),
        "invalid fixture must fail signature verification"
    );

    let metadata: serde_json::Value =
        serde_json::from_str(SAMPLE_PLUGIN_FIXTURE_METADATA).map_err(|e| e.to_string())?;
    assert_eq!(
        metadata.get("test_signing_key_hex").and_then(|v| v.as_str()),
        Some(TEST_PLUGIN_SIGNING_KEY_HEX)
    );
    assert_eq!(
        metadata
            .get("objects")
            .and_then(|v| v.as_array())
            .map(|items| items.len()),
        Some(3)
    );
    Ok(())
}

#[test]
fn loader_accepts_the_two_signed_fixtures_and_rejects_invalid() -> Result<(), String> {
    let store = drive_store();
    let load = stub_load(&store);
    let write = stub_write(&store);
    let report = seed_sample_plugins("sample-bucket", &load, &write, TEST_PLUGIN_SIGNING_KEY_HEX)?;
    assert_eq!(report.written.len(), 3);
    assert!(report.skipped.is_empty());

    let loader: crate::LoadFromDriveFn = Arc::new(stub_load(&store));
    let loaded = load_manifests_from_drive_with_key(
        "sample-bucket",
        &loader,
        TEST_PLUGIN_SIGNING_KEY_HEX,
    )?;
    assert_eq!(loaded.len(), 2, "invalid signature manifest must not load");
    let enabled = loaded
        .iter()
        .find(|entry| entry.manifest.name == "sample-crm")
        .ok_or_else(|| "enabled sample missing".to_string())?;
    let disabled = loaded
        .iter()
        .find(|entry| entry.manifest.name == "sample-notes")
        .ok_or_else(|| "disabled sample missing".to_string())?;
    assert!(enabled.manifest.enabled);
    assert!(!disabled.manifest.enabled);
    assert!(!loaded.iter().any(|entry| entry.manifest.name == "sample-invalid"));
    Ok(())
}

#[test]
fn seed_is_idempotent_preserves_state_and_is_bucket_scoped() -> Result<(), String> {
    let store = drive_store();
    let load = stub_load(&store);
    let write = stub_write(&store);

    let bucket = "sample-branch.gbai";
    let first = seed_sample_plugins(bucket, &load, &write, TEST_PLUGIN_SIGNING_KEY_HEX)?;
    assert_eq!(first.bucket, bucket);
    assert_eq!(
        first.written,
        vec![
            "plugins/sample-crm.json".to_string(),
            "plugins/sample-notes.json".to_string(),
            "plugins/invalid-signature.json".to_string(),
        ]
    );
    {
        let map = store.lock().map_err(|_| "poisoned".to_string())?;
        assert_eq!(
            map.get(&format!("{bucket}/plugins/sample-crm.json"))
                .map(|value| value.as_str()),
            Some(SAMPLE_ENABLED_FIXTURE)
        );
    }

    // Simulate an operator modifying the stored file; a rerun must keep it.
    let toggled = SAMPLE_DISABLED_FIXTURE
        .replace("sample-notes", "sample-crm")
        .replace("\"enabled\": false", "\"enabled\": true");
    {
        let mut map = store.lock().map_err(|_| "poisoned".to_string())?;
        map.insert(format!("{bucket}/plugins/sample-crm.json"), toggled.clone());
    }
    let second = seed_sample_plugins(bucket, &load, &write, TEST_PLUGIN_SIGNING_KEY_HEX)?;
    assert!(second.written.is_empty(), "rerun must not write duplicates");
    assert_eq!(second.skipped.len(), 3);
    {
        let map = store.lock().map_err(|_| "poisoned".to_string())?;
        assert_eq!(
            map.get(&format!("{bucket}/plugins/sample-crm.json")),
            Some(&toggled),
            "existing state must be preserved"
        );
    }

    let other = seed_sample_plugins(
        "other-branch.gbai",
        &load,
        &write,
        TEST_PLUGIN_SIGNING_KEY_HEX,
    )?;
    assert_eq!(other.written.len(), 3, "a fresh bucket gets its own fixtures");
    {
        let map = store.lock().map_err(|_| "poisoned".to_string())?;
        assert_eq!(
            map.get(&format!("{bucket}/plugins/sample-crm.json")),
            Some(&toggled),
            "other bucket must not touch the first scope"
        );
    }
    Ok(())
}

#[test]
fn seed_resigns_for_another_key_and_refuses_empty_inputs() -> Result<(), String> {
    let store = drive_store();
    let load = stub_load(&store);
    let write = stub_write(&store);
    let alt_key = "616c742d7369676e696e672d6b6579";
    let report = seed_sample_plugins("alt-bucket", &load, &write, alt_key)?;
    assert_eq!(report.written.len(), 3);

    let loader: crate::LoadFromDriveFn = Arc::new(stub_load(&store));
    let loaded = load_manifests_from_drive_with_key("alt-bucket", &loader, alt_key)?;
    assert_eq!(loaded.len(), 2);
    let old = load_manifests_from_drive_with_key(
        "alt-bucket",
        &loader,
        TEST_PLUGIN_SIGNING_KEY_HEX,
    )?;
    assert!(old.is_empty(), "fixtures signed for alt key must not verify with test key");

    assert!(seed_sample_plugins("", &load, &write, alt_key).is_err());
    assert!(seed_sample_plugins("alt-bucket", &load, &write, "  ").is_err());
    assert!(seed_sample_plugins("alt-bucket", &load, &write, "zz").is_err());
    Ok(())
}

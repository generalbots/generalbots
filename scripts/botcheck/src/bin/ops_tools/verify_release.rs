use super::util::{
    normalize_long_equals, py_list_repr, py_repr_str, py_repr_value, py_str_value, py_truthy,
    sha256_file, take_value, TempDir,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const METADATA_FILES: [&str; 9] = [
    "MANIFEST.json",
    "SHA256SUMS",
    "SHA256SUMS-linux",
    "SHA256SUMS-os",
    "SHA256SUMS-payload",
    "SHA256SUMS-drive-bin",
    "SHA256SUMS-pythonbox",
    "SHA256SUMS-update",
    "SHA256SUMS-mobile",
];

fn parse_sums(path: &Path) -> Result<HashMap<String, String>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    let mut sums = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut split = line.splitn(2, char::is_whitespace);
        let digest = split.next().unwrap_or("");
        let rest = split.next().map(|s| s.trim()).unwrap_or("");
        if rest.is_empty() {
            return Err(format!(
                "{}: malformed checksum line: {}",
                path.display(),
                py_repr_str(raw)
            ));
        }
        let name = rest.trim_start_matches('*').trim().to_string();
        if digest.len() != 64 {
            return Err(format!(
                "{}: not a SHA-256 digest: {}",
                path.display(),
                py_repr_str(digest)
            ));
        }
        sums.insert(name, digest.to_lowercase());
    }
    Ok(sums)
}

fn load_json(path: &Path, label: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read {} {}: {}", label, path.display(), e))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("cannot read {} {}: {}", label, path.display(), e))?;
    if !value.is_object() {
        return Err(format!(
            "{} {} must contain a JSON object",
            label,
            path.display()
        ));
    }
    Ok(value)
}

struct VerifyOpts<'a> {
    tag: Option<&'a str>,
    commit: Option<&'a str>,
    allow_unlisted: HashSet<String>,
    ref_: Option<&'a str>,
    repository: Option<&'a str>,
    run_id: Option<&'a str>,
    run_attempt: Option<&'a str>,
    tested_path: Option<&'a Path>,
    allow_unlisted_suffix: Vec<String>,
    allow_extra: HashSet<String>,
}

fn json_number_eq_int(value: &Value, actual: u64) -> bool {
    match value {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i >= 0 && i as u64 == actual
            } else if let Some(f) = n.as_f64() {
                f == actual as f64
            } else {
                false
            }
        }
        Value::Bool(v) => (*v && actual == 1) || (!*v && actual == 0),
        _ => false,
    }
}

fn verify(
    dist: &Path,
    manifest_path: &Path,
    opts: &VerifyOpts,
) -> Result<Vec<String>, String> {
    let mut errors: Vec<String> = Vec::new();
    let manifest = load_json(manifest_path, "manifest")?;
    let assets = match manifest.get("assets").and_then(Value::as_object) {
        Some(assets) if !assets.is_empty() => assets,
        _ => return Err("manifest has no `assets` object".to_string()),
    };
    let expected_fields = [
        ("release", opts.tag),
        ("commit", opts.commit),
        ("ref", opts.ref_),
        ("repository", opts.repository),
        ("run_id", opts.run_id),
        ("run_attempt", opts.run_attempt),
    ];
    for (field, expected) in expected_fields {
        if let Some(expected) = expected {
            let stated = manifest.get(field).cloned().unwrap_or(Value::Null);
            if py_str_value(&stated) != expected {
                errors.push(format!(
                    "manifest {} {} does not match promotion {} {}",
                    field,
                    py_repr_value(&stated),
                    field,
                    py_repr_str(expected)
                ));
            }
        }
    }
    let mut tested_assets: Map<String, Value> = Map::new();
    if let Some(tested_path) = opts.tested_path {
        let tested = load_json(tested_path, "tested record")?;
        for field in ["release", "commit", "ref", "run_id", "run_attempt"] {
            let value = tested.get(field).cloned().unwrap_or(Value::Null);
            if !py_truthy(&value) {
                errors.push(format!("TESTED.json does not name the {}", field));
            }
        }
        let expected_manifest = [
            ("release", opts.tag, manifest.get("release")),
            ("commit", opts.commit, manifest.get("commit")),
            ("ref", opts.ref_, manifest.get("ref")),
            ("run_id", opts.run_id, manifest.get("run_id")),
            ("run_attempt", opts.run_attempt, manifest.get("run_attempt")),
        ];
        for (field, explicit, fallback) in expected_manifest {
            let expected = match explicit {
                Some(value) => Some(Value::String(value.to_string())),
                None => match fallback {
                    Some(value) if value.is_null() => None,
                    Some(value) => Some(value.clone()),
                    None => None,
                },
            };
            if let Some(expected) = expected {
                let stated = tested.get(field).cloned().unwrap_or(Value::Null);
                if py_str_value(&stated) != py_str_value(&expected) {
                    errors.push(format!(
                        "TESTED.json {} {} does not match promotion {} {}",
                        field,
                        py_repr_value(&stated),
                        field,
                        py_repr_value(&expected)
                    ));
                }
            }
        }
        match tested.get("assets").and_then(Value::as_object) {
            Some(stated_assets) if !stated_assets.is_empty() => {
                tested_assets = stated_assets.clone();
                for (name, digest) in &tested_assets {
                    let path = dist.join(name);
                    if !path.is_file() {
                        errors.push(format!("tested asset {} is missing from {}", name, dist.display()));
                        continue;
                    }
                    let expected = py_str_value(digest).to_lowercase();
                    if expected.chars().count() != 64
                        || !expected
                            .chars()
                            .all(|c| c.is_ascii_hexdigit() && (c.is_ascii_digit() || c.is_ascii_lowercase()))
                    {
                        errors.push(format!(
                            "tested asset {} has no SHA-256 in TESTED.json",
                            name
                        ));
                        continue;
                    }
                    let actual = sha256_file(&path)?;
                    if actual != expected {
                        errors.push(format!(
                            "{}: tested build SHA-256 {} does not match record {}",
                            name, actual, expected
                        ));
                    }
                    match assets.get(name) {
                        Some(Value::Object(meta)) => {
                            let manifest_sha = meta
                                .get("sha256")
                                .map(py_str_value)
                                .unwrap_or_default()
                                .to_lowercase();
                            if manifest_sha != expected {
                                errors.push(format!(
                                    "tested asset {} digest disagrees with MANIFEST.json",
                                    name
                                ));
                            }
                        }
                        _ => {
                            errors.push(format!(
                                "tested asset {} is not covered by MANIFEST.json",
                                name
                            ));
                        }
                    }
                }
            }
            _ => errors.push("TESTED.json has no `assets` object".to_string()),
        }
        let aliases_obj: Option<&Map<String, Value>> = match tested.get("aliases") {
            Some(value) if py_truthy(value) => match value.as_object() {
                Some(obj) => Some(obj),
                None => {
                    errors.push("TESTED.json `aliases` must be an object".to_string());
                    None
                }
            },
            _ => None,
        };
        if let Some(aliases) = aliases_obj {
            for (alias, source_value) in aliases {
                let source = source_value.as_str().unwrap_or("");
                let expected = tested_assets.get(source).and_then(Value::as_str);
                let path = dist.join(alias);
                match expected {
                    Some(expected) if path.is_file() => {
                        let actual = sha256_file(&path)?;
                        if actual != expected.to_lowercase() {
                            errors.push(format!(
                                "alias {} does not match tested build {}",
                                alias, source
                            ));
                        }
                    }
                    _ => {
                        errors.push(format!(
                            "tested alias {} is missing or has no tested source",
                            alias
                        ));
                    }
                }
            }
        }
    }
    let listed: HashSet<String> = assets.keys().cloned().collect();
    for (name, meta_value) in assets {
        let path = dist.join(name);
        if !path.is_file() {
            errors.push(format!(
                "manifest lists {}, but the file is missing",
                name
            ));
            continue;
        }
        let meta = match meta_value.as_object() {
            Some(meta) => meta,
            None => {
                errors.push(format!("{}: manifest entry is not an object", name));
                continue;
            }
        };
        let actual_size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if let Some(expected_size) = meta.get("size") {
            if !expected_size.is_null()
                && !json_number_eq_int(expected_size, actual_size)
            {
                errors.push(format!(
                    "{}: size {} does not match manifest {}",
                    name,
                    actual_size,
                    py_str_value(expected_size)
                ));
            }
        }
        let expected = meta
            .get("sha256")
            .map(py_str_value)
            .unwrap_or_default()
            .to_lowercase();
        if expected.chars().count() != 64 {
            errors.push(format!("{}: manifest digest is not a SHA-256", name));
            continue;
        }
        let actual = sha256_file(&path)?;
        if actual != expected {
            errors.push(format!(
                "{}: SHA-256 {} does not match manifest {}",
                name, actual, expected
            ));
        }
    }
    let mut on_disk: HashSet<String> = HashSet::new();
    let entries = fs::read_dir(dist).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !METADATA_FILES.contains(&name.as_str()) {
            on_disk.insert(name);
        }
    }
    let suffixes = &opts.allow_unlisted_suffix;
    let mut unlisted: Vec<String> = on_disk
        .iter()
        .filter(|name| {
            !listed.contains(*name)
                && !opts.allow_unlisted.contains(*name)
                && !opts.allow_extra.contains(*name)
                && !(!suffixes.is_empty()
                    && suffixes.iter().any(|suffix| name.ends_with(suffix)))
        })
        .cloned()
        .collect();
    unlisted.sort();
    if !unlisted.is_empty() {
        errors.push(format!(
            "files not covered by the manifest: {}",
            py_list_repr(&unlisted)
        ));
    }
    let mut missing_allowed: Vec<String> = opts
        .allow_unlisted
        .iter()
        .filter(|name| !on_disk.contains(*name))
        .cloned()
        .collect();
    missing_allowed.sort();
    if !missing_allowed.is_empty() {
        errors.push(format!(
            "allowed metadata files are missing: {}",
            py_list_repr(&missing_allowed)
        ));
    }
    let sums_path = dist.join("SHA256SUMS");
    if sums_path.is_file() {
        let sums = parse_sums(&sums_path)?;
        let mut union: BTreeSet<String> = listed.iter().cloned().collect();
        for name in &opts.allow_unlisted {
            union.insert(name.clone());
        }
        for name in &union {
            if sums.contains_key(name) && assets.contains_key(name) {
                let manifest_sha = assets
                    .get(name)
                    .and_then(|meta| meta.get("sha256"))
                    .map(py_str_value)
                    .unwrap_or_default()
                    .to_lowercase();
                if sums.get(name).cloned().unwrap_or_default() != manifest_sha {
                    errors.push(format!(
                        "SHA256SUMS disagrees with MANIFEST.json for {}",
                        name
                    ));
                }
            }
        }
        let mut absent: Vec<String> = union
            .iter()
            .filter(|name| !sums.contains_key(*name))
            .cloned()
            .collect();
        absent.sort();
        if !absent.is_empty() {
            errors.push(format!(
                "SHA256SUMS does not cover: {}",
                py_list_repr(&absent)
            ));
        }
    } else {
        errors.push(
            "SHA256SUMS is missing; the combined checksum record is required".to_string(),
        );
    }
    Ok(errors)
}

fn write_json_file(path: &Path, value: &Value) -> Result<(), String> {
    fs::write(path, serde_json::to_string(value).unwrap_or_default()).map_err(|e| e.to_string())
}

fn default_tested(asset_name: &str, digest: &str) -> Value {
    let mut assets = Map::new();
    assets.insert(asset_name.to_string(), Value::String(digest.to_string()));
    json!({
        "schema": 1,
        "release": "v7.0.40",
        "commit": "abc123",
        "ref": "refs/tags/v7.0.40",
        "run_id": "42",
        "run_attempt": "1",
        "job": "linux",
        "test": "first-run-provision",
        "assets": Value::Object(assets),
    })
}

fn single_map(key: &str, value: Value) -> Value {
    let mut map = Map::new();
    map.insert(key.to_string(), value);
    Value::Object(map)
}

fn set_key(value: &mut Value, key: &str, item: Value) {
    if let Some(obj) = value.as_object_mut() {
        obj.insert(key.to_string(), item);
    }
}

fn verify_case(
    dist: &Path,
    manifest_path: &Path,
    tag: &str,
    commit: &str,
    ref_: &str,
    run_id: &str,
    tested: &Path,
    suffixes: Vec<String>,
    extra: HashSet<String>,
) -> Result<Vec<String>, String> {
    let mut allow_unlisted = HashSet::new();
    allow_unlisted.insert("sbom.cyclonedx.json".to_string());
    let opts = VerifyOpts {
        tag: Some(tag),
        commit: Some(commit),
        allow_unlisted,
        ref_: Some(ref_),
        repository: Some("generalbots/generalbots"),
        run_id: Some(run_id),
        run_attempt: Some("1"),
        tested_path: Some(tested),
        allow_unlisted_suffix: suffixes,
        allow_extra: extra,
    };
    verify(dist, manifest_path, &opts)
}

fn expect_ok(label: &str, errors: Vec<String>) -> Result<(), String> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} should verify: {}",
            label,
            py_list_repr(&errors)
        ))
    }
}

fn expect_fail(label: &str, errors: &[String], needle: &str) -> Result<(), String> {
    if errors.iter().any(|e| e.contains(needle)) {
        Ok(())
    } else {
        Err(format!(
            "{} should fail with {}: {}",
            label,
            py_repr_str(needle),
            py_list_repr(errors)
        ))
    }
}

fn stage_fixture(
    directory: &Path,
    asset_name: &str,
    tag: &str,
    commit: &str,
    run_id: &str,
    payload: &[u8],
) -> Result<(PathBuf, PathBuf), String> {
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let asset = directory.join(asset_name);
    fs::write(&asset, payload).map_err(|e| e.to_string())?;
    let digest = sha256_file(&asset)?;
    let mut assets_map = Map::new();
    assets_map.insert(
        asset_name.to_string(),
        json!({"sha256": digest.clone(), "size": payload.len()}),
    );
    let manifest = json!({
        "schema": 1,
        "release": tag,
        "commit": commit,
        "ref": format!("refs/tags/{}", tag),
        "repository": "generalbots/generalbots",
        "run_id": run_id,
        "run_attempt": "1",
        "assets": Value::Object(assets_map),
    });
    let manifest_path = directory.join("MANIFEST.json");
    write_json_file(&manifest_path, &manifest)?;
    fs::write(
        directory.join("SHA256SUMS"),
        format!("{}  {}\n", digest, asset_name),
    )
    .map_err(|e| e.to_string())?;
    let parent = directory.parent().unwrap_or(directory);
    let dir_name = directory
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let tested_path = parent.join(format!("{}-TESTED.json", dir_name));
    let tested = json!({
        "schema": 1,
        "release": tag,
        "commit": commit,
        "ref": format!("refs/tags/{}", tag),
        "run_id": run_id,
        "run_attempt": "1",
        "job": "linux",
        "test": "first-run-provision",
        "assets": single_map(asset_name, Value::String(digest.clone())),
    });
    write_json_file(&tested_path, &tested)?;
    Ok((manifest_path, tested_path))
}

fn self_test() -> Result<(), String> {
    let tmp = TempDir::new("gb-verify-release-").map_err(|e| e.to_string())?;
    let dist = tmp.path().join("dist");
    fs::create_dir_all(&dist).map_err(|e| e.to_string())?;
    let asset_name = "generalbots-linux-x86_64.tar.gz";
    let asset = dist.join(asset_name);
    fs::write(&asset, b"release payload").map_err(|e| e.to_string())?;
    let extra_name = "sbom.cyclonedx.json";
    let extra = dist.join(extra_name);
    fs::write(&extra, b"{}").map_err(|e| e.to_string())?;
    let asset_digest = sha256_file(&asset)?;
    let asset_size = fs::metadata(&asset).map(|m| m.len()).unwrap_or(0);
    let manifest = json!({
        "schema": 1,
        "release": "v7.0.40",
        "commit": "abc123",
        "ref": "refs/tags/v7.0.40",
        "repository": "generalbots/generalbots",
        "run_id": "42",
        "run_attempt": "1",
        "assets": single_map(asset_name, json!({
            "sha256": asset_digest.clone(),
            "size": asset_size,
        })),
    });
    let manifest_path = dist.join("MANIFEST.json");
    write_json_file(&manifest_path, &manifest)?;
    let extra_digest = sha256_file(&extra)?;
    fs::write(
        dist.join("SHA256SUMS"),
        format!(
            "{}  {}\n{}  {}\n",
            asset_digest,
            asset_name,
            extra_digest,
            extra_name
        ),
    )
    .map_err(|e| e.to_string())?;
    let tested = tmp.path().join("TESTED.json");
    write_json_file(&tested, &default_tested(asset_name, &asset_digest))?;
    let default_run = |tag: &str, commit: &str| -> Result<Vec<String>, String> {
        verify_case(
            &dist,
            &manifest_path,
            tag,
            commit,
            "refs/tags/v7.0.40",
            "42",
            &tested,
            Vec::new(),
            HashSet::new(),
        )
    };
    expect_ok("clean tested artifact", default_run("v7.0.40", "abc123")?)?;
    let mut record = default_tested(asset_name, &asset_digest);
    set_key(
        &mut record,
        "aliases",
        single_map(asset_name, Value::String(asset_name.to_string())),
    );
    write_json_file(&tested, &record)?;
    expect_ok("tested alias copy", default_run("v7.0.40", "abc123")?)?;
    let mut record = default_tested(asset_name, &asset_digest);
    set_key(
        &mut record,
        "aliases",
        single_map("missing.tar.gz", Value::String(asset_name.to_string())),
    );
    write_json_file(&tested, &record)?;
    expect_fail(
        "missing tested alias",
        &default_run("v7.0.40", "abc123")?,
        "tested alias",
    )?;
    write_json_file(&tested, &default_tested(asset_name, &asset_digest))?;
    expect_fail(
        "wrong tag",
        &default_run("v7.0.41", "abc123")?,
        "does not match promotion release",
    )?;
    expect_fail(
        "wrong commit",
        &default_run("v7.0.40", "def456")?,
        "does not match promotion commit",
    )?;
    let wrong_ref = verify_case(
        &dist,
        &manifest_path,
        "v7.0.40",
        "abc123",
        "refs/heads/main",
        "42",
        &tested,
        Vec::new(),
        HashSet::new(),
    )?;
    expect_fail("wrong ref", &wrong_ref, "does not match promotion ref")?;
    let wrong_run = verify_case(
        &dist,
        &manifest_path,
        "v7.0.40",
        "abc123",
        "refs/tags/v7.0.40",
        "99",
        &tested,
        Vec::new(),
        HashSet::new(),
    )?;
    expect_fail("wrong run", &wrong_run, "does not match promotion run_id")?;
    let mut record = default_tested(asset_name, &asset_digest);
    set_key(&mut record, "release", json!("v7.0.41"));
    write_json_file(&tested, &record)?;
    expect_fail(
        "tested tag drift",
        &default_run("v7.0.40", "abc123")?,
        "TESTED.json release",
    )?;
    let mut record = default_tested(asset_name, &asset_digest);
    set_key(&mut record, "run_id", json!("99"));
    write_json_file(&tested, &record)?;
    expect_fail(
        "tested run drift",
        &default_run("v7.0.40", "abc123")?,
        "TESTED.json run_id",
    )?;
    let mut record = default_tested(asset_name, &asset_digest);
    set_key(
        &mut record,
        "assets",
        single_map(asset_name, Value::String("0".repeat(64))),
    );
    write_json_file(&tested, &record)?;
    expect_fail(
        "tested digest drift",
        &default_run("v7.0.40", "abc123")?,
        "tested build SHA-256",
    )?;
    write_json_file(&tested, &default_tested(asset_name, &asset_digest))?;
    fs::write(&asset, b"tampered").map_err(|e| e.to_string())?;
    expect_fail(
        "tampered bytes",
        &default_run("v7.0.40", "abc123")?,
        "SHA-256",
    )?;
    fs::write(&asset, b"release payload").map_err(|e| e.to_string())?;
    write_json_file(&tested, &default_tested(asset_name, &asset_digest))?;
    let ghost = dist.join("ghost.bin");
    fs::write(&ghost, b"not tested").map_err(|e| e.to_string())?;
    let ghost_digest = sha256_file(&ghost)?;
    let mut record = default_tested(asset_name, &asset_digest);
    let mut ghost_assets = Map::new();
    ghost_assets.insert(asset_name.to_string(), Value::String(asset_digest.clone()));
    ghost_assets.insert("ghost.bin".to_string(), Value::String(ghost_digest));
    set_key(&mut record, "assets", Value::Object(ghost_assets));
    write_json_file(&tested, &record)?;
    expect_fail(
        "tested file outside manifest",
        &default_run("v7.0.40", "abc123")?,
        "not covered by MANIFEST.json",
    )?;
    let _ = fs::remove_file(&ghost);
    write_json_file(&tested, &default_tested(asset_name, &asset_digest))?;
    let unlisted = dist.join("unlisted.bin");
    fs::write(&unlisted, b"not in manifest").map_err(|e| e.to_string())?;
    expect_fail(
        "unlisted file",
        &default_run("v7.0.40", "abc123")?,
        "not covered by the manifest",
    )?;
    let _ = fs::remove_file(&unlisted);
    let sidecar = dist.join(format!("{}.sig", asset_name));
    fs::write(&sidecar, b"signature").map_err(|e| e.to_string())?;
    expect_fail(
        "sidecar without permission",
        &default_run("v7.0.40", "abc123")?,
        "not covered by the manifest",
    )?;
    let mut suffixes = Vec::new();
    suffixes.push(".sig".to_string());
    let allowed_sidecar = verify_case(
        &dist,
        &manifest_path,
        "v7.0.40",
        "abc123",
        "refs/tags/v7.0.40",
        "42",
        &tested,
        suffixes,
        HashSet::new(),
    )?;
    expect_ok("sidecar allowed", allowed_sidecar)?;
    let _ = fs::remove_file(&sidecar);
    let trust = dist.join("provenance.slsa.json");
    fs::write(&trust, b"{}").map_err(|e| e.to_string())?;
    expect_fail(
        "trust file without permission",
        &default_run("v7.0.40", "abc123")?,
        "not covered by the manifest",
    )?;
    let mut extra_allowed = HashSet::new();
    extra_allowed.insert("provenance.slsa.json".to_string());
    let allowed_trust = verify_case(
        &dist,
        &manifest_path,
        "v7.0.40",
        "abc123",
        "refs/tags/v7.0.40",
        "42",
        &tested,
        Vec::new(),
        extra_allowed,
    )?;
    expect_ok("trust file allowed", allowed_trust)?;
    let _ = fs::remove_file(&trust);
    let previous = tmp.path().join("previous");
    let (previous_manifest, previous_tested) = stage_fixture(
        &previous,
        asset_name,
        "v7.0.39",
        "old123",
        "41",
        b"previously verified payload",
    )?;
    let rollback = |tested_path: &Path| -> Result<Vec<String>, String> {
        let opts = VerifyOpts {
            tag: Some("v7.0.39"),
            commit: Some("old123"),
            allow_unlisted: HashSet::new(),
            ref_: Some("refs/tags/v7.0.39"),
            repository: Some("generalbots/generalbots"),
            run_id: Some("41"),
            run_attempt: Some("1"),
            tested_path: Some(tested_path),
            allow_unlisted_suffix: Vec::new(),
            allow_extra: HashSet::new(),
        };
        verify(&previous, &previous_manifest, &opts)
    };
    expect_ok(
        "rollback to an already verified release",
        rollback(&previous_tested)?,
    )?;
    fs::write(previous.join(asset_name), b"rebuilt payload").map_err(|e| e.to_string())?;
    expect_fail(
        "rebuilt artifact cannot reuse a prior approval",
        &rollback(&previous_tested)?,
        "SHA-256",
    )?;
    fs::write(
        dist.join("SHA256SUMS"),
        format!(
            "{}  {}\n{}  {}\n",
            "0".repeat(64),
            asset_name,
            extra_digest,
            extra_name
        ),
    )
    .map_err(|e| e.to_string())?;
    expect_fail(
        "checksum drift",
        &default_run("v7.0.40", "abc123")?,
        "disagrees with MANIFEST.json",
    )?;
    Ok(())
}

pub fn verify_release_artifact_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let mut dist: Option<PathBuf> = None;
    let mut manifest: Option<PathBuf> = None;
    let mut tag: Option<String> = None;
    let mut commit: Option<String> = None;
    let mut ref_: Option<String> = None;
    let mut repository: Option<String> = None;
    let mut run_id: Option<String> = None;
    let mut run_attempt: Option<String> = None;
    let mut tested: Option<PathBuf> = None;
    let mut allow_unlisted: HashSet<String> = HashSet::new();
    let mut allow_unlisted_suffix: Vec<String> = Vec::new();
    let mut allow_extra: HashSet<String> = HashSet::new();
    let mut self_test_flag = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--self-test" => self_test_flag = true,
            "--dist" => match take_value(&args, &mut i, arg) {
                Ok(v) => dist = Some(PathBuf::from(v)),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--manifest" => match take_value(&args, &mut i, arg) {
                Ok(v) => manifest = Some(PathBuf::from(v)),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--tag" => match take_value(&args, &mut i, arg) {
                Ok(v) => tag = Some(v),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--commit" => match take_value(&args, &mut i, arg) {
                Ok(v) => commit = Some(v),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--ref" => match take_value(&args, &mut i, arg) {
                Ok(v) => ref_ = Some(v),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--repository" => match take_value(&args, &mut i, arg) {
                Ok(v) => repository = Some(v),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--run-id" => match take_value(&args, &mut i, arg) {
                Ok(v) => run_id = Some(v),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--run-attempt" => match take_value(&args, &mut i, arg) {
                Ok(v) => run_attempt = Some(v),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--tested" => match take_value(&args, &mut i, arg) {
                Ok(v) => tested = Some(PathBuf::from(v)),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--allow-unlisted" => match take_value(&args, &mut i, arg) {
                Ok(v) => { allow_unlisted.insert(v); }
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--allow-unlisted-suffix" => match take_value(&args, &mut i, arg) {
                Ok(v) => allow_unlisted_suffix.push(v),
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            "--allow-extra" => match take_value(&args, &mut i, arg) {
                Ok(v) => { allow_extra.insert(v); }
                Err(msg) => { eprintln!("verify_release_artifact.py: error: {}", msg); return 2; }
            },
            _ => {
                eprintln!("verify_release_artifact.py: error: unrecognized arguments: {}", arg);
                return 2;
            }
        }
        i += 1;
    }
    if self_test_flag {
        return match self_test() {
            Ok(()) => {
                println!("verify_release_artifact: self-test ok");
                0
            }
            Err(error) => {
                eprintln!("{}", error);
                1
            }
        };
    }
    let mut missing: Vec<&str> = Vec::new();
    if dist.is_none() {
        missing.push("--dist");
    }
    if tag.as_deref().map(|s| s.is_empty()).unwrap_or(true) {
        missing.push("--tag");
    }
    if commit.as_deref().map(|s| s.is_empty()).unwrap_or(true) {
        missing.push("--commit");
    }
    if tested.is_none() {
        missing.push("--tested");
    }
    if !missing.is_empty() {
        eprintln!(
            "error: {} required; refusing to promote without a tested build",
            missing.join(", ")
        );
        return 2;
    }
    let dist_path = match dist {
        Some(path) => path,
        None => return 2,
    };
    let manifest_path = manifest.unwrap_or_else(|| dist_path.join("MANIFEST.json"));
    let tested_path = match tested {
        Some(path) => path,
        None => return 2,
    };
    let opts = VerifyOpts {
        tag: tag.as_deref(),
        commit: commit.as_deref(),
        allow_unlisted,
        ref_: ref_.as_deref(),
        repository: repository.as_deref(),
        run_id: run_id.as_deref(),
        run_attempt: run_attempt.as_deref(),
        tested_path: Some(tested_path.as_path()),
        allow_unlisted_suffix,
        allow_extra,
    };
    let errors = match verify(&dist_path, &manifest_path, &opts) {
        Ok(errors) => errors,
        Err(error) => {
            eprintln!("error: {}", error);
            return 2;
        }
    };
    if !errors.is_empty() {
        for error in &errors {
            eprintln!("::error::{}", error);
        }
        eprintln!(
            "refusing to promote: {} artifact mismatch(es)",
            errors.len()
        );
        return 1;
    }
    println!(
        "verified {} against {}",
        manifest_path.display(),
        dist_path.display()
    );
    0
}

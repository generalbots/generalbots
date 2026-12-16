use super::util::{
    normalize_long_equals, py_repr_str, py_str_value, sha256_bytes, sha256_file, take_value,
    TempDir,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const STATEMENT_TYPE: &str = "https://in-toto.io/Statement/v1";
const SLSA_TYPE: &str = "https://slsa.dev/provenance/v1";
const CYCLONEDX_FORMAT: &str = "CycloneDX";
const REQUIRED_ECOSYSTEMS: [&str; 3] = ["pkg:cargo/", "pkg:npm/", "pkg:pypi/"];
const SIDECARS: [&str; 3] = [".sig", ".pem", ".bundle"];

struct ProvArgs {
    manifest: String,
    out: String,
    commit: String,
    git_ref: String,
    repository: String,
    server_url: String,
    run_id: String,
    run_attempt: String,
    tag: String,
    workflow_ref: String,
    started_on: String,
}

fn utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hour, minute, second
    )
}

fn read_json(path: &Path, label: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("{}: cannot read {}: {}", label, path.display(), e))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{}: cannot read {}: {}", label, path.display(), e))?;
    if !value.is_object() {
        return Err(format!(
            "{}: {} must contain a JSON object",
            label,
            path.display()
        ));
    }
    Ok(value)
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    }
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| format!("cannot write {}: {}", path.display(), e))?
        + "\n";
    fs::write(path, text).map_err(|e| format!("cannot write {}: {}", path.display(), e))
}

fn manifest_assets(manifest: &Value) -> Result<BTreeMap<String, String>, String> {
    let assets = match manifest.get("assets").and_then(Value::as_object) {
        Some(assets) if !assets.is_empty() => assets,
        _ => return Err("MANIFEST.json has no assets".to_string()),
    };
    let mut result = BTreeMap::new();
    for (name, entry) in assets {
        let sha = entry
            .as_object()
            .and_then(|o| o.get("sha256"))
            .and_then(Value::as_str);
        match sha {
            Some(value) => {
                result.insert(name.clone(), value.to_lowercase());
            }
            None => {
                return Err(format!(
                    "MANIFEST.json asset {} has no sha256",
                    py_repr_str(name)
                ))
            }
        }
    }
    Ok(result)
}

fn env_value(names: &[&str], default: &str) -> String {
    for name in names {
        if let Ok(value) = env::var(name) {
            if !value.is_empty() {
                return value;
            }
        }
    }
    default.to_string()
}

fn manifest_str(manifest: &Value, key: &str) -> String {
    match manifest.get(key) {
        Some(value) => py_str_value(value),
        None => String::new(),
    }
}

fn obj_get_str(obj: Option<&Map<String, Value>>, key: &str, default: &str) -> String {
    match obj.and_then(|o| o.get(key)) {
        Some(value) => py_str_value(value),
        None => default.to_string(),
    }
}

fn value_equals_str(value: Option<&Value>, expected: &str) -> bool {
    match value {
        Some(Value::String(s)) => s == expected,
        _ => false,
    }
}

fn build_provenance(args: &ProvArgs) -> Result<Value, String> {
    let manifest = read_json(Path::new(&args.manifest), "MANIFEST.json")?;
    let assets = manifest_assets(&manifest)?;
    let commit = if args.commit.is_empty() { manifest_str(&manifest, "commit") } else { args.commit.clone() };
    let git_ref = if args.git_ref.is_empty() { manifest_str(&manifest, "ref") } else { args.git_ref.clone() };
    let repository = if args.repository.is_empty() {
        env_value(&["GITHUB_REPOSITORY"], "")
    } else {
        args.repository.clone()
    };
    let server = if args.server_url.is_empty() {
        env_value(&["GITHUB_SERVER_URL"], "https://github.com")
    } else {
        args.server_url.clone()
    };
    let run_id = if args.run_id.is_empty() {
        env_value(&["GITHUB_RUN_ID"], "")
    } else {
        args.run_id.clone()
    };
    let attempt = if args.run_attempt.is_empty() {
        env_value(&["GITHUB_RUN_ATTEMPT"], "1")
    } else {
        args.run_attempt.clone()
    };
    let tag = if args.tag.is_empty() { manifest_str(&manifest, "release") } else { args.tag.clone() };
    let event = env_value(&["GITHUB_EVENT_NAME"], "release");
    let actor = env_value(&["GITHUB_ACTOR"], "");
    let workflow_ref = if args.workflow_ref.is_empty() {
        env_value(&["GITHUB_WORKFLOW_REF"], "")
    } else {
        args.workflow_ref.clone()
    };
    for (label, value) in [
        ("commit", &commit),
        ("repository", &repository),
        ("ref", &git_ref),
        ("run_id", &run_id),
    ] {
        if value.is_empty() {
            return Err(format!(
                "provenance needs --{} (or the matching GITHUB_* env var)",
                label
            ));
        }
    }
    let builder_id = format!(
        "{}/{}/.github/workflows/release.yml@{}",
        server, repository, git_ref
    );
    let invocation = format!(
        "{}/{}/actions/runs/{}/attempts/{}",
        server, repository, run_id, attempt
    );
    let source_uri = format!("{}/{}/tree/{}", server, repository, commit);
    let subjects: Vec<Value> = assets
        .iter()
        .map(|(name, digest)| json!({"name": name, "digest": {"sha256": digest}}))
        .collect();
    let started = if args.started_on.is_empty() {
        utc_now()
    } else {
        args.started_on.clone()
    };
    let finished = utc_now();
    let workflow = if workflow_ref.is_empty() {
        format!("{}/.github/workflows/release.yml", repository)
    } else {
        workflow_ref
    };
    Ok(json!({
        "_type": STATEMENT_TYPE,
        "subject": subjects,
        "predicateType": SLSA_TYPE,
        "predicate": {
            "buildDefinition": {
                "buildType": &builder_id,
                "externalParameters": {
                    "source": {
                        "repository": &repository,
                        "ref": &git_ref,
                        "commit": &commit,
                        "tag": &tag,
                        "uri": &source_uri,
                    },
                    "workflow": &workflow,
                    "trigger": &event,
                    "run_id": &run_id,
                    "run_attempt": &attempt,
                },
                "internalParameters": {
                    "runner_os": env_value(&["RUNNER_OS"], "Linux"),
                    "github_actor": &actor,
                    "release_tag": &tag,
                },
                "resolvedDependencies": [
                    {
                        "uri": format!("git+{}/{}@{}", server, repository, commit),
                        "digest": {"gitCommit": &commit},
                    }
                ],
            },
            "runDetails": {
                "builder": {"id": &builder_id},
                "metadata": {
                    "invocationId": &invocation,
                    "startedOn": &started,
                    "finishedOn": &finished,
                    "completion": "SUCCESS",
                },
            },
        },
    }))
}

fn cmd_provenance(args: &ProvArgs) -> Result<i32, String> {
    let statement = build_provenance(args)?;
    write_json(Path::new(&args.out), &statement)?;
    let count = statement
        .get("subject")
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    let builder = statement
        .pointer("/predicate/runDetails/builder/id")
        .and_then(Value::as_str)
        .unwrap_or("");
    println!(
        "provenance: {} subjects, builder {}",
        count, builder
    );
    Ok(0)
}

fn cmd_list_assets(dir: &str, manifest_name: &str) -> Result<i32, String> {
    let base = Path::new(dir);
    let manifest = read_json(&base.join(manifest_name), "MANIFEST.json")?;
    for name in manifest_assets(&manifest)?.keys() {
        println!("{}", name);
    }
    Ok(0)
}

fn parse_checksums(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    let mut sums = BTreeMap::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let trimmed = line.trim_start();
        let mut split = trimmed.splitn(2, char::is_whitespace);
        let digest_raw = split.next().unwrap_or("");
        let rest = split.next().map(|s| s.trim()).unwrap_or("");
        if rest.is_empty() {
            return Err(format!(
                "{}: malformed checksum line: {}",
                path.display(),
                py_repr_str(line)
            ));
        }
        let mut name = rest.to_string();
        if name.starts_with('*') {
            name = name.chars().skip(1).collect();
        }
        let digest = digest_raw.to_lowercase();
        if digest.chars().count() != 64
            || !digest
                .chars()
                .all(|c| c.is_ascii_hexdigit() && (c.is_ascii_digit() || c.is_ascii_lowercase()))
        {
            return Err(format!(
                "{}: invalid SHA-256 for {}",
                path.display(),
                py_repr_str(&name)
            ));
        }
        sums.insert(name, digest);
    }
    Ok(sums)
}

fn check_sbom(base: &Path, name: &str) -> Result<(), String> {
    let sbom = read_json(&base.join(name), "SBOM")?;
    if sbom.get("bomFormat").and_then(Value::as_str) != Some(CYCLONEDX_FORMAT) {
        return Err(format!("{}: bomFormat is not {}", name, CYCLONEDX_FORMAT));
    }
    let spec = match sbom.get("specVersion") {
        Some(value) => py_str_value(value),
        None => String::new(),
    };
    if !spec.starts_with("1.") {
        return Err(format!("{}: missing CycloneDX specVersion", name));
    }
    let components = match sbom.get("components").and_then(Value::as_array) {
        Some(components) if components.len() >= 10 => components,
        _ => {
            return Err(format!(
                "{}: SBOM has too few components to be credible",
                name
            ))
        }
    };
    let mut purls: Vec<String> = Vec::new();
    for component in components {
        if let Some(obj) = component.as_object() {
            let purl = obj.get("purl").map(py_str_value).unwrap_or_default();
            purls.push(purl);
        }
    }
    let joined = purls.join(" ");
    let missing: Vec<&str> = REQUIRED_ECOSYSTEMS
        .iter()
        .filter(|eco| !joined.contains(**eco))
        .copied()
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "{}: SBOM misses vendored ecosystems: {}",
            name,
            missing.join(", ")
        ));
    }
    Ok(())
}

fn check_provenance(
    base: &Path,
    name: &str,
    manifest: &Value,
    assets: &BTreeMap<String, String>,
) -> Result<(), String> {
    let statement = read_json(&base.join(name), "provenance")?;
    if statement.get("_type").and_then(Value::as_str) != Some(STATEMENT_TYPE) {
        return Err(format!("{}: not an in-toto v1 statement", name));
    }
    if statement.get("predicateType").and_then(Value::as_str) != Some(SLSA_TYPE) {
        return Err(format!("{}: not an SLSA v1.0 provenance", name));
    }
    let subjects = match statement.get("subject").and_then(Value::as_array) {
        Some(subjects) => subjects,
        None => return Err(format!("{}: statement has no subjects", name)),
    };
    let mut stated: BTreeMap<String, String> = BTreeMap::new();
    for subject in subjects {
        let obj = match subject.as_object() {
            Some(obj) => obj,
            None => return Err(format!("{}: subject is not an object", name)),
        };
        let digest = match obj.get("digest").and_then(Value::as_object) {
            Some(digest) => digest,
            None => return Err(format!("{}: subject has no digest", name)),
        };
        let subj_name = obj.get("name").map(py_str_value).unwrap_or_else(|| "None".to_string());
        let sha = digest
            .get("sha256")
            .map(py_str_value)
            .unwrap_or_default()
            .to_lowercase();
        stated.insert(subj_name, sha);
    }
    if &stated != assets {
        return Err(format!(
            "{}: subjects do not match MANIFEST.json assets",
            name
        ));
    }
    let predicate = match statement.get("predicate").and_then(Value::as_object) {
        Some(predicate) => predicate,
        None => return Err(format!("{}: statement has no predicate", name)),
    };
    let definition = predicate
        .get("buildDefinition")
        .and_then(Value::as_object);
    let external = definition
        .and_then(|d| d.get("externalParameters"))
        .and_then(Value::as_object);
    let source = external
        .and_then(|e| e.get("source"))
        .and_then(Value::as_object);
    let details = predicate.get("runDetails").and_then(Value::as_object);
    let metadata = details.and_then(|d| d.get("metadata")).and_then(Value::as_object);
    let builder = details.and_then(|d| d.get("builder")).and_then(Value::as_object);

    let commit = manifest_str(manifest, "commit");
    if !value_equals_str(source.and_then(|s| s.get("commit")), &commit) {
        return Err(format!(
            "{}: provenance commit is not the release commit {}",
            name, commit
        ));
    }
    let manifest_run_id = manifest_str(manifest, "run_id");
    if obj_get_str(external, "run_id", "") != manifest_run_id {
        return Err(format!(
            "{}: provenance run_id is not the release CI run",
            name
        ));
    }
    if !obj_get_str(metadata, "invocationId", "")
        .contains(manifest_run_id.as_str())
    {
        return Err(format!(
            "{}: invocationId does not reference the CI run",
            name
        ));
    }
    let expected_builder = format!(
        "https://github.com/{}/.github/workflows/release.yml@{}",
        manifest_str(manifest, "repository"),
        manifest_str(manifest, "ref")
    );
    if !value_equals_str(builder.and_then(|b| b.get("id")), &expected_builder) {
        return Err(format!(
            "{}: builder id does not reference the release workflow/ref",
            name
        ));
    }
    Ok(())
}

fn cmd_verify(
    dir: &str,
    manifest_name: &str,
    checksums: &str,
    sbom: &str,
    provenance: &str,
) -> Result<i32, String> {
    let base = Path::new(dir);
    let manifest = read_json(&base.join(manifest_name), "MANIFEST.json")?;
    let assets = manifest_assets(&manifest)?;
    let sums = parse_checksums(&base.join(checksums))?;
    let mut problems: Vec<String> = Vec::new();
    for (name, expected) in &assets {
        let path = base.join(name);
        if !path.is_file() {
            problems.push(format!("missing asset: {}", name));
            continue;
        }
        let actual = sha256_file(&path)?;
        if &actual != expected {
            problems.push(format!(
                "checksum mismatch: {} (manifest {}, file {})",
                name, expected, actual
            ));
        }
        if sums.get(name) != Some(expected) {
            problems.push(format!("SHA256SUMS mismatch for {}", name));
        }
        for suffix in SIDECARS {
            let sidecar_name = format!("{}{}", name, suffix);
            let sidecar = base.join(&sidecar_name);
            let ok = sidecar.is_file()
                && fs::metadata(&sidecar).map(|m| m.len() > 0).unwrap_or(false);
            if !ok {
                problems.push(format!("missing signature sidecar: {}", sidecar_name));
            }
        }
    }
    for extra in [checksums, manifest_name, sbom, provenance] {
        let path = base.join(extra);
        let ok = path.is_file() && fs::metadata(&path).map(|m| m.len() > 0).unwrap_or(false);
        if !ok {
            problems.push(format!("missing trust metadata: {}", extra));
            continue;
        }
        for suffix in SIDECARS {
            let sidecar_name = format!("{}{}", extra, suffix);
            let sidecar = base.join(&sidecar_name);
            let ok2 = sidecar.is_file()
                && fs::metadata(&sidecar).map(|m| m.len() > 0).unwrap_or(false);
            if !ok2 {
                problems.push(format!("missing signature sidecar: {}", sidecar_name));
            }
        }
    }
    if let Err(error) = check_sbom(base, sbom) {
        problems.push(error);
    }
    if let Err(error) = check_provenance(base, provenance, &manifest, &assets) {
        problems.push(error);
    }
    if !problems.is_empty() {
        for problem in &problems {
            eprintln!("::error::{}", problem);
        }
        eprintln!(
            "FAIL CLOSED: {} supply-chain violation(s)",
            problems.len()
        );
        return Ok(1);
    }
    println!(
        "verified {} assets, {} signatures, SBOM and provenance",
        assets.len(),
        assets.len() * SIDECARS.len()
    );
    Ok(0)
}

fn self_test() -> Result<i32, String> {
    let tmp = TempDir::new("gb-supply-chain-").map_err(|e| e.to_string())?;
    let base = tmp.path();
    let digest = sha256_bytes(b"abc");
    let manifest = json!({
        "release": "v0.0.0-test",
        "commit": "b".repeat(40),
        "ref": "refs/tags/v0.0.0-test",
        "run_id": "42",
        "repository": "generalbots/generalbots",
        "assets": {"toy.bin": {"sha256": &digest, "size": 3}},
    });
    fs::write(base.join("MANIFEST.json"), serde_json::to_string(&manifest).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    fs::write(base.join("SHA256SUMS"), format!("{}  toy.bin\n", digest))
        .map_err(|e| e.to_string())?;
    fs::write(base.join("toy.bin"), b"abc").map_err(|e| e.to_string())?;
    let prov_args = ProvArgs {
        manifest: base.join("MANIFEST.json").display().to_string(),
        out: String::new(),
        commit: String::new(),
        git_ref: String::new(),
        repository: "generalbots/generalbots".to_string(),
        server_url: "https://github.com".to_string(),
        run_id: "42".to_string(),
        run_attempt: "1".to_string(),
        tag: String::new(),
        workflow_ref: String::new(),
        started_on: String::new(),
    };
    let statement = build_provenance(&prov_args)?;
    fs::write(
        base.join("provenance.slsa.json"),
        serde_json::to_string(&statement).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    let mut components = Vec::new();
    for _ in 0..4 {
        for eco in ["cargo", "npm", "pypi"] {
            components.push(json!({"purl": format!("pkg:{}/pkg@1.0.0", eco)}));
        }
    }
    let sbom = json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "components": components,
    });
    fs::write(
        base.join("sbom.cdx.json"),
        serde_json::to_string(&sbom).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    for name in [
        "toy.bin",
        "SHA256SUMS",
        "MANIFEST.json",
        "sbom.cdx.json",
        "provenance.slsa.json",
    ] {
        for suffix in SIDECARS {
            fs::write(base.join(format!("{}{}", name, suffix)), b"sig")
                .map_err(|e| e.to_string())?;
        }
    }
    let dir = base.display().to_string();
    if cmd_verify(&dir, "MANIFEST.json", "SHA256SUMS", "sbom.cdx.json", "provenance.slsa.json")? != 0 {
        return Err("self-test: healthy fixture did not verify".to_string());
    }
    fs::write(base.join("toy.bin"), b"bad").map_err(|e| e.to_string())?;
    if cmd_verify(&dir, "MANIFEST.json", "SHA256SUMS", "sbom.cdx.json", "provenance.slsa.json")? == 0 {
        return Err("self-test: tampered asset was not rejected".to_string());
    }
    println!("ok: supply-chain gate rejects a tampered asset");
    Ok(0)
}

pub fn release_supply_chain_main(raw_args: Vec<String>) -> i32 {
    if raw_args == vec!["--self-test".to_string()] {
        return match self_test() {
            Ok(code) => code,
            Err(error) => {
                eprintln!("::error::{}", error);
                1
            }
        };
    }
    let args = normalize_long_equals(raw_args);
    if args.is_empty() {
        eprintln!(
            "release_supply_chain.py: error: the following arguments are required: command"
        );
        return 2;
    }
    let command = args[0].as_str();
    let rest = &args[1..];
    match command {
        "provenance" => {
            let mut prov = ProvArgs {
                manifest: String::new(),
                out: String::new(),
                commit: String::new(),
                git_ref: String::new(),
                repository: String::new(),
                server_url: String::new(),
                run_id: String::new(),
                run_attempt: String::new(),
                tag: String::new(),
                workflow_ref: String::new(),
                started_on: String::new(),
            };
            let mut i = 0usize;
            while i < rest.len() {
                let arg = rest[i].as_str();
                let target = match arg {
                    "--manifest" => Some(&mut prov.manifest),
                    "--out" => Some(&mut prov.out),
                    "--commit" => Some(&mut prov.commit),
                    "--ref" => Some(&mut prov.git_ref),
                    "--repository" => Some(&mut prov.repository),
                    "--server-url" => Some(&mut prov.server_url),
                    "--run-id" => Some(&mut prov.run_id),
                    "--run-attempt" => Some(&mut prov.run_attempt),
                    "--tag" => Some(&mut prov.tag),
                    "--workflow-ref" => Some(&mut prov.workflow_ref),
                    "--started-on" => Some(&mut prov.started_on),
                    _ => None,
                };
                match target {
                    Some(slot) => match take_value(rest, &mut i, arg) {
                        Ok(value) => *slot = value,
                        Err(msg) => {
                            eprintln!("release_supply_chain.py: error: {}", msg);
                            return 2;
                        }
                    },
                    None => {
                        eprintln!(
                            "release_supply_chain.py: error: unrecognized arguments: {}",
                            arg
                        );
                        return 2;
                    }
                }
                i += 1;
            }
            if prov.manifest.is_empty() || prov.out.is_empty() {
                let missing = if prov.manifest.is_empty() {
                    "--manifest"
                } else {
                    "--out"
                };
                eprintln!(
                    "release_supply_chain.py: error: the following arguments are required: {}",
                    missing
                );
                return 2;
            }
            match cmd_provenance(&prov) {
                Ok(code) => code,
                Err(error) => {
                    eprintln!("::error::{}", error);
                    1
                }
            }
        }
        "verify" => {
            let mut dir = "release".to_string();
            let mut manifest = "MANIFEST.json".to_string();
            let mut checksums = "SHA256SUMS".to_string();
            let mut sbom = "sbom-source.cdx.json".to_string();
            let mut provenance = "provenance.slsa.json".to_string();
            let mut i = 0usize;
            while i < rest.len() {
                let arg = rest[i].as_str();
                let target = match arg {
                    "--dir" => Some(&mut dir),
                    "--manifest" => Some(&mut manifest),
                    "--checksums" => Some(&mut checksums),
                    "--sbom" => Some(&mut sbom),
                    "--provenance" => Some(&mut provenance),
                    _ => None,
                };
                match target {
                    Some(slot) => match take_value(rest, &mut i, arg) {
                        Ok(value) => *slot = value,
                        Err(msg) => {
                            eprintln!("release_supply_chain.py: error: {}", msg);
                            return 2;
                        }
                    },
                    None => {
                        eprintln!(
                            "release_supply_chain.py: error: unrecognized arguments: {}",
                            arg
                        );
                        return 2;
                    }
                }
                i += 1;
            }
            match cmd_verify(&dir, &manifest, &checksums, &sbom, &provenance) {
                Ok(code) => code,
                Err(error) => {
                    eprintln!("::error::{}", error);
                    1
                }
            }
        }
        "list-assets" => {
            let mut dir = "release".to_string();
            let mut manifest = "MANIFEST.json".to_string();
            let mut i = 0usize;
            while i < rest.len() {
                let arg = rest[i].as_str();
                let target = match arg {
                    "--dir" => Some(&mut dir),
                    "--manifest" => Some(&mut manifest),
                    _ => None,
                };
                match target {
                    Some(slot) => match take_value(rest, &mut i, arg) {
                        Ok(value) => *slot = value,
                        Err(msg) => {
                            eprintln!("release_supply_chain.py: error: {}", msg);
                            return 2;
                        }
                    },
                    None => {
                        eprintln!(
                            "release_supply_chain.py: error: unrecognized arguments: {}",
                            arg
                        );
                        return 2;
                    }
                }
                i += 1;
            }
            match cmd_list_assets(&dir, &manifest) {
                Ok(code) => code,
                Err(error) => {
                    eprintln!("::error::{}", error);
                    1
                }
            }
        }
        _ => {
            eprintln!(
                "release_supply_chain.py: error: argument command: invalid choice: {}",
                py_repr_str(command)
            );
            2
        }
    }
}

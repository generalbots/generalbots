use super::selftest_core::{env_map, gate, root_dir, strings, write_file, Case, CLEAN, SHA, VIOLATION};
use super::super::util::sha256_hex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub(super) fn adequacy(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("adequacy");
    let root = tmp.join("tree");
    fs::create_dir_all(root.join("src")).map_err(|error| error.to_string())?;
    let bad = root.join("src").join("bad.rs");
    write_file(
        &bad,
        "pub fn f(v: Option<u8>) -> u8 {\n    v.unwrap()\n}\n",
    )?;
    let env = env_map(&[(
        "GB_ADEQUACY_ROOT",
        root.to_string_lossy().into_owned(),
    )]);
    let baseline = root.join("issues").join("adequacy").join("baseline.json");
    let baseline_text = baseline.to_string_lossy().into_owned();
    let actual = gate(
        "adequacy_guard.py",
        &strings(&["--update", "--baseline", &baseline_text]),
        None,
        &env,
    );
    case.check("record baseline", CLEAN, actual);
    let actual = gate(
        "adequacy_guard.py",
        &strings(&["--baseline", &baseline_text]),
        None,
        &env,
    );
    case.check("at ceiling", CLEAN, actual);
    write_file(
        &bad,
        "pub fn f(v: Option<u8>) -> u8 {\n    v.unwrap()\n}\n\npub fn g(v: Option<u8>) -> u8 {\n    v.expect(\"x\")\n}\n",
    )?;
    let actual = gate(
        "adequacy_guard.py",
        &strings(&["--baseline", &baseline_text]),
        None,
        &env,
    );
    case.check("growth", VIOLATION, actual);
    Ok(case)
}

pub(super) fn i18n_lint(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("i18n-lint");
    let real = root_dir().join(".github").join("i18n-baseline.json");
    let content = fs::read_to_string(&real).map_err(|error| error.to_string())?;
    let recorded = serde_json::from_str::<Value>(&content)
        .ok()
        .and_then(|value| value.get("fingerprints").cloned())
        .and_then(|value| value.as_array().map(|items| items.len()))
        .unwrap_or(0);
    if recorded == 0 {
        case.failures
            .push("the committed baseline is empty; the gate cannot be proven".to_string());
        return Ok(case);
    }
    let empty = tmp.join("empty-baseline.json");
    write_file(&empty, "{\"fingerprints\": []}")?;
    let empty_text = empty.to_string_lossy().into_owned();
    let actual = gate(
        "i18n_lint.py",
        &strings(&["--check", "--baseline", &empty_text]),
        None,
        &HashMap::new(),
    );
    case.check("new violation", VIOLATION, actual);
    let actual = gate(
        "i18n_lint.py",
        &strings(&["--check"]),
        None,
        &HashMap::new(),
    );
    case.check("baseline clean", CLEAN, actual);
    Ok(case)
}

pub(super) fn workflow_pinning(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("workflow-pinning");
    let workflows = tmp.join(".github").join("workflows");
    fs::create_dir_all(&workflows).map_err(|error| error.to_string())?;
    let wf = workflows.join("ci.yml");
    write_file(
        &wf,
        &format!(
            "jobs:\n  build:\n    steps:\n      - uses: actions/checkout@{SHA} # v4.2.2\n"
        ),
    )?;
    let actual = gate(
        "check_workflow_pinning.py",
        &[],
        Some(tmp),
        &HashMap::new(),
    );
    case.check("pinned", CLEAN, actual);
    write_file(
        &wf,
        "jobs:\n  build:\n    steps:\n      - uses: actions/checkout@v4\n",
    )?;
    let actual = gate(
        "check_workflow_pinning.py",
        &[],
        Some(tmp),
        &HashMap::new(),
    );
    case.check("mutable tag", VIOLATION, actual);
    Ok(case)
}

pub(super) fn workflow_downloads(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("workflow-downloads");
    let workflows = tmp.join("wf");
    fs::create_dir_all(&workflows).map_err(|error| error.to_string())?;
    let allowlist = tmp.join("allowlist.txt");
    write_file(&allowlist, "# empty\n")?;
    let wf = workflows.join("release.yml");
    let suffix = format!("          echo \"{SHA}  tool.tgz\" | sha256sum -c -\n");
    let verified = format!(
        "jobs:\n  build:\n    steps:\n      - name: fetch\n        run: |\n          curl -fsSL https://example.invalid/tool.tgz -o tool.tgz\n{suffix}"
    );
    write_file(&wf, &verified)?;
    let args = strings(&[
        "--dir",
        &workflows.to_string_lossy(),
        "--allowlist",
        &allowlist.to_string_lossy(),
    ]);
    let actual = gate(
        "check_workflow_downloads.py",
        &args,
        None,
        &HashMap::new(),
    );
    case.check("verified", CLEAN, actual);
    write_file(&wf, &verified.replace(suffix.as_str(), ""))?;
    let actual = gate(
        "check_workflow_downloads.py",
        &args,
        None,
        &HashMap::new(),
    );
    case.check("unverified", VIOLATION, actual);
    Ok(case)
}

pub(super) fn osv_allowlist(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("osv-allowlist");
    let report = tmp.join("osv.json");
    write_file(
        &report,
        &json!({"results": [{"packages": [{
            "package": {"name": "serde", "version": "1.0.0"},
            "groups": [{"ids": ["RUSTSEC-2024-0001"]}],
        }]}]})
        .to_string(),
    )?;
    let covered = tmp.join("covered.txt");
    write_file(
        &covered,
        "RUSTSEC-2024-0001  reachable path reviewed 2026-11-10\n",
    )?;
    let other = tmp.join("other.txt");
    write_file(&other, "RUSTSEC-2020-9999  unrelated advisory\n")?;
    let report_text = report.to_string_lossy().into_owned();
    let covered_text = covered.to_string_lossy().into_owned();
    let other_text = other.to_string_lossy().into_owned();
    let actual = gate(
        "check_osv_allowlist.py",
        &strings(&["--report", &report_text, "--allowlist", &covered_text]),
        None,
        &HashMap::new(),
    );
    case.check("covered", CLEAN, actual);
    let actual = gate(
        "check_osv_allowlist.py",
        &strings(&["--report", &report_text, "--allowlist", &other_text]),
        None,
        &HashMap::new(),
    );
    case.check("unknown", VIOLATION, actual);
    let empty = tmp.join("npm-baseline.txt");
    write_file(&empty, "# baseline: no known npm advisories\n")?;
    let no_findings = tmp.join("osv-npm-empty.json");
    write_file(&no_findings, "{\"results\": []}")?;
    let empty_text = empty.to_string_lossy().into_owned();
    let no_findings_text = no_findings.to_string_lossy().into_owned();
    let actual = gate(
        "check_osv_allowlist.py",
        &strings(&[
            "--report",
            &no_findings_text,
            "--allowlist",
            &empty_text,
            "--allow-empty",
        ]),
        None,
        &HashMap::new(),
    );
    case.check("npm-baseline-clean", CLEAN, actual);
    let actual = gate(
        "check_osv_allowlist.py",
        &strings(&[
            "--report",
            &report_text,
            "--allowlist",
            &empty_text,
            "--allow-empty",
        ]),
        None,
        &HashMap::new(),
    );
    case.check("npm-new-advisory", VIOLATION, actual);
    Ok(case)
}

pub(super) fn component_checksums(tmp: &Path) -> Result<Case, String> {
    let mut case = Case::new("component-checksums");
    let toml_path = tmp.join("3rdparty.toml");
    write_file(
        &toml_path,
        "[components.demo]\nversion = \"1\"\nurl = \"https://example.invalid/m\"\nsha256 = \"\"\n",
    )?;
    let empty = tmp.join("allow.txt");
    write_file(&empty, "# no acknowledged gaps\n")?;
    let acknowledged = tmp.join("allow-ok.txt");
    write_file(
        &acknowledged,
        "demo  upstream publishes no digest yet\n",
    )?;
    let toml_text = toml_path.to_string_lossy().into_owned();
    let empty_text = empty.to_string_lossy().into_owned();
    let acknowledged_text = acknowledged.to_string_lossy().into_owned();
    let actual = gate(
        "check_component_checksums.py",
        &strings(&["--toml", &toml_text, "--allowlist", &empty_text]),
        None,
        &HashMap::new(),
    );
    case.check("unacknowledged", VIOLATION, actual);
    let actual = gate(
        "check_component_checksums.py",
        &strings(&["--toml", &toml_text, "--allowlist", &acknowledged_text]),
        None,
        &HashMap::new(),
    );
    case.check("acknowledged", CLEAN, actual);
    let plain = tmp.join("3rdparty-plain.toml");
    write_file(
        &plain,
        "[components.demo]\nversion = \"1\"\nurl = \"http://example.invalid/m\"\nsha256 = \"\"\n",
    )?;
    let plain_text = plain.to_string_lossy().into_owned();
    let actual = gate(
        "check_component_checksums.py",
        &strings(&["--toml", &plain_text, "--allowlist", &acknowledged_text]),
        None,
        &HashMap::new(),
    );
    case.check("plaintext-url", VIOLATION, actual);
    let model_path = tmp.join("3rdparty-model.toml");
    write_file(
        &model_path,
        "[models.demo]\nurl = \"https://example.invalid/m.gguf\"\nsha256 = \"\"\n",
    )?;
    let model_text = model_path.to_string_lossy().into_owned();
    let actual = gate(
        "check_component_checksums.py",
        &strings(&["--toml", &model_text, "--allowlist", &acknowledged_text]),
        None,
        &HashMap::new(),
    );
    case.check("empty-model-hash", VIOLATION, actual);
    let pinned = tmp.join("pinned.toml");
    let model_raw = fs::read_to_string(&model_path).map_err(|error| error.to_string())?;
    write_file(
        &pinned,
        &model_raw.replace("sha256 = \"\"", &format!("sha256 = \"{SHA}\"")),
    )?;
    let pinned_text = pinned.to_string_lossy().into_owned();
    let actual = gate(
        "check_component_checksums.py",
        &strings(&["--toml", &pinned_text, "--allowlist", &empty_text]),
        None,
        &HashMap::new(),
    );
    case.check("pinned-model-hash", CLEAN, actual);
    let plain_model = tmp.join("plain-model.toml");
    let pinned_raw = fs::read_to_string(&pinned).map_err(|error| error.to_string())?;
    write_file(
        &plain_model,
        &pinned_raw.replace("https://", "http://"),
    )?;
    let plain_model_text = plain_model.to_string_lossy().into_owned();
    let actual = gate(
        "check_component_checksums.py",
        &strings(&["--toml", &plain_model_text, "--allowlist", &empty_text]),
        None,
        &HashMap::new(),
    );
    case.check("plaintext-model-url", VIOLATION, actual);
    let vendor = tmp.join("vendor");
    fs::create_dir_all(&vendor).map_err(|error| error.to_string())?;
    let asset = vendor.join("marked.min.js");
    write_file(&asset, "v15.0.12")?;
    let digest = sha256_hex(b"v15.0.12");
    let js_manifest = tmp.join("vendored-js.toml");
    write_file(
        &js_manifest,
        &format!(
            "[assets.marked]\npath = \"marked.min.js\"\nversion = \"15.0.12\"\nurl = \"https://example.invalid/marked\"\nsha256 = \"{digest}\"\n"
        ),
    )?;
    let js_manifest_text = js_manifest.to_string_lossy().into_owned();
    let vendor_text = vendor.to_string_lossy().into_owned();
    let js_args = strings(&[
        "--js-manifest",
        &js_manifest_text,
        "--vendor-dir",
        &vendor_text,
    ]);
    let actual = gate(
        "check_component_checksums.py",
        &js_args,
        None,
        &HashMap::new(),
    );
    case.check("js-clean", CLEAN, actual);
    write_file(&asset, "tampered")?;
    let actual = gate(
        "check_component_checksums.py",
        &js_args,
        None,
        &HashMap::new(),
    );
    case.check("js-tampered", VIOLATION, actual);
    write_file(&asset, "v15.0.12")?;
    write_file(&vendor.join("new.min.js"), "x")?;
    let actual = gate(
        "check_component_checksums.py",
        &js_args,
        None,
        &HashMap::new(),
    );
    case.check("js-untracked", VIOLATION, actual);
    Ok(case)
}


//! Static audit of the #2440 appliance verifier and its CI wiring — WHAT IS REALLY CHECKED.
//! Port of scripts/check_os_verifier_audit.py. Exit 0 = guarantees hold, 1 = GAP, 2 = CLI error.
//! Usage: check-os-verifier-audit [--root DIR] [--self-test]
use regex::Regex;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
const VERIFIER: &str = "desktop/os/release/verify-image.sh";
const MANIFEST: &str = "desktop/os/release/appliance-manifest.tsv";
const RELEASE: &str = "desktop/os/release/build-release-image.sh";
const WORKFLOW: &str = ".github/workflows/desktop-os-iso.yml";
const RELEASE_WF: &str = ".github/workflows/release.yml";
const BUILD_ISO: &str = "scripts/build_iso.sh";
const PATHS: [&str; 6] = [VERIFIER, MANIFEST, RELEASE, WORKFLOW, RELEASE_WF, BUILD_ISO];
const EXPECTED_SCHEMA: &str = "gb-os-appliance/1";
const MIN_MARKERS: usize = 10;
const MARKER_KEYS: [&str; 4] = ["identity.marker", "unit.marker", "boot.marker", "required.path"];
const USAGE: &str = "usage: check-os-verifier-audit [-h] [--root DIR] [--self-test]";
type Hit = (usize, String); type CheckResult = Result<(bool, String), regex::Error>;
type CheckFn = fn(&Path) -> CheckResult;
fn read_rel(root: &Path, rel: &str) -> String {
    let path = root.join(rel);
    if !path.is_file() { return String::new(); }
    match fs::read(&path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => { eprintln!("[warn] unreadable {rel}: {error}"); String::new() }
    }
}
fn is_tsv_data_row(stripped: &str) -> bool {
    let Some(tab) = stripped.find('\t') else { return false; };
    let mut chars = stripped[..tab].chars();
    match chars.next() { Some(ch) if ch.is_ascii_lowercase() => {} _ => return false }
    chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '.' | '-'))
}
fn is_code(line: &str) -> bool {
    let stripped = line.trim();
    if stripped.is_empty() || stripped.starts_with('#') || stripped.starts_with("//") { return false; }
    if stripped.to_uppercase().contains("SKIP") { return false; }
    !is_tsv_data_row(stripped)
}
fn limited(text: &str) -> String { text.chars().take(115).collect() }
fn find(text: &str, pattern: &str) -> Result<Option<Hit>, regex::Error> {
    let rx = Regex::new(&format!("(?i){pattern}"))?;
    for (index, line) in text.lines().enumerate() {
        if is_code(line) && rx.is_match(line) { return Ok(Some((index + 1, limited(line.trim())))); }
    }
    Ok(None)
}
fn find_skip(text: &str, pattern: &str) -> Result<Option<Hit>, regex::Error> {
    let rx = Regex::new(&format!("(?i){pattern}"))?;
    for (index, line) in text.lines().enumerate() {
        let stripped = line.trim();
        if (stripped.starts_with("skip ") || stripped.starts_with("skip(")) && rx.is_match(stripped) {
            return Ok(Some((index + 1, limited(stripped))));
        }
    }
    Ok(None)
}
fn hit_line(text: &str, pattern: &str) -> Result<usize, regex::Error> {
    Ok(find(text, pattern)?.map_or(0, |hit| hit.0))
}
fn evidence(hit: Option<&Hit>) -> String {
    match hit { None => "none".to_string(), Some((line, text)) => format!(":{line} ({text})") }
}
fn evidence_uploaded(workflow: &str) -> bool {
    workflow.contains("upload-artifact") && workflow.contains("dist/generalbots-os.manifest.txt")
}
fn missing_fragments(text: &str, parts: &[&str]) -> Result<Vec<String>, regex::Error> {
    let mut missing = Vec::new();
    for pattern in parts {
        if find(text, pattern)?.is_none() { missing.push((*pattern).to_string()); }
    }
    Ok(missing)
}
fn manifest_rows(root: &Path) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for line in read_rel(root, MANIFEST).lines() {
        let stripped = line.trim();
        if stripped.is_empty() || stripped.starts_with('#') { continue; }
        let fields: Vec<&str> = stripped.split('\t').collect();
        if fields.len() == 2 { rows.push((fields[0].trim().to_string(), fields[1].trim().to_string())); }
    }
    rows
}
fn py_repr_list(items: &[String]) -> String {
    let rendered: Vec<String> = items.iter()
        .map(|item| format!("'{}'", item.replace('\\', "\\\\").replace('\'', "\\'"))).collect();
    format!("[{}]", rendered.join(", "))
}
fn gap(label: &str, missing: &[String]) -> CheckResult {
    Ok((false, format!("[GAP] {label}: {} — no fake PASS", missing.join(", "))))
}
fn g_schema_guard(root: &Path) -> CheckResult {
    let text = read_rel(root, VERIFIER);
    let parts = [r#"EXPECTED_SCHEMA="gb-os-appliance/1""#, r"actual_schema=\$\(manifest_get schema\)",
        r#"die "manifest schema mismatch"#, r"actual_schema:-<missing>"];
    let mut missing = missing_fragments(&text, &parts)?;
    let declared: Vec<String> = manifest_rows(root).into_iter()
        .filter(|(key, _)| key.as_str() == "schema").map(|(_, value)| value).collect();
    if !(declared.len() == 1 && declared.first().map(String::as_str) == Some(EXPECTED_SCHEMA)) {
        missing.push(format!("manifest schema={}, expected ['{EXPECTED_SCHEMA}']", py_repr_list(&declared)));
    }
    if !missing.is_empty() { return gap("schema guard absent", &missing); }
    let line = hit_line(&text, parts[0])?;
    Ok((true, format!("{VERIFIER}:{line} requires schema '{EXPECTED_SCHEMA}'; {MANIFEST} declares it; mismatch/missing dies before image work")))
}
fn g_min_markers(root: &Path) -> CheckResult {
    let text = read_rel(root, VERIFIER);
    let parts = [r"MIN_MARKERS=10", r"marker_count=\$\(awk",
        r#"\[ "\$marker_count" -ge "\$MIN_MARKERS" \]"#, r#"die "manifest has too few marker/path rows"#];
    let mut missing = missing_fragments(&text, &parts)?;
    let count = manifest_rows(root).into_iter()
        .filter(|(key, _)| MARKER_KEYS.contains(&key.as_str())).count();
    if count < MIN_MARKERS {
        missing.push(format!("manifest carries only {count} marker/path rows (< {MIN_MARKERS})"));
    }
    if !missing.is_empty() { return gap("non-vacuity guard absent", &missing); }
    let line = hit_line(&text, parts[0])?;
    Ok((true, format!("{VERIFIER}:{line} enforces >= {MIN_MARKERS} rows; {MANIFEST} carries {count} (identity/unit/boot/required.path)")))
}
fn g_root_mount_fail(root: &Path) -> CheckResult {
    let text = read_rel(root, VERIFIER);
    let parts = [r"fail\(\)\s*\{\s*record FAIL", r"fail root\.mount",
        r#"\[ "\$failed" -eq 0 \]"#, r#"die "image is NOT a verified General Bots OS appliance"#];
    let skip_parts = [r"skip required\.paths .*root\.mount FAIL", r"skip identity\.markers .*root\.mount FAIL"];
    let mut missing = missing_fragments(&text, &parts)?;
    for pattern in skip_parts {
        if find_skip(&text, pattern)?.is_none() { missing.push(pattern.to_string()); }
    }
    if find(&text, r"die[^\n]*root\.mount")?.is_some() {
        missing.push("root.mount routed through an early die instead of fail()".to_string());
    }
    if !missing.is_empty() { return gap("root.mount fail-closed wiring absent", &missing); }
    let fail_line = hit_line(&text, parts[1])?;
    let gate_line = hit_line(&text, parts[3])?;
    Ok((true, format!("{VERIFIER}:{fail_line} records root.mount FAIL, dependents SKIP; :{gate_line} fails the run with failed > 0")))
}
fn g_enabled_unit_check(root: &Path) -> CheckResult {
    let text = read_rel(root, VERIFIER);
    let parts = [r"enabled_path=\$\(manifest_get unit\.enabled_path\)", r"gf_root islink",
        r"gf_root readlink", r"pass unit\.enabled", r"fail unit\.enabled"];
    let mut missing = missing_fragments(&text, &parts)?;
    let skip_pattern = r"skip unit\.enabled .*root\.mount FAIL";
    if find_skip(&text, skip_pattern)?.is_none() { missing.push(skip_pattern.to_string()); }
    let declared: Vec<String> = manifest_rows(root).into_iter()
        .filter(|(key, _)| key.as_str() == "unit.enabled_path").map(|(_, value)| value).collect();
    if declared.len() != 1 || declared.first().map_or(true, |value| value.is_empty()) {
        missing.push(format!("manifest unit.enabled_path={}, expected exactly one non-empty value", py_repr_list(&declared)));
    }
    if !missing.is_empty() { return gap("enabled-unit check absent", &missing); }
    let line = hit_line(&text, parts[3])?;
    let value = declared.first().map(String::as_str).unwrap_or("");
    Ok((true, format!("{VERIFIER}:{line} asserts the enablement symlink {value} read from the manifest; SKIP when root is unmountable")))
}
fn g_verifier_in_release_build(root: &Path) -> CheckResult {
    let text = read_rel(root, RELEASE);
    let parts = [r#"VERIFIER="\$SCRIPT_DIR/verify-image\.sh""#,
        r#"\[ -f "\$VERIFIER" \] \|\| die "image verifier not found"#,
        r#"bash "\$VERIFIER" --image "\$IMAGE" --manifest "\$MANIFEST""#,
        r#"--evidence "\$stage_dir/evidence\.tsv""#, r"check\.%s=%s", r"verification=PASS"];
    let missing = missing_fragments(&text, &parts)?;
    if !missing.is_empty() { return gap("release-builder verifier call absent", &missing); }
    let line = hit_line(&text, parts[2])?;
    Ok((true, format!("{RELEASE}:{line} runs the verifier with --evidence before the final name is created; failures abort publication")))
}
fn g_verifier_in_ci(root: &Path) -> CheckResult {
    let wf = read_rel(root, WORKFLOW);
    let parts = [r"for f in build-release-image\.sh verify-image\.sh appliance-manifest\.tsv; do",
        r"bash /release/build-release-image\.sh --image /dist/generalbots-os\.iso",
        r"--manifest /release/appliance-manifest\.tsv", r"--out-dir /dist/verified", r"actions/upload-artifact@"];
    let missing = missing_fragments(&wf, &parts)?;
    if !missing.is_empty() { return gap("CI wiring absent", &missing); }
    let line = hit_line(&wf, parts[1])?;
    Ok((true, format!("{WORKFLOW}:{line} calls build-release-image.sh with the pinned manifest; the image job uploads its artifacts")))
}
fn g_evidence_surfaced_in_ci(root: &Path) -> CheckResult {
    let wf = read_rel(root, WORKFLOW);
    let rel = read_rel(root, RELEASE);
    let wf_parts = [r"cat /dist/verified/generalbots-os\.manifest\.txt",
        r"for f in generalbots-os\.iso SHA256SUMS-os generalbots-os\.manifest\.txt; do",
        r#"cp -f "dist/verified/\$f" "dist/\$f""#];
    let rel_parts = [r"check\.%s=%s", r"while IFS=.*read -r name status detail"];
    let mut missing: Vec<String> = missing_fragments(&wf, &wf_parts)?.into_iter()
        .map(|rx| format!("workflow:{rx}")).collect();
    missing.extend(missing_fragments(&rel, &rel_parts)?.into_iter().map(|rx| format!("release:{rx}")));
    if !missing.is_empty() { return gap("evidence emission absent", &missing); }
    let line = hit_line(&wf, wf_parts[0])?;
    Ok((evidence_uploaded(&wf), format!("{WORKFLOW}:{line} prints the evidence manifest to the CI log, copies it to dist/ and uploads it as a CI artifact")))
}
const GUARANTEES: [(&str, CheckFn); 7] = [
    ("SCHEMA_GUARD", g_schema_guard), ("MIN_MARKER_ROWS", g_min_markers),
    ("ROOT_MOUNT_FAIL_CLOSED", g_root_mount_fail), ("ENABLED_UNIT_CHECK", g_enabled_unit_check),
    ("VERIFIER_IN_RELEASE_BUILD", g_verifier_in_release_build), ("VERIFIER_IN_CI", g_verifier_in_ci),
    ("EVIDENCE_SURFACED_IN_CI", g_evidence_surfaced_in_ci),
];
struct Row { cid: &'static str, title: &'static str, status: &'static str, detail: String }
fn row(cid: &'static str, title: &'static str, status: &'static str, detail: String) -> Row {
    Row { cid, title, status, detail }
}
fn criteria(root: &Path) -> Result<Vec<Row>, regex::Error> {
    let wf = read_rel(root, WORKFLOW);
    let rel = read_rel(root, RELEASE);
    let verifier = read_rel(root, VERIFIER);
    let build_iso = read_rel(root, BUILD_ISO);
    let mut rows = Vec::new();
    let hit = find(&rel, r#"cp -- "\$IMAGE" "\$stage_dir/generalbots-os\.iso""#)?;
    let tag = find(&wf, r"v\[0-9\]\+\\\.\[0-9\]")?;
    rows.push(row("AC1a", "one final-name image, blessed only after verification",
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!("{} — static release-builder wiring; pin gate at {}", evidence(hit.as_ref()), evidence(tag.as_ref()))));
    let hit = find(&wf, r"Started General Bots kiosk shell")?;
    rows.push(row("AC1b", "QEMU smoke asserts the kiosk-shell boot marker (scripted)",
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!("{} — text marker in vm-smoke.log, not a visual shell proof", evidence(hit.as_ref()))));
    rows.push(row("AC1c", "published ISO observed to boot into generalbots-shell.service", "GAP",
        "no real image was built/booted offline; marker assertion is not runtime proof".to_string()));
    let pin = find(&wf, r"a pinned vMAJOR\.MINOR\.PATCH tag is required")?;
    let sums = find(&wf, r"sha256sum -c -")?;
    rows.push(row("AC2a", "pinned tag + same-pin checksum gate (static CI wiring)",
        if pin.is_some() && sums.is_some() { "AUTOMATED" } else { "GAP" },
        format!("pin at {}, checksum at {}", evidence(pin.as_ref()), evidence(sums.as_ref()))));
    rows.push(row("AC2b", "observed passing CI run attaching the OS asset to a release", "GAP",
        "workflow/release wiring exists; no passing run or release asset observed here".to_string()));
    let carrier = find(&build_iso, r"generalbots-payload\.iso")?;
    let readme = find(&build_iso, r"payload carrier, NOT a bootable OS")?;
    rows.push(row("AC3", "carrier renamed and its README stops calling itself an OS",
        if carrier.is_some() && readme.is_some() { "AUTOMATED" } else { "GAP" },
        format!("carrier name at {}, README note at {} — static", evidence(carrier.as_ref()), evidence(readme.as_ref()))));
    let parts = [r"manifest_all identity\.marker", r"manifest_all unit\.marker", r"manifest_all required\.path",
        r#"gf_root cat "\$identity_file""#, r#"gf_root exists "\$path""#];
    let missing = missing_fragments(&verifier, &parts)?;
    rows.push(row("AC4a", "in-image identity / shell unit / path assertions are wired",
        if missing.is_empty() { "AUTOMATED" } else { "GAP" },
        if !missing.is_empty() { format!("{VERIFIER}: missing {}", missing.join(", ")) }
        else { format!("{VERIFIER}: guestfish reads os-release + unit and probes required paths") }));
    rows.push(row("AC4b", "guestfish inspection of a REAL mkosi image", "GAP",
        "guestfish not installed here and no real image exists; stub/fixture runs only".to_string()));
    let required_smoke = find(&wf, r"REQUIRED boot smoke")?;
    let no_coe = find(&wf, r"continue-on-error")?;
    rows.push(row("AC5a", "QEMU boot smoke is release-blocking, not best-effort",
        if required_smoke.is_some() && no_coe.is_none() { "AUTOMATED" } else { "GAP" },
        format!("{}{}", evidence(required_smoke.as_ref()), if no_coe.is_none() {
            "; no continue-on-error in workflow".to_string()
        } else { format!("; continue-on-error at {}", evidence(no_coe.as_ref())) })));
    rows.push(row("R1", "build the real image with mkosi (privileged container)", "GAP",
        "no mkosi build executed in this offline slice — hardware/tool-blocked".to_string()));
    rows.push(row("R2", "xorriso El Torito BIOS/UEFI inspection of the built hybrid ISO", "GAP",
        "xorriso is optional and absent; real-image boot records never inspected".to_string()));
    rows.push(row("R3", "boot the built image (QEMU/real laptop) and observe the shell", "GAP",
        "no booted image, screenshots or device profile in this pass".to_string()));
    rows.push(row("EVID-UP", "verifier evidence uploaded as a dedicated CI artifact/release asset",
        if evidence_uploaded(&wf) { "AUTOMATED" } else { "GAP" },
        format!("{WORKFLOW}: Upload image artifacts includes dist/generalbots-os.manifest.txt")));
    Ok(rows)
}
fn pad_right(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count >= width { return text.to_string(); }
    let mut out = String::with_capacity(text.len() + (width - count));
    out.push_str(text);
    for _ in 0..(width - count) { out.push(' '); }
    out
}
fn repo_root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../..") }
fn resolve_root(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) { return canonical; }
    let absolute = if path.is_absolute() { path.to_path_buf() } else {
        match env::current_dir() { Ok(cwd) => cwd.join(path), Err(_) => path.to_path_buf() }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => { normalized.pop(); }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() { absolute } else { normalized }
}
fn write_fixture(root: &Path, rel: &str, content: &str) -> Result<(), Box<dyn std::error::Error>> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    fs::write(path, content)?;
    Ok(())
}
fn write_fixtures(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let verifier = "#!/bin/bash\nEXPECTED_SCHEMA=\"gb-os-appliance/1\"\nactual_schema=$(manifest_get schema)\nif [ \"$actual_schema\" != \"$EXPECTED_SCHEMA\" ]; then die \"manifest schema mismatch\"; fi\necho \"${actual_schema:-<missing>}\"\nMIN_MARKERS=10\nmarker_count=$(awk -F'\\t' '$1 ~ /marker|required.path/' \"$MANIFEST\" | wc -l)\n[ \"$marker_count\" -ge \"$MIN_MARKERS\" ] || die \"manifest has too few marker/path rows\"\nfail() { record FAIL \"$1\" \"$2\"; }\nfail root.mount \"bad\"\n[ \"$failed\" -eq 0 ] || die \"image is NOT a verified General Bots OS appliance\"\nskip required.paths \"root\" \"root.mount FAIL\"\nskip identity.markers \"root\" \"root.mount FAIL\"\nskip unit.enabled \"root\" \"root.mount FAIL\"\nenabled_path=$(manifest_get unit.enabled_path)\ngf_root islink \"$enabled_path\"\ngf_root readlink \"$enabled_path\"\npass unit.enabled\nfail unit.enabled\nmanifest_all identity.marker\nmanifest_all unit.marker\nmanifest_all required.path\ngf_root cat \"$identity_file\"\ngf_root exists \"$path\"\n";
    let mut manifest = String::from("schema\tgb-os-appliance/1\nunit.enabled_path\t/etc/systemd/system/multi-user.target.wants/generalbots-shell.service\nidentity.marker\t/etc/os-release\nunit.marker\t/etc/generalbots/shell.marker\nboot.marker\t/etc/generalbots/boot.marker\nrequired.path\t/usr/bin/generalbots-shell\n");
    for index in 0..6 { manifest.push_str(&format!("required.path\t/opt/gb/required-{index}\n")); }
    let release = "#!/bin/bash\nVERIFIER=\"$SCRIPT_DIR/verify-image.sh\"\n[ -f \"$VERIFIER\" ] || die \"image verifier not found\"\nbash \"$VERIFIER\" --image \"$IMAGE\" --manifest \"$MANIFEST\"\n  --evidence \"$stage_dir/evidence.tsv\"\necho \"check.%s=%s\"\necho \"verification=PASS\"\ncp -- \"$IMAGE\" \"$stage_dir/generalbots-os.iso\"\nwhile IFS=$'\\t' read -r name status detail; do echo \"$name\"; done\n";
    let workflow = "name: desktop-os-iso\njobs:\n  image:\n    steps:\n      - run: |\n          for f in build-release-image.sh verify-image.sh appliance-manifest.tsv; do cp \"$f\" /release/; done\n          echo 'v[0-9]+\\.[0-9]' # pattern\n          echo \"Started General Bots kiosk shell\" >> vm-smoke.log\n          echo \"a pinned vMAJOR.MINOR.PATCH tag is required\"\n          sha256sum -c -\n          echo \"REQUIRED boot smoke\"\n          bash /release/build-release-image.sh --image /dist/generalbots-os.iso\n            --manifest /release/appliance-manifest.tsv\n            --out-dir /dist/verified\n          cat /dist/verified/generalbots-os.manifest.txt\n          for f in generalbots-os.iso SHA256SUMS-os generalbots-os.manifest.txt; do cp -f \"dist/verified/$f\" \"dist/$f\"; done\n      - uses: actions/upload-artifact@v4\n        with:\n          path: dist/generalbots-os.manifest.txt\n";
    let build_iso = "#!/bin/bash\ncp build/generalbots-payload.iso dist/generalbots-payload.iso\necho \"payload carrier, NOT a bootable OS\" > README\n";
    write_fixture(root, VERIFIER, verifier)?;
    write_fixture(root, MANIFEST, &manifest)?;
    write_fixture(root, RELEASE, release)?;
    write_fixture(root, WORKFLOW, workflow)?;
    write_fixture(root, RELEASE_WF, "name: release\n")?;
    write_fixture(root, BUILD_ISO, build_iso)?;
    Ok(())
}
fn guarantee(root: &Path, expected: &str) -> Option<CheckFn> {
    for (name, check) in GUARANTEES {
        if name == expected { return Some(check); }
    }
    None
}
fn self_test_inner(root: &Path) -> Result<bool, Box<dyn std::error::Error>> {
    write_fixtures(root)?;
    let mut ok = true;
    for (name, check) in GUARANTEES {
        match check(root) {
            Ok((true, _)) => {}
            Ok((false, detail)) => {
                eprintln!("check_os_verifier_audit --self-test: FAIL — good fixture {name}: {detail}");
                ok = false;
            }
            Err(error) => {
                eprintln!("check_os_verifier_audit --self-test: FAIL — good fixture {name}: {error}");
                ok = false;
            }
        }
    }
    match criteria(root) {
        Ok(rows) => {
            let automated = rows.iter().filter(|row| row.status == "AUTOMATED").count();
            if rows.len() != 13 || automated != 7 {
                eprintln!("check_os_verifier_audit --self-test: FAIL — criteria rows={} automated={automated}", rows.len());
                ok = false;
            }
        }
        Err(error) => { eprintln!("check_os_verifier_audit --self-test: FAIL — criteria: {error}"); ok = false; }
    }
    let mutations: [(&str, &str, &str, &str); 7] = [
        (VERIFIER, r#"EXPECTED_SCHEMA="gb-os-appliance/1""#, r#"EXPECTED_SCHEMA="wrong""#, "SCHEMA_GUARD"),
        (VERIFIER, "MIN_MARKERS=10", "MIN_MARKERS=11", "MIN_MARKER_ROWS"),
        (VERIFIER, "fail root.mount", "fail root.other", "ROOT_MOUNT_FAIL_CLOSED"),
        (VERIFIER, "pass unit.enabled", "pass unit.other", "ENABLED_UNIT_CHECK"),
        (RELEASE, r#"VERIFIER="$SCRIPT_DIR/verify-image.sh""#, "VERIFIER=x", "VERIFIER_IN_RELEASE_BUILD"),
        (WORKFLOW, "--out-dir /dist/verified", "--out-dir /tmp", "VERIFIER_IN_CI"),
        (WORKFLOW, "cat /dist/verified/generalbots-os.manifest.txt", "cat /tmp/manifest.txt", "EVIDENCE_SURFACED_IN_CI"),
    ];
    for (rel, from, to, expected) in mutations {
        let path = root.join(rel);
        let original = fs::read_to_string(&path)?;
        fs::write(&path, original.replacen(from, to, 1))?;
        match guarantee(root, expected) {
            Some(check) => match check(root) {
                Ok((false, _)) => {}
                Ok((true, _)) => {
                    eprintln!("check_os_verifier_audit --self-test: FAIL — mutation did not trip {expected}");
                    ok = false;
                }
                Err(error) => {
                    eprintln!("check_os_verifier_audit --self-test: FAIL — mutation error {expected}: {error}");
                    ok = false;
                }
            },
            None => { eprintln!("check_os_verifier_audit --self-test: FAIL — missing guarantee {expected}"); ok = false; }
        }
        fs::write(&path, original)?;
    }
    if ok { println!("check_os_verifier_audit --self-test: OK"); }
    Ok(ok)
}
fn self_test() -> Result<bool, Box<dyn std::error::Error>> {
    let root = env::temp_dir().join(format!("check-os-verifier-audit-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let result = self_test_inner(&root);
    let _ = fs::remove_dir_all(&root);
    result
}
fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root_arg = repo_root();
    let mut selftest = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root_arg = PathBuf::from(value),
                    None => {
                        eprintln!("{USAGE}\ncheck-os-verifier-audit: error: argument --root: expected one argument");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            "--self-test" => selftest = true,
            "-h" | "--help" => {
                println!("{USAGE}\n\nStatic audit of the #2440 appliance verifier and its CI wiring — WHAT IS REALLY CHECKED.\n\noptions:\n  -h, --help   show this help message and exit\n  --root DIR   repository root to audit (default: parent of this script)\n  --self-test  synthetic fixture cases");
                return Ok(ExitCode::SUCCESS);
            }
            other => match other.strip_prefix("--root=") {
                Some(value) => root_arg = PathBuf::from(value),
                None => {
                    eprintln!("{USAGE}\ncheck-os-verifier-audit: error: unrecognized arguments: {other}");
                    return Ok(ExitCode::from(2));
                }
            },
        }
        index += 1;
    }
    if selftest { return Ok(if self_test()? { ExitCode::SUCCESS } else { ExitCode::FAILURE }); }
    let root = resolve_root(&root_arg);
    println!("OS appliance verifier static audit (#2440)\nroot: {}", root.display());
    let missing_files: Vec<&str> = PATHS.iter().copied().filter(|rel| !root.join(rel).is_file()).collect();
    if !missing_files.is_empty() { println!("note: absent files: {}", missing_files.join(", ")); }
    println!();
    println!("Static guarantees (asserted; a missing one is an explicit GAP and exits 1):");
    let mut failures: Vec<&str> = Vec::new();
    for (name, check) in GUARANTEES {
        let (ok, detail) = check(&root)?;
        println!("  [{}] {name}: {detail}", if ok { "OK  " } else { "MISS" });
        if !ok { failures.push(name); }
    }
    println!();
    println!("Issue criteria ([AUTOMATED] = real script/config evidence, [GAP] = honest omission):");
    let rows = criteria(&root)?;
    let automated = rows.iter().filter(|row| row.status == "AUTOMATED").count();
    let gaps = rows.len() - automated;
    for row in &rows {
        println!("  [{}] {} {} — {}", pad_right(row.status, 9), pad_right(row.cid, 6), row.title, row.detail);
    }
    println!();
    println!("Summary: guarantees={}/{} criteria AUTOMATED={} GAP={} (total={})",
        GUARANTEES.len() - failures.len(), GUARANTEES.len(), automated, gaps, rows.len());
    if !failures.is_empty() {
        println!("verdict: FAIL — missing static guarantee(s): {}", failures.join(", "));
        Ok(ExitCode::FAILURE)
    } else {
        println!("verdict: PASS (static) — criteria GAP lines are NOT failures; mkosi build, guestfish/xorriso inspection and boot UAT are blocked, issue stays OPEN");
        Ok(ExitCode::SUCCESS)
    }
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-os-verifier-audit: {error}"); ExitCode::FAILURE }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn self_test_passes() -> Result<(), Box<dyn std::error::Error>> { assert!(self_test()?); Ok(()) }
}

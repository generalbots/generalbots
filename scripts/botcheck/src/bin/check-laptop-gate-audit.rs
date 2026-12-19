//! Static audit of the #2471 laptop acceptance gate.
//!
//! Port of scripts/check_laptop_gate_audit.py: separates hard guarantees that
//! exist in the tree today from laptop criteria that stay [GAP].

use regex::{Regex, RegexBuilder};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn path_for(key: &str) -> &'static str {
    match key {
        "workflow" => ".github/workflows/desktop-os-iso.yml",
        "ci" => ".github/workflows/ci.yml",
        "build_iso" => "scripts/build_iso.sh",
        "verifier" => "desktop/os/release/verify-image.sh",
        "release" => "desktop/os/release/build-release-image.sh",
        "manifest" => "desktop/os/release/appliance-manifest.tsv",
        "build_image" => "desktop/os/build-image.sh",
        "acceptance" => "desktop/os/tests/laptop-acceptance.sh",
        "matrix" => "desktop/os/tests/hardware-matrix.psv",
        "qemu_profile" => "desktop/os/tests/qemu-laptop-profile.sh",
        "shell_uat" => "desktop/os/tests/shell-uat.sh",
        _ => "",
    }
}

const SCREENSHOT_RX: &str = r"screenshot|scrot|xwd|grim|screencopy|import\s+-window";
const INPUT_RX: &str = r"xdotool|ydotool|mouse(?:move|click)|key(?:board)?\s+(?:type|press)";

const QEMU_PROFILE_TOKENS: [&str; 14] = [
    "-acpitable file=",
    "acpi-battery",
    "mac80211_hwsim",
    "-device virtio-net-pci",
    "-device intel-hda",
    "-device hda-duplex",
    "-device virtio-gpu-pci,max_outputs=2",
    "second head",
    "-net none",
    "if=pflash",
    "OVMF_VARS",
    "-serial \"file:",
    "SCREENSHOT=",
    "--check",
];

const SHELL_UAT_TOKENS: [&str; 16] = [
    "DISPLAY",
    "command -v xdotool",
    "scenario_shell_visible()",
    "scenario_chat_roundtrip()",
    "scenario_tray_indicators_present()",
    "scenario_power_menu_opens()",
    "scenario_lock_requires_credential_test()",
    "scenario_app_launch()",
    "assert_app_launch()",
    "xdotool mousemove",
    "xdotool click",
    "xdotool type",
    "xdotool key",
    "import -window root",
    "scrot",
    "--check",
];

type Hit = (String, usize, String);

fn resolve_root(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() {
        absolute
    } else {
        normalized
    }
}

fn read_rel(root: &Path, rel: &str) -> String {
    let path = root.join(rel);
    if !path.is_file() {
        return String::new();
    }
    match fs::read(&path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => {
            eprintln!("[warn] unreadable {rel}: {error}");
            String::new()
        }
    }
}

fn read(root: &Path, key: &str) -> String {
    read_rel(root, path_for(key))
}

fn is_code(line: &str) -> bool {
    let stripped = line.trim();
    if stripped.is_empty() || stripped.starts_with('#') || stripped.starts_with("//") {
        return false;
    }
    if stripped.to_uppercase().contains("SKIP") {
        return false;
    }
    let data_row = Regex::new(r"^[A-Z][A-Z0-9_.-]*\|")
        .ok()
        .is_some_and(|rx| rx.is_match(stripped));
    !data_row
}

fn code_text(text: &str) -> String {
    text.lines()
        .filter(|line| is_code(line))
        .collect::<Vec<_>>()
        .join("\n")
}

fn find(text: &str, pattern: &str) -> Option<(usize, String)> {
    let rx = RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .ok()?;
    for (index, line) in text.lines().enumerate() {
        if is_code(line) && rx.is_match(line) {
            let trimmed: String = line.trim().chars().take(110).collect();
            return Some((index + 1, trimmed));
        }
    }
    None
}

fn find_any(root: &Path, paths: &[String], pattern: &str) -> Option<Hit> {
    for rel in paths {
        if let Some((number, line)) = find(&read_rel(root, rel), pattern) {
            return Some((rel.clone(), number, line));
        }
    }
    None
}

fn source_paths(root: &Path) -> Vec<String> {
    let mut paths: Vec<String> = ["workflow", "build_image", "build_iso", "qemu_profile", "shell_uat", "acceptance"]
        .iter()
        .map(|key| path_for(key).to_string())
        .collect();
    let mut found = Vec::new();
    collect_sources(&root.join("desktop/os"), &mut found);
    found.sort();
    for ext in ["sh", "conf"] {
        for path in &found {
            if path.extension().and_then(|value| value.to_str()) == Some(ext) {
                if let Ok(rel) = path.strip_prefix(root) {
                    paths.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    let mut seen = BTreeSet::new();
    paths.retain(|item| seen.insert(item.clone()));
    paths
}

fn collect_sources(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_sources(&path, found);
        } else if path.is_file() {
            let is_source = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext == "sh" || ext == "conf");
            if is_source {
                found.push(path);
            }
        }
    }
}

fn evidence(hit: Option<&Hit>) -> String {
    match hit {
        Some((rel, number, _)) => format!("{rel}:{number}"),
        None => "none".to_string(),
    }
}

fn g_smoke(root: &Path) -> (bool, String) {
    let workflow = read(root, "workflow");
    let required = [
        ("mkosi vm invocation", r"mkosi\s+--output-dir\s+/out\s+vm"),
        ("timeout", r"timeout\s+(?:480|[5-9]\d{2}|\d{4,})"),
        ("serial log artifact", r"vm-smoke\.log"),
        ("required (not best-effort) gate", r"REQUIRED boot smoke"),
    ];
    let mut missing: Vec<&str> = required
        .iter()
        .filter(|(_, rx)| find(&workflow, rx).is_none())
        .map(|(label, _)| *label)
        .collect();
    if find(&code_text(&workflow), r"continue-on-error").is_some() {
        missing.push("no continue-on-error");
    }
    if !missing.is_empty() {
        return (false, format!("missing: {}", missing.join(", ")));
    }
    match find(&workflow, required[0].1) {
        Some((number, _)) => (
            true,
            format!(
                "{}:{number} runs a timed, logged, release-blocking mkosi vm",
                path_for("workflow")
            ),
        ),
        None => (false, "missing: mkosi vm invocation".to_string()),
    }
}

fn g_boot_marker(root: &Path) -> (bool, String) {
    let workflow = read(root, "workflow");
    let image = read(root, "build_image");
    let marker = r"Started General Bots kiosk shell";
    let hits = [find(&workflow, marker), find(&image, marker)];
    let [Some(first), Some(second)] = hits else {
        return (
            false,
            "kiosk-shell boot marker missing in workflow or build-image.sh".to_string(),
        );
    };
    (
        true,
        format!(
            "{}:{} and {}:{} grep the boot marker",
            path_for("workflow"),
            first.0,
            path_for("build_image"),
            second.0
        ),
    )
}

fn g_verifier_in_ci(root: &Path) -> (bool, String) {
    let release = read(root, "release");
    let workflow = read(root, "workflow");
    let call = find(&release, r#"bash\s+"\$VERIFIER""#);
    let ci_call = find(&workflow, r"build-release-image\.sh");
    let (Some(call), Some(ci_call)) = (call, ci_call) else {
        return (
            false,
            "verifier call in build-release-image.sh or its CI invocation is missing".to_string(),
        );
    };
    (
        true,
        format!(
            "{}:{} -> {}:{} invokes the verifier",
            path_for("release"),
            call.0,
            path_for("workflow"),
            ci_call.0
        ),
    )
}

fn g_schema(root: &Path) -> (bool, String) {
    let text = read(root, "verifier");
    let parts = [
        r#"EXPECTED_SCHEMA="gb-os-appliance/1""#,
        r"actual_schema=\$\(manifest_get schema\)",
        r#"die\s+"manifest schema mismatch"#,
    ];
    let missing: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|rx| find(&text, rx).is_none())
        .collect();
    if !missing.is_empty() {
        return (
            false,
            format!("missing schema guard fragments: {}", missing.join(", ")),
        );
    }
    match find(&text, parts[0]) {
        Some((number, _)) => (
            true,
            format!(
                "{}:{number} rejects an unknown manifest schema",
                path_for("verifier")
            ),
        ),
        None => (false, "missing schema guard fragments".to_string()),
    }
}

fn g_min_markers(root: &Path) -> (bool, String) {
    let text = read(root, "verifier");
    let parts = [
        r"MIN_MARKERS=10",
        r"marker_count=\$\(awk",
        r#"\[ "\$marker_count" -ge "\$MIN_MARKERS" \]"#,
        r#"die\s+"manifest has too few marker/path rows"#,
    ];
    let missing: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|rx| find(&text, rx).is_none())
        .collect();
    if !missing.is_empty() {
        return (
            false,
            format!("missing minimum-marker fragments: {}", missing.join(", ")),
        );
    }
    match find(&text, parts[0]) {
        Some((number, _)) => (
            true,
            format!(
                "{}:{number} refuses a vacuously empty manifest",
                path_for("verifier")
            ),
        ),
        None => (false, "missing minimum-marker fragments".to_string()),
    }
}

fn g_root_mount_fail(root: &Path) -> (bool, String) {
    let text = read(root, "verifier");
    let parts = [
        r"fail\(\)\s*\{\s*record FAIL",
        r"fail root\.mount",
        r#"\[ "\$failed" -eq 0 \]"#,
    ];
    let missing: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|rx| find(&text, rx).is_none())
        .collect();
    if !missing.is_empty() {
        return (
            false,
            format!("missing root.mount fail-closed fragments: {}", missing.join(", ")),
        );
    }
    match find(&text, parts[1]) {
        Some((number, _)) => (
            true,
            format!(
                "{}:{number} records root.mount FAIL and aggregates it",
                path_for("verifier")
            ),
        ),
        None => (false, "missing root.mount fail-closed fragments".to_string()),
    }
}

fn g_gate_wiring(root: &Path) -> (bool, String) {
    let workflow = read(root, "workflow");
    let parts = [
        r"pull_request:",
        r"desktop/os/\*\*",
        r"botserver/crates/botsettings/\*\*",
        r"needs: laptop-acceptance-offline",
        r"bash desktop/os/tests/laptop-acceptance\.sh",
    ];
    let missing: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|rx| find(&workflow, rx).is_none())
        .collect();
    if !missing.is_empty() {
        return (
            false,
            format!("missing gate wiring fragments: {}", missing.join(", ")),
        );
    }
    match find(&workflow, parts[3]) {
        Some((number, _)) => (
            true,
            format!(
                "{}:{number} gates the image job on the offline harness",
                path_for("workflow")
            ),
        ),
        None => (false, "missing gate wiring fragments".to_string()),
    }
}

fn token_guarantee(
    root: &Path,
    key: &str,
    tokens: &[&str],
    label: &str,
) -> (bool, String) {
    let text = read(root, key);
    if text.is_empty() {
        return (false, format!("{} missing or unreadable", path_for(key)));
    }
    let code = code_text(&text);
    let missing: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|token| find(&code, &regex::escape(token)).is_none())
        .collect();
    if !missing.is_empty() {
        return (
            false,
            format!("missing {label} tokens: {}", missing.join(", ")),
        );
    }
    (
        true,
        format!(
            "{}: {label} present ({} tokens; static only, no VM run)",
            path_for(key),
            tokens.len()
        ),
    )
}

fn g_qemu_laptop_profile(root: &Path) -> (bool, String) {
    token_guarantee(root, "qemu_profile", &QEMU_PROFILE_TOKENS, "laptop QEMU profile")
}

fn g_scripted_shell_uat(root: &Path) -> (bool, String) {
    token_guarantee(root, "shell_uat", &SHELL_UAT_TOKENS, "scripted shell UAT")
}

fn g_app_launch_assertion(root: &Path) -> (bool, String) {
    let code = code_text(&read(root, "shell_uat"));
    let launcher = find(&code, r"assert_app_launch\(\)\s*\{");
    let assertion = find(&code, r#"\[\s*"\$after"\s*-gt\s*"\$before"\s*\]"#);
    let input_hit = find(&code, r"xdotool\s+mousemove");
    let (Some(launcher), Some(assertion), Some(input_hit)) = (launcher, assertion, input_hit)
    else {
        return (
            false,
            "app-launch function, window-count assertion or mouse input missing in the scripted shell UAT"
                .to_string(),
        );
    };
    (
        true,
        format!(
            "{}:{} asserts an app window after scripted input (assertion at :{}, input at :{}; runtime still unverified)",
            path_for("shell_uat"),
            launcher.0,
            assertion.0,
            input_hit.0
        ),
    )
}

type Guarantee = (&'static str, fn(&Path) -> (bool, String));

fn guarantees() -> [Guarantee; 10] {
    [
        ("QEMU_SMOKE_GATE", g_smoke),
        ("SMOKE_BOOT_TO_SHELL_MARKER", g_boot_marker),
        ("VERIFIER_INVOKED_IN_CI", g_verifier_in_ci),
        ("VERIFIER_SCHEMA_GUARD", g_schema),
        ("VERIFIER_MIN_MARKER_ROWS", g_min_markers),
        ("VERIFIER_ROOT_MOUNT_FAIL_CLOSED", g_root_mount_fail),
        ("PR_AND_RELEASE_GATE_WIRING", g_gate_wiring),
        ("QEMU_LAPTOP_PROFILE", g_qemu_laptop_profile),
        ("SCRIPTED_SHELL_UAT", g_scripted_shell_uat),
        ("APP_LAUNCH_ASSERTION", g_app_launch_assertion),
    ]
}

fn criterion(
    root: &Path,
    sources: &[String],
    rx: &str,
    gap_detail: &str,
    auto_detail: &str,
) -> (&'static str, String) {
    match find_any(root, sources, rx) {
        Some(hit) => (
            "AUTOMATED",
            format!("{} — {auto_detail}", evidence(Some(&hit))),
        ),
        None => ("GAP", format!("no script/test found — {gap_detail}")),
    }
}

fn harness_gap(root: &Path, paths: &[String], rx: &str) -> (&'static str, String) {
    match find_any(root, paths, rx) {
        Some(hit) => (
            "GAP",
            format!(
                "scripted harness PRESENT at {}; runtime-unverified (no booted VM/shell evidence or attached artifacts)",
                evidence(Some(&hit))
            ),
        ),
        None => (
            "GAP",
            "no scripted harness found and no runtime evidence".to_string(),
        ),
    }
}

fn matrix_rows(root: &Path) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for line in read(root, "matrix").lines() {
        let stripped = line.trim();
        if stripped.is_empty()
            || stripped.starts_with('#')
            || stripped.starts_with("case_id")
        {
            continue;
        }
        rows.push(stripped.split('|').map(|field| field.trim().to_string()).collect());
    }
    rows
}

type Row = (String, String, &'static str, String);

fn criteria(root: &Path) -> Vec<Row> {
    let sources = source_paths(root);
    let workflow = vec![path_for("workflow").to_string()];
    let mut rows: Vec<Row> = Vec::new();
    let matrix_path = path_for("matrix");

    let hit = find_any(root, &workflow, r"Started General Bots kiosk shell");
    rows.push((
        "SMOKE-BOOT".to_string(),
        "QEMU smoke asserts boot-to-kiosk-shell marker".to_string(),
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!(
            "{} — text marker only; no visual desktop proof",
            evidence(hit.as_ref())
        ),
    ));

    let (status, detail) = harness_gap(
        root,
        &sources,
        r"(?:launch|open)\s+(?:an?\s+)?(?:app|chat|shell)|app.{0,20}launch|TOOL_EXEC",
    );
    rows.push((
        "SMOKE-APP".to_string(),
        "at least one app launch assertion in the smoke".to_string(),
        status,
        detail,
    ));

    let mut status = "GAP";
    let mut detail = "release packaging does not invoke the verifier".to_string();
    if let Some(call) = find_any(root, &[path_for("release").to_string()], r#"bash\s+"\$VERIFIER""#) {
        status = "AUTOMATED";
        detail = format!(
            "{} — release packaging invokes the verifier in CI",
            evidence(Some(&call))
        );
    }
    rows.push((
        "VERIFIER-CI".to_string(),
        "appliance verifier is invoked in CI before blessing".to_string(),
        status,
        detail,
    ));

    let device_checks = [
        ("C1.1", "QEMU profile: fake battery", r"(?:-device|fake)[^|]{0,40}battery"),
        ("C1.2", "QEMU profile: mac80211_hwsim Wi-Fi", r"mac80211_hwsim"),
        ("C1.3", "QEMU profile: audio device", r"-device[^|]{0,40}(?:ich9|ac97|hda|sound)"),
        ("C1.4", "QEMU profile: second head", r"second head|two heads|dual.?head"),
    ];
    for (cid, title, rx) in device_checks {
        let (status, detail) = harness_gap(root, &sources, rx);
        rows.push((cid.to_string(), title.to_string(), status, detail));
    }

    let scripted = [
        ("C1.5", "scripted: shell visible in booted image", SCREENSHOT_RX),
        (
            "C1.6",
            "scripted: chat message round-trip",
            r"chat.{0,40}round.?trip|send.{0,20}(?:message|chat).{0,40}(?:assert|expect|grep)",
        ),
        (
            "C1.7",
            "scripted: tray indicators present/live",
            r"tray.{0,40}(?:visible|present|assert)",
        ),
        (
            "C1.8",
            "scripted: power menu opens",
            r"power.menu.{0,40}(?:open|assert|click)",
        ),
        (
            "C1.9",
            "scripted: lock requires the credential",
            r"lock.{0,40}(?:credential|password).{0,40}(?:assert|expect|test)",
        ),
    ];
    for (cid, title, rx) in scripted {
        let (status, detail) = harness_gap(root, &sources, rx);
        rows.push((cid.to_string(), title.to_string(), status, detail));
    }

    let serial = find_any(root, &workflow, r"vm-smoke\.log");
    let screenshot = find_any(root, &sources, SCREENSHOT_RX);
    rows.push((
        "C2".to_string(),
        "screenshots + serial log on every OS-shell closure".to_string(),
        "GAP",
        format!(
            "serial log artifact {}; screenshots {}; capture is scripted but runtime-unverified; no issue-closure attachment automation",
            evidence(serial.as_ref()),
            evidence(screenshot.as_ref())
        ),
    ));

    let matrix = matrix_rows(root);
    let required_classes = ["intel laptop", "amd laptop", "wi-fi-only", "external-display"];
    let blob = matrix
        .iter()
        .map(|row| row.join(" "))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let covered: Vec<&str> = required_classes
        .iter()
        .copied()
        .filter(|name| blob.contains(name))
        .collect();
    if !matrix.is_empty() && covered.len() == required_classes.len() {
        rows.push((
            "C3a".to_string(),
            "hardware matrix data declares the required classes".to_string(),
            "AUTOMATED",
            format!(
                "{matrix_path}: {} cases; {}",
                matrix.len(),
                covered.join(", ")
            ),
        ));
    } else {
        let missing: Vec<&str> = required_classes
            .iter()
            .copied()
            .filter(|name| !covered.contains(name))
            .collect();
        rows.push((
            "C3a".to_string(),
            "hardware matrix data declares the required classes".to_string(),
            "GAP",
            format!("missing classes: {}", missing.join(", ")),
        ));
    }

    let pending = matrix
        .iter()
        .filter(|row| {
            row.last()
                .is_some_and(|last| last.to_uppercase() == "PENDING")
        })
        .count();
    if !matrix.is_empty() && pending == 0 {
        rows.push((
            "C3b".to_string(),
            "physical runs with model/firmware evidence recorded".to_string(),
            "AUTOMATED",
            format!("{matrix_path}: no PENDING cases"),
        ));
    } else {
        rows.push((
            "C3b".to_string(),
            "physical runs with model/firmware evidence recorded".to_string(),
            "GAP",
            format!(
                "{pending}/{} cases PENDING; masked models/firmware, no screenshots",
                matrix.len()
            ),
        ));
    }

    let (mut status, mut detail) = criterion(
        root,
        &workflow,
        r"pull_request:",
        "PR trigger absent",
        "PR trigger declared",
    );
    if status == "AUTOMATED" {
        let result = criterion(
            root,
            &workflow,
            r"desktop/os/\*\*",
            "desktop/os/** path filter absent",
            "desktop/os/** path filter present",
        );
        status = result.0;
        detail = result.1;
    }
    if status == "AUTOMATED" {
        let result = criterion(
            root,
            &workflow,
            r"botsettings/\*\*",
            "botsettings path filter absent",
            "botsettings path filter present",
        );
        status = result.0;
        detail = result.1;
    }
    rows.push((
        "C4a".to_string(),
        "gate runs on PRs touching OS/shell/botsettings".to_string(),
        status,
        detail,
    ));

    let (status, detail) = criterion(
        root,
        &workflow,
        r"needs: laptop-acceptance-offline",
        "image job does not depend on the gate",
        "image job depends on the offline gate",
    );
    rows.push((
        "C4b".to_string(),
        "gate blocks publishing a release ISO on failure".to_string(),
        status,
        detail,
    ));

    let (status, detail) = harness_gap(root, &sources, INPUT_RX);
    rows.push((
        "C5".to_string(),
        "no terminal: every scenario uses mouse+keyboard".to_string(),
        status,
        detail,
    ));

    rows
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root_arg: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root_arg = Some(value.clone()),
                    None => {
                        eprintln!("error: argument --root: expected one argument");
                        return ExitCode::from(2);
                    }
                }
            }
            "-h" | "--help" => {
                println!("usage: check-laptop-gate-audit [--root DIR]");
                return ExitCode::SUCCESS;
            }
            other => {
                if let Some(value) = other.strip_prefix("--root=") {
                    root_arg = Some(value.to_string());
                } else {
                    eprintln!("error: unrecognized arguments: {other}");
                    return ExitCode::from(2);
                }
            }
        }
        index += 1;
    }
    let root_raw = root_arg.unwrap_or_else(|| repo_root().to_string_lossy().into_owned());
    let root = resolve_root(Path::new(&root_raw));

    println!("Laptop gate static audit (#2471)\nroot: {}", root.display());
    let ci = read(&root, "ci");
    let mut ci_jobs: Vec<&str> = Vec::new();
    let job_patterns = [
        ("ISO/appliance", r"generalbots-os|mkosi vm|verify-image"),
        ("ISO job id", r"^\s{2}\S*(?:iso|appliance)\S*:\s*$"),
    ];
    for (name, pattern) in job_patterns {
        let matched = match RegexBuilder::new(pattern).multi_line(true).build() {
            Ok(rx) => rx.is_match(&ci),
            Err(_) => false,
        };
        if matched {
            ci_jobs.push(name);
        }
    }
    let ci_jobs_text = if ci_jobs.is_empty() {
        "none".to_string()
    } else {
        ci_jobs.join(", ")
    };
    println!(
        "note: ci.yml OS/ISO jobs found: {ci_jobs_text} (gate lives in desktop-os-iso.yml)\n"
    );

    println!("Hard guarantees (asserted; a missing one exits 1):");
    let mut failures: Vec<&str> = Vec::new();
    let checks = guarantees();
    for (name, check) in checks {
        let (ok, detail) = check(&root);
        println!(
            "  [{}] {name}: {detail}",
            if ok { "OK  " } else { "MISS" }
        );
        if !ok {
            failures.push(name);
        }
    }

    println!("\nIssue criteria ([AUTOMATED] = scripted check exists, [GAP] = honest omission):");
    let rows = criteria(&root);
    let mut automated = 0usize;
    let mut gaps = 0usize;
    for (cid, title, status, detail) in &rows {
        if *status == "AUTOMATED" {
            automated += 1;
        } else {
            gaps += 1;
        }
        println!("  [{status:<9}] {cid:<10} {title} — {detail}");
    }

    println!(
        "\nSummary: guarantees={}/{} criteria AUTOMATED={} GAP={} (total={})",
        checks.len() - failures.len(),
        checks.len(),
        automated,
        gaps,
        rows.len()
    );
    if !failures.is_empty() {
        println!(
            "verdict: FAIL — missing guarantee(s): {}",
            failures.join(", ")
        );
        return ExitCode::from(1);
    }
    println!(
        "verdict: PASS (static) — GAP lines are NOT failures; real laptop UAT is hardware-blocked, issue stays OPEN"
    );
    ExitCode::SUCCESS
}

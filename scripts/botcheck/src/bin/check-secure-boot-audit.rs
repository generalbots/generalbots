//! Port of scripts/check_secure_boot_audit.py.
//! Read-only static audit of Secure Boot / signed-UKI readiness (#2478).

use regex::RegexBuilder;
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const MKOSI: &str = "desktop/os/mkosi.conf";
const SB_CONF: &str = "desktop/os/mkosi.conf.d/20-secure-boot.conf";
const RELEASE_PROFILE: &str = "desktop/os/mkosi.profiles/secure-boot-release.conf";
const MEASURED_PROFILE: &str = "desktop/os/mkosi.profiles/secure-boot-measured.conf";
const BUILD_IMAGE: &str = "desktop/os/build-image.sh";
const KEYGEN: &str = "desktop/os/generate-secure-boot-keys.sh";
const README: &str = "desktop/os/README.md";
const RUNBOOK: &str = "desktop/os/README-secure-boot.md";
const PCR_CAPTURE: &str = "desktop/os/diagnostics/capture-measured-boot.sh";
const FALLBACK_ARTIFACT: &str = "desktop/os/diagnostics/secure-boot-fallback.txt";
const VERIFIER: &str = "desktop/os/release/verify-image.sh";
const WORKFLOW: &str = ".github/workflows/desktop-os-iso.yml";

const USAGE: &str = "usage: check-secure-boot-audit [--root DIR]";

type Hit = (usize, String);
type AnyHit = (String, usize, String);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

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
    if normalized.as_os_str().is_empty() { absolute } else { normalized }
}

fn py_splitlines(src: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut iter = src.char_indices().peekable();
    while let Some((index, ch)) = iter.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r' | '\u{0b}' | '\u{0c}' | '\u{1c}' | '\u{1d}' | '\u{1e}'
                | '\u{85}' | '\u{2028}' | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        if let Some(line) = src.get(start..index) {
            lines.push(line);
        }
        let mut next_start = index + ch.len_utf8();
        if ch == '\r' {
            if let Some(&(next_index, '\n')) = iter.peek() {
                iter.next();
                next_start = next_index + 1;
            }
        }
        start = next_start;
    }
    if start < src.len() {
        if let Some(line) = src.get(start..) {
            lines.push(line);
        }
    }
    lines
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

fn is_code(line: &str) -> bool {
    let stripped = line.trim();
    if stripped.is_empty() || stripped.starts_with('#') || stripped.starts_with("//") {
        return false;
    }
    if stripped.to_uppercase().contains("SKIP") {
        return false;
    }
    let mut chars = stripped.chars();
    match chars.next() {
        Some(ch) if ch.is_ascii_lowercase() => {}
        _ => return true,
    }
    for ch in chars {
        if ch == '\t' {
            return false;
        }
        if !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '.' | '-')) {
            return true;
        }
    }
    true
}

fn find(text: &str, pattern: &str) -> Result<Option<Hit>, regex::Error> {
    let rx = RegexBuilder::new(pattern).case_insensitive(true).build()?;
    for (number, line) in py_splitlines(text).into_iter().enumerate() {
        if is_code(line) && rx.is_match(line) {
            let trimmed = line.trim();
            let snippet: String = trimmed.chars().take(115).collect();
            return Ok(Some((number + 1, snippet)));
        }
    }
    Ok(None)
}

fn find_any(root: &Path, paths: &[&str], pattern: &str) -> Result<Option<AnyHit>, regex::Error> {
    for rel in paths {
        if let Some((line, text)) = find(&read_rel(root, rel), pattern)? {
            return Ok(Some(((*rel).to_string(), line, text)));
        }
    }
    Ok(None)
}

fn raw_code_lines(text: &str) -> Vec<String> {
    py_splitlines(text)
        .into_iter()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('#')
                || trimmed.starts_with("//")
            {
                None
            } else {
                Some(trimmed.to_string())
            }
        })
        .collect()
}

fn evidence_any(hit: Option<&AnyHit>) -> String {
    match hit {
        Some((rel, line, text)) => format!("{rel}:{line} ({text})"),
        None => "none".to_string(),
    }
}

fn evidence_pair(hit: Option<&Hit>) -> String {
    match hit {
        Some((line, text)) => format!(":{line} ({text})"),
        None => "none".to_string(),
    }
}

fn missing_fragments(text: &str, parts: &[&str]) -> Result<Vec<String>, regex::Error> {
    let mut missing = Vec::new();
    for rx in parts {
        if find(text, rx)?.is_none() {
            missing.push((*rx).to_string());
        }
    }
    Ok(missing)
}

fn get_hit<'a>(hits: &'a BTreeMap<&str, Hit>, key: &str) -> (usize, &'a str) {
    match hits.get(key) {
        Some((number, text)) => (*number, text.as_str()),
        None => (0, ""),
    }
}

fn line_no(hit: Option<Hit>) -> usize {
    match hit {
        Some((number, _)) => number,
        None => 0,
    }
}

fn any_line_matches(lines: &[String], pattern: &str, ci: bool) -> Result<bool, regex::Error> {
    let rx = RegexBuilder::new(pattern).case_insensitive(ci).build()?;
    Ok(lines.iter().any(|line| rx.is_match(line)))
}

fn g_uki_and_signing_key_path(root: &Path) -> Result<(bool, String), regex::Error> {
    let profile = read_rel(root, RELEASE_PROFILE);
    let image = read_rel(root, BUILD_IMAGE);
    let parts = [
        ("signed UKI", r"^UnifiedKernelImages=signed\s*$"),
        ("signed bootloader/shim", r"^ShimBootloader=signed\s*$"),
        ("signing key path", r"--secure-boot-key="),
        ("signing certificate path", r"--secure-boot-certificate="),
    ];
    let mut hits: BTreeMap<&str, Hit> = BTreeMap::new();
    for (name, rx) in parts {
        let source = if name.starts_with("signed") { &profile } else { &image };
        if let Some(hit) = find(source, rx)? {
            hits.insert(name, hit);
        }
    }
    if hits.len() != parts.len() {
        let absent = parts
            .iter()
            .filter(|(name, _)| !hits.contains_key(name))
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join(", ");
        let observed = if let Some(hit) = find(&profile, r"UnifiedKernelImages=")? {
            Some(hit)
        } else if let Some(hit) = find(&read_rel(root, SB_CONF), r"UnifiedKernelImages=")? {
            Some(hit)
        } else {
            find(&read_rel(root, MKOSI), r"UnifiedKernelImages=")?
        };
        let evidence = match observed {
            Some(ref hit) => evidence_pair(Some(hit)),
            None => "none".to_string(),
        };
        return Ok((false, format!(
            "[GAP] signed UKI/key path not declared (absent: {absent}); recipe evidence: {evidence} — no fake PASS"
        )));
    }
    let (uki_n, uki_s) = get_hit(&hits, "signed UKI");
    let (boot_n, boot_s) = get_hit(&hits, "signed bootloader/shim");
    let (key_n, key_s) = get_hit(&hits, "signing key path");
    let (cert_n, cert_s) = get_hit(&hits, "signing certificate path");
    Ok((true, format!(
        "{RELEASE_PROFILE}:{uki_n} {uki_s}; :{boot_n} {boot_s}; {BUILD_IMAGE}:{key_n} {key_s}; :{cert_n} {cert_s}"
    )))
}

fn g_dev_unsigned_bootable(root: &Path) -> Result<(bool, String), regex::Error> {
    let conf = read_rel(root, SB_CONF);
    let image = read_rel(root, BUILD_IMAGE);
    let parts = [
        ("unsigned UKI default", conf.as_str(), r"^UnifiedKernelImages=unsigned\s*$"),
        ("SecureBoot=no", conf.as_str(), r"^SecureBoot=no\s*$"),
        ("dev-mode default", image.as_str(), r#"mode="\$\{GB_OS_BUILD_MODE:-dev\}""#),
    ];
    let mut hits: BTreeMap<&str, Hit> = BTreeMap::new();
    for (name, text, rx) in parts {
        if let Some(hit) = find(text, rx)? {
            hits.insert(name, hit);
        }
    }
    if hits.len() != parts.len() {
        let absent = parts
            .iter()
            .filter(|(name, _, _)| !hits.contains_key(name))
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>()
            .join(", ");
        return Ok((false, format!(
            "[GAP] dev unsigned/bootable default missing (absent: {absent}) — no fake PASS"
        )));
    }
    let (u_n, u_s) = get_hit(&hits, "unsigned UKI default");
    let (s_n, s_s) = get_hit(&hits, "SecureBoot=no");
    let (d_n, d_s) = get_hit(&hits, "dev-mode default");
    Ok((true, format!(
        "{SB_CONF}:{u_n} {u_s}; :{s_n} {s_s}; {BUILD_IMAGE}:{d_n} {d_s}"
    )))
}

fn g_release_fail_loud(root: &Path) -> Result<(bool, String), regex::Error> {
    let image = read_rel(root, BUILD_IMAGE);
    let parts = [
        r"RELEASE BUILD REFUSED: signing keys are missing",
        r#"if \[ -z "\$key" \] \|\| \[ -z "\$cert" \]"#,
        r"signing key file not found",
        r"signing key is not a PEM private key",
        r"--smoke requires --mode release",
    ];
    let missing = missing_fragments(&image, &parts)?;
    if !missing.is_empty() {
        return Ok((false, format!(
            "[GAP] release fail-loud guards absent: {} — no fake PASS",
            missing.join(", ")
        )));
    }
    let hit = line_no(find(&image, parts[0])?);
    Ok((true, format!(
        "{BUILD_IMAGE}:{hit} refuses missing/malformed keys; smoke requires release"
    )))
}

fn g_mok_runbook(root: &Path) -> Result<(bool, String), regex::Error> {
    let runbook = read_rel(root, RUNBOOK);
    let keygen = read_rel(root, KEYGEN);
    let a = find(&runbook, r"mokutil --import")?;
    let b = find(&keygen, r"mokutil --import")?;
    if a.is_none() || b.is_none() {
        return Ok((false, "[GAP] documented MOK enrolment path (mokutil --import) is missing — no fake PASS".to_string()));
    }
    Ok((true, format!(
        "{RUNBOOK}:{} and {KEYGEN}:{} document mokutil --import",
        line_no(a), line_no(b)
    )))
}

fn g_verifier(root: &Path, parts: &[&str], what: &str, detail: &str) -> Result<(bool, String), regex::Error> {
    let text = read_rel(root, VERIFIER);
    let missing = missing_fragments(&text, parts)?;
    if !missing.is_empty() {
        return Ok((false, format!(
            "[GAP] {what} absent: {} — no fake PASS", missing.join(", ")
        )));
    }
    let hit = match find(&text, parts[0])? {
        Some((line, _)) => line,
        None => 0,
    };
    Ok((true, format!("{VERIFIER}:{hit} {detail}")))
}

fn g_verifier_schema(root: &Path) -> Result<(bool, String), regex::Error> {
    g_verifier(root, &[
        r#"EXPECTED_SCHEMA="gb-os-appliance/1""#,
        r"manifest_get schema",
        r#"die "manifest schema mismatch"#,
    ], "verifier schema guard", "rejects an unknown manifest schema")
}

fn g_verifier_min_markers(root: &Path) -> Result<(bool, String), regex::Error> {
    g_verifier(root, &[
        r"MIN_MARKERS=10",
        r"marker_count=\$\(awk",
        r#"\[ "\$marker_count" -ge "\$MIN_MARKERS" \]"#,
        r#"die "manifest has too few marker/path rows"#,
    ], "verifier empty-manifest guard", "refuses a vacuously empty manifest")
}

fn g_verifier_boot_markers(root: &Path) -> Result<(bool, String), regex::Error> {
    let text = read_rel(root, VERIFIER);
    let parts = [
        r"boot\.partitions_min",
        r"pass boot\.esp|fail boot\.esp",
        r"manifest_all boot\.marker",
        r#"grep -qiF -- "\$marker""#,
    ];
    let missing = missing_fragments(&text, &parts)?;
    if !missing.is_empty() {
        return Ok((false, format!(
            "[GAP] verifier boot-marker checks absent: {} — no fake PASS", missing.join(", ")
        )));
    }
    let hit = match find(&text, parts[2])? {
        Some((line, _)) => line,
        None => 0,
    };
    Ok((true, format!(
        "{VERIFIER}:{hit} checks GPT/boot.esp and El Torito boot.marker rows"
    )))
}

fn g_smoke_ci_wired(root: &Path) -> Result<(bool, String), regex::Error> {
    let wf = read_rel(root, WORKFLOW);
    let image = read_rel(root, BUILD_IMAGE);
    let wf_parts = [r"build-image\.sh", r"--mode release", r"--smoke", r"generalbots-os-secure-boot"];
    let img_parts = [
        r"--firmware=uefi-secure-boot",
        r"--firmware-variables=microsoft-mok",
        r"Started General Bots kiosk shell",
    ];
    let mut missing: Vec<String> = missing_fragments(&wf, &wf_parts)?
        .into_iter().map(|rx| format!("workflow:{rx}")).collect();
    missing.extend(missing_fragments(&image, &img_parts)?
        .into_iter().map(|rx| format!("build-image:{rx}")));
    if !missing.is_empty() {
        return Ok((false, format!(
            "[GAP] OVMF SB smoke wiring absent: {} — no fake PASS", missing.join(", ")
        )));
    }
    let hit = line_no(find(&wf, wf_parts[3])?);
    Ok((true, format!(
        "{WORKFLOW}:{hit} uploads SB smoke evidence; wrapper uses uefi-secure-boot/microsoft-mok"
    )))
}

fn g_measured_boot_profile(root: &Path) -> Result<(bool, String), regex::Error> {
    let profile = read_rel(root, MEASURED_PROFILE);
    let parts = [r"SignExpectedPcr=yes", r"SplitArtifacts=pcrs"];
    let missing = missing_fragments(&profile, &parts)?;
    if !missing.is_empty() {
        return Ok((false, format!(
            "[GAP] optional measured-boot profile absent: {} — no fake PASS", missing.join(", ")
        )));
    }
    let hit = line_no(find(&profile, parts[0])?);
    Ok((true, format!(
        "{MEASURED_PROFILE}:{hit} declares signed PCRs and a pcrs artifact"
    )))
}

fn g_pcr_capture_artifact(root: &Path) -> Result<(bool, String), regex::Error> {
    let lines = raw_code_lines(&read_rel(root, PCR_CAPTURE));
    if lines.is_empty() {
        return Ok((false, "[GAP] PCR-capture script absent or empty — no fake PASS".to_string()));
    }
    let parts = [
        ("tpm2 source", r"command -v tpm2_pcrread"),
        ("kernel event-log fallback", r"binary_bios_measurements"),
        ("sha256 sanitisation", r"hashlib\.sha256\(\)"),
        ("explicit skip status", r#""status": "skip""#),
        ("--out option", r"--out\)"),
        ("--check option", r"--check\)"),
        ("sanitized JSON schema", r"gb-measured-boot/1"),
    ];
    let mut absent = Vec::new();
    for (name, rx) in parts {
        if !any_line_matches(&lines, rx, false)? {
            absent.push(name);
        }
    }
    let banned = [
        ("binary log dumped with cat", r"\bcat\s+.*binary_bios_measurements"),
        ("binary log dumped with od/xxd", r"\b(od|xxd)\b"),
        ("python prints raw data", r"\bprint\([^)]*\b(data|event|raw|digest)\b"),
    ];
    let mut leaks = Vec::new();
    for (name, rx) in banned {
        if any_line_matches(&lines, rx, true)? {
            leaks.push(name);
        }
    }
    if !absent.is_empty() || !leaks.is_empty() {
        let mut detail: Vec<String> = Vec::new();
        if !absent.is_empty() {
            detail.push(format!("absent: {}", absent.join(", ")));
        }
        if !leaks.is_empty() {
            detail.push(format!("unsafe raw-data output: {}", leaks.join(", ")));
        }
        return Ok((false, format!(
            "[GAP] PCR-capture guarantees failed ({}) — no fake PASS", detail.join("; ")
        )));
    }
    Ok((true, format!(
        "{PCR_CAPTURE}: tpm2_pcrread + bounded binary_bios_measurements fallback, sha256-only JSON, explicit skip status, --out/--check; raw data never dumped"
    )))
}

fn g_fallback_artifact(root: &Path) -> Result<(bool, String), regex::Error> {
    let lines = raw_code_lines(&read_rel(root, FALLBACK_ARTIFACT));
    let parts = [
        ("disable-SB guidance", r"disable Secure Boot"),
        ("Dell setup key", r"Dell.*F2"),
        ("Lenovo setup key", r"Lenovo.*F1"),
        ("ASUS setup key", r"ASUS.*(F2|Del)"),
        ("MOK enrolment pointer", r"mokutil --import"),
        ("runbook pointer", r"README-secure-boot\.md"),
    ];
    let mut absent = Vec::new();
    for (name, rx) in parts {
        if !any_line_matches(&lines, rx, true)? {
            absent.push(name);
        }
    }
    if !absent.is_empty() {
        return Ok((false, format!(
            "[GAP] fallback artifact missing ({}) — no fake PASS", absent.join(", ")
        )));
    }
    Ok((true, format!(
        "{FALLBACK_ARTIFACT}: disable-SB guidance + vendor key table + MOK/runbook pointer"
    )))
}

const GUARANTEES: [(&str, fn(&Path) -> Result<(bool, String), regex::Error>); 11] = [
    ("UKI_AND_SIGNING_KEY_PATH", g_uki_and_signing_key_path),
    ("DEV_UNSIGNED_BOOTABLE", g_dev_unsigned_bootable),
    ("RELEASE_FAIL_LOUD_MISSING_KEYS", g_release_fail_loud),
    ("MOK_ENROLMENT_RUNBOOK", g_mok_runbook),
    ("VERIFIER_SCHEMA_GUARD", g_verifier_schema),
    ("VERIFIER_MIN_MARKER_ROWS", g_verifier_min_markers),
    ("VERIFIER_BOOT_MARKERS", g_verifier_boot_markers),
    ("OVMF_SB_SMOKE_WIRED_IN_CI", g_smoke_ci_wired),
    ("MEASURED_BOOT_PROFILE", g_measured_boot_profile),
    ("PCR_CAPTURE_SANITIZED_ARTIFACT", g_pcr_capture_artifact),
    ("FALLBACK_RELEASE_ARTIFACT", g_fallback_artifact),
];

struct Row {
    cid: &'static str,
    title: &'static str,
    status: &'static str,
    detail: String,
}

fn row(cid: &'static str, title: &'static str, status: &'static str, detail: String) -> Row {
    Row { cid, title, status, detail }
}

fn criteria(root: &Path) -> Result<Vec<Row>, regex::Error> {
    let mut rows = Vec::new();
    let image = read_rel(root, BUILD_IMAGE);
    let conf = read_rel(root, SB_CONF);
    let readme = read_rel(root, README);
    let profile = read_rel(root, MEASURED_PROFILE);
    let wf = read_rel(root, WORKFLOW);

    let hit = find_any(root, &[RELEASE_PROFILE, BUILD_IMAGE],
        r"UnifiedKernelImages=signed|ShimBootloader=signed|--secure-boot-key=")?;
    rows.push(row("AC1a", "signed UKI + bootloader, checked-in policy",
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!("{} — static recipe/policy", evidence_any(hit.as_ref()))));

    let hit = find_any(root, &[RUNBOOK, KEYGEN], r"mokutil --import")?;
    rows.push(row("AC1b", "documented MOK enrolment path (unsigned-dev case)",
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!("{} — runbook text, not an enrolment", evidence_any(hit.as_ref()))));

    rows.push(row("AC1c", "MOK key enrolled in firmware/MokList on target", "GAP",
        "needs mokutil --import + reboot on hardware; no offline evidence".to_string()));

    let hit = find(&image, r"RELEASE BUILD REFUSED")?;
    rows.push(row("AC2a", "release build fails loudly on missing keys",
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!("{} — static guard", evidence_pair(hit.as_ref()))));

    let hit = find(&conf, r"^UnifiedKernelImages=unsigned\s*$")?;
    rows.push(row("AC2b", "development keeps a bootable unsigned UKI (declared)",
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!("{} — declaration only", evidence_pair(hit.as_ref()))));

    rows.push(row("AC2c", "development image observed to boot successfully", "GAP",
        "no offline mkosi vm boot observed; declaration is not runtime proof".to_string()));

    let doc0 = find(&readme, r"documented fallback is")?;
    let doc1 = find(&readme, r"set it to \*\*Disabled\*\*")?;
    let doc2 = find(&readme, r"Dell.*F2|Lenovo.*F1|ASUS.*Del")?;
    if let (Some(first), Some(_), Some(_)) = (&doc0, &doc1, &doc2) {
        rows.push(row("AC3a", "documented fallback + firmware-specific key names", "AUTOMATED",
            format!("{README}:{} (+ vendor key table) — static docs", first.0)));
    } else {
        rows.push(row("AC3a", "documented fallback + firmware-specific key names", "GAP",
            format!("{README}: fallback/vendor table incomplete")));
    }

    let (fb_ok, fb_detail) = g_fallback_artifact(root)?;
    rows.push(row("AC3b", "fallback in release-note artifacts + recovery screen (#2468)",
        if fb_ok { "AUTOMATED" } else { "GAP" },
        format!("{fb_detail} — shippable static artifact; on-screen rendering needs runtime UAT")));

    let hit = find(&wf, r"--smoke")?;
    rows.push(row("AC4a", "QEMU/OVMF SB smoke with MS keys wired in CI",
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!("{} — scripted CI step", evidence_pair(hit.as_ref()))));

    rows.push(row("AC4b", "observed passing OVMF boot, SB ON + MS/MOK keys enrolled", "GAP",
        "CI step is written but no passing run observed offline".to_string()));
    rows.push(row("AC4c", "real laptop boots with Secure Boot ON", "GAP",
        "hardware-blocked; no physical machine in this pass".to_string()));

    let hit = find(&profile, r"SignExpectedPcr=yes")?;
    rows.push(row("AC5a", "optional measured-boot profile declares signed PCRs",
        if hit.is_some() { "AUTOMATED" } else { "GAP" },
        format!("{} — static config", evidence_pair(hit.as_ref()))));

    let (pcr_ok, pcr_detail) = g_pcr_capture_artifact(root)?;
    rows.push(row("AC5b", "TPM PCR values recorded into diagnostics bundle",
        if pcr_ok { "AUTOMATED" } else { "GAP" },
        format!("{pcr_detail} — capture path + measured profile; real values need a TPM")));

    rows.push(row("AC5c", "real PCR values observed on a TPM-equipped machine", "GAP",
        "no TPM/tools in this environment; capture script emits an explicit skip, never fabricated values".to_string()));
    Ok(rows)
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = repo_root();
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("error: argument --root: expected one argument");
                        eprintln!("{USAGE}");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            other => match other.strip_prefix("--root=") {
                Some(value) => root = PathBuf::from(value),
                None => {
                    eprintln!("error: unrecognized argument: {other}");
                    eprintln!("{USAGE}");
                    return Ok(ExitCode::from(2));
                }
            },
        }
        index += 1;
    }
    let root = resolve_root(&root);
    println!("Secure Boot / signed UKI static audit (#2478)\nroot: {}", root.display());
    println!("note: no literal sbverify/sbsign call exists; mkosi signs via --secure-boot-key/--secure-boot-certificate (the asserted key path).\n");
    println!("Static guarantees (asserted; a missing one is an explicit GAP and exits 1):");
    let mut failures = Vec::new();
    for (name, check) in GUARANTEES {
        let (ok, detail) = check(&root)?;
        println!("  [{}] {name}: {detail}", if ok { "OK  " } else { "MISS" });
        if !ok {
            failures.push(name);
        }
    }
    println!("\nIssue criteria ([AUTOMATED] = real script/config, [GAP] = honest omission):");
    let rows = criteria(&root)?;
    let automated = rows.iter().filter(|row| row.status == "AUTOMATED").count();
    let gaps = rows.len() - automated;
    for row in &rows {
        println!("  [{:<9}] {:<5} {} — {}", row.status, row.cid, row.title, row.detail);
    }
    println!(
        "\nSummary: guarantees={}/{} criteria AUTOMATED={} GAP={} (total={})",
        GUARANTEES.len() - failures.len(), GUARANTEES.len(), automated, gaps, rows.len()
    );
    if !failures.is_empty() {
        println!("verdict: FAIL — missing declared static guarantee(s): {}", failures.join(", "));
        return Ok(ExitCode::FAILURE);
    }
    println!("verdict: PASS (static) — criteria GAP lines are NOT failures; firmware enrolment, OVMF run and real-hardware Secure Boot UAT are blocked, issue stays OPEN");
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-secure-boot-audit: {error}");
            ExitCode::FAILURE
        }
    }
}

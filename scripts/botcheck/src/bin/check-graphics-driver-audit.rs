//! Static audit of the OS graphics / VA-API driver support.
//!
//! Port of scripts/check_graphics_driver_audit.py. Read-only: it never boots an
//! image, probes a GPU, runs `vainfo`, starts a browser or calls cargo.

use regex::Regex;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const MANIFEST: &str = "desktop/os/mkosi.conf";
const DROPIN: &str = "desktop/os/mkosi.conf.d/45-graphics.conf";
const DETECTOR: &str = "desktop/os/graphics/extra/usr/local/libexec/gb-graphics/detect-graphics.sh";
const PROFILES: &str =
    "desktop/os/graphics/extra/usr/local/libexec/gb-graphics/gpu-driver-profiles.psv";
const README: &str = "desktop/os/graphics/README.md";
const GUARD: &str = "scripts/botcheck/src/bin/check-graphics-support.rs";
const DIAG_HTML: &str = "botui/ui/suite/settings/partials/15_os_appliance.html";
const DIAG_REPORT: &str = "desktop/os/tests/step_99_report.sh";
const CHECK_SOURCES: [&str; 4] = [
    ".github/workflows/ci.yml",
    ".github/workflows/desktop-os-iso.yml",
    "scripts/build_iso.sh",
    "scripts/build_vm_image.sh",
];

type Res<T> = Result<T, Box<dyn Error>>;
type Check = fn(&Path) -> Res<(bool, String)>;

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
        Err(exc) => {
            eprintln!("[warn] unreadable {rel}: {exc}");
            String::new()
        }
    }
}

fn code_lines(text: &str) -> String {
    text.lines()
        .filter(|line| {
            let stripped = line.trim();
            !stripped.is_empty() && !line.trim_start().starts_with('#')
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn line_of(text: &str, pattern: &str) -> Res<usize> {
    let rx = Regex::new(pattern)?;
    for (index, line) in text.lines().enumerate() {
        let stripped = line.trim();
        if !stripped.is_empty() && !stripped.starts_with('#') && rx.is_match(line) {
            return Ok(index + 1);
        }
    }
    Ok(0)
}

fn valid_package(word: &str) -> bool {
    let mut chars = word.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '.' | '-'))
}

fn parse_packages(text: &str) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    let mut in_block = false;
    for raw in text.lines() {
        let stripped = raw.trim();
        if stripped.is_empty() || stripped.starts_with('#') {
            continue;
        }
        if stripped.starts_with('[') {
            in_block = false;
            continue;
        }
        if raw.chars().next().map(|c| c.is_whitespace()).unwrap_or(false) {
            if in_block {
                let token = stripped
                    .splitn(2, '#')
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('\\')
                    .trim();
                for word in token.split_whitespace() {
                    if valid_package(word) {
                        found.insert(word.to_string());
                    }
                }
            }
            continue;
        }
        let (key, value) = match stripped.split_once('=') {
            Some(pair) => pair,
            None => {
                in_block = false;
                continue;
            }
        };
        in_block = key.trim() == "Packages";
        if in_block {
            let token = value
                .splitn(2, '#')
                .next()
                .unwrap_or("")
                .trim_end_matches('\\')
                .trim();
            for word in token.split_whitespace() {
                if valid_package(word) {
                    found.insert(word.to_string());
                }
            }
        }
    }
    found
}

fn collect_files(
    dir: &Path,
    root: &Path,
    suffix: &str,
    recursive: bool,
    out: &mut Vec<String>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if file_type.is_dir() {
            if recursive {
                collect_files(&path, root, suffix, recursive, out);
            }
        } else {
            let matches_suffix = match path.file_name().and_then(|name| name.to_str()) {
                Some(name) => name.ends_with(suffix),
                None => false,
            };
            if matches_suffix {
                if let Ok(rel) = path.strip_prefix(root) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
}

fn glob_relative(root: &Path, dir_rel: &str, suffix: &str, recursive: bool) -> Vec<String> {
    let mut out = Vec::new();
    collect_files(&root.join(dir_rel), root, suffix, recursive, &mut out);
    out.sort();
    out
}

fn source_hits(root: &Path, pattern: &str, paths: Option<&[String]>) -> Res<Vec<String>> {
    let default_paths = if paths.is_none() {
        let mut all: Vec<String> = CHECK_SOURCES.iter().map(|s| s.to_string()).collect();
        all.extend(glob_relative(root, "desktop/os/tests", ".sh", false));
        all
    } else {
        Vec::new()
    };
    let list: &[String] = match paths {
        Some(list) => list,
        None => &default_paths,
    };
    let rx = Regex::new(pattern)?;
    let mut hits = Vec::new();
    for rel in list {
        let code = code_lines(&read_rel(root, rel));
        if rx.is_match(&code) {
            hits.push(rel.clone());
        }
    }
    Ok(hits)
}

// --- hard guarantees: a missing one is a real failure -------------------------

fn g_image_packages(root: &Path) -> Res<(bool, String)> {
    let pkg = parse_packages(&read_rel(root, MANIFEST));
    let need = [
        "libgl1-mesa-dri",
        "libegl-mesa0",
        "libgbm1",
        "libva2",
        "mesa-va-drivers",
        "vainfo",
        "libwebkit2gtk-4.1-0",
    ];
    let mut missing: Vec<&str> = need
        .iter()
        .copied()
        .filter(|name| !pkg.contains(*name))
        .collect();
    missing.sort_unstable();
    if !missing.is_empty() {
        return Ok((
            false,
            format!("mkosi.conf Packages= missing: {}", missing.join(", ")),
        ));
    }
    let has_vendor = pkg.contains("intel-media-va-driver") || pkg.contains("i965-va-driver");
    if !has_vendor {
        return Ok((
            false,
            "mkosi.conf Packages= missing VA vendor driver (intel-media/i965)".to_string(),
        ));
    }
    Ok((
        true,
        format!("{MANIFEST}: Mesa/GBM, VA-API, VA vendor and WebKitGTK packages present"),
    ))
}

fn g_swrast_gbm(root: &Path) -> Res<(bool, String)> {
    let text = read_rel(root, DETECTOR);
    let sw = line_of(&text, r"GBM_BACKEND=swrast")?;
    let drm = line_of(&text, r"GBM_BACKEND=drm")?;
    let branch = line_of(&text, r#"P_SW" = "1""#)?.max(line_of(&text, r"P_SW == 1")?);
    if sw == 0 || drm == 0 || branch == 0 {
        return Ok((
            false,
            "detect-graphics.sh lacks swrast/GBM software branch or drm hardware branch"
                .to_string(),
        ));
    }
    let lines: Vec<&str> = text.lines().collect();
    if !(branch < sw && sw < drm) {
        return Ok((
            false,
            "GBM_BACKEND=swrast is not gated by the software-profile branch".to_string(),
        ));
    }
    let has_else = lines
        .iter()
        .skip(sw - 1)
        .take(drm.saturating_sub(sw))
        .any(|line| line.trim().contains("else"));
    if !has_else {
        return Ok((
            false,
            "GBM_BACKEND=drm is unconditional (swrast fix regressed)".to_string(),
        ));
    }
    if line_of(&text, r#"gbm_backend="swrast""#)? == 0 {
        return Ok((
            false,
            "--audit planned_env no longer reports GBM_BACKEND=swrast".to_string(),
        ));
    }
    Ok((
        true,
        format!("{DETECTOR}:{sw} swrast for software profiles, :{drm} drm for hardware"),
    ))
}

fn g_webkit_fallback(root: &Path) -> Res<(bool, String)> {
    let detector = code_lines(&read_rel(root, DETECTOR));
    let required = [
        (
            r"WEBKIT_DISABLE_COMPOSITING_MODE=0",
            "WebKit software-path override",
        ),
        (
            r"LIBGL_ALWAYS_SOFTWARE=%s",
            "forced llvmpipe on software profiles",
        ),
        (
            r"falling back to SOFTWARE rendering",
            "explicit no-GPU fallback log",
        ),
    ];
    let mut missing = Vec::new();
    for (pattern, label) in required {
        let rx = Regex::new(pattern)?;
        if !rx.is_match(&detector) {
            missing.push(label);
        }
    }
    if !missing.is_empty() {
        return Ok((
            false,
            format!("detector missing: {}", missing.join(", ")),
        ));
    }
    let profiles_code = code_lines(&read_rel(root, PROFILES));
    let software: Vec<&str> = profiles_code
        .lines()
        .filter(|line| line.matches('|').count() == 9)
        .filter(|line| line.split('|').nth(7) == Some("1"))
        .collect();
    if software.is_empty() {
        return Ok((
            false,
            "no LIBGL_SW=1 software profile in gpu-driver-profiles.psv".to_string(),
        ));
    }
    if !read_rel(root, DROPIN).contains("graphics/extra") {
        return Ok((
            false,
            "45-graphics.conf no longer ships graphics/extra into the image".to_string(),
        ));
    }
    let readme = read_rel(root, README);
    if !readme.contains("llvmpipe") || !readme.contains("QEMU") {
        return Ok((
            false,
            "QEMU/llvmpipe software fallback is not documented".to_string(),
        ));
    }
    Ok((
        true,
        format!(
            "software fallback wired ({} profiles) and documented",
            software.len()
        ),
    ))
}

fn g_guard_script(root: &Path) -> Res<(bool, String)> {
    let guard = read_rel(root, GUARD);
    if guard.is_empty() {
        return Ok((
            false,
            "scripts/botcheck/src/bin/check-graphics-support.rs missing".to_string(),
        ));
    }
    for token in ["--self-test", "fn check(", "MISSING"] {
        if !guard.contains(token) {
            return Ok((
                false,
                format!("check-graphics-support lost '{token}'"),
            ));
        }
    }
    Ok((
        true,
        "check-graphics-support present with --check/--self-test".to_string(),
    ))
}

const GUARANTEES: [(&str, Check); 4] = [
    ("image-packages", g_image_packages),
    ("swrast-gbm-fix", g_swrast_gbm),
    ("webkit-software-fallback", g_webkit_fallback),
    ("manifest-guard-script", g_guard_script),
];

// --- #2481 criteria: AUTOMATED only with a real check in the tree -------------

fn c_mesa(root: &Path) -> Res<(bool, String)> {
    g_image_packages(root)
}

fn c_vaapi_image(root: &Path) -> Res<(bool, String)> {
    let pkg = parse_packages(&read_rel(root, MANIFEST));
    let need = ["libva2", "mesa-va-drivers", "vainfo", "gstreamer1.0-vaapi"];
    let mut missing: Vec<&str> = need
        .iter()
        .copied()
        .filter(|name| !pkg.contains(*name))
        .collect();
    missing.sort_unstable();
    if missing.is_empty() {
        Ok((true, format!("{MANIFEST}: VA-API packages present")))
    } else {
        Ok((false, format!("missing: {}", missing.join(", "))))
    }
}

fn c_swrast(root: &Path) -> Res<(bool, String)> {
    g_swrast_gbm(root)
}

fn c_webkit_fallback(root: &Path) -> Res<(bool, String)> {
    g_webkit_fallback(root)
}

fn c_guard(root: &Path) -> Res<(bool, String)> {
    let hits = source_hits(root, r"check-graphics-support", None)?;
    let ci_hit = hits.iter().any(|h| h.ends_with("ci.yml"));
    if !ci_hit {
        return Ok((
            false,
            "no check-graphics-support invocation in .github/workflows/ci.yml".to_string(),
        ));
    }
    Ok((true, hits.join(", ")))
}

fn c_vainfo(root: &Path) -> Res<(bool, String)> {
    let hits = source_hits(root, r"\bvainfo\b\s+(?:--?|\b)", None)?;
    if hits.is_empty() {
        Ok((
            false,
            "vainfo is only a package/comment; no runtime decode-profile check".to_string(),
        ))
    } else {
        Ok((true, hits.join(", ")))
    }
}

fn c_h264_cpu(root: &Path) -> Res<(bool, String)> {
    let hits = source_hits(
        root,
        r"(?:1080p|h\.264).{0,80}(?:cpu|threshold)|(?:cpu|threshold).{0,80}(?:1080p|h\.264)",
        None,
    )?;
    if hits.is_empty() {
        Ok((
            false,
            "no 1080p H.264 CPU-threshold measurement script".to_string(),
        ))
    } else {
        Ok((true, hits.join(", ")))
    }
}

fn c_hw_compositing(root: &Path) -> Res<(bool, String)> {
    let hits = source_hits(
        root,
        r"glxinfo|webk(?:it)?[^\n]{0,40}composit|composit[^\n]{0,40}llvmpipe",
        None,
    )?;
    if hits.is_empty() {
        Ok((
            false,
            "no hardware-compositing probe; --audit is sysfs-only and does not run vainfo"
                .to_string(),
        ))
    } else {
        Ok((true, hits.join(", ")))
    }
}

fn c_diag_strings(root: &Path) -> Res<(bool, String)> {
    let mut paths = vec![DIAG_HTML.to_string(), DIAG_REPORT.to_string()];
    paths.extend(glob_relative(
        root,
        "botui/ui/suite/settings",
        ".js",
        true,
    ));
    let hits = source_hits(
        root,
        r"graphics_support|driver_class|gpu.?driver",
        Some(&paths),
    )?;
    if hits.is_empty() {
        Ok((
            false,
            "no GPU/driver strings found in support-bundle/report sources (#2468)".to_string(),
        ))
    } else {
        Ok((true, hits.join(", ")))
    }
}

fn c_battery(root: &Path) -> Res<(bool, String)> {
    let hits = source_hits(
        root,
        r"(?:idle|discharge).{0,40}(?:30\s*min|drain)|battery.{0,40}drain",
        None,
    )?;
    if hits.is_empty() {
        Ok((
            false,
            "no 30-minute idle battery-drain comparison script".to_string(),
        ))
    } else {
        Ok((true, hits.join(", ")))
    }
}

fn c_image_boot(root: &Path) -> Res<(bool, String)> {
    let hits = source_hits(root, r"60-gb-graphics\.conf", None)?;
    if hits.is_empty() {
        Ok((
            false,
            "no booted-image check that the graphics env reaches the WebKit session".to_string(),
        ))
    } else {
        Ok((true, hits.join(", ")))
    }
}

fn c_multimonitor(root: &Path) -> Res<(bool, String)> {
    let hits = source_hits(
        root,
        r"xrandr|wlr-randr|multi.?monitor|external.?display.{0,40}arrange",
        None,
    )?;
    if hits.is_empty() {
        Ok((
            false,
            "no multi-monitor arrangement check (adjacent #2456, not a #2481 criterion)"
                .to_string(),
        ))
    } else {
        Ok((true, hits.join(", ")))
    }
}

const CRITERIA: [(&str, bool, Check); 12] = [
    ("Mesa userspace drivers in image", true, c_mesa),
    ("VA-API packages + tools in image", true, c_vaapi_image),
    ("swrast/GBM software path configured", true, c_swrast),
    ("WebKit fallback without GPU documented", true, c_webkit_fallback),
    ("vainfo decode profile (hardware)", true, c_vainfo),
    ("1080p H.264 CPU below threshold", true, c_h264_cpu),
    ("WebKit hardware compositing (hardware)", true, c_hw_compositing),
    (
        "GPU/driver strings in diagnostics (#2468)",
        true,
        c_diag_strings,
    ),
    ("30-min idle battery-drain comparison", true, c_battery),
    ("Booted image: graphics env reaches WebKit", true, c_image_boot),
    ("CI graphics guard wired in ci.yml", true, c_guard),
    (
        "Multi-monitor arrangement (adjacent #2456)",
        false,
        c_multimonitor,
    ),
];

fn usage() {
    println!("usage: check-graphics-driver-audit [--root DIR]");
    println!("Static audit of the #2481 OS graphics / VA-API driver support.");
    println!("Exit: 0 = all hard guarantees present (GAP lines may exist), 1 = guarantee missing.");
}

fn run(args: &[String]) -> ExitCode {
    let mut root_arg: Option<PathBuf> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "-h" || arg == "--help" {
            usage();
            return ExitCode::SUCCESS;
        }
        if arg == "--root" {
            index += 1;
            match args.get(index) {
                Some(value) => root_arg = Some(PathBuf::from(value)),
                None => {
                    eprintln!("error: argument --root: expected one argument");
                    return ExitCode::from(2);
                }
            }
        } else if let Some(value) = arg.strip_prefix("--root=") {
            root_arg = Some(PathBuf::from(value));
        } else {
            eprintln!("error: unrecognized arguments: {arg}");
            return ExitCode::from(2);
        }
        index += 1;
    }
    let root_input = match root_arg {
        Some(path) => path,
        None => repo_root(),
    };
    let root = resolve_root(&root_input);

    println!("#2481 graphics/static audit — root: {}", root.display());
    println!("\nHard guarantees (a missing one fails the audit):");
    let mut failures: Vec<String> = Vec::new();
    for (name, check) in GUARANTEES {
        let (ok, why) = match check(&root) {
            Ok(result) => result,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };
        println!(
            "  [{}] {:<26} {}",
            if ok { "OK  " } else { "FAIL" },
            name,
            why
        );
        if !ok {
            failures.push(format!("{name}: {why}"));
        }
    }

    println!("\nIssue criteria (AUTOMATED = real check in tree; GAP = not statically verifiable):");
    println!("  {:<48} {:<11} evidence", "criterion", "verdict");
    let mut automated = 0usize;
    let mut gaps = 0usize;
    for (label, in_issue, check) in CRITERIA {
        let (ok, why) = match check(&root) {
            Ok(result) => result,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };
        let verdict = if ok { "[AUTOMATED]" } else { "[GAP]" };
        if ok {
            automated += 1;
        } else {
            gaps += 1;
        }
        let mut evidence = if in_issue {
            why
        } else {
            format!("(not a #2481 criterion) {why}")
        };
        if evidence.chars().count() > 74 {
            evidence = evidence.chars().take(71).collect::<String>() + "...";
        }
        println!("  {label:<48} {verdict:<11} {evidence}");
    }

    println!(
        "\nSummary: automated={automated} gap={gaps} hard_guarantee_failures={}",
        failures.len()
    );
    if !failures.is_empty() {
        for failure in &failures {
            eprintln!("FAIL {failure}");
        }
        eprintln!("Static guarantees are incomplete; GAP lines are honest and do not fail.");
        return ExitCode::from(1);
    }
    println!(
        "Static guarantees present. Real GPU/VA-API runtime UAT is hardware-blocked and NOT claimed by this audit."
    );
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    run(&args)
}

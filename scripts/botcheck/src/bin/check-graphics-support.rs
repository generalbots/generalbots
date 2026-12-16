//! Graphics-support manifest gate for the OS appliance image (#2481).
//!
//! Port of scripts/check_graphics_support.py. Validates only the `Packages=`
//! blocks of desktop/os/mkosi.conf; it never boots an image, probes a GPU or
//! runs a benchmark. Exit codes: 0 ok, 1 manifest fails the gate, 2 unreadable
//! manifest or usage error.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const REQUIRED: [(&str, &[&str]); 5] = [
    ("mesa-userspace", &["libgl1-mesa-dri", "libegl-mesa0", "libgbm1"]),
    ("vaapi-runtime", &["libva2", "mesa-va-drivers", "vainfo"]),
    (
        "vaapi-vendor",
        &["intel-media-va-driver", "i965-va-driver"],
    ),
    (
        "firmware",
        &["firmware-amd-graphics", "firmware-misc-nonfree"],
    ),
    (
        "graphics-diagnostics",
        &["mesa-utils", "glmark2-es2-wayland"],
    ),
];
const ANY_OF: [&str; 1] = ["vaapi-vendor"];

const EXPLAIN: &str = "QEMU / software fallback (#2481)
Mesa's llvmpipe (also softpipe/swrast) is the expected rasterizer in a VM or
on a host without a DRM driver. A diagnostics bundle from such a host reports
graphics_support.compositing = \"software\" and software_rendering = true; that
is not a failed image. Hardware compositing, VA-API decode profiles, the 1080p
H.264 CPU threshold and idle battery drain require a real laptop and are not
asserted by this manifest gate.";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn default_manifest() -> PathBuf {
    repo_root()
        .join("desktop")
        .join("os")
        .join("mkosi.conf")
}

fn valid_package(word: &str) -> bool {
    let mut chars = word.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '.' | '-'))
}

fn py_repr(text: &str) -> String {
    let mut out = String::from("'");
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('\'');
    out
}

fn py_list(items: &[String]) -> String {
    let rendered: Vec<String> = items.iter().map(|item| py_repr(item)).collect();
    format!("[{}]", rendered.join(", "))
}

fn add_package(word: &str, packages: &mut BTreeSet<String>, problems: &mut Vec<String>) {
    if valid_package(word) {
        packages.insert(word.to_string());
    } else {
        problems.push(format!("invalid package token: {}", py_repr(word)));
    }
}

fn parse_packages_opt(input: Option<&str>) -> (BTreeSet<String>, Vec<String>) {
    let text = match input {
        Some(text) => text,
        None => {
            return (
                BTreeSet::new(),
                vec!["manifest content is not text".to_string()],
            );
        }
    };
    let mut packages = BTreeSet::new();
    let mut problems = Vec::new();
    let mut in_packages = false;
    let mut found_block = false;

    for raw in text.lines() {
        let stripped = raw.trim();
        if stripped.is_empty() || stripped.starts_with('#') {
            continue;
        }
        if stripped.starts_with('[') {
            in_packages = false;
            continue;
        }
        if raw
            .chars()
            .next()
            .map(|c| c.is_whitespace())
            .unwrap_or(false)
        {
            if in_packages {
                let no_comment = stripped.splitn(2, '#').next().unwrap_or("");
                let token = no_comment.trim().trim_end_matches('\\').trim();
                for word in token.split_whitespace() {
                    add_package(word, &mut packages, &mut problems);
                }
            }
            continue;
        }
        let (key, value) = match stripped.split_once('=') {
            Some(pair) => pair,
            None => {
                problems.push(format!("unexpected line: {}", py_repr(stripped)));
                in_packages = false;
                continue;
            }
        };
        if key.trim() == "Packages" {
            in_packages = true;
            found_block = true;
            let no_comment = value.splitn(2, '#').next().unwrap_or("");
            let inline = no_comment.trim().trim_end_matches('\\').trim();
            for word in inline.split_whitespace() {
                add_package(word, &mut packages, &mut problems);
            }
        } else {
            in_packages = false;
        }
    }
    if !found_block {
        problems.push("no Packages= block found".to_string());
    }
    (packages, problems)
}

fn parse_packages(text: &str) -> (BTreeSet<String>, Vec<String>) {
    parse_packages_opt(Some(text))
}

fn missing_packages(packages: &BTreeSet<String>) -> Vec<String> {
    let mut missing = Vec::new();
    for (group, members) in REQUIRED {
        let present: Vec<&str> = members
            .iter()
            .copied()
            .filter(|member| packages.contains(*member))
            .collect();
        if ANY_OF.contains(&group) {
            if present.is_empty() {
                missing.push(format!("{group}: need one of {}", members.join(", ")));
            }
        } else if present.len() != members.len() {
            for member in members {
                if !packages.contains(*member) {
                    missing.push(format!("{group}: {member}"));
                }
            }
        }
    }
    missing
}

fn evaluate_opt(input: Option<&str>) -> (BTreeSet<String>, Vec<String>) {
    let (packages, mut problems) = parse_packages_opt(input);
    problems.extend(
        missing_packages(&packages)
            .into_iter()
            .map(|reason| format!("MISSING {reason}")),
    );
    (packages, problems)
}

fn evaluate(text: &str) -> (BTreeSet<String>, Vec<String>) {
    evaluate_opt(Some(text))
}

fn check(path: &Path) -> ExitCode {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(exc) => {
            eprintln!("graphics gate: cannot read {}: {exc}", path.display());
            return ExitCode::from(2);
        }
    };
    let (packages, problems) = evaluate(&text);
    if !problems.is_empty() {
        for problem in &problems {
            eprintln!("  {problem}");
        }
        eprintln!(
            "graphics gate: FAIL — {} issue(s) in {}",
            problems.len(),
            path.display()
        );
        eprintln!("{EXPLAIN}");
        return ExitCode::from(1);
    }
    println!(
        "graphics gate: OK — {} package(s) parsed; Mesa, VA-API, firmware and graphics diagnostics present",
        packages.len()
    );
    println!("QEMU/software fallback is documented; no hardware benchmark is run.");
    ExitCode::SUCCESS
}

enum TestInput {
    Text(String),
    NonText,
}

fn py_bool(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

fn self_test() -> ExitCode {
    let full = "[Content]
Packages=
    libgl1-mesa-dri
    libegl-mesa0
    libgbm1
    libva2
    mesa-va-drivers
    vainfo
    i965-va-driver
    firmware-amd-graphics
    firmware-misc-nonfree
    mesa-utils
    glmark2-es2-wayland
Repositories=main
";
    let cases: Vec<(&str, TestInput, bool, Option<&str>)> = vec![
        (
            "good manifest",
            TestInput::Text(full.to_string()),
            true,
            None,
        ),
        (
            "missing package (firmware)",
            TestInput::Text(full.replace("    firmware-amd-graphics\n", "")),
            false,
            Some("firmware: firmware-amd-graphics"),
        ),
        (
            "missing package (VA-API runtime)",
            TestInput::Text(full.replace("    mesa-va-drivers\n", "")),
            false,
            Some("vaapi-runtime: mesa-va-drivers"),
        ),
        (
            "alternative vendor driver",
            TestInput::Text(full.replace(
                "    i965-va-driver\n",
                "    intel-media-va-driver\n",
            )),
            true,
            None,
        ),
        (
            "missing Packages= section",
            TestInput::Text("[Content]\nRepositories=main\n".to_string()),
            false,
            Some("no Packages= block found"),
        ),
        (
            "malformed input (non-text)",
            TestInput::NonText,
            false,
            Some("manifest content is not text"),
        ),
        (
            "malformed input (stray line)",
            TestInput::Text(full.replace("Repositories=main", "this is not a key")),
            false,
            Some("unexpected line"),
        ),
        (
            "malformed input (invalid token)",
            TestInput::Text(full.replace("    libgbm1", "    BAD TOKEN!")),
            false,
            Some("invalid package token"),
        ),
        (
            "backslash continuation",
            TestInput::Text(full.replace(
                "    libgl1-mesa-dri\n    libegl-mesa0",
                "    libgl1-mesa-dri \\\n    libegl-mesa0",
            )),
            true,
            None,
        ),
    ];

    let mut failures = 0usize;
    for (name, input, expect_ok, must_mention) in &cases {
        let (_, problems) = match input {
            TestInput::Text(text) => evaluate(text),
            TestInput::NonText => evaluate_opt(None),
        };
        let passed = problems.is_empty();
        if passed != *expect_ok {
            eprintln!(
                "self-test FAIL {name}: expected pass={}, got pass={} (problems={})",
                py_bool(*expect_ok),
                py_bool(passed),
                py_list(&problems)
            );
            failures += 1;
            continue;
        }
        if let Some(needle) = *must_mention {
            if !problems.iter().any(|problem| problem.contains(needle)) {
                eprintln!(
                    "self-test FAIL {name}: expected problem containing {}, got {}",
                    py_repr(needle),
                    py_list(&problems)
                );
                failures += 1;
            }
        }
    }

    let (parsed, _) = parse_packages(full);
    if parsed.contains("Repositories") || parsed.contains("main") {
        eprintln!("self-test FAIL: non-package key leaked into the package set");
        failures += 1;
    }

    if failures > 0 {
        return ExitCode::FAILURE;
    }
    println!(
        "graphics gate: self-test passed ({} cases)",
        cases.len() + 1
    );
    ExitCode::SUCCESS
}

fn usage() {
    println!("usage: check-graphics-support [--check] [manifest]");
    println!("       check-graphics-support --self-test");
    println!("       check-graphics-support --explain");
    println!("Graphics-support manifest gate for the OS appliance image (#2481).");
    println!("Exit codes: 0 ok, 1 manifest fails the gate, 2 usage or unreadable manifest.");
}

fn run(args: &[String]) -> ExitCode {
    let mut self_test_flag = false;
    let mut explain_flag = false;
    let mut manifest: Option<PathBuf> = None;
    for arg in args {
        match arg.as_str() {
            "--check" => {}
            "--self-test" => self_test_flag = true,
            "--explain" => explain_flag = true,
            "-h" | "--help" => {
                usage();
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("error: unrecognized arguments: {other}");
                return ExitCode::from(2);
            }
            other => {
                if manifest.is_some() {
                    eprintln!("error: unrecognized arguments: {other}");
                    return ExitCode::from(2);
                }
                manifest = Some(PathBuf::from(other));
            }
        }
    }
    if self_test_flag {
        return self_test();
    }
    if explain_flag {
        println!("{EXPLAIN}");
        return ExitCode::SUCCESS;
    }
    let path = match manifest {
        Some(path) => path,
        None => default_manifest(),
    };
    check(&path)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    run(&args)
}

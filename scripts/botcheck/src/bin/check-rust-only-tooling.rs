//! Contract guard for the #4175 Rust-only tooling migration.
//!
//! Checks the tracked tree for (1) Python source files outside `botmodels/`,
//! and (2) active workflow, ops-manifest and script references to removed
//! Python tool scripts or unittest modules. Documentation prose and comment
//! lines are intentionally ignored; BotModels-local Python is allowed.

use regex::Regex;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

const PYTHON_EXTENSIONS: [&str; 5] = ["py", "pyw", "pyi", "pyx", "ipynb"];
// #4551 — plain browser/extension JavaScript only: no tracked TypeScript or
// module-extension files anywhere in the repository (case-insensitive,
// including .d.ts).
const FORBIDDEN_SCRIPT_EXTENSIONS: [&str; 6] = ["ts", "tsx", "mts", "cts", "cjs", "mjs"];
// The pythonbox layout embeds these filenames under its own scripts/ and main
// paths; they are BotModels packaging artifacts, not repository tool scripts.
const BUNDLED_PYTHON_PATHS: [&str; 2] = ["scripts/wheelhouse.py", "src/main.py"];

fn repo_root() -> PathBuf {
    let joined = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&joined).unwrap_or(joined)
}

fn is_python_file(path: &str) -> bool {
    path.rsplit('.')
        .next()
        .is_some_and(|extension| PYTHON_EXTENSIONS.contains(&extension))
}

fn is_forbidden_script_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    FORBIDDEN_SCRIPT_EXTENSIONS
        .iter()
        .any(|extension| lower.ends_with(&format!(".{extension}")))
}

fn is_botmodels(path: &str) -> bool {
    path.split('/')
        .next()
        .is_some_and(|part| part.eq_ignore_ascii_case("botmodels"))
}

fn should_scan(path: &str) -> bool {
    let manifest = (path.starts_with(".github/")
        || path.starts_with(".forgejo/")
        || path.starts_with("ops/"))
        && (path.ends_with(".yml") || path.ends_with(".yaml"));
    let script = (path.starts_with("scripts/")
        || path.starts_with("hooks/")
        || path.starts_with("desktop/")
        || path.starts_with(".github/")
        || path.starts_with(".forgejo/"))
        && (path.ends_with(".sh")
            || path.ends_with(".ps1")
            || path.ends_with(".cmd")
            || path.ends_with(".bat"));
    manifest || script
}

fn active_line(raw: &str) -> &str {
    let trimmed = raw.trim_start();
    if trimmed.starts_with('#') {
        return "";
    }
    match raw.find(" #") {
        Some(index) => &raw[..index],
        None => raw,
    }
}

fn tracked_paths(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args(["--no-pager", "-c", "core.fsmonitor=false", "ls-files", "--cached", "-z"])
        .current_dir(root)
        .output()
        .map_err(|error| format!("git ls-files: {error}"))?;
    if !output.status.success() {
        return Err(format!("git ls-files failed ({})", output.status));
    }
    String::from_utf8(output.stdout)
        .map(|text| text.split_terminator('\0').map(str::to_owned).collect())
        .map_err(|_| "checkout contains a non-UTF-8 path".to_string())
}

fn audit(root: &Path, tracked: &[String]) -> Result<Vec<String>, String> {
    let python_path = Regex::new(r"(?:[A-Za-z0-9_.-]+/)+[A-Za-z0-9_.-]+\.py\b")
        .map_err(|error| format!("invalid python path pattern: {error}"))?;
    let unittest_module = Regex::new(r"scripts\.tests\.([A-Za-z0-9_]+)")
        .map_err(|error| format!("invalid unittest module pattern: {error}"))?;
    let mut violations = BTreeSet::new();
    for path in tracked {
        if is_python_file(path) && !is_botmodels(path) {
            violations.insert(format!("python file outside BotModels: {path}"));
        }
        if is_forbidden_script_file(path) {
            violations.insert(format!(
                "forbidden TypeScript/module file ({path}) — use plain .js",
            ));
        }
    }
    for path in tracked {
        if !should_scan(path) {
            continue;
        }
        let full = root.join(path);
        let Ok(text) = fs::read_to_string(&full) else {
            continue;
        };
        for (index, raw) in text.lines().enumerate() {
            let line = active_line(raw);
            if line.trim().is_empty() {
                continue;
            }
            for matched in python_path.find_iter(line) {
                let token = matched.as_str();
                let prefix = &line[..matched.start()];
                if !prefix.is_empty() && (prefix.ends_with('/') || prefix.ends_with('$')) {
                    continue;
                }
                if is_botmodels(token) || BUNDLED_PYTHON_PATHS.contains(&token) {
                    continue;
                }
                if !root.join(token).is_file() {
                    violations.insert(format!(
                        "{path}:{}: stale Python tool script {token}",
                        index + 1
                    ));
                }
            }
            for captures in unittest_module.captures_iter(line) {
                if let Some(module) = captures.get(1) {
                    let candidate = format!("scripts/tests/{}.py", module.as_str());
                    if !root.join(&candidate).is_file() {
                        violations.insert(format!(
                            "{path}:{}: stale Python test module scripts.tests.{}",
                            index + 1,
                            module.as_str()
                        ));
                    }
                }
            }
        }
    }
    Ok(violations.into_iter().collect())
}

fn write_fixture(root: &Path, relative: &str, content: &str) -> Result<(), String> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(&path, content).map_err(|error| format!("{}: {error}", path.display()))
}

fn self_test() -> Result<(), String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let root = env::temp_dir().join(format!(
        "botcheck-rust-only-{}-{stamp}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    let outcome = (|| -> Result<(), String> {
        write_fixture(&root, "botmodels/scripts/helper.py", "print(1)\n")?;
        write_fixture(
            &root,
            "scripts/deploy.sh",
            "#!/bin/sh\npython3 botmodels/scripts/helper.py\n# scripts/removed.py\n",
        )?;
        write_fixture(
            &root,
            ".github/workflows/ci.yml",
            "jobs:\n  test:\n    steps:\n      - run: python3 botmodels/scripts/helper.py\n      - run: python3 \"scripts/wheelhouse.py\" inspect\n      - run: cp botmodels/scripts/helper.py \"$ROOT/scripts/wheelhouse.py\"\n",
        )?;
        write_fixture(&root, "README.md", "Run python3 scripts/removed.py historically.\n")?;
        let tracked = vec![
            "botmodels/scripts/helper.py".to_string(),
            "scripts/deploy.sh".to_string(),
            ".github/workflows/ci.yml".to_string(),
            "README.md".to_string(),
        ];
        let clean = audit(&root, &tracked)?;
        if !clean.is_empty() {
            return Err(format!("valid fixture was rejected: {clean:?}"));
        }
        write_fixture(&root, "scripts/legacy.py", "print(1)\n")?;
        write_fixture(&root, "scripts/legacy.mjs", "export default 1;\n")?;
        write_fixture(&root, "web/types.d.ts", "export type X = string;\n")?;
        write_fixture(
            &root,
            ".github/workflows/legacy.yml",
            "jobs:\n  test:\n    steps:\n      - run: python3 scripts/removed_tool.py --check\n      - run: python3 -m unittest scripts.tests.test_removed\n",
        )?;
        let invalid = vec![
            "botmodels/scripts/helper.py".to_string(),
            "scripts/deploy.sh".to_string(),
            "scripts/legacy.py".to_string(),
            "scripts/legacy.mjs".to_string(),
            "web/types.d.ts".to_string(),
            ".github/workflows/legacy.yml".to_string(),
            "README.md".to_string(),
        ];
        let violations = audit(&root, &invalid)?;
        if !violations
            .iter()
            .any(|item| item.contains("python file outside BotModels: scripts/legacy.py"))
        {
            return Err(format!("missing python-outside violation: {violations:?}"));
        }
        if !violations
            .iter()
            .any(|item| item.contains("forbidden TypeScript/module file (scripts/legacy.mjs)"))
        {
            return Err(format!("missing mjs violation: {violations:?}"));
        }
        if !violations
            .iter()
            .any(|item| item.contains("forbidden TypeScript/module file (web/types.d.ts)"))
        {
            return Err(format!("missing d.ts violation: {violations:?}"));
        }
        if !violations
            .iter()
            .any(|item| item.contains("stale Python tool script scripts/removed_tool.py"))
        {
            return Err(format!("missing stale tool violation: {violations:?}"));
        }
        if !violations
            .iter()
            .any(|item| item.contains("stale Python test module scripts.tests.test_removed"))
        {
            return Err(format!("missing stale unittest violation: {violations:?}"));
        }
        println!("self-test: OK ({} violations exercised)", violations.len());
        Ok(())
    })();
    let _ = fs::remove_dir_all(&root);
    outcome
}

fn run() -> Result<ExitCode, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = repo_root();
    let mut self_test_flag = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                println!("usage: check-rust-only-tooling [-h] [--root ROOT] [--self-test]");
                return Ok(ExitCode::SUCCESS);
            }
            "--self-test" => self_test_flag = true,
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("check-rust-only-tooling: error: argument --root: expected one argument");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            other => {
                if let Some(value) = other.strip_prefix("--root=") {
                    root = PathBuf::from(value);
                } else {
                    eprintln!(
                        "check-rust-only-tooling: error: unrecognized arguments: {other}"
                    );
                    return Ok(ExitCode::from(2));
                }
            }
        }
        index += 1;
    }
    if self_test_flag {
        return match self_test() {
            Ok(()) => Ok(ExitCode::SUCCESS),
            Err(error) => {
                eprintln!("self-test: {error}");
                Ok(ExitCode::FAILURE)
            }
        };
    }
    let tracked = tracked_paths(&root)?;
    let violations = audit(&root, &tracked)?;
    if violations.is_empty() {
        println!(
            "rust-only tooling contract: PASS ({} tracked paths, no Python outside BotModels)",
            tracked.len()
        );
        Ok(ExitCode::SUCCESS)
    } else {
        for violation in &violations {
            eprintln!("{violation}");
        }
        println!("RESULT: FAIL ({} violation(s))", violations.len());
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-rust-only-tooling: {error}");
            ExitCode::from(2)
        }
    }
}

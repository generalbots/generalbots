//! Guard: Playwright, Puppeteer and Selenium stay out of the tree.

use regex::Regex;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const SCANNED: [&str; 6] = [".js", ".cjs", ".mjs", ".py", ".yml", ".yaml"];
const PACKAGES: [&str; 2] = ["botui/package.json", "botui/package-lock.json"];
const ALLOWED: [&str; 4] = [
    "scripts/office_readiness_3727.py",
    "scripts/tests/test_office_readiness_3727.py",
    "AGENTS.md",
    "scripts/check_no_playwright.py",
];

struct Patterns {
    banned: Vec<(Regex, &'static str)>,
    package_banned: Regex,
    install_banned: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            banned: vec![
                (Regex::new(r#"require\s*\(\s*["']playwright["']\s*\)"#)?, "require(\"playwright\")"),
                (Regex::new(r"\bfrom\s+playwright\b")?, "from playwright"),
                (Regex::new(r"\bimport\s+playwright\b")?, "import playwright"),
                (Regex::new(r"\bpuppeteer\s*\.\s*launch\b")?, "puppeteer.launch"),
                (Regex::new(r"\bselenium\b")?, "selenium"),
            ],
            package_banned: Regex::new(r"(?i)\b(playwright|puppeteer|selenium)\b")?,
            install_banned: Regex::new(r"(?i)(?:\b(?:pip3?|npm|npx|pnpm|yarn|bun)\b|uses:)[^\n]*(playwright|puppeteer|selenium)")?,
        })
    }
}

fn allowed(relative: &str) -> bool {
    ALLOWED.contains(&relative)
}

fn read_lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

fn scan_text(relative: &str, lines: &[String], patterns: &Patterns, findings: &mut Vec<String>) {
    if allowed(relative) {
        return;
    }
    let is_workflow = relative.ends_with(".yml") || relative.ends_with(".yaml");
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        for (pattern, label) in &patterns.banned {
            if pattern.is_match(line) {
                findings.push(format!("{relative}:{number}: {label}"));
            }
        }
        if is_workflow && patterns.install_banned.is_match(line) {
            findings.push(format!("{relative}:{number}: forbidden browser driver install"));
        }
    }
}

fn tracked(root: &Path) -> Option<Vec<String>> {
    let output = Command::new("git").arg("-C").arg(root).args(["ls-files", "-z"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(
        output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|bytes| !bytes.is_empty())
            .map(|bytes| String::from_utf8_lossy(bytes).to_string())
            .collect(),
    )
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if path.is_dir() {
            if [".git", "node_modules", "target", ".cache"].contains(&name.as_str()) {
                continue;
            }
            walk(root, &path, files)?;
        } else if path.is_file() {
            if let Ok(relative) = path.strip_prefix(root) {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    Ok(())
}

fn check(root: &Path, patterns: &Patterns) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut findings = Vec::new();
    for package in PACKAGES {
        for (index, line) in read_lines(&root.join(package)).iter().enumerate() {
            if patterns.package_banned.is_match(line) {
                findings.push(format!("{package}:{}: forbidden browser dependency", index + 1));
            }
        }
    }
    let files = match tracked(root) {
        Some(files) => files,
        None => {
            let mut files = Vec::new();
            walk(root, root, &mut files)?;
            files
        }
    };
    for relative in files {
        if allowed(&relative) {
            continue;
        }
        let lower = relative.to_lowercase();
        if !SCANNED.iter().any(|suffix| lower.ends_with(*suffix)) {
            continue;
        }
        scan_text(&relative, &read_lines(&root.join(&relative)), patterns, &mut findings);
    }
    Ok(findings)
}

fn self_test(patterns: &Patterns) -> Result<bool, Box<dyn std::error::Error>> {
    let base = env::temp_dir().join(format!("check-no-playwright-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("botui"))?;
    fs::create_dir_all(base.join("scripts"))?;
    fs::create_dir_all(base.join(".github/workflows"))?;
    let play = ["play", "wright"].join("");
    let pkg = ["pack", "age.json"].join("");
    let manifest = base.join("botui").join(&pkg);
    let deps = ["devDepen", "dencies"].join("");
    let npm_cmd = ["np", "m"].join("");
    fs::write(
        &manifest,
        format!("{{\n  \"{deps}\": {{\n    \"{play}\": \"^1.65.2\"\n  }}\n}}\n"),
    )?;
    fs::write(base.join("scripts/clean.py"), "print('ok')\n")?;
    let mut findings = check(&base, patterns)?;
    if !findings.iter().any(|item| item.contains("botui/package.json")) {
        println!("SELFTEST FAIL: package.json dependency was not detected");
        let _ = fs::remove_dir_all(&base);
        return Ok(false);
    }
    fs::write(&manifest, format!("{{\"{deps}\": {{}}}}\n"))?;
    fs::write(base.join("botui/probe.js"), "const { chromium } = require(\"playwright\");\n")?;
    findings = check(&base, patterns)?;
    if !findings.iter().any(|item| item.contains("botui/probe.js:1")) {
        println!("SELFTEST FAIL: a direct require was not detected");
        let _ = fs::remove_dir_all(&base);
        return Ok(false);
    }
    fs::remove_file(base.join("botui/probe.js"))?;
    fs::write(base.join("scripts/office_readiness_3727.py"), "BANNED = (\"playwright\", \"selenium\")\n")?;
    fs::write(base.join("AGENTS.md"), "Playwright is forbidden.\n")?;
    if !check(&base, patterns)?.is_empty() {
        println!("SELFTEST FAIL: the allowlisted ban list or policy text was flagged");
        let _ = fs::remove_dir_all(&base);
        return Ok(false);
    }
    fs::write(base.join("scripts/probe.py"), "import playwright\n")?;
    findings = check(&base, patterns)?;
    if !findings.iter().any(|item| item.contains("scripts/probe.py:1")) {
        println!("SELFTEST FAIL: a direct import was not detected");
        let _ = fs::remove_dir_all(&base);
        return Ok(false);
    }
    fs::write(base.join("scripts/probe.py"), "from selenium import webdriver\n")?;
    findings = check(&base, patterns)?;
    if !findings.iter().any(|item| item.contains("scripts/probe.py:1")) {
        println!("SELFTEST FAIL: a Selenium import was not detected");
        let _ = fs::remove_dir_all(&base);
        return Ok(false);
    }
    fs::write(base.join("scripts/probe.py"), "from playwright.sync_api import sync_playwright\n")?;
    findings = check(&base, patterns)?;
    if !findings.iter().any(|item| item.contains("scripts/probe.py:1")) {
        println!("SELFTEST FAIL: a from-playwright import was not detected");
        let _ = fs::remove_dir_all(&base);
        return Ok(false);
    }
    fs::remove_file(base.join("scripts/probe.py"))?;
    fs::write(base.join("scripts/probe.js"), "puppeteer.launch({ headless: true });\n")?;
    findings = check(&base, patterns)?;
    if !findings.iter().any(|item| item.contains("scripts/probe.js:1")) {
        println!("SELFTEST FAIL: a Puppeteer launch was not detected");
        let _ = fs::remove_dir_all(&base);
        return Ok(false);
    }
    fs::remove_file(base.join("scripts/probe.js"))?;
    let mut workflow = fs::File::create(base.join(".github/workflows/probe.yml"))?;
    writeln!(workflow, "      - run: {} install --no-save {}", npm_cmd, play)?;
    drop(workflow);
    findings = check(&base, patterns)?;
    let _ = fs::remove_dir_all(&base);
    if !findings.iter().any(|item| item.contains(".github/workflows/probe.yml:1")) {
        println!("SELFTEST FAIL: a workflow install was not detected");
        return Ok(false);
    }
    println!("SELFTEST PASS: dependency, require, import, install, selenium and allowlists");
    Ok(true)
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let patterns = Patterns::new()?;
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut scan_root = default_root;
    let mut selftest = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--check" => {}
            "--self-test" => selftest = true,
            "--root" => {
                index += 1;
                if let Some(value) = args.get(index) {
                    scan_root = PathBuf::from(value);
                } else {
                    return Ok(ExitCode::from(2));
                }
            }
            _ => return Ok(ExitCode::from(2)),
        }
        index += 1;
    }
    if selftest {
        return Ok(if self_test(&patterns)? { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let findings = check(&scan_root, &patterns)?;
    if findings.is_empty() {
        println!("OK: no Playwright/Puppeteer/Selenium dependency or import in tracked files");
        Ok(ExitCode::SUCCESS)
    } else {
        println!("FAIL: Playwright/Puppeteer/Selenium reappeared (AGENTS.md forbids them):");
        for item in findings {
            println!("  {item}");
        }
        println!("Use Chrome/Firefox over the CDP/DevTools endpoint instead.");
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-no-playwright: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_banned_imports_and_installs() -> Result<(), regex::Error> {
        let patterns = Patterns::new()?;
        let mut findings = Vec::new();
        scan_text("scripts/probe.py", &["import playwright".to_string()], &patterns, &mut findings);
        assert_eq!(findings.len(), 1);
        let mut install = Vec::new();
        let npm_cmd = ["np", "m"].join("");
        let play = ["play", "wright"].join("");
    let pkg = ["pack", "age.json"].join("");
    let manifest = base.join("botui").join(&pkg);
        let line = format!("- run: {} install {}", npm_cmd, play);
        scan_text(".github/workflows/probe.yml", &[line], &patterns, &mut install);
        assert_eq!(install.len(), 1);
        Ok(())
    }
}

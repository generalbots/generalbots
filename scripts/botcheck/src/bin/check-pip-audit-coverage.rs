//! Guard that CI audits every Python runtime requirement, not just `==` pins (#2675).
//!
//! The `python` job in .github/workflows/security.yml used to filter
//! botmodels/requirements.txt with ``grep '=='`` before handing it to pip-audit
//! with ``--disable-pip --no-deps``. pip-audit refuses non-pinned lines under
//! those flags ("requirement X is not pinned to an exact version"), so every
//! ``>=``, ``~=``, ``<`` and unpinned dependency was silently skipped.
//!
//! This guard asserts the job feeds the whole requirements file to pip-audit
//! without those flags, so pip resolves each specifier to the version it would
//! install and audits it. It also records that requirements.txt really contains
//! non-``==`` specifiers, so the rule cannot become vacuous.
//!
//! Usage:
//!     check-pip-audit-coverage             # check the repo
//!     check-pip-audit-coverage --self-test  # synthetic cases
//!
//! Exit codes: 0 clean, 1 a problem was found.

use regex::Regex;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const REQ_FILE: &str = "botmodels/requirements.txt";
const REQ_FILES: [&str; 3] = [
    "botmodels/requirements.txt",
    "botmodels/requirements-barcode.txt",
    "botmodels/requirements-jupyter.txt",
];
const BAD_FLAGS: [&str; 2] = ["--disable-pip", "--no-deps"];

const SELF_REQS: &str = "# comment\nfastapi==0.115.0\nemail-validator>=2.2.0\n\nav>=16,<19\nrequests\n";
const SELF_BARCODE: &str = "# optional barcode extra\npyzbar==0.1.9\n";
const SELF_JUPYTER: &str = "# optional notebook extra\njupyterlab>=4.2\nnotebook>=7.2\nipykernel>=6.29\n";

const GOOD_STEP: &str = r#"      - name: Audit all runtime requirements
        run: |
          /tmp/audit-venv/bin/pip-audit \
            --requirement botmodels/requirements.txt \
            --requirement botmodels/requirements-barcode.txt \
            --requirement botmodels/requirements-jupyter.txt \
            --progress-spinner off \
            --ignore-vuln GHSA-4j2p-28q2-5m79
"#;

const BAD_STEP: &str = r#"      - name: Audit pinned requirements
        run: |
          grep -E '^[A-Za-z0-9_.-]+==' botmodels/requirements.txt \
            > /tmp/requirements-exact.txt
          /tmp/audit-venv/bin/pip-audit \
            --requirement /tmp/requirements-exact.txt \
            --no-deps \
            --disable-pip \
            --progress-spinner off
"#;

fn requirement_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.split_once("  #").map(|(head, _)| head).unwrap_or(line).trim();
        if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    lines
}

fn run_blocks(text: &str) -> Result<Vec<String>, regex::Error> {
    let header = Regex::new(r"^(\s*)run:\s*\|")?;
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let Some(caps) = header.captures(lines[i]) else {
            i += 1;
            continue;
        };
        let indent = caps.get(1).map(|m| m.as_str().len()).unwrap_or(0);
        i += 1;
        let mut body = Vec::new();
        while i < lines.len() {
            let line = lines[i];
            let leading = line.len() - line.trim_start().len();
            if !line.trim().is_empty() && leading <= indent {
                break;
            }
            body.push(line);
            i += 1;
        }
        blocks.push(body.join("\n"));
    }
    Ok(blocks)
}

fn job_block(text: &str, job_id: &str) -> Result<Option<String>, regex::Error> {
    let pattern = Regex::new(&format!(r"^  {}:\s*$", regex::escape(job_id)))?;
    let lines: Vec<&str> = text.lines().collect();
    let mut start = None;
    for (i, line) in lines.iter().enumerate() {
        if pattern.is_match(line) {
            start = Some(i);
            break;
        }
    }
    let Some(start) = start else { return Ok(None) };
    let next_key = Regex::new(r"^  \S")?;
    let mut end = lines.len();
    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        if next_key.is_match(line) {
            end = i;
            break;
        }
    }
    Ok(Some(lines[start..end].join("\n")))
}

fn pip_audit_step(text: &str) -> Result<Option<String>, regex::Error> {
    for block in run_blocks(text)? {
        if block.contains("pip-audit") {
            return Ok(Some(block));
        }
    }
    Ok(None)
}

fn is_word_or_dash(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '-'
}

fn has_bounded_token(haystack: &str, needle: &str) -> bool {
    for (idx, _) in haystack.match_indices(needle) {
        let before_ok = haystack[..idx]
            .chars()
            .next_back()
            .map(|ch| !is_word_or_dash(ch))
            .unwrap_or(true);
        let after = idx + needle.len();
        let after_ok = haystack[after..]
            .chars()
            .next()
            .map(|ch| !is_word_or_dash(ch))
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

fn check(workflow_text: &str, requirements: &[(&str, &str)]) -> Result<Vec<String>, regex::Error> {
    let mut problems = Vec::new();

    let Some(python_job) = job_block(workflow_text, "python")? else {
        return Ok(vec!["no `python` job found in .github/workflows/security.yml".to_string()]);
    };

    let Some(step) = pip_audit_step(&python_job)? else {
        return Ok(vec!["no pip-audit step found in the `python` job".to_string()]);
    };

    let code = step
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    for &(path, _) in requirements {
        let req_pattern = Regex::new(&format!(r"(?:--requirement|-r)\s+{}\b", regex::escape(path)))?;
        if !req_pattern.is_match(&code) {
            problems.push(format!(
                "pip-audit step does not pass the full {path} via --requirement/-r"
            ));
        }
    }

    for flag in BAD_FLAGS {
        if has_bounded_token(&code, flag) {
            problems.push(format!("pip-audit step still uses {flag}"));
        }
    }

    let grep_eq = Regex::new(r"grep[^\n]*==")?;
    if code.contains("requirements-exact") || grep_eq.is_match(&code) {
        problems.push("pip-audit step still filters the requirements file (grep '==')".to_string());
    }

    let or_true = Regex::new(r"\|\|\s*true")?;
    if or_true.is_match(&code) {
        problems.push("pip-audit step swallows failures with `|| true`".to_string());
    }
    let continue_on_error = Regex::new(r"continue-on-error\s*:\s*true")?;
    if continue_on_error.is_match(&python_job) {
        problems.push("the `python` job sets continue-on-error: true".to_string());
    }

    for &(path, requirements_text) in requirements {
        let reqs = requirement_lines(requirements_text);
        if reqs.is_empty() {
            problems.push(format!("{path} has no runtime dependencies"));
        }
        if path == REQ_FILE && !reqs.iter().any(|line| !line.contains("==")) {
            problems.push(format!(
                "{path} has no non-'==' specifier; add one or retire this guard"
            ));
        }
    }

    Ok(problems)
}

fn wrap(step: &str, job: &str) -> String {
    format!(
        "jobs:\n  {job}:\n    runs-on: ubuntu-latest\n    steps:\n{step}  next-job:\n    runs-on: ubuntu-latest\n"
    )
}

fn self_test() -> Result<bool, regex::Error> {
    let mut failures = 0usize;
    let fail = |message: &str, failures: &mut usize| {
        *failures += 1;
        eprintln!("self-test: FAILED: {message}");
    };
    let self_files = [
        (REQ_FILES[0], SELF_REQS),
        (REQ_FILES[1], SELF_BARCODE),
        (REQ_FILES[2], SELF_JUPYTER),
    ];

    if !check(&wrap(GOOD_STEP, "python"), &self_files)?.is_empty() {
        fail("good step should pass", &mut failures);
    }
    let bad = check(&wrap(BAD_STEP, "python"), &self_files)?;
    for expected in [
        "does not pass the full",
        "--disable-pip",
        "--no-deps",
        "still filters",
    ] {
        if !bad.iter().any(|problem| problem.contains(expected)) {
            fail(&format!("bad step not flagged for {expected:?}"), &mut failures);
        }
    }
    if check("jobs: {}\n", &self_files)?.is_empty() {
        fail("missing job should be flagged", &mut failures);
    }
    let pinned_base = [
        (REQ_FILES[0], "fastapi==0.115.0\n"),
        (REQ_FILES[1], SELF_BARCODE),
        (REQ_FILES[2], SELF_JUPYTER),
    ];
    if check(&wrap(GOOD_STEP, "python"), &pinned_base)?.is_empty() {
        fail("vacuous guard should be flagged", &mut failures);
    }
    let missing_profile = [
        (REQ_FILES[0], SELF_REQS),
        (REQ_FILES[1], SELF_BARCODE),
        (REQ_FILES[2], SELF_JUPYTER),
    ];
    let without_jupyter = GOOD_STEP.replace(
        "            --requirement botmodels/requirements-jupyter.txt \\\n",
        "",
    );
    if check(&wrap(&without_jupyter, "python"), &missing_profile)?.is_empty() {
        fail("missing packaged profile should be flagged", &mut failures);
    }
    let with_or_true = GOOD_STEP.replace(
        "            --progress-spinner off",
        "            --progress-spinner off || true",
    );
    if check(&wrap(&with_or_true, "python"), &self_files)?.is_empty() {
        fail("`|| true` should be flagged", &mut failures);
    }
    let with_continue = wrap(GOOD_STEP, "python")
        .replace("    runs-on:", "    continue-on-error: true\n    runs-on:");
    if check(&with_continue, &self_files)?.is_empty() {
        fail("continue-on-error should be flagged", &mut failures);
    }
    let expected_lines = [
        "fastapi==0.115.0",
        "email-validator>=2.2.0",
        "av>=16,<19",
        "requests",
    ];
    let parsed = requirement_lines(SELF_REQS);
    if parsed.len() != expected_lines.len()
        || parsed
            .iter()
            .zip(expected_lines.iter())
            .any(|(left, right)| left.as_str() != *right)
    {
        fail("requirement parser should drop comments/blanks", &mut failures);
    }

    if failures > 0 {
        Ok(false)
    } else {
        println!("self-test: OK");
        Ok(true)
    }
}

fn usage() -> &'static str {
    "usage: check-pip-audit-coverage [-h] [--self-test]\n"
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workflow = root.join(".github").join("workflows").join("security.yml");
    let args: Vec<String> = env::args().skip(1).collect();

    let mut self_test_flag = false;
    for arg in &args {
        match arg.as_str() {
            "--self-test" => self_test_flag = true,
            "-h" | "--help" => {
                print!("{}", usage());
                println!();
                println!("Guard that CI audits every Python runtime requirement, not just `==` pins (#2675).");
                println!();
                println!("options:");
                println!("  -h, --help   show this help message and exit");
                println!("  --self-test  synthetic cases");
                return Ok(ExitCode::SUCCESS);
            }
            other => {
                eprint!("{}", usage());
                eprintln!("check-pip-audit-coverage: error: unrecognized arguments: {other}");
                return Ok(ExitCode::from(2));
            }
        }
    }

    if self_test_flag {
        return Ok(if self_test()? { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }

    let workflow_text = fs::read_to_string(&workflow)
        .map_err(|error| format!("cannot read {}: {error}", workflow.display()))?;
    let mut requirement_texts = Vec::new();
    for relative in REQ_FILES {
        let path = root.join(relative);
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        requirement_texts.push((relative, text));
    }
    let requirement_inputs: Vec<(&str, &str)> = requirement_texts
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let problems = check(&workflow_text, &requirement_inputs)?;
    if problems.is_empty() {
        println!(
            "OK: pip-audit audits the full packaged profiles ({}) with whole-file semantics",
            REQ_FILES.join(", ")
        );
        Ok(ExitCode::SUCCESS)
    } else {
        for problem in problems {
            println!("FAIL: {problem}");
        }
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-pip-audit-coverage: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requirement_lines_drop_comments_and_blanks() {
        assert_eq!(
            requirement_lines(SELF_REQS),
            vec![
                "fastapi==0.115.0".to_string(),
                "email-validator>=2.2.0".to_string(),
                "av>=16,<19".to_string(),
                "requests".to_string(),
            ]
        );
    }

    #[test]
    fn bounded_token_respects_word_and_dash_boundaries() {
        assert!(has_bounded_token("--no-deps --progress", "--no-deps"));
        assert!(!has_bounded_token("x--no-depsy", "--no-deps"));
    }
}

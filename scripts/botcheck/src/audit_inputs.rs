//! Shared normalization for dependency-audit workflow inputs (#4164).
//!
//! Workflow `run:` blocks are tokenized as shell words after removing comments
//! and line continuations. Scanner invocations are compared by the actual
//! argument multiset (order and wrapping independent, duplicate aware).

#![allow(dead_code)]

use std::collections::BTreeMap;

/// Return every `run:` script in a workflow manifest, with block indentation
/// preserved. Handles both `run: |` blocks and inline `run: command` steps.
pub fn extract_run_blocks(text: &str) -> Vec<String> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut blocks = Vec::new();
    let mut index = 0usize;
    while index < lines.len() {
        let line = lines[index];
        let key = line.trim_start();
        // A step can start with the run key. Measure indentation at the
        // key so sibling fields such as env are outside the script block.
        let trimmed = key.strip_prefix("- ").unwrap_or(key).trim_start();
        let indent = line.len() - trimmed.len();
        if let Some(rest) = trimmed.strip_prefix("run:") {
            let value = rest.trim();
            if value.is_empty()
                || value.starts_with('|')
                || value.starts_with('>')
                || value.starts_with("|-")
                || value.starts_with(">-")
            {
                index += 1;
                let mut body = Vec::new();
                while index < lines.len() {
                    let candidate = lines[index];
                    if !candidate.trim().is_empty() {
                        let leading = candidate.len() - candidate.trim_start().len();
                        if leading <= indent {
                            break;
                        }
                    }
                    body.push(candidate);
                    index += 1;
                }
                blocks.push(body.join("\n"));
                continue;
            }
            blocks.push(value.to_string());
        }
        index += 1;
    }
    blocks
}

/// Parse one shell script into simple commands. Quotes are respected, comments
/// are discarded, backslash-newline continuations are removed, and command
/// separators (`;`, newline, `&&`, `||`, `|`) split commands.
pub fn parse_script(script: &str) -> Vec<Vec<String>> {
    let normalized = script.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = normalized.chars().collect();
    let mut commands: Vec<Vec<String>> = Vec::new();
    let mut tokens: Vec<String> = Vec::new();
    let mut token = String::new();
    let mut in_token = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    let mut index = 0usize;

    while index < chars.len() {
        let ch = chars[index];
        if escape {
            if ch == '\n' {
                escape = false;
                index += 1;
                continue;
            }
            if ch != '\r' {
                token.push(ch);
                in_token = true;
            }
            escape = false;
            index += 1;
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                token.push(ch);
                in_token = true;
            }
            index += 1;
            continue;
        }
        if in_double {
            if ch == '"' {
                in_double = false;
            } else if ch == '\\' {
                escape = true;
            } else {
                token.push(ch);
                in_token = true;
            }
            index += 1;
            continue;
        }
        if ch == '#' && !in_token {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }
        if ch == '\\' {
            escape = true;
            index += 1;
            continue;
        }
        if ch == '\'' {
            in_single = true;
            in_token = true;
            index += 1;
            continue;
        }
        if ch == '"' {
            in_double = true;
            in_token = true;
            index += 1;
            continue;
        }
        if ch == ' ' || ch == '\t' || ch == '\r' {
            if in_token {
                tokens.push(std::mem::take(&mut token));
                in_token = false;
            }
            index += 1;
            continue;
        }
        if ch == '\n' || ch == ';' {
            if in_token {
                tokens.push(std::mem::take(&mut token));
                in_token = false;
            }
            if !tokens.is_empty() {
                commands.push(std::mem::take(&mut tokens));
            }
            index += 1;
            continue;
        }
        if ch == '|' || ch == '&' {
            if in_token {
                tokens.push(std::mem::take(&mut token));
                in_token = false;
            }
            if !tokens.is_empty() {
                commands.push(std::mem::take(&mut tokens));
            }
            if index + 1 < chars.len() && chars[index + 1] == ch {
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        token.push(ch);
        in_token = true;
        index += 1;
    }
    if in_token {
        tokens.push(token);
    }
    if !tokens.is_empty() {
        commands.push(tokens);
    }
    commands
}

/// Parse all shell commands from all `run:` steps of a workflow manifest.
pub fn workflow_commands(text: &str) -> Vec<Vec<String>> {
    let mut commands = Vec::new();
    for block in extract_run_blocks(text) {
        commands.extend(parse_script(&block));
    }
    commands
}

fn command_program(tokens: &[String]) -> Option<&str> {
    for token in tokens {
        if token == "sudo" || token == "env" || token == "command" || token == "then" || token == "do" {
            continue;
        }
        if let Some((key, _)) = token.split_once('=') {
            if !key.is_empty() && key.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
                continue;
            }
        }
        return Some(token.as_str());
    }
    None
}

fn program_matches(token: &str, wanted: &str) -> bool {
    token == wanted || token.rsplit('/').next() == Some(wanted)
}

/// Collect the value arguments to `flags` for every invocation of `program`.
/// Each invocation contributes one vector, preserving argument order and
/// duplicate values. For `osv-scanner` only `scan` invocations are included.
pub fn input_invocations(text: &str, program: &str, flags: &[&str]) -> Vec<Vec<String>> {
    let mut invocations = Vec::new();
    for tokens in workflow_commands(text) {
        let Some(actual_program) = command_program(&tokens) else {
            continue;
        };
        if !program_matches(actual_program, program) {
            continue;
        }
        if program == "osv-scanner" && !tokens.iter().any(|token| token == "scan") {
            continue;
        }
        let mut values = Vec::new();
        let mut index = 0usize;
        while index < tokens.len() {
            let token = &tokens[index];
            let mut consumed = false;
            for flag in flags {
                if token == flag {
                    if let Some(value) = tokens.get(index + 1) {
                        values.push(value.clone());
                        index += 2;
                    } else {
                        index += 1;
                    }
                    consumed = true;
                    break;
                }
                let prefix = format!("{flag}=");
                if let Some(value) = token.strip_prefix(&prefix) {
                    if !value.is_empty() {
                        values.push(value.to_string());
                    }
                    index += 1;
                    consumed = true;
                    break;
                }
            }
            if !consumed {
                index += 1;
            }
        }
        invocations.push(values);
    }
    invocations
}

fn sorted(values: &[String]) -> Vec<String> {
    let mut out = values.to_vec();
    out.sort();
    out
}

fn multiset_diff(expected: &[String], actual: &[String]) -> (Vec<String>, Vec<String>) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for value in expected {
        *counts.entry(value.clone()).or_insert(0) += 1;
    }
    let mut extra = Vec::new();
    for value in actual {
        if let Some(count) = counts.get_mut(value) {
            if *count > 0 {
                *count -= 1;
                continue;
            }
        }
        extra.push(value.clone());
    }
    let mut missing = Vec::new();
    for (value, count) in counts {
        for _ in 0..count {
            missing.push(value.clone());
        }
    }
    missing.sort();
    extra.sort();
    (missing, extra)
}

fn diff_sentence(missing: &[String], extra: &[String]) -> String {
    let mut parts = Vec::new();
    if !missing.is_empty() {
        parts.push(format!("missing {}", missing.join(", ")));
    }
    if !extra.is_empty() {
        parts.push(format!("unexpected {}", extra.join(", ")));
    }
    if parts.is_empty() {
        "argument order/duplication differs".to_string()
    } else {
        parts.join("; ")
    }
}

/// Compare a workflow's actual scanner arguments against the reviewed input
/// sets and return fail-closed errors naming the workflow label and paths.
pub fn audit_coverage_errors(
    label: &str,
    workflow_text: &str,
    expected_osv: &[Vec<String>],
    expected_pip: &[String],
) -> Vec<String> {
    let mut errors = Vec::new();

    if !expected_osv.is_empty() {
        let expected_sorted: Vec<Vec<String>> = expected_osv.iter().map(|set| sorted(set)).collect();
        let mut matched = vec![false; expected_sorted.len()];
        let osv_actual = input_invocations(workflow_text, "osv-scanner", &["--lockfile"]);
        if osv_actual.is_empty() {
            for set in expected_osv {
                errors.push(format!(
                    "{label}: osv-scanner invocation is missing; expected lockfile(s) {}",
                    sorted(set).join(", ")
                ));
            }
        }
        for actual in &osv_actual {
            let actual_sorted = sorted(actual);
            if let Some(position) = expected_sorted
                .iter()
                .position(|expected| *expected == actual_sorted)
            {
                matched[position] = true;
                continue;
            }
            let mut best_index = 0usize;
            let mut best_missing = Vec::new();
            let mut best_extra = Vec::new();
            let mut best_score = usize::MAX;
            for (position, expected) in expected_osv.iter().enumerate() {
                let (missing, extra) = multiset_diff(expected, actual);
                let score = missing.len() + extra.len();
                if score < best_score {
                    best_score = score;
                    best_index = position;
                    best_missing = missing;
                    best_extra = extra;
                }
            }
            let expected_label = sorted(&expected_osv[best_index]).join(", ");
            errors.push(format!(
                "{label}: osv-scanner inputs differ from reviewed inventory (expected {}): {}",
                expected_label,
                diff_sentence(&best_missing, &best_extra)
            ));
        }
        for (position, was_matched) in matched.iter().enumerate() {
            if !was_matched {
                errors.push(format!(
                    "{label}: osv-scanner inputs are missing reviewed lockfile(s) {}",
                    expected_osv[position].join(", ")
                ));
            }
        }
    }

    if !expected_pip.is_empty() {
        let expected_sorted = sorted(expected_pip);
        let pip_actual = input_invocations(workflow_text, "pip-audit", &["--requirement", "-r"]);
        if pip_actual.is_empty() {
            errors.push(format!(
                "{label}: pip-audit invocation is missing; expected requirement(s) {}",
                expected_pip.join(", ")
            ));
        }
        for actual in &pip_actual {
            if sorted(actual) == expected_sorted {
                continue;
            }
            let (missing, extra) = multiset_diff(expected_pip, actual);
            errors.push(format!(
                "{label}: pip-audit inputs differ from reviewed inventory: {}",
                diff_sentence(&missing, &extra)
            ));
        }
    }

    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expected() -> (Vec<Vec<String>>, Vec<String>) {
        (
            vec![
                vec!["Cargo.lock".to_string()],
                vec![
                    "botui/package-lock.json".to_string(),
                    "botui/ui/suite/js/vendor/package-lock.json".to_string(),
                    "botbook/site/package-lock.json".to_string(),
                ],
            ],
            vec![
                "botmodels/requirements.txt".to_string(),
                "botmodels/requirements-barcode.txt".to_string(),
                "botmodels/requirements-jupyter.txt".to_string(),
            ],
        )
    }

    const GOOD: &str = r#"jobs:
  test:
    steps:
      - run: |
          osv-scanner scan source \
            --lockfile Cargo.lock \
            --format json --output-file /tmp/r.json || true
          osv-scanner scan source --lockfile botui/package-lock.json \
            --lockfile botbook/site/package-lock.json \
            --lockfile botui/ui/suite/js/vendor/package-lock.json --format json || true
          /tmp/venv/bin/pip-audit -r botmodels/requirements.txt \
            --requirement botmodels/requirements-jupyter.txt \
            --requirement botmodels/requirements-barcode.txt --format json || true
"#;

    #[test]
    fn sequence_step_excludes_sibling_fields() {
        let workflow = "steps:\n  - run: |\n      echo ok\n    env:\n      osv-scanner scan --lockfile bogus\n  - run: echo next";
        assert_eq!(workflow_commands(workflow), [vec!["echo", "ok"], vec!["echo", "next"]]);
    }

    #[test]
    fn reordering_and_wrapping_are_accepted() {
        let (osv, pip) = expected();
        assert!(audit_coverage_errors("github security", GOOD, &osv, &pip).is_empty());
    }

    #[test]
    fn comment_path_cannot_satisfy_input() {
        let (osv, pip) = expected();
        let broken = GOOD.replace(
            "--lockfile botbook/site/package-lock.json \\",
            "# --lockfile botbook/site/package-lock.json \\",
        );
        let errors = audit_coverage_errors("forgejo security", &broken, &osv, &pip);
        assert!(errors.iter().any(|error| error.contains("forgejo security")));
        assert!(errors
            .iter()
            .any(|error| error.contains("botbook/site/package-lock.json")));
    }

    #[test]
    fn duplicate_input_is_detected() {
        let (osv, pip) = expected();
        let duplicate = GOOD.replace(
            "--requirement botmodels/requirements-jupyter.txt \\",
            "--requirement botmodels/requirements-jupyter.txt \\\n            --requirement botmodels/requirements-barcode.txt \\",
        );
        let errors = audit_coverage_errors("github advisory-draft", &duplicate, &osv, &pip);
        assert!(errors
            .iter()
            .any(|error| error.contains("requirements-barcode.txt")));
    }
}

//! Suite source inventory scope guard (#3664), port of
//! scripts/suite_data_scope_check.py.

use regex::Regex;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

const INVENTORY: &str = "security/assurance/suite-data-scope.md";
const SECTION: &str = "## Registry inventory";
const HEADER: &str = "| App ID | Resource and operations | Owner scope | Source files | Observed behavior or gap |";
const SEPARATOR: &str = "| --- | --- | --- | --- | --- |";
const SCOPES: [&str; 7] = [
    "user",
    "bot",
    "branch",
    "organization",
    "shared catalog",
    "local",
    "unclassified",
];
const SCOPE_EVIDENCE_USER: [&str; 3] = ["owner", "user_id", "user"];
const SCOPE_EVIDENCE_BOT: [&str; 1] = ["bot"];
const SCOPE_EVIDENCE_BRANCH: [&str; 1] = ["branch"];
const SCOPE_EVIDENCE_ORG: [&str; 1] = ["org"];
const SCOPE_EVIDENCE_SHARED: [&str; 5] = ["catalog", "public", "nil", "shared", "template"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn product_root() -> PathBuf {
    match env::var("GB_PRODUCT_ROOT") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => repo_root(),
    }
}

fn scope_tokens(scope: &str) -> &'static [&'static str] {
    match scope {
        "user" => &SCOPE_EVIDENCE_USER,
        "bot" => &SCOPE_EVIDENCE_BOT,
        "branch" => &SCOPE_EVIDENCE_BRANCH,
        "organization" => &SCOPE_EVIDENCE_ORG,
        "shared catalog" => &SCOPE_EVIDENCE_SHARED,
        _ => &[],
    }
}

fn py_repr(text: &str) -> String {
    if text.contains('\'') && !text.contains('"') {
        format!("\"{text}\"")
    } else {
        format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}

fn registry_ids() -> Result<HashSet<String>, String> {
    let root = product_root();
    let registry = root.join("botserver/src/apps/registry");
    let Ok(rx) = Regex::new(r#"id:\s*"([^"]+)""#) else {
        return Ok(HashSet::new());
    };
    let mut ids = HashSet::new();
    let entries = fs::read_dir(&registry)
        .map_err(|error| format!("{}: {error}", registry.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        for captures in rx.captures_iter(&text) {
            if let Some(value) = captures.get(1) {
                ids.insert(value.as_str().to_string());
            }
        }
    }
    Ok(ids)
}

fn split_row(line: &str) -> Option<Vec<String>> {
    let fields: Vec<String> = line
        .trim()
        .split('|')
        .map(|field| field.trim().to_string())
        .collect();
    if fields.len() != 7
        || !fields[0].is_empty()
        || !fields[6].is_empty()
        || fields[1..6].iter().any(|field| field.is_empty())
    {
        return None;
    }
    Some(fields[1..6].to_vec())
}

fn normalize_lexical(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

fn source_text(root: &Path, source: &str) -> Option<String> {
    let raw = source.trim_matches('`');
    let candidate = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        root.join(raw)
    };
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let resolved = fs::canonicalize(&candidate).ok().or_else(|| normalize_lexical(&candidate))?;
    if !resolved.starts_with(&canonical_root) || !resolved.is_file() {
        return None;
    }
    let bytes = fs::read(&resolved).ok()?;
    Some(String::from_utf8_lossy(&bytes).to_string())
}

fn audit<F>(
    rows: &[(usize, String)],
    apps: &HashSet<String>,
    mut read_source: F,
) -> (Vec<String>, Vec<(usize, String)>)
where
    F: FnMut(&str) -> Option<String>,
{
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut inventoried: HashSet<String> = HashSet::new();
    let mut gaps = Vec::new();
    let mut errors = Vec::new();
    for (number, line) in rows {
        let location = format!("{INVENTORY}:{number}");
        let Some(fields) = split_row(line) else {
            errors.push(format!(
                "{location}: expected five nonempty table cells"
            ));
            continue;
        };
        let app = &fields[0];
        let resource = &fields[1];
        let scope = &fields[2];
        let evidence = &fields[3];
        if !apps.contains(app) {
            errors.push(format!("{location}: unknown registry app {app}"));
        }
        if !seen.insert((app.clone(), resource.clone())) {
            errors.push(format!("{location}: duplicate resource {app} / {resource}"));
        }
        inventoried.insert(app.clone());
        if !SCOPES.contains(&scope.as_str()) {
            errors.push(format!(
                "{location}: invalid owner scope {}",
                py_repr(scope)
            ));
            continue;
        }
        if scope == "unclassified" {
            gaps.push((
                *number,
                format!("Unclassified data scope: {app} / {resource}"),
            ));
            continue;
        }
        let sources: Vec<String> = evidence
            .split(',')
            .map(|cell| cell.trim().trim_matches('`').to_string())
            .collect();
        let mut texts = Vec::new();
        for source in sources {
            match read_source(&source) {
                None => errors.push(format!("{location}: invalid source file {source}")),
                Some(text) => texts.push(text.to_lowercase()),
            }
        }
        let tokens = scope_tokens(scope);
        if !tokens.is_empty()
            && !texts
                .iter()
                .any(|text| tokens.iter().any(|token| text.contains(token)))
        {
            errors.push(format!(
                "{location}: {scope} classification has no source naming {}",
                tokens.join("/")
            ));
        }
    }
    let missing: BTreeSet<&String> = apps.difference(&inventoried).collect();
    for app in missing {
        errors.push(format!(
            "{INVENTORY}: registry app {app} has no data scope entry"
        ));
    }
    if apps.is_empty() {
        errors.push("suite registry is empty".to_string());
    }
    (errors, gaps)
}

fn run_self_test() -> i32 {
    let apps: HashSet<String> = ["about", "banking", "docs"]
        .iter()
        .map(|item| (*item).to_string())
        .collect();
    let mut sources: HashMap<String, String> = HashMap::new();
    for (path, text) in [
        ("suite/docs.html", "<html>docs</html>"),
        ("suite/banking.html", "<html>banking</html>"),
        ("rust/docs_user.rs", "// verified owner, user_id from the session"),
        ("rust/banking_branch.rs", "WHERE banking_accounts.branch_id = $1"),
        ("rust/banking_plain.rs", "SELECT * FROM banking_accounts"),
    ] {
        sources.insert(path.to_string(), text.to_string());
    }
    let good = [
        "| about | Product metadata | unclassified | `suite/docs.html` | Needs an owner decision. |",
        "| banking | Accounts | branch | `rust/banking_branch.rs` | Queries filter by branch. |",
        "| docs | Documents | user | `rust/docs_user.rs` | Verified owner prefix. |",
    ];
    let cases: [(&str, Vec<&str>, Vec<&str>); 8] = [
        ("valid inventory", good.to_vec(), vec![]),
        (
            "invalid scope",
            vec!["| banking | Accounts | planet | `rust/banking_branch.rs` | x |"],
            vec!["invalid owner scope"],
        ),
        (
            "unknown app",
            vec!["| nowhere | Accounts | branch | `rust/banking_branch.rs` | x |"],
            vec!["unknown registry app"],
        ),
        ("duplicate resource", vec![good[1], good[1]], vec!["duplicate resource"]),
        ("missing app entry", vec![good[1]], vec!["docs has no data scope entry"]),
        (
            "missing source",
            vec!["| banking | Accounts | branch | `rust/absent.rs` | x |"],
            vec!["invalid source file"],
        ),
        (
            "evidence mismatch",
            vec!["| banking | Accounts | branch | `rust/banking_plain.rs` | x |"],
            vec!["no source naming branch"],
        ),
        (
            "malformed row",
            vec!["| banking | Accounts | branch |"],
            vec!["expected five nonempty table cells"],
        ),
    ];
    let mut failures = Vec::new();
    for (name, rows, expected) in cases {
        let numbered: Vec<(usize, String)> = rows
            .iter()
            .enumerate()
            .map(|(index, line)| (index + 2, (*line).to_string()))
            .collect();
        let (errors, gaps) = audit(&numbered, &apps, |source| sources.get(source).cloned());
        let joined = errors.join("\n");
        if name == "valid inventory" {
            if !errors.is_empty() {
                failures.push(format!("valid inventory was rejected: {joined}"));
            }
            if gaps.len() != 1 || !gaps[0].1.contains("about") {
                failures.push("unclassified row was not reported as a gap".to_string());
            }
            continue;
        }
        for marker in expected {
            if !joined.contains(marker) {
                failures.push(format!(
                    "{name}: expected {marker:?} in {joined:?}"
                ));
            }
        }
    }
    for failure in &failures {
        eprintln!("self-test: {failure}");
    }
    if failures.is_empty() { 0 } else { 1 }
}

fn inventory_table() -> Result<(Vec<String>, usize, usize), String> {
    let path = repo_root().join(INVENTORY);
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("{INVENTORY}: cannot read inventory table ({error})"))?;
    let lines: Vec<String> = text.lines().map(|line| line.to_string()).collect();
    let section = lines
        .iter()
        .position(|line| line == SECTION)
        .ok_or_else(|| format!("{INVENTORY}: cannot read inventory table ('{SECTION}' not found)"))?;
    let end = (section + 1..lines.len())
        .find(|number| lines[*number].starts_with("## "))
        .unwrap_or(lines.len());
    let header = (section + 1..end)
        .find(|number| lines[*number] == HEADER)
        .ok_or_else(|| format!("{INVENTORY}: cannot read inventory table (header not found)"))?;
    if header + 1 >= end || lines.get(header + 1).map(|line| line.as_str()) != Some(SEPARATOR) {
        return Err(format!(
            "{INVENTORY}: cannot read inventory table (missing inventory table separator)"
        ));
    }
    Ok((lines, header, end))
}

pub(crate) fn run(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--self-test") {
        return run_self_test();
    }
    if run_self_test() != 0 {
        return 1;
    }
    let (lines, header, end) = match inventory_table() {
        Ok(values) => values,
        Err(message) => {
            eprintln!("{message}");
            return 1;
        }
    };
    let mut rows: Vec<(usize, String)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut table_interrupted = false;
    for index in header + 2..end {
        let number = index + 1;
        let line = &lines[index];
        if line.trim().is_empty() {
            table_interrupted = true;
            continue;
        }
        if table_interrupted {
            errors.push(format!(
                "{INVENTORY}:{number}: inventory rows must form one contiguous table"
            ));
            table_interrupted = false;
        }
        rows.push((number, line.clone()));
    }
    let apps = match registry_ids() {
        Ok(apps) => apps,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let root = repo_root();
    let (audited, gaps) = audit(&rows, &apps, |source| source_text(&root, source));
    errors.extend(audited);
    let github = env::var("GITHUB_ACTIONS").map(|value| value == "true").unwrap_or(false);
    for (number, gap) in &gaps {
        if github {
            println!(
                "::warning file={INVENTORY},line={number}::{}",
                gap.replace('%', "%25")
            );
        } else {
            println!("{INVENTORY}:{number}: {gap}");
        }
    }
    for error in &errors {
        eprintln!("{error}");
    }
    if !errors.is_empty() {
        return 1;
    }
    let mut counts: HashMap<String, usize> = SCOPES
        .iter()
        .map(|scope| ((*scope).to_string(), 0usize))
        .collect();
    for (_, line) in &rows {
        if let Some(fields) = split_row(line) {
            if let Some(count) = counts.get_mut(&fields[2]) {
                *count += 1;
            }
        }
    }
    let mut scope_names: Vec<&String> = counts.keys().collect();
    scope_names.sort();
    let mut summary_parts = Vec::new();
    for scope in scope_names {
        let count = counts.get(scope).copied().unwrap_or(0);
        if count > 0 {
            summary_parts.push(format!("{scope} {count}"));
        }
    }
    let summary = summary_parts.join(", ");
    println!(
        "Suite data scope: {} apps inventoried, {} unclassified resource groups ({summary})",
        apps.len(),
        gaps.len()
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_row_requires_five_trimmed_cells_and_empty_edges() {
        assert_eq!(
            split_row("| app | Resource | user | `src.rs` | behavior |"),
            Some(vec![
                "app".into(),
                "Resource".into(),
                "user".into(),
                "`src.rs`".into(),
                "behavior".into()
            ])
        );
        assert!(split_row("| app | Resource | user |").is_none());
        assert!(split_row("| app | | user | `x` | y |").is_none());
    }

    #[test]
    fn self_test_passes() {
        assert_eq!(run_self_test(), 0);
    }
}

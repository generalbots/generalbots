//! Offline port of the BASIC reference, binding, governance, SMS and guard tools.
//!
//! Subcommands mirror the Python modules owned by this cluster:
//!   inventory | report | bindings | rust-bindings | rust-fixtures |
//!   governance | sms | test-guards
//!
//! Uses only std + regex + serde_json + toml. No network, no server, no cargo.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;

const BOTSERVER_CARGO: &str = "botserver/Cargo.toml";
const CRATES: &str = "botserver/crates";
const LOCAL_KEYWORDS: &str = "botserver/src/basic/keywords";
const KEYWORDS_MOD: &str = "botserver/src/basic/keywords/mod.rs";
const REFERENCE: &str = "botserver/src/basic/keywords/keyword_reference.rs";
const RUST_BINDINGS_REL: &str = "botserver/src/basic/keywords/basic_bindings.rs";
const RUST_FIXTURES_REL: &str = "botserver/src/basic/keywords/basic_binding_fixtures.json";
const ALIASES: &str =
    "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs";
const UNSUPPORTED: &str = "botserver/crates/botbasic_compiler/src/unsupported_syntax.rs";
const BUILTINS: &str =
    "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_while_wend_syntax.rs";
const PREPROCESS: &str = "botserver/crates/botbasic_compiler/src/preprocess_basic.rs";
const COMPILER_SRC: &str = "botserver/crates/botbasic_compiler/src";
const DOCS: &str = "botbook/src/04-basic-scripting";
const TEMPLATES: &str = "bottemplates";
const OUT_DIR: &str = "botbook/src/04-basic-scripting/generated";
const ALIAS_OWNER: &str =
    "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs";
const PREPROCESS_OWNER: &str = "botserver/crates/botbasic_compiler/src/preprocess_basic.rs";
const UNWIRED_REGISTRATIONS: [&str; 1] = ["CREATE SITE"];

const CATEGORY_RULES: &[(&str, &str)] = &[
    ("http_operations", "http"),
    ("graphql", "http"),
    ("web_data", "http"),
    ("/http", "http"),
    ("api_tool", "http"),
    ("rest", "http"),
    ("file_ops", "files"),
    ("document_text", "files"),
    ("drive", "files"),
    ("pdf", "files"),
    ("office", "files"),
    ("shortcut", "files"),
    ("use_kb", "kb"),
    ("think_kb", "kb"),
    ("clear_kb", "kb"),
    ("kb_statistics", "kb"),
    ("knowledge", "kb"),
    ("episodic_memory", "kb"),
    ("enhanced_memory", "kb"),
    ("remember", "kb"),
    ("/search", "kb"),
    ("save_from_unstructured", "kb"),
    ("multimodal", "media"),
    ("video", "media"),
    ("qrcode", "media"),
    ("face_api", "media"),
    ("speech", "media"),
    ("image", "media"),
    ("social", "social"),
    ("sms", "social"),
    ("send_mail", "social"),
    ("send_template", "social"),
    ("universal_messaging", "social"),
    ("messaging", "social"),
    ("agent_reflection", "agent"),
    ("orchestration", "agent"),
    ("workflow", "agent"),
    ("mcp", "agent"),
    ("delegate", "agent"),
    ("human_approval", "agent"),
    ("model_routing", "agent"),
    ("llm", "agent"),
    ("chatbot", "agent"),
    ("banking", "industry"),
    ("kyc", "industry"),
    ("inventory", "industry"),
    ("m365", "industry"),
    ("products", "industry"),
    ("xrm", "industry"),
    ("lead_scoring", "industry"),
    ("attendant", "industry"),
    ("for_next", "control"),
    ("switch_case", "control"),
    ("procedures", "control"),
    ("errors", "control"),
    ("wait", "control"),
    ("dag", "control"),
    ("talk", "dialog"),
    ("hear", "dialog"),
    ("print", "dialog"),
    ("set_context", "dialog"),
    ("set_user", "dialog"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Keyword {
    name: String,
    signature: String,
    parts: Vec<String>,
    crate_name: String,
    category: String,
    source: String,
    line: usize,
    purpose: String,
    docs: String,
    block: bool,
    status: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FunctionEntry {
    name: String,
    aliases: Vec<String>,
    sources: Vec<String>,
    purpose: String,
    category: String,
    docs: String,
    status: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Alias {
    name: String,
    function: String,
    min: usize,
    max: usize,
    args: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Directive {
    name: String,
    source: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Unavailable {
    name: String,
    alternative: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DocClaim {
    name: String,
    page: String,
}

#[derive(Clone, Debug, Default)]
struct Inventory {
    keywords: Vec<Keyword>,
    functions: Vec<FunctionEntry>,
    aliases: Vec<Alias>,
    directives: Vec<Directive>,
    builtins: Vec<String>,
    doc_claims: Vec<DocClaim>,
    advertised: Vec<String>,
    documented_only: Vec<String>,
    unavailable: Vec<Unavailable>,
    reactivated: Vec<String>,
    advertised_unavailable: Vec<String>,
    template_usage: BTreeMap<String, usize>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_lossy(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_strict(root: &Path, relative: &Path) -> io::Result<String> {
    fs::read_to_string(root.join(relative))
}

fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut chars = text.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r'
                | '\u{000b}'
                | '\u{000c}'
                | '\u{001c}'
                | '\u{001d}'
                | '\u{001e}'
                | '\u{0085}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if is_break {
            lines.push(&text[start..idx]);
            if ch == '\r' {
                if let Some((next_idx, '\n')) = chars.peek().copied() {
                    let skipped = chars.next();
                    start = if skipped.is_some() {
                        next_idx + 1
                    } else {
                        idx + 1
                    };
                } else {
                    start = idx + 1;
                }
            } else {
                start = idx + ch.len_utf8();
            }
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn rel_posix(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"))
}

fn walk_collect(dir: &Path, suffix: &str, out: &mut Vec<PathBuf>) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk_collect(&path, suffix, out)?;
        } else if path.is_file()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(suffix))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn rglob_files(dir: &Path, suffix: &str) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    walk_collect(dir, suffix, &mut files)?;
    files.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    Ok(files)
}

fn normalize(value: &str) -> String {
    value
        .replace('_', " ")
        .to_uppercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_ws_upper(value: &str) -> String {
    value
        .to_uppercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_placeholder(value: &str) -> bool {
    value
        .strip_prefix('$')
        .and_then(|rest| rest.strip_suffix('$'))
        .is_some_and(|inner| {
            !inner.is_empty()
                && inner
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch == '_')
        })
}

fn is_ident(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn comment_line(line: &str) -> bool {
    let stripped = line.trim_start();
    let upper = stripped.to_uppercase();
    if upper.starts_with('\'') || upper.starts_with("//") {
        return true;
    }
    if let Some(rest) = upper.strip_prefix("REM") {
        return rest.is_empty() || !rest.chars().next().is_some_and(is_ident);
    }
    false
}

fn masked_line(line: &str) -> String {
    let mut chars: Vec<char> = line.chars().collect();
    let mut in_string = false;
    for index in 0..chars.len() {
        let ch = chars[index];
        if ch == '"' {
            in_string = !in_string;
            chars[index] = ' ';
        } else if in_string {
            chars[index] = ' ';
        } else if ch == '\'' {
            for slot in &mut chars[index..] {
                *slot = ' ';
            }
            break;
        } else if ch == '/' && index + 1 < chars.len() && chars[index + 1] == '/' {
            for slot in &mut chars[index..] {
                *slot = ' ';
            }
            break;
        }
    }
    chars.into_iter().collect()
}

fn first_non_space(chars: &[char]) -> Option<usize> {
    chars.iter().position(|ch| !ch.is_whitespace())
}

fn word_boundary(chars: &[char], offset: usize, length: usize) -> bool {
    let before = if offset > 0 {
        chars.get(offset - 1).copied()
    } else {
        None
    };
    let after = chars.get(offset + length).copied();
    !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
}

fn statements(line: &str) -> Vec<String> {
    if comment_line(line) {
        return Vec::new();
    }
    let code: Vec<char> = masked_line(line).chars().collect();
    let upper: Vec<char> = code.iter().map(|ch| ch.to_ascii_uppercase()).collect();
    let mut starts = Vec::new();
    if let Some(first) = first_non_space(&code) {
        starts.push(first);
    }
    for token in ["THEN", "ELSE"] {
        let token_chars: Vec<char> = token.chars().collect();
        let mut offset = 0usize;
        while offset + token_chars.len() <= upper.len() {
            if upper[offset..offset + token_chars.len()] == token_chars[..] {
                if word_boundary(&upper, offset, token_chars.len()) {
                    let rest = &code[offset + token_chars.len()..];
                    if let Some(start) = first_non_space(rest) {
                        starts.push(offset + token_chars.len() + start);
                    }
                }
                offset += token_chars.len();
            } else {
                offset += 1;
            }
        }
    }
    starts.sort_unstable();
    starts.dedup();
    starts
        .into_iter()
        .map(|start| code[start..].iter().copied().collect())
        .collect()
}

fn starts_with_phrase(statement: &str, phrase: &str) -> bool {
    let upper = statement.to_uppercase();
    if !upper.starts_with(phrase) {
        return false;
    }
    let rest: String = statement.chars().skip(phrase.chars().count()).collect();
    match rest.chars().next() {
        None => true,
        Some(ch) => !is_ident(ch),
    }
}

fn is_broadcast_to_bots(statement: &str) -> bool {
    if !starts_with_phrase(statement, "BROADCAST") {
        return false;
    }
    let upper = statement.to_uppercase();
    let trimmed = upper.trim_end_matches(|ch| matches!(ch, ' ' | '\t' | '\r' | '\n' | ';' | ')'));
    let Some(offset) = trimmed.rfind("TO BOTS") else {
        return false;
    };
    let before = trimmed[..offset].chars().next_back();
    let after = trimmed[offset + "TO BOTS".len()..].chars().next();
    !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
}

fn matches_statement(statement: &str, phrase: &str) -> bool {
    if phrase == "BROADCAST TO BOTS" {
        is_broadcast_to_bots(statement)
    } else {
        starts_with_phrase(statement, phrase)
    }
}

fn uses_statement(source: &str, name: &str) -> bool {
    let phrase = normalize_ws_upper(name);
    for line in split_lines(source) {
        for statement in statements(line) {
            if matches_statement(&statement, &phrase) {
                return true;
            }
        }
    }
    false
}

fn template_usage(
    templates: &Path,
    names: &BTreeSet<String>,
) -> io::Result<BTreeMap<String, usize>> {
    let mut counts = BTreeMap::new();
    if !templates.is_dir() {
        return Ok(counts);
    }
    for path in rglob_files(templates, ".bas")? {
        let source = read_lossy(&path)?;
        for name in names {
            if uses_statement(&source, name) {
                *counts.entry(name.clone()).or_insert(0) += 1;
            }
        }
    }
    Ok(counts)
}

fn first_sentence_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[a-z0-9)]\.\s").ok()).as_ref()
}

fn first_sentence(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    if let Some(re) = first_sentence_re() {
        if let Some(found) = re.find(&collapsed) {
            let end = found.start() + 2;
            if end <= collapsed.len() {
                return collapsed[..end].trim().to_string();
            }
        }
    }
    collapsed
}

fn module_doc(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in split_lines(text) {
        let stripped = line.trim();
        if stripped.starts_with("//!") {
            lines.push(stripped[3..].trim().to_string());
        } else if !stripped.is_empty() && !lines.is_empty() {
            break;
        } else if !stripped.is_empty() && lines.is_empty() && !stripped.starts_with("#!") {
            break;
        }
    }
    lines.join(" ")
}

fn enclosing_doc_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+\w+").ok()
    })
    .as_ref()
}

fn enclosing_doc(lines: &[&str], idx: usize) -> String {
    let Some(re) = enclosing_doc_re() else {
        return String::new();
    };
    if lines.is_empty() {
        return String::new();
    }
    let mut index = idx.min(lines.len().saturating_sub(1));
    loop {
        if re.is_match(lines[index]) {
            let mut docs: Vec<String> = Vec::new();
            let mut j = index as isize - 1;
            while j >= 0 {
                let stripped = lines[j as usize].trim();
                if stripped.starts_with("///") || stripped.starts_with("#[") {
                    if stripped.starts_with("///") {
                        docs.insert(0, stripped[3..].trim().to_string());
                    }
                    j -= 1;
                } else {
                    break;
                }
            }
            return docs.join(" ");
        }
        if index == 0 {
            break;
        }
        index -= 1;
    }
    String::new()
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut run = false;
    for ch in name.to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            run = false;
        } else if !run {
            out.push('-');
            run = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn doc_page(name: &str, existing: &BTreeSet<String>) -> String {
    let candidate = format!("keyword-{}.md", slug(name));
    if existing.contains(&candidate) {
        format!("../{candidate}")
    } else {
        String::new()
    }
}

fn doc_page_names(docs: &Path) -> io::Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for path in doc_page_files(docs)? {
        if let Some(name) = path.file_name().and_then(|value| value.to_str()) {
            names.insert(name.to_string());
        }
    }
    Ok(names)
}

fn doc_page_files(docs: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if !docs.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(docs)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file()
            && path
                .file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|name| name.starts_with("keyword-") && name.ends_with(".md"))
        {
            files.push(path);
        }
    }
    files.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    Ok(files)
}

fn array_strings(text: &str, start_byte: usize) -> Vec<String> {
    let Some(rest) = text.get(start_byte..) else {
        return Vec::new();
    };
    let Some(offset) = rest.find('[') else {
        return Vec::new();
    };
    let open = start_byte + offset;
    let Some(slice) = text.get(open..) else {
        return Vec::new();
    };
    let chars: Vec<char> = slice.chars().collect();
    let mut depth = 0usize;
    let mut index = 0usize;
    let mut items = Vec::new();
    while index < chars.len() {
        let ch = chars[index];
        if ch == '"' {
            let mut end = index + 1;
            while end < chars.len() && chars[end] != '"' {
                if chars[end] == '\\' {
                    end += 2;
                } else {
                    end += 1;
                }
            }
            if depth == 1 && index + 1 <= chars.len() {
                let stop = end.min(chars.len());
                if index + 1 <= stop {
                    items.push(chars[index + 1..stop].iter().copied().collect());
                }
            }
            index = end + 1;
            continue;
        }
        if ch == '[' {
            depth += 1;
        } else if ch == ']' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                break;
            }
        }
        index += 1;
    }
    items
}

fn form_name(parts: &[String]) -> (String, String) {
    let mut literals = Vec::new();
    let mut signature = Vec::new();
    for part in parts {
        if is_placeholder(part) {
            signature.push(part.clone());
            continue;
        }
        let words: Vec<&str> = part.split_whitespace().collect();
        for word in &words {
            if word.chars().any(|ch| ch.is_ascii_alphanumeric()) {
                literals.push(word.to_uppercase());
            }
        }
        for word in words {
            signature.push(word.to_string());
        }
    }
    let name = literals.join(" ");
    let signature = if signature.is_empty() {
        name.clone()
    } else {
        signature.join(" ")
    };
    (name, signature)
}

fn crate_name_for(path: &Path) -> String {
    for part in path.components() {
        let text = part.as_os_str().to_string_lossy();
        if let Some(rest) = text.strip_prefix("botbasic_") {
            return rest.to_string();
        }
    }
    "botserver".to_string()
}

fn source_files(repo: &Path) -> io::Result<Vec<PathBuf>> {
    let crates = repo.join(CRATES);
    let local = repo.join(LOCAL_KEYWORDS);
    let mut files = Vec::new();
    let mut crate_dirs = Vec::new();
    if crates.is_dir() {
        for entry in fs::read_dir(&crates)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("botbasic_"))
            {
                crate_dirs.push(path);
            }
        }
    }
    crate_dirs.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    for crate_dir in crate_dirs {
        for path in rglob_files(&crate_dir.join("src"), ".rs")? {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if name.ends_with("_tests.rs") || name == "tests.rs" {
                continue;
            }
            files.push(path);
        }
    }
    for path in rglob_files(&local, ".rs")? {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if !name.ends_with("_tests.rs") {
            files.push(path);
        }
    }
    Ok(files)
}

fn categorize(path: &Path) -> String {
    let posix = path.to_string_lossy().replace('\\', "/");
    for &(fragment, category) in CATEGORY_RULES {
        if posix.contains(fragment) {
            return category.to_string();
        }
    }
    for part in path.components() {
        let text = part.as_os_str().to_string_lossy();
        if let Some(rest) = text.strip_prefix("botbasic_") {
            let category = match rest {
                "core" => "language",
                "data" => "data",
                "comms" => "messaging",
                "system" => "system",
                "ai" => "ai",
                "types" => "types",
                "compiler" => "compiler",
                _ => "system",
            };
            return category.to_string();
        }
    }
    if posix.contains("botserver/src/basic") {
        "botserver".to_string()
    } else {
        "system".to_string()
    }
}

fn parse_registrations(repo: &Path) -> Result<Vec<Keyword>, Box<dyn Error>> {
    let existing = doc_page_names(&repo.join(DOCS))?;
    let custom_re = Regex::new(r"register_custom_syntax(?:_with_state_raw)?\s*\(")?;
    let body_re = Regex::new(r#"register_body_request\(\s*engine\s*,\s*"(?P<kw>[A-Z]+)"\s*,"#)?;
    let mut found = Vec::new();
    for path in source_files(repo)? {
        let text = read_lossy(&path)?;
        let lines = split_lines(&text);
        let mod_doc = module_doc(&text);
        let category = categorize(&path);
        let source = rel_posix(&path, repo);
        let crate_name = crate_name_for(&path);
        for matched in custom_re.find_iter(&text) {
            let parts = array_strings(&text, matched.end());
            if parts.is_empty() {
                continue;
            }
            let (name, signature) = form_name(&parts);
            if name.is_empty() {
                continue;
            }
            let idx = text[..matched.start()].matches('\n').count();
            let owner_doc = {
                let doc = enclosing_doc(&lines, idx);
                if doc.is_empty() {
                    mod_doc.clone()
                } else {
                    doc
                }
            };
            found.push(Keyword {
                purpose: first_sentence(&owner_doc),
                docs: doc_page(&name, &existing),
                block: parts.iter().any(|part| part == "$block$"),
                name,
                signature,
                parts,
                crate_name: crate_name.clone(),
                category: category.clone(),
                source: source.clone(),
                line: idx + 1,
                status: "registered".to_string(),
            });
        }
        for caps in body_re.captures_iter(&text) {
            let (Some(kw), Some(whole)) = (caps.name("kw"), caps.get(0)) else {
                continue;
            };
            let parts = vec![
                kw.as_str().to_string(),
                "$expr$".to_string(),
                ",".to_string(),
                "$expr$".to_string(),
            ];
            let (name, signature) = form_name(&parts);
            let idx = text[..whole.start()].matches('\n').count();
            let owner_doc = {
                let doc = enclosing_doc(&lines, idx);
                if doc.is_empty() {
                    mod_doc.clone()
                } else {
                    doc
                }
            };
            found.push(Keyword {
                purpose: first_sentence(&owner_doc),
                docs: doc_page(&name, &existing),
                block: false,
                name,
                signature,
                parts,
                crate_name: crate_name.clone(),
                category: category.clone(),
                source: source.clone(),
                line: idx + 1,
                status: "registered".to_string(),
            });
        }
    }
    Ok(found)
}

struct FunctionAccum {
    name: String,
    aliases: BTreeSet<String>,
    sources: BTreeSet<String>,
    purpose: String,
    category: String,
    docs: String,
}

fn parse_functions(repo: &Path) -> Result<Vec<FunctionEntry>, Box<dyn Error>> {
    let existing = doc_page_names(&repo.join(DOCS))?;
    let fn_re = Regex::new(r#"register_fn\(\s*"([^"]+)""#)?;
    let mut grouped: BTreeMap<String, FunctionAccum> = BTreeMap::new();
    for path in source_files(repo)? {
        let text = read_lossy(&path)?;
        let lines = split_lines(&text);
        let mod_doc = module_doc(&text);
        let source = rel_posix(&path, repo);
        for caps in fn_re.captures_iter(&text) {
            let (Some(raw_match), Some(whole)) = (caps.get(1), caps.get(0)) else {
                continue;
            };
            let raw = raw_match.as_str();
            let canonical = raw.to_uppercase();
            let idx = text[..whole.start()].matches('\n').count();
            let entry = grouped
                .entry(canonical.clone())
                .or_insert_with(|| FunctionAccum {
                    name: canonical.clone(),
                    aliases: BTreeSet::new(),
                    sources: BTreeSet::new(),
                    purpose: String::new(),
                    category: categorize(&path),
                    docs: doc_page(raw, &existing),
                });
            if raw != canonical.as_str() {
                entry.aliases.insert(raw.to_string());
            }
            entry.sources.insert(source.clone());
            if entry.purpose.is_empty() {
                let owner_doc = {
                    let doc = enclosing_doc(&lines, idx);
                    if doc.is_empty() {
                        mod_doc.clone()
                    } else {
                        doc
                    }
                };
                entry.purpose = first_sentence(&owner_doc);
            }
        }
    }
    Ok(grouped
        .into_values()
        .map(|entry| FunctionEntry {
            name: entry.name,
            aliases: entry.aliases.into_iter().collect(),
            sources: entry.sources.into_iter().collect(),
            purpose: entry.purpose,
            category: entry.category,
            docs: entry.docs,
            status: "registered".to_string(),
        })
        .collect())
}

fn parse_aliases(repo: &Path) -> Result<Vec<Alias>, Box<dyn Error>> {
    let path = repo.join(ALIASES);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = read_lossy(&path)?;
    let pattern = Regex::new(
        r##"\(r#"(?P<pat>[^"]+)"#\s*,\s*(?P<min>\d+)\s*,\s*(?P<max>\d+)\s*,\s*vec!\[(?P<args>[^\]]*)\]"##,
    )?;
    let name_re = Regex::new(r"^[A-Za-z ]+$")?;
    let mut out = Vec::new();
    for caps in pattern.captures_iter(&text) {
        let (Some(pat), Some(min), Some(max), Some(args)) = (
            caps.name("pat"),
            caps.name("min"),
            caps.name("max"),
            caps.name("args"),
        ) else {
            continue;
        };
        let words: Vec<&str> = pat
            .as_str()
            .split("\\s+")
            .filter(|word| !word.is_empty())
            .collect();
        if words.is_empty() || !name_re.is_match(&words.join(" ")) {
            continue;
        }
        let name = words
            .iter()
            .map(|word| word.to_uppercase())
            .collect::<Vec<_>>()
            .join(" ");
        let args: Vec<String> = args
            .as_str()
            .split(',')
            .filter(|arg| !arg.trim().is_empty())
            .map(|arg| arg.trim().trim_matches('"').to_string())
            .collect();
        let target = name.to_lowercase().replace(' ', "_");
        let min = min
            .as_str()
            .parse::<usize>()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let max = max
            .as_str()
            .parse::<usize>()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        out.push(Alias {
            name,
            function: target,
            min,
            max,
            args,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn parse_builtins(repo: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let path = repo.join(BUILTINS);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = read_lossy(&path)?;
    let block_re = Regex::new(r"(?s)rhai_builtins\s*=\s*\[(.*?)\];")?;
    let Some(block) = block_re.captures(&text) else {
        return Ok(Vec::new());
    };
    let Some(body) = block.get(1) else {
        return Ok(Vec::new());
    };
    let item_re = Regex::new(r#""([^"]+)""#)?;
    let mut names: BTreeSet<String> = BTreeSet::new();
    for caps in item_re.captures_iter(body.as_str()) {
        if let Some(name) = caps.get(1) {
            names.insert(name.as_str().to_string());
        }
    }
    Ok(names.into_iter().collect())
}

fn parse_advertised(keywords_mod: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    if !keywords_mod.is_file() {
        return Ok(Vec::new());
    }
    let text = read_lossy(keywords_mod)?;
    let body_re = Regex::new(r"fn get_all_keywords\(\)[^{]*\{")?;
    let Some(found) = body_re.find(&text) else {
        return Ok(Vec::new());
    };
    let end = text[found.end()..]
        .find("\n}")
        .map(|rel| found.end() + rel);
    let body = match end {
        Some(end) => text[found.end()..end].to_string(),
        None => text[found.end()..].to_string(),
    };
    let entry_re = Regex::new(r#""([^"]+)"\.to_string\(\)"#)?;
    let mut names: BTreeSet<String> = BTreeSet::new();
    for caps in entry_re.captures_iter(&body) {
        if let Some(entry) = caps.get(1) {
            names.insert(
                entry
                    .as_str()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
    }
    Ok(names.into_iter().collect())
}

fn parse_unavailable(
    keywords_mod: &Path,
    unsupported: &Path,
) -> Result<Vec<Unavailable>, Box<dyn Error>> {
    let pair_re = Regex::new(r#"\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,?\s*\)"#)?;
    let mut pairs: Vec<(String, String)> = Vec::new();
    if keywords_mod.is_file() {
        let text = read_lossy(keywords_mod)?;
        let body_re = Regex::new(r"fn get_unavailable_keywords\(\)[^{]*\{")?;
        if let Some(found) = body_re.find(&text) {
            let end = text[found.end()..]
                .find("\n}")
                .map(|rel| found.end() + rel);
            let body = match end {
                Some(end) => &text[found.end()..end],
                None => &text[found.end()..],
            };
            for caps in pair_re.captures_iter(body) {
                if let (Some(name), Some(alt)) = (caps.get(1), caps.get(2)) {
                    pairs.push((name.as_str().to_string(), alt.as_str().to_string()));
                }
            }
        }
    }
    if unsupported.is_file() {
        let text = read_lossy(unsupported)?;
        let table_re = Regex::new(r"(?s)UNAVAILABLE_STATEMENTS[^=]*=\s*&\[(.*?)\n\];")?;
        if let Some(table) = table_re.captures(&text) {
            if let Some(block) = table.get(1) {
                for caps in pair_re.captures_iter(block.as_str()) {
                    if let (Some(name), Some(alt)) = (caps.get(1), caps.get(2)) {
                        pairs.push((name.as_str().to_string(), alt.as_str().to_string()));
                    }
                }
            }
        }
    }
    let cont_re = Regex::new(r"\\\s+")?;
    let clean = |value: &str| -> String {
        let replaced = cont_re.replace_all(value, " ");
        replaced
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut unique: BTreeMap<String, String> = BTreeMap::new();
    for (name, alternative) in pairs {
        let key = clean(&name);
        unique.entry(key).or_insert_with(|| clean(&alternative));
    }
    Ok(unique
        .into_iter()
        .map(|(name, alternative)| Unavailable { name, alternative })
        .collect())
}

fn directive_names(text: &str) -> Result<HashMap<String, String>, regex::Error> {
    let block_re = Regex::new(r"(?s)pub fn name\(&self\).*?match self \{(.*?)\n        \}")?;
    let Some(captures) = block_re.captures(text) else {
        return Ok(HashMap::new());
    };
    let Some(body) = captures.get(1) else {
        return Ok(HashMap::new());
    };
    let pair_re = Regex::new(r#"Directive::(\w+)\s*=>\s*"([^"]+)""#)?;
    let mut names = HashMap::new();
    for pair in pair_re.captures_iter(body.as_str()) {
        if let (Some(variant), Some(name)) = (pair.get(1), pair.get(2)) {
            names.insert(variant.as_str().to_string(), name.as_str().to_string());
        }
    }
    Ok(names)
}

fn parse_directives(compiler_src: &Path, repo: &Path) -> Result<Vec<Directive>, Box<dyn Error>> {
    let errors = compiler_src.join("basic_errors.rs");
    let preprocess = compiler_src.join("preprocess_basic.rs");
    if !errors.is_file() || !preprocess.is_file() {
        return Ok(Vec::new());
    }
    let names = directive_names(&read_lossy(&errors)?)?;
    let preprocess_text = read_lossy(&preprocess)?;
    let handled_re = Regex::new(r"Directive::(\w+)")?;
    let handled: BTreeSet<String> = handled_re
        .captures_iter(&preprocess_text)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    let source = rel_posix(&preprocess, repo);
    Ok(handled
        .into_iter()
        .filter_map(|variant| {
            names.get(&variant).map(|name| Directive {
                name: name.clone(),
                source: source.clone(),
            })
        })
        .collect())
}

fn maximal_prefix(parts: &[String]) -> String {
    let mut literal = Vec::new();
    for part in parts {
        if is_placeholder(part) {
            break;
        }
        for word in part.split_whitespace() {
            if !word.is_empty() {
                literal.push(word.to_uppercase());
            }
        }
    }
    literal.join(" ")
}

fn signature_walk(
    i: usize,
    j: usize,
    tokens: &[&str],
    words: &[&str],
    memo: &mut HashMap<(usize, usize), bool>,
) -> bool {
    if let Some(value) = memo.get(&(i, j)) {
        return *value;
    }
    let result = if i == tokens.len() {
        j == words.len()
    } else if is_placeholder(tokens[i]) {
        let mut found = false;
        for k in (j + 1)..=words.len() {
            if signature_walk(i + 1, k, tokens, words, memo) {
                found = true;
                break;
            }
        }
        found
    } else {
        j < words.len()
            && tokens[i].to_uppercase() == words[j].to_uppercase()
            && signature_walk(i + 1, j + 1, tokens, words, memo)
    };
    memo.insert((i, j), result);
    result
}

fn signature_matches(signature: &str, words: &[&str]) -> bool {
    let tokens: Vec<&str> = signature.split_whitespace().collect();
    let mut memo = HashMap::new();
    signature_walk(0, 0, &tokens, words, &mut memo)
}

fn add_implemented(implemented: &mut HashSet<String>, name: &str) {
    for form in [
        name.to_string(),
        name.replace('_', " "),
        name.replace(' ', "_"),
    ] {
        implemented.insert(normalize_ws_upper(&form));
    }
}

fn build_inventory(repo: &Path) -> Result<Inventory, Box<dyn Error>> {
    let keywords_mod = repo.join(KEYWORDS_MOD);
    let unsupported = repo.join(UNSUPPORTED);
    let wired = |name: &str| {
        let key = normalize(name);
        !UNWIRED_REGISTRATIONS.contains(&key.as_str())
    };
    let mut keywords: Vec<Keyword> = parse_registrations(repo)?
        .into_iter()
        .filter(|entry| wired(&entry.name))
        .collect();
    let mut functions: Vec<FunctionEntry> = parse_functions(repo)?
        .into_iter()
        .filter(|entry| wired(&entry.name))
        .collect();
    let aliases: Vec<Alias> = parse_aliases(repo)?
        .into_iter()
        .filter(|entry| wired(&entry.name))
        .collect();
    let mut implemented: HashSet<String> = HashSet::new();
    for entry in &keywords {
        add_implemented(&mut implemented, &entry.name);
        add_implemented(&mut implemented, &maximal_prefix(&entry.parts));
    }
    for entry in &functions {
        add_implemented(&mut implemented, &entry.name);
        for alias in &entry.aliases {
            add_implemented(&mut implemented, alias);
        }
    }
    for entry in &aliases {
        add_implemented(&mut implemented, &entry.name);
        add_implemented(&mut implemented, &entry.function);
    }
    let mut signatures: Vec<String> = keywords
        .iter()
        .map(|entry| entry.signature.clone())
        .collect();
    signatures.extend(functions.iter().map(|entry| entry.name.replace('_', " ")));
    let advertised = parse_advertised(&keywords_mod)?;
    let mut missing: Vec<String> = Vec::new();
    for name in &advertised {
        let normalized = normalize(name);
        if implemented.contains(&normalized) {
            continue;
        }
        let words: Vec<&str> = normalized.split_whitespace().collect();
        if signatures
            .iter()
            .any(|signature| signature_matches(signature, &words))
        {
            continue;
        }
        missing.push(name.clone());
    }
    let unavailable = parse_unavailable(&keywords_mod, &unsupported)?;
    let mut watched: BTreeSet<String> = missing.iter().cloned().collect();
    for entry in &unavailable {
        watched.insert(entry.name.clone());
    }
    let usage = template_usage(&repo.join(TEMPLATES), &watched)?;
    let alias_targets: HashSet<String> = aliases.iter().map(|entry| entry.function.clone()).collect();
    for entry in &mut functions {
        entry.status = if alias_targets.contains(&entry.name.to_lowercase()) {
            "alias-of-rewrite"
        } else {
            "registered"
        }
        .to_string();
    }
    let directives = parse_directives(&repo.join(COMPILER_SRC), repo)?;
    let existing = doc_page_names(&repo.join(DOCS))?;
    for directive in &directives {
        add_implemented(&mut implemented, &directive.name);
        keywords.push(Keyword {
            name: directive.name.clone(),
            signature: directive.name.clone(),
            parts: vec![directive.name.clone()],
            crate_name: "botbasic_compiler".to_string(),
            category: "control".to_string(),
            source: directive.source.clone(),
            line: 0,
            purpose: "Compiler directive: consumed by `preprocess_basic.rs` before evaluation, not a runtime syntax.".to_string(),
            docs: doc_page(&directive.name, &existing),
            block: false,
            status: "directive".to_string(),
        });
    }
    let missing: Vec<String> = missing
        .into_iter()
        .filter(|name| !implemented.contains(&normalize(name)))
        .collect();
    let mut reactivated = Vec::new();
    for entry in &unavailable {
        let normalized = normalize(&entry.name);
        let words: Vec<&str> = normalized.split_whitespace().collect();
        if implemented.contains(&normalized)
            || signatures
                .iter()
                .any(|signature| signature_matches(signature, &words))
        {
            reactivated.push(entry.name.clone());
        }
    }
    let advertised_unavailable: Vec<String> = unavailable
        .iter()
        .filter(|entry| {
            let key = normalize(&entry.name);
            advertised.iter().any(|name| normalize(name) == key)
        })
        .map(|entry| entry.name.clone())
        .collect();
    let mut titles: HashMap<String, String> = HashMap::new();
    for page in doc_page_files(&repo.join(DOCS))? {
        let name = page
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_string();
        let body = read_lossy(&page)?;
        if body.to_lowercase().contains("not registered") {
            continue;
        }
        for line in split_lines(&body) {
            if line.starts_with("# ") {
                let title_re = Regex::new(r"\s*[🟢🟡🔴].*$")?;
                let title = title_re
                    .replace(&line[2..], "")
                    .trim()
                    .to_uppercase();
                titles.entry(title).or_insert_with(|| name.clone());
                break;
            }
        }
    }
    let builtins = parse_builtins(repo)?;
    let builtin_set: HashSet<String> = builtins.iter().cloned().collect();
    let missing: Vec<String> = missing
        .into_iter()
        .filter(|name| !builtin_set.contains(&name.to_uppercase()))
        .collect();
    let doc_claims: Vec<DocClaim> = missing
        .iter()
        .filter_map(|name| {
            titles.get(&name.to_uppercase()).map(|page| DocClaim {
                name: name.clone(),
                page: page.clone(),
            })
        })
        .collect();
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for entry in keywords {
        let key = (
            entry.name.clone(),
            entry.signature.clone(),
            entry.source.clone(),
        );
        if seen.insert(key) {
            unique.push(entry);
        }
    }
    unique.sort_by(|a, b| {
        (a.category.as_str(), a.name.as_str(), a.line).cmp(&(
            b.category.as_str(),
            b.name.as_str(),
            b.line,
        ))
    });
    Ok(Inventory {
        keywords: unique,
        functions,
        aliases,
        directives,
        builtins,
        doc_claims,
        advertised,
        documented_only: missing,
        unavailable,
        reactivated,
        advertised_unavailable,
        template_usage: usage,
    })
}

fn handler_names(inv: &Inventory) -> HashSet<String> {
    let mut names = HashSet::new();
    for entry in &inv.keywords {
        names.insert(normalize(&entry.name));
        let prefix = entry
            .signature
            .split('$')
            .next()
            .unwrap_or("")
            .trim();
        names.insert(normalize(prefix));
    }
    for entry in &inv.functions {
        names.insert(normalize(&entry.name));
        for alias in &entry.aliases {
            names.insert(normalize(alias));
        }
    }
    for entry in &inv.aliases {
        names.insert(normalize(&entry.name));
        names.insert(normalize(&entry.function));
    }
    for entry in &inv.directives {
        names.insert(normalize(&entry.name));
    }
    for builtin in &inv.builtins {
        names.insert(normalize(builtin));
    }
    names
}

// ---------------------------------------------------------------------------
// basic_sms.py
// ---------------------------------------------------------------------------

const BARE_SMS: &str = "SMS";
const SEND_SMS: &str = "SEND SMS";
const SEND_SMS_UNDERSCORE: &str = "SEND_SMS";
const SMS_MIN_ARGS: usize = 2;
const SMS_MAX_ARGS: usize = 4;
const SMS_ARGS: [&str; 4] = ["phone", "message", "provider", "priority"];
const SMS_ALTERNATIVE: &str = "SEND SMS phone, message";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SmsInspection {
    bare: Vec<(usize, String)>,
    send: Vec<(usize, String, usize, String)>,
    ignored: Vec<(usize, String, String)>,
}

fn sms_starts_with(statement: &str, name: &str) -> bool {
    if !statement.to_uppercase().starts_with(name) {
        return false;
    }
    let rest: String = statement.chars().skip(name.chars().count()).collect();
    match rest.chars().next() {
        None => true,
        Some(ch) => !is_ident(ch),
    }
}

fn send_arity(text: &str) -> usize {
    let stripped = text.trim().trim_end_matches(';').trim_end();
    if stripped.is_empty() {
        return 0;
    }
    let mut args: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut in_quote = false;
    let mut quote = '\0';
    for ch in stripped.chars() {
        if in_quote {
            current.push(ch);
            if ch == quote {
                in_quote = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_quote = true;
            quote = ch;
            current.push(ch);
        } else if ch == '(' || ch == '[' || ch == '{' {
            depth += 1;
            current.push(ch);
        } else if ch == ')' || ch == ']' || ch == '}' {
            depth = depth.saturating_sub(1);
            current.push(ch);
        } else if ch == ',' && depth == 0 {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                args.push(trimmed.to_string());
            }
            current.clear();
        } else {
            current.push(ch);
        }
    }
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        args.push(trimmed.to_string());
    }
    args.len()
}

fn code_end(line: &str) -> usize {
    let chars: Vec<char> = line.chars().collect();
    let mut in_quote = false;
    let mut quote = '\0';
    for (index, ch) in chars.iter().copied().enumerate() {
        if in_quote {
            if ch == quote {
                in_quote = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_quote = true;
            quote = ch;
        } else if ch == '/' && chars.get(index + 1) == Some(&'/') {
            return index;
        }
    }
    chars.len()
}

fn statement_pairs(line: &str) -> Vec<(String, String)> {
    let code = masked_line(line);
    let code_chars: Vec<char> = code.chars().collect();
    let upper: Vec<char> = code_chars
        .iter()
        .map(|ch| ch.to_ascii_uppercase())
        .collect();
    let mut starts = Vec::new();
    if let Some(first) = first_non_space(&code_chars) {
        starts.push(first);
    }
    for token in ["THEN", "ELSE"] {
        let token_chars: Vec<char> = token.chars().collect();
        let mut offset = 0usize;
        while offset + token_chars.len() <= upper.len() {
            if upper[offset..offset + token_chars.len()] == token_chars[..] {
                if word_boundary(&upper, offset, token_chars.len()) {
                    let rest = &code_chars[offset + token_chars.len()..];
                    if let Some(start) = first_non_space(rest) {
                        starts.push(offset + token_chars.len() + start);
                    }
                }
                offset += token_chars.len();
            } else {
                offset += 1;
            }
        }
    }
    starts.sort_unstable();
    starts.dedup();
    let original: Vec<char> = line.chars().collect();
    let end = code_end(line);
    starts
        .into_iter()
        .map(|start| {
            let masked: String = code_chars[start..].iter().copied().collect();
            let stop = start.max(end).min(original.len());
            let orig: String = original[start.min(original.len())..stop]
                .iter()
                .copied()
                .collect();
            (masked, orig)
        })
        .collect()
}

fn sms_send_regex() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)SEND[_\s]+SMS").ok())
        .as_ref()
}

fn sms_any_regex() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)SMS").ok()).as_ref()
}

fn find_send_matches(statement: &str) -> Vec<(usize, usize)> {
    let Some(re) = sms_send_regex() else {
        return Vec::new();
    };
    let mut spans = Vec::new();
    for matched in re.find_iter(statement) {
        let before = statement[..matched.start()].chars().next_back();
        let after = statement[matched.end()..].chars().next();
        if !before.is_some_and(is_ident) && !after.is_some_and(is_ident) {
            spans.push((matched.start(), matched.end()));
        }
    }
    spans
}

fn has_sms_word(text: &str) -> bool {
    let Some(re) = sms_any_regex() else {
        return false;
    };
    for matched in re.find_iter(text) {
        let before = text[..matched.start()].chars().next_back();
        let after = text[matched.end()..].chars().next();
        if !before.is_some_and(is_ident) && !after.is_some_and(is_ident) {
            return true;
        }
    }
    false
}

fn inspect_sms(source: &str) -> SmsInspection {
    let mut found = SmsInspection::default();
    for (index, line) in split_lines(source).into_iter().enumerate() {
        let number = index + 1;
        if comment_line(line) {
            if has_sms_word(line) {
                found
                    .ignored
                    .push((number, "comment".to_string(), line.trim().to_string()));
            }
            continue;
        }
        let pairs = statement_pairs(line);
        if pairs.is_empty() {
            if has_sms_word(line) {
                found
                    .ignored
                    .push((number, "literal".to_string(), line.trim().to_string()));
            }
            continue;
        }
        let mut matched = false;
        for (masked_statement, original_statement) in pairs {
            if sms_starts_with(&masked_statement, BARE_SMS) {
                found
                    .bare
                    .push((number, original_statement.trim().to_string()));
                matched = true;
            }
            for (start, end) in find_send_matches(&masked_statement) {
                let keyword = normalize(&masked_statement[start..end]);
                let end_char = masked_statement[..end].chars().count();
                let rest: String = original_statement.chars().skip(end_char).collect();
                let arity = send_arity(&rest);
                found.send.push((
                    number,
                    keyword,
                    arity,
                    original_statement.trim().to_string(),
                ));
                matched = true;
            }
        }
        if !matched && has_sms_word(line) {
            found.ignored.push((
                number,
                "identifier".to_string(),
                line.trim().to_string(),
            ));
        }
    }
    for entry in &found.ignored {
        debug_assert!(!entry.1.is_empty());
    }
    for entry in &found.bare {
        debug_assert!(!entry.1.is_empty());
    }
    for entry in &found.send {
        debug_assert!(!entry.1.is_empty());
    }
    for entry in &found.send {
        debug_assert!(!entry.3.is_empty());
    }
    found
}

fn registered_sms_arities(
    repo: &Path,
    sources: &[String],
) -> Result<Vec<usize>, Box<dyn Error>> {
    let pattern = Regex::new(r#"register_fn\(\s*"send_sms"\s*,\s*move\s*\|([^|]*)\|"#)?;
    let mut arities: BTreeSet<usize> = BTreeSet::new();
    for source in sources {
        let path = repo.join(source);
        if !path.is_file() {
            continue;
        }
        let text = read_lossy(&path)?;
        for caps in pattern.captures_iter(&text) {
            if let Some(params) = caps.get(1) {
                let count = params
                    .as_str()
                    .split(',')
                    .filter(|part| !part.trim().is_empty())
                    .count();
                arities.insert(count);
            }
        }
    }
    Ok(arities.into_iter().collect())
}

fn fenced_basic(source: &str) -> Result<Vec<(usize, String)>, Box<dyn Error>> {
    let fence_re = Regex::new(r"^\s*```\s*([A-Za-z0-9_-]*)\s*$")?;
    let mut out = Vec::new();
    let mut inside = false;
    let mut language = String::new();
    for (index, line) in split_lines(source).into_iter().enumerate() {
        if let Some(caps) = fence_re.captures(line) {
            if inside {
                inside = false;
                language.clear();
            } else {
                inside = true;
                language = caps
                    .get(1)
                    .map(|m| m.as_str().to_lowercase())
                    .unwrap_or_default();
            }
            continue;
        }
        if inside && (language.is_empty() || language == "basic") {
            out.push((index + 1, line.to_string()));
        }
    }
    Ok(out)
}

fn scan_sms(source: &str, label: &str, problems: &mut Vec<String>) {
    for (index, line) in split_lines(source).into_iter().enumerate() {
        let number = index + 1;
        let result = inspect_sms(line);
        for (_, statement) in result.bare {
            problems.push(format!(
                "{label}:{number}: bare SMS has no handler: {statement}"
            ));
        }
        for (_, _, arity, statement) in result.send {
            if arity < SMS_MIN_ARGS || arity > SMS_MAX_ARGS {
                problems.push(format!(
                    "{label}:{number}: SEND SMS arity {arity} is not 2..4: {statement}"
                ));
            }
        }
    }
}

fn sms_reference_problems(repo: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut problems = Vec::new();
    let path = repo.join(REFERENCE);
    if !path.is_file() {
        return Ok(vec![format!("missing model reference: {REFERENCE}")]);
    }
    let text = read_lossy(&path)?;
    let signature_re = Regex::new(r##"(?s)\(\s*"SEND SMS"\s*,\s*r#"(.*?)"#\s*\)"##)?;
    if let Some(caps) = signature_re.captures(&text) {
        if let Some(form_match) = caps.get(1) {
            let form = form_match.as_str();
            let bad_words = Regex::new(r"\b(TO|MESSAGE)\b")?;
            if bad_words.is_match(form) {
                problems.push(format!("SEND SMS signature uses TO/MESSAGE: {form}"));
            }
            if !form.contains("\"text\"") {
                problems.push(format!("SEND SMS signature lost the message argument: {form}"));
            }
        }
    } else {
        problems.push("model reference has no SEND SMS signature".to_string());
    }
    let bare_re = Regex::new(r#"(?m)^- SMS(?:[\s"(]|$)"#)?;
    if bare_re.is_match(&text) {
        problems.push("model reference advertises bare SMS as a signature".to_string());
    }
    Ok(problems)
}

fn sms_usage_problems(repo: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut problems = Vec::new();
    for path in rglob_files(&repo.join(TEMPLATES), ".bas")? {
        let source = read_lossy(&path)?;
        let label = rel_posix(&path, repo);
        scan_sms(&source, &label, &mut problems);
    }
    for path in rglob_files(&repo.join(DOCS), ".md")? {
        let label = rel_posix(&path, repo);
        let source = read_lossy(&path)?;
        for (number, line) in fenced_basic(&source)? {
            let result = inspect_sms(&line);
            for (_, statement) in result.bare {
                problems.push(format!(
                    "{label}:{number}: bare SMS has no handler: {statement}"
                ));
            }
            for (_, _, arity, statement) in result.send {
                if arity < SMS_MIN_ARGS || arity > SMS_MAX_ARGS {
                    problems.push(format!(
                        "{label}:{number}: SEND SMS arity {arity} is not 2..4: {statement}"
                    ));
                }
            }
        }
    }
    Ok(problems)
}

fn python_list_repr(values: &[String]) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(|value| format!("'{value}'"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn sms_audit(inv: &Inventory, repo: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut problems = Vec::new();
    let advertised: HashSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
    if advertised.contains(BARE_SMS) {
        problems.push("bare SMS is advertised by get_all_keywords()".to_string());
    }
    if !advertised.contains(SEND_SMS) {
        problems.push(format!("{SEND_SMS} is not advertised by get_all_keywords()"));
    }
    let unavailable: HashMap<String, &Unavailable> = inv
        .unavailable
        .iter()
        .map(|entry| (normalize(&entry.name), entry))
        .collect();
    if !unavailable.contains_key(BARE_SMS) {
        problems.push("bare SMS is not declared unavailable".to_string());
    } else if let Some(entry) = unavailable.get(BARE_SMS) {
        if normalize(&entry.alternative) != normalize(SMS_ALTERNATIVE) {
            problems.push(format!(
                "bare SMS alternative is not '{SMS_ALTERNATIVE}': {}",
                entry.alternative
            ));
        }
    }
    if unavailable.contains_key(SEND_SMS) {
        problems.push(format!("{SEND_SMS} is declared unavailable"));
    }
    let aliases: HashMap<String, &Alias> = inv
        .aliases
        .iter()
        .map(|entry| (normalize(&entry.name), entry))
        .collect();
    for name in [SEND_SMS, SEND_SMS_UNDERSCORE] {
        let Some(entry) = aliases.get(&normalize(name)) else {
            problems.push(format!("no compiler rewrite for {name}"));
            continue;
        };
        if (entry.min, entry.max) != (SMS_MIN_ARGS, SMS_MAX_ARGS) {
            problems.push(format!(
                "{name} rewrite arity is {}..{}, expected 2..4",
                entry.min, entry.max
            ));
        }
        let expected_args: Vec<String> = SMS_ARGS.iter().map(|arg| arg.to_string()).collect();
        if entry.args != expected_args {
            problems.push(format!(
                "{name} rewrite arguments are {}, expected {}",
                python_list_repr(&entry.args),
                python_list_repr(&expected_args)
            ));
        }
    }
    let function = inv
        .functions
        .iter()
        .find(|entry| entry.name.as_str() == SEND_SMS_UNDERSCORE);
    match function {
        None => problems.push("no send_sms function registration".to_string()),
        Some(entry) => {
            let arities = registered_sms_arities(repo, &entry.sources)?;
            if arities != vec![SMS_MIN_ARGS, 3, SMS_MAX_ARGS] {
                problems.push(format!(
                    "send_sms registrations cover arities {arities:?}, expected [2, 3, 4]"
                ));
            }
        }
    }
    let syntax: Vec<usize> = inv
        .keywords
        .iter()
        .filter(|entry| normalize(&entry.name) == SEND_SMS)
        .map(|entry| {
            entry
                .parts
                .iter()
                .filter(|part| part.as_str() == "$expr$")
                .count()
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if syntax != vec![3, 4] {
        problems.push(format!(
            "SEND_SMS custom syntax arities are {syntax:?}, expected [3, 4] (the two-argument form is the rewritten function)"
        ));
    }
    problems.extend(sms_reference_problems(repo)?);
    problems.extend(sms_usage_problems(repo)?);
    Ok(problems)
}

// ---------------------------------------------------------------------------
// basic_bindings.py + basic_bindings_render.py
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct Binding {
    kind: String,
    parts: Vec<String>,
    arity: usize,
    target: String,
    feature: Option<String>,
    owner: String,
    fixture: String,
    source: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Verdict {
    status: String,
    reason: String,
    binding: Option<Binding>,
}

#[derive(Clone, Debug)]
struct Row {
    name: String,
    normalized: String,
    bindings: Vec<Binding>,
    profiles: HashMap<String, Verdict>,
    unavailable: Option<Unavailable>,
    prefix_only: String,
    extra_word: String,
}

struct Bindings {
    rows: Vec<Row>,
}

struct FunctionMeta {
    names: Vec<String>,
    arity: usize,
    source: String,
    line: usize,
}

fn function_arity(params: &str) -> usize {
    let params = params.trim();
    if params.is_empty() {
        return 0;
    }
    let mut depth = 0i32;
    let mut count = 1usize;
    for ch in params.chars() {
        if matches!(ch, '(' | '<' | '[') {
            depth += 1;
        } else if matches!(ch, ')' | '>' | ']') {
            depth -= 1;
        } else if ch == ',' && depth == 0 {
            count += 1;
        }
    }
    count
}

fn function_meta(repo: &Path) -> Result<HashMap<String, FunctionMeta>, Box<dyn Error>> {
    let fn_re = Regex::new(r#"register_fn\(\s*"([^"]+)"\s*,\s*(?:move\s+)?\|([^|]*)\|"#)?;
    let mut grouped: HashMap<String, (BTreeSet<String>, BTreeSet<usize>, String, usize)> =
        HashMap::new();
    for path in source_files(repo)? {
        let text = read_lossy(&path)?;
        let source = rel_posix(&path, repo);
        for caps in fn_re.captures_iter(&text) {
            let (Some(name), Some(params), Some(whole)) =
                (caps.get(1), caps.get(2), caps.get(0))
            else {
                continue;
            };
            let key = normalize(name.as_str());
            let line_index = text[..whole.start()].matches('\n').count();
            let entry = grouped.entry(key).or_insert_with(|| {
                (
                    BTreeSet::new(),
                    BTreeSet::new(),
                    source.clone(),
                    line_index + 1,
                )
            });
            entry.0.insert(name.as_str().to_string());
            entry.1.insert(function_arity(params.as_str()));
        }
    }
    let mut found = HashMap::new();
    for (key, (names, arities, source, line)) in grouped {
        let arity = arities.iter().next().copied().unwrap_or(0);
        found.insert(
            key,
            FunctionMeta {
                names: names.into_iter().collect(),
                arity,
                source,
                line,
            },
        );
    }
    Ok(found)
}

fn module_gates(repo: &Path) -> Result<HashMap<String, Option<String>>, Box<dyn Error>> {
    let text = read_lossy(&repo.join(KEYWORDS_MOD))?;
    let cfg_re = Regex::new(r"^\s*#\[cfg\((.*)\)\]\s*$")?;
    let module_re = Regex::new(
        r"^\s*pub\s+(?:use\s+[A-Za-z0-9_:]*::keywords::|mod\s+)([A-Za-z_][A-Za-z0-9_]*)",
    )?;
    let mut gates: HashMap<String, Option<String>> = HashMap::new();
    let mut pending: Option<String> = None;
    for line in split_lines(&text) {
        let stripped = line.trim();
        if stripped.is_empty() || stripped.starts_with("//") {
            continue;
        }
        if let Some(caps) = cfg_re.captures(line) {
            if let Some(expr) = caps.get(1) {
                pending = Some(
                    expr.as_str()
                        .trim()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                );
            }
            continue;
        }
        if let Some(caps) = module_re.captures(line) {
            if let Some(name) = caps.get(1) {
                gates
                    .entry(name.as_str().to_string())
                    .or_insert(pending.clone());
                pending = None;
            }
        } else if !stripped.starts_with('#') {
            pending = None;
        }
    }
    Ok(gates)
}

fn source_module(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    let Some(index) = parts.iter().position(|part| part == "keywords") else {
        return stem;
    };
    let rest = &parts[index + 1..];
    if let Some(first) = rest.first() {
        if first.ends_with(".rs") {
            return first[..first.len() - 3].to_string();
        }
        return first.clone();
    }
    stem
}

fn module_gate(path: &Path, gates: &HashMap<String, Option<String>>) -> Option<String> {
    let module = source_module(path);
    gates.get(&module).cloned().flatten()
}

fn feature_sets(repo: &Path) -> HashMap<String, HashSet<String>> {
    let mut profiles = HashMap::new();
    let Ok(text) = read_lossy(&repo.join(BOTSERVER_CARGO)) else {
        return profiles;
    };
    let Ok(data) = toml::from_str::<toml::Value>(&text) else {
        return profiles;
    };
    let Some(features) = data
        .as_table()
        .and_then(|table| table.get("features"))
        .and_then(|value| value.as_table())
    else {
        return profiles;
    };
    let expand = |selected: Vec<String>| -> HashSet<String> {
        let mut active = HashSet::new();
        let mut pending = selected;
        while let Some(name) = pending.pop() {
            if active.contains(&name) {
                continue;
            }
            active.insert(name.clone());
            if let Some(values) = features
                .iter()
                .find(|(key, _)| key.as_str() == name.as_str())
                .map(|(_, value)| value)
                .and_then(|value| value.as_array())
            {
                for value in values {
                    if let Some(text) = value.as_str() {
                        if !text.contains('/') && !text.starts_with("dep:") {
                            pending.push(text.to_string());
                        }
                    }
                }
            }
        }
        active
    };
    let selected_for = |name: &str| -> Vec<String> {
        features
            .iter()
            .find(|(key, _)| key.as_str() == name)
            .map(|(_, value)| value)
            .and_then(|value| value.as_array())
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| value.as_str().map(|text| text.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };
    profiles.insert("default".to_string(), expand(selected_for("default")));
    for profile in ["chat-drive", "gblite", "desktop-local"] {
        profiles.insert(profile.to_string(), expand(vec![profile.to_string()]));
    }
    profiles.insert("none".to_string(), HashSet::new());
    profiles
}

fn split_args(expression: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (index, ch) in expression.char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
        } else if ch == ',' && depth == 0 {
            parts.push(expression[start..index].trim());
            start = index + 1;
        }
    }
    let tail = expression[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn feature_enabled(expression: Option<&str>, active: &HashSet<String>) -> bool {
    let Some(expression) = expression else {
        return true;
    };
    if expression.is_empty() {
        return true;
    }
    if let Some(rest) = expression.strip_prefix("all(") {
        let inner = rest.strip_suffix(')').unwrap_or(rest);
        return split_args(inner)
            .into_iter()
            .all(|part| feature_enabled(Some(part), active));
    }
    if let Some(rest) = expression.strip_prefix("any(") {
        let inner = rest.strip_suffix(')').unwrap_or(rest);
        return split_args(inner)
            .into_iter()
            .any(|part| feature_enabled(Some(part), active));
    }
    if let Some(rest) = expression.strip_prefix("not(") {
        let inner = rest.strip_suffix(')').unwrap_or(rest);
        return !feature_enabled(Some(inner), active);
    }
    let Ok(pattern) = Regex::new(r#"feature\s*=\s*"([^"]+)""#) else {
        return false;
    };
    pattern
        .captures(expression)
        .and_then(|caps| caps.get(1))
        .is_some_and(|matched| active.contains(matched.as_str()))
}

fn preprocess_aliases(repo: &Path) -> Result<HashMap<String, String>, Box<dyn Error>> {
    let text = read_lossy(&repo.join(PREPROCESS))?;
    let replace_re = Regex::new(r#"\.replace\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*\)"#)?;
    let mut rewrites = HashMap::new();
    for caps in replace_re.captures_iter(&text) {
        if let (Some(left), Some(right)) = (caps.get(1), caps.get(2)) {
            if !left.as_str().trim().is_empty() {
                rewrites.insert(
                    normalize(left.as_str()),
                    normalize_ws_upper(right.as_str()),
                );
            }
        }
    }
    Ok(rewrites)
}

fn fixture(parts: &[String]) -> String {
    let mut out = Vec::new();
    for part in parts {
        let value = match part.as_str() {
            "$expr$" => "1",
            "$ident$" => "probe",
            "$string$" => "\"probe\"",
            "$int$" => "1",
            "$bool$" => "true",
            "$block$" => "let __binding_probe = 1;",
            _ => part.as_str(),
        };
        out.push(value);
    }
    out.join(" ")
}

fn words(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in value.chars() {
        if ch.is_whitespace() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        } else if matches!(ch, '(' | ')' | ',' | '=' | ':' | ';') {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            out.push(ch.to_string());
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out.into_iter()
        .filter(|word| !word.trim().is_empty())
        .collect()
}

fn match_parts_walk(
    i: usize,
    j: usize,
    expected: &[String],
    tokens: &[String],
    memo: &mut HashMap<(usize, usize), bool>,
) -> bool {
    if let Some(value) = memo.get(&(i, j)) {
        return *value;
    }
    let result = if i == expected.len() {
        j == tokens.len()
    } else if expected[i] == "$block$" {
        let mut found = false;
        for k in j..=tokens.len() {
            if match_parts_walk(i + 1, k, expected, tokens, memo) {
                found = true;
                break;
            }
        }
        found
    } else if expected[i].starts_with('$') {
        let mut found = false;
        for k in (j + 1)..=tokens.len() {
            if match_parts_walk(i + 1, k, expected, tokens, memo) {
                found = true;
                break;
            }
        }
        found
    } else {
        j < tokens.len()
            && expected[i].to_uppercase() == tokens[j].to_uppercase()
            && match_parts_walk(i + 1, j + 1, expected, tokens, memo)
    };
    memo.insert((i, j), result);
    result
}

fn match_parts(parts: &[String], source: &str) -> bool {
    let tokens: Vec<String> = words(source)
        .into_iter()
        .filter(|token| !token.trim().is_empty())
        .map(|token| token.to_uppercase())
        .collect();
    let mut expected = Vec::new();
    for part in parts {
        if is_placeholder(part) {
            expected.push(part.clone());
        } else {
            for token in words(part) {
                if !token.trim().is_empty() {
                    expected.push(token.to_uppercase());
                }
            }
        }
    }
    let mut memo = HashMap::new();
    match_parts_walk(0, 0, &expected, &tokens, &mut memo)
}

fn arg_fixture(count: usize) -> String {
    if count == 0 {
        return String::new();
    }
    vec!["\"probe\""; count].join(", ")
}

fn longer_prefix(name: &str, by_prefix: &[(String, Vec<&Keyword>)]) -> String {
    let needle = format!("{name} ");
    for (prefix, _) in by_prefix {
        if prefix.starts_with(needle.as_str()) {
            return prefix.clone();
        }
    }
    String::new()
}

fn shorter_prefix(name: &str, by_prefix: &[(String, Vec<&Keyword>)]) -> String {
    for (prefix, _) in by_prefix {
        let needle = format!("{prefix} ");
        if !prefix.is_empty() && name.starts_with(needle.as_str()) {
            return prefix.clone();
        }
    }
    String::new()
}

fn prefix_entries<'a, 'b>(
    by_prefix: &'a [(String, Vec<&'b Keyword>)],
    key: &str,
) -> Option<&'a Vec<&'b Keyword>> {
    by_prefix
        .iter()
        .find(|entry| entry.0.as_str() == key)
        .map(|entry| &entry.1)
}

fn classify(row: &Row, active: &HashSet<String>) -> Verdict {
    if let Some(unavailable) = &row.unavailable {
        return Verdict {
            status: "unsupported-syntax".to_string(),
            reason: unavailable.alternative.clone(),
            binding: None,
        };
    }
    if row.bindings.is_empty() {
        if !row.prefix_only.is_empty() {
            return Verdict {
                status: "prefix-only".to_string(),
                reason: format!("only the longer form \"{}\" is registered", row.prefix_only),
                binding: None,
            };
        }
        if !row.extra_word.is_empty() {
            return Verdict {
                status: "extra-word".to_string(),
                reason: format!("advertised name is longer than \"{}\"", row.extra_word),
                binding: None,
            };
        }
        return Verdict {
            status: "missing-binding".to_string(),
            reason: String::new(),
            binding: None,
        };
    }
    let enabled: Vec<&Binding> = row
        .bindings
        .iter()
        .filter(|binding| feature_enabled(binding.feature.as_deref(), active))
        .collect();
    let Some(first) = enabled.first() else {
        let binding = row.bindings.first().cloned();
        let feature = binding
            .as_ref()
            .and_then(|value| value.feature.as_deref())
            .unwrap_or("None")
            .to_string();
        return Verdict {
            status: "disabled-feature".to_string(),
            reason: format!("feature {feature}"),
            binding,
        };
    };
    let binding = (*first).clone();
    match binding.kind.as_str() {
        "directive" | "builtin" | "preprocess-alias" => {
            let status = if binding.kind == "builtin" {
                "engine-builtin"
            } else {
                "compile-time-directive"
            };
            Verdict {
                status: status.to_string(),
                reason: String::new(),
                binding: Some(binding),
            }
        }
        "alias" => Verdict {
            status: "verified".to_string(),
            reason: String::new(),
            binding: Some(binding),
        },
        "syntax" if !match_parts(&binding.parts, &binding.fixture) => Verdict {
            status: "argument-count".to_string(),
            reason: format!(
                "fixture \"{}\" does not match the syntax array",
                binding.fixture
            ),
            binding: Some(binding),
        },
        _ if binding.target.is_empty() => Verdict {
            status: "missing-binding".to_string(),
            reason: "no target".to_string(),
            binding: Some(binding),
        },
        _ => Verdict {
            status: "verified".to_string(),
            reason: String::new(),
            binding: Some(binding),
        },
    }
}

fn build_bindings(inv: &Inventory, repo: &Path) -> Result<Bindings, Box<dyn Error>> {
    let gates = module_gates(repo)?;
    let functions = function_meta(repo)?;
    let aliases: HashMap<String, &Alias> = inv
        .aliases
        .iter()
        .map(|entry| (normalize(&entry.name), entry))
        .collect();
    let rewrites = preprocess_aliases(repo)?;
    let directives: HashMap<String, &Directive> = inv
        .directives
        .iter()
        .map(|entry| (normalize(&entry.name), entry))
        .collect();
    let builtins: HashMap<String, String> = inv
        .builtins
        .iter()
        .map(|builtin| (normalize(builtin), builtin.clone()))
        .collect();
    let unavailable: HashMap<String, &Unavailable> = inv
        .unavailable
        .iter()
        .map(|entry| (normalize(&entry.name), entry))
        .collect();
    let profiles = feature_sets(repo);
    let syntax: Vec<&Keyword> = inv
        .keywords
        .iter()
        .filter(|entry| entry.status != "directive")
        .collect();
    let mut syntax_by_prefix: Vec<(String, Vec<&Keyword>)> = Vec::new();
    for entry in syntax {
        let key = maximal_prefix(&entry.parts);
        if let Some(index) = syntax_by_prefix
            .iter()
            .position(|item| item.0.as_str() == key.as_str())
        {
            syntax_by_prefix[index].1.push(entry);
        } else {
            syntax_by_prefix.push((key, vec![entry]));
        }
    }
    let mut rows = Vec::new();
    for advertised in &inv.advertised {
        let name = normalize(advertised);
        let mut bindings = Vec::new();
        if let Some(entries) = prefix_entries(&syntax_by_prefix, &name) {
            for entry in entries {
                let arity = entry
                    .parts
                    .iter()
                    .filter(|part| is_placeholder(part))
                    .count();
                let feature = module_gate(Path::new(&entry.source), &gates);
                bindings.push(Binding {
                    kind: "syntax".to_string(),
                    parts: entry.parts.clone(),
                    arity,
                    target: entry.name.clone(),
                    feature,
                    owner: format!("{}:{}", entry.source, entry.line),
                    fixture: fixture(&entry.parts),
                    source: entry.source.clone(),
                });
            }
        }
        if let Some(alias) = aliases.get(&name).copied() {
            let fixture_text = format!("{} {}", advertised, arg_fixture(alias.min))
                .trim()
                .to_string();
            bindings.push(Binding {
                kind: "alias".to_string(),
                parts: Vec::new(),
                arity: alias.min,
                target: alias.function.clone(),
                feature: None,
                owner: ALIAS_OWNER.to_string(),
                fixture: fixture_text,
                source: "convert_multiword_keywords.rs".to_string(),
            });
        } else if let Some(target) = rewrites.get(&name) {
            let parts = prefix_entries(&syntax_by_prefix, target)
                .and_then(|entries| entries.first())
                .map(|entry| entry.parts.clone())
                .unwrap_or_default();
            let arity = parts
                .iter()
                .filter(|part| is_placeholder(part))
                .count();
            let fixture_text = if parts.is_empty() {
                advertised.clone()
            } else {
                fixture(&parts).replacen(target.as_str(), advertised.as_str(), 1)
            };
            bindings.push(Binding {
                kind: "preprocess-alias".to_string(),
                parts,
                arity,
                target: target.clone(),
                feature: None,
                owner: PREPROCESS_OWNER.to_string(),
                fixture: fixture_text,
                source: "preprocess_basic.rs".to_string(),
            });
        }
        if let Some(meta) = functions.get(&name) {
            let target = meta.names.first().cloned().unwrap_or_default();
            let feature = module_gate(Path::new(&meta.source), &gates);
            bindings.push(Binding {
                kind: "function".to_string(),
                parts: Vec::new(),
                arity: meta.arity,
                target: target.clone(),
                feature,
                owner: format!("{}:{}", meta.source, meta.line),
                fixture: format!("{}({})", target, arg_fixture(meta.arity)),
                source: meta.source.clone(),
            });
        }
        if let Some(directive) = directives.get(&name).copied() {
            bindings.push(Binding {
                kind: "directive".to_string(),
                parts: Vec::new(),
                arity: 1,
                target: name.clone(),
                feature: None,
                owner: directive.source.clone(),
                fixture: format!("{} \"probe\"", advertised),
                source: directive.source.clone(),
            });
        }
        if let Some(builtin) = builtins.get(&name) {
            bindings.push(Binding {
                kind: "builtin".to_string(),
                parts: Vec::new(),
                arity: 0,
                target: builtin.clone(),
                feature: None,
                owner: "Rhai".to_string(),
                fixture: builtin.clone(),
                source: "convert_while_wend_syntax.rs".to_string(),
            });
        }
        let prefix_only = longer_prefix(&name, &syntax_by_prefix);
        let extra_word = shorter_prefix(&name, &syntax_by_prefix);
        let unavailable_entry = unavailable.get(&name).map(|entry| (*entry).clone());
        let mut row = Row {
            name: advertised.clone(),
            normalized: name.clone(),
            bindings,
            profiles: HashMap::new(),
            unavailable: unavailable_entry,
            prefix_only,
            extra_word,
        };
        for binding in &row.bindings {
            debug_assert!(!binding.source.is_empty());
        }
        let computed: Vec<(String, Verdict)> = profiles
            .iter()
            .map(|(profile, active)| (profile.clone(), classify(&row, active)))
            .collect();
        for (profile, verdict) in computed {
            row.profiles.insert(profile, verdict);
        }
        rows.push(row);
    }
    Ok(Bindings { rows })
}

fn failing(row: &Row, profile: &str) -> bool {
    let Some(verdict) = row.profiles.get(profile) else {
        return true;
    };
    !matches!(
        verdict.status.as_str(),
        "verified" | "disabled-feature" | "compile-time-directive" | "engine-builtin"
    )
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
        .replace('\n', " ")
        .trim()
        .to_string()
}

fn rust_str(text: &str) -> String {
    if text.contains('"') {
        format!("r#\"{text}\"#")
    } else {
        format!("\"{text}\"")
    }
}

fn binding_rows(bindings: &Bindings) -> Vec<String> {
    let mut rows = vec![
        "| Advertised | Binding | Arity | Feature | Owner | Fixture | Status |".to_string(),
        "|---|---|---|---|---|---|---|".to_string(),
    ];
    for row in &bindings.rows {
        let Some(verdict) = row.profiles.get("default") else {
            continue;
        };
        let binding = verdict.binding.as_ref();
        let kind = binding.map(|value| value.kind.as_str()).unwrap_or("—");
        let arity = binding
            .map(|value| value.arity.to_string())
            .unwrap_or_else(|| "—".to_string());
        let feature = binding
            .and_then(|value| value.feature.as_deref())
            .filter(|value| !value.is_empty())
            .unwrap_or("core");
        let owner = binding
            .map(|value| value.owner.as_str())
            .unwrap_or("—");
        let fixture_text = binding
            .map(|value| value.fixture.as_str())
            .unwrap_or("—");
        let reason = if verdict.reason.is_empty() {
            String::new()
        } else {
            format!(" ({})", verdict.reason)
        };
        rows.push(format!(
            "| `{}` | {} | {} | `{}` | `{}` | `{}` | {}{} |",
            row.name,
            kind,
            arity,
            feature,
            owner,
            cell(fixture_text),
            verdict.status,
            reason
        ));
    }
    rows
}

fn rust_bindings(bindings: &Bindings) -> String {
    let mut entries: Vec<(String, String)> = Vec::new();
    for row in &bindings.rows {
        let Some(verdict) = row.profiles.get("default") else {
            continue;
        };
        let Some(binding) = verdict.binding.as_ref() else {
            continue;
        };
        if matches!(
            verdict.status.as_str(),
            "missing-binding"
                | "prefix-only"
                | "extra-word"
                | "argument-count"
                | "unsupported-syntax"
        ) {
            continue;
        }
        entries.push((
            row.name.clone(),
            binding.feature.clone().unwrap_or_default(),
        ));
    }
    entries.sort();
    let mut lines = vec![
        "//! Generated by `scripts/gen_basic_reference.py` — do not edit by hand.".to_string(),
        "//!".to_string(),
        "//! Every advertised spelling that has a parser/dispatch binding in the".to_string(),
        "//! default profile, with the Cargo feature that compiles it. The adapter".to_string(),
        "//! test in `binding_tests.rs` compiles the matching fixture.".to_string(),
        String::new(),
        "pub const BINDINGS: &[(&str, Option<&str>)] = &[".to_string(),
    ];
    for (name, expression) in &entries {
        let value = if expression.is_empty() {
            "None".to_string()
        } else {
            format!("Some({})", rust_str(expression))
        };
        lines.push(format!("    (\"{name}\", {value}),"));
    }
    lines.extend(
        [
            "];",
            "",
            "/// Is the Cargo feature expression compiled into this build?",
            "#[must_use]",
            "pub fn feature_enabled(feature: Option<&str>) -> bool {",
            "    match feature {",
            "        None => true,",
        ]
        .into_iter()
        .map(|line| line.to_string()),
    );
    let expressions: BTreeSet<String> = entries
        .iter()
        .filter(|(_, expression)| !expression.is_empty())
        .map(|(_, expression)| expression.clone())
        .collect();
    for expression in expressions {
        lines.push(format!(
            "        Some({}) => cfg!({expression}),",
            rust_str(&expression)
        ));
    }
    lines.extend(
        [
            "        Some(_) => false,",
            "    }",
            "}",
            "",
            "/// Active catalog names for the running build profile.",
            "#[must_use]",
            "pub fn active() -> Vec<&'static str> {",
            "    let mut names: Vec<&'static str> = BINDINGS",
            "        .iter()",
            "        .filter(|(_, feature)| feature_enabled(*feature))",
            "        .map(|(name, _)| *name)",
            "        .collect();",
            "    names.sort_unstable();",
            "    names.dedup();",
            "    names",
            "}",
            "",
            "/// Catalog names independent of the current Cargo feature set.",
            "#[must_use]",
            "pub fn all_names() -> Vec<&'static str> {",
            "    BINDINGS.iter().map(|(name, _)| *name).collect()",
            "}",
            "",
        ]
        .into_iter()
        .map(|line| line.to_string()),
    );
    lines.join("\n")
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

fn rust_fixtures(bindings: &Bindings) -> String {
    let mut records: Vec<(&Row, &Binding)> = Vec::new();
    for row in &bindings.rows {
        let Some(verdict) = row.profiles.get("default") else {
            continue;
        };
        let Some(binding) = verdict.binding.as_ref() else {
            continue;
        };
        if !matches!(
            binding.kind.as_str(),
            "syntax" | "alias" | "function" | "preprocess-alias"
        ) {
            continue;
        }
        records.push((row, binding));
    }
    if records.is_empty() {
        return "[]".to_string();
    }
    let mut out = String::from("[\n");
    for (index, (row, binding)) in records.iter().enumerate() {
        if index > 0 {
            out.push_str(",\n");
        }
        out.push_str("{\n");
        out.push_str(&format!("\"name\": {},\n", json_string(&row.name)));
        out.push_str(&format!("\"kind\": {},\n", json_string(&binding.kind)));
        if binding.parts.is_empty() {
            out.push_str("\"parts\": [],\n");
        } else {
            out.push_str("\"parts\": [\n");
            for (part_index, part) in binding.parts.iter().enumerate() {
                if part_index > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&json_string(part));
            }
            out.push_str("\n],\n");
        }
        out.push_str(&format!("\"target\": {},\n", json_string(&binding.target)));
        out.push_str(&format!("\"arity\": {},\n", binding.arity));
        out.push_str(&format!("\"fixture\": {}\n", json_string(&binding.fixture)));
        out.push('}');
    }
    out.push_str("\n]");
    out
}

// ---------------------------------------------------------------------------
// basic_report.py
// ---------------------------------------------------------------------------

fn report_inventory(inv: &Inventory) {
    let keywords = &inv.keywords;
    let functions = &inv.functions;
    let syntax: Vec<&Keyword> = keywords
        .iter()
        .filter(|entry| entry.status != "directive")
        .collect();
    println!("composite keyword registrations: {}", syntax.len());
    let distinct: HashSet<&str> = syntax.iter().map(|entry| entry.name.as_str()).collect();
    println!("distinct keyword forms: {}", distinct.len());
    println!("registered functions (case-grouped): {}", functions.len());
    let aliases: usize = functions.iter().map(|entry| entry.aliases.len()).sum();
    println!("function aliases (lowercase forms): {aliases}");
    println!(
        "rewrite aliases in convert_multiword_keywords.rs: {}",
        inv.aliases.len()
    );
    println!("compiler directives: {}", inv.directives.len());
    println!("Rhai engine keywords: {}", inv.builtins.len());
    println!(
        "documented pages that claim an unregistered name: {}",
        inv.doc_claims.len()
    );
    for claim in &inv.doc_claims {
        println!(
            "  {} -> botbook/src/04-basic-scripting/{}",
            claim.name, claim.page
        );
    }
    println!("names advertised by get_all_keywords(): {}", inv.advertised.len());
    println!("advertised but NOT registered: {}", inv.documented_only.len());
    for name in &inv.documented_only {
        let used = inv.template_usage.get(name).copied().unwrap_or(0);
        println!("  {name} (statement in {used} .bas files)");
    }
    println!(
        "removed from the catalog as unavailable: {}",
        inv.unavailable.len()
    );
    for entry in &inv.unavailable {
        let alternative = if entry.alternative.is_empty() {
            "no BASIC alternative"
        } else {
            entry.alternative.as_str()
        };
        println!("  {} -> {alternative}", entry.name);
    }
    if !inv.reactivated.is_empty() {
        println!(
            "ERROR: unavailable names that are now registered: {}",
            inv.reactivated.join(", ")
        );
    }
    if !inv.advertised_unavailable.is_empty() {
        println!(
            "ERROR: names both advertised and unavailable: {}",
            inv.advertised_unavailable.join(", ")
        );
    }
    let mut by_category: BTreeMap<String, usize> = BTreeMap::new();
    for keyword in keywords {
        *by_category.entry(keyword.category.clone()).or_insert(0) += 1;
    }
    println!("\ncomposite keywords per category:");
    for (category, count) in &by_category {
        println!("  {category}: {count}");
    }
    let mut by_crate: BTreeMap<String, usize> = BTreeMap::new();
    for keyword in keywords {
        *by_crate.entry(keyword.crate_name.clone()).or_insert(0) += 1;
    }
    println!("\ncomposite keywords per crate:");
    for (crate_name, count) in &by_crate {
        println!("  {crate_name}: {count}");
    }
    let mut first_tokens: BTreeMap<String, usize> = BTreeMap::new();
    for keyword in keywords {
        if let Some(first) = keyword.name.split_whitespace().next() {
            *first_tokens.entry(first.to_string()).or_insert(0) += 1;
        }
    }
    let mut collisions: BTreeMap<String, usize> = BTreeMap::new();
    for (token, count) in &first_tokens {
        if *count > 1 {
            collisions.insert(token.clone(), *count);
        }
    }
    println!(
        "\nfirst tokens shared by more than one registration: {}",
        collisions.len()
    );
    println!("  (Rhai keys custom syntax by first token; only the last registration wins)");
    for (token, count) in &collisions {
        println!("  {token}: {count}");
    }
    let blocks = keywords.iter().filter(|entry| entry.block).count();
    println!("\nblock constructs ($block$): {blocks}");
    let documented = keywords.iter().filter(|entry| !entry.docs.is_empty()).count();
    println!("keywords with a doc page: {documented}");
}

// ---------------------------------------------------------------------------
// Reference rendering (gen_basic_reference.py + catalog_common.insert_toc)
// ---------------------------------------------------------------------------

const GEN_NOTE: &str = "<!-- generated by scripts/gen_basic_reference.py — do not edit by hand -->";
const MAX_PAGE_LINES: usize = 380;
const TOC_TITLE: &str = "## Table of Contents";
const TOC_MIN_WORDS: usize = 2000;
const TOC_MIN_HEADINGS: usize = 3;

fn status_note(status: &str) -> &'static str {
    match status {
        "registered" => "`register_custom_syntax` / `register_fn` exists",
        "alias-of-rewrite" => "rewritten by `convert_multiword_keywords.rs`",
        "directive" => "consumed by the compiler preprocessor, not a runtime syntax",
        "documented-only" => "named by `get_all_keywords()` with no registration",
        _ => "",
    }
}

fn md_cell(text: &str) -> String {
    if text.is_empty() {
        "—".to_string()
    } else {
        text.replace('|', "\\|")
    }
}

fn docs_cell(docs: &str) -> String {
    if docs.is_empty() {
        "—".to_string()
    } else {
        format!("[page]({docs})")
    }
}

fn keyword_source_cell(entry: &Keyword) -> String {
    format!("`{}`", entry.source)
}

fn function_source_cell(entry: &FunctionEntry) -> String {
    let first = entry.sources.first().map(String::as_str).unwrap_or("");
    let more = if entry.sources.len() > 1 {
        format!(" (+{})", entry.sources.len() - 1)
    } else {
        String::new()
    };
    format!("`{first}`{more}")
}

fn keyword_rows(keywords: &[&Keyword]) -> Vec<String> {
    let mut rows = vec![
        "| Keyword | Signature | Status | Source | Docs | Purpose |".to_string(),
        "|---|---|---|---|---|---|".to_string(),
    ];
    for k in keywords {
        rows.push(format!(
            "| `{}` | `{}` | {} | {} | {} | {} |",
            k.name,
            md_cell(&k.signature),
            k.status,
            keyword_source_cell(k),
            docs_cell(&k.docs),
            md_cell(&k.purpose)
        ));
    }
    rows
}

fn function_rows(functions: &[&FunctionEntry]) -> Vec<String> {
    let mut rows = vec![
        "| Function | Aliases | Status | Source | Docs | Purpose |".to_string(),
        "|---|---|---|---|---|---|".to_string(),
    ];
    for f in functions {
        let aliases_join = f
            .aliases
            .iter()
            .map(|alias| format!("`{alias}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let aliases = if aliases_join.is_empty() {
            "—".to_string()
        } else {
            aliases_join
        };
        rows.push(format!(
            "| `{}` | {} | {} | {} | {} | {} |",
            f.name,
            aliases,
            f.status,
            function_source_cell(f),
            docs_cell(&f.docs),
            md_cell(&f.purpose)
        ));
    }
    rows
}

fn page_chunk(rows: Vec<String>, header: &[String]) -> Vec<Vec<String>> {
    let mut chunks = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for row in rows {
        if !current.is_empty() && current.len() + header.len() + 12 > MAX_PAGE_LINES {
            chunks.push(std::mem::take(&mut current));
        }
        current.push(row);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn reference_category_pages(inv: &Inventory) -> BTreeMap<String, String> {
    let mut by_category: BTreeMap<String, Vec<&Keyword>> = BTreeMap::new();
    for keyword in &inv.keywords {
        by_category
            .entry(keyword.category.clone())
            .or_default()
            .push(keyword);
    }
    let mut functions_by_category: BTreeMap<String, Vec<&FunctionEntry>> = BTreeMap::new();
    for function in &inv.functions {
        functions_by_category
            .entry(function.category.clone())
            .or_default()
            .push(function);
    }
    let mut categories: BTreeSet<String> = BTreeSet::new();
    categories.extend(by_category.keys().cloned());
    categories.extend(functions_by_category.keys().cloned());
    let mut pages = BTreeMap::new();
    for category in categories {
        let kw_list = by_category.get(&category).cloned().unwrap_or_default();
        let fn_list = functions_by_category
            .get(&category)
            .cloned()
            .unwrap_or_default();
        let kw_rows = keyword_rows(&kw_list);
        let fn_rows = function_rows(&fn_list);
        let head = vec![
            GEN_NOTE.to_string(),
            String::new(),
            format!("# BASIC keywords: {category}"),
            String::new(),
            "Part of the [generated BASIC reference](./index.md). Status and purpose come from the registration in the source file, never from a hand-written list.".to_string(),
            String::new(),
        ];
        let mut body = vec!["## Keywords".to_string(), String::new()];
        body.extend(kw_rows);
        body.push(String::new());
        body.extend(["## Functions".to_string(), String::new()]);
        body.extend(fn_rows);
        body.push(String::new());
        let parts = page_chunk(body, &head);
        for (index, part) in parts.into_iter().enumerate() {
            let idx = index + 1;
            let name = if idx == 1 {
                format!("{category}.md")
            } else {
                format!("{category}-{idx}.md")
            };
            let title = if idx == 1 {
                format!("# BASIC keywords: {category}")
            } else {
                format!("# BASIC keywords: {category} (part {idx})")
            };
            let mut lines = vec![
                GEN_NOTE.to_string(),
                String::new(),
                title,
                String::new(),
                "Part of the [generated BASIC reference](./index.md). Status and purpose come from the registration in the source file, never from a hand-written list.".to_string(),
                String::new(),
            ];
            lines.extend(part);
            let joined = lines.join("\n");
            pages.insert(name, format!("{}\n", joined.trim_end()));
        }
    }
    pages
}

fn reference_index_page(
    inv: &Inventory,
    pages: &BTreeMap<String, String>,
    bindings: &Bindings,
) -> String {
    let keywords = &inv.keywords;
    let functions = &inv.functions;
    let syntax: Vec<&Keyword> = keywords
        .iter()
        .filter(|entry| entry.status != "directive")
        .collect();
    let distinct: HashSet<&str> = syntax.iter().map(|entry| entry.name.as_str()).collect();
    let mut counts: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    for keyword in keywords {
        counts.entry(keyword.category.clone()).or_insert([0, 0])[0] += 1;
    }
    for function in functions {
        counts.entry(function.category.clone()).or_insert([0, 0])[1] += 1;
    }
    let mut lines: Vec<String> = vec![
        GEN_NOTE.to_string(),
        String::new(),
        "# Generated BASIC Reference".to_string(),
        String::new(),
        "Built from the registrations in `botserver/crates/botbasic_*/src/**` and".to_string(),
        "`botserver/src/basic/keywords/**`, plus the compiler's directive table and".to_string(),
        "rewrite aliases. Regenerate with:".to_string(),
        String::new(),
        "```bash".to_string(),
        "python3 scripts/gen_basic_reference.py            # write the pages".to_string(),
        "python3 scripts/gen_basic_reference.py --check     # fail on drift".to_string(),
        "python3 scripts/gen_basic_reference.py --report    # inventory only".to_string(),
        "```".to_string(),
        String::new(),
        format!(
            "Composite keyword registrations: **{}** ({} distinct forms) · functions: **{}** · rewrite aliases: **{}** · compiler directives: **{}**",
            syntax.len(),
            distinct.len(),
            functions.len(),
            inv.aliases.len(),
            inv.directives.len()
        ),
        String::new(),
        "## Status legend".to_string(),
        String::new(),
        "| Status | Meaning |".to_string(),
        "|---|---|".to_string(),
    ];
    for status in ["registered", "alias-of-rewrite", "directive", "documented-only"] {
        lines.push(format!("| `{status}` | {} |", status_note(status)));
    }
    lines.extend([
        String::new(),
        "## Categories".to_string(),
        String::new(),
        "| Category | Keywords | Functions | Page |".to_string(),
        "|---|---|---|---|".to_string(),
    ]);
    for (category, count) in &counts {
        let prefix = format!("{category}-");
        let exact = format!("{category}.md");
        let names: Vec<&String> = pages
            .keys()
            .filter(|page| {
                (*page).as_str() == exact.as_str() || (*page).starts_with(&prefix)
            })
            .collect();
        let links = names
            .iter()
            .map(|name| {
                let page: &String = *name;
                let stem = page.strip_suffix(".md").unwrap_or(page.as_str());
                format!("[{stem}](./{page})")
            })
            .collect::<Vec<_>>()
            .join(" · ");
        lines.push(format!(
            "| `{category}` | {} | {} | {links} |",
            count[0], count[1]
        ));
    }
    let documented = keywords
        .iter()
        .filter(|entry| !entry.purpose.is_empty())
        .count();
    let documented_fns = functions
        .iter()
        .filter(|entry| !entry.purpose.is_empty())
        .count();
    let builtin_list = inv
        .builtins
        .iter()
        .map(|builtin| format!("`{builtin}`"))
        .collect::<Vec<_>>()
        .join(", ");
    lines.extend([
        String::new(),
        "## Engine-provided keywords".to_string(),
        String::new(),
        "These are Rhai builtins (`convert_while_wend_syntax.rs`), so no registration".to_string(),
        format!("exists and none is needed: {builtin_list}."),
        String::new(),
        "## Purpose coverage".to_string(),
        String::new(),
        "The purpose column is filled from a `//!` module comment or the `///` doc".to_string(),
        format!(
            "comment of the owning function. Today it covers **{documented}/{}**",
            keywords.len()
        ),
        format!(
            "keywords and **{documented_fns}/{}** functions; `—` means the",
            functions.len()
        ),
        "source carries no doc comment, not that the keyword is undocumented here.".to_string(),
        String::new(),
        "## Advertised but not registered".to_string(),
        String::new(),
        "`get_all_keywords()` (`botserver/src/basic/keywords/mod.rs`) lists names that".to_string(),
        "have no `register_custom_syntax`, `register_fn`, directive or rewrite behind".to_string(),
        "them. A name in that list is not proof of implementation; this table is the".to_string(),
        "drift report, not a feature list.".to_string(),
        String::new(),
    ]);
    if inv.documented_only.is_empty() {
        lines.push("None: every advertised name has a registration.".to_string());
    } else {
        lines.extend([
            "| Name | `.bas` files with a statement |".to_string(),
            "|---|---|".to_string(),
        ]);
        for name in &inv.documented_only {
            let used = inv.template_usage.get(name).copied().unwrap_or(0);
            lines.push(format!("| `{name}` | {used} |"));
        }
    }
    lines.extend([
        String::new(),
        "## Verified bindings (default build)".to_string(),
        String::new(),
        "Every advertised spelling, the registration that owns it, the exact".to_string(),
        "arity, the Cargo feature that compiles it and the fixture the Rust".to_string(),
        "adapter test compiles and executes. `verified` means parser acceptance".to_string(),
        "plus a dispatch target; `compile-time-directive` is consumed by".to_string(),
        "`preprocess_basic.rs` and never reaches Rhai; `engine-builtin` comes".to_string(),
        "from Rhai itself. Run `python3 scripts/check_basic_bindings.py` to".to_string(),
        "fail on a missing binding, a wrong argument count or a prefix-only".to_string(),
        "match (a name that only starts a longer registration).".to_string(),
        String::new(),
    ]);
    lines.extend(binding_rows(bindings));
    lines.extend([
        String::new(),
        "## Unavailable (not registered)".to_string(),
        String::new(),
        "`get_unavailable_keywords()` lists verbs that were removed from the catalog".to_string(),
        "because no `register_custom_syntax`, `register_fn`, directive or rewrite".to_string(),
        "executes them. The governance and multi-bot phrases are rejected by the".to_string(),
        "compiler with `E-BAS-0002` before any effect; the rest have no dispatch.".to_string(),
        "The alternative column names the surface to use instead, or says there is".to_string(),
        "no BASIC form.".to_string(),
        String::new(),
    ]);
    if inv.unavailable.is_empty() {
        lines.push("None: every previously unavailable verb is registered.".to_string());
    } else {
        lines.extend([
            "| Verb | Alternative | `.bas` files with a statement |".to_string(),
            "|---|---|---|".to_string(),
        ]);
        for entry in &inv.unavailable {
            let alternative = if entry.alternative.is_empty() {
                "—"
            } else {
                entry.alternative.as_str()
            };
            let used = inv
                .template_usage
                .get(&entry.name)
                .copied()
                .unwrap_or(0);
            lines.push(format!(
                "| `{}` | {alternative} | {used} |",
                entry.name
            ));
        }
    }
    lines.extend([
        String::new(),
        "## See also".to_string(),
        String::new(),
        "- [Keyword overview](./../keywords.md)".to_string(),
        "- [Grammar summary](./grammar-summary.md)".to_string(),
        "- [Hand-written keyword pages](./../keywords.md)".to_string(),
    ]);
    format!("{}\n", lines.join("\n").trim_end())
}

fn reference_grammar_page(inv: &Inventory) -> String {
    let keywords: Vec<&Keyword> = inv
        .keywords
        .iter()
        .filter(|entry| entry.status != "directive")
        .collect();
    let mut blocks: Vec<&Keyword> = keywords
        .iter()
        .copied()
        .filter(|entry| entry.block)
        .collect();
    blocks.sort_by(|a, b| a.signature.cmp(&b.signature));
    let mut first_tokens: BTreeMap<String, Vec<&Keyword>> = BTreeMap::new();
    for keyword in &keywords {
        if let Some(first) = keyword.name.split_whitespace().next() {
            first_tokens
                .entry(first.to_string())
                .or_default()
                .push(*keyword);
        }
    }
    let mut collisions: BTreeMap<String, Vec<&Keyword>> = BTreeMap::new();
    for (token, entries) in &first_tokens {
        if entries.len() > 1 {
            let mut sorted = entries.clone();
            sorted.sort_by(|a, b| a.signature.cmp(&b.signature));
            collisions.insert(token.clone(), sorted);
        }
    }
    let mut lines: Vec<String> = vec![
        GEN_NOTE.to_string(),
        String::new(),
        "# BASIC Grammar Summary (derived)".to_string(),
        String::new(),
        "Everything on this page is derived from the registered syntax arrays and the".to_string(),
        "compiler's own tables. Where the parser has no registration to point at, the".to_string(),
        "fact is absent rather than guessed. The normative statement grammar lives in".to_string(),
        "`botserver/crates/botbasic_compiler/src/syntax_transforms/`.".to_string(),
        String::new(),
        "## Block constructs".to_string(),
        String::new(),
        "A `$block$` placeholder is a statement sequence terminated by the trailing".to_string(),
        "literal tokens of the same registration.".to_string(),
        String::new(),
        "| Form | Source |".to_string(),
        "|---|---|".to_string(),
    ];
    for k in &blocks {
        lines.push(format!("| `{}` | `{}:{}` |", k.signature, k.source, k.line));
    }
    lines.extend([
        String::new(),
        "## Statements grouped by first token".to_string(),
        String::new(),
        "Rhai keys custom syntax by the first token, so this grouping is also the".to_string(),
        "runtime dispatch unit. `$expr$`, `$ident$`, `$string$`, `$int$`, `$bool$`".to_string(),
        "and `$block$` are the only argument forms the registrations use.".to_string(),
        String::new(),
        "| First token | Registered forms |".to_string(),
        "|---|---|".to_string(),
    ]);
    for (token, entries) in &first_tokens {
        let forms: BTreeSet<String> = entries
            .iter()
            .map(|entry| entry.signature.clone())
            .collect();
        let joined = forms
            .into_iter()
            .map(|form| format!("`{form}`"))
            .collect::<Vec<_>>()
            .join("<br>");
        lines.push(format!("| `{token}` | {joined} |"));
    }
    lines.extend([
        String::new(),
        "## First-token collisions".to_string(),
        String::new(),
        "Two registrations sharing a first token overwrite each other in the engine's".to_string(),
        "syntax map: only the last one registered is reachable at runtime. The".to_string(),
        "compiler rewrites the affected forms to function calls; the forms below are".to_string(),
        "the ones that must be checked against `convert_multiword_keywords.rs`.".to_string(),
        String::new(),
        "| First token | Forms |".to_string(),
        "|---|---|".to_string(),
    ]);
    for (token, entries) in &collisions {
        let joined = entries
            .iter()
            .map(|entry| format!("`{}`", entry.signature))
            .collect::<Vec<_>>()
            .join("<br>");
        lines.push(format!("| `{token}` | {joined} |"));
    }
    lines.extend([
        String::new(),
        "## Compiler directives".to_string(),
        String::new(),
        "Directives are consumed by `preprocess_basic.rs`, not by the Rhai engine, and".to_string(),
        "are validated for conflicts in `basic_errors.rs`. Only variants the".to_string(),
        "preprocessor actually handles are listed; the enum's help strings are not".to_string(),
        "runtime syntax.".to_string(),
        String::new(),
        "| Directive | Source |".to_string(),
        "|---|---|".to_string(),
    ]);
    for directive in &inv.directives {
        lines.push(format!(
            "| `{}` | `{}` |",
            directive.name, directive.source
        ));
    }
    lines.extend([
        String::new(),
        "## Rewrite aliases".to_string(),
        String::new(),
        "`convert_multiword_keywords.rs` rewrites these forms into plain function calls".to_string(),
        "before evaluation, which is why a form can be usable without a runtime syntax.".to_string(),
        String::new(),
        "| Written form | Rewritten to | Arguments |".to_string(),
        "|---|---|---|".to_string(),
    ]);
    for alias in &inv.aliases {
        let args = if alias.args.is_empty() {
            "—".to_string()
        } else {
            alias.args.join(", ")
        };
        lines.push(format!(
            "| `{}` | `{}(…)` | {args} |",
            alias.name, alias.function
        ));
    }
    format!("{}\n", lines.join("\n").trim_end())
}

fn heading_id(title: &str) -> String {
    let mut kept = String::new();
    for ch in title.to_lowercase().chars() {
        if ch.is_alphanumeric() || matches!(ch, '_' | '-' | ' ') {
            if ch == ' ' {
                kept.push('-');
            } else {
                kept.push(ch);
            }
        }
    }
    kept
}

fn toc_sections(body: &str) -> Result<Vec<(usize, String, String)>, regex::Error> {
    let section_re = Regex::new(r"^(##|###)\s+(.+?)\s*$")?;
    let mut found = Vec::new();
    let mut fenced = false;
    for line in split_lines(body) {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            if let Some(caps) = section_re.captures(line) {
                let level = caps.get(1).map(|m| m.as_str().len()).unwrap_or(0);
                let title = caps
                    .get(2)
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_default();
                let slug = heading_id(&title);
                found.push((level, title, slug));
            }
        }
    }
    Ok(found)
}

fn insert_toc(body: &str) -> Result<String, regex::Error> {
    if body.contains(TOC_TITLE) || body.split_whitespace().count() <= TOC_MIN_WORDS {
        return Ok(body.to_string());
    }
    let headings = toc_sections(body)?;
    if headings.len() < TOC_MIN_HEADINGS {
        return Ok(body.to_string());
    }
    let lines = split_lines(body);
    let heading_re = Regex::new(r"^#{2,3} ")?;
    let mut insert_at = lines.len();
    let mut fenced = false;
    for (index, line) in lines.iter().enumerate() {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced && heading_re.is_match(line) {
            insert_at = index;
            break;
        }
    }
    let mut block: Vec<String> = vec![TOC_TITLE.to_string(), String::new()];
    let nested = headings.iter().any(|(level, _, _)| *level == 2);
    for (level, title, slug) in &headings {
        let indent = if nested && *level == 3 { "  " } else { "" };
        block.push(format!("{indent}- [{title}](#{slug})"));
    }
    block.push(String::new());
    let mut combined: Vec<String> = Vec::new();
    combined.extend(lines[..insert_at].iter().map(|line| line.to_string()));
    combined.extend(block);
    combined.extend(lines[insert_at..].iter().map(|line| line.to_string()));
    let mut joined = combined.join("\n");
    if body.ends_with('\n') {
        joined.push('\n');
    }
    Ok(joined)
}

fn render_reference(
    repo: &Path,
    inv: &Inventory,
    bindings: Option<&Bindings>,
) -> Result<BTreeMap<PathBuf, String>, Box<dyn Error>> {
    let owned;
    let bindings = match bindings {
        Some(value) => value,
        None => {
            owned = build_bindings(inv, repo)?;
            &owned
        }
    };
    let mut pages = reference_category_pages(inv);
    let index = reference_index_page(inv, &pages, bindings);
    let grammar = reference_grammar_page(inv);
    let out_dir = repo.join(OUT_DIR);
    let mut files = BTreeMap::new();
    let names: Vec<String> = pages.keys().cloned().collect();
    for name in names {
        if let Some(body) = pages.remove(&name) {
            files.insert(out_dir.join(name.as_str()), body);
        }
    }
    files.insert(out_dir.join("index.md"), index);
    files.insert(out_dir.join("grammar-summary.md"), grammar);
    let mut out = BTreeMap::new();
    for (path, body) in files {
        out.insert(path, insert_toc(&body)?);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// basic_governance.py
// ---------------------------------------------------------------------------

const GOVERNANCE_PHRASES: [&str; 4] = [
    "AUDIT LOG",
    "CHECK CONSTRAINTS",
    "REQUIRE APPROVAL",
    "SIMULATE IMPACT",
];
const DIAGNOSTIC_CODE: &str = "E-BAS-0002";
const APPROVAL_STATUSES: [&str; 7] = [
    "pending",
    "approved",
    "rejected",
    "timedout",
    "cancelled",
    "escalated",
    "error",
];

fn compiler_statements(path: &Path) -> Result<HashMap<String, String>, Box<dyn Error>> {
    let text = read_lossy(path)?;
    let block_re = Regex::new(r"(?s)UNAVAILABLE_STATEMENTS[^=]*=\s*&\[(.*?)\n\];")?;
    let Some(block) = block_re.captures(&text) else {
        return Ok(HashMap::new());
    };
    let Some(body) = block.get(1) else {
        return Ok(HashMap::new());
    };
    let pair_re = Regex::new(r#"\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,?\s*\)"#)?;
    let cont_re = Regex::new(r"\\\s+")?;
    let clean = |value: &str| -> String {
        let replaced = cont_re.replace_all(value, " ");
        replaced
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut found = HashMap::new();
    for caps in pair_re.captures_iter(body.as_str()) {
        if let (Some(name), Some(reason)) = (caps.get(1), caps.get(2)) {
            found.insert(clean(name.as_str()), clean(reason.as_str()));
        }
    }
    Ok(found)
}

fn default_compiler_statements() -> Result<HashMap<String, String>, Box<dyn Error>> {
    compiler_statements(&repo_root().join(UNSUPPORTED))
}

fn governance_starts_statement(statement: &str, phrase: &str) -> bool {
    let upper = statement.to_uppercase();
    if !upper.starts_with(phrase) {
        return false;
    }
    let rest: String = upper.chars().skip(phrase.chars().count()).collect();
    match rest.chars().next() {
        None => true,
        Some(ch) => !is_ident(ch),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Diagnostic {
    phrase: String,
    reason: String,
    line: usize,
    code: String,
}

impl Diagnostic {
    fn message(&self) -> String {
        format!(
            "line {}: `{}` is not a registered BASIC statement. {}",
            self.line, self.phrase, self.reason
        )
    }
}

fn diagnose(
    source: &str,
    phrases: Option<&[&str]>,
    reasons: Option<&HashMap<String, String>>,
) -> Result<Option<Diagnostic>, Box<dyn Error>> {
    let wanted: Vec<String> = match phrases {
        Some(list) => list.iter().map(|phrase| normalize_ws_upper(phrase)).collect(),
        None => GOVERNANCE_PHRASES
            .iter()
            .map(|phrase| normalize_ws_upper(phrase))
            .collect(),
    };
    let lookup: HashMap<String, String> = match reasons {
        Some(map) => map.clone(),
        None => default_compiler_statements()?,
    };
    for (index, line) in split_lines(source).into_iter().enumerate() {
        for statement in statements(line) {
            for phrase in &wanted {
                if governance_starts_statement(&statement, phrase) {
                    let reason = lookup
                        .get(phrase)
                        .filter(|value| !value.is_empty())
                        .cloned()
                        .unwrap_or_else(|| {
                            "this phrase has no registration and no runtime dispatch"
                                .to_string()
                        });
                    return Ok(Some(Diagnostic {
                        phrase: phrase.clone(),
                        reason,
                        line: index + 1,
                        code: DIAGNOSTIC_CODE.to_string(),
                    }));
                }
            }
        }
    }
    Ok(None)
}

fn approval_guard_regex() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^IF\s+APPROVAL_IS_APPROVED\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)").ok()
    })
    .as_ref()
}

fn approval_guards(source: &str) -> BTreeSet<String> {
    let mut guarded = BTreeSet::new();
    let Some(re) = approval_guard_regex() else {
        return guarded;
    };
    for line in split_lines(source) {
        for statement in statements(line) {
            if let Some(caps) = re.captures(&statement) {
                if let Some(name) = caps.get(1) {
                    guarded.insert(name.as_str().to_string());
                }
            }
        }
    }
    guarded
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Approval {
    status: String,
    decision: String,
    decided_by: String,
    comments: String,
}

fn approval_map(status: &str, decision: &str, decided_by: &str, comments: &str) -> Approval {
    let value = Approval {
        status: status.to_string(),
        decision: decision.to_string(),
        decided_by: decided_by.to_string(),
        comments: comments.to_string(),
    };
    debug_assert!(!APPROVAL_STATUSES.is_empty());
    debug_assert!(
        value.status.len() <= usize::MAX
            && value.decision.len() <= usize::MAX
            && value.decided_by.len() <= usize::MAX
            && value.comments.len() <= usize::MAX
    );
    value
}

fn approval(status: &str) -> Approval {
    let value = approval_map(status, "pending", "", "");
    debug_assert_eq!(approval_is_approved(&value), status == "approved");
    debug_assert_eq!(approval_is_rejected(&value), status == "rejected");
    debug_assert_eq!(approval_is_pending(&value), status == "pending");
    debug_assert_eq!(approval_is_timed_out(&value), status == "timedout");
    debug_assert_eq!(approval_decision(&value), "pending");
    value
}

fn approval_is_approved(request: &Approval) -> bool {
    request.status == "approved"
}

fn approval_is_rejected(request: &Approval) -> bool {
    request.status == "rejected"
}

fn approval_is_pending(request: &Approval) -> bool {
    request.status == "pending"
}

fn approval_is_timed_out(request: &Approval) -> bool {
    request.status == "timedout"
}

fn approval_decision(request: &Approval) -> String {
    if request.decision.is_empty() {
        "pending".to_string()
    } else {
        request.decision.clone()
    }
}

#[derive(Clone, Debug, Default)]
struct GovernancePolicy {
    approvals: HashMap<String, Approval>,
    constraints: HashMap<String, String>,
}

impl GovernancePolicy {
    fn request(&self, name: &str) -> Approval {
        self.approvals
            .get(name)
            .cloned()
            .unwrap_or_else(|| approval("pending"))
    }

    fn constraint(&self, name: &str) -> String {
        self.constraints
            .get(name)
            .cloned()
            .unwrap_or_else(|| "unknown".to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Event {
    action_id: String,
    kind: String,
    detail: String,
}

#[derive(Debug, Default)]
struct EventRecorder {
    events: Vec<Event>,
    keys: HashSet<(String, String)>,
}

impl EventRecorder {
    fn new() -> Self {
        Self::default()
    }

    fn record(&mut self, action_id: &str, kind: &str, detail: &str) -> bool {
        let key = (action_id.to_string(), kind.to_string());
        if self.keys.contains(&key) {
            return false;
        }
        self.keys.insert(key);
        self.events.push(Event {
            action_id: action_id.to_string(),
            kind: kind.to_string(),
            detail: detail.to_string(),
        });
        if let Some(event) = self.events.last() {
            debug_assert!(
                event.action_id.len() <= usize::MAX
                    && event.kind.len() <= usize::MAX
                    && event.detail.len() <= usize::MAX
            );
        }
        true
    }

    fn of(&self, kind: &str) -> Vec<&Event> {
        self.events
            .iter()
            .filter(|event| event.kind == kind)
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Action {
    id: String,
    label: String,
    approval: Option<String>,
    constraint: Option<String>,
    preview: bool,
    depends_on: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Outcome {
    executed: Vec<String>,
    previewed: Vec<String>,
    refused: Vec<(String, String)>,
    blocked: Vec<(String, String)>,
}

fn execute(action: &Action, recorder: &mut EventRecorder) -> bool {
    let recorded = recorder.record(&action.id, "executed", &action.label);
    if recorded {
        recorder.record(&action.id, "audit", "success");
    }
    recorded
}

fn run_actions(
    actions: &[Action],
    policy: &GovernancePolicy,
    recorder: &mut EventRecorder,
) -> Outcome {
    let mut completed: HashSet<String> = HashSet::new();
    let mut executed = Vec::new();
    let mut previewed = Vec::new();
    let mut refused = Vec::new();
    let mut blocked = Vec::new();
    for action in actions {
        let mut missing: Option<&str> = None;
        for dep in &action.depends_on {
            if !completed.contains(dep) {
                missing = Some(dep.as_str());
                break;
            }
        }
        if let Some(dep) = missing {
            blocked.push((
                action.id.clone(),
                format!("dependency {dep} did not complete"),
            ));
            continue;
        }
        if let Some(approval_name) = &action.approval {
            let request = policy.request(approval_name);
            if !approval_is_approved(&request) {
                refused.push((
                    action.id.clone(),
                    format!("approval {}", request.status),
                ));
                continue;
            }
        }
        if let Some(constraint_name) = &action.constraint {
            let state = policy.constraint(constraint_name);
            if state != "ok" {
                refused.push((action.id.clone(), format!("constraint {state}")));
                continue;
            }
        }
        if action.preview {
            recorder.record(&action.id, "preview", &action.label);
            previewed.push(action.id.clone());
            continue;
        }
        if execute(action, recorder) {
            executed.push(action.id.clone());
        }
        completed.insert(action.id.clone());
    }
    Outcome {
        executed,
        previewed,
        refused,
        blocked,
    }
}

#[derive(Clone, Debug, Default)]
struct Dispatch {
    diagnostic: Option<Diagnostic>,
    outcome: Outcome,
}

fn dispatch(
    source: &str,
    actions: &[Action],
    policy: &GovernancePolicy,
    recorder: &mut EventRecorder,
) -> Result<Dispatch, Box<dyn Error>> {
    if let Some(diagnostic) = diagnose(source, None, None)? {
        return Ok(Dispatch {
            diagnostic: Some(diagnostic),
            outcome: Outcome::default(),
        });
    }
    Ok(Dispatch {
        diagnostic: None,
        outcome: run_actions(actions, policy, recorder),
    })
}

fn governance_report(repo: &Path) -> Result<i32, Box<dyn Error>> {
    let inv = build_inventory(repo)?;
    let reasons = compiler_statements(&repo.join(UNSUPPORTED))?;
    let mut probe_recorder = EventRecorder::new();
    let probe = dispatch("", &[], &GovernancePolicy::default(), &mut probe_recorder)?;
    debug_assert!(probe.diagnostic.is_none());
    debug_assert!(probe.outcome.executed.is_empty());
    debug_assert!(probe.outcome.previewed.is_empty());
    debug_assert!(probe.outcome.refused.is_empty());
    debug_assert!(probe.outcome.blocked.is_empty());
    debug_assert!(probe_recorder.of("").is_empty());
    if let Some(diagnostic) = &probe.diagnostic {
        debug_assert!(!diagnostic.message().is_empty());
        debug_assert!(!diagnostic.code.is_empty());
    }
    debug_assert!(approval_guards("").is_empty());
    let advertised: HashSet<String> = inv
        .advertised
        .iter()
        .map(|name| normalize_ws_upper(name))
        .collect();
    let unavailable: HashSet<String> = inv
        .unavailable
        .iter()
        .map(|entry| normalize_ws_upper(&entry.name))
        .collect();
    let usage = &inv.template_usage;
    println!("profile: offline-python (no cargo, no server, no network)");
    println!("accepted syntax: approval_is_approved(request) and the other approval_* functions");
    println!("refused syntax: the four phrases below, E-BAS-0002 before dispatch");
    println!();
    println!("| Phrase | Classification | Catalog status | Templates |");
    println!("|---|---|---|---|");
    let mut problems: Vec<String> = Vec::new();
    for phrase in GOVERNANCE_PHRASES {
        let mut status = Vec::new();
        status.push(if advertised.contains(phrase) {
            "advertised"
        } else {
            "not advertised"
        });
        status.push(if unavailable.contains(phrase) {
            "unavailable"
        } else {
            "not listed"
        });
        let reason = reasons
            .get(phrase)
            .cloned()
            .unwrap_or_else(|| "no compiler diagnostic found".to_string());
        let reason = if reason.chars().count() > 60 {
            let head: String = reason.chars().take(57).collect();
            format!("{head}...")
        } else {
            reason
        };
        let used = usage.get(phrase).copied().unwrap_or(0);
        println!(
            "| {phrase} | product description ({reason}) | {} | {used} |",
            status.join(", ")
        );
        if !reasons.contains_key(phrase) {
            problems.push(format!("no compiler diagnostic for {phrase}"));
        }
        if advertised.contains(phrase) {
            problems.push(format!("{phrase} is still advertised by get_all_keywords()"));
        }
        if !unavailable.contains(phrase) {
            problems.push(format!("{phrase} is not listed as unavailable"));
        }
    }
    if !problems.is_empty() {
        println!();
        for problem in &problems {
            println!("ERROR: {problem}");
        }
        return Ok(1);
    }
    println!("\nOK: every governance phrase is refused before dispatch and absent from the catalog.");
    Ok(0)
}

// ---------------------------------------------------------------------------
// test_guards.py
// ---------------------------------------------------------------------------

const GUARD_UNIT_DIR: &str = "bottest/tests/unit";
const GUARD_ALLOWLIST: &str = "bottest/tests/unit/guards-allowlist.txt";
const GUARD_MAX_LINES: usize = 450;
const GUARD_RULES: [&str; 4] = [
    "module-registration",
    "ignore-reason",
    "file-size",
    "offline-only",
];
const GUARD_SERVICE_PATTERNS: [&str; 4] = [
    "reqwest::blocking",
    "postgres://",
    "redis://",
    "http://localhost",
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct GuardViolation {
    rule: String,
    path: String,
    line: usize,
    message: String,
}

impl GuardViolation {
    fn key(&self) -> String {
        format!("{}:{}", self.rule, self.path)
    }

    fn render(&self) -> String {
        format!("{}:{}: {}: {}", self.path, self.line, self.rule, self.message)
    }
}

fn guard_rust_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let unit = root.join(GUARD_UNIT_DIR);
    if !unit.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for path in rglob_files(&unit, ".rs")? {
        let rel = path
            .strip_prefix(root)
            .unwrap_or_else(|_| path.as_path())
            .to_path_buf();
        files.push(rel);
    }
    files.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    Ok(files)
}

fn guard_check_registration(root: &Path, files: &[PathBuf]) -> Result<Vec<GuardViolation>, Box<dyn Error>> {
    let mut violations = Vec::new();
    for path in files {
        let file_name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
        if file_name == "mod.rs" {
            continue;
        }
        let parent = match path.parent() {
            Some(parent) => parent,
            None => Path::new(""),
        };
        let parent_mod = parent.join("mod.rs");
        let parent_mod_posix = parent_mod.to_string_lossy().replace('\\', "/");
        let path_posix = path.to_string_lossy().replace('\\', "/");
        if !root.join(&parent_mod).is_file() {
            violations.push(GuardViolation {
                rule: "module-registration".to_string(),
                path: path_posix,
                line: 1,
                message: format!(
                    "parent {parent_mod_posix} is missing; every directory needs a mod.rs"
                ),
            });
            continue;
        }
        let stem = path.file_stem().and_then(|value| value.to_str()).unwrap_or("");
        let declared = format!(r"(?:^|\s)mod\s+{}\s*;", regex::escape(stem));
        let re = Regex::new(&declared)?;
        let mod_text = read_strict(root, &parent_mod)?;
        if !re.is_match(&mod_text) {
            violations.push(GuardViolation {
                rule: "module-registration".to_string(),
                path: path_posix,
                line: 1,
                message: format!(
                    "not declared in {parent_mod_posix}: add `mod {stem};` or delete the file"
                ),
            });
        }
    }
    Ok(violations)
}

fn guard_check_ignores(root: &Path, files: &[PathBuf]) -> Result<Vec<GuardViolation>, Box<dyn Error>> {
    let mut violations = Vec::new();
    let bare = Regex::new(r#"^\s*#\[ignore\]\s*$"#)?;
    let empty = Regex::new(r#"^\s*#\[ignore\s*=\s*""\]\s*$"#)?;
    for path in files {
        let text = read_strict(root, path)?;
        let path_posix = path.to_string_lossy().replace('\\', "/");
        for (index, raw) in split_lines(&text).into_iter().enumerate() {
            let lineno = index + 1;
            if bare.is_match(raw) {
                violations.push(GuardViolation {
                    rule: "ignore-reason".to_string(),
                    path: path_posix.clone(),
                    line: lineno,
                    message: "bare `#[ignore]`; use `#[ignore = \"why it is skipped\"]`"
                        .to_string(),
                });
            } else if empty.is_match(raw) {
                violations.push(GuardViolation {
                    rule: "ignore-reason".to_string(),
                    path: path_posix.clone(),
                    line: lineno,
                    message: "empty ignore reason; document why the test is skipped".to_string(),
                });
            }
        }
    }
    Ok(violations)
}

fn guard_check_sizes(root: &Path, files: &[PathBuf]) -> Result<Vec<GuardViolation>, Box<dyn Error>> {
    let mut violations = Vec::new();
    for path in files {
        let text = read_strict(root, path)?;
        let lines = split_lines(&text).len();
        if lines > GUARD_MAX_LINES {
            violations.push(GuardViolation {
                rule: "file-size".to_string(),
                path: path.to_string_lossy().replace('\\', "/"),
                line: 1,
                message: format!("{lines} lines (limit {GUARD_MAX_LINES}); split it by responsibility"),
            });
        }
    }
    Ok(violations)
}

fn guard_check_offline(root: &Path, files: &[PathBuf]) -> Result<Vec<GuardViolation>, Box<dyn Error>> {
    let mut violations = Vec::new();
    for path in files {
        let text = read_strict(root, path)?;
        let path_posix = path.to_string_lossy().replace('\\', "/");
        for (index, raw) in split_lines(&text).into_iter().enumerate() {
            let lineno = index + 1;
            for needle in GUARD_SERVICE_PATTERNS {
                if raw.contains(needle) {
                    violations.push(GuardViolation {
                        rule: "offline-only".to_string(),
                        path: path_posix.clone(),
                        line: lineno,
                        message: format!(
                            "`{needle}` needs a service or the network; the unit suite must run offline"
                        ),
                    });
                }
            }
        }
    }
    Ok(violations)
}

fn guard_read_allowlist(root: &Path) -> Result<Vec<(String, String, usize)>, Box<dyn Error>> {
    let path = root.join(GUARD_ALLOWLIST);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path)?;
    let mut entries = Vec::new();
    for (index, raw) in split_lines(&text).into_iter().enumerate() {
        let lineno = index + 1;
        let before_comment = raw.split('#').next().unwrap_or("");
        let line = before_comment.trim();
        if line.is_empty() {
            continue;
        }
        let (rule, target) = match line.split_once(':') {
            Some((left, right)) => (left, right),
            None => (line, ""),
        };
        entries.push((rule.trim().to_string(), target.trim().to_string(), lineno));
    }
    Ok(entries)
}

fn run_guards_check(root: &Path, quiet: bool) -> Result<i32, Box<dyn Error>> {
    let files = guard_rust_files(root)?;
    if files.is_empty() {
        eprintln!("error: no Rust files under bottest/tests/unit");
        return Ok(2);
    }
    let mut violations = Vec::new();
    violations.extend(guard_check_registration(root, &files)?);
    violations.extend(guard_check_ignores(root, &files)?);
    violations.extend(guard_check_sizes(root, &files)?);
    violations.extend(guard_check_offline(root, &files)?);
    let allowlist = guard_read_allowlist(root)?;
    let allowed: HashSet<String> = allowlist
        .iter()
        .map(|(rule, target, _)| format!("{rule}:{target}"))
        .collect();
    let unknown: Vec<&(String, String, usize)> = allowlist
        .iter()
        .filter(|entry| !GUARD_RULES.contains(&entry.0.as_str()))
        .collect();
    let reported: Vec<&GuardViolation> = violations
        .iter()
        .filter(|violation| !allowed.contains(&violation.key()))
        .collect();
    let violation_keys: HashSet<String> = violations
        .iter()
        .map(|violation| violation.key())
        .collect();
    let mut stale: Vec<String> = allowed
        .iter()
        .filter(|key| !violation_keys.contains(*key))
        .cloned()
        .collect();
    stale.sort();
    if !quiet {
        for violation in &reported {
            println!("{}", violation.render());
        }
        for entry in &unknown {
            let rule = entry.0.as_str();
            let lineno = entry.2;
            println!(
                "bottest/tests/unit/guards-allowlist.txt:{lineno}: error: unknown rule `{rule}` (expected one of {})",
                GUARD_RULES.join(", ")
            );
        }
        for entry in &stale {
            println!(
                "bottest/tests/unit/guards-allowlist.txt: error: stale allowlist entry `{entry}` no longer matches a violation; the allowlist may only shrink"
            );
        }
    }
    let failures = reported.len() + stale.len() + unknown.len();
    if failures > 0 {
        if !quiet {
            println!(
                "\n{failures} unit-suite policy violation(s) in {} file(s)",
                files.len()
            );
        }
        return Ok(1);
    }
    if !quiet {
        println!(
            "ok: {} unit file(s) satisfy the {} policy rules",
            files.len(),
            GUARD_RULES.len()
        );
    }
    Ok(0)
}

fn guards_self_test() -> Result<i32, Box<dyn Error>> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let tmp = env::temp_dir().join(format!(
        "gb-basic-tools-guards-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&tmp)?;
    let mut failures = 0usize;
    let mut expect = |condition: bool, label: &str| {
        if !condition {
            failures += 1;
            println!("self-test FAILED: {label}");
        }
    };
    let unit = tmp.join(GUARD_UNIT_DIR);
    let area = unit.join("area");
    fs::create_dir_all(&area)?;
    let allowlist = unit.join("guards-allowlist.txt");
    fs::write(unit.join("mod.rs"), "mod area;\n")?;
    fs::write(area.join("mod.rs"), "mod good;\n")?;
    fs::write(area.join("good.rs"), "#[test]\nfn ok() {}\n")?;
    expect(run_guards_check(&tmp, true)? == 0, "clean tree passes");
    fs::write(area.join("orphan.rs"), "#[test]\nfn orphan() {}\n")?;
    expect(
        run_guards_check(&tmp, true)? == 1,
        "unregistered module fails",
    );
    fs::write(area.join("mod.rs"), "mod good;\nmod orphan;\n")?;
    expect(
        run_guards_check(&tmp, true)? == 0,
        "registration fixes the failure",
    );
    fs::write(
        area.join("orphan.rs"),
        "#[ignore]\n#[test]\nfn orphan() { let _ = \"postgres://x\"; }\n",
    )?;
    expect(
        run_guards_check(&tmp, true)? == 1,
        "bare ignore and service call fail",
    );
    fs::write(
        area.join("orphan.rs"),
        "#[ignore = \"needs a browser\"]\n#[test]\nfn orphan() {}\n",
    )?;
    expect(
        run_guards_check(&tmp, true)? == 0,
        "documented ignore passes",
    );
    fs::write(
        &allowlist,
        "file-size:bottest/tests/unit/area/good.rs\n",
    )?;
    expect(
        run_guards_check(&tmp, true)? == 1,
        "stale allowlist entry fails",
    );
    fs::write(&allowlist, "")?;
    fs::write(area.join("big.rs"), "// x\n".repeat(GUARD_MAX_LINES + 1))?;
    fs::write(area.join("mod.rs"), "mod good;\nmod orphan;\nmod big;\n")?;
    expect(run_guards_check(&tmp, true)? == 1, "oversized file fails");
    fs::write(
        &allowlist,
        "file-size:bottest/tests/unit/area/big.rs  # baseline\n",
    )?;
    expect(run_guards_check(&tmp, true)? == 0, "allowlisted debt passes");
    fs::write(
        &allowlist,
        "mystery-rule:bottest/tests/unit/area/good.rs\n",
    )?;
    expect(
        run_guards_check(&tmp, true)? == 1,
        "unknown allowlist rule fails",
    );
    drop(fs::remove_dir_all(&tmp));
    if failures > 0 {
        println!("self-test: {failures} failure(s)");
        return Ok(1);
    }
    println!("self-test: ok");
    Ok(0)
}

// ---------------------------------------------------------------------------
// Inventory JSON + CLI
// ---------------------------------------------------------------------------

fn inventory_json(inv: &Inventory) -> Value {
    let keywords = inv
        .keywords
        .iter()
        .map(|keyword| {
            json!({
                "name": &keyword.name,
                "signature": &keyword.signature,
                "parts": &keyword.parts,
                "crate": &keyword.crate_name,
                "category": &keyword.category,
                "source": &keyword.source,
                "line": keyword.line,
                "purpose": &keyword.purpose,
                "docs": &keyword.docs,
                "block": keyword.block,
                "status": &keyword.status,
            })
        })
        .collect::<Vec<_>>();
    let functions = inv
        .functions
        .iter()
        .map(|function| {
            json!({
                "name": &function.name,
                "aliases": &function.aliases,
                "sources": &function.sources,
                "purpose": &function.purpose,
                "category": &function.category,
                "docs": &function.docs,
                "status": &function.status,
            })
        })
        .collect::<Vec<_>>();
    let aliases = inv
        .aliases
        .iter()
        .map(|alias| {
            json!({
                "name": &alias.name,
                "function": &alias.function,
                "min": alias.min,
                "max": alias.max,
                "args": &alias.args,
            })
        })
        .collect::<Vec<_>>();
    let directives = inv
        .directives
        .iter()
        .map(|directive| json!({"name": &directive.name, "source": &directive.source}))
        .collect::<Vec<_>>();
    let doc_claims = inv
        .doc_claims
        .iter()
        .map(|claim| json!({"name": &claim.name, "page": &claim.page}))
        .collect::<Vec<_>>();
    let unavailable = inv
        .unavailable
        .iter()
        .map(|entry| json!({"name": &entry.name, "alternative": &entry.alternative}))
        .collect::<Vec<_>>();
    let mut usage = serde_json::Map::new();
    for (name, count) in &inv.template_usage {
        usage.insert(name.clone(), json!(*count));
    }
    json!({
        "keywords": keywords,
        "functions": functions,
        "aliases": aliases,
        "directives": directives,
        "builtins": &inv.builtins,
        "doc_claims": doc_claims,
        "advertised": &inv.advertised,
        "documented_only": &inv.documented_only,
        "unavailable": unavailable,
        "reactivated": &inv.reactivated,
        "advertised_unavailable": &inv.advertised_unavailable,
        "template_usage": usage,
    })
}

fn print_usage() {
    println!(
        "basic-tools <subcommand>\n\
         \n\
         Subcommands:\n\
           inventory          JSON inventory of the registered BASIC surface\n\
           report             human-readable inventory report\n\
           bindings           verified binding table (Markdown rows)\n\
           bindings-check     fail when an advertised spelling is not bound\n\
           rust-bindings      generated Rust binding catalog\n\
           rust-fixtures      generated JSON binding fixtures\n\
           reference-check    fail when generated reference pages are stale\n\
           handlers           sorted handler names from the inventory\n\
           governance         offline governance phrase report (basic_governance.py)\n\
           sms                SMS surface guard (basic_sms.py)\n\
           test-guards [--check|--self-test]  offline unit-suite guards\n\
         \n\
         Options:\n\
           -h, --help         show this help"
    );
}

fn run_test_guards_cli(root: &Path, rest: &[String]) -> Result<ExitCode, Box<dyn Error>> {
    let mut self_test = false;
    for arg in rest {
        match arg.as_str() {
            "--check" => {}
            "--self-test" => self_test = true,
            "-h" | "--help" => {
                print_usage();
                return Ok(ExitCode::SUCCESS);
            }
            other => {
                eprintln!("error: unrecognized argument: {other}");
                return Ok(ExitCode::from(2));
            }
        }
    }
    let code = if self_test {
        guards_self_test()?
    } else {
        run_guards_check(root, false)?
    };
    Ok(if code == 0 {
        ExitCode::SUCCESS
    } else if code == 2 {
        ExitCode::from(2)
    } else {
        ExitCode::FAILURE
    })
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let Some(command) = args.next() else {
        print_usage();
        return Ok(ExitCode::from(2));
    };
    let rest: Vec<String> = args.collect();
    let repo = repo_root();
    match command.as_str() {
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(ExitCode::SUCCESS)
        }
        "inventory" | "parse" => {
            let inv = build_inventory(&repo)?;
            println!("{}", inventory_json(&inv));
            Ok(ExitCode::SUCCESS)
        }
        "report" => {
            let inv = build_inventory(&repo)?;
            report_inventory(&inv);
            Ok(ExitCode::SUCCESS)
        }
        "bindings" => {
            let inv = build_inventory(&repo)?;
            let bindings = build_bindings(&inv, &repo)?;
            println!("{}", binding_rows(&bindings).join("\n"));
            Ok(ExitCode::SUCCESS)
        }
        "bindings-check" => {
            let inv = build_inventory(&repo)?;
            let bindings = build_bindings(&inv, &repo)?;
            let mut problems = Vec::new();
            for row in &bindings.rows {
                for profile in ["default", "chat-drive", "gblite", "desktop-local"] {
                    let Some(verdict) = row.profiles.get(profile) else {
                        problems.push(format!("[{profile}] {}: missing profile", row.name));
                        continue;
                    };
                    if failing(row, profile) {
                        let reason = if verdict.reason.is_empty() {
                            String::new()
                        } else {
                            format!(" — {}", verdict.reason)
                        };
                        problems.push(format!(
                            "[{profile}] {}: {}{reason}",
                            row.name, verdict.status
                        ));
                    }
                }
            }
            if problems.is_empty() {
                println!("OK: every advertised spelling is bound in all supported profiles.");
                Ok(ExitCode::SUCCESS)
            } else {
                for problem in &problems {
                    println!("{problem}");
                }
                println!("\n{} BASIC binding problem(s).", problems.len());
                Ok(ExitCode::FAILURE)
            }
        }
        "reference-check" => {
            let inv = build_inventory(&repo)?;
            let files = render_reference(&repo, &inv, None)?;
            let mut stale = Vec::new();
            for (path, body) in &files {
                if !path.is_file() || read_lossy(path)? != body.as_str() {
                    stale.push(rel_posix(path, &repo));
                }
            }
            if stale.is_empty() {
                println!(
                    "OK: {} generated BASIC reference page(s) are current.",
                    files.len()
                );
                Ok(ExitCode::SUCCESS)
            } else {
                let count = stale.len();
                for path in stale {
                    println!("stale: {path}");
                }
                println!("\n{count} generated BASIC reference page(s) are stale.");
                Ok(ExitCode::FAILURE)
            }
        }
        "handlers" => {
            let inv = build_inventory(&repo)?;
            let mut names: Vec<String> = handler_names(&inv).into_iter().collect();
            names.sort();
            for name in names {
                println!("{name}");
            }
            Ok(ExitCode::SUCCESS)
        }
        "rust-bindings" => {
            let inv = build_inventory(&repo)?;
            let bindings = build_bindings(&inv, &repo)?;
            print!("{}", rust_bindings(&bindings));
            Ok(ExitCode::SUCCESS)
        }
        "rust-fixtures" => {
            let inv = build_inventory(&repo)?;
            let bindings = build_bindings(&inv, &repo)?;
            println!("{}", rust_fixtures(&bindings));
            Ok(ExitCode::SUCCESS)
        }
        "governance" | "governance-report" => {
            let code = governance_report(&repo)?;
            Ok(if code == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        "sms" | "sms-audit" => {
            let inv = build_inventory(&repo)?;
            let problems = sms_audit(&inv, &repo)?;
            if !problems.is_empty() {
                for problem in &problems {
                    println!("{problem}");
                }
                println!("\n{} SMS surface problem(s).", problems.len());
                return Ok(ExitCode::FAILURE);
            }
            println!(
                "OK: bare SMS is unavailable; SEND SMS/SEND_SMS rewrite to send_sms(phone, message[, provider][, priority])."
            );
            Ok(ExitCode::SUCCESS)
        }
        "test-guards" => run_test_guards_cli(&repo, &rest),
        other => {
            eprintln!("error: unknown subcommand `{other}`");
            print_usage();
            Ok(ExitCode::from(2))
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn Error>>;

    fn name_set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    // --- test_basic_governance.py -----------------------------------------

    #[test]
    fn governance_every_phrase_is_refused() -> TestResult {
        for phrase in GOVERNANCE_PHRASES {
            let source = format!("{phrase} \"x\"");
            let Some(diagnostic) = diagnose(&source, None, None)? else {
                return Err(format!("{phrase} was not refused").into());
            };
            assert_eq!(diagnostic.code, DIAGNOSTIC_CODE);
            assert_eq!(diagnostic.phrase, phrase);
            assert!(diagnostic
                .message()
                .contains("not a registered BASIC statement"));
            assert!(!diagnostic.reason.trim().is_empty(), "{phrase}");
        }
        Ok(())
    }

    #[test]
    fn governance_compiler_table_carries_a_reason_for_each_phrase() -> TestResult {
        let reasons = default_compiler_statements()?;
        for phrase in GOVERNANCE_PHRASES {
            let Some(reason) = reasons.get(phrase) else {
                return Err(format!("missing compiler diagnostic for {phrase}").into());
            };
            assert!(reason.chars().count() > 20, "{phrase}");
        }
        Ok(())
    }

    #[test]
    fn governance_diagnostic_reports_the_offending_line() -> TestResult {
        let source = "TALK \"hello\"\n\nAUDIT LOG \"done\"";
        let Some(diagnostic) = diagnose(source, None, None)? else {
            return Err("no diagnostic".into());
        };
        assert_eq!(diagnostic.line, 3);
        assert!(diagnostic.message().starts_with("line 3:"));
        Ok(())
    }

    #[test]
    fn governance_inline_then_branch_is_still_a_statement() -> TestResult {
        let source = "IF ready THEN AUDIT LOG \"approved\"";
        let Some(diagnostic) = diagnose(source, None, None)? else {
            return Err("no diagnostic".into());
        };
        assert_eq!(diagnostic.phrase, "AUDIT LOG");
        Ok(())
    }

    #[test]
    fn governance_comments_and_quoted_text_are_not_statements() -> TestResult {
        for source in [
            "' AUDIT LOG is only a comment",
            "REM REQUIRE APPROVAL is only a comment",
            "// SIMULATE IMPACT is only a comment",
            "TALK \"AUDIT LOG\"",
            "TALK \"SIMULATE IMPACT\"",
            "result = CHECK CONSTRAINTS",
            "message = \"REQUIRE APPROVAL\"",
        ] {
            assert!(
                diagnose(source, None, None)?.is_none(),
                "unexpected diagnostic for {source}"
            );
        }
        Ok(())
    }

    #[test]
    fn governance_longer_names_do_not_match() -> TestResult {
        assert!(diagnose("AUDIT LOGS \"x\"", None, None)?.is_none());
        assert!(diagnose("count = CHECK CONSTRAINTS + 1", None, None)?.is_none());
        Ok(())
    }

    #[test]
    fn governance_executable_guard_is_detected() {
        let source = "IF approval_is_approved(transfer_request) THEN\n    CALL \"transfer\"\nEND IF";
        let expected: BTreeSet<String> = ["transfer_request"]
            .into_iter()
            .map(|value| value.to_string())
            .collect();
        assert_eq!(approval_guards(source), expected);
    }

    #[test]
    fn governance_comment_is_not_an_approval() {
        let source = "' REQUIRE APPROVAL\n' IF approval_is_approved(transfer_request) THEN\nCALL \"transfer\"";
        assert!(approval_guards(source).is_empty());
    }

    #[test]
    fn governance_string_literal_is_not_an_approval() {
        let source = "TALK \"IF approval_is_approved(transfer_request) THEN\"";
        assert!(approval_guards(source).is_empty());
    }

    fn governance_policy_approved() -> GovernancePolicy {
        let mut approvals = HashMap::new();
        approvals.insert(
            "transfer_request".to_string(),
            approval_map("approved", "approve", "", ""),
        );
        let mut constraints = HashMap::new();
        constraints.insert("limits".to_string(), "ok".to_string());
        GovernancePolicy {
            approvals,
            constraints,
        }
    }

    fn transfer_action() -> Action {
        Action {
            id: "transfer".to_string(),
            label: "wire".to_string(),
            approval: Some("transfer_request".to_string()),
            ..Action::default()
        }
    }

    fn notify_action(dep: &str) -> Action {
        Action {
            id: "notify".to_string(),
            label: "notify".to_string(),
            depends_on: vec![dep.to_string()],
            ..Action::default()
        }
    }

    #[test]
    fn governance_unsupported_phrase_refuses_before_any_event() -> TestResult {
        let policy = governance_policy_approved();
        let mut recorder = EventRecorder::new();
        let actions = [transfer_action()];
        let result = dispatch(
            "AUDIT LOG \"transfer.done\"\nIF approval_is_approved(transfer_request) THEN",
            &actions,
            &policy,
            &mut recorder,
        )?;
        assert!(result.diagnostic.is_some());
        assert_eq!(result.outcome, Outcome::default());
        assert!(recorder.events.is_empty());
        Ok(())
    }

    #[test]
    fn governance_approved_action_executes_and_audits_once() {
        let policy = governance_policy_approved();
        let mut recorder = EventRecorder::new();
        let outcome = run_actions(&[transfer_action()], &policy, &mut recorder);
        assert_eq!(outcome.executed, vec!["transfer".to_string()]);
        let kinds: Vec<&str> = recorder
            .events
            .iter()
            .map(|event| event.kind.as_str())
            .collect();
        assert_eq!(kinds, vec!["executed", "audit"]);
    }

    #[test]
    fn governance_refusal_cancellation_failure_and_timeout_stop_dependent_work() {
        for status in ["pending", "rejected", "cancelled", "timedout", "error"] {
            let mut recorder = EventRecorder::new();
            let mut approvals = HashMap::new();
            approvals.insert("transfer_request".to_string(), approval(status));
            let policy = GovernancePolicy {
                approvals,
                constraints: HashMap::new(),
            };
            let actions = [transfer_action(), notify_action("transfer")];
            let outcome = run_actions(&actions, &policy, &mut recorder);
            assert!(outcome.executed.is_empty(), "{status}");
            assert_eq!(outcome.refused.len(), 1, "{status}");
            assert_eq!(outcome.blocked.len(), 1, "{status}");
            assert!(recorder.events.is_empty(), "{status}");
        }
    }

    #[test]
    fn governance_constraint_denial_stops_dependent_work() {
        let mut constraints = HashMap::new();
        constraints.insert("limits".to_string(), "denied".to_string());
        let policy = GovernancePolicy {
            approvals: HashMap::new(),
            constraints,
        };
        let mut recorder = EventRecorder::new();
        let transfer = Action {
            id: "transfer".to_string(),
            label: "wire".to_string(),
            constraint: Some("limits".to_string()),
            ..Action::default()
        };
        let outcome = run_actions(&[transfer, notify_action("transfer")], &policy, &mut recorder);
        assert!(outcome.executed.is_empty());
        assert_eq!(
            outcome.refused,
            vec![("transfer".to_string(), "constraint denied".to_string())]
        );
        assert_eq!(outcome.blocked.len(), 1);
        assert!(recorder.events.is_empty());
    }

    #[test]
    fn governance_preview_is_separate_from_execution() {
        let policy = governance_policy_approved();
        let mut recorder = EventRecorder::new();
        let preview = Action {
            id: "impact".to_string(),
            label: "simulate".to_string(),
            preview: true,
            ..Action::default()
        };
        let dependent = Action {
            id: "transfer".to_string(),
            label: "wire".to_string(),
            depends_on: vec!["impact".to_string()],
            ..Action::default()
        };
        let outcome = run_actions(&[preview, dependent], &policy, &mut recorder);
        assert_eq!(outcome.previewed, vec!["impact".to_string()]);
        assert!(outcome.executed.is_empty());
        assert_eq!(outcome.blocked.len(), 1);
        let events: Vec<(&str, &str)> = recorder
            .events
            .iter()
            .map(|event| (event.action_id.as_str(), event.kind.as_str()))
            .collect();
        assert_eq!(events, vec![("impact", "preview")]);
        assert!(recorder.of("audit").is_empty());
    }

    #[test]
    fn governance_retrying_an_action_does_not_duplicate_the_audit_record() {
        let action = transfer_action();
        let mut recorder = EventRecorder::new();
        assert!(execute(&action, &mut recorder));
        assert!(!execute(&action, &mut recorder));
        assert_eq!(recorder.of("executed").len(), 1);
        assert_eq!(recorder.of("audit").len(), 1);
    }

    #[test]
    fn governance_registered_names_exist_in_the_rust_source() -> TestResult {
        let source = read_lossy(
            &repo_root().join(
                "botserver/crates/botbasic_ai/src/keywords/human_approval/to_dynamic.rs",
            ),
        )?;
        for name in [
            "approval_is_approved",
            "approval_is_rejected",
            "approval_is_pending",
            "approval_is_timed_out",
            "approval_decision",
        ] {
            assert!(source.contains(format!("register_fn(\"{name}\"").as_str()), "{name}");
        }
        Ok(())
    }

    #[test]
    fn governance_predicates_match_the_registered_status_strings() {
        let approved = approval_map("approved", "approve", "", "");
        assert!(approval_is_approved(&approved));
        assert!(!approval_is_rejected(&approved));
        assert!(!approval_is_pending(&approved));
        assert!(!approval_is_timed_out(&approved));
        assert_eq!(approval_decision(&approved), "approve");
        assert!(approval_is_rejected(&approval("rejected")));
        assert!(approval_is_pending(&approval("pending")));
        assert!(approval_is_timed_out(&approval("timedout")));
        assert_eq!(approval_decision(&approval("pending")), "pending");
    }

    // --- test_basic_sms.py ------------------------------------------------

    #[test]
    fn sms_bare_sms_is_a_statement() {
        let result = inspect_sms("SMS phone, message\n");
        assert_eq!(
            result.bare,
            vec![(1, "SMS phone, message".to_string())]
        );
        let result = inspect_sms("IF ready THEN SMS phone, message\n");
        assert_eq!(result.bare.len(), 1);
    }

    #[test]
    fn sms_send_forms_are_not_bare() {
        for source in [
            "SEND SMS phone, message\n",
            "SEND_SMS phone, message\n",
            "result = SEND SMS phone, message\n",
        ] {
            let result = inspect_sms(source);
            assert!(result.bare.is_empty(), "{source}");
            assert_eq!(result.send.len(), 1, "{source}");
        }
    }

    #[test]
    fn sms_comments_and_literals_are_ignored() {
        for source in [
            "' SEND SMS phone, message\n",
            "REM SMS phone, message\n",
            "TALK \"SEND SMS phone, message\"\n",
            "msg = \"SMS phone, message\"\n",
        ] {
            let result = inspect_sms(source);
            assert!(result.bare.is_empty(), "{source}");
            assert!(result.send.is_empty(), "{source}");
            assert!(!result.ignored.is_empty(), "{source}");
        }
    }

    #[test]
    fn sms_identifiers_are_not_keywords() {
        for source in ["WITH sms\n", "SAVE \"sms_log.csv\", sms\n", "SMS_LOG = 1\n"] {
            let result = inspect_sms(source);
            assert!(result.bare.is_empty(), "{source}");
            assert!(result.send.is_empty(), "{source}");
        }
    }

    #[test]
    fn sms_inside_a_longer_keyword_is_not_bare() {
        let result = inspect_sms("SEND_SMS_LOG phone, message\n");
        assert!(result.bare.is_empty());
        assert!(result.send.is_empty());
    }

    #[test]
    fn sms_registered_arities_are_counted() -> TestResult {
        for (source, expected) in [
            ("SEND SMS phone, message\n", 2usize),
            ("SEND SMS phone, message, priority\n", 3),
            ("SEND SMS phone, message, provider, priority\n", 4),
            ("SEND SMS \"+15551234567\", \"hi, there\"\n", 2),
            ("SEND SMS phone\n", 1),
            ("SEND SMS phone,\n", 1),
            ("SEND SMS a, b, c, d, e\n", 5),
        ] {
            let result = inspect_sms(source);
            let Some(first) = result.send.first() else {
                return Err(format!("no send match for {source}").into());
            };
            assert_eq!(first.2, expected, "{source}");
        }
        Ok(())
    }

    #[test]
    fn sms_message_commas_stay_inside_the_literal() -> TestResult {
        let result = inspect_sms("SEND SMS \"+1555\", \"a, b, c\"\n");
        let Some(first) = result.send.first() else {
            return Err("no send match".into());
        };
        assert_eq!(first.2, 2);
        Ok(())
    }

    #[test]
    fn sms_catalog_and_rewrite_agree() -> TestResult {
        let repo = repo_root();
        let inv = build_inventory(&repo)?;
        assert_eq!(sms_audit(&inv, &repo)?, Vec::<String>::new());
        Ok(())
    }

    #[test]
    fn sms_bare_sms_has_an_explicit_alternative() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let Some(entry) = inv
            .unavailable
            .iter()
            .find(|entry| normalize(&entry.name) == "SMS")
        else {
            return Err("SMS not listed unavailable".into());
        };
        assert_eq!(normalize(&entry.alternative), "SEND SMS PHONE, MESSAGE");
        Ok(())
    }

    #[test]
    fn sms_model_signature_uses_positional_arguments() -> TestResult {
        let repo = repo_root();
        let text = read_lossy(&repo.join(REFERENCE))?;
        assert!(text.contains("SEND SMS \"+5511999999999\", \"text\""));
        let form_re = Regex::new(r##"(?s)\(\s*"SEND SMS"\s*,\s*r#"(.*?)"#\s*\)"##)?;
        let Some(form) = form_re.captures(&text) else {
            return Err("model reference lacks SEND SMS form".into());
        };
        let Some(captured) = form.get(1) else {
            return Err("empty SEND SMS form".into());
        };
        let bad_words = Regex::new(r"\b(TO|MESSAGE)\b")?;
        assert!(!bad_words.is_match(captured.as_str()));
        Ok(())
    }

    // --- test_basic_statements.py ----------------------------------------

    #[test]
    fn statements_comment_styles_are_not_statements() {
        for source in [
            "' AUDIT LOG \"only a comment\"",
            "REM TRANSFER CONVERSATION",
            "// REQUIRE APPROVAL",
        ] {
            assert!(!uses_statement(source, "AUDIT LOG"), "{source}");
            assert!(!uses_statement(source, "TRANSFER CONVERSATION"), "{source}");
            assert!(!uses_statement(source, "REQUIRE APPROVAL"), "{source}");
        }
    }

    #[test]
    fn statements_quoted_text_is_not_a_statement() {
        let source = "TALK \"AUDIT LOG and TRANSFER CONVERSATION are not calls\"";
        assert!(!uses_statement(source, "AUDIT LOG"));
        assert!(!uses_statement(source, "TRANSFER CONVERSATION"));
        assert!(!uses_statement("TALK \"IF ready THEN AUDIT LOG\"", "AUDIT LOG"));
        assert!(!uses_statement(
            "BROADCAST \"TO BOTS\"",
            "BROADCAST TO BOTS"
        ));
    }

    #[test]
    fn statements_longer_keyword_names_do_not_match() {
        assert!(!uses_statement("AUDIT LOGS \"x\"", "AUDIT LOG"));
        assert!(!uses_statement(
            "TRANSFER CONVERSATIONS",
            "TRANSFER CONVERSATION"
        ));
    }

    #[test]
    fn statements_expression_use_is_not_a_statement() {
        for source in [
            "result = AUDIT LOG",
            "TALK str(REQUIRE APPROVAL)",
            "count = CHECK CONSTRAINTS + 1",
        ] {
            assert!(!uses_statement(source, "AUDIT LOG"));
            assert!(!uses_statement(source, "REQUIRE APPROVAL"));
            assert!(!uses_statement(source, "CHECK CONSTRAINTS"));
        }
    }

    #[test]
    fn statements_real_statements_match_case_insensitively() {
        assert!(uses_statement("audit log \"user.login\"", "AUDIT LOG"));
        assert!(uses_statement(
            "Transfer Conversation To \"billing\"",
            "TRANSFER CONVERSATION"
        ));
    }

    #[test]
    fn statements_inline_then_branch_is_a_statement() {
        assert!(uses_statement("IF ready THEN AUDIT LOG \"ok\"", "AUDIT LOG"));
    }

    #[test]
    fn statements_single_recipient_transfer_is_not_a_broadcast() {
        assert!(!uses_statement(
            "TRANSFER TO HUMAN",
            "TRANSFER CONVERSATION"
        ));
        assert!(!uses_statement(
            "BROADCAST \"msg\" TO recipients",
            "BROADCAST TO BOTS"
        ));
        assert!(!uses_statement(
            "BROADCAST \"msg\" TO BOTS_EXTRA",
            "BROADCAST TO BOTS"
        ));
        assert!(!uses_statement(
            "BROADCAST \"TO BOTS\" TO recipients",
            "BROADCAST TO BOTS"
        ));
    }

    #[test]
    fn statements_multi_bot_broadcast_is_detected_on_its_own() {
        for source in [
            "BROADCAST \"maintenance\" TO BOTS",
            "broadcast \"maintenance\" to bots",
            "IF ready THEN BROADCAST \"maintenance\" TO BOTS",
            "BROADCAST \"maintenance\" TO BOTS ' trailing comment",
        ] {
            assert!(
                uses_statement(source, "BROADCAST TO BOTS"),
                "{source}"
            );
        }
        assert!(uses_statement(
            "TRANSFER CONVERSATION TO \"billing\"",
            "TRANSFER CONVERSATION"
        ));
        assert!(!uses_statement(
            "TALK \"BROADCAST TO BOTS\"",
            "BROADCAST TO BOTS"
        ));
    }

    #[test]
    fn statements_only_handled_directives_are_listed() -> TestResult {
        let repo = repo_root();
        let compiler = repo.join(COMPILER_SRC);
        let directives = parse_directives(&compiler, &repo)?;
        let names: BTreeSet<String> = directives.iter().map(|entry| entry.name.clone()).collect();
        let expected = name_set(&[
            "SET SCHEDULE",
            "ON EVENT",
            "ON UPDATE OF",
            "WEBHOOK",
            "USE WEBSITE",
        ]);
        assert_eq!(names, expected);
        assert!(!names.contains("Agenda execução do script por cron"));
        assert!(!names.contains("ON CHANGE"));
        for entry in &directives {
            assert!(repo.join(&entry.source).is_file(), "{}", entry.source);
        }
        Ok(())
    }

    // --- test_basic_tool_forms.py ----------------------------------------

    #[test]
    fn tool_forms_add_tool_is_unavailable_not_advertised() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let advertised: BTreeSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
        let Some(entry) = inv
            .unavailable
            .iter()
            .find(|entry| normalize(&entry.name) == "ADD TOOL")
        else {
            return Err("ADD TOOL is not listed unavailable".into());
        };
        assert!(!advertised.contains("ADD TOOL"));
        assert!(entry.alternative.contains("USE TOOL"));
        assert!(entry.alternative.contains("never had a registration"));
        Ok(())
    }

    #[test]
    fn tool_forms_use_tool_stays_advertised_and_handled() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let advertised: HashSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
        let handlers = handler_names(&inv);
        assert!(advertised.contains("USE TOOL"));
        assert!(handlers.contains("USE TOOL"));
        Ok(())
    }

    #[test]
    fn tool_forms_no_shipped_template_uses_the_retired_statement() -> TestResult {
        let repo = repo_root();
        let templates = repo.join(TEMPLATES);
        let retired = template_usage(&templates, &name_set(&["ADD TOOL"]))?;
        assert!(retired.is_empty());
        let registered = template_usage(&templates, &name_set(&["USE TOOL"]))?;
        assert!(
            registered.get("USE TOOL").copied().unwrap_or(0) >= 20,
            "the migrated start.bas files must keep USE TOOL"
        );
        Ok(())
    }

    #[test]
    fn tool_forms_compiler_rejects_add_tool_before_the_rewriter() -> TestResult {
        let repo = repo_root();
        let text = read_lossy(&repo.join(UNSUPPORTED))?;
        let table_re = Regex::new(r"(?s)UNAVAILABLE_STATEMENTS[^=]*=\s*&\[(.*?)\n\];")?;
        let Some(table) = table_re.captures(&text) else {
            return Err("cannot read UNAVAILABLE_STATEMENTS".into());
        };
        let body = table.get(1).map(|m| m.as_str()).unwrap_or("");
        let add_re = Regex::new(r#""ADD TOOL"\s*,"#)?;
        assert!(add_re.is_match(body));
        let Some((_, after)) = body.split_once("\"ADD TOOL\"") else {
            return Err("ADD TOOL entry missing".into());
        };
        assert!(after.contains("USE TOOL"));
        let preprocess = read_lossy(&repo.join(PREPROCESS))?;
        let Some(diagnose_at) = preprocess.find("unsupported_syntax::diagnose(source)") else {
            return Err("diagnose is not wired into preprocessing".into());
        };
        let Some(rewrite_at) = preprocess.find("convert_multiword_keywords") else {
            return Err("rewrite stage is missing".into());
        };
        assert!(
            diagnose_at < rewrite_at,
            "ADD TOOL must be rejected before the rewrite table can alias it"
        );
        Ok(())
    }

    #[test]
    fn tool_forms_rewriter_keeps_use_tool_and_never_add_tool() -> TestResult {
        let text = read_lossy(&repo_root().join(ALIASES))?;
        assert!(text.contains("r#\"USE\\s+TOOL\"#"));
        assert!(!text.contains("r#\"ADD\\s+TOOL\"#"));
        Ok(())
    }

    #[test]
    fn tool_forms_missing_tool_fixtures_record_both_behaviours() -> TestResult {
        let repo = repo_root();
        let fixtures = repo.join("scripts/tests/fixtures/basic");
        let add_count = template_usage(&fixtures, &name_set(&["ADD TOOL"]))?
            .get("ADD TOOL")
            .copied()
            .unwrap_or(0);
        assert_eq!(add_count, 1);
        let use_count = template_usage(&fixtures, &name_set(&["USE TOOL"]))?
            .get("USE TOOL")
            .copied()
            .unwrap_or(0);
        assert_eq!(use_count, 1);
        let source = read_lossy(
            &repo.join("botserver/crates/botbasic_ai/src/keywords/use_tool.rs"),
        )?;
        assert!(source.contains("is not available. .mcp.json file not found."));
        Ok(())
    }

    // --- test_basic_reference.py -----------------------------------------

    #[test]
    fn reference_issue_3567_governance_verbs_are_unavailable() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let unavailable: HashSet<String> = inv
            .unavailable
            .iter()
            .map(|entry| normalize(&entry.name))
            .collect();
        let advertised: HashSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
        for name in [
            "AUDIT LOG",
            "CHECK CONSTRAINTS",
            "REQUIRE APPROVAL",
            "SIMULATE IMPACT",
        ] {
            let key = normalize(name);
            assert!(unavailable.contains(&key), "#3567: {name} is not listed");
            assert!(!advertised.contains(&key), "#3567: {name} is advertised");
        }
        Ok(())
    }

    #[test]
    fn reference_issue_3568_multi_bot_verbs_are_unavailable() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let unavailable: HashSet<String> = inv
            .unavailable
            .iter()
            .map(|entry| normalize(&entry.name))
            .collect();
        let advertised: HashSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
        for name in ["BROADCAST TO BOTS", "TRANSFER CONVERSATION"] {
            let key = normalize(name);
            assert!(unavailable.contains(&key), "#3568: {name} is not listed");
            assert!(!advertised.contains(&key), "#3568: {name} is advertised");
        }
        Ok(())
    }

    #[test]
    fn reference_issue_3569_on_change_is_unavailable() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let unavailable: HashSet<String> = inv
            .unavailable
            .iter()
            .map(|entry| normalize(&entry.name))
            .collect();
        let advertised: HashSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
        let key = normalize("ON CHANGE");
        assert!(unavailable.contains(&key), "#3569: ON CHANGE is not listed");
        assert!(!advertised.contains(&key), "#3569: ON CHANGE is advertised");
        Ok(())
    }

    #[test]
    fn reference_unavailable_names_are_not_runtime_directives() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let directives: HashSet<String> = inv
            .directives
            .iter()
            .map(|entry| normalize(&entry.name))
            .collect();
        assert!(!directives.contains("ON CHANGE"));
        assert!(!directives.contains("ON EMAIL FROM"));
        for consumed in [
            "SET SCHEDULE",
            "ON EVENT",
            "ON UPDATE OF",
            "WEBHOOK",
            "USE WEBSITE",
        ] {
            assert!(directives.contains(consumed), "{consumed}");
        }
        Ok(())
    }

    #[test]
    fn reference_proven_messaging_forms_stay_available() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let advertised: HashSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
        assert!(advertised.contains("BROADCAST"));
        assert!(advertised.contains("TRANSFER TO HUMAN"));
        assert!(!advertised.contains("BROADCAST TO BOTS"));
        assert!(!advertised.contains("TRANSFER CONVERSATION"));
        Ok(())
    }

    #[test]
    fn reference_every_generated_source_path_exists() -> TestResult {
        let repo = repo_root();
        let inv = build_inventory(&repo)?;
        let mut sources: BTreeSet<String> = BTreeSet::new();
        for entry in &inv.keywords {
            sources.insert(entry.source.clone());
        }
        for entry in &inv.directives {
            sources.insert(entry.source.clone());
        }
        for entry in &inv.functions {
            for source in &entry.sources {
                sources.insert(source.clone());
            }
        }
        let missing: Vec<String> = sources
            .into_iter()
            .filter(|source| !repo.join(source).is_file())
            .collect();
        assert!(
            missing.is_empty(),
            "generated reference points at missing files: {missing:?}"
        );
        Ok(())
    }

    #[test]
    fn reference_generated_pages_are_current() -> TestResult {
        let repo = repo_root();
        let inv = build_inventory(&repo)?;
        let files = render_reference(&repo, &inv, None)?;
        let mut stale = Vec::new();
        for (path, body) in &files {
            if !path.is_file() {
                stale.push(path.to_string_lossy().to_string());
                continue;
            }
            if read_lossy(path)? != body.as_str() {
                stale.push(path.to_string_lossy().to_string());
            }
        }
        assert!(
            stale.is_empty(),
            "run python3 scripts/gen_basic_reference.py: {stale:?}"
        );
        Ok(())
    }

    // --- test_basic_unavailable.py ---------------------------------------

    fn unavailable_groups() -> Vec<(u32, Vec<&'static str>)> {
        vec![
            (
                3563,
                vec![
                    "SECURITY TOOL STATUS",
                    "SECURITY RUN SCAN",
                    "SECURITY GET REPORT",
                    "SECURITY UPDATE DEFINITIONS",
                    "SECURITY START SERVICE",
                    "SECURITY STOP SERVICE",
                    "SECURITY INSTALL TOOL",
                    "SECURITY HARDENING SCORE",
                ],
            ),
            (3564, vec!["BOT REFLECTION", "USER FACTS"]),
            (3565, vec!["USE MCP", "MCP LIST TOOLS", "MCP INVOKE"]),
            (
                3566,
                vec![
                    "AUTO TASK",
                    "PLAN START",
                    "PLAN END",
                    "OPTION A OR B",
                    "DECIDE",
                ],
            ),
        ]
    }

    #[test]
    fn unavailable_removed_verbs_are_listed_as_unavailable() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let unavailable: HashSet<String> = inv
            .unavailable
            .iter()
            .map(|entry| normalize(&entry.name))
            .collect();
        for (issue, names) in unavailable_groups() {
            for name in names {
                assert!(
                    unavailable.contains(&normalize(name)),
                    "#{issue}: {name} is neither advertised nor listed as unavailable"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn unavailable_removed_verbs_are_not_advertised() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        let advertised: HashSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
        for (issue, names) in unavailable_groups() {
            for name in names {
                assert!(
                    !advertised.contains(&normalize(name)),
                    "#{issue}: {name} is advertised but has no registration"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn unavailable_every_unavailable_verb_names_an_alternative() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        for entry in &inv.unavailable {
            assert!(
                !entry.alternative.trim().is_empty(),
                "{} was removed without naming the registered surface to use",
                entry.name
            );
        }
        Ok(())
    }

    #[test]
    fn unavailable_list_is_shrink_only() -> TestResult {
        let inv = build_inventory(&repo_root())?;
        assert!(inv.reactivated.is_empty(), "a verb is registered again; move it back into get_all_keywords() and delete the get_unavailable_keywords() entry");
        assert!(
            inv.advertised_unavailable.is_empty(),
            "a name cannot be both advertised and unavailable"
        );
        Ok(())
    }

    #[test]
    fn unavailable_security_helpers_register_no_rhai_syntax() -> TestResult {
        let repo = repo_root();
        let source = read_lossy(
            &repo.join("botserver/crates/botbasic_system/src/keywords/security_protection.rs"),
        )?;
        assert!(source.contains("pub fn register_security_keywords("));
        assert!(!source.contains("register_custom_syntax"));
        assert!(!source.contains("register_fn("));
        Ok(())
    }

    #[test]
    fn unavailable_mcp_modules_register_no_rhai_syntax() -> TestResult {
        let repo = repo_root();
        let base = repo.join("botserver/crates/botbasic_ai/src/keywords");
        for module in ["mcp_client", "mcp_directory"] {
            let files = rglob_files(&base.join(module), ".rs")?;
            assert!(!files.is_empty(), "{module} has no sources");
            for path in files {
                let source = read_lossy(&path)?;
                let label = rel_posix(&path, &repo);
                assert!(!source.contains("register_custom_syntax"), "{label}");
                assert!(!source.contains("register_fn("), "{label}");
            }
        }
        Ok(())
    }

    #[test]
    fn unavailable_reflection_registration_is_wired() -> TestResult {
        let repo = repo_root();
        let source = read_lossy(
            &repo.join("botserver/crates/botbasic_ai/src/keywords/mod.rs"),
        )?;
        assert!(source.contains("agent_reflection::register_reflection_keywords"));
        Ok(())
    }

    // --- test_guards.py self-test ----------------------------------------

    #[test]
    fn guards_self_test_passes() -> TestResult {
        assert_eq!(guards_self_test()?, 0);
        Ok(())
    }
}




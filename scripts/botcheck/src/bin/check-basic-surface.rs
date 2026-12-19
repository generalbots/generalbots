//! Deterministic guard: every advertised BASIC form has a handler.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;

const PHANTOM_STATEMENTS: [(&str, &str); 5] = [
    ("ADD TOOL", "USE TOOL"),
    ("SMS", "SEND SMS"),
    (
        "GET HTTP",
        "POST/PUT/PATCH `url`, data or DELETE HTTP",
    ),
    ("POST HTTP", "POST `url`, data"),
    ("PUT HTTP", "PUT `url`, data"),
];
const UNWIRED_REGISTRATIONS: [&str; 1] = ["CREATE SITE"];
const REQUIRED_FORMS: [(&str, &str); 5] = [
    ("USE TOOL", "keyword"),
    ("SEND SMS", "keyword"),
    ("SAVE FROM UNSTRUCTURED", "keyword"),
    ("POST", "keyword"),
    ("PUT", "keyword"),
];
const BARE_SMS: &str = "SMS";
const SEND_SMS: &str = "SEND SMS";
const SEND_SMS_UNDERSCORE: &str = "SEND_SMS";
const SMS_MIN_ARGS: usize = 2;
const SMS_MAX_ARGS: usize = 4;
const SMS_ARGS: [&str; 4] = ["phone", "message", "provider", "priority"];
const SMS_ALTERNATIVE: &str = "SEND SMS phone, message";
const KEYWORDS_MOD: &str = "botserver/src/basic/keywords/mod.rs";
const REFERENCE: &str = "botserver/src/basic/keywords/keyword_reference.rs";
const UNSUPPORTED: &str =
    "botserver/crates/botbasic_compiler/src/unsupported_syntax.rs";
const ALIASES: &str = "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs";
const BUILTINS: &str =
    "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_while_wend_syntax.rs";
const COMPILER_SRC: &str = "botserver/crates/botbasic_compiler/src";
const TEMPLATES: &str = "bottemplates";
const DOCS: &str = "botbook/src/04-basic-scripting";

const CATEGORY_RULES: &[(&str, &str)] = &[
    ("http_operations", "http"), ("graphql", "http"), ("web_data", "http"),
    ("/http", "http"), ("api_tool", "http"), ("rest", "http"),
    ("file_ops", "files"), ("document_text", "files"), ("drive", "files"),
    ("pdf", "files"), ("office", "files"), ("shortcut", "files"),
    ("use_kb", "kb"), ("think_kb", "kb"), ("clear_kb", "kb"),
    ("kb_statistics", "kb"), ("knowledge", "kb"), ("episodic_memory", "kb"),
    ("enhanced_memory", "kb"), ("remember", "kb"), ("/search", "kb"),
    ("save_from_unstructured", "kb"),
    ("multimodal", "media"), ("video", "media"), ("qrcode", "media"),
    ("face_api", "media"), ("speech", "media"), ("image", "media"),
    ("social", "social"), ("sms", "social"), ("send_mail", "social"),
    ("send_template", "social"), ("universal_messaging", "social"),
    ("messaging", "social"),
    ("agent_reflection", "agent"), ("orchestration", "agent"),
    ("workflow", "agent"), ("mcp", "agent"), ("delegate", "agent"),
    ("human_approval", "agent"), ("model_routing", "agent"),
    ("llm", "agent"), ("chatbot", "agent"),
    ("banking", "industry"), ("kyc", "industry"), ("inventory", "industry"),
    ("m365", "industry"), ("products", "industry"), ("xrm", "industry"),
    ("lead_scoring", "industry"), ("attendant", "industry"),
    ("for_next", "control"), ("switch_case", "control"),
    ("procedures", "control"), ("errors", "control"), ("wait", "control"),
    ("dag", "control"),
    ("talk", "dialog"), ("hear", "dialog"), ("print", "dialog"),
    ("set_context", "dialog"), ("set_user", "dialog"),
];

struct Keyword {
    name: String,
    signature: String,
    parts: Vec<String>,
    category: String,
    source: String,
    line: usize,
}

struct Function {
    name: String,
    aliases: Vec<String>,
    sources: Vec<String>,
}

struct Alias {
    name: String,
    function: String,
    min: usize,
    max: usize,
    args: Vec<String>,
}

struct Directive {
    name: String,
    source: String,
}

struct Unavailable {
    name: String,
    alternative: String,
}

struct Inventory {
    keywords: Vec<Keyword>,
    functions: Vec<Function>,
    aliases: Vec<Alias>,
    directives: Vec<Directive>,
    builtins: Vec<String>,
    advertised: Vec<String>,
    documented_only: Vec<String>,
    unavailable: Vec<Unavailable>,
    reactivated: Vec<String>,
    advertised_unavailable: Vec<String>,
    template_usage: HashMap<String, usize>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_lossy(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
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
        return rest.is_empty()
            || !rest
                .chars()
                .next()
                .is_some_and(is_ident);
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
    let upper: Vec<char> = code
        .iter()
        .map(|ch| ch.to_ascii_uppercase())
        .collect();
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
    let phrase = name
        .to_uppercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for line in split_lines(source) {
        for statement in statements(line) {
            if matches_statement(&statement, &phrase) {
                return true;
            }
        }
    }
    false
}

fn template_usage(templates: &Path, names: &HashSet<String>) -> io::Result<HashMap<String, usize>> {
    let mut counts = HashMap::new();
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

fn parse_unavailable(keywords_mod: &Path, unsupported: &Path) -> Result<Vec<Unavailable>, Box<dyn Error>> {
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
        unique
            .entry(key)
            .or_insert_with(|| clean(&alternative));
    }
    Ok(unique
        .into_iter()
        .map(|(name, alternative)| Unavailable { name, alternative })
        .collect())
}

fn source_files(repo: &Path) -> io::Result<Vec<PathBuf>> {
    let crates = repo.join("botserver/crates");
    let local = repo.join("botserver/src/basic/keywords");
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

fn parse_registrations(repo: &Path) -> Result<Vec<Keyword>, Box<dyn Error>> {
    let custom_re = Regex::new(r"register_custom_syntax(?:_with_state_raw)?\s*\(")?;
    let body_re = Regex::new(r#"register_body_request\(\s*engine\s*,\s*"(?P<kw>[A-Z]+)"\s*,"#)?;
    let mut found = Vec::new();
    for path in source_files(repo)? {
        let text = read_lossy(&path)?;
        let category = categorize(&path);
        let source = rel_posix(&path, repo);
        for matched in custom_re.find_iter(&text) {
            let parts = array_strings(&text, matched.end());
            if parts.is_empty() {
                continue;
            }
            let (name, signature) = form_name(&parts);
            if name.is_empty() {
                continue;
            }
            let line = text[..matched.start()].matches('\n').count() + 1;
            found.push(Keyword {
                name,
                signature,
                parts,
                category: category.clone(),
                source: source.clone(),
                line,
            });
        }
        for caps in body_re.captures_iter(&text) {
            let Some(kw) = caps.name("kw") else {
                continue;
            };
            let parts = vec![
                kw.as_str().to_string(),
                "$expr$".to_string(),
                ",".to_string(),
                "$expr$".to_string(),
            ];
            let (name, signature) = form_name(&parts);
            let Some(whole) = caps.get(0) else {
                continue;
            };
            let line = text[..whole.start()].matches('\n').count() + 1;
            found.push(Keyword {
                name,
                signature,
                parts,
                category: category.clone(),
                source: source.clone(),
                line,
            });
        }
    }
    Ok(found)
}

fn parse_functions(repo: &Path) -> Result<Vec<Function>, Box<dyn Error>> {
    let fn_re = Regex::new(r#"register_fn\(\s*"([^"]+)""#)?;
    let mut grouped: BTreeMap<String, Function> = BTreeMap::new();
    for path in source_files(repo)? {
        let text = read_lossy(&path)?;
        let source = rel_posix(&path, repo);
        for caps in fn_re.captures_iter(&text) {
            let Some(raw) = caps.get(1).map(|m| m.as_str()) else {
                continue;
            };
            let canonical = raw.to_uppercase();
            let entry = grouped
                .entry(canonical.clone())
                .or_insert_with(|| Function {
                    name: canonical.clone(),
                    aliases: Vec::new(),
                    sources: Vec::new(),
                });
            if raw != canonical {
                entry.aliases.push(raw.to_string());
            }
            entry.sources.push(source.clone());
        }
    }
    Ok(grouped
        .into_values()
        .map(|mut entry| {
            entry.aliases.sort();
            entry.aliases.dedup();
            entry.sources.sort();
            entry.sources.dedup();
            entry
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
    let functions: Vec<Function> = parse_functions(repo)?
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
    signatures.extend(
        functions
            .iter()
            .map(|entry| entry.name.replace('_', " ")),
    );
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
    let mut watched: HashSet<String> = missing.iter().cloned().collect();
    for entry in &unavailable {
        watched.insert(entry.name.clone());
    }
    let usage = template_usage(&repo.join(TEMPLATES), &watched)?;
    let directives = parse_directives(&repo.join(COMPILER_SRC), repo)?;
    for directive in &directives {
        add_implemented(&mut implemented, &directive.name);
        keywords.push(Keyword {
            name: directive.name.clone(),
            signature: directive.name.clone(),
            parts: vec![directive.name.clone()],
            category: "control".to_string(),
            source: directive.source.clone(),
            line: 0,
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
            advertised
                .iter()
                .any(|name| normalize(name) == key)
        })
        .map(|entry| entry.name.clone())
        .collect();
    let builtins = parse_builtins(repo)?;
    let builtin_set: HashSet<String> = builtins.iter().cloned().collect();
    let missing: Vec<String> = missing
        .into_iter()
        .filter(|name| !builtin_set.contains(&name.to_uppercase()))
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

fn signature_entries(repo: &Path) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let path = repo.join(REFERENCE);
    let text = read_lossy(&path)?;
    let Some(start) = text.find("const SIGNATURES") else {
        return Ok(Vec::new());
    };
    let Some(end) = text[start..].find("];").map(|rel| start + rel) else {
        return Ok(Vec::new());
    };
    let tuple_re = Regex::new(r#"^\(\s*"([^"]+)"\s*,\s*(.*?)\s*\),?$"#)?;
    let mut entries = Vec::new();
    for raw in split_lines(&text[start..end]) {
        let Some(captures) = tuple_re.captures(raw.trim()) else {
            continue;
        };
        let (Some(name), Some(form)) = (captures.get(1), captures.get(2)) else {
            continue;
        };
        let mut form = form.as_str().trim().to_string();
        if form.starts_with("r#\"") && form.ends_with("\"#") {
            form = form[3..form.len() - 2].to_string();
        } else if form.starts_with("r\"") && form.ends_with('"') {
            form = form[2..form.len() - 1].to_string();
        } else if form.starts_with('"') && form.ends_with('"') {
            form = form[1..form.len() - 1].to_string();
        }
        entries.push((name.as_str().to_string(), form));
    }
    Ok(entries)
}

fn template_offenders(repo: &Path) -> Result<Vec<(String, usize, String, String)>, Box<dyn Error>> {
    let mut found = Vec::new();
    for path in rglob_files(&repo.join(TEMPLATES), ".bas")? {
        let text = read_lossy(&path)?;
        let label = rel_posix(&path, repo);
        for (index, line) in split_lines(&text).into_iter().enumerate() {
            let code = line.trim();
            if code.is_empty() || code.starts_with('\'') || code.starts_with("//") {
                continue;
            }
            let upper = code.to_uppercase();
            for &(phantom, replacement) in &PHANTOM_STATEMENTS {
                if let Some(rest) = upper.strip_prefix(phantom) {
                    let has_boundary = rest
                        .chars()
                        .next()
                        .is_none_or(|ch| !(ch.is_alphanumeric() || ch == '_'));
                    if has_boundary {
                        found.push((
                            label.clone(),
                            index + 1,
                            phantom.to_string(),
                            replacement.to_string(),
                        ));
                    }
                }
            }
        }
    }
    Ok(found)
}

fn send_regex() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)SEND[_\s]+SMS").ok()).as_ref()
}

fn find_send_matches(statement: &str) -> Vec<(usize, usize)> {
    let Some(send_re) = send_regex() else {
        return Vec::new();
    };
    let mut spans = Vec::new();
    for matched in send_re.find_iter(statement) {
        let before = statement[..matched.start()].chars().next_back();
        let after = statement[matched.end()..].chars().next();
        if !before.is_some_and(is_ident) && !after.is_some_and(is_ident) {
            spans.push((matched.start(), matched.end()));
        }
    }
    spans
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

struct SmsInspection {
    bare: Vec<(usize, String)>,
    send: Vec<(usize, String, usize, String)>,
}

fn inspect_sms(source: &str) -> SmsInspection {
    let mut found = SmsInspection {
        bare: Vec::new(),
        send: Vec::new(),
    };
    for (index, line) in split_lines(source).into_iter().enumerate() {
        let number = index + 1;
        if comment_line(line) {
            continue;
        }
        let statements = statement_pairs(line);
        if statements.is_empty() {
            continue;
        }
        for (masked_statement, original_statement) in statements {
            if sms_starts_with(&masked_statement, BARE_SMS) {
                found
                    .bare
                    .push((number, original_statement.trim().to_string()));
            }
            for (start, end) in find_send_matches(&masked_statement) {
                let keyword = normalize(&masked_statement[start..end]);
                let end_char = masked_statement[..end].chars().count();
                let rest: String = original_statement
                    .chars()
                    .skip(end_char)
                    .collect();
                let arity = send_arity(&rest);
                found.send.push((
                    number,
                    keyword,
                    arity,
                    original_statement.trim().to_string(),
                ));
            }
        }
    }
    found
}

fn registered_sms_arities(repo: &Path, sources: &[String]) -> Result<Vec<usize>, Box<dyn Error>> {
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
        .map(|entry| entry.parts.iter().filter(|part| part.as_str() == "$expr$").count())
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

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let verbose = args.iter().any(|arg| arg == "-v");
    let repo = repo_root();
    let inv = build_inventory(&repo)?;
    let handlers = handler_names(&inv);
    let advertised: HashSet<String> = inv.advertised.iter().map(|name| normalize(name)).collect();
    let unavailable: HashMap<String, String> = inv
        .unavailable
        .iter()
        .map(|entry| (normalize(&entry.name), entry.alternative.clone()))
        .collect();
    let mut problems = Vec::new();

    for name in &inv.documented_only {
        let used = inv.template_usage.get(name).copied().unwrap_or(0);
        let suffix = if used > 0 {
            format!(" (used by {used} .bas template(s))")
        } else {
            String::new()
        };
        problems.push(format!("advertised but not registered: {name}{suffix}"));
        if used > 0 {
            problems.push(format!(
                "  -> templates must use a registered form for '{name}'"
            ));
        }
    }

    for name in &inv.advertised_unavailable {
        problems.push(format!(
            "advertised and declared unavailable at once: {name}"
        ));
    }

    for name in &inv.reactivated {
        let key = normalize(name);
        if UNWIRED_REGISTRATIONS.contains(&key.as_str()) {
            continue;
        }
        problems.push(format!(
            "registered but declared unavailable: {name} (move it back to get_all_keywords)"
        ));
    }

    for entry in &inv.unavailable {
        let used = inv.template_usage.get(&entry.name).copied().unwrap_or(0);
        if used > 0 {
            let replacement = if entry.alternative.is_empty() {
                "no replacement"
            } else {
                entry.alternative.as_str()
            };
            problems.push(format!(
                "{used} .bas template(s) use unavailable '{}' -> {replacement}",
                entry.name
            ));
        }
    }

    for &(name, _) in &REQUIRED_FORMS {
        if !advertised.contains(&normalize(name)) {
            problems.push(format!("required form missing from the catalog: {name}"));
        }
        if !handlers.contains(&normalize(name)) {
            problems.push(format!("required form has no handler: {name}"));
        }
    }

    let entries = signature_entries(&repo)?;
    for (name, form) in &entries {
        let normalized = normalize(name);
        if unavailable.contains_key(&normalized) {
            problems.push(format!("signature teaches unavailable '{name}': {form}"));
        } else if !advertised.contains(&normalized) && !handlers.contains(&normalized) {
            problems.push(format!(
                "signature names a keyword the catalog does not reach: {name}"
            ));
        }
    }

    for (path, number, phantom, replacement) in template_offenders(&repo)? {
        problems.push(format!(
            "{path}:{number}: '{phantom}' has no handler; use {replacement}"
        ));
    }

    problems.extend(sms_audit(&inv, &repo)?);

    if verbose {
        println!(
            "advertised: {} · handlers: {} · unavailable: {} · signatures: {}",
            advertised.len(),
            handlers.len(),
            unavailable.len(),
            entries.len()
        );
    }

    if problems.is_empty() {
        println!("OK: every advertised BASIC form has a handler.");
        return Ok(ExitCode::SUCCESS);
    }

    let count = problems.len();
    for problem in problems {
        println!("{problem}");
    }
    println!("\n{count} BASIC surface problem(s).");
    Ok(ExitCode::FAILURE)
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

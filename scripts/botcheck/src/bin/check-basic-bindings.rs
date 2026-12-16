//! Guard: every advertised BASIC spelling has a real parser/dispatch binding.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const CARGOSERVER: &str = "botserver/Cargo.toml";
const KEYWORDS_MOD: &str = "botserver/src/basic/keywords/mod.rs";
const REFERENCE: &str = "botserver/src/basic/keywords/keyword_reference.rs";
const RUST_BINDINGS_REL: &str = "botserver/src/basic/keywords/basic_bindings.rs";
const RUST_FIXTURES_REL: &str = "botserver/src/basic/keywords/basic_binding_fixtures.json";
const UNSUPPORTED: &str =
    "botserver/crates/botbasic_compiler/src/unsupported_syntax.rs";
const ALIASES: &str = "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs";
const BUILTINS: &str =
    "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_while_wend_syntax.rs";
const PREPROCESS: &str = "botserver/crates/botbasic_compiler/src/preprocess_basic.rs";
const COMPILER_SRC: &str = "botserver/crates/botbasic_compiler/src";
const ALIAS_OWNER: &str =
    "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs";
const PREPROCESS_OWNER: &str = "botserver/crates/botbasic_compiler/src/preprocess_basic.rs";
const UNWIRED_REGISTRATIONS: [&str; 1] = ["CREATE SITE"];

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
    status: String,
}

struct Alias {
    name: String,
    function: String,
    min: usize,
}

struct Directive {
    name: String,
    source: String,
}

#[derive(Clone)]
struct Unavailable {
    name: String,
    alternative: String,
}

struct Inventory {
    keywords: Vec<Keyword>,
    aliases: Vec<Alias>,
    directives: Vec<Directive>,
    builtins: Vec<String>,
    advertised: Vec<String>,
    unavailable: Vec<Unavailable>,
}

#[derive(Clone)]
struct Binding {
    kind: String,
    parts: Vec<String>,
    arity: usize,
    target: String,
    feature: Option<String>,
    owner: String,
    fixture: String,
}

#[derive(Clone)]
struct Verdict {
    status: String,
    reason: String,
    binding: Option<Binding>,
}

#[derive(Clone)]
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
    default_profile: HashSet<String>,
}

struct FunctionMeta {
    names: Vec<String>,
    arity: usize,
    source: String,
    line: usize,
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

fn walk_chars(value: &str) -> Vec<String> {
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
    out
}

fn words(value: &str) -> Vec<String> {
    walk_chars(value)
        .into_iter()
        .filter(|word| !word.trim().is_empty())
        .collect()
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
            let line = text[..whole.start()].matches('\n').count() + 1;
            found.push(Keyword {
                name,
                signature,
                parts,
                category: category.clone(),
                source: source.clone(),
                line,
                status: "registered".to_string(),
            });
        }
    }
    Ok(found)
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
        let (Some(pat), Some(min)) = (caps.name("pat"), caps.name("min")) else {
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
        let target = name.to_lowercase().replace(' ', "_");
        let min = min
            .as_str()
            .parse::<usize>()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        out.push(Alias {
            name,
            function: target,
            min,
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
    let aliases: Vec<Alias> = parse_aliases(repo)?
        .into_iter()
        .filter(|entry| wired(&entry.name))
        .collect();
    let advertised = parse_advertised(&keywords_mod)?;
    let unavailable = parse_unavailable(&keywords_mod, &unsupported)?;
    let directives = parse_directives(&repo.join(COMPILER_SRC), repo)?;
    for directive in &directives {
        keywords.push(Keyword {
            name: directive.name.clone(),
            signature: directive.name.clone(),
            parts: vec![directive.name.clone()],
            category: "control".to_string(),
            source: directive.source.clone(),
            line: 0,
            status: "directive".to_string(),
        });
    }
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
        aliases,
        directives,
        builtins: parse_builtins(repo)?,
        advertised,
        unavailable,
    })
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
            let (Some(name), Some(params)) = (caps.get(1), caps.get(2)) else {
                continue;
            };
            let Some(whole) = caps.get(0) else {
                continue;
            };
            let key = normalize(name.as_str());
            let line = text[..whole.start()].matches('\n').count() + 1;
            let entry = grouped.entry(key).or_insert_with(|| {
                (
                    BTreeSet::new(),
                    BTreeSet::new(),
                    source.clone(),
                    line,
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
    if rest.is_empty() {
        return stem;
    }
    stem
}

fn module_gate(path: &Path, gates: &HashMap<String, Option<String>>) -> Option<String> {
    let module = source_module(path);
    gates.get(&module).cloned().flatten()
}

fn feature_sets(repo: &Path) -> HashMap<String, HashSet<String>> {
    let mut profiles = HashMap::new();
    let Ok(text) = read_lossy(&repo.join(CARGOSERVER)) else {
        return profiles;
    };
    let Ok(data) = toml::from_str::<toml::Value>(&text) else {
        return profiles;
    };
    let Some(features) = data
        .as_table()
        .and_then(|table| table.iter().find(|(key, _)| key.as_str() == "features"))
        .map(|(_, value)| value)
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
        profiles.insert(
            profile.to_string(),
            expand(selected_for(profile)),
        );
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
    if let Some(inner) = expression
        .strip_prefix("all(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return split_args(inner)
            .into_iter()
            .all(|part| feature_enabled(Some(part), active));
    }
    if let Some(inner) = expression
        .strip_prefix("any(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return split_args(inner)
            .into_iter()
            .any(|part| feature_enabled(Some(part), active));
    }
    if let Some(inner) = expression
        .strip_prefix("not(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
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
                reason: format!(
                    "only the longer form \"{}\" is registered",
                    row.prefix_only
                ),
                binding: None,
            };
        }
        if !row.extra_word.is_empty() {
            return Verdict {
                status: "extra-word".to_string(),
                reason: format!(
                    "advertised name is longer than \"{}\"",
                    row.extra_word
                ),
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
            .and_then(|value| value.feature.clone())
            .unwrap_or_default();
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
            .position(|entry| entry.0.as_str() == key.as_str())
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
            });
        }
        let prefix_only = longer_prefix(&name, &syntax_by_prefix);
        let extra_word = shorter_prefix(&name, &syntax_by_prefix);
        let unavailable_entry = unavailable.get(&name).copied().map(|entry| Unavailable {
            name: entry.name.clone(),
            alternative: entry.alternative.clone(),
        });
        let mut row = Row {
            name: advertised.clone(),
            normalized: name.clone(),
            bindings,
            profiles: HashMap::new(),
            unavailable: unavailable_entry,
            prefix_only,
            extra_word,
        };
        let mut computed = Vec::new();
        for (profile, active) in &profiles {
            computed.push((profile.clone(), classify(&row, active)));
        }
        for (profile, verdict) in computed {
            row.profiles.insert(profile, verdict);
        }
        rows.push(row);
    }
    let default_profile = profiles.get("default").cloned().unwrap_or_default();
    Ok(Bindings {
        rows,
        default_profile,
    })
}

fn failing(row: &Row, profile: &str) -> bool {
    let Some(verdict) = row.profiles.get(profile) else {
        return false;
    };
    !matches!(
        verdict.status.as_str(),
        "verified"
            | "disabled-feature"
            | "compile-time-directive"
            | "engine-builtin"
    )
}

fn advertised_duplicates(repo: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let text = read_lossy(&repo.join(KEYWORDS_MOD))?;
    let Some(start) = text.find("fn get_all_keywords()") else {
        return Ok(Vec::new());
    };
    let Some(end) = text[start..].find("\n}").map(|rel| start + rel) else {
        return Ok(Vec::new());
    };
    let duplicate_re = Regex::new(r#""([^"]+)"\.to_string\(\)"#)?;
    let mut seen: HashMap<String, usize> = HashMap::new();
    for caps in duplicate_re.captures_iter(&text[start..end]) {
        if let Some(name) = caps.get(1) {
            *seen.entry(normalize(name.as_str())).or_insert(0) += 1;
        }
    }
    let mut out: Vec<String> = seen
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(name, _)| name)
        .collect();
    out.sort();
    Ok(out)
}

fn signature_duplicates(repo: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let text = read_lossy(&repo.join(REFERENCE))?;
    let tuple_re = Regex::new(r#"(?m)^\(\s*"([^"]+)"\s*,"#)?;
    let mut seen: HashMap<String, usize> = HashMap::new();
    for block in ["const SIGNATURES", "const DIRECTIVES"] {
        let Some(start) = text.find(block) else {
            continue;
        };
        let Some(end) = text[start..].find("];").map(|rel| start + rel) else {
            continue;
        };
        for caps in tuple_re.captures_iter(&text[start..end]) {
            if let Some(name) = caps.get(1) {
                *seen.entry(normalize(name.as_str())).or_insert(0) += 1;
            }
        }
    }
    let mut out: Vec<String> = seen
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(name, _)| name)
        .collect();
    out.sort();
    Ok(out)
}

fn check_self_test(bindings: &Bindings) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(verified) = bindings
        .rows
        .iter()
        .find(|row| {
            row.profiles
                .get("default")
                .is_some_and(|verdict| verdict.status == "verified")
        })
    else {
        return vec!["self-test: no verified row to corrupt".to_string()];
    };
    let mut corrupted = verified.clone();
    corrupted.bindings.clear();
    let default = &bindings.default_profile;
    if classify(&corrupted, default).status != "missing-binding" {
        problems.push("self-test: injected missing binding was accepted".to_string());
    }
    let synthetic = Row {
        name: "SELF TEST".to_string(),
        normalized: "SELF TEST".to_string(),
        bindings: vec![Binding {
            kind: "syntax".to_string(),
            parts: vec!["SELF".to_string(), "TEST".to_string(), "$expr$".to_string()],
            arity: 1,
            target: "SELF TEST".to_string(),
            feature: None,
            owner: String::new(),
            fixture: "SELF TEST".to_string(),
        }],
        profiles: HashMap::new(),
        unavailable: None,
        prefix_only: String::new(),
        extra_word: String::new(),
    };
    if classify(&synthetic, default).status != "argument-count" {
        problems.push("self-test: injected argument count was accepted".to_string());
    }
    if let Some(multi) = bindings
        .rows
        .iter()
        .find(|row| !row.prefix_only.is_empty())
    {
        let row = Row {
            name: String::new(),
            normalized: multi.normalized.clone(),
            bindings: Vec::new(),
            profiles: HashMap::new(),
            unavailable: None,
            prefix_only: multi.prefix_only.clone(),
            extra_word: String::new(),
        };
        if classify(&row, default).status != "prefix-only" {
            problems.push("self-test: injected prefix-only match was accepted".to_string());
        }
    }
    problems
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
        out.push_str(&format!(
            "\"fixture\": {}\n",
            json_string(&binding.fixture)
        ));
        out.push('}');
    }
    out.push_str("\n]");
    out
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let report = args.iter().any(|arg| arg == "--report");
    let self_test = args.iter().any(|arg| arg == "--self-test");
    let repo = repo_root();
    let inv = build_inventory(&repo)?;
    let bindings = build_bindings(&inv, &repo)?;
    let mut problems = Vec::new();

    for profile in ["default", "chat-drive", "gblite", "desktop-local"] {
        for row in &bindings.rows {
            let Some(verdict) = row.profiles.get(profile) else {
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

    for name in advertised_duplicates(&repo)? {
        problems.push(format!("duplicate catalog row: {name}"));
    }
    for name in signature_duplicates(&repo)? {
        problems.push(format!("duplicate taught form: {name}"));
    }
    problems.extend(check_self_test(&bindings));

    let expected_rust = rust_bindings(&bindings);
    let expected_json = rust_fixtures(&bindings);
    let rust_bindings_path = repo.join(RUST_BINDINGS_REL);
    if !rust_bindings_path.is_file()
        || read_lossy(&rust_bindings_path)? != expected_rust
    {
        problems.push(format!("stale: {RUST_BINDINGS_REL}"));
    }
    let rust_fixtures_path = repo.join(RUST_FIXTURES_REL);
    if !rust_fixtures_path.is_file()
        || read_lossy(&rust_fixtures_path)? != expected_json
    {
        problems.push(format!("stale: {RUST_FIXTURES_REL}"));
    }

    if report || self_test {
        println!("{}", binding_rows(&bindings).join("\n"));
        println!();
    }

    if problems.is_empty() {
        let total = bindings.rows.len();
        let verified = bindings
            .rows
            .iter()
            .filter(|row| {
                row.profiles
                    .get("default")
                    .is_some_and(|verdict| verdict.status == "verified")
            })
            .count();
        println!(
            "OK: {verified}/{total} advertised spellings verified; {} compile-time/disabled by design.",
            total - verified
        );
        return Ok(ExitCode::SUCCESS);
    }

    let count = problems.len();
    for problem in problems {
        println!("{problem}");
    }
    println!("\n{count} BASIC binding problem(s).");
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

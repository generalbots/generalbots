//! Read the real shell of a suite app out of its markup.

use crate::dom::{parse_into, Dom};
use crate::locales;
use crate::paths::{self, collapse, rel};
use regex::Regex;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Structure {
    pub app: String,
    pub source: Vec<String>,
    pub page_title: String,
    pub nav: Vec<String>,
    pub columns: Vec<String>,
    pub filters: Vec<String>,
    pub actions: Vec<String>,
    pub regions: Vec<String>,
    pub has_table: bool,
    pub has_board: bool,
    pub has_calendar: bool,
}

fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| error.to_string())
}

fn glyph_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r"[\u{2000}-\u{2025}\u{2027}-\u{2BFF}\u{1F000}-\u{1FAFF}]+")) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

pub fn clean_label(text: &str) -> Result<String, String> {
    let stripped = glyph_re()?.replace_all(text, " ");
    let collapsed = collapse(&stripped);
    let trailing = compile(r"[\s\-–—·|/]+$")?;
    Ok(trailing.replace(&collapsed, "").trim().to_owned())
}

fn clean(text: &str) -> Result<String, String> {
    clean_label(text)
}

fn resolve(dom: &Dom, id: usize) -> Result<Option<String>, String> {
    let node = dom.node(id);
    for name in [
        "data-i18n",
        "data-i18n-title",
        "data-i18n-aria-label",
        "data-i18n-placeholder",
    ] {
        if let Some(value) = locales::label(node.attrs.get(name).map(String::as_str))? {
            if !value.is_empty() {
                return Ok(Some(clean(&value)?));
            }
        }
    }
    for child in dom.walk_ids(&node.children) {
        let child_node = dom.node(child);
        for name in ["data-i18n", "data-i18n-title", "data-i18n-aria-label"] {
            if let Some(value) =
                locales::label(child_node.attrs.get(name).map(String::as_str))?
            {
                if !value.is_empty() {
                    return Ok(Some(clean(&value)?));
                }
            }
        }
    }
    let text = clean(&dom.text(id))?;
    if !text.is_empty() && locales::label_values()?.contains(&text) {
        return Ok(Some(text));
    }
    Ok(None)
}

fn dedupe(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for value in values {
        if !value.is_empty() && !seen.contains(&value) {
            seen.push(value);
        }
    }
    seen
}

fn first_group(dom: &Dom, nodes: &[usize]) -> Result<Vec<String>, String> {
    let mut labels: Vec<String> = Vec::new();
    for id in nodes {
        if let Some(value) = resolve(dom, *id)? {
            if !value.is_empty() && !labels.contains(&value) {
                labels.push(value);
            }
        }
    }
    Ok(labels)
}

fn nav_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| {
        compile(r"(^|\s)(nav-item|tab|tabs|[a-z0-9-]+-tab|pill|filter-pill|chip|seg-[a-z0-9-]*|menu-item)(\s|$)")
    }) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn action_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| {
        compile(r"(^|\s)(btn-primary|compose-btn|primary|[a-z0-9-]*-primary|fab)(\s|$)")
    }) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn create_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r"(?i)^(new|add|create|compose|upload|import|start)\b")) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn nav(dom: &Dom, roots: &[usize]) -> Result<Vec<String>, String> {
    let classes_re = nav_re()?;
    let mut groups: Vec<Vec<String>> = Vec::new();
    for id in dom.walk_ids(roots) {
        let node = dom.node(id);
        if !classes_re.is_match(node.attrs.get("class").map_or("", String::as_str)) {
            continue;
        }
        let parent = match node.parent {
            Some(parent) => parent,
            None => continue,
        };
        let siblings: Vec<usize> = dom
            .node(parent)
            .children
            .iter()
            .copied()
            .filter(|child| {
                classes_re.is_match(dom.node(*child).attrs.get("class").map_or("", String::as_str))
            })
            .collect();
        if siblings.len() >= 2 {
            let labels = first_group(dom, &siblings)?;
            if labels.len() >= 2 {
                groups.push(labels);
            }
        }
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.len()));
    if let Some(first) = groups.first() {
        let mut values = dedupe(first.clone());
        values.truncate(7);
        return Ok(values);
    }
    sibling_modes(dom, roots)
}

fn sibling_modes(dom: &Dom, roots: &[usize]) -> Result<Vec<String>, String> {
    let create = create_re()?;
    let mut groups: Vec<Vec<String>> = Vec::new();
    for id in dom.walk_ids(roots) {
        let children: Vec<usize> = dom
            .node(id)
            .children
            .iter()
            .copied()
            .filter(|child| matches!(dom.node(*child).tag.as_str(), "button" | "a" | "option"))
            .collect();
        let mut labels = Vec::new();
        for child in children {
            if let Some(value) = resolve(dom, child)? {
                if !value.is_empty() && !labels.contains(&value) {
                    labels.push(value);
                }
            }
        }
        if (3..=7).contains(&labels.len()) && !labels.iter().all(|label| create.is_match(label)) {
            groups.push(labels);
        }
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.len()));
    if let Some(first) = groups.first() {
        let mut values = dedupe(first.clone());
        values.truncate(7);
        Ok(values)
    } else {
        Ok(Vec::new())
    }
}

const COLUMN_NOISE: &[&str] = &["select all", "actions", "action", "#", "-", "·"];

fn columns(dom: &Dom, roots: &[usize]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for id in dom.walk_ids(roots) {
        let node = dom.node(id);
        if node.tag != "th" {
            continue;
        }
        let classes = node.attrs.get("class").map_or("", String::as_str);
        if classes.contains("checkbox") || classes.contains("select") {
            continue;
        }
        if let Some(value) = resolve(dom, id)? {
            if !value.is_empty()
                && !COLUMN_NOISE.contains(&value.trim().to_lowercase().as_str())
            {
                out.push(value);
            }
        }
    }
    let mut deduped = dedupe(out);
    deduped.truncate(7);
    Ok(deduped)
}

fn filters(dom: &Dom, roots: &[usize]) -> Result<Vec<String>, String> {
    let search_re = compile(r"(?i)search|filter")?;
    let mut out = Vec::new();
    for id in dom.walk_ids(roots) {
        let node = dom.node(id);
        if node.tag != "input" {
            continue;
        }
        let kind = node.attrs.get("type").map(String::as_str).unwrap_or("text");
        if let Some(placeholder) = resolve(dom, id)? {
            if matches!(kind, "search" | "text")
                && !placeholder.is_empty()
                && search_re.is_match(&placeholder)
            {
                out.push(placeholder);
                break;
            }
        }
    }
    Ok(dedupe(out))
}

fn actions(dom: &Dom, roots: &[usize]) -> Result<Vec<String>, String> {
    let create = create_re()?;
    let action = action_re()?;
    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    for id in dom.walk_ids(roots) {
        let node = dom.node(id);
        if !matches!(node.tag.as_str(), "button" | "a") {
            continue;
        }
        let value = match resolve(dom, id)? {
            Some(value) => value,
            None => continue,
        };
        let classes = node.attrs.get("class").map_or("", String::as_str);
        if create.is_match(&value) {
            primary.push(value);
        } else if action.is_match(classes) {
            secondary.push(value);
        }
    }
    let mut combined = primary;
    combined.extend(secondary);
    let mut deduped = dedupe(combined);
    deduped.truncate(2);
    Ok(deduped)
}

fn regions(dom: &Dom, roots: &[usize]) -> Result<Vec<String>, String> {
    let suffix = compile(r"-(title|header)$")?;
    let mut out = Vec::new();
    for id in dom.walk_ids(roots) {
        let node = dom.node(id);
        let heading = matches!(node.tag.as_str(), "h1" | "h2" | "h3" | "legend");
        let key = node.attrs.get("data-i18n").map_or("", String::as_str);
        let title_like = !key.is_empty() && suffix.is_match(key);
        if heading || title_like {
            if let Some(value) = resolve(dom, id)? {
                if !value.is_empty() {
                    out.push(value);
                }
            }
        }
        if out.len() >= 4 {
            break;
        }
    }
    Ok(dedupe(out))
}

fn load_structure(sources: &[String], focus: &str) -> Result<Structure, String> {
    let paths_found: Vec<std::path::PathBuf> = sources
        .iter()
        .map(|item| paths::root().join(item))
        .filter(|path| path.is_file())
        .collect();
    if paths_found.is_empty() {
        return Err("markup: no page found for the given sources".to_owned());
    }
    let mut dom = Dom::new();
    for path in &paths_found {
        let bytes = fs::read(path)
            .map_err(|error| format!("markup: {}: {error}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        parse_into(&mut dom, 0, &text);
    }
    let mut roots = vec![0usize];
    if !focus.is_empty() {
        let pattern = compile(focus)?;
        let mut focused = Vec::new();
        for id in dom.walk_all() {
            let node = dom.node(id);
            let class = node.attrs.get("class").map_or("", String::as_str);
            let ident = node.attrs.get("id").map_or("", String::as_str);
            if pattern.is_match(class) || pattern.is_match(ident) {
                focused.push(id);
            }
        }
        if !focused.is_empty() {
            roots = focused;
        }
    }
    let mut text = String::new();
    for path in &paths_found {
        let lowered = match fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).to_lowercase(),
            Err(_) => String::new(),
        };
        text.push_str(&lowered);
        text.push(' ');
    }
    let headings: Vec<usize> = dom
        .walk_ids(&roots)
        .into_iter()
        .filter(|id| matches!(dom.node(*id).tag.as_str(), "h1" | "h2"))
        .collect();
    let mut page_title = String::new();
    for id in headings {
        if let Some(value) = resolve(&dom, id)? {
            if !value.is_empty() {
                page_title = value;
                break;
            }
        }
    }
    let first_source = sources.first().map_or("", String::as_str);
    let app = Path::new(first_source)
        .parent()
        .and_then(|parent| parent.file_name())
        .map_or(String::new(), |name| name.to_string_lossy().into_owned());
    let table_re = compile(r"<table\b")?;
    let board_re = compile(r"kanban|pipeline-board|[a-z-]*-board\b")?;
    let calendar_re = compile(
        r#"class="[^"]*\b(calendar-grid|mini-calendar-grid|mini-calendar-days|fc-daygrid|month-grid)\b"#,
    )?;
    let source: Vec<String> = paths_found
        .iter()
        .map(|path| rel(path))
        .collect();
    Ok(Structure {
        app,
        source,
        page_title,
        nav: nav(&dom, &roots)?,
        columns: columns(&dom, &roots)?,
        filters: filters(&dom, &roots)?,
        actions: actions(&dom, &roots)?,
        regions: regions(&dom, &roots)?,
        has_table: table_re.is_match(&text),
        has_board: board_re.is_match(&text),
        has_calendar: calendar_re.is_match(&text),
    })
}

static STRUCTURES: OnceLock<Mutex<std::collections::HashMap<(Vec<String>, String), Structure>>> =
    OnceLock::new();

pub fn structure(sources: &[String], focus: &str) -> Result<Structure, String> {
    let key = (sources.to_vec(), focus.to_owned());
    let cache = STRUCTURES.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    {
        let mut guard = match cache.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        if let Some(value) = guard.get(&key) {
            return Ok(value.clone());
        }
        drop(guard);
    }
    let built = load_structure(sources, focus)?;
    let mut guard = match cache.lock() {
        Ok(guard) => guard,
        Err(poison) => poison.into_inner(),
    };
    guard.insert(key, built.clone());
    Ok(built)
}

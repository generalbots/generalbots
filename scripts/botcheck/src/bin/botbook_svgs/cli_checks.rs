//! Validation checks for generated SVGs, embeds, CSS and inventing labels.

use crate::cli_build::build;
use crate::diagrams;
use crate::embeds;
use crate::inventory::{self, Asset};
use crate::locales;
use crate::markup;
use crate::paths;
use crate::registry;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::OnceLock;

const CSS_RULES: [(&str, &str); 2] = [
    (".gb-screen-scroll", "overflow-x: auto"),
    ("@media (max-width: 719px)", "min-width: 720px"),
];

fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| error.to_string())
}

fn text_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r#"<text[^>]*class="([^"]+)"[^>]*>([^<]*)</text>"#)) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn catalog_labels() -> Result<BTreeSet<String>, String> {
    let mut values: BTreeSet<String> = BTreeSet::new();
    for item in locales::label_values()? {
        let cleaned = markup::clean_label(item)?;
        if !cleaned.is_empty() {
            values.insert(cleaned);
        }
    }
    let apps = registry::apps()?;
    let categories = registry::categories()?;
    for app in apps.values() {
        for raw in [&app.title, &app.description] {
            let cleaned = markup::clean_label(raw)?;
            if !cleaned.is_empty() {
                values.insert(cleaned);
            }
        }
    }
    for item in categories.values() {
        let cleaned = markup::clean_label(item)?;
        if !cleaned.is_empty() {
            values.insert(cleaned);
        }
    }
    Ok(values)
}

fn unescape_text(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
}

fn index_is_number(value: &str) -> bool {
    let count = value.chars().count();
    count > 0 && count <= 2 && value.chars().all(|ch| ch.is_ascii_digit())
}

fn invented_labels(svg: &str, asset: &Asset) -> Result<Vec<String>, String> {
    let known = catalog_labels()?;
    let text_re = text_re()?;
    let mut problems = Vec::new();
    for caps in text_re.captures_iter(svg) {
        let classes = caps.get(1).map_or("", |m| m.as_str());
        let raw = caps.get(2).map_or("", |m| m.as_str());
        let value = unescape_text(raw).trim().to_owned();
        if value.is_empty() || index_is_number(&value) {
            continue;
        }
        if value == asset.title || classes.contains("text-mono") {
            continue;
        }
        if known.contains(&value) {
            continue;
        }
        if value.ends_with('…') {
            let prefix = value[..value.len() - '…'.len_utf8()].trim();
            if known.iter().any(|item| item.starts_with(prefix)) {
                continue;
            }
        }
        problems.push(value);
    }
    Ok(problems)
}

fn attr(tag: &str, name: &str) -> Option<f64> {
    let pattern = format!(r#"\b{name}="([^"]*)""#);
    let re = match Regex::new(&pattern) {
        Ok(re) => re,
        Err(_) => return None,
    };
    let caps = re.captures(tag)?;
    caps.get(1)?.as_str().parse::<f64>().ok()
}

fn geometry_problems(name: &str, svg: &str) -> Result<Vec<String>, String> {
    let svg_re = compile(r"(?s)<svg\b([^>]*)>")?;
    let root_tag = match svg_re.captures(svg) {
        Some(caps) => caps.get(1).map_or("", |m| m.as_str()).to_owned(),
        None => return Err(format!("GEOMETRY {name}: SVG root not found")),
    };
    let width = attr(&root_tag, "width")
        .ok_or_else(|| format!("GEOMETRY {name}: SVG width missing"))?;
    let height = attr(&root_tag, "height")
        .ok_or_else(|| format!("GEOMETRY {name}: SVG height missing"))?;
    let mut problems = Vec::new();
    let rect_re = compile(r"(?s)<rect\b([^>]*)>")?;
    for caps in rect_re.captures_iter(svg) {
        let tag = caps.get(1).map_or("", |m| m.as_str());
        let x = attr(tag, "x").unwrap_or(0.0);
        let y = attr(tag, "y").unwrap_or(0.0);
        let w = attr(tag, "width").unwrap_or(0.0);
        let h = attr(tag, "height").unwrap_or(0.0);
        if w <= 0.0 || h <= 0.0 || x < 0.0 || y < 0.0 || x + w > width + 1.0 || y + h > height + 1.0 {
            problems.push(format!(
                "GEOMETRY {name}: rect ({},{},{},{}) outside {}x{}",
                diagrams::fmt_g(x),
                diagrams::fmt_g(y),
                diagrams::fmt_g(w),
                diagrams::fmt_g(h),
                diagrams::fmt_g(width),
                diagrams::fmt_g(height)
            ));
        }
    }
    let text_re = compile(r"(?s)<text\b([^>]*)>")?;
    for caps in text_re.captures_iter(svg) {
        let tag = caps.get(1).map_or("", |m| m.as_str());
        let x = attr(tag, "x").unwrap_or(0.0);
        let y = attr(tag, "y").unwrap_or(0.0);
        if x < 0.0 || y < 0.0 || x > width || y > height {
            problems.push(format!(
                "GEOMETRY {name}: text at ({},{}) outside {}x{}",
                diagrams::fmt_g(x),
                diagrams::fmt_g(y),
                diagrams::fmt_g(width),
                diagrams::fmt_g(height)
            ));
        }
    }
    Ok(problems)
}

fn embed_sizes(built: &BTreeMap<String, String>) -> Result<BTreeMap<String, (i64, i64)>, String> {
    let mut sizes = BTreeMap::new();
    for (name, svg) in built {
        sizes.insert(name.clone(), embeds::dims(svg)?);
    }
    Ok(sizes)
}

fn check_css() -> Result<Vec<String>, String> {
    let screen_css = paths::suite_assets().join("gb-screen.css");
    let text = if screen_css.is_file() {
        fs::read_to_string(&screen_css)
            .map_err(|error| format!("CSS {}: {error}", screen_css.display()))?
    } else {
        String::new()
    };
    let mut problems = Vec::new();
    for (selector, declaration) in CSS_RULES {
        if !text.contains(selector) || !text.contains(declaration) {
            problems.push(format!(
                "CSS botbook/src/assets/suite/gb-screen.css: missing {selector} {{ {declaration} }}"
            ));
        }
    }
    if !text.contains(".gb-screen-scroll img") {
        problems.push(
            "CSS botbook/src/assets/suite/gb-screen.css: missing .gb-screen-scroll img rule"
                .to_owned(),
        );
    }
    let book_toml_path = paths::book()
        .parent()
        .map(|parent| parent.join("book.toml"))
        .ok_or_else(|| "botbook/book.toml: path unavailable".to_owned())?;
    let book_toml = fs::read_to_string(&book_toml_path)
        .map_err(|error| format!("CSS {}: {error}", book_toml_path.display()))?;
    if !book_toml.contains("src/assets/suite/gb-screen.css") {
        problems.push(
            "CSS botbook/book.toml: additional-css does not load assets/suite/gb-screen.css"
                .to_owned(),
        );
    }
    Ok(problems)
}

fn check_embeds(built: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let sizes = embed_sizes(built)?;
    let refs = inventory::references()?;
    let mut pages_set: BTreeSet<String> = BTreeSet::new();
    for pages in refs.values() {
        for page in pages {
            pages_set.insert(page.clone());
        }
    }
    let mut problems = Vec::new();
    for page in pages_set {
        let path = paths::book().join(&page);
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("EMBED {}: {error}", path.display()))?;
        for issue in embeds::problems(&text, &sizes)? {
            problems.push(format!("{issue} ({page})"));
        }
    }
    Ok(problems)
}

pub(crate) fn rewrite_embeds(built: &BTreeMap<String, String>) -> Result<usize, String> {
    let sizes = embed_sizes(built)?;
    let mut touched = 0usize;
    for path in paths::walk_ext(&paths::book(), "md") {
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("EMBED {}: {error}", path.display()))?;
        if !text.contains("assets/suite/") {
            continue;
        }
        let (updated, count) = embeds::rewrite(&text, &sizes)?;
        if updated != text {
            fs::write(&path, updated)
                .map_err(|error| format!("EMBED {}: {error}", path.display()))?;
            touched += 1;
        } else if count == 0 {
            continue;
        }
    }
    Ok(touched)
}

pub fn check() -> Result<i32, String> {
    let mut problems: Vec<String> = Vec::new();
    let built = build()?;
    let refs = inventory::references()?;
    let referenced: BTreeSet<String> = refs.keys().cloned().collect();
    let assets = inventory::assets()?;
    for (name, svg) in &built {
        let path = paths::suite_assets().join(name);
        if !path.is_file() {
            let pages = refs
                .get(name)
                .map(|pages| pages.join(", "))
                .unwrap_or_else(|| String::new());
            problems.push(format!("MISSING {name}: referenced by {pages}"));
            continue;
        }
        let on_disk = fs::read_to_string(&path)
            .map_err(|error| format!("STALE {name}: {error}"))?;
        if on_disk != *svg {
            problems.push(format!("STALE {name}: regenerate with --write"));
        }
        problems.extend(geometry_problems(name, svg)?);
        if let Some(asset) = assets
            .iter()
            .find(|item| item.name.as_str() == name.as_str())
        {
            if asset.kind == "screen" {
                for label in invented_labels(svg, asset)? {
                    problems.push(format!(
                        "INVENTED {name}: label {} is not in any catalog",
                        python_repr(&label)
                    ));
                }
            }
        }
    }
    for name in inventory::orphans()? {
        problems.push(format!("ORPHAN {name}: no page embeds this asset"));
    }
    let built_keys: BTreeSet<String> = built.keys().cloned().collect();
    for name in referenced.difference(&built_keys) {
        problems.push(format!(
            "UNPRODUCED {name}: the generator has no source for this asset"
        ));
    }
    for asset in inventory::phantoms()? {
        problems.push(format!(
            "PHANTOM {}: no real app page for {}",
            asset.name, asset.app_id
        ));
    }
    problems.extend(check_embeds(&built)?);
    problems.extend(check_css()?);
    for problem in &problems {
        println!("{problem}");
    }
    println!(
        "gen_botbook_svgs: {} asset(s), {} problem(s)",
        built.len(),
        problems.len()
    );
    Ok(if problems.is_empty() { 0 } else { 1 })
}

fn python_repr(value: &str) -> String {
    let quote = if value.contains('\'') && !value.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch == quote => {
                out.push('\\');
                out.push(ch);
            }
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\x{:02x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push(quote);
    out
}


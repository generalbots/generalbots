//! Which artwork BotBook references, and where each asset comes from.

use crate::inventory_data::{SCREEN_FOCUS, SCREEN_SOURCES};
use crate::paths::{self, collapse};
use crate::registry;
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub kind: String,
    pub app_id: String,
    pub sources: Vec<String>,
    pub focus: String,
    pub title: String,
    pub referenced_by: Vec<String>,
    pub note: String,
}

fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| error.to_string())
}

fn ref_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r"assets/suite/([a-z0-9-]+\.svg)")) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn section_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r"(?m)^#\s+(.+)$")) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn emoji_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r"[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}\u{FE0F}]")) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

pub fn asset_kind(name: &str) -> Result<String, String> {
    let kind = match name {
        "app-launcher.svg" => "launcher",
        "suite-layout.svg" => "layout",
        "live-monitoring-organism.svg" => "organism",
        _ if name.ends_with("-flow.svg") => "flow",
        _ if name.ends_with("-screen.svg") => "screen",
        _ => return Err(format!("inventory: unknown artwork kind for {name}")),
    };
    Ok(kind.to_owned())
}

fn load_references() -> Result<BTreeMap<String, Vec<String>>, String> {
    let re = ref_re()?;
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in paths::walk_ext(&paths::book(), "md") {
        let bytes = fs::read(&path)
            .map_err(|error| format!("inventory: {}: {error}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        let page = match path.strip_prefix(paths::book()) {
            Ok(rest) => paths::to_posix(rest),
            Err(_) => paths::to_posix(&path),
        };
        for caps in re.captures_iter(&text) {
            let name = caps.get(1).map_or("", |m| m.as_str()).to_owned();
            found.entry(name).or_default().push(page.clone());
        }
    }
    for pages in found.values_mut() {
        pages.sort();
        pages.dedup();
    }
    Ok(found)
}

pub fn references() -> Result<&'static BTreeMap<String, Vec<String>>, String> {
    static REFERENCES: OnceLock<Result<BTreeMap<String, Vec<String>>, String>> = OnceLock::new();
    match REFERENCES.get_or_init(load_references) {
        Ok(references) => Ok(references),
        Err(error) => Err(error.clone()),
    }
}

fn load_page_titles() -> Result<BTreeMap<String, String>, String> {
    let refs = references()?;
    let section = section_re()?;
    let emoji = emoji_re()?;
    let badge = compile(r"\b(PREVIEW|BETA|ALPHA)\b")?;
    let mut titles: BTreeMap<String, String> = BTreeMap::new();
    for (name, pages) in refs {
        for page in pages {
            let path = paths::book().join(page);
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            };
            let text = String::from_utf8_lossy(&bytes);
            let matched = match section.captures(&text) {
                Some(caps) => caps,
                None => continue,
            };
            let raw = matched.get(1).map_or("", |m| m.as_str());
            let without_emoji = emoji.replace_all(raw, "");
            let without_badge = badge.replace_all(&without_emoji, "");
            let heading = without_badge
                .split(" - ")
                .next()
                .unwrap_or("")
                .to_owned();
            titles
                .entry(name.clone())
                .or_insert_with(|| collapse(&heading));
        }
    }
    Ok(titles)
}

pub fn page_titles() -> Result<&'static BTreeMap<String, String>, String> {
    static TITLES: OnceLock<Result<BTreeMap<String, String>, String>> = OnceLock::new();
    match TITLES.get_or_init(load_page_titles) {
        Ok(titles) => Ok(titles),
        Err(error) => Err(error.clone()),
    }
}

fn suite_path(relative: &str) -> Option<String> {
    let path = paths::suite_ui().join(relative);
    if !path.is_file() {
        return None;
    }
    Some(paths::rel(&path))
}

fn direct_children(dir: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return paths,
    };
    for entry in entries.flatten() {
        paths.push(entry.path());
    }
    paths.sort();
    paths
}

fn glob_relative(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let direct = direct_children(root);
    let mut out = Vec::new();
    match pattern {
        "*.html" => {
            for path in direct {
                if path.is_file()
                    && path.extension().and_then(|value| value.to_str()) == Some("html")
                {
                    out.push(path);
                }
            }
        }
        "*.js" => {
            for path in direct {
                if path.is_file()
                    && path.extension().and_then(|value| value.to_str()) == Some("js")
                {
                    out.push(path);
                }
            }
        }
        "partials/*.html" => {
            let dir = root.join("partials");
            for path in direct_children(&dir) {
                if path.is_file()
                    && path.extension().and_then(|value| value.to_str()) == Some("html")
                {
                    out.push(path);
                }
            }
        }
        "*-partials/*.html" => {
            let mut relative_paths: Vec<String> = Vec::new();
            for child in direct {
                if child.is_dir() {
                    let name = child
                        .file_name()
                        .map_or(String::new(), |value| value.to_string_lossy().into_owned());
                    if name.ends_with("-partials") {
                        for path in direct_children(&child) {
                            if path.is_file()
                                && path.extension().and_then(|value| value.to_str())
                                    == Some("html")
                            {
                                if let Ok(rest) = path.strip_prefix(root) {
                                    relative_paths.push(paths::to_posix(rest));
                                }
                            }
                        }
                    }
                }
            }
            relative_paths.sort();
            for relative in relative_paths {
                out.push(root.join(relative));
            }
        }
        _ => {}
    }
    out
}

fn load_with_partials(sources: &[String]) -> Result<Vec<String>, String> {
    let root = paths::root();
    let suite_ui = paths::suite_ui();
    let mut out: Vec<String> = sources.to_vec();
    for source in sources {
        let full = root.join(source);
        let directory = match full.parent() {
            Some(directory) => directory.to_path_buf(),
            None => continue,
        };
        if directory == suite_ui {
            let stem = full
                .file_stem()
                .map_or(String::new(), |value| value.to_string_lossy().into_owned());
            let partials_dir = directory.join(format!("{stem}-partials"));
            for path in direct_children(&partials_dir) {
                if path.is_file()
                    && path.extension().and_then(|value| value.to_str()) == Some("html")
                {
                    if let Ok(rest) = path.strip_prefix(root) {
                        out.push(paths::to_posix(rest));
                    }
                }
            }
            continue;
        }
        for pattern in ["partials/*.html", "*-partials/*.html"] {
            for path in glob_relative(&directory, pattern) {
                if let Ok(rest) = path.strip_prefix(root) {
                    out.push(paths::to_posix(rest));
                }
            }
        }
        for script in glob_relative(&directory, "*.js") {
            let bytes = fs::read(&script).unwrap_or_else(|_| Vec::new());
            let text = String::from_utf8_lossy(&bytes);
            if text.contains("data-i18n") {
                if let Ok(rest) = script.strip_prefix(root) {
                    out.push(paths::to_posix(rest));
                }
            }
        }
        let index = directory.join("index.html");
        if index.is_file() {
            if let Ok(rest) = index.strip_prefix(root) {
                out.push(paths::to_posix(rest));
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for item in out {
        if !seen.contains(&item) && root.join(&item).is_file() {
            seen.push(item);
        }
    }
    Ok(seen)
}

fn with_partials(sources: &[String]) -> Result<Vec<String>, String> {
    static CACHE: OnceLock<Mutex<HashMap<Vec<String>, Vec<String>>>> = OnceLock::new();
    let key = sources.to_vec();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = match cache.lock() {
            Ok(guard) => guard,
            Err(poison) => poison.into_inner(),
        };
        if let Some(value) = guard.get(&key) {
            return Ok(value.clone());
        }
    }
    let built = load_with_partials(sources)?;
    let mut guard = match cache.lock() {
        Ok(guard) => guard,
        Err(poison) => poison.into_inner(),
    };
    guard.insert(key, built.clone());
    Ok(built)
}

pub fn screen_sources(app_id: &str) -> Result<Option<Vec<String>>, String> {
    if let Some(item) = SCREEN_SOURCES.iter().find(|item| item.0 == app_id) {
        let resolved: Vec<String> = item
            .1
            .iter()
            .filter_map(|entry| suite_path(*entry))
            .collect();
        if resolved.is_empty() {
            return Ok(None);
        }
        let with = with_partials(&resolved)?;
        return Ok(if with.is_empty() { None } else { Some(with) });
    }
    let apps = registry::apps()?;
    if let Some(app) = apps.get(app_id) {
        let url = app.url.split('?').next().unwrap_or("");
        if let Some(rest) = url.strip_prefix("/suite/") {
            if let Some(resolved) = suite_path(rest) {
                let values = vec![resolved];
                let with = with_partials(&values)?;
                return Ok(if with.is_empty() { None } else { Some(with) });
            }
        }
    }
    let directory = paths::suite_ui().join(app_id);
    if !directory.is_dir() {
        return Ok(None);
    }
    for candidate in [format!("{app_id}.html"), "index.html".to_owned()] {
        if let Some(resolved) = suite_path(&format!("{app_id}/{candidate}")) {
            let values = vec![resolved];
            let with = with_partials(&values)?;
            return Ok(if with.is_empty() { None } else { Some(with) });
        }
    }
    let pages = glob_relative(&directory, "*.html");
    let first = match pages.first() {
        Some(path) => path,
        None => return Ok(None),
    };
    let relative = match first.strip_prefix(paths::root()) {
        Ok(rest) => paths::to_posix(rest),
        Err(_) => paths::to_posix(first),
    };
    let values = vec![relative];
    let with = with_partials(&values)?;
    Ok(if with.is_empty() { None } else { Some(with) })
}

fn drop_tail_chars(text: &str, count: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= count {
        return String::new();
    }
    chars[..chars.len() - count].iter().collect()
}

fn load_assets() -> Result<Vec<Asset>, String> {
    let refs = references()?;
    let titles = page_titles()?;
    let apps = registry::apps()?;
    let mut out: Vec<Asset> = Vec::new();
    for (name, pages) in refs {
        let kind = asset_kind(name)?;
        let stem = drop_tail_chars(name, 4);
        let app_id = if kind == "screen" {
            drop_tail_chars(&stem, "-screen".len())
        } else {
            drop_tail_chars(&stem, "-flow".len())
        };
        let mut sources: Vec<String> = Vec::new();
        let mut focus = String::new();
        if kind == "screen" || kind == "flow" {
            sources = match screen_sources(&app_id)? {
                Some(sources) => sources,
                None => Vec::new(),
            };
            if kind == "screen" {
                focus = SCREEN_FOCUS
                    .iter()
                    .find(|item| item.0 == app_id)
                    .map_or(String::new(), |item| item.1.to_owned());
            }
        }
        let title = if let Some(app) = apps.get(&app_id) {
            app.title.clone()
        } else if let Some(title) = titles.get(name) {
            title.clone()
        } else {
            app_id.clone()
        };
        out.push(Asset {
            name: name.clone(),
            kind,
            app_id,
            sources,
            focus,
            title,
            referenced_by: pages.clone(),
            note: String::new(),
        });
    }
    out.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(out)
}

pub fn assets() -> Result<&'static Vec<Asset>, String> {
    static ASSETS: OnceLock<Result<Vec<Asset>, String>> = OnceLock::new();
    match ASSETS.get_or_init(load_assets) {
        Ok(assets) => Ok(assets),
        Err(error) => Err(error.clone()),
    }
}

pub fn on_disk() -> Vec<String> {
    let mut names: Vec<String> = direct_children(&paths::suite_assets())
        .into_iter()
        .filter(|path| {
            path.is_file() && path.extension().and_then(|value| value.to_str()) == Some("svg")
        })
        .filter_map(|path| path.file_name().map(|value| value.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names
}

pub fn orphans() -> Result<Vec<String>, String> {
    let refs = references()?;
    Ok(on_disk()
        .into_iter()
        .filter(|name| !refs.contains_key(name))
        .collect())
}

pub fn phantoms() -> Result<Vec<Asset>, String> {
    let mut out = Vec::new();
    for asset in assets()? {
        if asset.kind == "screen" && asset.sources.is_empty() {
            out.push(asset.clone());
        }
    }
    Ok(out)
}

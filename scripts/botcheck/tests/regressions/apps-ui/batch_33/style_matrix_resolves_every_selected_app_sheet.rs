//! Port of `botui/ui/suite/tests/issue_3552_offline.js`.

use crate::batch_33::common::{
    all_re_captures, has_re, normalize_path, read_repo, read_suite, strip_css_comments,
    suite_root,
};
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const SELECTED: &[&str] = &[
    "designer",
    "clock",
    "weather",
    "calculator",
    "timer",
    "notepad",
    "plugins",
    "recycle",
];

const TOKEN_FILES: &[&str] = &[
    "css/identity-tokens.css",
    "identity/tokens.css",
    "css/palette-tokens.css",
    "css/palette-tokens-part2.css",
];

fn route_for(id: &str) -> String {
    let registry = read_suite("js/window-manager/01_registry.js");
    let pattern = format!(r#"id: "{}"[^\n]*hxGet: "([^"]+)""#, regex::escape(id));
    let matches = all_re_captures(&registry, &pattern);
    assert!(
        !matches.is_empty(),
        "registry has no route for {id}"
    );
    matches[0][0].clone()
}

fn route_file(route: &str) -> PathBuf {
    let clean = route
        .trim_start_matches("/suite/")
        .split('?')
        .next()
        .unwrap_or(route);
    suite_root().join(clean)
}

fn css_path(href: &str, base: &Path) -> PathBuf {
    let clean = href.split('?').next().unwrap_or(href);
    let clean = clean.split('#').next().unwrap_or(clean);
    assert!(
        !has_re(clean, r"^(https?:)?//"),
        "external stylesheet leaked: {href}"
    );
    if clean.starts_with('/') {
        assert!(
            clean.starts_with("/suite/"),
            "stylesheet outside /suite: {href}"
        );
        return suite_root().join(clean.trim_start_matches("/suite/"));
    }
    normalize_path(&base.join(clean))
}

fn link_hrefs(html: &str) -> Vec<String> {
    let mut hrefs = Vec::new();
    let tag_re = Regex::new(r"(?i)<link\b[^>]*>").ok();
    let rel_re = Regex::new(r#"(?i)rel\s*=\s*["']stylesheet["']"#).ok();
    let href_re = Regex::new(r#"(?i)href\s*=\s*["']([^"']+)["']"#).ok();
    if let (Some(tag_re), Some(rel_re), Some(href_re)) = (tag_re, rel_re, href_re) {
        for tag in tag_re.find_iter(html) {
            let text = tag.as_str();
            if !rel_re.is_match(text) {
                continue;
            }
            if let Some(caps) = href_re.captures(text) {
                if let Some(href) = caps.get(1) {
                    hrefs.push(href.as_str().to_string());
                }
            }
        }
    }
    hrefs
}

fn css_graph(file: &Path, seen: &mut BTreeSet<PathBuf>, depth: usize) -> Vec<PathBuf> {
    let canonical = normalize_path(file);
    if seen.contains(&canonical) || depth > 6 {
        return Vec::new();
    }
    seen.insert(canonical.clone());
    assert!(
        file.exists(),
        "missing stylesheet {}",
        file.strip_prefix(suite_root()).unwrap_or(file).display()
    );
    let text = strip_css_comments(&fs::read_to_string(file).unwrap_or_default());
    let mut files = vec![canonical.clone()];
    let import_re =
        Regex::new(r#"(?i)@import\s+(?:url\(\s*)?["']?([^"')]+)["']?\s*\)?[^;]*;"#).ok();
    if let (Some(import_re), Some(parent)) = (import_re, file.parent()) {
        let targets: Vec<String> = import_re
            .captures_iter(&text)
            .filter_map(|caps| caps.get(1).map(|m| m.as_str().trim().to_string()))
            .collect();
        for target in targets {
            let next = css_path(&target, parent);
            files.extend(css_graph(&next, seen, depth + 1));
        }
    }
    files
}

fn style_files_for(route: &str) -> Vec<PathBuf> {
    let html = fs::read_to_string(route_file(route)).unwrap_or_default();
    let hrefs = link_hrefs(&html);
    assert!(!hrefs.is_empty(), "no stylesheet link for {route}");
    let keys: Vec<String> = hrefs
        .iter()
        .map(|href| href.split('?').next().unwrap_or(href).to_string())
        .collect();
    for key in &keys {
        let count = keys.iter().filter(|other| *other == key).count();
        assert!(
            count == 1,
            "stylesheet loaded twice on {route}: {key}"
        );
    }
    let mut seen = BTreeSet::new();
    let mut files = Vec::new();
    for href in &hrefs {
        files.extend(css_graph(&css_path(href, Path::new(".")), &mut seen, 0));
    }
    files
}

fn token_definitions(files: &[PathBuf]) -> BTreeSet<String> {
    let token_re = Regex::new(r"(--id-[a-z0-9-]+)\s*:").ok();
    let mut defs = BTreeSet::new();
    let mut add = |text: &str| {
        if let Some(re) = &token_re {
            for caps in re.captures_iter(text) {
                if let Some(name) = caps.get(1) {
                    defs.insert(name.as_str().to_string());
                }
            }
        }
    };
    for name in TOKEN_FILES {
        let file = suite_root().join(name);
        if file.exists() {
            add(&fs::read_to_string(&file).unwrap_or_default());
        }
    }
    for file in files {
        add(&fs::read_to_string(file).unwrap_or_default());
    }
    defs
}

#[test]
fn style_matrix_resolves_every_selected_app_sheet_exactly_once() {
    for id in SELECTED {
        let files = style_files_for(&route_for(id));
        for file in files {
            assert!(
                file.extension().and_then(|value| value.to_str()) == Some("css"),
                "{id} loads a non-CSS asset: {}",
                file.display()
            );
        }
    }
}

#[test]
fn selected_app_fragments_declare_the_owning_surface() {
    for id in SELECTED {
        let html = fs::read_to_string(route_file(&route_for(id))).unwrap_or_default();
        let marker = format!(r#"data-gb-app="{id}""#);
        assert!(
            html.contains(&marker),
            "{id} fragment does not declare data-gb-app={id}"
        );
    }
    let designer = read_repo("botui/ui/suite/designer.html");
    assert_eq!(
        designer.matches("/suite/designer.css").count(),
        1,
        "Designer loads designer.css once"
    );
}

#[test]
fn no_selected_app_leaves_an_unresolved_identity_token() {
    let var_re = Regex::new(r"var\(\s*(--id-[a-z0-9-]+)\s*\)").ok();
    for id in SELECTED {
        let files = style_files_for(&route_for(id));
        let defs = token_definitions(&files);
        for file in files {
            let text = strip_css_comments(&fs::read_to_string(&file).unwrap_or_default());
            if let Some(re) = &var_re {
                for caps in re.captures_iter(&text) {
                    if let Some(name) = caps.get(1) {
                        let token = name.as_str();
                        assert!(
                            defs.contains(token),
                            "{id} uses unresolved token {token} in {}",
                            file.file_name().and_then(|v| v.to_str()).unwrap_or("")
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn selected_app_css_never_paints_the_shell_or_another_window() {
    let universal_re = Regex::new(r"(?m)^\s*\*\s*[,{]").ok();
    let body_re = Regex::new(r"(?m)^\s*body\s*\{").ok();
    let root_re = Regex::new(r"(?m)^\s*:root\s*\{").ok();
    for id in SELECTED {
        for file in style_files_for(&route_for(id)) {
            let rel = file
                .strip_prefix(normalize_path(&suite_root()))
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with("css/") || rel.starts_with("identity/") || rel.starts_with("js/") {
                continue;
            }
            let text = strip_css_comments(&fs::read_to_string(&file).unwrap_or_default());
            let base = file.file_name().and_then(|v| v.to_str()).unwrap_or("");
            assert!(
                !universal_re.as_ref().map_or(false, |re| re.is_match(&text)),
                "{id} leaks a global universal reset in {base}"
            );
            assert!(
                !body_re.as_ref().map_or(false, |re| re.is_match(&text)),
                "{id} leaks a global body rule in {base}"
            );
            assert!(
                !root_re.as_ref().map_or(false, |re| re.is_match(&text)),
                "{id} leaks root variables in {base}"
            );
        }
    }
}

#[derive(Clone)]
enum LinkState {
    Loading,
    Failed,
}

struct MiniBody {
    app_id: String,
    style: String,
    ready: bool,
    inner_html: String,
    links: Vec<LinkState>,
    timed_out: bool,
    pending_style: Option<String>,
}

impl MiniBody {
    fn new() -> Self {
        Self {
            app_id: String::new(),
            style: String::new(),
            ready: false,
            inner_html: String::new(),
            links: Vec::new(),
            timed_out: false,
            pending_style: None,
        }
    }

    fn window_app_id(id: &str) -> String {
        id.split('-').next().unwrap_or(id).to_string()
    }

    fn inject_body_content(&mut self, id: &str, html: &str) {
        self.app_id = Self::window_app_id(id);
        self.style = "loading".to_string();
        self.ready = false;
        self.inner_html = format!(
            "<div class=\"gb-window-loading\" role=\"status\"></div><div class=\"gb-window-content\">{html}</div>"
        );
        self.reveal_when_ready();
    }

    fn reveal_when_ready(&mut self) {
        if self.ready {
            return;
        }
        if self.links.is_empty() {
            self.finish(None);
            return;
        }
        if self.timed_out {
            let remaining = self
                .links
                .iter()
                .filter(|state| matches!(state, LinkState::Loading))
                .count();
            let failed = self
                .links
                .iter()
                .any(|state| matches!(state, LinkState::Failed));
            let style = if failed {
                "failed"
            } else if remaining > 0 {
                "timed-out"
            } else {
                "ready"
            };
            self.finish(Some(style));
        }
    }

    fn finish(&mut self, explicit_style: Option<&str>) {
        let failed = self
            .links
            .iter()
            .any(|state| matches!(state, LinkState::Failed));
        let style = if failed {
            "failed".to_string()
        } else {
            explicit_style.unwrap_or("ready").to_string()
        };
        self.pending_style = Some(style);
    }

    fn flush(&mut self) {
        if let Some(style) = self.pending_style.take() {
            self.ready = true;
            self.style = style;
        }
    }

    fn fail_link(&mut self, index: usize) {
        if let Some(slot) = self.links.get_mut(index) {
            *slot = LinkState::Failed;
        }
        let remaining = self
            .links
            .iter()
            .filter(|state| matches!(state, LinkState::Loading))
            .count();
        if remaining == 0 {
            self.finish(Some("failed"));
        }
    }

    fn timeout(&mut self) {
        self.timed_out = true;
        self.reveal_when_ready();
    }

    fn ensure_window_styles(&mut self) {
        if self.ready {
            return;
        }
        self.reveal_when_ready();
    }
}

struct MiniWindow {
    width: f64,
    narrow: bool,
    width_state: String,
}

impl MiniWindow {
    fn new(width: f64) -> Self {
        Self {
            width,
            narrow: false,
            width_state: String::new(),
        }
    }

    fn sync_width_state(&mut self) {
        self.narrow = self.width > 0.0 && self.width < 720.0;
        self.width_state = if self.narrow { "narrow" } else { "wide" }.to_string();
    }
}

#[cfg(test)]
#[path = "style_matrix_resolves_every_selected_app_sheet/window_tests.rs"]
mod window_tests;

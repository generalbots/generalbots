use regex::{Captures, Regex};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

pub(super) struct Markdown {
    link: Regex,
    href: Regex,
    md_link: Regex,
    scheme: Regex,
    summary_heading: Regex,
    summary_link: Regex,
    leading_h1: Regex,
    h1: Regex,
    heading: Regex,
    fence: Regex,
    formatting: Regex,
    sentence: Regex,
    slug_punctuation: Regex,
}

#[derive(Serialize)]
pub(super) struct Heading {
    depth: usize,
    text: String,
    id: String,
}

impl Markdown {
    pub(super) fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            link: Regex::new(r"\[([^\]]+)\]\(([^)\s]+?)(#[^)]*)?\)")?,
            href: Regex::new(r#"(href=")([^"]+)(")"#)?,
            md_link: Regex::new(r"\]\(([^)\s#]+?\.md)(#[^)]*)?\)")?,
            scheme: Regex::new(r"^[a-z][a-z0-9+.-]*:")?,
            summary_heading: Regex::new(r"^#\s+(.+?)\s*$")?,
            summary_link: Regex::new(r"^\s*(?:[-*]\s+)?\[(.+?)\]\((.+?)\)\s*$")?,
            leading_h1: Regex::new(r"^#\s+")?,
            h1: Regex::new(r"^#\s+\S")?,
            heading: Regex::new(r"^(#{2,3})\s+(.+?)\s*$")?,
            fence: Regex::new(r"(?s)```.*?```")?,
            formatting: Regex::new(r"[#>*_`\-]+")?,
            sentence: Regex::new(r"^(.+?[.!?])(\s|$)")?,
            slug_punctuation: Regex::new(r"[^\p{L}\p{N}_\s-]")?,
        })
    }

    pub(super) fn summary_heading<'a>(&self, line: &'a str) -> Option<&'a str> {
        Some(self.summary_heading.captures(line)?.get(1)?.as_str().trim())
    }

    pub(super) fn summary_link<'a>(&self, line: &'a str) -> Option<(&'a str, &'a str)> {
        let captures = self.summary_link.captures(line)?;
        let title = captures.get(1)?.as_str().trim();
        let target = captures.get(2)?.as_str().split('#').next()?;
        Some((title, target))
    }

    pub(super) fn edition(&self, body: &str, slug: &str, known: &BTreeSet<&str>) -> String {
        let base = slug.rsplit_once('/').map_or("", |(base, _)| base);
        self.md_link
            .replace_all(body.trim(), |link: &Captures<'_>| {
                let target = &link[1];
                let fragment = link.get(2).map_or("", |value| value.as_str());
                let joined = if base.is_empty() || target.starts_with('/') {
                    target.to_string()
                } else {
                    format!("{base}/{target}")
                };
                let resolved = normalized_posix(&joined);
                if resolved
                    .strip_suffix(".md")
                    .is_some_and(|slug| known.contains(slug))
                {
                    format!("]({}.html{fragment})", &target[..target.len() - 3])
                } else {
                    link[0].to_string()
                }
            })
            .into_owned()
    }

    pub(super) fn legacy(
        &self,
        raw: &str,
        page: &Path,
        source: &Path,
        known: &BTreeSet<&str>,
    ) -> String {
        let raw = if raw.starts_with("---") {
            raw.get(3..)
                .and_then(|tail| tail.find("\n---"))
                .map_or(raw, |end| &raw[end + 7..])
        } else {
            raw
        };
        let raw = match raw.trim_start_matches('\n').split_once('\n') {
            Some((first, rest)) if self.leading_h1.is_match(first) => rest.trim_start_matches('\n'),
            None if self.leading_h1.is_match(raw.trim_start_matches('\n')) => "",
            _ => raw,
        };
        let directory = page.parent().unwrap_or(source);
        let md_links = self.link.replace_all(raw, |link: &Captures<'_>| {
            let fragment = link.get(3).map_or("", |value| value.as_str());
            match self.legacy_target(&link[2], directory, source, known) {
                Some(target) => format!("[{}]({target}{fragment})", &link[1]),
                None => link[1].to_string(),
            }
        });
        let html_links = self.href.replace_all(&md_links, |link: &Captures<'_>| {
            match self.legacy_target(&link[2], directory, source, known) {
                Some(target) => format!("{}{target}{}", &link[1], &link[3]),
                None => link[0].to_string(),
            }
        });
        let mut in_fence = false;
        lines(&html_links)
            .map(|line| {
                if line.trim_start().starts_with("```") {
                    in_fence = !in_fence;
                } else if !in_fence && self.h1.is_match(line) {
                    let rest = line[1..].trim_start();
                    return format!("## {rest}");
                }
                line.to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn legacy_target(
        &self,
        target: &str,
        directory: &Path,
        source: &Path,
        known: &BTreeSet<&str>,
    ) -> Option<String> {
        if target.is_empty() || target.starts_with('#') || self.scheme.is_match(target) {
            return Some(target.to_string());
        }
        if target.starts_with('/') {
            if target.starts_with("/assets/") {
                return Some(target.to_string());
            }
            let (path, fragment) = target.split_once('#').unwrap_or((target, ""));
            let local = path.trim_start_matches('/');
            let slug = local.strip_suffix(".html").unwrap_or(local);
            if known.contains(slug) {
                return Some(target.to_string());
            }
            return Some(if fragment.is_empty() {
                format!("https://generalbots.org{path}")
            } else {
                format!("https://generalbots.org{path}#{fragment}")
            });
        }
        let resolved = resolve_path(&directory.join(target));
        let Ok(rel) = resolved.strip_prefix(source) else {
            return Some(target.to_string());
        };
        let relative = if rel.as_os_str().is_empty() {
            ".".into()
        } else {
            rel.to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/")
        };
        let slug = if target.ends_with(".md") {
            let slug = relative.strip_suffix(".md").unwrap_or(&relative);
            if let Some(dir) = slug.strip_suffix("/README") {
                format!("{dir}/index")
            } else {
                slug.to_string()
            }
        } else if target.ends_with(".html") {
            relative
                .strip_suffix(".html")
                .unwrap_or(&relative)
                .to_string()
        } else if target.ends_with('/') {
            format!("{}/index", relative.trim_end_matches('/'))
        } else if relative.starts_with("assets/") {
            return Some(format!("/{relative}"));
        } else {
            return Some(target.to_string());
        };
        known
            .contains(slug.as_str())
            .then(|| format!("/{slug}.html"))
    }

    pub(super) fn description(&self, body: &str) -> String {
        let no_code = self.fence.replace_all(body, "");
        let no_formatting = self.formatting.replace_all(&no_code, " ");
        let text = words(&no_formatting).collect::<Vec<_>>().join(" ");
        let sentence = self
            .sentence
            .captures(&text)
            .and_then(|value| value.get(1))
            .map_or(text.as_str(), |value| value.as_str());
        if let Some((end, _)) = sentence.char_indices().nth(170) {
            let last = sentence[..end]
                .char_indices()
                .next_back()
                .map_or(0, |(start, _)| start);
            format!("{}…", sentence[..last].trim_end())
        } else {
            sentence.to_string()
        }
    }

    pub(super) fn headings(&self, body: &str) -> Vec<Heading> {
        lines(body)
            .filter_map(|line| {
                let value = self.heading.captures(line)?;
                let text = &value[2];
                let lower = text.to_lowercase();
                let plain = self.slug_punctuation.replace_all(&lower, "");
                Some(Heading {
                    depth: value[1].len(),
                    text: text.to_string(),
                    id: words(&plain).collect::<Vec<_>>().join("-"),
                })
            })
            .collect()
    }
}

pub(super) fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator([
        '\n', '\r', '\x0b', '\x0c', '\x1c', '\x1d', '\x1e', '\u{85}', '\u{2028}', '\u{2029}',
    ])
}

pub(super) fn newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|ch: char| ch.is_whitespace() || ('\x1c'..='\x1f').contains(&ch))
        .filter(|word| !word.is_empty())
}

fn normalized_posix(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut components = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if components.last().is_some_and(|last| *last != "..") => {
                components.pop();
            }
            ".." if absolute => {}
            _ => components.push(part),
        }
    }
    let prefix = if path.starts_with("//") && !path.starts_with("///") {
        "//"
    } else if absolute {
        "/"
    } else {
        ""
    };
    format!("{prefix}{}", components.join("/"))
}

// Resolve existing ancestors as pathlib.resolve does, including symlinks in
// paths whose leaf has no corresponding source file.
pub(super) fn resolve_path(path: &Path) -> PathBuf {
    let mut resolved = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir if resolved.file_name().is_some() => {
                resolved.pop();
            }
            Component::ParentDir if resolved.has_root() => {}
            Component::Normal(_) => {
                resolved.push(part);
                if let Ok(canonical) = resolved.canonicalize() {
                    resolved = canonical;
                }
            }
            _ => resolved.push(part),
        }
    }
    resolved
}

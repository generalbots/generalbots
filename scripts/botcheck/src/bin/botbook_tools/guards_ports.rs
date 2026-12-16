//! Version and port guards.

use crate::guards_core::{
    page_files, services_for, sorted_ports, violation, Violation, ANCHORED_SERVICES,
    PRODUCT_MAJORS, SERVICES,
};
use crate::util::{read_lossy, rel_posix};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(crate) fn product_version(root: &Path) -> Result<String, String> {
    let path = root.join("Cargo.toml");
    let text = read_lossy(&path)?;
    let pattern = Regex::new(r#"(?m)^version\s*=\s*"([^"]+)""#)
        .map_err(|error| error.to_string())?;
    Ok(pattern
        .captures(&text)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().to_owned())
        .unwrap_or_default())
}

pub(crate) fn check_versions(root: &Path, book: &Path) -> Result<Vec<Violation>, String> {
    let current = product_version(root)?;
    if current.is_empty() {
        return Ok(vec![violation(
            "VERSION_DRIFT",
            "Cargo.toml",
            1,
            "version",
            "no version in Cargo.toml",
        )]);
    }
    let version_re = Regex::new(
        r"(?i)(?:General\s*Bots|BotBook)[^\n]{0,40}?\bv?(\d+\.\d+\.\d+)\b|\bv(\d+\.\d+\.\d+)\b",
    )
    .map_err(|error| error.to_string())?;
    let major = current.split('.').next().unwrap_or(current.as_str());
    let bare = Regex::new(&format!(r"\b{}\.\d+\.\d+\b", regex::escape(major)))
        .map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for path in page_files(book) {
        let rel = rel_posix(&path, book);
        let text = read_lossy(&path)?;
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            for captures in version_re.captures_iter(line) {
                let claimed = captures
                    .get(1)
                    .or_else(|| captures.get(2))
                    .map(|value| value.as_str());
                let Some(claimed) = claimed else {
                    continue;
                };
                if captures.get(1).is_none() {
                    let claimed_major = claimed.split('.').next().unwrap_or("");
                    if !PRODUCT_MAJORS.contains(&claimed_major) {
                        continue;
                    }
                }
                if claimed != current.as_str() {
                    out.push(violation(
                        "VERSION_DRIFT",
                        &format!("botbook/src/{rel}"),
                        number,
                        claimed,
                        format!("claims version {claimed}, Cargo.toml has {current}"),
                    ));
                }
            }
            for found in bare.find_iter(line) {
                let claimed = found.as_str();
                if claimed != current.as_str() {
                    out.push(violation(
                        "VERSION_DRIFT",
                        &format!("botbook/src/{rel}"),
                        number,
                        claimed,
                        format!("claims version {claimed}, Cargo.toml has {current}"),
                    ));
                }
            }
        }
    }
    Ok(out)
}

fn byte_to_char(text: &str, byte_index: usize) -> usize {
    text.get(..byte_index).map_or(0, |prefix| prefix.chars().count())
}

fn service_regex() -> Result<Regex, String> {
    let mut names: Vec<&str> = SERVICES.iter().map(|(name, _)| *name).collect();
    names.sort_by(|left, right| right.len().cmp(&left.len()));
    let alternation: Vec<String> = names.iter().map(|name| regex::escape(name)).collect();
    Regex::new(&format!(r"\b({})\b", alternation.join("|")))
        .map_err(|error| error.to_string())
}

pub(crate) fn check_ports(book: &Path) -> Result<Vec<Violation>, String> {
    let service_re = service_regex()?;
    let port_re = Regex::new(r"\bport\s+(\d{2,5})\b|:(\d{4,5})\b")
        .map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for path in page_files(book) {
        let rel = rel_posix(&path, book);
        let text = read_lossy(&path)?;
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let lowered = line.to_lowercase();
            let named: HashSet<String> = service_re
                .find_iter(&lowered)
                .map(|found| found.as_str().to_owned())
                .collect();
            if named.len() != 1 {
                continue;
            }
            let Some(name) = named.into_iter().next() else {
                continue;
            };
            let name_re = Regex::new(&format!(r"\b{}\b", regex::escape(&name)))
                .map_err(|error| error.to_string())?;
            let near: Vec<usize> = name_re
                .find_iter(&lowered)
                .map(|found| byte_to_char(&lowered, found.start()))
                .collect();
            for captures in port_re.captures_iter(line) {
                let Some(full) = captures.get(0) else {
                    continue;
                };
                let position = byte_to_char(line, full.start());
                let distance = near
                    .iter()
                    .map(|start| start.abs_diff(position))
                    .min()
                    .unwrap_or(usize::MAX);
                if distance > 30 {
                    continue;
                }
                let port = match captures
                    .get(1)
                    .or_else(|| captures.get(2))
                    .and_then(|value| value.as_str().parse::<u32>().ok())
                {
                    Some(port) => port,
                    None => continue,
                };
                if captures.get(1).is_none() && !ANCHORED_SERVICES.contains(&name.as_str()) {
                    continue;
                }
                let expected = services_for(&name).unwrap_or(&[]);
                if !expected.contains(&port) {
                    out.push(violation(
                        "PORT_DRIFT",
                        &format!("botbook/src/{rel}"),
                        number,
                        &format!("{name}:{port}"),
                        format!(
                            "documents {name} on port {port}, AGENTS.md says {}",
                            sorted_ports(&name)
                        ),
                    ));
                }
            }
        }
    }
    Ok(out)
}

pub(crate) fn check_port_table(root: &Path) -> Result<Vec<Violation>, String> {
    let agents = root.join("AGENTS.md");
    let text = if agents.is_file() {
        read_lossy(&agents)?
    } else {
        String::new()
    };
    let pattern = Regex::new(r"(\d{2,5})\s*=\s*([a-z][a-z ]*)")
        .map_err(|error| error.to_string())?;
    let mut table: HashMap<String, u32> = HashMap::new();
    for captures in pattern.captures_iter(&text) {
        let port = captures
            .get(1)
            .and_then(|value| value.as_str().parse::<u32>().ok());
        let name = captures.get(2).map(|value| value.as_str().trim().to_owned());
        if let (Some(port), Some(name)) = (port, name) {
            table.insert(name, port);
        }
    }
    let mut out = Vec::new();
    for name in ["botserver", "suite", "cloud", "login"] {
        if let Some(documented) = table.get(name) {
            let expected = services_for(name).unwrap_or(&[]);
            if !expected.contains(documented) {
                out.push(violation(
                    "PORT_TABLE",
                    "AGENTS.md",
                    1,
                    &format!("{name}:{documented}"),
                    format!(
                        "AGENTS.md lists {name} on {documented}, guard expects {}",
                        sorted_ports(name)
                    ),
                ));
            }
        }
    }
    Ok(out)
}

//! Guard #2337/#3669: every registry app has a recorded transport.

use regex::Regex;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const ALLOWED: [&str; 3] = ["stateful-exception", "hybrid", "htmx-first"];
const EXPECTED_STATEFUL: usize = 14;
const EXPECTED_HYBRID: usize =5;
const EXPECTED_HTMX: usize = 6;

struct Data {
    apps: BTreeSet<String>,
    registry_ids: BTreeSet<String>,
    registry: HashMap<String, String>,
    unknown: BTreeSet<String>,
}

fn parse(product: &str, source: &str, registry_source: &str, entry: &Regex, unknown_block: &Regex, unknown_id: &Regex, registry_entry: &Regex) -> Data {
    let mut apps = BTreeSet::new();
    for line in product.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("apps=") {
            apps = rest.split(',').map(str::trim).filter(|a| !a.is_empty()).map(str::to_string).collect();
        }
    }
    let mut registry = HashMap::new();
    for caps in entry.captures_iter(source) {
        if let (Some(id), Some(kind)) = (caps.get(1), caps.get(2)) {
            registry.insert(id.as_str().to_string(), kind.as_str().to_string());
        }
    }
    let mut unknown = BTreeSet::new();
    if let Some(block) = unknown_block.captures(source).and_then(|caps| caps.get(1)) {
        for caps in unknown_id.captures_iter(block.as_str()) {
            if let Some(id) = caps.get(1) {
                unknown.insert(id.as_str().to_string());
            }
        }
    }
    let mut registry_ids = BTreeSet::new();
    if let Some(start) = registry_source.find("const APPS_REGISTRY = [") {
        if let Some(relative_end) = registry_source[start..].find("];") {
            let slice = &registry_source[start..start + relative_end];
            for caps in registry_entry.captures_iter(slice) {
                if let Some(id) = caps.get(1) {
                    registry_ids.insert(id.as_str().to_string());
                }
            }
        }
    }
    Data { apps, registry_ids, registry, unknown }
}

fn load(root: &Path, entry: &Regex, unknown_block: &Regex, unknown_id: &Regex, registry_entry: &Regex) -> Result<Data, Box<dyn std::error::Error>> {
    let product = fs::read_to_string(root.join("botserver/.product"))?;
    let source = fs::read_to_string(root.join("botui/ui/suite/js/app-transport.js"))?;
    let registry_source = fs::read_to_string(root.join("botui/ui/suite/js/window-manager/01_registry.js"))?;
    Ok(parse(&product, &source, &registry_source, entry, unknown_block, unknown_id, registry_entry))
}

fn count_kind(data: &Data, kind: &str) -> usize {
    data.registry.values().filter(|value| value.as_str() == kind).count()
}

fn check(data: &Data) -> bool {
    let classified: HashSet<&String> = data.registry.keys().collect();
    let unknown: HashSet<&String> = data.unknown.iter().collect();
    let registry_ids: HashSet<&String> = data.registry_ids.iter().collect();
    let apps: HashSet<&String> = data.apps.iter().collect();
    let mut unclassified: Vec<&String> = registry_ids.iter().copied().filter(|id| !classified.contains(id) && !unknown.contains(id)).collect();
    unclassified.sort();
    let mut orphan_unknown: Vec<&String> = unknown.iter().copied().filter(|id| !registry_ids.contains(id)).collect();
    orphan_unknown.sort();
    let mut conflicting: Vec<&String> = classified.intersection(&unknown).copied().collect();
    conflicting.sort();
    let mut missing_active: Vec<&String> = apps.iter().copied().filter(|id| !classified.contains(id) && !unknown.contains(id)).collect();
    missing_active.sort();
    let stateful = count_kind(data, "stateful-exception");
    let hybrid = count_kind(data, "hybrid");
    let htmx = count_kind(data, "htmx-first");
    let mut problems = Vec::new();
    if data.registry.len() != 25 {
        problems.push(format!("classifications={} (expected 25)", data.registry.len()));
    }
    if stateful != EXPECTED_STATEFUL || hybrid != EXPECTED_HYBRID || htmx != EXPECTED_HTMX {
        problems.push(format!("counts={{stateful-exception: {stateful}, hybrid: {hybrid}, htmx-first: {htmx}}} (expected {{stateful-exception: {EXPECTED_STATEFUL}, hybrid: {EXPECTED_HYBRID}, htmx-first: {EXPECTED_HTMX}}})"));
    }
    if !unclassified.is_empty() { problems.push(format!("registry apps without a transport={unclassified:?}")); }
    if !orphan_unknown.is_empty() { problems.push(format!("unknown ids outside the registry={orphan_unknown:?}")); }
    if !conflicting.is_empty() { problems.push(format!("classified and unknown={conflicting:?}")); }
    if !missing_active.is_empty() { problems.push(format!("active apps without a transport={missing_active:?}")); }
    if problems.is_empty() {
        let mut active_unknown: Vec<&String> = apps.intersection(&unknown).copied().collect();
        active_unknown.sort();
        println!("app transport: OK ({} classified, {} explicit unknown, {} registry apps, active unknown={active_unknown:?})", data.registry.len(), data.unknown.len(), data.registry_ids.len());
        true
    } else {
        println!("app transport: FAIL ({})", problems.join("; "));
        false
    }
}

fn self_test(data: &Data) -> bool {
    let mut ok = true;
    if data.apps.is_empty() || data.registry_ids.is_empty() || data.registry.is_empty() {
        eprintln!("app transport self-test: FAIL empty product, registry or transport");
        ok = false;
    }
    if data.registry.len() != 25 {
        eprintln!("app transport self-test: FAIL expected 25 classifications, found {}", data.registry.len());
        ok = false;
    }
    if data.registry.values().any(|value| !ALLOWED.contains(&value.as_str())) {
        eprintln!("app transport self-test: FAIL invalid classification");
        ok = false;
    }
    if !check(data) { ok = false; }
    if ok {
        println!("app transport self-test: ok ({} classified, {} explicit unknown, {} active apps)", data.registry.len(), data.unknown.len(), data.apps.len());
    }
    ok
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let entry = Regex::new(r#""([a-z0-9-]+)"\s*:\s*"(htmx-first|hybrid|stateful-exception)""#)?;
    let unknown_block = Regex::new(r"var unauditedIds = \[([\s\S]*?)\];")?;
    let unknown_id = Regex::new(r#""([a-z0-9-]+)""#)?;
    let registry_entry = Regex::new(r#"\{ id: "([^"]+)""#)?;
    let data = load(&root, &entry, &unknown_block, &unknown_id, &registry_entry)?;
    let selftest = env::args().skip(1).any(|arg| arg == "--self-test");
    if selftest {
        return Ok(if self_test(&data) { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    Ok(if check(&data) { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-app-transport: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_kinds_are_the_three_transports() {
        assert!(ALLOWED.contains(&"htmx-first"));
        assert_eq!(EXPECTED_STATEFUL + EXPECTED_HYBRID + EXPECTED_HTMX, 25);
    }
}

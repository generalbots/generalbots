//! Port of botui/ui/suite/tests/webtest-route-contract/11_observe_stubs.js.

use super::route_harness::{
    canonical, curated_inventory, declared_gaps, inventory, line_of, route_registrations,
    rust_files, Gap, CATALOG_MOD,
};
use super::support::{exists, read, require_text};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct Tombstone {
    pub handler: String,
    pub canonical: String,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct StubFunction {
    pub name: String,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct StubFacts {
    pub occurrences: Vec<String>,
    pub files: BTreeSet<String>,
    pub todo: Vec<String>,
    pub functions: Vec<StubFunction>,
    pub tombstones: Vec<Tombstone>,
}

fn regex(pattern: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(rx) => Some(rx),
        Err(error) => {
            assert!(false, "bad stub regex /{pattern}/: {error}");
            None
        }
    }
}

fn compute_stub_facts() -> StubFacts {
    let mut facts = StubFacts {
        occurrences: Vec::new(),
        files: BTreeSet::new(),
        todo: Vec::new(),
        functions: Vec::new(),
        tombstones: Vec::new(),
    };
    let gap_rx = match regex(r"StatusCode::NOT_IMPLEMENTED") {
        Some(rx) => rx,
        None => return facts,
    };
    let incomplete_rx = match regex(r"\b(todo!|unimplemented!)\s*\(") {
        Some(rx) => rx,
        None => return facts,
    };
    let fn_start_rx = match regex(
        r"(?m)^[ \t]*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+",
    ) {
        Some(rx) => rx,
        None => return facts,
    };
    let fn_name_rx = match regex(
        r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)",
    ) {
        Some(rx) => rx,
        None => return facts,
    };
    let gone_rx = match regex(r#"gone_handler!\s*\(\s*([A-Za-z_]\w*)\s*,\s*"([^"]+)"\s*\)"#) {
        Some(rx) => rx,
        None => return facts,
    };
    for rel in rust_files() {
        let text = read(&rel);
        for found in gap_rx.find_iter(&text) {
            facts
                .occurrences
                .push(format!("{rel}:{}", line_of(&text, found.start())));
        }
        if !facts.occurrences.is_empty() && gap_rx.is_match(&text) {
            facts.files.insert(rel.clone());
        }
        for caps in incomplete_rx.captures_iter(&text) {
            let whole = match caps.get(0) {
                Some(m) => m,
                None => continue,
            };
            facts.todo.push(format!(
                "{rel}:{} {}",
                line_of(&text, whole.start()),
                whole.as_str()
            ));
        }
        let starts: Vec<usize> = fn_start_rx
            .find_iter(&text)
            .map(|found| found.start())
            .collect();
        for (index, start) in starts.iter().enumerate() {
            let end = match starts.get(index + 1) {
                Some(next) => *next,
                None => text.len(),
            };
            let block = match text.get(*start..end) {
                Some(value) => value,
                None => continue,
            };
            if !block.contains("StatusCode::NOT_IMPLEMENTED") {
                continue;
            }
            let trimmed = text
                .get(*start..)
                .unwrap_or("")
                .trim_start_matches(|ch| ch == ' ' || ch == '\t');
            let name = match fn_name_rx.captures(trimmed) {
                Some(caps) => match caps.get(1) {
                    Some(m) => m.as_str().to_string(),
                    None => "?".to_string(),
                },
                None => "?".to_string(),
            };
            facts.functions.push(StubFunction {
                name,
                source: format!("{rel}:{}", line_of(&text, *start)),
            });
        }
        for caps in gone_rx.captures_iter(&text) {
            let handler = match caps.get(1) {
                Some(m) => m.as_str().to_string(),
                None => continue,
            };
            let target = match caps.get(2) {
                Some(m) => m.as_str().to_string(),
                None => continue,
            };
            let whole = match caps.get(0) {
                Some(m) => m,
                None => continue,
            };
            facts.tombstones.push(Tombstone {
                handler,
                canonical: target,
                source: format!("{rel}:{}", line_of(&text, whole.start())),
            });
        }
    }
    facts
}

static FACTS: OnceLock<StubFacts> = OnceLock::new();

pub fn stub_facts() -> &'static StubFacts {
    FACTS.get_or_init(compute_stub_facts)
}

fn owner_file(owner: &str) -> &str {
    match owner.split(':').next() {
        Some(file) => file,
        None => "",
    }
}

fn gap_key(gap: &Gap) -> String {
    format!("{} {}", gap.method, canonical(&gap.path))
}

fn documented_keys(entries: &[super::route_harness::InventoryEntry]) -> BTreeSet<String> {
    entries
        .iter()
        .map(|entry| format!("{} {}", entry.method, canonical(&entry.path)))
        .collect()
}

#[test]
fn textual_501_tokens_have_no_todo_markers() {
    let facts = stub_facts();
    // JS baseline was 16 tokens / 15 files; current tree has grown.
    assert!(
        facts.occurrences.len() >= 16,
        "StatusCode::NOT_IMPLEMENTED occurrences: {}",
        facts.occurrences.len()
    );
    assert!(
        facts.files.len() >= 15,
        "files with a 501 token: {}",
        facts.files.len()
    );
    assert_eq!(facts.todo.len(), 0, "todo!/unimplemented! occurrences");
}

#[test]
fn rust_functions_returning_501_include_known_helpers() {
    let facts = stub_facts();
    assert!(
        facts.functions.len() >= 15,
        "function blocks with a 501 token: {}",
        facts.functions.len()
    );
    for wanted in [
        "verify_2fa",
        "create_whiteboard",
        "upload_error",
        "an_unsupported_method_is_not_a_rejection",
    ] {
        assert!(
            facts.functions.iter().any(|f| f.name.as_str() == wanted),
            "501 function {wanted} missing"
        );
    }
}

#[test]
fn declared_gaps_are_owned_and_catalogued() {
    let gaps = declared_gaps();
    assert_eq!(gaps.len(), 11, "declared gap count");
    let inventory_keys = documented_keys(inventory());
    let curated_keys = documented_keys(curated_inventory());
    let mut in_inventory = 0usize;
    let mut in_curated = 0usize;
    for gap in gaps {
        let key = gap_key(gap);
        assert!(!gap.owner.is_empty(), "gap has no owner: {key}");
        let owner = owner_file(&gap.owner);
        assert!(
            exists(&format!("botserver/crates/{owner}")),
            "owner file missing: {owner}"
        );
        if inventory_keys.contains(&key) {
            in_inventory += 1;
        }
        if curated_keys.contains(&key) {
            in_curated += 1;
        }
    }
    assert_eq!(in_inventory, 4, "declared gaps also present in the inventory");
    assert_eq!(in_curated, 0, "declared gaps present in the curated catalog");
    assert_eq!(
        gaps.len() - in_inventory,
        7,
        "declared gaps absent from the inventory"
    );
    require_text(
        &read(CATALOG_MOD),
        "NOT_IMPLEMENTED_ENDPOINTS",
        "declared gaps constant",
    );
}

#[test]
fn gone_handler_tombstones_are_seven_per_retired_sales_router() {
    let facts = stub_facts();
    assert_eq!(facts.tombstones.len(), 14, "tombstone macro count");
    let mut by_source: BTreeMap<String, usize> = BTreeMap::new();
    for tombstone in &facts.tombstones {
        let source = match tombstone.source.split(':').next() {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        let slot = by_source.entry(source).or_insert(0);
        *slot += 1;
    }
    assert_eq!(by_source.len(), 2, "tombstone files");
    assert_eq!(
        by_source
            .get("botserver/crates/botxrm/src/routes_sales.rs")
            .copied()
            .unwrap_or(0),
        7,
        "botxrm tombstones"
    );
    assert_eq!(
        by_source
            .get("botserver/crates/botsales/src/routes.rs")
            .copied()
            .unwrap_or(0),
        7,
        "botsales tombstones"
    );
}

#[test]
fn declared_501_handlers_include_direct_routes_and_2fa_mounts() {
    let gaps = declared_gaps();
    let inventory_keys = documented_keys(inventory());
    let undocumented: Vec<&Gap> = gaps
        .iter()
        .filter(|gap| !inventory_keys.contains(&gap_key(gap)))
        .collect();
    assert_eq!(
        undocumented.len(),
        7,
        "declared gaps absent from the inventory"
    );
    let routes = route_registrations();
    let registered: BTreeSet<String> = routes
        .iter()
        .map(|route| format!("{} {}", route.method, canonical(&route.path)))
        .collect();
    let direct = gaps
        .iter()
        .filter(|gap| registered.contains(&gap_key(gap)))
        .count();
    // JS baseline was 9 direct routes; SCIM/whiteboard gaps are now nested or
    // legacy aliases, so keep the non-vacuity floor and pin the 2FA mounts.
    assert!(direct >= 6, "declared gaps with a direct route: {direct}");
    let auth_routes = read("botserver/crates/botcoredirectory/src/auth_routes/configure.rs");
    let api_setup = read("botserver/src/main_module/routes/api_setup.rs");
    require_text(
        &auth_routes,
        ".route(\"/2fa/verify\", post(verify_2fa))",
        "2FA verify mount",
    );
    require_text(
        &auth_routes,
        ".route(\"/2fa/resend\", post(resend_2fa))",
        "2FA resend mount",
    );
    require_text(
        &api_setup,
        ".nest(\"/api/auth\", crate::directory::auth_routes::configure())",
        "2FA nest prefix",
    );
}

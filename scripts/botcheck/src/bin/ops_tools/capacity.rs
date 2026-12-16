use super::util::{
    json_f64, json_i64, normalize_long_equals, py_repr_str, py_str_value, repo_root,
    take_value, TempDir,
};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

struct Limit {
    name: &'static str,
    path: &'static str,
    pattern: &'static str,
    group: usize,
    product: bool,
}

const DB_POLICY: &str = "botserver/crates/botcore/src/db_budget/policy.rs";
const LLM_POLICY: &str = "botserver/crates/botllm/src/admission/policy.rs";
const DRIVE_GATE: &str = "botserver/src/core/bot/pipeline/drive_context/drive_gate.rs";
const LISTING_CACHE: &str = "botserver/src/core/bot/pipeline/drive_context/listing_cache.rs";
const CGROUP: &str = "botserver/crates/botcore/src/shared/memory_admission/cgroup.rs";

const LIMITS: &[Limit] = &[
    Limit { name: "GB_DB_MAX_CONNECTIONS", path: DB_POLICY, pattern: r"const DEFAULT_TOTAL_CONNECTIONS: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_DB_RESERVED_CONNECTIONS", path: DB_POLICY, pattern: r"const DEFAULT_RESERVED_CONNECTIONS: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_DB_MAIN_POOL_CONNECTIONS", path: DB_POLICY, pattern: r"const DEFAULT_MAIN_POOL_CONNECTIONS: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_DB_TENANT_POOL_CONNECTIONS", path: DB_POLICY, pattern: r"const DEFAULT_TENANT_POOL_CONNECTIONS: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_DB_READER_STASH_CONNECTIONS", path: DB_POLICY, pattern: r"const DEFAULT_READER_STASH_CONNECTIONS: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_DB_MAX_TENANT_POOLS", path: DB_POLICY, pattern: r"const DEFAULT_MAX_TENANT_POOLS: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_LLM_LOCAL_SLOTS", path: LLM_POLICY, pattern: r"const DEFAULT_SLOTS: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_LLM_QUEUE_INTERACTIVE", path: LLM_POLICY, pattern: r"const DEFAULT_QUEUE_INTERACTIVE: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_LLM_QUEUE_AGENT", path: LLM_POLICY, pattern: r"const DEFAULT_QUEUE_AGENT: usize = (\d+);", group: 1, product: false },
    Limit { name: "GB_LLM_WAIT_INTERACTIVE_MS", path: LLM_POLICY, pattern: r"const DEFAULT_WAIT_INTERACTIVE_MS: u64 = ([\d_]+);", group: 1, product: false },
    Limit { name: "GB_LLM_WAIT_AGENT_MS", path: LLM_POLICY, pattern: r"const DEFAULT_WAIT_AGENT_MS: u64 = ([\d_]+);", group: 1, product: false },
    Limit { name: "DRIVE_GROUNDING_PERMITS", path: DRIVE_GATE, pattern: r"const PERMITS: usize = (\d+);", group: 1, product: false },
    Limit { name: "DRIVE_GROUNDING_WAIT_S", path: DRIVE_GATE, pattern: r"const WAIT: Duration = Duration::from_secs\((\d+)\);", group: 1, product: false },
    Limit { name: "DRIVE_GROUNDING_CALL_BUDGET_S", path: DRIVE_GATE, pattern: r"const CALL_BUDGET: Duration = Duration::from_secs\((\d+)\);", group: 1, product: false },
    Limit { name: "DRIVE_LISTING_CACHE_ENTRIES", path: LISTING_CACHE, pattern: r"max_entries: (\d+),", group: 1, product: false },
    Limit { name: "DRIVE_LISTING_CACHE_BYTES", path: LISTING_CACHE, pattern: r"max_bytes: (\d+)\s*\*\s*(\d+)\s*\*\s*(\d+),", group: 1, product: true },
    Limit { name: "DRIVE_LISTING_CACHE_TTL_S", path: LISTING_CACHE, pattern: r"ttl: Duration::from_secs\((\d+)\),", group: 1, product: false },
    Limit { name: "MEMORY_REQUEST_BUDGET_NUMERATOR", path: CGROUP, pattern: r"saturating_mul\((\d+)\)\s*/\s*(\d+);", group: 1, product: false },
    Limit { name: "MEMORY_REQUEST_BUDGET_DENOMINATOR", path: CGROUP, pattern: r"saturating_mul\((\d+)\)\s*/\s*(\d+);", group: 2, product: false },
];

struct Profile {
    name: &'static str,
    vcpu: i64,
    ram_gb: i64,
    llm_slots: i64,
    engine_parallel: &'static str,
}

const PROFILES: &[Profile] = &[
    Profile { name: "laptop", vcpu: 4, ram_gb: 16, llm_slots: 1, engine_parallel: "llm-server-parallel=1" },
    Profile { name: "2vcpu", vcpu: 2, ram_gb: 8, llm_slots: 1, engine_parallel: "llm-server-parallel=1" },
    Profile { name: "4vcpu", vcpu: 4, ram_gb: 16, llm_slots: 2, engine_parallel: "llm-server-parallel=2" },
    Profile { name: "8vcpu", vcpu: 8, ram_gb: 32, llm_slots: 4, engine_parallel: "llm-server-parallel=4" },
];

const MIB: i64 = 1024 * 1024;
const ROW_PATTERN: &str = r"(?m)^\|\s*`([A-Z0-9_]+)`\s*\|\s*(\d+)\s*\|\s*`([^`]+)`\s*\|";
const RATCHET: &[(&str, &str)] = &[
    ("local_llm", "slots"),
    ("local_llm", "admitted_interactive_turns"),
    ("local_llm", "admitted_agent_calls"),
    ("database", "tenant_capacity"),
    ("database", "per_tenant_connections"),
    ("database", "concurrently_connected_tenants"),
    ("drive_grounding", "permits"),
    ("memory", "request_budget_bytes"),
];

impl Limit {
    fn read(&self, root: &Path) -> Result<i64, String> {
        let text = fs::read_to_string(root.join(self.path)).map_err(|e| e.to_string())?;
        let regex = Regex::new(self.pattern).map_err(|e| e.to_string())?;
        let captures = match regex.captures(&text) {
            Some(captures) => captures,
            None => {
                return Err(format!(
                    "{}: pattern not found in {}",
                    self.name, self.path
                ))
            }
        };
        let groups: Vec<String> = captures
            .iter()
            .skip(1)
            .flatten()
            .map(|m| m.as_str().replace('_', ""))
            .collect();
        if self.product {
            let mut value: i64 = 1;
            for raw in &groups {
                let part = raw
                    .parse::<i64>()
                    .map_err(|_| format!("invalid literal for int() with base 10: '{}'", raw))?;
                value = value.saturating_mul(part);
            }
            return Ok(value);
        }
        let raw = groups
            .get(self.group.saturating_sub(1))
            .map(|s| s.as_str())
            .ok_or_else(|| format!("{}: pattern matched no group", self.name))?;
        raw.parse::<i64>()
            .map_err(|_| format!("invalid literal for int() with base 10: '{}'", raw))
    }
}

pub fn read_limits(root: &Path) -> Result<HashMap<String, i64>, String> {
    let mut values = HashMap::new();
    for limit in LIMITS {
        values.insert(limit.name.to_string(), limit.read(root)?);
    }
    Ok(values)
}

fn val(values: &HashMap<String, i64>, key: &str) -> i64 {
    values.get(key).copied().unwrap_or(0)
}

fn saturation_order(profile: &Profile, tenant_capacity: i64) -> Vec<String> {
    if profile.llm_slots <= 1 {
        vec![
            "llm_admission.interactive.queued (one slot, 64 queued)".to_string(),
            "memory.request_budget (3/8 of the cgroup ceiling)".to_string(),
            format!("db.tenant_capacity ({} connections)", tenant_capacity),
            "drive.grounding permits (6)".to_string(),
        ]
    } else {
        vec![
            format!("db.tenant_capacity ({} connections)", tenant_capacity),
            "drive.grounding permits (6)".to_string(),
            format!("llm_admission slots ({})", profile.llm_slots),
            "memory.request_budget (3/8 of the cgroup ceiling)".to_string(),
        ]
    }
}

fn build_envelope(values: &HashMap<String, i64>, profile: &Profile) -> Value {
    let max_conns = val(values, "GB_DB_MAX_CONNECTIONS");
    let reserved = val(values, "GB_DB_RESERVED_CONNECTIONS");
    let tenant_conns = val(values, "GB_DB_TENANT_POOL_CONNECTIONS");
    let reader_stash = val(values, "GB_DB_READER_STASH_CONNECTIONS");
    let max_pools = val(values, "GB_DB_MAX_TENANT_POOLS");
    let tenant_capacity = (max_conns - reserved).max(0);
    let per_tenant = tenant_conns + reader_stash;
    let connected_tenants = max_pools.min(if per_tenant > 0 {
        tenant_capacity / per_tenant
    } else {
        0
    });
    let pools_inside = max_pools.min(if tenant_conns > 0 {
        tenant_capacity / tenant_conns
    } else {
        0
    });
    let ceiling_bytes = profile.ram_gb * 1024 * MIB;
    let numerator = val(values, "MEMORY_REQUEST_BUDGET_NUMERATOR");
    let denominator = val(values, "MEMORY_REQUEST_BUDGET_DENOMINATOR");
    let request_budget = if denominator != 0 {
        ceiling_bytes.saturating_mul(numerator) / denominator
    } else {
        0
    };
    let agent_capacity = (profile.llm_slots - 1).max(0);
    let queue_interactive = val(values, "GB_LLM_QUEUE_INTERACTIVE");
    let queue_agent = val(values, "GB_LLM_QUEUE_AGENT");
    let permits = val(values, "DRIVE_GROUNDING_PERMITS");
    let call_budget = val(values, "DRIVE_GROUNDING_CALL_BUDGET_S");
    let gated_floor = if call_budget > 0 {
        permits * 60 / call_budget
    } else {
        0
    };
    json!({
        "profile": profile.name,
        "hardware": {
            "vcpu": profile.vcpu,
            "ram_gb": profile.ram_gb,
            "cgroup_limit_bytes": ceiling_bytes,
        },
        "database": {
            "total_connections": max_conns,
            "reserved_connections": reserved,
            "main_pool_connections": val(values, "GB_DB_MAIN_POOL_CONNECTIONS"),
            "tenant_capacity": tenant_capacity,
            "per_tenant_connections": per_tenant,
            "max_tenant_pools": max_pools,
            "concurrently_connected_tenants": connected_tenants,
            "pools_inside_budget": pools_inside,
        },
        "local_llm": {
            "engine_parallel": profile.engine_parallel,
            "slots": profile.llm_slots,
            "agent_capacity": agent_capacity,
            "tenant_cap": (profile.llm_slots / 2).max(1),
            "queue_interactive": queue_interactive,
            "queue_agent": queue_agent,
            "wait_interactive_ms": val(values, "GB_LLM_WAIT_INTERACTIVE_MS"),
            "wait_agent_ms": val(values, "GB_LLM_WAIT_AGENT_MS"),
            "admitted_interactive_turns": profile.llm_slots + queue_interactive,
            "admitted_agent_calls": agent_capacity + queue_agent,
        },
        "drive_grounding": {
            "permits": permits,
            "permit_wait_ms": val(values, "DRIVE_GROUNDING_WAIT_S") * 1000,
            "call_budget_ms": call_budget * 1000,
            "gated_calls_per_minute_floor": gated_floor,
            "listing_cache_entries": val(values, "DRIVE_LISTING_CACHE_ENTRIES"),
            "listing_cache_bytes": val(values, "DRIVE_LISTING_CACHE_BYTES"),
            "listing_cache_ttl_s": val(values, "DRIVE_LISTING_CACHE_TTL_S"),
        },
        "memory": {
            "request_budget_bytes": request_budget,
            "headroom_bytes": (ceiling_bytes - request_budget).max(0),
            "budget_rule": format!("{}/{} of the cgroup ceiling", numerator, denominator),
        },
        "expected_saturation_order": saturation_order(profile, tenant_capacity),
        "measured": Value::Null,
    })
}

fn build(values: &HashMap<String, i64>, profile: Option<&Profile>) -> Value {
    let mut profiles = Map::new();
    for p in PROFILES {
        if profile.is_none() || profile.map(|x| x.name == p.name).unwrap_or(false) {
            profiles.insert(p.name.to_string(), build_envelope(values, p));
        }
    }
    let mut limits = Map::new();
    for (name, value) in values {
        limits.insert(name.clone(), Value::from(*value));
    }
    json!({
        "issue": 3283,
        "source": "code-defaults",
        "measured": false,
        "note": "Admission-derived ceiling only. Replace `measured` with a soak report before quoting a user count; registered users are not concurrent generations.",
        "limits": Value::Object(limits),
        "profiles": Value::Object(profiles),
    })
}

fn check_page(page: &Path, values: &HashMap<String, i64>, profile_page: Option<&Path>, root: &Path) -> Vec<String> {
    if !page.is_file() {
        return vec![format!("{}: missing", page.display())];
    }
    let default_profile_page = root.join("botbook/src/11-hardware-scaling/slo.md");
    let profile_page = profile_page.unwrap_or(&default_profile_page);
    if !profile_page.is_file() {
        return vec![format!("{}: missing", profile_page.display())];
    }
    let text = fs::read_to_string(page).unwrap_or_default();
    let mut documented: HashMap<String, i64> = HashMap::new();
    let mut problems: Vec<String> = Vec::new();
    let regex = match Regex::new(ROW_PATTERN) {
        Ok(r) => r,
        Err(_) => return vec!["ROW_RE compile failed".to_string()],
    };
    for captures in regex.captures_iter(&text) {
        let name = captures.get(1).map(|m| m.as_str()).unwrap_or("");
        let value = captures
            .get(2)
            .and_then(|m| m.as_str().parse::<i64>().ok())
            .unwrap_or(0);
        let path = captures.get(3).map(|m| m.as_str()).unwrap_or("");
        documented.insert(name.to_string(), value);
        let limit = match LIMITS.iter().find(|l| l.name == name) {
            Some(limit) => limit,
            None => {
                problems.push(format!(
                    "UNKNOWN_LIMIT {}: no gate in this script enforces it",
                    name
                ));
                continue;
            }
        };
        if path != limit.path {
            problems.push(format!(
                "WRONG_SOURCE {}: page names {}, the gate lives in {}",
                name, path, limit.path
            ));
        }
        if let Some(enforced) = values.get(name) {
            if *enforced != value {
                problems.push(format!(
                    "DRIFT {}: page says {}, {} says {}",
                    name, value, limit.path, enforced
                ));
            }
        }
    }
    for limit in LIMITS {
        if !documented.contains_key(limit.name) {
            problems.push(format!(
                "UNDOCUMENTED {}: gate exists, page has no row",
                limit.name
            ));
        }
    }
    let profile_text = fs::read_to_string(profile_page).unwrap_or_default();
    for profile in PROFILES {
        let needle = format!("`{}`", profile.name);
        if !profile_text.contains(needle.as_str()) {
            problems.push(format!(
                "PROFILE_MISSING {}: not published in {}",
                profile.name,
                profile_page
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default()
            ));
        }
    }
    problems
}

fn opt_nonnull<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value.get(key) {
        Some(Value::Null) | None => None,
        Some(v) => Some(v),
    }
}

fn ratchet_problems(report: &Value, baseline_path: &Path) -> Vec<String> {
    let text = match fs::read_to_string(baseline_path) {
        Ok(text) => text,
        Err(error) => {
            return vec![format!(
                "BASELINE_UNREADABLE {}: {}",
                baseline_path.display(),
                error
            )]
        }
    };
    let baseline: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return vec![format!(
                "BASELINE_UNREADABLE {}: {}",
                baseline_path.display(),
                error
            )]
        }
    };
    let mut problems = Vec::new();
    let baseline_profiles = match baseline.get("profiles").and_then(Value::as_object) {
        Some(map) => map,
        None => return problems,
    };
    let report_profiles = report.get("profiles").and_then(Value::as_object);
    for (name, expected) in baseline_profiles {
        let current = match report_profiles.and_then(|m| m.get(name)) {
            Some(value) => value,
            None => {
                problems.push(format!(
                    "PROFILE_REMOVED {}: baseline has it, this run does not",
                    name
                ));
                continue;
            }
        };
        for (group, field) in RATCHET {
            let before = expected
                .get(*group)
                .and_then(|g| opt_nonnull(g, field));
            let after = current
                .get(*group)
                .and_then(|g| opt_nonnull(g, field));
            let (before, after) = match (before, after) {
                (Some(b), Some(a)) => (b, a),
                _ => continue,
            };
            let before_num = json_f64(before);
            let after_num = json_f64(after);
            if after_num < before_num {
                problems.push(format!(
                    "CAPACITY_REGRESSION {}.{}.{}: {} -> {}",
                    name,
                    group,
                    field,
                    py_str_value(before),
                    py_str_value(after)
                ));
            }
        }
    }
    problems
}

fn self_test(page: &Path, values: &HashMap<String, i64>, root: &Path) -> i32 {
    let original = match fs::read_to_string(page) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("capacity envelope: {}: {}", page.display(), error);
            return 2;
        }
    };
    let mut failures: Vec<String> = Vec::new();
    let cases: [(&str, &str, &str); 2] = [
        (
            "wrong number",
            "| `GB_DB_MAX_CONNECTIONS` |",
            "| `GB_DB_MAX_CONNECTIONS` |99999|",
        ),
        (
            "unknown name",
            "| `GB_DB_MAX_CONNECTIONS` |",
            "| `GB_NOT_A_GATE` |7| `x` |\n| `GB_DB_MAX_CONNECTIONS` |",
        ),
    ];
    let tmp = match TempDir::new("gb-capacity-") {
        Ok(tmp) => tmp,
        Err(error) => {
            eprintln!("capacity envelope: {}", error);
            return 2;
        }
    };
    for (label, anchor, replacement) in cases {
        let mutated = original.replacen(anchor, replacement, 1);
        if mutated == original {
            failures.push(format!("{}: could not mutate the page (anchor absent)", label));
            continue;
        }
        let path = tmp
            .path()
            .join(format!("{}.md", label.replace(' ', "-")));
        if let Err(error) = fs::write(&path, mutated) {
            failures.push(format!("{}: cannot write fixture: {}", label, error));
            continue;
        }
        if check_page(&path, values, None, root).is_empty() {
            failures.push(format!("{}: the guard reported nothing", label));
        }
    }
    let first_name = LIMITS.first().map(|l| l.name).unwrap_or("");
    let dropped = original.replacen(
        &format!("| `{}`", first_name),
        "| `GB_REMOVED_ROW`",
        1,
    );
    let dropped_path = tmp.path().join("dropped.md");
    let _ = fs::write(&dropped_path, dropped);
    if !check_page(&dropped_path, values, None, root)
        .iter()
        .any(|p| p.starts_with(&format!("UNDOCUMENTED {}", first_name)))
    {
        failures.push("missing row: the guard did not report UNDOCUMENTED".to_string());
    }
    if !check_page(page, values, None, root).is_empty() {
        failures.push("the committed page does not pass its own guard".to_string());
    }
    let report = build(values, None);
    let mut lowered = report.clone();
    if let Some(slots) = lowered
        .get_mut("profiles")
        .and_then(|p| p.get_mut("laptop"))
        .and_then(|p| p.get_mut("local_llm"))
        .and_then(|p| p.get_mut("slots"))
    {
        *slots = Value::from(99);
    } else {
        failures.push("ratchet: could not lower laptop slots".to_string());
    }
    let lowered_path = tmp.path().join("baseline.json");
    let _ = fs::write(
        &lowered_path,
        serde_json::to_string(&lowered).unwrap_or_default(),
    );
    if ratchet_problems(&report, &lowered_path).is_empty() {
        failures.push("ratchet: a baseline above the code was accepted".to_string());
    }
    let same_path = tmp.path().join("same.json");
    let _ = fs::write(
        &same_path,
        serde_json::to_string(&report).unwrap_or_default(),
    );
    if !ratchet_problems(&report, &same_path).is_empty() {
        failures.push("ratchet: the current envelope fails against itself".to_string());
    }
    for failure in &failures {
        println!("SELF-TEST FAIL {}", failure);
    }
    println!("RESULT: {}", if failures.is_empty() { "ok" } else { "FAILED" });
    if failures.is_empty() { 0 } else { 1 }
}

fn render_text(report: &Value) -> String {
    let profiles = report.get("profiles").and_then(Value::as_object);
    let count = profiles.map(|m| m.len()).unwrap_or(0);
    let source = report
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("code-defaults");
    let mut lines = vec![format!(
        "capacity envelope: {} profiles (source {})",
        count, source
    )];
    for profile in PROFILES {
        let env = match profiles.and_then(|m| m.get(profile.name)) {
            Some(value) => value,
            None => continue,
        };
        let hw = env.get("hardware");
        let db = env.get("database");
        let llm = env.get("local_llm");
        let drive = env.get("drive_grounding");
        let memory = env.get("memory");
        let vcpu = hw.and_then(|v| v.get("vcpu")).map(json_i64).unwrap_or(0);
        let ram = hw.and_then(|v| v.get("ram_gb")).map(json_i64).unwrap_or(0);
        let slots = llm.and_then(|v| v.get("slots")).map(json_i64).unwrap_or(0);
        let queue = llm
            .and_then(|v| v.get("queue_interactive"))
            .map(json_i64)
            .unwrap_or(0);
        let tenant_capacity = db
            .and_then(|v| v.get("tenant_capacity"))
            .map(json_i64)
            .unwrap_or(0);
        let tenants = db
            .and_then(|v| v.get("concurrently_connected_tenants"))
            .map(json_i64)
            .unwrap_or(0);
        let permits = drive
            .and_then(|v| v.get("permits"))
            .map(json_i64)
            .unwrap_or(0);
        let budget = memory
            .and_then(|v| v.get("request_budget_bytes"))
            .map(json_i64)
            .unwrap_or(0);
        lines.push(format!(
            "{:<8} {} vCPU / {} GB · llm slots {} (queue {}) · db {} tenant conns / {} tenants · drive {} permits · request budget {} MiB",
            profile.name,
            vcpu,
            ram,
            slots,
            queue,
            tenant_capacity,
            tenants,
            permits,
            budget / MIB
        ));
    }
    lines.push("RESULT: ok".to_string());
    lines.join("\n")
}

fn resolve_profile(name: &str) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.name == name)
}

pub fn capacity_limits_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    if args.is_empty() {
        return 0;
    }
    if args.iter().any(|a| a == "--json") {
        let root = repo_root();
        match read_limits(&root) {
            Ok(values) => {
                let mut map = Map::new();
                for (name, value) in values {
                    map.insert(name, Value::from(value));
                }
                println!("{}", serde_json::to_string_pretty(&Value::Object(map)).unwrap_or_default());
                return 0;
            }
            Err(error) => {
                eprintln!("capacity limits: {}", error);
                return 2;
            }
        }
    }
    eprintln!("capacity_limits: unrecognized arguments: {}", args.join(" "));
    2
}

pub fn capacity_envelope_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let root = repo_root();
    let default_page = root.join("botbook/src/10-configuration-deployment/operations/README.md");
    let default_profile_page = root.join("botbook/src/11-hardware-scaling/slo.md");
    let default_baseline = root.join("scripts/capacity_envelope_baseline.json");
    let mut profile_name: Option<String> = None;
    let mut page = default_page.clone();
    let mut profile_page = default_profile_page.clone();
    let mut baseline = default_baseline.clone();
    let mut text = false;
    let mut check = false;
    let mut update_baseline = false;
    let mut self_test_flag = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--page" => match take_value(&args, &mut i, "--page") {
                Ok(v) => page = PathBuf::from(v),
                Err(msg) => { eprintln!("capacity_envelope.py: error: {}", msg); return 2; }
            },
            "--profile-page" => match take_value(&args, &mut i, "--profile-page") {
                Ok(v) => profile_page = PathBuf::from(v),
                Err(msg) => { eprintln!("capacity_envelope.py: error: {}", msg); return 2; }
            },
            "--baseline" => match take_value(&args, &mut i, "--baseline") {
                Ok(v) => baseline = PathBuf::from(v),
                Err(msg) => { eprintln!("capacity_envelope.py: error: {}", msg); return 2; }
            },
            "--text" => text = true,
            "--check" => check = true,
            "--update-baseline" => update_baseline = true,
            "--self-test" => self_test_flag = true,
            _ if arg.starts_with('-') => {
                eprintln!("capacity_envelope.py: error: unrecognized arguments: {}", arg);
                return 2;
            }
            _ => {
                if profile_name.is_some() {
                    eprintln!("capacity_envelope.py: error: unrecognized arguments: {}", arg);
                    return 2;
                }
                profile_name = Some(arg.to_string());
            }
        }
        i += 1;
    }
    let values = match read_limits(&root) {
        Ok(values) => values,
        Err(error) => {
            eprintln!("capacity envelope: {}", error);
            return 2;
        }
    };
    if self_test_flag {
        if !page.is_file() {
            eprintln!("capacity envelope: {} is not readable", page.display());
            return 2;
        }
        return self_test(&page, &values, &root);
    }
    let profile = match profile_name.as_deref() {
        Some(name) => match resolve_profile(name) {
            Some(p) => Some(p),
            None => {
                let known = PROFILES
                    .iter()
                    .map(|p| p.name)
                    .collect::<Vec<_>>()
                    .join(", ");
                eprintln!("unknown profile {}; known: {}", py_repr_str(name), known);
                return 1;
            }
        },
        None => None,
    };
    let report = build(&values, profile);
    if update_baseline {
        let baseline_report = build(&values, None);
        let payload = serde_json::to_string_pretty(&baseline_report).unwrap_or_default() + "\n";
        if let Err(error) = fs::write(&baseline, payload) {
            eprintln!("capacity envelope: cannot write {}: {}", baseline.display(), error);
            return 1;
        }
        println!("capacity envelope: wrote {}", baseline.display());
        return 0;
    }
    if check {
        let mut problems = check_page(&page, &values, Some(&profile_page), &root);
        problems.extend(ratchet_problems(&build(&values, None), &baseline));
        for problem in &problems {
            println!("{}", problem);
        }
        println!(
            "RESULT: {}",
            if problems.is_empty() { "ok" } else { "FAILED" }
        );
        return if problems.is_empty() { 0 } else { 1 };
    }
    if text {
        println!("{}", render_text(&report));
        return 0;
    }
    println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
    0
}

//! Static audit: map the 100 UAT.md scenarios to automated test coverage.
//!
//! Offline only. This binary reads UAT.md plus the automated suite sources
//! under `botui/ui/suite/tests/`, `bottest/tests/` and the Rust port sources
//! under `scripts/botcheck/src/bin/`, and reports, per scenario, whether a
//! test carries its stable ID (for example `DOC-05`) as a label. It also
//! consults the reviewed `scripts/botcheck/uat-scenario-ports.tsv` mapping
//! for scenarios whose labeled JavaScript test was retired and ported to Rust.
//! It does NOT run a test, a browser, cargo or a model call. A scenario whose
//! ID is absent from every automated suite source and the reviewed mapping is
//! a GAP (manual / LLM / hardware only), even if a module harness happens to
//! exercise the same app code.
//!
//! Exit code 0 requires BOTH:
//!   * >= 60% of the parsed scenarios mapped to a suite test, and
//!   * the deterministic, previously verified scenarios mapped as well.
//!
//! Otherwise exit 1.

use regex::Regex;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const MIN_SCENARIOS: usize = 90;
const MIN_COVERAGE: f64 = 0.60;
const DETERMINISTIC_IDS: [&str; 1] = ["DOC-05"];
const SUITE_DIRS: [&str; 2] = ["botui/ui/suite/tests", "bottest/tests"];
const RUST_PORT_DIR: &str = "scripts/botcheck/src/bin";
const UAT_PORT_MAPPING: &str = "scripts/botcheck/uat-scenario-ports.tsv";

const USAGE: &str = "usage: check-uat-scenario-coverage [-h] [--root ROOT]";
const HELP: &str = "Static audit: map the 100 UAT.md scenarios to automated test coverage.\n\n\
options:\n\
  -h, --help   show this help message and exit\n\
  --root ROOT  workspace root containing UAT.md and the suite directories";

const HARDWARE_MARKERS: [&str; 10] = [
    "attach", "anex", "camera", "microphone", "device", "folder",
    "ffprobe", "reload the page", "private window", "second browser",
];
const LLM_MARKERS: [&str; 32] = [
    "generate", "generated", "gere ", "gerar", "crie", "create", "write",
    "escreva", "traduz", "translate", "resum", "summar", "pesquise",
    "research", "find ", "notícias", "news", "mp3", "músic", "music",
    "vídeo", "video", "cotações", "explique", "explain", "compare",
    "compare", "compare", "compare", "analis", "score de risco", "faça um resumo",
];

struct ScenarioResult {
    id: String,
    pass: bool,
    evidence: String,
    reason: String,
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

fn resolve_path(path: &Path) -> PathBuf {
    let raw = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    match fs::canonicalize(&raw) {
        Ok(resolved) => resolved,
        Err(_) => lexical_normalize(&raw),
    }
}

fn path_key(path: &Path) -> Vec<String> {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect()
}

fn python_suffix(name: &str) -> Option<String> {
    if name.starts_with('.') && name.matches('.').count() == 1 {
        return None;
    }
    let index = name.rfind('.')?;
    if index == 0 {
        return None;
    }
    Some(name[index..].to_string())
}

fn parse_scenarios(uat_path: &Path) -> Result<Vec<(String, String)>, String> {
    let bytes = fs::read(uat_path)
        .map_err(|error| format!("cannot read {}: {error}", uat_path.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let scenario_re = Regex::new(r"(?m)^###\s+([A-Z]+-\d{2})(?:\s|$)")
        .map_err(|error| format!("invalid scenario regex: {error}"))?;
    let mut found: Vec<(String, usize, usize)> = Vec::new();
    for captures in scenario_re.captures_iter(&text) {
        let whole = match captures.get(0) {
            Some(value) => value,
            None => continue,
        };
        let id = match captures.get(1) {
            Some(value) => value.as_str().to_uppercase(),
            None => continue,
        };
        found.push((id, whole.start(), whole.end()));
    }
    let mut scenarios = Vec::new();
    for (index, (id, _, end_of_match)) in found.iter().enumerate() {
        let end = if index + 1 < found.len() {
            found[index + 1].1
        } else {
            text.len()
        };
        let block = match text.get(*end_of_match..end) {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        scenarios.push((id.clone(), block));
    }
    if scenarios.len() < MIN_SCENARIOS {
        return Err(format!(
            "parsed only {} scenario IDs from {}; expected >= {} - UAT.md is empty, renamed or its '### ID' headings changed",
            scenarios.len(),
            uat_path.display(),
            MIN_SCENARIOS
        ));
    }
    Ok(scenarios)
}

fn collect_suite_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), std::io::Error> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_suite_files(&path, files)?;
        } else if file_type.is_file() || (file_type.is_symlink() && path.is_file()) {
            files.push(path);
        }
    }
    Ok(())
}

fn read_sources(root: &Path, files: &[PathBuf], sources: &mut Vec<(String, String)>) -> Result<(), String> {
    for path in files {
        let bytes = fs::read(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes).to_uppercase();
        let relative = match path.strip_prefix(root) {
            Ok(value) => value.to_string_lossy().replace('\\', "/"),
            Err(_) => path.to_string_lossy().replace('\\', "/"),
        };
        match sources
            .iter_mut()
            .find(|(existing, _)| existing == &relative)
        {
            Some((_, value)) => *value = text,
            None => sources.push((relative, text)),
        }
    }
    Ok(())
}

fn collect_rust_port_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let directory = root.join(RUST_PORT_DIR);
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    let entries = fs::read_dir(&directory)
        .map_err(|error| format!("cannot list {}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot list {}: {error}", directory.display()))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("cannot stat {}: {error}", path.display()))?;
        if file_type.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("ui_tests_") {
                continue;
            }
            let mut nested = Vec::new();
            collect_suite_files(&path, &mut nested)
                .map_err(|error| format!("cannot list {}: {error}", path.display()))?;
            for nested_path in nested {
                let nested_name = match nested_path.file_name() {
                    Some(value) => value.to_string_lossy().to_ascii_lowercase(),
                    None => continue,
                };
                if nested_name.ends_with(".rs") {
                    files.push(nested_path);
                }
            }
        } else if file_type.is_file() || (file_type.is_symlink() && path.is_file()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("ui-tests-") && name.ends_with(".rs") {
                files.push(path);
            }
        }
    }
    files.sort_by_key(|path| path_key(path));
    Ok(files)
}

fn inventory_suite_sources(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut sources: Vec<(String, String)> = Vec::new();
    for relative_dir in SUITE_DIRS {
        let directory = root.join(relative_dir);
        if !directory.is_dir() {
            return Err(format!(
                "missing automated suite directory: {}",
                directory.display()
            ));
        }
        let mut all_files = Vec::new();
        if let Err(error) = collect_suite_files(&directory, &mut all_files) {
            return Err(format!("cannot list {}: {error}", directory.display()));
        }
        let mut files: Vec<PathBuf> = all_files
            .into_iter()
            .filter(|path| {
                let name = match path.file_name() {
                    Some(value) => value.to_string_lossy().into_owned(),
                    None => return false,
                };
                match python_suffix(&name) {
                    Some(suffix) => {
                        let lowered = suffix.to_ascii_lowercase();
                        lowered == ".js" || lowered == ".rs"
                    }
                    None => false,
                }
            })
            .collect();
        files.sort_by_key(|path| path_key(path));
        read_sources(root, &files, &mut sources)?;
    }
    let rust_ports = collect_rust_port_files(root)?;
    read_sources(root, &rust_ports, &mut sources)?;
    Ok(sources)
}

fn load_port_mapping(root: &Path) -> Result<Vec<(String, String)>, String> {
    let path = root.join(UAT_PORT_MAPPING);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut mapping = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 2 {
            return Err(format!(
                "{}:{}: expected tab-separated scenario id and Rust port path",
                UAT_PORT_MAPPING,
                index + 1
            ));
        }
        let scenario_id = fields[0].trim().to_ascii_uppercase();
        let rust_port = fields[1].trim().replace('\\', "/");
        if scenario_id.is_empty() || rust_port.is_empty() {
            return Err(format!(
                "{}:{}: scenario id and Rust port path must be non-empty",
                UAT_PORT_MAPPING,
                index + 1
            ));
        }
        let port_path = Path::new(&rust_port);
        if port_path.is_absolute()
            || port_path
                .components()
                .any(|part| matches!(part, Component::ParentDir))
        {
            return Err(format!(
                "{}:{}: Rust port path must stay inside the repository: {rust_port}",
                UAT_PORT_MAPPING,
                index + 1
            ));
        }
        if !root.join(port_path).is_file() {
            return Err(format!(
                "{}:{}: mapped Rust port does not exist: {rust_port}",
                UAT_PORT_MAPPING,
                index + 1
            ));
        }
        if seen.insert(scenario_id.clone()) {
            mapping.push((scenario_id, rust_port));
        }
    }
    Ok(mapping)
}

fn forbidden_boundary(byte: u8) -> bool {
    byte.is_ascii_uppercase() || byte.is_ascii_digit()
}

fn contains_label(text: &str, scenario_id: &str) -> bool {
    if scenario_id.is_empty() {
        return false;
    }
    let bytes = text.as_bytes();
    for (index, _) in text.match_indices(scenario_id) {
        let before_forbidden = index > 0 && forbidden_boundary(bytes[index - 1]);
        let after_index = index + scenario_id.len();
        let after_forbidden = after_index < bytes.len() && forbidden_boundary(bytes[after_index]);
        if !before_forbidden && !after_forbidden {
            return true;
        }
    }
    false
}

fn gap_reason(block: &str) -> String {
    let lowered = block.to_lowercase();
    if HARDWARE_MARKERS
        .iter()
        .any(|marker| lowered.contains(marker))
    {
        return "hardware/manual".to_string();
    }
    if LLM_MARKERS.iter().any(|marker| lowered.contains(marker)) {
        return "LLM".to_string();
    }
    "manual".to_string()
}

fn map_scenarios(
    scenarios: &[(String, String)],
    sources: &[(String, String)],
    mapping: &[(String, String)],
) -> Vec<ScenarioResult> {
    let mut results = Vec::new();
    for (scenario_id, block) in scenarios {
        let mut evidence = String::new();
        for (path, text) in sources {
            if contains_label(text, scenario_id) {
                evidence = path.clone();
                break;
            }
        }
        if evidence.is_empty() {
            if let Some((_, port)) = mapping
                .iter()
                .find(|(mapped_id, _)| mapped_id == scenario_id)
            {
                evidence = port.clone();
            }
        }
        if !evidence.is_empty() {
            results.push(ScenarioResult {
                id: scenario_id.clone(),
                pass: true,
                evidence,
                reason: String::new(),
            });
        } else {
            results.push(ScenarioResult {
                id: scenario_id.clone(),
                pass: false,
                evidence: String::new(),
                reason: gap_reason(block),
            });
        }
    }
    results
}

fn format_percent(value: f64, decimals: usize) -> String {
    format!("{:.*}%", decimals, value * 100.0)
}

fn report(results: &[ScenarioResult], root: &Path) -> i32 {
    let mapped_count = results.iter().filter(|result| result.pass).count();
    let gaps: Vec<&ScenarioResult> = results.iter().filter(|result| !result.pass).collect();
    let total = results.len();
    let coverage = if total > 0 {
        mapped_count as f64 / total as f64
    } else {
        0.0
    };
    let mut mapped_ids = std::collections::BTreeSet::new();
    for result in results {
        if result.pass {
            mapped_ids.insert(result.id.as_str());
        }
    }

    println!("UAT scenario coverage audit (root: {})", root.display());
    for result in results {
        if result.pass {
            println!(
                "PASS {:<11} automated: {}",
                result.id, result.evidence
            );
        } else {
            let reason = if result.reason.is_empty() {
                "unknown"
            } else {
                result.reason.as_str()
            };
            println!("GAP  {:<11} reason: {}", result.id, reason);
        }
    }

    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for gap in &gaps {
        let reason = if gap.reason.is_empty() {
            "unknown".to_string()
        } else {
            gap.reason.clone()
        };
        match reasons.get_mut(&reason) {
            Some(count) => *count += 1,
            None => {
                reasons.insert(reason, 1);
            }
        }
    }

    println!("{}", "-".repeat(68));
    println!(
        "total={} mapped={} gaps={} coverage={} (threshold {})",
        total,
        mapped_count,
        gaps.len(),
        format_percent(coverage, 1),
        format_percent(MIN_COVERAGE, 0)
    );
    let reason_summary = reasons
        .iter()
        .map(|(name, count)| format!("{name}={count}"))
        .collect::<Vec<_>>()
        .join(", ");
    println!("gap reasons: {reason_summary}");
    let first_gaps = gaps
        .iter()
        .take(10)
        .map(|gap| gap.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    println!("first 10 GAP ids: {first_gaps}");

    let mut failed = false;
    if coverage < MIN_COVERAGE {
        println!(
            "FAIL coverage {} is below {}; {} of {} scenarios have no automated test carrying their UAT ID",
            format_percent(coverage, 1),
            format_percent(MIN_COVERAGE, 0),
            gaps.len(),
            total
        );
        failed = true;
    }
    let mut missing_deterministic: Vec<&str> = DETERMINISTIC_IDS
        .iter()
        .copied()
        .filter(|id| !mapped_ids.contains(id))
        .collect();
    missing_deterministic.sort();
    if !missing_deterministic.is_empty() {
        println!(
            "FAIL deterministic scenario(s) not mapped to an automated test: {} (previously verified only by a manual browser re-run)",
            missing_deterministic.join(", ")
        );
        failed = true;
    }
    if failed {
        println!("RESULT: FAIL (exit 1)");
        return 1;
    }
    println!("RESULT: PASS (exit 0)");
    0
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("{USAGE}");
    eprintln!("check-uat-scenario-coverage: error: {message}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut root_argument: Option<PathBuf> = None;
    let mut args = env::args_os().skip(1);
    while let Some(argument) = args.next() {
        let text = match argument.to_str() {
            Some(value) => value,
            None => return usage_error("arguments must be valid UTF-8"),
        };
        if text == "-h" || text == "--help" {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        } else if text == "--root" {
            match args.next() {
                Some(value) => root_argument = Some(PathBuf::from(value)),
                None => {
                    return usage_error("argument --root: expected one argument");
                }
            }
        } else if let Some(value) = text.strip_prefix("--root=") {
            root_argument = Some(PathBuf::from(value));
        } else {
            return usage_error(&format!("unrecognized arguments: {text}"));
        }
    }
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root_input = match root_argument.as_deref() {
        Some(value) => value,
        None => default_root.as_path(),
    };
    let root = resolve_path(root_input);

    let audit = parse_scenarios(&root.join("UAT.md")).and_then(|scenarios| {
        inventory_suite_sources(&root).and_then(|sources| {
            load_port_mapping(&root).map(|mapping| (scenarios, sources, mapping))
        })
    });
    let (scenarios, sources, mapping) = match audit {
        Ok(value) => value,
        Err(error) => {
            eprintln!("FAIL {error}");
            return ExitCode::FAILURE;
        }
    };
    let results = map_scenarios(&scenarios, &sources, &mapping);
    let code = report(&results, &root);
    ExitCode::from(code as u8)
}

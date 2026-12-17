//! Workspace test selection/matrix checker (#4162).
//!
//! Reconciles declared Cargo workspace members with the Rust test selections
//! in `.github/workflows/ci.yml`, requires reviewed dispositions for every
//! unselected member, rejects stale counts/selectors/fixtures, verifies that
//! named offline fixtures actually executed tests, and publishes a JSON report.
//!
//! Offline only: this tool never invokes cargo, a provider or a test binary.

#[path = "../workspace_tests.rs"]
mod workspace_tests;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use workspace_tests::{
    build_matrix_report, classify_invocations, load_inventory, parse_cargo_test_log,
    parse_invocations_from_text, render_inventory_only_page, report_to_json, run_report_json,
    run_report_markdown, verify_run, Fixture, Invocation, MatrixReport,
};

const USAGE: &str = "usage: check-workspace-tests [--root ROOT] [--config PATH] [--check] [--report PATH] [--json]\n       check-workspace-tests --self-test\n       check-workspace-tests verify-run --fixture ID --log PATH [--root ROOT] [--config PATH] [--revision SHA] [--out PATH] [--summary PATH]";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .to_path_buf()
}

fn write_file(root: &Path, relative: &str, text: &str) -> Result<(), String> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::write(&path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

struct TempFixture {
    path: PathBuf,
}

impl TempFixture {
    fn create(label: &str) -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "gb-workspace-tests-{}-{}-{stamp}",
            label,
            std::process::id()
        ));
        fs::create_dir_all(&path)
            .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
        Ok(Self { path })
    }
}

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn expect(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_string())
    }
}

fn inventory_fixture() -> Result<(), String> {
    let fixture = TempFixture::create("inventory")?;
    let root = &fixture.path;
    write_file(
        root,
        "Cargo.toml",
        r#"[workspace]
members = [
  "crates/parent",
  "crates/parent/nested",
  "crates/bin-only",
  "crates/renamed-dir",
]
exclude = ["crates/excluded"]
"#,
    )?;
    write_file(
        root,
        "crates/parent/Cargo.toml",
        "[package]\nname = \"parent-pkg\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    write_file(
        root,
        "crates/parent/src/lib.rs",
        "#[test]\nfn parent_test() {}\n",
    )?;
    write_file(
        root,
        "crates/parent/nested/Cargo.toml",
        "[package]\nname = \"nested-pkg\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    write_file(
        root,
        "crates/parent/nested/src/lib.rs",
        "#[test]\nfn nested_test() {}\n",
    )?;
    write_file(
        root,
        "crates/bin-only/Cargo.toml",
        "[package]\nname = \"bin-only\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    write_file(
        root,
        "crates/bin-only/src/main.rs",
        "#[test]\nfn bin_test() {}\n",
    )?;
    write_file(
        root,
        "crates/renamed-dir/Cargo.toml",
        "[package]\nname = \"renamed-pkg\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    write_file(
        root,
        "crates/renamed-dir/src/lib.rs",
        "#[test]\nfn renamed_test() {}\n",
    )?;
    write_file(
        root,
        "crates/excluded/Cargo.toml",
        "[package]\nname = \"excluded-pkg\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    write_file(
        root,
        "crates/excluded/src/lib.rs",
        "#[test]\nfn excluded_test() {}\n",
    )?;

    let inventory = load_inventory(root)?;
    let packages: Vec<&str> = inventory
        .members
        .iter()
        .map(|member| member.package.as_str())
        .collect();
    expect(
        packages == vec!["bin-only", "nested-pkg", "parent-pkg", "renamed-pkg"],
        &format!("fixture members were not produced exactly once: {packages:?}"),
    )?;
    let parent = inventory
        .members
        .iter()
        .find(|member| member.package == "parent-pkg")
        .ok_or_else(|| "parent fixture member missing".to_string())?;
    expect(
        parent.test_functions == 1,
        &format!("nested member test leaked into parent count: {}", parent.test_functions),
    )?;
    let nested = inventory
        .members
        .iter()
        .find(|member| member.package == "nested-pkg")
        .ok_or_else(|| "nested fixture member missing".to_string())?;
    expect(nested.test_functions == 1, "nested member test was not counted once")?;
    let binary = inventory
        .members
        .iter()
        .find(|member| member.package == "bin-only")
        .ok_or_else(|| "binary fixture member missing".to_string())?;
    expect(!binary.lib, "binary-only member must not claim a library target")?;
    expect(
        binary.bins == vec!["bin-only".to_string()],
        "binary-only member must expose its bin target",
    )?;
    let renamed = inventory
        .members
        .iter()
        .find(|member| member.package == "renamed-pkg")
        .ok_or_else(|| "renamed fixture member missing".to_string())?;
    expect(
        renamed.path == "crates/renamed-dir",
        "renamed package must keep its member path separate from package name",
    )?;
    expect(
        !packages.contains(&"excluded-pkg"),
        "excluded crate must not enter the inventory denominator",
    )?;
    expect(
        inventory
            .exclusions
            .iter()
            .any(|exclusion| exclusion.path == "crates/excluded"),
        "excluded crate must be listed explicitly",
    )?;
    let first = render_inventory_only_page(&inventory);
    let second_inventory = load_inventory(root)?;
    let second = render_inventory_only_page(&second_inventory);
    expect(&first == &second, "two inventory generations must be byte-identical")?;
    Ok(())
}

fn selection_fixture() -> Result<(), String> {
    let fixture = TempFixture::create("selection")?;
    let root = &fixture.path;
    write_file(
        root,
        "Cargo.toml",
        r#"[workspace]
members = ["crates/lib-full", "crates/filtered-crate", "crates/new-crate"]
"#,
    )?;
    for package in ["lib-full", "filtered-crate", "new-crate"] {
        write_file(
            root,
            &format!("crates/{package}/Cargo.toml"),
            &format!("[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        )?;
        write_file(
            root,
            &format!("crates/{package}/src/lib.rs"),
            &format!("#[test]\nfn {package}_test() {{}}\n"),
        )?;
    }
    write_file(
        root,
        ".github/workflows/ci.yml",
        r#"jobs:
  workspace-tests:
    strategy:
      matrix:
        crate:
          - lib-full
    steps:
      - run: cargo test -p ${{ matrix.crate }} --lib
  filtered-job:
    steps:
      - run: cargo test -p filtered-crate --lib subset_filter
"#,
    )?;
    write_file(
        root,
        "botbook/src/SUMMARY.md",
        "- [Unit Test Coverage by Crate](./12-ecosystem-reference/unit-coverage.md)\n",
    )?;
    write_file(root, "botbook/src/12-ecosystem-reference/unit-coverage.md", "fixture\n")?;
    write_file(
        root,
        "workspace-test-matrix.toml",
        r#"[meta]
workflow = ".github/workflows/ci.yml"

[expected]
members = 3
members_with_test_markers = 3
full_library = 1
full_binary = 0
filtered = 1
platform_specific = 0
integration_only = 0
deferred = 0
exclusions = 0
"#,
    )?;
    let report = build_matrix_report(root, None)?;
    expect(
        report
            .errors
            .iter()
            .any(|error| error.contains("unaccounted workspace member `new-crate`")),
        &format!("new crate without disposition was not reported: {:?}", report.errors),
    )?;
    expect(
        report
            .members
            .iter()
            .any(|selection| selection.member.package == "filtered-crate"
                && selection.category == "filtered"),
        "filtered invocation must be classified as filtered, not full-library",
    )?;
    expect(
        !report
            .members
            .iter()
            .any(|selection| selection.member.package == "filtered-crate"
                && selection.category == "full_library"),
        "filtered invocation cannot satisfy the full-library claim",
    )?;

    write_file(
        root,
        "workspace-test-matrix.toml",
        r##"[meta]
workflow = ".github/workflows/ci.yml"

[expected]
members = 3
members_with_test_markers = 3
full_library = 1
full_binary = 0
filtered = 1
platform_specific = 0
integration_only = 0
deferred = 1
exclusions = 0

[[disposition]]
class = "deferred"
owner = "workspace-test maintainers"
reason = "reviewed fixture crate that is not in the CI selection yet"
follow_up = "#4162 follow-up: add the crate after the memory check"
crates = ["new-crate"]
"##,
    )?;
    let clean = build_matrix_report(root, None)?;
    expect(
        clean.is_ok(),
        &format!("complete reviewed disposition should pass: {:?}", clean.errors),
    )?;
    let first = report_to_json(&clean);
    let second = report_to_json(&build_matrix_report(root, None)?);
    expect(first == second, "two selector reports must be deterministic")?;

    write_file(
        root,
        "workspace-test-matrix.toml",
        r##"[meta]
workflow = ".github/workflows/ci.yml"

[expected]
members = 3
members_with_test_markers = 3
full_library = 2
full_binary = 0
filtered = 1
platform_specific = 0
integration_only = 0
deferred = 1
exclusions = 0

[[disposition]]
class = "deferred"
owner = "workspace-test maintainers"
reason = "reviewed fixture crate that is not in the CI selection yet"
follow_up = "#4162 follow-up: add the crate after the memory check"
crates = ["new-crate"]
"##,
    )?;
    let stale = build_matrix_report(root, None)?;
    expect(
        stale
            .errors
            .iter()
            .any(|error| error.contains("stale expected count `full_library`")),
        &format!("stale expected count was not reported: {:?}", stale.errors),
    )?;

    let workflow = r#"jobs:
  workspace-tests:
    strategy:
      matrix:
        crate: [lib-full]
    steps:
      - run: cargo test -p ${{ matrix.crate }} --lib
  filtered-job:
    steps:
      - run: cargo test -p filtered-crate --lib subset_filter
  integration-job:
    steps:
      - run: cargo test -p integration-crate --test unit
  platform-job:
    with:
      packages: libwebkit2gtk-4.1-dev
    steps:
      - run: cargo test -p platform-crate --test desktop_ipc_security
"#;
    let invocations = parse_invocations_from_text(workflow);
    for (package, expected_category) in [
        ("lib-full", "full_library"),
        ("filtered-crate", "filtered"),
        ("integration-crate", "integration_only"),
        ("platform-crate", "platform_specific"),
    ] {
        let selected: Vec<Invocation> = invocations
            .iter()
            .filter(|invocation| invocation.package == package)
            .cloned()
            .collect();
        expect(
            classify_invocations(&selected) == expected_category,
            &format!("{package} was not classified as {expected_category}"),
        )?;
    }
    Ok(())
}

fn run_verification_fixture() -> Result<(), String> {
    let fixture = Fixture {
        id: "fixture".to_string(),
        package: "fixture-crate".to_string(),
        target: "lib".to_string(),
        target_name: None,
        features: Vec::new(),
        no_default_features: true,
        selector: "tests::".to_string(),
        job: None,
        required_tests: vec!["named_scenario".to_string()],
    };
    let good = "test tests::named_scenario ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";
    let parsed = parse_cargo_test_log(good)?;
    expect(parsed.passed == 1 && parsed.failed == 0, "good log was misparsed")?;
    let verification = verify_run(&fixture, good)?;
    expect(
        verification.passed && verification.status == "executed" && verification.executed == 1,
        "good run did not produce an executed status",
    )?;
    let good_json = run_report_json(&fixture, &verification, "abc123");
    expect(
        good_json.contains("\"executed\": 1") && good_json.contains("\"revision\": \"abc123\""),
        "run report did not include counts and revision",
    )?;
    let markdown = run_report_markdown(&fixture, &verification, "abc123");
    for needle in [
        "Tested revision: `abc123`",
        "Fixture: `fixture`",
        "Package: `fixture-crate`",
        "Target: `lib`",
        "Feature set: `--no-default-features`",
        "Selector: `tests::`",
        "Status: `executed`",
        "Executed: 1",
        "Skipped: 0",
        "Failed: 0",
    ] {
        expect(
            markdown.contains(needle),
            &format!("run report markdown is missing `{needle}`: {markdown}"),
        )?;
    }
    let mut feature_fixture = fixture.clone();
    feature_fixture.features = vec!["chat".to_string()];
    expect(
        run_report_markdown(&feature_fixture, &verification, "abc123")
            .contains("Feature set: `--no-default-features --features chat`"),
        "run report markdown did not render no-default plus explicit features",
    )?;
    let mut default_fixture = fixture.clone();
    default_fixture.no_default_features = false;
    expect(
        run_report_markdown(&default_fixture, &verification, "abc123")
            .contains("Feature set: `default features`"),
        "run report markdown did not render the default feature set",
    )?;

    let zero = "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s\n";
    let zero_verification = verify_run(&fixture, zero)?;
    expect(
        !zero_verification.passed
            && zero_verification.status == "not-executed"
            && zero_verification.errors.iter().any(|error| error.contains("zero executed")),
        "zero matched tests must not produce an executed status",
    )?;
    let zero_json = run_report_json(&fixture, &zero_verification, "abc123");
    expect(
        zero_json.contains("\"status\": \"not-executed\""),
        "zero run report must record not-executed",
    )?;

    let failed = "test tests::named_scenario ... FAILED\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";
    let failed_verification = verify_run(&fixture, failed)?;
    expect(
        !failed_verification.passed && failed_verification.failed == 1,
        "failed run must not be accepted",
    )?;
    Ok(())
}

fn self_test() -> Result<(), String> {
    inventory_fixture()?;
    selection_fixture()?;
    run_verification_fixture()?;
    Ok(())
}

fn find_fixture<'a>(
    report: &'a MatrixReport,
    id: &str,
) -> Result<&'a Fixture, String> {
    report
        .config
        .fixtures
        .iter()
        .find(|fixture| fixture.id == id)
        .ok_or_else(|| format!("unknown fixture `{id}` (known: {})", report
            .config
            .fixtures
            .iter()
            .map(|fixture| fixture.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")))
}

fn parse_options(args: &[String]) -> Result<(Option<PathBuf>, Option<PathBuf>, bool, Option<PathBuf>, bool), String> {
    let mut root: Option<PathBuf> = None;
    let mut config: Option<PathBuf> = None;
    let mut report: Option<PathBuf> = None;
    let mut json = false;
    let mut self_test_flag = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--root" => {
                index += 1;
                root = args.get(index).map(PathBuf::from);
            }
            "--config" => {
                index += 1;
                config = args.get(index).map(PathBuf::from);
            }
            "--report" => {
                index += 1;
                report = args.get(index).map(PathBuf::from);
            }
            "--json" => json = true,
            "--check" => {}
            "--self-test" => self_test_flag = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown option `{other}`\n{USAGE}")),
        }
        index += 1;
    }
    Ok((root, config, self_test_flag, report, json))
}

fn handle_verify_run(args: &[String], default_root: &Path) -> Result<ExitCode, String> {
    let mut root: Option<PathBuf> = None;
    let mut config: Option<PathBuf> = None;
    let mut fixture_id: Option<String> = None;
    let mut log_path: Option<PathBuf> = None;
    let mut revision = "unknown".to_string();
    let mut out: Option<PathBuf> = None;
    let mut summary: Option<PathBuf> = None;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--root" => {
                index += 1;
                root = args.get(index).map(PathBuf::from);
            }
            "--config" => {
                index += 1;
                config = args.get(index).map(PathBuf::from);
            }
            "--fixture" => {
                index += 1;
                fixture_id = args.get(index).cloned();
            }
            "--log" => {
                index += 1;
                log_path = args.get(index).map(PathBuf::from);
            }
            "--revision" => {
                index += 1;
                if let Some(value) = args.get(index) {
                    revision = value.clone();
                }
            }
            "--out" => {
                index += 1;
                out = args.get(index).map(PathBuf::from);
            }
            "--summary" => {
                index += 1;
                summary = args.get(index).map(PathBuf::from);
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            other => return Err(format!("unknown verify-run option `{other}`\n{USAGE}")),
        }
        index += 1;
    }
    let root = root.unwrap_or_else(|| default_root.to_path_buf());
    let fixture_id = fixture_id.ok_or_else(|| "verify-run requires --fixture ID".to_string())?;
    let log_path = log_path.ok_or_else(|| "verify-run requires --log PATH".to_string())?;
    let report = build_matrix_report(&root, config.as_deref())?;
    let fixture = find_fixture(&report, &fixture_id)?.clone();
    let log_text = fs::read_to_string(&log_path)
        .map_err(|error| format!("cannot read {}: {error}", log_path.display()))?;
    let verification = verify_run(&fixture, &log_text)?;
    let payload = run_report_json(&fixture, &verification, &revision);
    if let Some(path) = out {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&path, &payload)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    }
    if let Some(path) = summary {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&path, run_report_markdown(&fixture, &verification, &revision))
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    }
    println!(
        "fixture {} ({} {}): status={} executed={} skipped={} failed={} selector={}",
        fixture.id,
        fixture.package,
        fixture.target,
        verification.status,
        verification.executed,
        verification.skipped,
        verification.failed,
        fixture.selector
    );
    if verification.passed {
        Ok(ExitCode::SUCCESS)
    } else {
        for error in &verification.errors {
            eprintln!("verify-run: {error}");
        }
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let default_root = repo_root();
    if args.first().map(String::as_str) == Some("verify-run") {
        return match handle_verify_run(&args[1..], &default_root) {
            Ok(code) => code,
            Err(error) => {
                eprintln!("check-workspace-tests: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let (root_opt, config_opt, self_test_flag, report_path, json) = match parse_options(&args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("check-workspace-tests: {error}");
            return ExitCode::from(2);
        }
    };
    if self_test_flag {
        return match self_test() {
            Ok(()) => {
                println!("check-workspace-tests self-test: OK");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("check-workspace-tests self-test: FAIL: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let root = root_opt.unwrap_or(default_root);
    let report = match build_matrix_report(&root, config_opt.as_deref()) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("check-workspace-tests: {error}");
            return ExitCode::FAILURE;
        }
    };
    let payload = report_to_json(&report);
    if let Some(path) = &report_path {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(error) = fs::write(path, &payload) {
            eprintln!("check-workspace-tests: cannot write {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    }
    if json {
        print!("{payload}");
    } else {
        println!("workspace test selection matrix (#4162)");
        println!("  workspace members: {}", report.inventory.members.len());
        for key in [
            "full_library",
            "full_binary",
            "platform_specific",
            "integration_only",
            "filtered",
            "deferred",
        ] {
            println!("  {key}: {}", report.counts.get(key).copied().unwrap_or(0));
        }
        println!("  exclusions: {}", report.inventory.exclusions.len());
        println!("  fixtures: {}", report.config.fixtures.len());
        println!("  linked doc: {}", if report.linked_doc.is_empty() { "MISSING" } else { report.linked_doc.as_str() });
    }
    if report.is_ok() {
        println!("  result: OK");
        ExitCode::SUCCESS
    } else {
        for error in &report.errors {
            eprintln!("  error: {error}");
        }
        println!("  result: FAIL ({} issue(s))", report.errors.len());
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_selector_self_test_passes() {
        if let Err(error) = self_test() {
            panic!("{error}");
        }
    }
}

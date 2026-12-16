//! Mobile-form-factor ratchet (#2421) — shrink-only, checked-in baseline.
//!
//! Counts four structural debt signals across the suite UI (vendor and `.orig`
//! files are excluded) and fails when any count rises above its recorded baseline:
//!
//!   vh100        `100vh` uses (viewport-height bugs on mobile browsers)
//!   hover_only   mouseenter/mouseleave/mouseover/mouseout handlers (no touch path)
//!   sub44        sub-44px sizing on interactive selectors (touch-target debt)
//!   bp_space     malformed breakpoints like `768 px` (spacing drift)
//!
//! Usage:
//!     check-mobile-budget --check
//!     check-mobile-budget --write-baseline
//!     check-mobile-budget --self-test
//!
//! Exit codes: 0 clean, 1 a count rose above its baseline, 2 usage error.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const METRICS: [&str; 4] = ["vh100", "hover_only", "sub44", "bp_space"];
const SKIP_PARTS: [&str; 2] = ["/vendor/", "/node_modules/"];
const BASELINE_REL: &str = "scripts/mobile_budget_baseline.json";
const BASELINE_NOTE: &str = "Shrink-only baseline. Lower counts are always accepted; raising one fails --check.";

struct Rules {
    vh100: Regex,
    hover: Regex,
    bp_space: Regex,
    block_comment: Regex,
    size: Regex,
    rule: Regex,
    interactive: Regex,
    pseudo_element: Regex,
    glyph_selector: Regex,
    state_pseudo: Regex,
}

impl Rules {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            vh100: Regex::new(r"\b100vh\b")?,
            hover: Regex::new(r"\b(?:mouseenter|mouseleave|mouseover|mouseout)\b")?,
            bp_space: Regex::new(r"\(\s*(?:min|max)-width\s*:\s*\d+\s+px")?,
            block_comment: Regex::new(r"(?s)/\*.*?\*/")?,
            size: Regex::new(r"\b(?:min-height|height|min-width|width)\s*:\s*(\d+(?:\.\d+)?)px\b")?,
            rule: Regex::new(r"([^{}]+)\{([^{}]*)\}")?,
            interactive: Regex::new(
                r"(?i)\b(?:button|a|input|select|textarea|btn|button|tab|icon|link|chip|action|close|toggle|menu|nav|control|toolbar|handle|switch|checkbox|radio)\b",
            )?,
            pseudo_element: Regex::new(
                r"::?(?:before|after|placeholder|selection|marker|backdrop|first-letter|first-line|-webkit-[\w-]+|-moz-[\w-]+|-ms-[\w-]+)\b",
            )?,
            glyph_selector: Regex::new(
                r"(?i)(?:^|[\s>+~])(?:svg|img|canvas|use|path|span\.icon|\.icon)\s*$",
            )?,
            state_pseudo: Regex::new(
                r":(?:hover|focus|focus-visible|active|disabled|checked|not\([^)]*\)|is\([^)]*\)|where\([^)]*\))",
            )?,
        })
    }
}

fn interactive_selector(selector: &str, rules: &Rules) -> String {
    let mut kept = Vec::new();
    for raw_part in selector.split(',') {
        let part = raw_part.trim();
        if part.is_empty() || rules.pseudo_element.is_match(part) {
            continue;
        }
        let base = rules.state_pseudo.replace_all(part, "").trim().to_string();
        if base.is_empty() || rules.glyph_selector.is_match(&base) {
            continue;
        }
        kept.push(base);
    }
    kept.join(" , ")
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn source_files(root: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let suite = root.join("botui").join("ui").join("suite");
    let mut all = Vec::new();
    collect_files(&suite, &mut all)?;
    all.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    let mut files = Vec::new();
    for path in all {
        let suffix = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
        if suffix != "css" && suffix != "js" {
            continue;
        }
        let Ok(rel_path) = path.strip_prefix(root) else { continue };
        let rel = format!("/{}", rel_path.to_string_lossy().replace('\\', "/"));
        if SKIP_PARTS.iter().any(|part| rel.contains(part)) || rel.ends_with(".orig") {
            continue;
        }
        files.push(path);
    }
    Ok(files)
}

fn measure_files(files: &[PathBuf], rules: &Rules) -> BTreeMap<String, i64> {
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for metric in METRICS {
        counts.insert(metric.to_string(), 0);
    }
    for path in files {
        let Ok(bytes) = fs::read(path) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let vh100 = rules.vh100.find_iter(&text).count() as i64;
        let hover = rules.hover.find_iter(&text).count() as i64;
        let bp_space = rules.bp_space.find_iter(&text).count() as i64;
        if let Some(value) = counts.get_mut("vh100") {
            *value += vh100;
        }
        if let Some(value) = counts.get_mut("hover_only") {
            *value += hover;
        }
        if let Some(value) = counts.get_mut("bp_space") {
            *value += bp_space;
        }
        if path.extension().and_then(|ext| ext.to_str()) == Some("css") {
            let css = rules.block_comment.replace_all(&text, "");
            for caps in rules.rule.captures_iter(&css) {
                let Some(selector) = caps.get(1) else { continue };
                let Some(body) = caps.get(2) else { continue };
                let target = interactive_selector(selector.as_str(), rules);
                if target.is_empty() || !rules.interactive.is_match(&target) {
                    continue;
                }
                for value in rules.size.captures_iter(body.as_str()) {
                    let Some(number_match) = value.get(1) else { continue };
                    let Ok(number) = number_match.as_str().parse::<f64>() else { continue };
                    if number > 0.0 && number < 44.0 {
                        if let Some(count) = counts.get_mut("sub44") {
                            *count += 1;
                        }
                    }
                }
            }
        }
    }
    counts
}

fn measure(root: &Path, rules: &Rules) -> Result<BTreeMap<String, i64>, Box<dyn std::error::Error>> {
    let files = source_files(root)?;
    Ok(measure_files(&files, rules))
}

fn read_suite_file(root: &Path, rel: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(root.join(rel))?)
}

fn require_check(failures: &mut Vec<String>, condition: bool, label: &str) {
    if !condition {
        failures.push(label.to_string());
    }
}

fn mobile_shell_regressions(root: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut failures = Vec::new();

    // #4327 — compact phone launcher without changing the desktop geometry.
    let start_css = read_suite_file(root, "botui/ui/suite/css/desktop/start-menu.css")?;
    require_check(
        &mut failures,
        start_css.contains("minmax(64px, 1fr)") && start_css.contains("min-height: 68px"),
        "launcher mobile compact tile grid",
    );
    require_check(
        &mut failures,
        start_css.contains("width: 660px")
            && start_css.contains("grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));"),
        "launcher desktop geometry preserved",
    );
    let menu_js = read_suite_file(
        root,
        "botui/ui/suite/js/window-manager/05a_start_menu_user.js",
    )?;
    require_check(
        &mut failures,
        menu_js.contains("function fitMobileMenu()")
            && menu_js.contains("removeProperty(\"left\")"),
        "launcher mobile anchor reset",
    );

    // #4332 — Live generation is independent from Agent (VM).
    let core = read_suite_file(root, "botui/ui/suite/chat/modules/46_chat_controls_core.js")?;
    require_check(
        &mut failures,
        !core.contains("agent && wanted")
            && !core.contains("!!state.agent &&")
            && core.contains("appAutomation: appAutomation"),
        "live generation state independent of agent",
    );
    let controls =
        read_suite_file(root, "botui/ui/suite/chat/modules/46_chat_controls.js")?;
    require_check(
        &mut failures,
        !controls.contains("app.disabled = !s.agent")
            && !controls.contains("Requires Agent")
            && !controls.contains("if (!P.getState().agent)"),
        "live generation control independent of agent",
    );

    // #4331 — compact mobile chat top and composer height.
    let composer =
        read_suite_file(root, "botui/ui/suite/chat/chat-composer-actions.css")?;
    require_check(
        &mut failures,
        composer.contains("padding: 6px 6px 4px")
            && composer.contains("min-height: 32px")
            && composer.contains("margin-block: -6px"),
        "chat mobile composer compact height",
    );
    require_check(
        &mut failures,
        composer.contains(".gb-parity-engine-status")
            && composer[composer.find(".gb-parity-engine-status").unwrap_or(0)..]
                .contains("display: none"),
        "chat mobile duplicate status hidden",
    );
    let header =
        read_suite_file(root, "botui/ui/suite/chat/chat-conversation-header.css")?;
    require_check(
        &mut failures,
        header.contains("@media (max-width: 768px)")
            && header.contains("padding: 2px 72px 2px 6px"),
        "chat mobile header compact",
    );
    let look = read_suite_file(root, "botui/ui/suite/chat/chat-assistant-look.css")?;
    require_check(
        &mut failures,
        look.contains("padding: 12px 12px 6px"),
        "chat mobile transcript gains space",
    );

    // #4333 — fixed mobile app shell, no browser pull-to-refresh.
    let bbsia =
        read_suite_file(root, "botui/ui/suite/desktop-inline/03_bbsia_mobile.css")?;
    require_check(
        &mut failures,
        bbsia.contains("overscroll-behavior-y: none")
            && bbsia.contains("overscroll-behavior-y: contain"),
        "mobile shell pull-to-refresh prevention",
    );
    let global = read_suite_file(root, "botui/ui/suite/css/global.css")?;
    require_check(
        &mut failures,
        global.contains("overscroll-behavior-y: none")
            && global.contains("overscroll-behavior: contain"),
        "global scroll containment",
    );

    Ok(failures)
}

fn json_to_int(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_u64().and_then(|n| i64::try_from(n).ok()))
            .or_else(|| number.as_f64().map(|n| n as i64)),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        Value::Bool(flag) => Some(if *flag { 1 } else { 0 }),
        _ => None,
    }
}

fn load_baseline(path: &Path) -> BTreeMap<String, i64> {
    let mut baseline = BTreeMap::new();
    let Ok(text) = fs::read_to_string(path) else { return baseline };
    let Ok(raw) = serde_json::from_str::<Value>(&text) else { return baseline };
    let Some(object) = raw.as_object() else { return baseline };
    let Some(values) = object.get("counts").and_then(Value::as_object) else { return baseline };
    for key in METRICS {
        if let Some(value) = values.get(key).and_then(json_to_int) {
            baseline.insert(key.to_string(), value);
        }
    }
    baseline
}

fn write_baseline(counts: &BTreeMap<String, i64>, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut counts_json = serde_json::Map::new();
    let mut metric_keys = METRICS.to_vec();
    metric_keys.sort_unstable();
    for key in metric_keys {
        let value = counts.get(key).copied().unwrap_or(0);
        counts_json.insert(key.to_string(), json!(value));
    }
    let payload = json!({
        "counts": Value::Object(counts_json),
        "issue": 2421,
        "note": BASELINE_NOTE,
    });
    let mut text = serde_json::to_string_pretty(&payload)?;
    text.push('\n');
    fs::write(path, text)?;
    Ok(())
}

fn check(counts: &BTreeMap<String, i64>, baseline: &BTreeMap<String, i64>) -> i32 {
    let mut failed = 0;
    for key in METRICS {
        let Some(measured) = counts.get(key).copied() else {
            println!("mobile-budget: {key} missing from measurement");
            failed += 1;
            continue;
        };
        match baseline.get(key).copied() {
            None => {
                println!("mobile-budget: {key}={measured} has no baseline entry");
                failed += 1;
            }
            Some(recorded) if measured > recorded => {
                println!("mobile-budget: {key} rose {recorded} -> {measured}");
                failed += 1;
            }
            Some(recorded) => {
                println!("mobile-budget: {key}={measured} (baseline {recorded}) OK");
            }
        }
    }
    if failed > 0 { 1 } else { 0 }
}

fn compact_counts_json(counts: &BTreeMap<String, i64>) -> String {
    let mut sorted: Vec<(&String, &i64)> = counts.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let parts: Vec<String> = sorted
        .iter()
        .map(|(key, value)| format!("\"{key}\": {value}"))
        .collect();
    format!("{{{}}}", parts.join(", "))
}

fn self_test(rules: &Rules) -> Result<bool, Box<dyn std::error::Error>> {
    let mut failures = 0usize;
    let expect = |condition: bool, label: &str, failures: &mut usize| {
        if !condition {
            *failures += 1;
            println!("self-test FAILED: {label}");
        }
    };

    let mut baseline = BTreeMap::new();
    for key in METRICS {
        baseline.insert(key.to_string(), 10);
    }
    let equal: BTreeMap<String, i64> = METRICS.iter().map(|key| (key.to_string(), 10)).collect();
    expect(check(&equal, &baseline) == 0, "equal counts pass", &mut failures);
    let lower: BTreeMap<String, i64> = METRICS.iter().map(|key| (key.to_string(), 5)).collect();
    expect(check(&lower, &baseline) == 0, "lower counts pass", &mut failures);
    let mut bumped = equal.clone();
    bumped.insert("vh100".to_string(), 11);
    expect(check(&bumped, &baseline) == 1, "a bumped count fails", &mut failures);
    let missing: BTreeMap<String, i64> = METRICS
        .iter()
        .filter(|key| **key != "sub44")
        .map(|key| (key.to_string(), 10))
        .collect();
    expect(check(&missing, &baseline) == 1, "a missing metric fails", &mut failures);

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = env::temp_dir().join(format!("mobile-budget-selftest-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&tmp)?;
    let probe = tmp.join("a.css");
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        fs::write(
            &probe,
            "button { min-height: 28px; }\n.panel { min-height: 60px; }\n@media (max-width: 768 px) { }\n",
        )?;
        let measured = measure_files(std::slice::from_ref(&probe), rules);
        expect(
            measured.get("sub44").copied().unwrap_or(0) == 1,
            "sub44 counts only small interactive targets",
            &mut failures,
        );
        expect(
            measured.get("bp_space").copied().unwrap_or(0) == 1,
            "bp_space detects `768 px`",
            &mut failures,
        );
        fs::write(&probe, "button { min-height: 48px; }\n")?;
        let measured = measure_files(std::slice::from_ref(&probe), rules);
        expect(
            measured.get("sub44").copied().unwrap_or(0) == 0,
            "sub44 ignores targets at or above 44px",
            &mut failures,
        );

        fs::write(
            &probe,
            "button { min-height: 28px; }\nbutton svg { width: 16px; height: 16px; }\n.close::before { width: 6px; height: 6px; }\n.tab::-webkit-scrollbar { width: 4px; }\nbutton:hover { min-height: 30px; }\n",
        )?;
        let stateful = measure_files(std::slice::from_ref(&probe), rules);
        expect(
            stateful.get("sub44").copied().unwrap_or(0) == 2,
            "sub44 keeps the control and its hover state, drops glyph/pseudo",
            &mut failures,
        );
        fs::write(&probe, ".panel svg { width: 18px; height: 18px; }\n")?;
        let measured = measure_files(std::slice::from_ref(&probe), rules);
        expect(
            measured.get("sub44").copied().unwrap_or(0) == 0,
            "sub44 ignores a decorative svg alone",
            &mut failures,
        );
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    result?;

    if failures > 0 {
        println!("self-test: {failures} failure(s)");
        Ok(false)
    } else {
        println!("self-test: ok");
        Ok(true)
    }
}

fn usage() -> &'static str {
    "usage: check-mobile-budget [-h] (--check | --write-baseline | --self-test | --mobile-shell)\n"
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let baseline_path = root.join("scripts").join("mobile_budget_baseline.json");
    let args: Vec<String> = env::args().skip(1).collect();

    let mut want_check = false;
    let mut want_write = false;
    let mut want_self_test = false;
    let mut want_mobile_shell = false;
    for arg in &args {
        match arg.as_str() {
            "--check" => want_check = true,
            "--write-baseline" => want_write = true,
            "--self-test" => want_self_test = true,
            "--mobile-shell" => want_mobile_shell = true,
            "-h" | "--help" => {
                print!("{}", usage());
                println!();
                println!("Mobile-form-factor ratchet (#2421) — shrink-only, checked-in baseline.");
                println!();
                println!("options:");
                println!("  -h, --help      show this help message and exit");
                println!("  --check         fail if a count rose above baseline");
                println!("  --write-baseline  record the current counts");
                println!("  --self-test     prove the ratchet logic offline");
                println!("  --mobile-shell  verify #4327/#4331/#4332/#4333 UI regressions");
                return Ok(ExitCode::SUCCESS);
            }
            other => {
                eprint!("{}", usage());
                eprintln!("check-mobile-budget: error: unrecognized arguments: {other}");
                return Ok(ExitCode::from(2));
            }
        }
    }
    let selected = [want_check, want_write, want_self_test, want_mobile_shell]
        .iter()
        .filter(|flag| **flag)
        .count();
    if selected == 0 {
        eprint!("{}", usage());
        eprintln!("check-mobile-budget: error: one of the arguments --check --write-baseline --self-test --mobile-shell is required");
        return Ok(ExitCode::from(2));
    }
    if selected > 1 {
        eprint!("{}", usage());
        eprintln!("check-mobile-budget: error: the arguments --check --write-baseline --self-test --mobile-shell are mutually exclusive");
        return Ok(ExitCode::from(2));
    }

    if want_mobile_shell {
        let failures = mobile_shell_regressions(&root)?;
        if failures.is_empty() {
            println!("mobile-shell: OK (#4327 #4331 #4332 #4333)");
            return Ok(ExitCode::SUCCESS);
        }
        for failure in &failures {
            println!("mobile-shell FAIL: {failure}");
        }
        return Ok(ExitCode::FAILURE);
    }

    let rules = Rules::new()?;
    if want_self_test {
        return Ok(if self_test(&rules)? { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let counts = measure(&root, &rules)?;
    if want_write {
        write_baseline(&counts, &baseline_path)?;
        println!("mobile-budget: baseline written to {BASELINE_REL}");
        println!("{}", compact_counts_json(&counts));
        return Ok(ExitCode::SUCCESS);
    }
    let baseline = load_baseline(&baseline_path);
    Ok(if check(&counts, &baseline) != 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-mobile-budget: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interactive_selector_filters_glyphs_and_pseudos() -> Result<(), regex::Error> {
        let rules = Rules::new()?;
        assert_eq!(interactive_selector("button:hover", &rules), "button");
        assert_eq!(interactive_selector("button svg", &rules), "");
        assert_eq!(interactive_selector(".close::before", &rules), "");
        assert_eq!(interactive_selector("button, .tab", &rules), "button , .tab");
        Ok(())
    }

    #[test]
    fn mobile_shell_regressions_hold_in_checkout() -> Result<(), Box<dyn std::error::Error>> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let failures = mobile_shell_regressions(&root)?;
        assert!(
            failures.is_empty(),
            "mobile shell regressions: {failures:?}"
        );
        Ok(())
    }
}

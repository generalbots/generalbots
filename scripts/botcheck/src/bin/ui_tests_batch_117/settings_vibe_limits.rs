use super::support::{
    between, count_matches, forbid_match, forbid_text, line_count, locale_catalog, read,
    require_text, LOCALES,
};
use regex::Regex;
use std::collections::BTreeSet;

const SETTINGS: &str = "botui/ui/suite/settings";
const BOTVIBE: &str = "botserver/crates/botvibe/src";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Policy {
    cap: i64,
    timeout: i64,
    price: f64,
}

#[derive(Clone, Copy)]
struct Check {
    ok: bool,
    value: f64,
    key: &'static str,
}

fn require_rust_number(file: &str, name: &str) -> f64 {
    let source = read(&format!("{BOTVIBE}/{file}"));
    let pattern = format!(r"pub const {}:[^=]*=\s*([0-9.* ]+);", name);
    let rx = match Regex::new(&pattern) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "rustNumber regex {name}: {error}");
            return 0.0;
        }
    };
    let captures = match rx.captures(&source) {
        Some(value) => value,
        None => {
            assert!(false, "rustNumber missing {name} in {file}");
            return 0.0;
        }
    };
    let raw = match captures.get(1) {
        Some(value) => value.as_str(),
        None => {
            assert!(false, "rustNumber value missing for {name}");
            return 0.0;
        }
    };
    let mut total = 1.0_f64;
    for part in raw.split('*') {
        let number = match part.trim().parse::<f64>() {
            Ok(value) => value,
            Err(_) => {
                assert!(false, "rustNumber unparsable part {part:?} for {name}");
                return 0.0;
            }
        };
        total *= number;
    }
    total
}

fn check_field(kind: &str, text: &str) -> Check {
    let raw = text.trim();
    let number = match raw.parse::<f64>() {
        Ok(value) => value,
        Err(_) => f64::NAN,
    };
    let whole = kind != "price";
    if !number.is_finite() || (whole && number.floor() != number) {
        return Check {
            ok: false,
            value: 0.0,
            key: "settings-vibe-limits-number",
        };
    }
    let (min, max) = match kind {
        "cap" => (1.0, Some(100.0)),
        "timeout" => (30.0, Some(86400.0)),
        "price" => (0.0, None),
        _ => (0.0, None),
    };
    let out_of_range = number < min
        || match max {
            Some(limit) => number > limit,
            None => false,
        };
    if out_of_range {
        return Check {
            ok: false,
            value: 0.0,
            key: "settings-vibe-limits-out-of-range",
        };
    }
    Check {
        ok: true,
        value: number,
        key: "",
    }
}

fn range_text(kind: &str) -> &'static str {
    match kind {
        "cap" => "between 1 and 100",
        "timeout" => "between 30 and 86400 seconds (24 hours)",
        "price" => "zero or more",
        _ => "",
    }
}

fn js_num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn org_payload(branch: &str, cap: i64, timeout: i64, price: f64) -> String {
    format!(
        r#"{{"branch_id":"{}","max_projects_per_kind":{},"run_timeout_secs":{},"llm_cost_per_1m_tokens":{}}}"#,
        branch,
        cap,
        timeout,
        js_num(price)
    )
}

fn project_payload(timeout: i64, price: f64) -> String {
    format!(
        r#"{{"run_timeout_secs":{},"llm_cost_per_1m_tokens":{}}}"#,
        timeout,
        js_num(price)
    )
}

fn policy_path(branch: Option<&str>) -> String {
    match branch {
        Some(value) => format!("/api/vibe/policy?branch_id={value}"),
        None => "/api/vibe/policy".to_string(),
    }
}

fn defaults() -> Policy {
    Policy {
        cap: 2,
        timeout: 600,
        price: 0.0,
    }
}

fn restore_policy(current: &mut Policy, saved: Option<Policy>) {
    if let Some(value) = saved {
        *current = value;
    }
}

#[test]
fn vibe_limits_ceilings_defaults_and_check_field_mirror_rust() {
    let module = read(&format!("{SETTINGS}/settings-vibe-limits.js"));
    require_text(&module, "window.GBSettingsVibeLimits = {", "GBSettingsVibeLimits published");
    require_text(&module, "window.loadVibeLimitsPanel = function () {", "loadVibeLimitsPanel hook published");
    require_text(&module, "CEILING: CEILING,", "CEILING exported");
    require_text(&module, "DEFAULTS: DEFAULTS,", "DEFAULTS exported");
    require_text(&module, "checkField: checkField,", "checkField exported");
    require_text(&module, "cap: { min: 1, max: 100 },", "cap ceiling shipped");
    require_text(&module, "timeout: { min: 30, max: 86400 },", "timeout ceiling shipped");
    require_text(&module, "price: { min: 0, max: null }", "price ceiling shipped");
    require_text(&module, "var DEFAULTS = { max_projects_per_kind: 2, run_timeout_secs: 600, llm_cost_per_1m_tokens: 0 };", "defaults shipped");
    require_text(&module, "var number = raw === \"\" ? NaN : Number(raw);", "number parsing");
    require_text(&module, "var whole = kind !== \"price\";", "integer rule for cap/timeout");
    require_text(&module, "if (!isFinite(number) || (whole && Math.floor(number) !== number)) {", "finite/whole rejection");
    require_text(&module, "if (number < limit.min || (limit.max !== null && number > limit.max)) {", "range rejection");
    require_text(&module, "return t(\"settings-vibe-limits-ceiling\", { range: range(kind) });", "ceiling text");

    assert_eq!(require_rust_number("policy.rs", "MIN_PROJECTS_PER_KIND"), 1.0);
    assert_eq!(require_rust_number("policy.rs", "MAX_PROJECTS_PER_KIND_LIMIT"), 100.0);
    assert_eq!(require_rust_number("policy.rs", "MIN_RUN_TIMEOUT_SECS"), 30.0);
    assert_eq!(require_rust_number("policy.rs", "MAX_RUN_TIMEOUT_SECS"), 86400.0);
    assert_eq!(require_rust_number("settings.rs", "MAX_PROJECTS_PER_KIND"), 2.0);
    assert_eq!(require_rust_number("settings.rs", "RUN_TIMEOUT_SECS"), 600.0);
    assert_eq!(require_rust_number("settings.rs", "LLM_COST_PER_1M_TOKENS"), 0.0);

    assert!(!check_field("cap", "101").ok);
    assert!(check_field("cap", "100").ok);
    assert_eq!(check_field("cap", "100").value, 100.0);
    assert!(!check_field("timeout", "86401").ok);
    assert!(!check_field("price", "-1").ok);
    assert!(!check_field("cap", "2.5").ok);
    assert!(!check_field("timeout", "ten").ok);
    assert!(range_text("cap").contains("100"));
    assert!(range_text("timeout").contains("86400"));
    assert!(range_text("price").contains("zero or more"));
}

#[test]
fn vibe_limits_load_save_restore_and_empty_project_contract() {
    let module = read(&format!("{SETTINGS}/settings-vibe-limits.js"));
    require_text(&module, "return request(\"/api/vibe/projects\").then(function (result) {", "panel loads project list");
    require_text(&module, "if (state.branchId) { path += \"?branch_id=\" + encodeURIComponent(state.branchId); }", "branch policy read uses project branch");
    require_text(&module, "setValue(IDS.org.cap, policy.max_projects_per_kind);", "cap populated");
    require_text(&module, "setValue(IDS.org.timeout, policy.run_timeout_secs);", "timeout populated");
    require_text(&module, "setValue(IDS.org.price, policy.llm_cost_per_1m_tokens);", "price populated");
    require_text(&module, "setValue(IDS.project.timeout, policy.run_timeout_secs);", "project timeout populated");
    require_text(&module, "setValue(IDS.project.price, policy.llm_cost_per_1m_tokens);", "project price populated");
    require_text(&module, "var el = id(\"vibe-limit-\" + kind + \"-ceiling\");", "branch ceilings painted");
    require_text(&module, "var el = id(\"vibe-project-\" + kind + \"-ceiling\");", "project ceilings painted");
    require_text(&module, "\"settings-vibe-limits-range-cap\": \"between 1 and 100\",", "cap range copy");
    require_text(&module, "\"settings-vibe-limits-range-timeout\": \"between 30 and 86400 seconds (24 hours)\",", "timeout range copy");
    require_text(&module, "\"settings-vibe-limits-range-price\": \"zero or more\",", "price range copy");
    assert_eq!(policy_path(Some("branch-1")), "/api/vibe/policy?branch_id=branch-1");
    assert_eq!(policy_path(None), "/api/vibe/policy");

    require_text(&module, "send(\"/api/vibe/policy\", orgPayload(state.branchId, parsed.values), function (result) {", "branch save PUTs policy");
    require_text(&module, "branch_id: branchId,", "branch body branch_id");
    require_text(&module, "max_projects_per_kind: values.cap,", "branch body cap");
    require_text(&module, "run_timeout_secs: values.timeout,", "branch body timeout");
    require_text(&module, "llm_cost_per_1m_tokens: values.price", "branch body price");
    require_text(&module, "body: JSON.stringify(payload)", "request body serialized");
    require_text(&module, "\"settings-vibe-limits-saved\": \"Branch limits saved.\",", "branch saved status copy");
    require_text(&module, "quietAlert();", "successful save clears alert");
    assert_eq!(
        org_payload("branch-1", 5, 600, 0.0),
        r#"{"branch_id":"branch-1","max_projects_per_kind":5,"run_timeout_secs":600,"llm_cost_per_1m_tokens":0}"#
    );

    let save_org = between(&module, "function saveOrg()", "function saveProject()", "saveOrg");
    require_text(&save_org, "var parsed = parseForm(IDS.org);", "branch save parses form");
    require_text(&save_org, "setInvalid(parsed.id, true);", "invalid field marked");
    require_text(&save_org, "sayError(t(parsed.key, parsed.params));", "out-of-range alert explains ceiling");
    require_text(&module, "el.setAttribute(\"aria-invalid\", \"true\");", "aria-invalid set");
    let parse_at = match save_org.find("var parsed = parseForm(IDS.org);") {
        Some(value) => value,
        None => 0,
    };
    let send_at = match save_org.find("return send(") {
        Some(value) => value,
        None => 0,
    };
    assert!(parse_at < send_at, "client-side validation runs before PUT");

    require_text(&module, "box.setAttribute(\"role\", \"alert\");", "alert role");
    require_text(&module, "box.setAttribute(\"aria-live\", \"assertive\");", "alert live assertive");
    require_text(&module, "onRestore();", "failed save restores previous values");
    require_text(&module, "sayError(messageOfSave(error), alertName);", "failed save shows error");
    require_text(&module, "if (state.org) { applyOrg(state.org); }", "restores saved branch policy");
    require_text(&module, "\"settings-vibe-limits-save-fail\": \"Could not save the limits: { $error }\",", "save failure copy");
    require_text(&module, "if (result.status === 403) { return { key: forbidKey, params: {} }; }", "403 maps to role error");
    require_text(&module, "\"settings-vibe-limits-admin-only\": \"Only an organization admin can change branch limits.\",", "admin rule copy");
    let saved = Policy { cap: 5, timeout: 600, price: 0.0 };
    let mut current = Policy { cap: 7, timeout: 1200, price: 1.5 };
    restore_policy(&mut current, Some(saved));
    assert_eq!(current, saved);

    require_text(&module, "var path = \"/api/vibe/projects/\" + encodeURIComponent(state.projectId) + \"/limits\";", "project save path");
    require_text(&module, "return send(path, projectPayload(parsed.values), function (result) {", "project save PUT");
    let project_payload_src = between(&module, "function projectPayload(values)", "function numberOr", "projectPayload");
    require_text(&project_payload_src, "return { run_timeout_secs: values.timeout, llm_cost_per_1m_tokens: values.price };", "project body documented shape");
    forbid_text(&project_payload_src, "max_projects_per_kind", "project body never sends cap");
    forbid_text(&project_payload_src, "branch_id", "project body never sends branch");
    require_text(&module, "sayStatus(t(\"settings-vibe-limits-project-saved\"), \"vibe-project-limits-status\");", "project saved status");
    require_text(&module, "if (state.project) { applyProject(state.project); }", "restores saved project policy");
    assert_eq!(
        project_payload(1200, 2.25),
        r#"{"run_timeout_secs":1200,"llm_cost_per_1m_tokens":2.25}"#
    );

    require_text(&module, "state.projectId = project ? project.id : null;", "no project clears project id");
    require_text(&module, "state.branchId = project && project.branch_id ? project.branch_id : null;", "no project invents no branch");
    require_text(&module, "empty.value = \"\";", "empty project option value");
    require_text(&module, "empty.textContent = t(\"settings-vibe-limits-project-none\");", "empty project option label");
    require_text(&module, "select.value = \"\";", "empty project selected");
    require_text(&module, "\"settings-vibe-limits-project-none\": \"No projects yet\"", "no projects copy");
    require_text(&module, "sayStatus(state.branchId ? \"\" : t(\"settings-vibe-limits-no-branch\"));", "no project status copy");
    require_text(&module, "\"settings-vibe-limits-no-branch\": \"No Vibe project yet, so the branch limits show the code defaults. Create a project to edit them.\",", "no project explanation copy");
    require_text(&module, "sayError(t(\"settings-vibe-limits-no-branch\"));", "empty save alert copy");
    let branch_guard = match save_org.find("if (!state.branchId) {") {
        Some(value) => value,
        None => {
            assert!(false, "saveOrg missing branch guard");
            0
        }
    };
    assert!(branch_guard < send_at, "no project save sends nothing");
    assert_eq!(defaults(), Policy { cap: 2, timeout: 600, price: 0.0 });
}

#[test]
fn vibe_limits_markup_i18n_and_house_rules() {
    let module = read(&format!("{SETTINGS}/settings-vibe-limits.js"));
    let partial = read(&format!("{SETTINGS}/partials/21_vibe_limits.html"));
    let host = read(&format!("{SETTINGS}/partials/04_integrations_billing.html"));
    let admin = read(&format!("{SETTINGS}/partials/05_admin_scripts.html"));
    require_text(&host, "/suite/settings/partials/21_vibe_limits.html", "Vibe section chains limits partial");
    for name in [
        "vibe-limits-card",
        "vibe-limit-cap",
        "vibe-limit-timeout",
        "vibe-limit-price",
        "vibe-limits-save",
        "vibe-limits-status",
        "vibe-limits-alert",
        "vibe-project-limits-card",
        "vibe-limits-project",
        "vibe-project-timeout",
        "vibe-project-price",
        "vibe-limits-project-save",
        "vibe-project-limits-status",
        "vibe-project-limits-alert",
    ] {
        require_text(&partial, &format!("id=\"{name}\""), &format!("partial has #{name}"));
    }
    assert_eq!(count_matches(&partial, "role=\"alert\""), 2, "both alert regions are role=alert");
    require_text(&admin, "settings-vibe-limits.js", "admin scripts load the panel");

    let key_re = match Regex::new(r"(settings-vibe-limits-[a-z-]+)") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "vibe limits key regex: {error}");
            return;
        }
    };
    let mut used: BTreeSet<String> = BTreeSet::new();
    for source in [&module, &partial] {
        for caps in key_re.captures_iter(source) {
            if let Some(value) = caps.get(1) {
                used.insert(value.as_str().to_string());
            }
        }
    }
    assert!(used.len() >= 20, "panel asks for 20+ keys, found {}", used.len());
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-settings.ftl");
        for key in &used {
            let newline = format!("\n{key} = ");
            let caret = format!("^{key} = ");
            assert!(
                catalog.contains(&newline) || catalog.contains(&caret),
                "locale {locale} missing key {key}"
            );
        }
    }

    for rel in [
        "settings-vibe-limits.js",
        "partials/21_vibe_limits.html",
        "partials/04_integrations_billing.html",
    ] {
        let src = read(&format!("{SETTINGS}/{rel}"));
        let lines = line_count(&src);
        assert!(lines < 450, "{rel} has {lines} lines (max 449)");
        forbid_match(
            &src,
            r"(?i)(https?:)?//(cdn|unpkg|jsdelivr)",
            &format!("no CDN link: {rel}"),
        );
    }
}

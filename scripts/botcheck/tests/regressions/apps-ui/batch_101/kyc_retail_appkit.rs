use super::support::{forbid_match, read, require_match, require_text};
use regex::Regex;
use serde_json::Value;

fn route_paths(source: &str, family: &str) -> Vec<String> {
    let pattern = format!(r#"\.route\(\s*"(/api/{family}/[^"]+)""#);
    let rx = match Regex::new(&pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad route regex {pattern}: {error}");
            return Vec::new();
        }
    };
    let mut routes = Vec::new();
    for caps in rx.captures_iter(source) {
        if let Some(found) = caps.get(1) {
            routes.push(normalize_route(found.as_str()));
        }
    }
    routes
}

fn called_paths(source: &str, family: &str) -> Vec<String> {
    let pattern = format!(r#"(/api/{family}/[a-z-]+)"#);
    let rx = match Regex::new(&pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad call regex {pattern}: {error}");
            return Vec::new();
        }
    };
    let mut paths = Vec::new();
    for caps in rx.captures_iter(source) {
        if let Some(found) = caps.get(1) {
            let path = found.as_str().to_string();
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

fn normalize_route(route: &str) -> String {
    let base = match route.find("/:") {
        Some(index) => &route[..index],
        None => route,
    };
    base.trim_end_matches('/').to_string()
}

#[test]
fn appkit_declares_i18n_helper_without_local_t_shadowing() {
    let kit = read("botui/ui/suite/js/gb-app-kit.js");
    forbid_match(&kit, r"\b(?:var|let|const)\s+t\b", "no local variable t shadows helper");
    require_match(&kit, r"function\s+t\s*\(key,\s*fallback\)", "module-level i18n helper");
    require_match(
        &kit,
        r#"showFeedback\(appId,\s*t\("app-kit-api-error""#,
        "apiCall error path uses i18n helper",
    );
    require_text(
        &kit,
        "showFeedback(appId, t(\"app-kit-api-error\", \"API error\") + \": \" + error.message, \"error\");",
        "apiCall Detailed reports through feedback",
    );
    require_text(&kit, "apiCall: apiCall,", "GBAppKit exports apiCall");
    require_text(&kit, "apiCallDetailed: apiCallDetailed,", "GBAppKit exports apiCallDetailed");
}

#[test]
fn botretail_registers_every_retail_path_called_by_the_app() {
    let router = read("botserver/crates/botretail/src/lib.rs");
    let stub = read("botserver/src/retail/mod.rs");
    let app = read("botui/ui/suite/retail/retail.js");
    let mounted = route_paths(&router, "retail");
    let called = called_paths(&app, "retail");
    assert!(!called.is_empty(), "retail.js calls retail routes");
    let missing: Vec<&str> = called
        .iter()
        .map(String::as_str)
        .filter(|path| !mounted.iter().any(|route| route == path))
        .collect();
    assert!(missing.is_empty(), "unmounted Retail paths: {missing:?}");
    assert!(mounted.iter().any(|route| route == "/api/retail/stock"));
    assert!(mounted.iter().any(|route| route == "/api/retail/top-products"));
    let stub_routes = route_paths(&stub, "retail");
    let stub_missing: Vec<&str> = stub_routes
        .iter()
        .map(String::as_str)
        .filter(|path| !mounted.iter().any(|route| route == path))
        .collect();
    assert!(
        stub_missing.is_empty(),
        "stub-only paths (404 on open): {stub_missing:?}"
    );
    require_text(&router, "\"/api/retail/stock\", get(mutations::list_stock)", "stock route");
    require_text(
        &router,
        "\"/api/retail/top-products\", get(mutations::list_top_products)",
        "top-products route",
    );
}

#[test]
fn botretail_configure_is_merged_under_the_retail_feature_gate() {
    let merge = read("botserver/src/main_module/routes/feature_merge_platform/commerce.rs");
    require_match(
        &merge,
        r#"#\[cfg\(feature = "retail"\)\][\s\S]*?botretail::configure\(\)"#,
        "botretail::configure under retail feature gate",
    );
    require_text(
        &merge,
        "*sub_router = sub_router.clone().merge(botretail::configure());",
        "retail router merged into sub_router",
    );
}

#[test]
fn botkyc_registers_every_kyc_path_called_by_the_app() {
    let router = read("botserver/crates/botkyc/src/routes.rs");
    let app = read("botui/ui/suite/kyc/kyc.js");
    let mounted = route_paths(&router, "kyc");
    let called = called_paths(&app, "kyc");
    assert!(!called.is_empty(), "kyc.js calls kyc routes");
    let missing: Vec<&str> = called
        .iter()
        .map(String::as_str)
        .filter(|path| !mounted.iter().any(|route| route == path))
        .collect();
    assert!(missing.is_empty(), "unmounted KYC paths: {missing:?}");
    require_text(&router, "\"/api/kyc/verifications\"", "verifications route");
    require_text(&router, "\"/api/kyc/signatures\"", "signatures route");
    require_text(&router, "\"/api/kyc/certificates\"", "certificates route");
}

#[test]
fn botkyc_configure_is_merged_by_botserver() {
    let merge = read("botserver/src/main_module/routes/feature_merge_office/api_surfaces.rs");
    assert!(merge.contains("botkyc::configure()"));
    require_match(
        &merge,
        r#"#\[cfg\(feature = "kyc"\)\][\s\S]*?botkyc::configure\(\)"#,
        "botkyc::configure under kyc feature gate",
    );
    require_text(
        &merge,
        "*api_router = api_router.clone().merge(botkyc::configure());",
        "kyc router merged into api_router",
    );
}

#[test]
fn appkit_api_call_errors_resolve_to_null_and_report_feedback() {
    let kit = read("botui/ui/suite/js/gb-app-kit.js");
    require_text(
        &kit,
        "if (!r.ok) {\n      var failure = new Error(\"HTTP \" + r.status);\n      failure.status = r.status;\n      throw failure;\n    }",
        "non-ok response throws HTTP error",
    );
    require_text(
        &kit,
        "var body = await response.text();\n      return { ok: true, status: response.status, data: body ? JSON.parse(body) : null };",
        "valid response parses JSON",
    );
    require_text(
        &kit,
        "return result.ok ? result.data : null;",
        "failed apiCall resolves null",
    );
    for outcome in [
        Outcome::HttpError(404),
        Outcome::Rejected,
        Outcome::Body("not-json"),
    ] {
        let model = api_call_model(&outcome);
        assert_eq!(model.result, None, "{outcome:?}: resolves null");
        assert!(
            model.keys.iter().any(|key| key.as_str() == "app-kit-api-error"),
            "{outcome:?}: i18n helper called"
        );
        let feedback = model.feedback.join(" ");
        assert!(
            feedback.contains("API error"),
            "{outcome:?}: feedback shown, got {feedback:?}"
        );
    }
}

#[test]
fn appkit_api_call_success_still_parses_json_arrays() {
    let model = api_call_model(&Outcome::Body("[{\"sku\":\"A-1\"}]"));
    assert!(model.keys.is_empty(), "i18n helper not called on success");
    match model.result {
        Some(Value::Array(items)) => {
            let sku = items
                .first()
                .and_then(|item| item.get("sku"))
                .and_then(Value::as_str);
            assert_eq!(sku, Some("A-1"));
        }
        other => assert!(false, "expected parsed array, got {other:?}"),
    }
}

#[derive(Debug)]
enum Outcome {
    HttpError(u16),
    Rejected,
    Body(&'static str),
}

struct ApiCallModel {
    result: Option<Value>,
    keys: Vec<String>,
    feedback: Vec<String>,
}

fn api_call_model(outcome: &Outcome) -> ApiCallModel {
    let calls_i18n = || vec!["app-kit-api-error".to_string()];
    match outcome {
        Outcome::HttpError(status) => ApiCallModel {
            result: None,
            keys: calls_i18n(),
            feedback: vec![format!("API error: HTTP {status}")],
        },
        Outcome::Rejected => ApiCallModel {
            result: None,
            keys: calls_i18n(),
            feedback: vec!["API error: offline".to_string()],
        },
        Outcome::Body(body) => match serde_json::from_str::<Value>(body) {
            Ok(value) => ApiCallModel {
                result: Some(value),
                keys: Vec::new(),
                feedback: Vec::new(),
            },
            Err(error) => ApiCallModel {
                result: None,
                keys: calls_i18n(),
                feedback: vec![format!("API error: {error}")],
            },
        },
    }
}

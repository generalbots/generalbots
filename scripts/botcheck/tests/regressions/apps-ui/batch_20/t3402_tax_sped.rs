//! Rust port of botui/ui/suite/tests/3402_tax_sped_test.js.
//!
//! The JS test loads tax.js in a vm with a fake fetch. The SPED status loader
//! is reimplemented here against the same three fixtures (empty list, 401 and
//! one recorded fiscal period) alongside source assertions for the read-only
//! route contract. No server/network or browser DOM is started.

use super::common::{check, suite_file, translate};

#[derive(Clone, Debug)]
struct SpedRow {
    period: String,
    kind: String,
    status: String,
}

#[derive(Clone, Debug)]
enum FetchOutcome {
    Rows(Vec<SpedRow>),
    HttpError(u16),
    NetworkError,
}

#[derive(Clone, Debug, Default)]
struct StatusNode {
    text: String,
    state: String,
}

#[derive(Clone, Debug, Default)]
struct SpedNodes {
    contrib: StatusNode,
    fiscal: StatusNode,
}

fn sped_unavailable_reason() -> String {
    translate(
        "tax-sped-readonly-reason",
        Some("This server only lists SPED periods (GET /api/tax/sped); it has no route to generate or download the file."),
        &[],
    )
}

fn sped_no_periods() -> String {
    translate(
        "tax-sped-no-periods",
        Some("No SPED period recorded — this server cannot generate the file."),
        &[],
    )
}

fn sped_request_error(status: u16) -> String {
    let denied = status == 401 || status == 403;
    let status_text = status.to_string();
    if denied {
        translate(
            "tax-sped-auth-error",
            Some("SPED records unavailable: sign in with permission to read tax data (HTTP {status})."),
            &[("status", status_text.as_str())],
        )
    } else {
        translate(
            "tax-sped-endpoint-error",
            Some("SPED records unavailable: the server has no working SPED list route (HTTP {status})."),
            &[("status", status_text.as_str())],
        )
    }
}

fn describe_sped_row(rows: &[SpedRow], kind: &str) -> String {
    let row = rows.iter().find(|row| row.kind == kind);
    match row {
        None => sped_no_periods(),
        Some(row) => {
            let status = if row.status.is_empty() {
                translate("tax-sped-status-unknown", Some("Unknown status"), &[])
            } else {
                row.status.clone()
            };
            let period = if row.period.is_empty() { "-".to_string() } else { row.period.clone() };
            translate(
                "tax-sped-last-period",
                Some("Last period {period}: {status} — generation not supported."),
                &[("period", period.as_str()), ("status", status.as_str())],
            )
        }
    }
}

fn load_sped_status(outcome: &FetchOutcome) -> SpedNodes {
    let mut nodes = SpedNodes {
        contrib: StatusNode {
            text: sped_unavailable_reason(),
            state: "readonly".to_string(),
        },
        fiscal: StatusNode {
            text: sped_unavailable_reason(),
            state: "readonly".to_string(),
        },
    };
    match outcome {
        FetchOutcome::Rows(rows) => {
            let state = if rows.is_empty() { "empty" } else { "listed" };
            nodes.contrib = StatusNode {
                text: describe_sped_row(rows, "contribuicoes"),
                state: state.to_string(),
            };
            nodes.fiscal = StatusNode {
                text: describe_sped_row(rows, "fiscal"),
                state: state.to_string(),
            };
        }
        FetchOutcome::HttpError(status) => {
            let message = if *status != 0 {
                sped_request_error(*status)
            } else {
                sped_unavailable_reason()
            };
            nodes.contrib = StatusNode { text: message.clone(), state: "error".to_string() };
            nodes.fiscal = StatusNode { text: message, state: "error".to_string() };
        }
        FetchOutcome::NetworkError => {
            let message = sped_unavailable_reason();
            nodes.contrib = StatusNode { text: message.clone(), state: "error".to_string() };
            nodes.fiscal = StatusNode { text: message, state: "error".to_string() };
        }
    }
    nodes
}

#[test]
fn issue_3402_sped_is_read_only() {
    let source = suite_file("tax/tax.js");
    for needle in [
        "var SPED_SUPPORT = { generate: false, download: false, listRoute: '/api/tax/sped' };",
        "spedUnavailableReason",
        "tax-sped-readonly-reason",
        "tax-sped-no-periods",
        "tax-sped-auth-error",
        "tax-sped-endpoint-error",
        "tax-sped-last-period",
        "generation not supported",
        "fetch(`${API_BASE}/sped`)",
        "window.GBTax = {",
        "spedSupport: SPED_SUPPORT",
    ] {
        check(source.contains(needle), &format!("tax.js lost SPED contract: {needle}"));
    }
    check(
        !source.contains("/api/tax/sped/generate") && !source.contains("downloadSped"),
        "tax.js advertises no SPED generation/download route",
    );
    let reason = sped_unavailable_reason();
    check(reason.contains("no route"), "the reason names the missing route");
}

#[test]
fn issue_3402_empty_sped_explains_no_generation() {
    let nodes = load_sped_status(&FetchOutcome::Rows(Vec::new()));
    check(
        nodes.contrib.text.contains("cannot generate"),
        "an empty list explains that no file can be generated",
    );
    check(nodes.contrib.state == "empty" && nodes.fiscal.state == "empty", "empty state recorded");
    check(
        nodes.fiscal.text.contains("cannot generate"),
        "the fiscal status also explains no generation",
    );
}

#[test]
fn issue_3402_unauthorized_sped_reports_sign_in() {
    let nodes = load_sped_status(&FetchOutcome::HttpError(401));
    check(
        nodes.contrib.text.contains("HTTP 401"),
        "an authorization failure is shown as such",
    );
    check(
        nodes.contrib.text.contains("sign in"),
        "the 401 message tells the user to sign in",
    );
    check(
        nodes.fiscal.text.contains("HTTP 401") && nodes.fiscal.state == "error",
        "both status regions report the authorization failure",
    );
    let endpoint = sped_request_error(503);
    check(endpoint.contains("HTTP 503") && endpoint.contains("no working SPED list route"),
        "non-auth failures name the missing list route");
    let denied = sped_request_error(403);
    check(denied.contains("sign in"), "403 is treated as an authentication failure");
}

#[test]
fn issue_3402_recorded_period_is_not_a_generated_file() {
    let rows = vec![SpedRow {
        period: "2026-11".to_string(),
        kind: "fiscal".to_string(),
        status: "open".to_string(),
    }];
    let nodes = load_sped_status(&FetchOutcome::Rows(rows));
    check(
        nodes.fiscal.text.contains("2026-11"),
        "a recorded period is reported with its status",
    );
    check(
        nodes.fiscal.text.contains("generation not supported"),
        "the recorded period is not presented as a generated file",
    );
    check(nodes.fiscal.state == "listed", "listed state is carried through");
    check(
        nodes.contrib.text.contains("No SPED period recorded"),
        "the missing contribution period uses the no-periods copy",
    );
}

#[test]
fn issue_3402_network_failure_uses_unavailable_reason() {
    let nodes = load_sped_status(&FetchOutcome::NetworkError);
    check(
        nodes.contrib.text.contains("no route"),
        "network failure falls back to the read-only reason",
    );
    check(nodes.contrib.state == "error" && nodes.fiscal.state == "error", "both marked error");
}

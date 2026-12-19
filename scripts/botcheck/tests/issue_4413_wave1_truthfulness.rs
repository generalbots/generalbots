//! Offline Rust botcheck regression for the remaining #4413 Wave 1 gaps.
//!
//! Banking must keep unsupported report generation visibly unavailable instead
//! of offering an action that cannot produce a retrievable artifact, and NF-e
//! must stay pending/refused/unknown without fabricating an authorization.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn banking_report_generation_is_visibly_unavailable() {
    let api = read("botserver/crates/botbanking/src/accounts_pix/generate_report.rs");
    let script = read("botui/ui/suite/banking/modules/05_reports_settings_boot.js");

    contains(&api, "StatusCode::SERVICE_UNAVAILABLE", "typed unavailable status");
    contains(
        &api,
        "Report generation is unavailable for kind",
        "actionable unavailable message",
    );
    excludes(&api, "INSERT INTO banking_reports", "no metadata-only report insert");
    excludes(&api, "file://", "no manufactured report URL");
    contains(
        &api,
        "StatusCode::GONE",
        "historical rows without artifacts answer gone",
    );

    contains(
        &script,
        "const REPORT_GENERATION_AVAILABLE = false;",
        "unsupported generator capability is explicit",
    );
    contains(
        &script,
        "syncReportActions()",
        "report actions are synchronized with capability",
    );
    contains(
        &script,
        "btn.disabled = unavailable;",
        "report buttons are disabled when unavailable",
    );
    contains(
        &script,
        "btn.setAttribute('aria-disabled', unavailable ? 'true' : 'false');",
        "disabled state is accessible",
    );
    contains(
        &script,
        "note.setAttribute('role', 'status');",
        "unavailable reason is a status region",
    );
    contains(
        &script,
        "note.setAttribute('aria-live', 'polite');",
        "status region is announced",
    );
    contains(
        &script,
        "banking-report-generation-unavailable",
        "unavailable reason uses a catalog key",
    );
    contains(
        &script,
        "if (!REPORT_GENERATION_AVAILABLE) {",
        "generateReport refuses unavailable action before requesting",
    );
    match (
        script.find("if (!REPORT_GENERATION_AVAILABLE) {"),
        script.find("/api/banking/reports/generate"),
    ) {
        (Some(guard), Some(request)) => assert!(
            guard < request,
            "unavailable guard must precede the report generation request"
        ),
        _ => panic!("missing unavailable guard or report generation request"),
    }
    contains(
        &script,
        "grid.parentNode.insertBefore(note, grid);",
        "unavailable reason is visible before the reports grid",
    );
}

#[test]
fn nfe_authorization_distinguishes_confirmed_refused_and_unavailable() {
    let handlers = read("botserver/crates/bottax/src/handlers.rs");
    let script = read("botui/ui/suite/tax/tax.js");
    let validation = read("botui/ui/suite/tax/tax-validation.js");

    contains(
        &handlers,
        "matches!(status.as_str(), \"authorized\" | \"autorizada\" | \"autorizado\")",
        "confirmed records are reused without another write",
    );
    contains(
        &handlers,
        "StatusCode::CONFLICT",
        "refused records are distinguished from pending",
    );
    contains(
        &handlers,
        "NF-e authorization was refused or cancelled",
        "refusal does not claim the document is pending",
    );
    contains(
        &handlers,
        "the document remains '{}'",
        "unavailable authorization preserves the observed status",
    );
    let authorize = match (
        handlers.find("pub async fn authorize_nfe"),
        handlers.find("pub async fn list_nfse"),
    ) {
        (Some(start), Some(end)) if start < end => &handlers[start..end],
        _ => panic!("missing authorize_nfe boundary"),
    };
    excludes(authorize, "UPDATE brazil_nfe", "authorization does not fabricate fiscal state");
    excludes(authorize, "INSERT INTO brazil_nfe", "authorization does not create documents");

    contains(
        &script,
        "const created = await resp.json().catch(() => null);",
        "NF-e creation response is validated",
    );
    contains(
        &script,
        "tax-nfe-invalid-response",
        "unconfirmed response is rejected",
    );
    contains(
        &script,
        "tax-nfe-pending",
        "pending creation has a truthful message",
    );
    contains(
        &script,
        "setSubmitState('pending', pendingMessage);",
        "pending creation uses the pending state",
    );
    contains(
        &script,
        "showToast(pendingMessage, 'warning');",
        "pending creation is not announced as issued",
    );
    contains(
        &script,
        "n.recipient_cnpj || n.destinatario",
        "NF-e table reads the authoritative recipient field",
    );
    contains(
        &script,
        "n.created_at || n.data_emissao",
        "NF-e table reads the authoritative creation time",
    );
    contains(
        &script,
        "authorized: 'autorizada'",
        "status badge recognizes the API status",
    );
    contains(
        &validation,
        "pending: t(\"tax-state-pending\", \"Document pending authorization\")",
        "validation surface labels pending distinctly",
    );
}

#[test]
fn wave1_truthfulness_keys_cover_all_ten_locales() {
    for locale in LOCALES {
        let apps = read(&format!("botlib/locales/{locale}/apps.ftl"));
        contains(
            &apps,
            "banking-report-generation-unavailable =",
            &format!("{locale} banking report key"),
        );
        let extra = read(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
        for key in [
            "tax-nfe-pending",
            "tax-nfe-invalid-response",
            "tax-state-pending",
        ] {
            contains(
                &extra,
                &format!("{key} ="),
                &format!("{locale} tax truthfulness key"),
            );
        }
    }
}

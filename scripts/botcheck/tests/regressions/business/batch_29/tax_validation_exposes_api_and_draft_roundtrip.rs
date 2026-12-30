use super::common::*;
use super::tax_model::*;
use serde_json::json;

const VALIDATION_JS: &str = "botui/ui/suite/tax/tax-validation.js";

#[test]
fn issue_3518_tax_validation_exposes_api_and_draft_roundtrip() {
    let source = read(VALIDATION_JS);
    check(
        source.contains("window.GBTaxValidation = {")
            && source.contains("snapshot: snapshot")
            && source.contains("restore: restore")
            && source.contains("validate: validate")
            && source.contains("guard: guard")
            && source.contains("setState: setState"),
        "tax-validation.js exposes GBTaxValidation",
    );
    check(
        source.contains("var DRAFT_FIELDS = {")
            && source.contains(
                r#"nfe: ["nfeDestinatario", "nfeCfop", "nfeIcms", "nfeIpi", "nfePis", "nfeCofins"]"#,
            )
            && source.contains("function snapshot(tab)")
            && source.contains("function restore(tab, data)"),
        "tax-validation.js names modal draft fields explicitly",
    );

    let mut fixture = TaxFixture::default();
    fixture
        .values
        .insert("nfeDestinatario".to_string(), "ACME Ltda".to_string());
    fixture.values.insert("nfeCfop".to_string(), "5102".to_string());
    fixture.values.insert("nfeIcms".to_string(), "18".to_string());
    fixture
        .products
        .push(("Widget".to_string(), "10.50".to_string()));
    let nfe_draft = fixture.snapshot("nfe");
    check(
        nfe_draft["nfeDestinatario"] == json!("ACME Ltda"),
        "draft keeps the recipient",
    );
    check(nfe_draft["nfeCfop"] == json!("5102"), "draft keeps CFOP");
    check(nfe_draft["nfeIcms"] == json!("18"), "draft keeps the ICMS rate");
    check(
        nfe_draft["__products"] == json!([["Widget", "10.50"]]),
        "draft keeps product rows",
    );
    let nfse_draft = fixture.snapshot("nfse");
    check(
        nfse_draft.get("nfeDestinatario").is_none(),
        "drafts do not leak across tabs",
    );

    fixture.values.insert("nfeDestinatario".to_string(), String::new());
    fixture.values.insert("nfeCfop".to_string(), String::new());
    fixture.products.clear();
    fixture.restore("nfe", &nfe_draft);
    check(
        fixture.values.get("nfeDestinatario").map(String::as_str) == Some("ACME Ltda"),
        "restore reinstates the recipient",
    );
    check(
        fixture.values.get("nfeCfop").map(String::as_str) == Some("5102"),
        "restore reinstates CFOP",
    );
    check(
        fixture.products.len() == 1,
        "restore reinstates the product row",
    );
    check(
        fixture.products.first().map(|(desc, value)| (desc.as_str(), value.as_str()))
            == Some(("Widget", "10.50")),
        "restore reinstates the product row",
    );
}

#[test]
fn issue_3518_tax_validation_rejects_missing_fields_and_guards_submit() {
    let source = read(VALIDATION_JS);
    check(
        source.contains(r#"require("nfeDestinatario", "required");"#)
            && source.contains(r#"errors.push({ fieldId: "nfeProdutosDesc", code: "products""#)
            && source.contains(
                r#"if (!/^\d{4}$/.test(cfop)) errors.push({ fieldId: "nfeCfop", code: "format""#,
            ),
        "validation names missing and malformed NF-e fields",
    );

    let mut fixture = TaxFixture::default();
    fixture
        .values
        .insert("nfeDestinatario".to_string(), String::new());
    fixture.values.insert("nfeCfop".to_string(), String::new());
    let empty = fixture.validate("nfe");
    let ids: Vec<&str> = empty
        .iter()
        .map(|error| error.field_id.as_str())
        .collect();
    check(ids.contains(&"nfeDestinatario"), "empty recipient is rejected");
    check(ids.contains(&"nfeCfop"), "empty CFOP is rejected");
    check(
        empty.iter().any(|error| error.code == "products"),
        "a product is required",
    );
    check(
        empty
            .iter()
            .any(|error| error.field_id == "nfeProdutosDesc"),
        "the product error points at the product field",
    );
    check(
        !fixture.validate("nfse").is_empty(),
        "NFSe requires its fields",
    );
    check(!fixture.validate("cte").is_empty(), "CT-e requires its fields");

    fixture
        .values
        .insert("nfeDestinatario".to_string(), "ACME Ltda".to_string());
    fixture.values.insert("nfeCfop".to_string(), "5102".to_string());
    fixture
        .products
        .push(("Widget".to_string(), "10.50".to_string()));
    check(fixture.validate("nfe").is_empty(), "a complete NF-e passes");
    check(fixture.guard("nfe"), "guard lets a complete document through");
    check(!fixture.guard("nfse"), "guard stops an incomplete document");
    check(!fixture.summary_hidden, "the summary is shown on rejection");
    check(
        source.contains("summary.hidden = false;")
            && source.contains("function showErrors(errors)")
            && source.contains("function guard(tab)"),
        "the summary is shown on rejection",
    );
}

#[test]
fn issue_3518_tax_submission_states_are_distinct_and_labelled() {
    let source = read(VALIDATION_JS);
    check(
        source.contains(r#"node.dataset.state = state || "";"#)
            && source.contains(r#"rejected: t("tax-state-rejected", "Document rejected")"#)
            && source.contains(r#"accepted: t("tax-state-accepted", "Document accepted")"#),
        "Submission states are distinguishable by data-state",
    );
    let mut fixture = TaxFixture::default();
    for state in ["checking", "submitting", "accepted", "rejected", "downloadable"] {
        fixture.set_state(state, "detail");
        check(
            fixture.status_state == state,
            &format!("{state} is a distinct state"),
        );
    }
    fixture.set_state("rejected", "detail");
    check(
        fixture.status_html.contains("Document rejected"),
        "the rejected state is labelled",
    );
}

#[test]
fn issue_3518_sped_status_stays_truthful() {
    let source = read(VALIDATION_JS);
    let app = read("botui/ui/suite/tax/tax.js");
    check(
        source.contains("function spedUnavailableReason()")
            && source.contains("function spedNoPeriods()")
            && source.contains("function spedRequestError(status)"),
        "tax-validation defines the SPED helpers",
    );
    check(
        app.contains("function spedUnavailableReason()"),
        "the app defines the SPED reason it exposes",
    );
    check(
        app.contains("spedUnavailableReason: spedUnavailableReason"),
        "the exposed SPED helper resolves to that definition",
    );
    check(
        sped_unavailable_reason().contains("no route"),
        "SPED names the missing route",
    );
    check(
        sped_no_periods().contains("cannot generate"),
        "an empty SPED list cannot promise a file",
    );
    check(
        sped_request_error(401).contains("sign in"),
        "an authorization error asks for sign-in",
    );
    check(
        sped_request_error(500).contains("no working SPED list route"),
        "a server error names the route",
    );
    check(
        source.contains(
            "This server only lists SPED periods (GET /api/tax/sped); it has no route to generate or download the file.",
        ) && source.contains("No SPED period recorded \u{2014} this server cannot generate the file.")
            && source.contains("SPED records unavailable: sign in with permission to read tax data (HTTP {status}).")
            && source.contains("SPED records unavailable: the server has no working SPED list route (HTTP {status})."),
        "SPED status stays truthful",
    );
}

#[test]
fn issue_3518_tax_page_wiring_and_script_order() {
    let html = read("botui/ui/suite/tax/tax.html");
    for id in [
        "taxDocType",
        "taxPeriod",
        "taxErrorSummary",
        "taxSubmitStatus",
        "spedNote",
    ] {
        check(
            html.contains(&format!("id=\"{id}\"")),
            &format!("tax.html owns {id}"),
        );
    }
    check(
        find_pos(&html, "/suite/tax/tax-validation.js") < find_pos(&html, "/suite/tax/tax.js"),
        "validation loads before the app",
    );
    let app = read("botui/ui/suite/tax/tax.js");
    check(
        app.contains("function spedUnavailableReason()"),
        "the app defines the SPED reason it exposes",
    );
    check(
        app.contains("spedUnavailableReason: spedUnavailableReason"),
        "the exposed SPED helper resolves to that definition",
    );
}

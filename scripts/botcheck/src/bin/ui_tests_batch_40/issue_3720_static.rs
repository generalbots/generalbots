use super::support::{read, require_text, LOCALES};

const KEYS: [&str; 28] = [
    "docs-ai-destination-title",
    "docs-ai-destination-scope",
    "docs-ai-destination-scope-label",
    "docs-ai-destination-provider",
    "docs-ai-destination-provider-unknown",
    "docs-ai-destination-region",
    "docs-ai-destination-classification",
    "docs-ai-destination-class-public",
    "docs-ai-destination-class-internal",
    "docs-ai-destination-class-confidential",
    "docs-ai-destination-class-restricted",
    "docs-ai-destination-class-unclassified",
    "docs-ai-destination-machine",
    "docs-ai-destination-network",
    "docs-ai-destination-network-plain",
    "docs-ai-destination-external",
    "docs-ai-destination-external-plain",
    "docs-ai-destination-unknown-destination",
    "docs-ai-destination-selection",
    "docs-ai-destination-document",
    "docs-ai-destination-consent",
    "docs-ai-destination-consent-external",
    "docs-ai-destination-consent-required",
    "docs-ai-destination-no-consent",
    "docs-ai-destination-allowed",
    "docs-ai-destination-blocked",
    "docs-ai-destination-unknown",
    "docs-ai-destination-sending",
];

#[test]
fn docs_ai_destination_static_guards() {
    let shell = read("botui/ui/suite/docs/docs.html");
    let policy = read("botui/ui/suite/docs/modules/04d_ai_destination_policy.js");
    let notice = read("botui/ui/suite/docs/modules/04d_ai_destination_notice.js");
    let driver = read("botui/ui/suite/docs/modules/02_save.js");
    let fragment = read("botserver/crates/botdocs/src/ui_fragments/toolbar.rs");
    let ai_source = read("botserver/crates/botdocs/src/handlers_api/ai.rs");
    let forms_css = read("botui/ui/suite/docs/docs-forms.css");

    require_text(
        &shell,
        "/suite/docs/modules/04d_ai_destination_policy.js",
        "docs shell loads destination policy",
    );
    require_text(
        &shell,
        "/suite/docs/modules/04d_ai_destination_notice.js",
        "docs shell loads destination notice",
    );
    let actions_at = shell.find("04c_ai_actions.js").unwrap_or(usize::MAX);
    let policy_at = shell.find("04d_ai_destination_policy.js").unwrap_or(0);
    let notice_at = shell.find("04d_ai_destination_notice.js").unwrap_or(0);
    assert!(policy_at > actions_at, "destination policy loads after actions");
    assert!(notice_at > policy_at, "notice loads after policy");

    require_text(
        &ai_source,
        "pub fn processing_destination",
        "server processing destination",
    );
    require_text(
        &ai_source,
        "describe_processing_endpoint",
        "server describes endpoint",
    );
    require_text(
        &fragment,
        "data-docs-ai-destination=",
        "fragment destination attribute",
    );
    require_text(
        &fragment,
        "data-docs-ai-classification=",
        "fragment classification attribute",
    );
    require_text(
        &fragment,
        "processing_destination()",
        "fragment asks server destination",
    );
    require_text(
        &driver,
        "DocsAiDestination.authorize",
        "direct driver authorization",
    );
    assert!(policy.contains("POLICY") && policy.contains("unclassified"));
    require_text(&notice, "preventDefault", "notice blocks request");
    require_text(
        &policy,
        "docs-ai-destination-blocked",
        "blocked destination message",
    );
    require_text(
        &policy,
        "docs-ai-destination-unknown",
        "unknown destination message",
    );
    require_text(
        &notice,
        "consent.checked = false",
        "editing passage clears consent",
    );
    require_text(&forms_css, ".docs-ai-destination", "notice stylesheet");

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/docs-nav.ftl"));
        for key in KEYS {
            require_text(
                &catalog,
                &format!("{key} ="),
                &format!("{locale} carries {key}"),
            );
        }
    }
}

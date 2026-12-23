//! Offline regression contracts for #4416 — placeholder/disconnected campaign
//! transports must never create synthetic "sent" records or a false success.
//! Reads the shipped sources without spawning a server or provider.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn disconnected_transports_are_reported_as_unavailable_and_never_sent() {
    let state = repo_file("botserver/crates/botmarketing/src/state.rs");
    assert_contains(
        &state,
        "\"stub\" | \"none\" | \"ok\" | \"success\" | \"queued\"",
        "placeholder/queued receipts are not acceptance",
    );
    assert_contains(
        &state,
        "pub fn is_transport_unavailable(",
        "transport availability is distinct from a provider refusal",
    );

    let router =
        repo_file("botserver/src/main_module/routes/feature_routers/make_saas_router.rs");
    assert_contains(
        &router,
        "EMAIL_TRANSPORT_UNAVAILABLE",
        "mounted email callback reports the configured-transport constant",
    );
    assert_contains(
        &router,
        "WHATSAPP_TRANSPORT_UNAVAILABLE",
        "mounted WhatsApp callback reports the configured-transport constant",
    );

    let matrix = repo_file("botserver/crates/botmarketing/src/compliance/channel_matrix.rs");
    assert_contains(
        &matrix,
        "TransportUnavailable",
        "typed unavailable channel error exists",
    );
    assert_contains(
        &matrix,
        "\"transport_unavailable\"",
        "stable machine-readable unavailable code",
    );

    let publish = repo_file("botserver/crates/botmarketing/src/publish.rs");
    assert_contains(
        &publish,
        "record_transport_unavailable(",
        "publish reports unavailable email/WhatsApp channels",
    );
    assert_contains(
        &publish,
        "crate::state::is_transport_unavailable(&e)",
        "WhatsApp transport refusal is classified",
    );
    assert_contains(
        &publish,
        "Some(err) if crate::state::is_transport_unavailable(err)",
        "email transport refusal is classified",
    );

    let outcome = repo_file("botserver/crates/botmarketing/src/publish_outcome.rs");
    assert_contains(
        &outcome,
        "channel_errors.insert(channel.to_string(), error.to_value())",
        "unavailable channel lands in the publish channel_errors map",
    );
    assert_contains(
        &outcome,
        "error.code()",
        "unavailable channel skip event is recorded with the typed code",
    );

    let actions = repo_file("botui/ui/suite/js/campaigns/05_actions.js");
    assert_contains(
        &actions,
        "campaigns-published-unavailable",
        "publish UI shows the actionable unavailable state",
    );
}

#[test]
fn direct_campaign_send_requires_receipt_and_truthful_status() {
    let send = repo_file("botserver/crates/botmarketing/src/campaign_send.rs");
    assert_contains(
        &send,
        "Ok(receipt) if is_configured_receipt(&receipt)",
        "WhatsApp send requires a real provider receipt",
    );
    assert_contains(
        &send,
        "fn terminal_send_state(sent: i32, original_status: Option<&str>)",
        "terminal status is derived from accepted recipients",
    );
    assert_contains(
        &send,
        "marketing_campaigns::sent_at.eq(terminal.sent_at.then_some(completed_at))",
        "sent_at is only written when a recipient was accepted",
    );
    assert_contains(
        &send,
        "metrics.insert(\"status\".to_string(), serde_json::json!(terminal.metrics_status))",
        "metrics status is not hardcoded to sent",
    );
    assert_contains(
        &send,
        "if transport_unavailable && sent == 0",
        "unavailable transport response carries an actionable error code",
    );
    assert_contains(
        &send,
        "if sent > 0 {",
        "accepted recipients still complete the campaign",
    );

    let ui = repo_file("botui/ui/suite/xrm/xrm-campaigns.js");
    assert_contains(
        &ui,
        "result.error === \"transport_unavailable\"",
        "campaign review shows the localized unavailable message",
    );
    assert_contains(
        &ui,
        "xrm-cp-transport-unavailable",
        "transport unavailable copy uses a catalog key",
    );
}

#[test]
fn new_transport_unavailable_copy_exists_in_all_ten_locale_catalogs() {
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let runtime = repo_file(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        assert_contains(
            &runtime,
            "campaigns-published-unavailable = ",
            "publish unavailable catalog key in every locale",
        );
        let xrm = repo_file(&format!("botlib/locales/{locale}/ui-xrm-workspace.ftl"));
        assert_contains(
            &xrm,
            "xrm-cp-transport-unavailable = ",
            "campaign review unavailable catalog key in every locale",
        );
    }
}

#[test]
fn publish_queue_accepts_marketing_contacts_without_legacy_xrm_foreign_key() {
    let up = repo_file("botserver/migrations/6.10.17-marketing-recipients-contact-fk/up.sql");
    let down = repo_file("botserver/migrations/6.10.17-marketing-recipients-contact-fk/down.sql");
    assert_contains(
        &up,
        "ALTER TABLE marketing_recipients",
        "publish recipient FK migration targets marketing_recipients",
    );
    assert_contains(
        &up,
        "DROP CONSTRAINT IF EXISTS marketing_recipients_contact_id_fkey",
        "stale xrm_contacts FK is dropped for marketing_contacts queue rows",
    );
    assert_contains(
        &down,
        "ADD CONSTRAINT marketing_recipients_contact_id_fkey",
        "rollback restores the legacy constraint name",
    );
    assert_contains(
        &down,
        "REFERENCES xrm_contacts(id)",
        "rollback restores the legacy xrm_contacts reference",
    );
}

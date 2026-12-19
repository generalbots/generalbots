use super::support::{require_json, suite_exists};

const MODULES: &[&str] = &[
    "integrations/modules/01_state.js",
    "integrations/modules/02_source_kind.js",
    "integrations/modules/03_details_fields.js",
    "integrations/modules/03b_connect_form.js",
    "integrations/modules/03_details_panel.js",
];

#[test]
fn integrations_connect_harness_loads_the_five_shipped_modules() {
    for module in MODULES {
        assert!(suite_exists(module), "{module} must exist");
    }
}

#[test]
fn integrations_connect_fixture_is_captured_for_four_providers() {
    let fixture = require_json(
        "botui/ui/suite/tests/webtest-integrations-connect/catalog-fixture.json",
    );
    let providers = super::support::array_of(&fixture, "providers", "catalog fixture");
    assert_eq!(providers.len(), 4, "captured providers");
    let ids: Vec<String> = providers
        .iter()
        .map(|entry| super::support::string_of(entry, "id", "provider"))
        .collect();
    assert_eq!(ids.join(","), "whatsapp,msteams,twilio,weather");
}

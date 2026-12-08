//! #3235 — the offline Integrations UI test renders a captured catalog payload.
//!
//! `botui/ui/suite/tests/webtest-integrations-connect/` feeds the real catalog
//! JSON for one provider per credential family into the shipped
//! `03_details_fields.js` / `03b_connect_form.js` modules and asserts every
//! declared field renders with its label and that the submit builds the body
//! `POST /api/bots/:id/integration-connections` expects. A capture is only
//! worth something while it still matches the seed, so this guard re-derives
//! the same four providers from `provider_by_id` and fails on any drift
//! (renamed field, changed input type, secret flag, label or auth method).
//!
//! The payload holds the subset the UI reads (`id`, `name`, `llm_available`,
//! `auth.method`, `auth.fields`); the long prose of the auth profile
//! (`instructions`, `setup_steps`, `least_privilege`) is not rendered by the
//! connect form and is deliberately not captured.

use serde_json::Value;

use super::provider_by_id;

const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../botui/ui/suite/tests/webtest-integrations-connect/catalog-fixture.json"
));

/// One provider per family the issue names: messaging channel, productivity
/// bot, SMS carrier and a plain API key.
const FAMILIES: [&str; 4] = ["whatsapp", "msteams", "twilio", "weather"];

fn serialized_auth_field(field: &super::types::AuthField) -> Value {
    serde_json::to_value(*field).expect("auth field serializes")
}

#[test]
fn the_connect_form_fixture_is_the_catalog_the_server_serves() {
    let fixture: Value = serde_json::from_str(FIXTURE).expect("fixture must be valid JSON");
    let captured = fixture["providers"]
        .as_array()
        .expect("fixture declares a providers array");
    assert_eq!(
        captured.len(),
        FAMILIES.len(),
        "one captured provider per credential family"
    );

    for id in FAMILIES {
        let entry = captured
            .iter()
            .find(|entry| entry["id"] == id)
            .unwrap_or_else(|| panic!("the fixture must capture '{id}'"));
        let served = provider_by_id(id).unwrap_or_else(|| panic!("catalog lost '{id}'"));
        let served_auth = serde_json::to_value(served.auth).expect("auth profile serializes");

        assert_eq!(entry["name"], served.name, "{id}: display name drifted");
        assert_eq!(
            entry["module"],
            Value::from(served.module),
            "{id}: the consuming module drifted"
        );
        assert_eq!(
            entry["llm_available"], served.llm_available,
            "{id}: the catalog's availability flag drifted from the capture"
        );
        assert_eq!(
            entry["auth"]["method"], served_auth["method"],
            "{id}: auth method drifted"
        );

        let captured_fields = entry["auth"]["fields"]
            .as_array()
            .expect("captured auth fields");
        assert_eq!(
            captured_fields.len(),
            served.auth.fields.len(),
            "{id}: the capture must list every seed field"
        );
        for (index, field) in served.auth.fields.iter().enumerate() {
            assert_eq!(
                captured_fields[index],
                serialized_auth_field(field),
                "{id}: field #{} drifted from the seed",
                index + 1
            );
        }
        // The capture is what makes the UI test meaningful: a provider whose
        // operator-facing credentials exist must expose them for entry, and a
        // secret must be a password input (the form keys the input type off
        // this flag only).
        assert!(
            !served.auth.fields.is_empty(),
            "{id} must declare credential fields"
        );
        for field in served.auth.fields {
            assert!(!field.label.trim().is_empty(), "{id}.{} label", field.key);
            if field.secret {
                assert_eq!(
                    field.input_type,
                    super::types::InputType::Password,
                    "{id}.{} is secret and must render as a password input",
                    field.key
                );
            }
        }
    }
}

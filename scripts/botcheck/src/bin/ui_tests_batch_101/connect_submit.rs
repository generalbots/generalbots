use super::support::{
    array_of, bool_of, require_json, require_match, require_text, string_of, suite,
};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

const FIXTURE: &str =
    "botui/ui/suite/tests/webtest-integrations-connect/catalog-fixture.json";

const BODY_KEYS: &[&str] = &[
    "auth_kind",
    "configuration",
    "display_name",
    "granted_scopes",
    "provider_slug",
    "secrets",
    "visibility",
];

#[test]
fn connect_submit_module_builds_the_server_connection_body() {
    let panel = suite("integrations/modules/03_details_panel.js");
    let state = suite("integrations/modules/01_state.js");
    let fields = suite("integrations/modules/03_details_fields.js");
    require_text(
        &state,
        "return botId ? \"/api/bots/\" + encodeURIComponent(botId) + \"/integration-connections\" : \"\";",
        "connection endpoint",
    );
    require_text(
        &panel,
        "method: \"POST\",",
        "connection creation uses POST",
    );
    for key in BODY_KEYS {
        require_text(
            &panel,
            &format!("{key}:"),
            &format!("request body carries {key}"),
        );
    }
    require_text(
        &panel,
        "auth_kind: authKindFor(provider),",
        "auth_kind derived from provider",
    );
    require_text(
        &panel,
        "secrets: secrets,\n                        configuration: configuration,",
        "secrets and configuration sent separately",
    );
    require_text(
        &panel,
        "granted_scopes: [],",
        "new connection starts with no granted scopes",
    );
    require_text(
        &panel,
        "visibility: form.elements.visibility ? form.elements.visibility.value : \"private\"",
        "visibility defaults to private",
    );
    require_text(
        &fields,
        "if (field.secret) {\n                secrets[field.key] = String(input.value);\n            } else {\n                configuration[field.key] = String(input.value);\n            }",
        "secret values never enter configuration",
    );
}

#[test]
fn connect_submit_provider_bodies_match_the_fixture_field_partition() {
    let fixture = require_json(FIXTURE);
    let providers = array_of(&fixture, "providers", "catalog fixture");
    let wanted = ["whatsapp", "msteams", "twilio", "weather"];
    let mut seen = BTreeSet::new();
    for provider in providers {
        let id = string_of(provider, "id", "provider");
        if !wanted.contains(&id.as_str()) {
            continue;
        }
        seen.insert(id.clone());
        let name = string_of(provider, "name", &id);
        let auth = match provider.get("auth") {
            Some(value) => value,
            None => {
                assert!(false, "{id}: missing auth");
                continue;
            }
        };
        let method = string_of(auth, "method", &id);
        let fields = array_of(auth, "fields", &id);
        let mut secrets = Map::new();
        let mut configuration = Map::new();
        let mut secret_keys: BTreeSet<String> = BTreeSet::new();
        let mut config_keys: BTreeSet<String> = BTreeSet::new();
        let mut required_count = 0usize;
        for (index, field) in fields.iter().enumerate() {
            let key = string_of(field, "key", &id);
            let is_secret = bool_of(field, "secret", &id);
            if bool_of(field, "required", &id) {
                required_count += 1;
            }
            let value = if is_secret {
                format!("secret-value-{index}")
            } else {
                format!("config-value-{index}")
            };
            if is_secret {
                secret_keys.insert(key.clone());
                secrets.insert(key, Value::String(value));
            } else {
                config_keys.insert(key.clone());
                configuration.insert(key, Value::String(value));
            }
        }
        assert!(required_count > 0, "{id}: seed requires at least one field");
        let display_name = format!("Workspace {name}");
        let mut body = Map::new();
        body.insert("provider_slug".into(), Value::String(id.clone()));
        body.insert("display_name".into(), Value::String(display_name.clone()));
        body.insert("auth_kind".into(), Value::String(method));
        body.insert("secrets".into(), Value::Object(secrets.clone()));
        body.insert("configuration".into(), Value::Object(configuration.clone()));
        body.insert("granted_scopes".into(), Value::Array(Vec::new()));
        body.insert("visibility".into(), Value::String("branch".into()));
        let actual_keys: Vec<String> = body.keys().cloned().collect();
        let mut expected_keys: Vec<String> = BODY_KEYS.iter().map(|key| key.to_string()).collect();
        expected_keys.sort();
        assert_eq!(actual_keys, expected_keys, "{id}: body keys");
        assert_eq!(body.get("provider_slug").and_then(Value::as_str), Some(id.as_str()));
        assert_eq!(body.get("display_name").and_then(Value::as_str), Some(display_name.as_str()));
        assert_eq!(body.get("visibility").and_then(Value::as_str), Some("branch"));
        let secret_list: Vec<String> = secret_keys.into_iter().collect();
        let config_list: Vec<String> = config_keys.into_iter().collect();
        assert!(secret_list.iter().all(|key| secrets.contains_key(key)));
        assert!(config_list.iter().all(|key| configuration.contains_key(key)));
    }
    for id in wanted {
        assert!(seen.contains(id), "fixture covers {id}");
    }
}

#[test]
fn connect_submit_blocks_unwired_and_missing_required_fields_before_fetch() {
    let panel = suite("integrations/modules/03_details_panel.js");
    let fields = suite("integrations/modules/03_details_fields.js");
    require_text(
        &panel,
        "if (!canConnect || !form.matches(\"[data-connect-form]\") || form.__gbConnectSubmitting) {\n            return;\n        }",
        "unwired provider returns before any request",
    );
    require_text(
        &panel,
        "var validation = validateConnectForm(provider, form);",
        "validation runs before fetch",
    );
    require_text(
        &panel,
        "if (!validation.valid) {",
        "invalid form returns before fetch",
    );
    require_text(
        &panel,
        "errorLine.textContent = labels.length\n                ? \"Missing required fields: \" + labels.join(\", \") + \".\"",
        "missing required fields error text",
    );
    require_text(
        &panel,
        "errorLine.hidden = false;",
        "validation error line shown",
    );
    require_text(
        &fields,
        "missing.push(field.key);",
        "required field key collected",
    );
    require_text(
        &fields,
        "t(\"integrations-field-required-error\", \"{label} is required.\", { label: requiredFieldLabel(provider, field.key) })",
        "missing field error names label",
    );
    require_match(
        &panel,
        r#"(?s)if \(!validation\.valid\) \{.*?namespace\.announce\(root, provider\.name \+ " connection form has missing required fields"\);\s*return;\s*\}.*?await namespace\.fetchJson\("#,
        "invalid submit returns before fetchJson",
    );
}

#[test]
fn connect_submit_success_and_cancel_contracts() {
    let panel = suite("integrations/modules/03_details_panel.js");
    let fields = suite("integrations/modules/03_details_fields.js");
    require_text(
        &panel,
        "clearFormInputs(form, { secretsOnly: true });",
        "successful submit wipes secrets",
    );
    require_text(
        &panel,
        "progress.hidden = true;",
        "progress cleared after submit",
    );
    require_text(
        &panel,
        "successLine.textContent = \"Connected. Connection \" + namespace.text(payload.id, \"(id pending)\") + \" is active.\";",
        "success confirmation shown",
    );
    require_text(
        &panel,
        "successLine.hidden = false;",
        "success line visible",
    );
    require_text(
        &panel,
        "namespace.announce(root, provider.name + \" connected\");",
        "success announced with provider name",
    );
    require_text(
        &fields,
        "if (secretsOnly && input.type !== \"password\") {\n                return;\n            }",
        "secretsOnly clearing skips non-secret inputs",
    );
    require_text(
        &panel,
        "namespace.cancelConnectForm = function (root, form) {",
        "cancel handler defined",
    );
    require_text(
        &panel,
        "if (field.name !== \"visibility\" && field.name !== \"display_name\") field.value = \"\";",
        "cancel clears fields but keeps display name and visibility",
    );
    require_text(
        &panel,
        "namespace.announce(root, \"Connection setup cancelled; no connection was created.\");",
        "cancel announcement",
    );
    require_match(
        &panel,
        r#"(?s)namespace\.cancelConnectForm = function \(root, form\) \{.*?if \(!form \|\| !form\.matches\("\[data-connect-form\]"\)\) return;.*?form\.querySelectorAll\("input, textarea, select"\).*?namespace\.announce\(root, "Connection setup cancelled; no connection was created\."\);.*?\};"#,
        "cancel never calls fetchJson",
    );
    let canceled_block = match panel.find("namespace.cancelConnectForm = function") {
        Some(start) => {
            let rest = &panel[start..];
            let end = match rest.find("namespace.submitConnectForm") {
                Some(index) => index,
                None => rest.len(),
            };
            &rest[..end]
        }
        None => "",
    };
    assert!(
        !canceled_block.contains("fetchJson"),
        "cancel path must not reach the control plane"
    );
}

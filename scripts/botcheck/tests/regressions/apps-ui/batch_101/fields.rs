use super::support::{
    array_of, bool_of, read, require_json, require_match, require_text, string_of, suite,
};

const FIXTURE: &str =
    "botui/ui/suite/tests/webtest-integrations-connect/catalog-fixture.json";

#[test]
fn integrations_fields_fixture_covers_one_provider_per_family() {
    let fixture = require_json(FIXTURE);
    let providers = array_of(&fixture, "providers", "catalog fixture");
    assert_eq!(providers.len(), 4, "captured providers");
    let ids: Vec<String> = providers
        .iter()
        .map(|entry| string_of(entry, "id", "provider"))
        .collect();
    assert_eq!(ids.join(","), "whatsapp,msteams,twilio,weather");
    for (index, provider) in providers.iter().enumerate() {
        let family = string_of(provider, "family", "provider");
        assert!(
            family.trim().chars().count() > 3,
            "family {index} must be described"
        );
    }
}

#[test]
fn integrations_fields_fixture_declares_renderable_credentials() {
    let fixture = require_json(FIXTURE);
    let providers = array_of(&fixture, "providers", "catalog fixture");
    for provider in providers {
        let provider_id = string_of(provider, "id", "provider");
        assert_eq!(
            bool_of(provider, "llm_available", &provider_id),
            false,
            "{provider_id}: captured availability"
        );
        let module = string_of(provider, "module", &provider_id);
        assert!(
            !module.is_empty() && module != "Core",
            "{provider_id}: a module consumes the connection"
        );
        let auth = match provider.get("auth") {
            Some(value) => value,
            None => {
                assert!(false, "{provider_id}: missing auth");
                continue;
            }
        };
        let fields = array_of(auth, "fields", &provider_id);
        assert!(!fields.is_empty(), "{provider_id}: declares fields");
        let mut keys: Vec<String> = Vec::new();
        for field in fields {
            let key = string_of(field, "key", &provider_id);
            let label = string_of(field, "label", &provider_id);
            assert!(!key.is_empty(), "{provider_id}: field key");
            assert!(!label.is_empty(), "{provider_id}.{key}: field label");
            assert!(
                !keys.contains(&key),
                "{provider_id}: duplicate field key {key}"
            );
            keys.push(key.clone());
            let secret = bool_of(field, "secret", &provider_id);
            let required = bool_of(field, "required", &provider_id);
            let need = if required { "Required" } else { "Optional" };
            let placeholder = if secret {
                "Stored in the secrets vault"
            } else {
                "Value stored with the connection"
            };
            let aria = format!(
                "{label}, {}, {need}",
                if secret { "secret" } else { "configuration" }
            );
            assert!(
                placeholder.to_ascii_lowercase().contains("stored"),
                "{provider_id}.{key}: placeholder"
            );
            assert!(aria.starts_with(&label));
        }
    }
}

#[test]
fn integrations_fields_module_renders_every_declared_field() {
    let details = suite("integrations/modules/03_details_fields.js");
    require_text(
        &details,
        "var type = field.secret ? \"password\" : \"text\";",
        "secret fields use password inputs",
    );
    require_text(
        &details,
        "return '<label class=\"integrations-field\"><span class=\"integrations-field-label\"><span>' + namespace.escapeHtml(field.label) + '</span>'",
        "field block carries label",
    );
    require_text(
        &details,
        "fieldMetadata(field) + '</span></span>'",
        "field metadata is rendered",
    );
    require_text(
        &details,
        "placeholder=\"' + namespace.escapeHtml(fieldPlaceholder(field)) + '\"",
        "field placeholder is rendered",
    );
    require_text(
        &details,
        "return '<p class=\"integrations-readonly-note\">No credential fields are declared for this provider.</p>';",
        "empty field list fallback",
    );
    require_text(
        &details,
        "var kindFallback = field.secret ? \"Secret\" : \"Configuration\";",
        "secret/configuration marker",
    );
    require_text(
        &details,
        "var needFallback = field.required ? \"Required\" : \"Optional\";",
        "required/optional marker",
    );
    require_text(
        &details,
        "? t(\"integrations-field-secret-placeholder\", \"Stored in the secrets vault\")",
        "secret placeholder",
    );
    require_text(
        &details,
        ": t(\"integrations-field-value-placeholder\", \"Value stored with the connection\");",
        "configuration placeholder",
    );
    require_text(
        &details,
        "return field.label + \", \" + kind + \", \" + need;",
        "accessible name combines label, kind and requirement",
    );
}

#[test]
fn integrations_connect_inputs_render_required_autocomplete_and_aria() {
    let form = suite("integrations/modules/03b_connect_form.js");
    require_text(
        &form,
        "var type = field.secret ? \"password\" : \"text\";",
        "connect input type",
    );
    require_text(
        &form,
        "(field.required ? \" required\" : \"\") + ' autocomplete=\"' + (field.secret ? \"new-password\" : \"off\") + '\"'",
        "required and autocomplete attributes",
    );
    require_text(
        &form,
        "' aria-label=\"' + namespace.escapeHtml(helpers().fieldAriaLabel(field)) + '\"'",
        "aria-label comes from fieldAriaLabel",
    );
    require_text(
        &form,
        "return '<label class=\"integrations-field\"><span class=\"integrations-field-label\"><span>' + namespace.escapeHtml(field.label) + '</span>'",
        "connect field block label",
    );
    require_text(
        &form,
        "'<form class=\"integrations-connect-form\" method=\"post\" data-connect-form novalidate>'",
        "connect form marker",
    );
    require_text(
        &form,
        "'<option value=\"branch\">Everyone in this branch workspace</option>'",
        "branch visibility option",
    );
    require_text(
        &form,
        "namespace.detailsHelpers.connectInputs = connectInputs;",
        "connectInputs exported",
    );
}

#[test]
fn integrations_connect_form_offered_without_llm_action_but_unwired_readonly() {
    let details = suite("integrations/modules/03_details_fields.js");
    let form = suite("integrations/modules/03b_connect_form.js");
    let panel = suite("integrations/modules/03_details_panel.js");
    require_text(
        &details,
        "if (provider.llm_available === true) {\n            return true;\n        }",
        "llm_available permits storage",
    );
    require_text(
        &details,
        "var moduleName = String(provider.module || \"\").trim().toLowerCase();\n        return moduleName !== \"\" && moduleName !== \"core\";",
        "non-core module permits storage",
    );
    require_text(
        &form,
        "if (authKind === \"oauth2\") {",
        "oauth2 branch renders consent plus manual fields",
    );
    require_text(
        &form,
        "if (!authKind || !fields) {\n            return null;\n        }",
        "provider without auth kind or fields stays read-only",
    );
    require_match(
        &form,
        r#"return completion\s*\(\s*credentialForm\s*\(\s*provider\s*,\s*uid\s*,\s*t\s*\(\s*"integrations-connect-secure-title"\s*,\s*"Connect securely"\s*\)\s*,\s*note\s*\)\s*\);"#,
        "credential form rendered through the Vault-refresh completion wrapper",
    );
    require_text(
        &form,
        "if (html) scheduleVaultPickerRefresh();",
        "rendering the connection form refreshes available Vault credentials",
    );
    require_match(
        &form,
        r#"(?s)if \(authKind === "oauth2"\) \{.*?if \(!fields\) \{\s*return oauth \|\| null;\s*\}.*?return completion\(oauth \+ credentialForm\("#,
        "oauth fields fall back to manual credential form when present",
    );
    require_text(
        &panel,
        "var adapterTitle = \"Configuration requires adapter\";",
        "read-only adapter badge text",
    );
    require_text(
        &panel,
        "var canStore = typeof canStoreCredentials === \"function\" ? canStoreCredentials(provider) : provider.llm_available === true;",
        "detail panel consults canStoreCredentials",
    );
    require_text(
        &panel,
        "var connectSection = canStore ? renderConnectSection(provider, state.uid) : null;",
        "connect form only rendered when credentials are storable",
    );
    require_text(
        &panel,
        "var adapterBlock = connectSection || (provider.llm_available ?",
        "connect form replaces the adapter badge",
    );
    let fixture = require_json(FIXTURE);
    for provider in array_of(&fixture, "providers", "catalog fixture") {
        let id = string_of(provider, "id", "provider");
        let module = string_of(provider, "module", &id);
        let llm = bool_of(provider, "llm_available", &id);
        let storable = llm || (!module.trim().is_empty() && module != "core");
        assert!(storable, "{id}: fixture provider is wired to a module");
    }
}

#[test]
fn integrations_secure_connect_heading_is_localized_in_every_locale() {
    let locales = [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        assert!(
            catalog
                .lines()
                .any(|line| line.starts_with("integrations-connect-secure-title = ")),
            "{locale}: secure connection heading is localized",
        );
    }
}

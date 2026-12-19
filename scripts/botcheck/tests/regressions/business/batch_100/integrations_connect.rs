use super::support::{
    find_index, forbid_text, parse_json, require_text, suite, count_matches,
};
use serde_json::Value;

fn as_str<'a>(value: &'a Value, key: &str, label: &str) -> &'a str {
    match value.get(key).and_then(Value::as_str) {
        Some(text) => text,
        None => {
            assert!(false, "{label}: missing string {key}");
            ""
        }
    }
}

fn as_bool(value: &Value, key: &str, label: &str) -> bool {
    match value.get(key).and_then(Value::as_bool) {
        Some(flag) => flag,
        None => {
            assert!(false, "{label}: missing boolean {key}");
            false
        }
    }
}

#[test]
fn issue_3235_capture_covers_one_provider_per_credential_family() {
    let fixture = parse_json(
        "botui/ui/suite/tests/webtest-integrations-connect/catalog-fixture.json",
        "catalog fixture",
    );
    let providers = match fixture.get("providers").and_then(Value::as_array) {
        Some(items) => items,
        None => {
            assert!(false, "captured providers missing");
            return;
        }
    };
    assert_eq!(providers.len(), 4, "captured providers");
    let ids: Vec<&str> = providers
        .iter()
        .map(|provider| as_str(provider, "id", "provider"))
        .collect();
    assert_eq!(ids.join(","), "whatsapp,msteams,twilio,weather", "captured provider ids");
    for (index, provider) in providers.iter().enumerate() {
        let family = as_str(provider, "family", "provider");
        assert!(family.trim().len() > 3, "family {index} must be described");
        let id = as_str(provider, "id", "provider");
        let module = as_str(provider, "module", id);
        assert!(!module.is_empty() && module != "Core", "{id}: a module consumes the connection");
        assert!(!as_bool(provider, "llm_available", id), "{id}: captured availability");
        let auth = match provider.get("auth") {
            Some(value) => value,
            None => {
                assert!(false, "{id}: auth missing");
                continue;
            }
        };
        let method = as_str(auth, "method", id);
        assert!(!method.is_empty(), "{id}: auth method declared");
        let fields = match auth.get("fields").and_then(Value::as_array) {
            Some(items) => items,
            None => {
                assert!(false, "{id}: auth fields missing");
                continue;
            }
        };
        assert!(!fields.is_empty(), "{id}: fields declared");
        let mut required = 0usize;
        for field in fields {
            let key = as_str(field, "key", id);
            let label = as_str(field, "label", id);
            assert!(!key.is_empty() && !label.is_empty(), "{id}: field key/label required");
            let secret = as_bool(field, "secret", key);
            let input_type = as_str(field, "input_type", key);
            assert_eq!(
                input_type,
                if secret { "password" } else { "text" },
                "{id}.{key}: input type"
            );
            if as_bool(field, "required", key) {
                required += 1;
            }
            let placeholder = as_str(field, "placeholder", key);
            assert!(!placeholder.is_empty(), "{id}.{key}: placeholder declared");
        }
        assert!(required > 0, "{id}: seed requires at least one field");
    }
}

#[test]
fn issue_3235_credentials_list_renders_every_declared_field_marker() {
    let fields_source = suite("integrations/modules/03_details_fields.js");
    require_text(&fields_source, "function renderFields(provider)", "renderFields exists");
    require_text(&fields_source, "var type = field.secret ? \"password\" : \"text\";", "secret input type");
    require_text(
        &fields_source,
        "<label class=\"integrations-field\"><span class=\"integrations-field-label\"><span>",
        "one field block per declared field",
    );
    require_text(
        &fields_source,
        "var kindFallback = field.secret ? \"Secret\" : \"Configuration\";",
        "secret/configuration marker",
    );
    require_text(
        &fields_source,
        "var needFallback = field.required ? \"Required\" : \"Optional\";",
        "required/optional marker",
    );
    require_text(
        &fields_source,
        "t(\"integrations-field-secret-placeholder\", \"Stored in the secrets vault\")",
        "secret placeholder",
    );
    require_text(
        &fields_source,
        "t(\"integrations-field-value-placeholder\", \"Value stored with the connection\")",
        "configuration placeholder",
    );
    require_text(
        &fields_source,
        "return field.label + \", \" + kind + \", \" + need;",
        "accessible field label",
    );
    require_text(
        &fields_source,
        "'placeholder=\"' + namespace.escapeHtml(fieldPlaceholder(field)) + '\" aria-label=\"' + namespace.escapeHtml(fieldAriaLabel(field)) + '\">'",
        "renderer emits placeholder and aria-label",
    );
}

#[test]
fn issue_3235_connect_form_offers_input_for_every_field() {
    let form_source = suite("integrations/modules/03b_connect_form.js");
    require_text(&form_source, "function connectInputs(provider, uid)", "connectInputs exists");
    require_text(&form_source, "return helpers().fieldSource(provider).map(", "uses field source");
    require_text(&form_source, "var type = field.secret ? \"password\" : \"text\";", "secret input type");
    require_text(&form_source, "name=\"' + namespace.escapeHtml(field.key) + '\"", "field name attribute");
    require_text(&form_source, "(field.required ? \" required\" : \"\")", "required attribute only when required");
    require_text(
        &form_source,
        "autocomplete=\"' + (field.secret ? \"new-password\" : \"off\") + '\"",
        "secrets never autofilled",
    );
    require_text(
        &form_source,
        "aria-label=\"' + namespace.escapeHtml(helpers().fieldAriaLabel(field)) + '\"",
        "accessible name",
    );
    require_text(&form_source, "data-connect-form", "credential form marker");
    require_text(&form_source, "name=\"display_name\" required maxlength=\"255\"", "display name input");
    require_text(&form_source, "<option value=\"private\">", "private visibility option");
    require_text(&form_source, "<option value=\"branch\">", "branch visibility option");
    require_text(&form_source, "data-connect-progress hidden role=\"status\"", "progress line");
    require_text(&form_source, "data-connect-error hidden role=\"alert\"", "error line");
    require_text(&form_source, "data-connect-success hidden role=\"status\"", "success line");
    require_text(&form_source, "function renderConnectSection(provider, uid)", "connect section renderer");
    require_text(&form_source, "return credentialForm(", "connect section returns form");
    let state = suite("integrations/modules/01_state.js");
    require_text(
        &state,
        "namespace.allowedAuthKinds = [\"api_key\", \"basic\", \"token\", \"access_key\", \"oauth2\", \"protocol\"];",
        "allowed auth kinds accept all captured provider methods",
    );
}

#[test]
fn issue_3235_unwired_providers_stay_read_only() {
    let fields_source = suite("integrations/modules/03_details_fields.js");
    let start = find_index(&fields_source, "function canStoreCredentials(provider)", "canStoreCredentials");
    let end = find_index(&fields_source, "function collectFieldValues", "collectFieldValues");
    assert!(start < end, "canStoreCredentials precedes collectFieldValues");
    let can_store = &fields_source[start..end];
    require_text(can_store, "if (provider.llm_available === true) {", "adapter-backed provider can store");
    require_text(can_store, "var moduleName = String(provider.module || \"\").trim().toLowerCase();", "module name normalized");
    require_text(
        can_store,
        "return moduleName !== \"\" && moduleName !== \"core\";",
        "wired module accepts credentials, unwired rejected",
    );
    let panel = suite("integrations/modules/03_details_panel.js");
    require_text(&panel, "var adapterTitle = \"Configuration requires adapter\";", "adapter badge title");
    require_text(
        &panel,
        "var canStore = typeof canStoreCredentials === \"function\" ? canStoreCredentials(provider) : provider.llm_available === true;",
        "detail panel uses canStoreCredentials",
    );
    require_text(
        &panel,
        "var connectSection = canStore ? renderConnectSection(provider, state.uid) : null;",
        "wired provider renders connect form",
    );
    require_text(
        &panel,
        "var adapterBlock = connectSection || (provider.llm_available ?",
        "connect form replaces adapter badge",
    );
    require_text(
        &panel,
        "<strong>' + namespace.escapeHtml(adapterTitle) + '</strong>",
        "unwired provider shows adapter badge",
    );
}

#[test]
fn issue_3235_submit_posts_secrets_and_settings_contract() {
    let panel = suite("integrations/modules/03_details_panel.js");
    let start = find_index(&panel, "namespace.submitConnectForm = async function (root, form)", "submit handler");
    let end = find_index(&panel, "namespace.saveOAuthClient", "oauth client handler");
    assert!(start < end, "submit handler precedes oauth handler");
    let submit = &panel[start..end];
    require_text(
        submit,
        "if (!canConnect || !form.matches(\"[data-connect-form]\") || form.__gbConnectSubmitting) {",
        "unwired providers never reach the control plane",
    );
    let validate_at = find_index(submit, "validation = validateConnectForm(provider, form);", "validation runs before fetch");
    let fetch_at = find_index(submit, "var payload = await namespace.fetchJson(url, {", "single fetch after validation");
    assert!(validate_at < fetch_at, "validation runs before the request");
    require_text(
        submit,
        "\"Missing required fields: \" + labels.join(\", \") + \".\"",
        "missing required field error",
    );
    require_text(submit, "errorLine.hidden = false;", "error line shown");
    require_text(submit, "provider_slug: provider.id,", "provider_slug");
    require_text(submit, "display_name: displayName,", "display_name");
    require_text(submit, "auth_kind: authKindFor(provider),", "auth_kind");
    require_text(submit, "secrets: secrets,", "secrets under secrets");
    require_text(submit, "configuration: configuration,", "configuration under configuration");
    require_text(submit, "granted_scopes: [],", "granted_scopes");
    require_text(
        submit,
        "visibility: form.elements.visibility ? form.elements.visibility.value : \"private\"",
        "visibility",
    );
    require_text(submit, "var url = namespace.connectionsUrl();", "connection endpoint helper");
    require_text(submit, "clearFormInputs(form, { secretsOnly: true });", "secrets wiped after submit");
    require_text(submit, "successLine.hidden = false;", "confirmation shown");
    require_text(submit, "namespace.announce(root, provider.name + \" connected\");", "connection announced");
    let state = suite("integrations/modules/01_state.js");
    require_text(
        &state,
        "return botId ? \"/api/bots/\" + encodeURIComponent(botId) + \"/integration-connections\" : \"\";",
        "connections endpoint",
    );
    let fields_source = suite("integrations/modules/03_details_fields.js");
    require_text(
        &fields_source,
        "secrets[field.key] = String(input.value);",
        "secret values collected into secrets",
    );
    require_text(
        &fields_source,
        "configuration[field.key] = String(input.value);",
        "non-secret values collected into configuration",
    );
    require_text(
        &fields_source,
        "if (secretsOnly && input.type !== \"password\") {",
        "clearFormInputs only wipes secret inputs",
    );
    let keys = ["auth_kind", "configuration", "display_name", "granted_scopes", "provider_slug", "secrets", "visibility"];
    for key in keys {
        require_text(&submit, key, "documented body key");
    }
    forbid_text(&submit, "secrets: configuration", "secrets must never travel in configuration");
    let body_keys_count = count_matches(&submit, "secrets: secrets,");
    assert_eq!(body_keys_count, 1, "one secrets body field");
}

#[test]
fn issue_3235_cancel_clears_fields_without_request_and_announces() {
    let panel = suite("integrations/modules/03_details_panel.js");
    let start = find_index(&panel, "namespace.cancelConnectForm = function (root, form)", "cancel handler");
    let end = find_index(&panel, "namespace.submitConnectForm = async function", "submit handler");
    assert!(start < end, "cancel handler precedes submit handler");
    let cancel = &panel[start..end];
    require_text(
        cancel,
        "if (!form || !form.matches(\"[data-connect-form]\")) return;",
        "cancel only handles connect forms",
    );
    require_text(
        cancel,
        "if (field.name !== \"visibility\" && field.name !== \"display_name\") field.value = \"\";",
        "display name remains for retry",
    );
    require_text(
        cancel,
        "namespace.announce(root, \"Connection setup cancelled; no connection was created.\");",
        "cancel is announced",
    );
    forbid_text(cancel, "fetchJson", "cancel must not call the control plane");
    forbid_text(cancel, "fetch(", "cancel must not fetch");
    let form_source = suite("integrations/modules/03b_connect_form.js");
    require_text(&form_source, "data-action=\"cancel-connect\"", "cancel button wired");
    require_text(&panel, "\" connection failed\"", "failure announced");
}

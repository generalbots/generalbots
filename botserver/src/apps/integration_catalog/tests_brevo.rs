use super::types::{AuthMethod, Risk};
use super::{llm_actions, provider_by_id, search};

#[test]
fn brevo_catalog_publishes_five_typed_catalog_actions() {
    let provider = provider_by_id("brevo");
    assert!(provider.is_some(), "brevo provider is missing");
    let Some(provider) = provider else {
        return;
    };
    assert_eq!(provider.name, "Brevo");
    assert_eq!(provider.category.as_str(), "developer");
    assert_eq!(provider.strategy.as_str(), "integrate");
    assert_eq!(provider.module, Some("botemail"));
    assert_eq!(
        provider.official_docs,
        Some("https://developers.brevo.com/reference")
    );
    assert_eq!(
        provider.credentials_url,
        Some("https://app.brevo.com/settings/keys/api")
    );
    assert_eq!(provider.auth.method, AuthMethod::ApiKey);
    let field = provider
        .auth
        .fields
        .iter()
        .find(|field| field.key == "api_key");
    assert!(field.is_some_and(|field| field.secret && field.required));
    #[cfg(feature = "integrations")]
    assert!(provider.llm_available);

    let expected = [
        ("brevo.messages.list", "list", Risk::Low, false),
        ("brevo.messages.get", "get", Risk::Low, false),
        ("brevo.domains.list", "list", Risk::Low, false),
        ("brevo.messages.send", "send", Risk::Medium, true),
        ("brevo.domains.delete", "delete", Risk::High, true),
    ];
    assert_eq!(provider.actions.len(), expected.len());
    for (action, (name, verb, risk, approval)) in provider.actions.iter().zip(expected) {
        assert_eq!(action.name, name);
        assert_eq!(action.verb, verb);
        assert_eq!(action.risk, risk);
        assert_eq!(action.requires_approval, approval);
        assert!(!action.summary.trim().is_empty());
        assert!(!action.params.is_empty() || name == "brevo.domains.list");
    }
    let list = provider
        .actions
        .iter()
        .find(|action| action.name == "brevo.messages.list")
        .and_then(|action| action.params.iter().find(|param| param.name == "limit"));
    assert!(list.is_some_and(|param| !param.required));
    let send = provider
        .actions
        .iter()
        .find(|action| action.name == "brevo.messages.send")
        .map(|action| action.params.iter().map(|param| param.name).collect::<Vec<_>>());
    assert_eq!(
        send,
        Some(vec!["to", "subject", "body", "sender", "sender_name", "html"])
    );
    let delete = provider
        .actions
        .iter()
        .find(|action| action.name == "brevo.domains.delete")
        .and_then(|action| action.params.first());
    assert!(delete.is_some_and(|param| param.name == "domain_name" && param.required));
}

#[test]
fn brevo_llm_manifest_and_search_are_discoverable() {
    let actions = llm_actions("brevo");
    assert!(actions.is_some(), "brevo LLM manifest is missing");
    let Some(actions) = actions else {
        return;
    };
    assert_eq!(actions.len(), 5);
    let names: Vec<&str> = actions.iter().map(|action| action.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "brevo.messages.list",
            "brevo.messages.get",
            "brevo.domains.list",
            "brevo.messages.send",
            "brevo.domains.delete",
        ]
    );
    let rendered = serde_json::to_string(&actions).unwrap_or_default();
    for banned in ["api_key", "secret", "token", "vault", "authorization"] {
        assert!(!rendered.to_lowercase().contains(banned), "manifest leaked {banned}");
    }
    let found = search(Some("brevo"), None, None);
    assert_eq!(found.provider_count, 1);
    assert_eq!(found.providers[0].id, "brevo");
    let found_by_action = search(Some("domains.delete"), None, None);
    assert!(found_by_action.providers.iter().any(|provider| provider.id == "brevo"));
}

#[cfg(feature = "integrations")]
#[test]
fn brevo_adapter_actions_satisfy_catalog_statuses() {
    use super::types::Status;

    let provider = provider_by_id("brevo");
    assert!(provider.is_some(), "brevo provider is missing");
    let Some(provider) = provider else {
        return;
    };
    assert_eq!(provider.status, Status::Built);
    assert!(provider.adapter_present);
    assert_eq!(provider.adapter_action_count, 5);
    assert!(provider.actions.iter().all(|action| action.implemented));
    let registered = botintegrations::providers::implemented_action_names("brevo");
    assert_eq!(
        registered,
        botintegrations::providers::brevo::BREVO_IMPLEMENTED_ACTIONS
    );
    let safe = botintegrations::providers::llm_safe_actions("brevo");
    let safe_names: Vec<&str> = safe.iter().map(|action| action.name.as_str()).collect();
    let catalog_names: Vec<&str> = provider
        .actions
        .iter()
        .map(|action| action.name.as_str())
        .collect();
    assert_eq!(safe_names, catalog_names);
    let rendered = serde_json::to_string(&safe).unwrap_or_default().to_lowercase();
    for banned in ["api_key", "secret", "token", "vault", "authorization"] {
        assert!(!rendered.contains(banned), "safe metadata leaked {banned}");
    }
}

#[cfg(not(feature = "integrations"))]
#[test]
fn brevo_actions_stay_unimplemented_without_the_registry() {
    let provider = provider_by_id("brevo");
    assert!(provider.is_some(), "brevo provider is missing");
    let Some(provider) = provider else {
        return;
    };
    assert!(provider.actions.iter().all(|action| !action.implemented));
    assert!(!provider.adapter_present);
}

use std::collections::HashSet;

use serde_json::Value;

#[cfg(feature = "integrations")]
use super::types::Status;
use super::types::{AuthMethod, InputType, ProviderSource, Risk};
use super::{llm_actions, provider_by_id, search};

#[test]
fn provider_ids_and_names_are_unique() {
    let catalog = search(None, None, None);
    // Snapshot counts were maintained by hand and went stale every time the
    // free tier changed (142 after the Kilo-only trim removed OVH and LLM7).
    // Assert internal consistency plus a floor instead: dropping a provider is
    // then a deliberate change, not a silently accepted drift.
    assert!(
        catalog.provider_count >= 140,
        "catalog lost providers: {}",
        catalog.provider_count
    );
    assert_eq!(catalog.provider_count, catalog.providers.len());
    assert_eq!(catalog.totals.providers, catalog.provider_count);
    assert_eq!(catalog.totals.actions, catalog.action_count);
    assert_eq!(catalog.categories.len(), 10);
    // Slices 1-2 (#950): AWS, GitHub and Stripe have live adapters; all of
    // their catalog actions are implemented when the integrations feature
    // compiles the registry in (13 + 9 + 10), and none otherwise. Instagram
    // adds its three implementable Graph API actions on top of that.
    #[cfg(feature = "integrations")]
    // #2049/#2050 — Basecamp (2 advertised actions) and Twitch (3) were
    // registered (+5). #2057 removed Dropbox's *unimplemented* upload action,
    // which never counted here. #4393 moved Wise to the read-only Banking
    // feed profile, so `wise.transfers.create` is no longer advertised (-1),
    // while the read-only `wise.statements.list` action is now implemented
    // (+1): 325 - 1 + 1 = 325. #4583 adds Google Business Profile's five
    // local post/discovery actions: 325 + 5 = 330. #4578 adds LinkedIn
    // Organic's authors.list and posts.create actions: 330 + 2 = 332.
    // #4794 adds Mailjet's five cataloged message/domain actions: 332 + 5 = 337.
    // #4795 adds SendPulse's five cataloged message/domain actions: 337 + 5 = 342.
    // #4793 adds Brevo's five cataloged message/domain actions: 342 + 5 = 347.
    assert_eq!(catalog.totals.implemented_actions, 347);
    #[cfg(not(feature = "integrations"))]
    assert_eq!(catalog.totals.implemented_actions, 0);
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for provider in &catalog.providers {
        assert!(ids.insert(provider.id));
        assert!(names.insert(provider.name));
    }
}

#[test]
fn every_provider_publishes_a_vendor_link_and_numbered_setup_guide() {
    // #1854: the Integrations detail panel must always offer a vendor help
    // link and a numbered credential walkthrough, including unsupported
    // providers (which explain why no credential should be collected).
    let catalog = search(None, None, None);
    for provider in &catalog.providers {
        let docs = provider.official_docs.unwrap_or(Default::default());
        assert!(
            docs.starts_with("https://"),
            "{} must publish an https vendor help link, got {docs:?}",
            provider.id
        );
        assert!(
            provider.auth.setup_steps.len() >= 3,
            "{} must publish at least three numbered setup steps, got {}",
            provider.id,
            provider.auth.setup_steps.len()
        );
        assert!(
            provider
                .auth
                .setup_steps
                .iter()
                .all(|step| !step.trim().is_empty()),
            "{} must not publish empty setup steps",
            provider.id
        );
    }
}

#[test]
fn supported_providers_publish_a_direct_credentials_page() {
    // #1859: the docs link explains the API, but users still need the exact
    // vendor page where the token/key/OAuth app is created. Providers that
    // cannot issue credentials (unsupported/unknown, keyless free gateways or
    // the user-supplied OpenAI-compatible endpoint) must not advertise one.
    let catalog = search(None, None, None);
    for provider in &catalog.providers {
        let needs_credentials = !provider.auth.fields.is_empty()
            && !matches!(
                provider.auth.method,
                AuthMethod::Unknown | AuthMethod::Unsupported
            )
            && provider.id != "openai-compatible";
        if needs_credentials {
            let url = provider.credentials_url.unwrap_or(Default::default());
            assert!(
                url.starts_with("https://"),
                "{} must publish an https credential page, got {url:?}",
                provider.id
            );
            continue;
        }
        assert!(
            provider.credentials_url.is_none(),
            "{} must not advertise a credential page without a supported auth flow",
            provider.id
        );
    }
}

#[cfg(feature = "integrations")]
#[test]
fn github_and_stripe_flip_llm_available_without_status_drift() {
    // #2048 — the badge is derived: github's adapter answers every advertised
    // action (the exact-set test below pins it), so it is built, not partial.
    let expectations = [("github", Status::Built), ("stripe", Status::Built)];
    for (id, status) in expectations {
        let Some(provider) = provider_by_id(id) else {
            panic!("{id} provider is missing");
        };
        assert!(
            provider.llm_available,
            "{id} must advertise LLM availability"
        );
        assert_eq!(provider.status, status, "{id} status must not drift");
    }
}

#[cfg(feature = "integrations")]
#[test]
fn github_and_stripe_registered_actions_match_catalog_exactly() {
    let cases = [
        (
            "github",
            botintegrations::providers::github::GITHUB_IMPLEMENTED_ACTIONS,
        ),
        (
            "stripe",
            botintegrations::providers::stripe::STRIPE_IMPLEMENTED_ACTIONS,
        ),
    ];
    for (id, registered) in cases {
        let Some(provider) = provider_by_id(id) else {
            panic!("{id} provider is missing");
        };
        let registered_names: HashSet<String> =
            registered.iter().map(|key| format!("{id}.{key}")).collect();
        let registered_refs: HashSet<&str> = registered_names.iter().map(String::as_str).collect();
        let implemented: HashSet<&str> = provider
            .actions
            .iter()
            .filter(|action| action.implemented)
            .map(|action| action.name.as_str())
            .collect();
        assert_eq!(
            implemented, registered_refs,
            "{id} catalog profile and adapter registry diverge"
        );
        assert_eq!(
            provider.actions.len(),
            registered.len(),
            "{id} must not carry catalog-only actions without an adapter"
        );
    }
}

#[cfg(not(feature = "integrations"))]
#[test]
fn github_and_stripe_advertise_no_implemented_actions_without_the_registry() {
    for id in ["github", "stripe"] {
        let Some(provider) = provider_by_id(id) else {
            panic!("{id} provider is missing");
        };
        // The seed still declares the provider; what a build without the
        // adapter registry must not do is mark an action as implemented.
        assert!(provider.actions.iter().all(|action| !action.implemented));
    }
}

#[test]
fn factory_llm_providers_are_in_integrations_catalog() {
    // #1818: every provider the Rust factory can construct must appear in the
    // Integrations LLM catalog with a stable id and LLM availability.
    for id in [
        "openai",
        "claude",
        "azure-claude",
        "azure-gpt5",
        "glm",
        "bedrock",
        "vertex",
        "kiro",
        "deepinfra",
        "cerebras",
        "fireworks",
        "together",
        "openrouter",
        "requesty",
        "openai-compatible",
    ] {
        let Some(provider) = provider_by_id(id) else {
            panic!("factory LLM provider missing from catalog: {id}");
        };
        assert!(
            provider.llm_available,
            "{id} must be LLM-available in Integrations"
        );
        assert_eq!(
            provider.category.as_str(),
            "llm",
            "{id} must be in the llm category"
        );
        assert!(!provider.actions.is_empty(), "{id} must expose LLM actions");
    }
}

#[test]
fn expanded_action_names_are_unique() {
    let catalog = search(None, None, None);
    let mut names = HashSet::new();
    for provider in &catalog.providers {
        let mut provider_names = HashSet::new();
        for action in &provider.actions {
            assert!(provider_names.insert(action.name.as_str()));
            assert!(names.insert(action.name.as_str()));
        }
    }
}

#[test]
fn aws_auth_and_actions_are_explicit_and_guarded() {
    let Some(aws) = provider_by_id("aws") else {
        panic!("AWS provider is missing");
    };
    assert_eq!(aws.auth.method, AuthMethod::AccessKey);
    assert!(aws.official_docs.is_some());
    assert!(aws.llm_available);
    // Slice 1 (#950): the implemented flags mirror
    // botintegrations::providers::registry exactly for this build.
    let implemented_count = aws
        .actions
        .iter()
        .filter(|action| action.implemented)
        .count();
    #[cfg(feature = "integrations")]
    assert_eq!(implemented_count, 13);
    #[cfg(not(feature = "integrations"))]
    assert_eq!(implemented_count, 0);

    for key in ["access_key_id", "secret_access_key"] {
        let field = aws.auth.fields.iter().find(|field| field.key == key);
        assert!(field.is_some_and(|value| {
            value.secret && value.required && value.input_type == InputType::Password
        }));
    }
    for key in ["session_token", "region"] {
        let field = aws.auth.fields.iter().find(|field| field.key == key);
        assert!(field.is_some_and(|value| !value.required));
    }
    assert!(aws.auth.instructions.contains("workload identity"));
    assert!(aws.auth.instructions.contains("STS role"));
    assert!(aws.auth.instructions.contains("minimum custom IAM policy"));
    assert!(aws
        .auth
        .instructions
        .contains("never use root or AdministratorAccess"));
    assert!(aws.auth.instructions.contains("never enter LLM context"));

    let expected = [
        "aws.sts.caller_identity.get",
        "aws.s3.objects.list",
        "aws.s3.objects.search",
        "aws.s3.objects.get",
        "aws.s3.objects.put",
        "aws.s3.objects.delete",
        "aws.ec2.instances.describe",
        "aws.ec2.instances.start",
        "aws.ec2.instances.stop",
        "aws.cloudwatch.metrics.query",
        "aws.cloudwatch.logs.search",
        "aws.lambda.functions.list",
        "aws.lambda.functions.invoke",
    ];
    for name in expected {
        assert!(aws.actions.iter().any(|action| action.name == name));
    }
    for verb in ["put", "delete", "start", "stop", "invoke"] {
        let matching: Vec<_> = aws
            .actions
            .iter()
            .filter(|action| action.verb == verb)
            .collect();
        assert!(!matching.is_empty());
        assert!(matching
            .iter()
            .all(|action| action.requires_approval && action.risk != Risk::Low));
    }
}

#[test]
fn llm_action_manifest_omits_secret_auth_metadata() {
    let Some(aws) = provider_by_id("aws") else {
        panic!("AWS provider is missing");
    };
    let Some(actions) = llm_actions("aws") else {
        panic!("AWS LLM action manifest is missing");
    };
    let value = match serde_json::to_value(actions) {
        Ok(value) => value,
        Err(error) => {
            panic!("LLM action manifest serialization failed: {error}");
        }
    };
    let encoded = value.to_string();
    for field in aws.auth.fields.iter().filter(|field| field.secret) {
        assert!(!encoded.contains(field.key));
        assert!(!encoded.contains(field.label));
    }
    assert!(!encoded.contains("instructions"));
    assert!(!encoded.contains("least_privilege"));
    assert!(!encoded.contains("auth"));

    let Value::Array(items) = value else {
        panic!("LLM action manifest must be an array");
    };
    let allowed: HashSet<&str> = [
        "name",
        "summary",
        "params",
        "risk",
        "requires_approval",
        "implemented",
    ]
    .into_iter()
    .collect();
    for item in items {
        let Value::Object(fields) = item else {
            panic!("LLM action entries must be objects");
        };
        assert!(fields.keys().all(|key| allowed.contains(key.as_str())));
    }
}

/// #3235 — the 29 provider keys `config.csv` used to hold must exist as
/// catalog fields, otherwise the Integrations form renders nothing for them and
/// the runtime resolver has nowhere to read. Guards the seed against drift the
/// moment a key is added to the resolver table.
#[cfg(feature = "integrations")]
#[test]
fn every_migrated_config_key_maps_to_a_catalog_field() {
    use botintegrations::runtime_credentials::LEGACY_PROVIDER_KEYS;

    for row in LEGACY_PROVIDER_KEYS {
        let Some(provider) = provider_by_id(row.provider) else {
            panic!(
                "{} names provider '{}', which the catalog does not seed",
                row.key, row.provider
            );
        };
        // The first accepted name is the field the form writes; the remaining
        // entries are aliases for values already stored (`token` from an OAuth
        // exchange) and need not be declared.
        let field_key = row.field();
        let Some(field) = provider
            .auth
            .fields
            .iter()
            .find(|field| field.key == field_key)
        else {
            panic!(
                "{} resolves to {}.{}, which the seed does not declare",
                row.key, row.provider, field_key
            );
        };
        assert!(
            !field.label.trim().is_empty(),
            "{} must publish a label for {}",
            field.key,
            row.provider
        );
        // The UI marks what the operator must fill and what is a secret; a
        // credential-shaped field must never render as plain text.
        if field.secret {
            assert_eq!(
                field.input_type,
                InputType::Password,
                "{}.{} is secret and must render as a password input",
                row.provider,
                field.key
            );
        }
        assert!(
            !provider.auth.fields.is_empty(),
            "{} must publish credential fields",
            row.provider
        );
    }
}

#[test]
fn every_catalog_provider_declares_the_compiled_seed_source() {
    // #2346 — provenance must be on the wire, not inferred by the UI from a
    // build-time assumption. Every provider in this build is a Rust seed, so
    // the only honest token is `seeded:hardcoded`.
    let catalog = search(None, None, None);
    assert!(!catalog.providers.is_empty(), "catalog must expose providers");
    for provider in &catalog.providers {
        assert_eq!(provider.source, ProviderSource::SeededHardcoded);
        assert_eq!(provider.source.as_str(), "seeded:hardcoded");
    }
}

#[test]
fn catalog_payload_serializes_source_as_a_stable_token() {
    let Some(provider) = provider_by_id("aws") else {
        panic!("AWS provider is missing");
    };
    let value = match serde_json::to_value(&provider) {
        Ok(value) => value,
        Err(error) => panic!("provider payload serialization failed: {error}"),
    };
    assert_eq!(value["source"], "seeded:hardcoded");
}

#[test]
fn provider_not_found_uses_a_diagnostic_envelope() {
    // #2346 — a bare "not found" string gave the UI nothing to explain a bad
    // deep link. The 404 now carries the same envelope as the other catalog
    // routes plus the canonical id vocabulary.
    let body = super::routes::not_found_diagnostic();
    assert_eq!(body["error"], "provider_not_found");
    assert_eq!(body["code"], "provider_not_found");
    assert_eq!(body["message"], "Integration provider not found.");
    assert!(body["hint"]
        .as_str()
        .is_some_and(|hint| hint.contains("/catalog")));
    let Some(ids) = body["valid_provider_ids"].as_array() else {
        panic!("404 diagnostic must carry the canonical provider id list");
    };
    assert!(!ids.is_empty(), "the diagnostic id list must not be empty");
    assert!(ids.iter().any(|id| id.as_str() == Some("aws")));
    let listed: Vec<&str> = ids.iter().filter_map(|id| id.as_str()).collect();
    let mut canonical = listed.clone();
    canonical.sort_unstable();
    canonical.dedup();
    assert_eq!(listed, canonical, "diagnostic ids must be sorted and unique");
}

#[tokio::test]
#[ignore = "persistent browser contract server"]
async fn serve_catalog_for_browser() {
    use axum::{routing::get, Json, Router};
    use serde_json::json;

    let listener = match tokio::net::TcpListener::bind("127.0.0.1:8080").await {
        Ok(listener) => listener,
        Err(error) => {
            panic!("browser contract server bind failed: {error}");
        }
    };
    let router = super::register(Router::new())
        .route("/health", get(|| async { Json(json!({ "status": "ok" })) }))
        .route(
            "/api/product",
            get(|| async { Json(json!({ "sidebar": false })) }),
        )
        .route(
            "/api/integrations/connectors",
            get(|| async { Json(json!({ "connectors": [] })) }),
        );
    let result = axum::serve(listener, router).await;
    assert!(result.is_ok(), "browser contract server failed: {result:?}");
}

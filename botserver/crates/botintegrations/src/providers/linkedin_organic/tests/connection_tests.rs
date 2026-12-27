use super::*;

use crate::providers::linkedin_organic::action::request_from_action_params;
use crate::providers::linkedin_organic::authors::{
    parse_organization_acls, parse_userinfo, AuthorKind,
};
use crate::providers::linkedin_organic::client::LinkedInClient;
use crate::providers::linkedin_organic::connection::{
    merge_rotation, LinkedInOrganicCredentials,
};

#[test]
fn connection_request_moves_access_token_to_vault_and_keeps_ids_in_configuration() {
    let parsed = crate::request::split_request(&json!({
        "provider_slug": "linkedin_organic",
        "display_name": "LinkedIn Organic",
        "auth_kind": "oauth2",
        "access_token": ACCESS_TOKEN,
        "refresh_token": "refresh-synthetic-4578",
        "member_id": "urn:li:person:42",
        "organization_id": "urn:li:organization:900123",
        "author_type": "page"
    }))
    .expect("valid linkedin_organic connection");
    assert_eq!(
        parsed.secrets,
        json!({
            "access_token": ACCESS_TOKEN,
            "refresh_token": "refresh-synthetic-4578"
        })
    );
    assert!(parsed.configuration.get("access_token").is_none());
    assert_eq!(
        parsed.configuration.get("member_id").and_then(Value::as_str),
        Some("42")
    );
    assert_eq!(
        parsed.configuration.get("account_id").and_then(Value::as_str),
        Some("42")
    );
    assert_eq!(
        parsed
            .configuration
            .get("organization_id")
            .and_then(Value::as_str),
        Some("900123")
    );
    assert_eq!(
        parsed.configuration.get("page_id").and_then(Value::as_str),
        Some("900123")
    );
    assert_eq!(
        parsed.configuration.get("author_type").and_then(Value::as_str),
        Some("organization")
    );

    let missing = crate::request::split_request(&json!({
        "provider_slug": "linkedin_organic",
        "display_name": "LinkedIn Organic",
        "auth_kind": "oauth2",
        "member_id": "42"
    }))
    .expect_err("missing access token rejected");
    assert!(matches!(
        missing,
        crate::error::IntegrationError::Validation(_)
    ));
}

#[test]
fn stored_credentials_reject_tokens_in_configuration_and_rotation_preserves_refresh() {
    let credentials = LinkedInOrganicCredentials::from_stored(
        &json!({"access_token": ACCESS_TOKEN}),
        &json!({"member_id": "42", "organization_id": "900123"}),
    )
    .expect("stored credentials");
    assert_eq!(credentials.member_id.as_deref(), Some("42"));
    assert_eq!(credentials.organization_id.as_deref(), Some("900123"));
    assert_eq!(credentials.author_type, None);

    let leaked = LinkedInOrganicCredentials::from_stored(
        &json!({"access_token": ACCESS_TOKEN}),
        &json!({"access_token": "plaintext-leak"}),
    )
    .expect_err("token in configuration rejected");
    assert!(leaked.contains("Vault"));

    let mut rotated = json!({"access_token": "new-token-4578"});
    merge_rotation(
        "linkedin_organic",
        &mut rotated,
        &json!({
            "access_token": ACCESS_TOKEN,
            "refresh_token": "refresh-synthetic-4578"
        }),
    )
    .expect("rotation preserves refresh token");
    assert_eq!(
        rotated.get("access_token").and_then(Value::as_str),
        Some("new-token-4578")
    );
    assert_eq!(
        rotated.get("refresh_token").and_then(Value::as_str),
        Some("refresh-synthetic-4578")
    );
}

#[test]
fn token_and_identifier_validation_is_strict() {
    assert!(LinkedInOrganicCredentials::from_parts("", None, None, None, None).is_err());
    assert!(LinkedInOrganicCredentials::from_parts(
        "has space",
        None,
        None,
        None,
        None
    )
    .is_err());
    assert!(LinkedInOrganicCredentials::from_parts(
        ACCESS_TOKEN,
        None,
        Some("bad id"),
        None,
        None
    )
    .is_err());
    assert!(LinkedInOrganicCredentials::from_parts(
        ACCESS_TOKEN,
        None,
        None,
        Some("not-digits"),
        None
    )
    .is_err());
    assert!(LinkedInOrganicCredentials::from_parts(
        ACCESS_TOKEN,
        None,
        None,
        None,
        Some("member")
    )
    .is_err());
}

#[test]
fn author_discovery_parses_member_and_page_authors_deterministically() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![userinfo_response(), organizations_response()]);
    let client = LinkedInClient::new(transport.clone());
    let authors = runtime
        .block_on(client.list_authors(ACCESS_TOKEN))
        .expect("authors discovered");
    assert_eq!(authors.len(), 2);
    assert_eq!(authors[0].kind, AuthorKind::Member);
    assert_eq!(authors[0].urn, "urn:li:person:member-42");
    assert_eq!(authors[0].name.as_deref(), Some("Alice Fixture"));
    assert_eq!(authors[1].kind, AuthorKind::Organization);
    assert_eq!(authors[1].urn, "urn:li:organization:900123");
    assert_eq!(authors[1].vanity_name.as_deref(), Some("fixture-page"));

    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].url.ends_with("/v2/userinfo"));
    assert!(requests[1].url.contains("/v2/organizationAcls?q=roleAssignee"));
    let expected_authorization = format!("Bearer {ACCESS_TOKEN}");
    for request in &requests {
        assert_eq!(header(request, "LinkedIn-Version"), Some("202601"));
        assert_eq!(header(request, "X-Restli-Protocol-Version"), Some("2.0.0"));
        assert_eq!(
            header(request, "authorization"),
            Some(expected_authorization.as_str())
        );
    }

    let member = parse_userinfo(&json!({"sub": "member-42", "given_name": "A", "family_name": "B"}))
        .expect("userinfo parsed");
    assert_eq!(member.name.as_deref(), Some("A B"));
    let orgs = parse_organization_acls(&json!({
        "elements": [
            {"state": "APPROVED", "organization": {"id": 11, "localizedName": "One"}},
            {"state": "REVOKED", "organization": {"id": 12, "localizedName": "Two"}},
            {"state": "APPROVED", "organization": "urn:li:organization:13"}
        ]
    }));
    assert_eq!(orgs.len(), 2);
    assert_eq!(orgs[0].urn, "urn:li:organization:11");
    assert_eq!(orgs[1].urn, "urn:li:organization:13");
}

#[test]
fn action_params_build_member_and_page_publish_requests() {
    let image = request_from_action_params(&json!({
        "data": {
            "text": "Fixture post",
            "image_url": "https://cdn.invalid/image.png",
            "alt": "Fixture alt",
            "organization_id": "urn:li:organization:900123"
        }
    }))
    .expect("image action");
    assert_eq!(image.destination.as_str(), "linkedin_organic");
    assert_eq!(image.media_kind, MediaKind::Image);
    assert_eq!(image.target_page.as_deref(), Some("urn:li:organization:900123"));
    assert_eq!(image.metadata.get("alt").map(String::as_str), Some("Fixture alt"));

    let member = request_from_action_params(&json!({
        "text": "Fixture member post",
        "author": "urn:li:person:member-42"
    }))
    .expect("member action");
    assert_eq!(member.target_account.as_deref(), Some("urn:li:person:member-42"));

    let mixed = request_from_action_params(&json!({
        "image_url": "https://cdn.invalid/image.png",
        "video_url": "https://cdn.invalid/video.mp4"
    }))
    .expect_err("mixed media rejected");
    assert!(matches!(mixed, crate::publishing::PublishError::InvalidRequest(_)));
}

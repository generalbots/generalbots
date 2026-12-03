//! Tests for the Stalwart OIDC provisioning helpers (issue #3105).

use super::*;

#[test]
fn test_introspection_url_strips_trailing_slashes() {
    assert_eq!(
        introspection_url("https://zitadel.example/"),
        "https://zitadel.example/oauth/v2/introspect"
    );
    assert_eq!(
        introspection_url("http://localhost:8300//"),
        "http://localhost:8300/oauth/v2/introspect"
    );
}

#[test]
fn test_directory_block_text() {
    let block = directory_block(
        "https://zitadel.example/oauth/v2/introspect",
        "test-client",
        "test-secret",
    );
    let expected = concat!(
        "[directory.\"zitadel\"]\n",
        "type = \"oidc\"\n",
        "timeout = \"15s\"\n",
        "endpoint.method = \"introspect\"\n",
        "endpoint.url = \"https://zitadel.example/oauth/v2/introspect\"\n",
        "auth.method = \"client_secret_post\"\n",
        "auth.username = \"test-client\"\n",
        "auth.secret = \"test-secret\"\n",
        "fields.email = \"email\"\n",
        "fields.username = \"preferred_username\"\n",
        "fields.full-name = \"name\"\n",
    );
    assert_eq!(block, expected);

    let escaped = directory_block("endpoint", "client", "a\"b\\c");
    assert!(escaped.contains("auth.secret = \"a\\\"b\\\\c\"\n"));
}

#[test]
fn test_merge_inserts_block_and_storage_line_without_touching_other_content() {
    let merged = merge_stalwart_config(
        "[server]\nport = 8080\n",
        "https://zitadel.example/oauth/v2/introspect",
        "test-client",
        "test-secret",
    );
    assert!(merged.contains("[server]\nport = 8080"));
    assert_eq!(merged.matches("storage.directory = \"zitadel\"").count(), 1);
    assert_eq!(merged.matches("[directory.\"zitadel\"]").count(), 1);
    assert!(merged.ends_with("fields.full-name = \"name\"\n"));
}

#[test]
fn test_merge_replaces_existing_block_and_line_idempotently() {
    let existing = concat!(
        "storage.directory = \"local\"\n",
        "[directory.\"zitadel\"]\n",
        "type = \"local\"\n",
        "auth.secret = \"stale\"\n",
        "\n",
        "[server]\n",
        "port = 8080\n",
    );
    let first = merge_stalwart_config(
        existing,
        "https://zitadel.example/oauth/v2/introspect",
        "new-client",
        "new-secret",
    );
    let second = merge_stalwart_config(
        &first,
        "https://zitadel.example/oauth/v2/introspect",
        "new-client",
        "new-secret",
    );

    assert_eq!(first, second);
    assert_eq!(first.matches("storage.directory = \"zitadel\"").count(), 1);
    assert_eq!(first.matches("[directory.\"zitadel\"]").count(), 1);
    assert_eq!(first.matches("auth.secret = \"new-secret\"").count(), 1);
    assert!(!first.contains("stale"));
    assert!(!first.contains("\"local\""));
    assert!(first.contains("[server]\nport = 8080"));
}

#[test]
fn test_merge_adds_authenticated_relay_policy_once() {
    let merged = merge_stalwart_config(
        "[server]\nport = 8080\n",
        "https://zitadel.example/oauth/v2/introspect",
        "test-client",
        "test-secret",
    );
    assert_eq!(merged.matches(RCPT_RELAY_HEADER).count(), 1);
    assert_eq!(merged.matches("authenticated-as").count(), 1);
    assert!(merged.contains(
        "relay = [{ if = \"authenticated-as\", ne = \"\", then = true }, { else = false }]"
    ));
}

#[test]
fn test_merge_points_the_storage_table_at_zitadel() {
    let existing = concat!(
        "[storage]\n",
        "data = \"rocksdb\"\n",
        "blob = \"rocksdb\"\n",
        "fts = \"rocksdb\"\n",
        "lookup = \"rocksdb\"\n",
        "directory = \"internal\"\n",
        "\n",
        "[directory.\"internal\"]\n",
        "type = \"internal\"\n",
    );
    let first = merge_stalwart_config(
        existing,
        "https://zitadel.example/oauth/v2/introspect",
        "client",
        "secret",
    );

    // The generated base file carries the dotted form inside the table; the
    // merged file must not end up with a nested `storage.storage.directory`.
    assert!(!first.contains("storage.directory"));
    assert_eq!(first.matches("directory = \"zitadel\"").count(), 1);
    assert!(!first.contains("directory = \"internal\""));
    assert!(first.contains("[store"));
    assert_eq!(
        toml::from_str::<toml::Value>(&first)
            .expect("merged config is valid TOML")
            .get("storage")
            .and_then(|storage| storage.get("directory"))
            .and_then(toml::Value::as_str),
        Some("zitadel")
    );

    let second = merge_stalwart_config(
        &first,
        "https://zitadel.example/oauth/v2/introspect",
        "client",
        "secret",
    );
    assert_eq!(first, second);
}

#[test]
fn test_merge_preserves_existing_relay_policy() {
    let existing = concat!(
        "[session.rcpt]\n",
        "relay = [{ if = \"remote-ip\", eq = \"203.0.113.30\", then = true }]\n",
        "\n",
        "[server]\n",
        "port = 8080\n",
    );
    let merged = merge_stalwart_config(
        existing,
        "https://zitadel.example/oauth/v2/introspect",
        "client",
        "secret",
    );
    assert_eq!(merged.matches(RCPT_RELAY_HEADER).count(), 1);
    assert!(merged.contains("remote-ip"));
    assert!(!merged.contains("authenticated-as"));
}

#[test]
fn test_merge_skips_relay_block_for_flat_dotted_policy() {
    let existing = "session.rcpt.relay = \"!is_empty(authenticated_as)\"\n";
    let merged = merge_stalwart_config(
        existing,
        "https://zitadel.example/oauth/v2/introspect",
        "client",
        "secret",
    );
    assert_eq!(merged.matches(RCPT_RELAY_HEADER).count(), 0);
    assert!(merged.contains("!is_empty(authenticated_as)"));
}

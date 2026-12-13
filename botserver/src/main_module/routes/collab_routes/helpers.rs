use super::*;

/// Localized API error (#2094) — `code` stays machine-readable.
pub(crate) fn err(
    locale: &botcore::i18n::Locale,
    status: StatusCode,
    key: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    warn!("collab error ({}): {key}", status.as_u16());
    (status, Json(botcore::i18n::error_body(locale, key)))
}

/// Internal failure: the cause is logged, the client gets a generic localized
/// message — no internal error strings leak to the caller.
pub(crate) fn err_db<E: std::fmt::Display>(
    locale: &botcore::i18n::Locale,
    status: StatusCode,
    error: E,
) -> (StatusCode, Json<serde_json::Value>) {
    warn!("collab internal error ({}): {error}", status.as_u16());
    (
        status,
        Json(botcore::i18n::error_body(locale, "error-db-unavailable")),
    )
}

pub(crate) fn collab_user_id(user: &AuthenticatedUser) -> String {
    if let Some(ref email) = user.email {
        let email = email.trim();
        if !email.is_empty() && email != "session-user" {
            // #3371 — the grant store keys people by address, and the same
            // mailbox may arrive with any capitalization. Store and compare
            // the canonical lowercase form so one account has one identity.
            return email.to_ascii_lowercase();
        }
    }
    if user.user_id.is_nil() {
        "default".to_string()
    } else {
        user.user_id.to_string()
    }
}

pub(crate) fn collab_user_name(user: &AuthenticatedUser) -> String {
    if let Some(ref email) = user.email {
        if !email.is_empty() && email != "session-user" {
            return email.split('@').next().unwrap_or(email).to_string();
        }
    }
    if !user.username.is_empty() {
        user.username.clone()
    } else {
        "User".to_string()
    }
}

/// Extract `@mention` tokens from a comment body. Tokens are `@` followed by
/// 2+ word characters; trailing punctuation is stripped.
pub(crate) fn extract_mentions(body: &str) -> Vec<String> {
    let mut mentions = Vec::new();
    for token in body.split_whitespace() {
        if let Some(rest) = token.strip_prefix('@') {
            let cleaned: String = rest
                .trim_end_matches(|c: char| c.is_ascii_punctuation())
                .to_string();
            if cleaned.chars().count() >= 2 {
                mentions.push(cleaned);
            }
        }
    }
    mentions
}

/// #2452 criterion 4 — the IP-aware shape is the primary INSERT; the original
/// column list is kept as a fallback so a deployment whose `collab_activity`
/// predates the migration still records the row instead of losing it.
const ACTIVITY_INSERT_WITH_IP: &str = "INSERT INTO collab_activity \
     (resource_type, resource_id, actor_id, actor_name, action, payload, ip) \
     VALUES ($1, $2, $3, $4, $5, $6, $7)";
const ACTIVITY_INSERT_WITHOUT_IP: &str = "INSERT INTO collab_activity \
     (resource_type, resource_id, actor_id, actor_name, action, payload) \
     VALUES ($1, $2, $3, $4, $5, $6)";

/// Append an audit-trail row for a resource. This is fire-and-forget from the
/// mutating handlers — an audit-log failure is logged but never fatal to the
/// primary write it trails. Existing callers keep this exact signature and
/// write `ip = NULL` through [`record_activity_with_ip`].
pub(crate) fn record_activity(
    conn: &mut PgConnection,
    actor_id: &str,
    actor_name: &str,
    resource_type: &str,
    resource_id: &str,
    action: &str,
    payload: &serde_json::Value,
) {
    record_activity_with_ip(
        conn,
        actor_id,
        actor_name,
        resource_type,
        resource_id,
        action,
        payload,
        None,
    );
}

/// IP-aware variant of [`record_activity`]. `ip` is the server-resolved peer
/// address supplied by the request layer; `None` is stored as SQL NULL and is
/// never fabricated here. A failed IP-aware insert falls back to the legacy
/// column shape so an audit row is never dropped on an older deployment.
pub(crate) fn record_activity_with_ip(
    conn: &mut PgConnection,
    actor_id: &str,
    actor_name: &str,
    resource_type: &str,
    resource_id: &str,
    action: &str,
    payload: &serde_json::Value,
    ip: Option<&str>,
) {
    let payload_json = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let result = diesel::sql_query(ACTIVITY_INSERT_WITH_IP)
        .bind::<Text, _>(resource_type)
        .bind::<Text, _>(resource_id)
        .bind::<Text, _>(actor_id)
        .bind::<Text, _>(actor_name)
        .bind::<Text, _>(action)
        .bind::<Text, _>(&payload_json)
        .bind::<Nullable<Text>, _>(ip)
        .execute(conn);
    if let Err(e) = result {
        // Non-fatal by design: an older deployment without the `ip` column
        // still keeps the audit row through the legacy INSERT below.
        warn!("collab activity IP-aware insert failed, retrying legacy shape: {e}");
    } else {
        return;
    }
    let fallback = diesel::sql_query(ACTIVITY_INSERT_WITHOUT_IP)
        .bind::<Text, _>(resource_type)
        .bind::<Text, _>(resource_id)
        .bind::<Text, _>(actor_id)
        .bind::<Text, _>(actor_name)
        .bind::<Text, _>(action)
        .bind::<Text, _>(&payload_json)
        .execute(conn);
    if let Err(e) = fallback {
        warn!("collab activity insert failed: {e}");
    }
}

/// Resolve the (resource_type, resource_id) a comment belongs to, so mutating
/// handlers can write an audit trail against the parent resource.
pub(crate) fn comment_resource(
    conn: &mut PgConnection,
    id: uuid::Uuid,
) -> Option<(String, String)> {
    #[derive(QueryableByName)]
    struct ResRow {
        #[diesel(sql_type = Text)]
        pub(crate) resource_type: String,
        #[diesel(sql_type = Text)]
        pub(crate) resource_id: String,
    }
    diesel::sql_query("SELECT resource_type, resource_id FROM collab_comments WHERE id = $1")
        .bind::<SqlUuid, _>(id)
        .load::<ResRow>(conn)
        .ok()
        .and_then(|mut rows| rows.pop())
        .map(|r| (r.resource_type, r.resource_id))
}

/// Resolve the (resource_type, resource_id) a version belongs to. Handlers
/// addressed by a bare version id use this to derive the ownership scope from
/// the stored row before returning or mutating its content (#2768).
pub(crate) fn version_resource(
    conn: &mut PgConnection,
    id: uuid::Uuid,
) -> Option<(String, String)> {
    #[derive(QueryableByName)]
    struct ResRow {
        #[diesel(sql_type = Text)]
        pub(crate) resource_type: String,
        #[diesel(sql_type = Text)]
        pub(crate) resource_id: String,
    }
    diesel::sql_query("SELECT resource_type, resource_id FROM collab_versions WHERE id = $1")
        .bind::<SqlUuid, _>(id)
        .load::<ResRow>(conn)
        .ok()
        .and_then(|mut rows| rows.pop())
        .map(|r| (r.resource_type, r.resource_id))
}

/// SHA-256 hex digest of a snapshot's content, used to dedup unchanged saves
/// and shown as an integrity fingerprint in the version list.
pub(crate) fn sha256_hex(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two-tenant fixture for the pure predicates. Each tenant owns a distinct
    /// resource; there is deliberately no cross-grant. A lookup for a resource
    /// the caller has no grant on resolves to `None`, exactly like
    /// `effective_role` does against `resource_permissions`.
    fn granted_role<'a>(
        grants: &'a [((&str, &str), &'a str)],
        tenant: &str,
        resource: &str,
    ) -> Option<&'a str> {
        grants
            .iter()
            .find(|((t, r), _)| *t == tenant && *r == resource)
            .map(|(_, role)| *role)
    }

    #[test]
    fn only_an_explicit_owner_grant_counts_as_ownership() {
        let grants = [
            (("tenant-a", "doc-a"), "owner"),
            (("tenant-b", "doc-b"), "owner"),
        ];
        assert!(is_owner_role(granted_role(&grants, "tenant-a", "doc-a")));
        assert!(is_owner_role(granted_role(&grants, "tenant-b", "doc-b")));
        // A foreign resource has no grant for the caller — never ownership.
        assert!(!is_owner_role(granted_role(&grants, "tenant-a", "doc-b")));
        assert!(!is_owner_role(granted_role(&grants, "tenant-b", "doc-a")));
        assert!(!is_owner_role(None));
        assert!(!is_owner_role(Some("editor")));
    }

    #[test]
    fn any_explicit_grant_allows_collaboration_but_foreign_resources_do_not() {
        let grants = [
            (("tenant-a", "doc-a"), "owner"),
            (("tenant-b", "doc-b"), "viewer"),
            (("tenant-b", "doc-c"), "commenter"),
            (("tenant-b", "doc-d"), "editor"),
        ];
        assert!(grants_collab_access(granted_role(
            &grants, "tenant-a", "doc-a"
        )));
        assert!(grants_collab_access(granted_role(
            &grants, "tenant-b", "doc-b"
        )));
        assert!(grants_collab_access(granted_role(
            &grants, "tenant-b", "doc-c"
        )));
        assert!(grants_collab_access(granted_role(
            &grants, "tenant-b", "doc-d"
        )));
        // Tenant B has no grant on A's document and must be denied.
        assert!(!grants_collab_access(granted_role(
            &grants, "tenant-b", "doc-a"
        )));
        assert!(!grants_collab_access(granted_role(
            &grants, "tenant-a", "doc-b"
        )));
        assert!(!grants_collab_access(None));
    }

    #[test]
    fn unknown_or_malformed_roles_are_denied() {
        assert!(!grants_collab_access(Some("")));
        assert!(!grants_collab_access(Some("administrator")));
        assert!(!grants_collab_access(Some("OWNER")));
        assert!(!is_owner_role(Some("administrator")));
    }
}

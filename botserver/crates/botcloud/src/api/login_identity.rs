//! Identity normalization for cloud login (GHSA-6rm3).
//!
//! The login request is untrusted text. The address is used for directory
//! lookups and becomes a signed claim, so it is validated once, strictly, and
//! only the normalized value is carried forward. The signed payload is built
//! from the verified subject, never from the request, and is serialized rather
//! than assembled with `format!`.

use super::*;

#[path = "login_workspace.rs"]
mod login_workspace;
pub(crate) use login_workspace::{landing_url_for_signup, workspace_url_for_branch};

/// Accepts a strict ASCII e-mail address and returns the normalized form.
///
/// The previous check was `contains('@')`, which let an address carrying `"`,
/// `\`, `{` or `}` reach both the directory lookup and the JWT payload. The
/// allowlist below keeps every character that can terminate a JSON string or
/// add a JSON member out of every later stage.
pub(crate) fn normalize_login_email(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() < 3 || trimmed.len() > 254 || !trimmed.is_ascii() {
        return None;
    }
    let (local, domain) = trimmed.split_once('@')?;
    if local.is_empty() || local.len() > 64 || domain.is_empty() || domain.contains('@') {
        return None;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
        return None;
    }
    let local_ok = local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'));
    let domain_ok = domain
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    if !local_ok || !domain_ok {
        return None;
    }
    Some(trimmed.to_string())
}

/// Canonical e-mail for an already verified subject.
///
/// The subject may be a Zitadel user id (not a UUID), in which case there is no
/// users row to read and the caller falls back to the normalized login address.
pub(crate) fn canonical_email_for_subject(
    conn: &mut diesel::PgConnection,
    subject: &str,
) -> Option<String> {
    let id = Uuid::parse_str(subject).ok()?;
    #[derive(diesel::QueryableByName)]
    struct EmailRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        email: String,
    }
    diesel::sql_query("SELECT email FROM users WHERE id = $1 AND is_active = true LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(id)
        .get_result::<EmailRow>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.email)
}

/// Resolve a stable subject when the directory verified the password but did
/// not expose the user id via session factors.
///
/// A full-address verification may map onto the users row keyed by that
/// address. A bare-username verification does NOT: the typed address is
/// unproven and could select someone else's row, so that account gets its own
/// local identity (`{username}@login.local`) instead (#GHSA-6rm3).
pub(crate) fn resolve_subject_without_directory_id(
    conn: &mut diesel::PgConnection,
    login_email: &str,
    full_email_verified: bool,
) -> Option<String> {
    let (lookup_email, subject_seed) = if full_email_verified {
        (login_email.to_string(), format!("zitadel:{login_email}"))
    } else {
        let username = login_email
            .split('@')
            .next()
            .unwrap_or("user")
            .to_string();
        (
            format!("{username}@login.local"),
            format!("zitadel:login:{username}"),
        )
    };
    // Derive a stable subject so JWT subs and the UUIDs used by
    // RBAC/org membership stay constant across logins.
    #[derive(QueryableByName)]
    struct StableUserRow {
        // QueryableByName resolves columns by field name — the SQL alias
        // MUST match this field (a mismatch fails at runtime, silently,
        // and the login 401s with no log).
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        user_id: Uuid,
    }
    match diesel::sql_query(
        "SELECT id AS user_id FROM users WHERE email = $1 AND is_active = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(lookup_email.as_str())
    .get_result::<StableUserRow>(conn)
    .optional()
    {
        Ok(Some(row)) => Some(row.user_id.to_string()),
        _ => {
            // Password just verified but no users row exists: this is a
            // legacy hollow account (created before signup provisioned
            // users rows — #1365). Provision one now, keyed by the
            // deterministic subject seed, so future logins resolve the
            // same subject.
            let derived =
                Uuid::new_v5(&Uuid::NAMESPACE_DNS, subject_seed.as_bytes());
            let username = lookup_email
                .split('@')
                .next()
                .unwrap_or(&lookup_email)
                .to_string();
            match diesel::sql_query(
                "INSERT INTO users (id, username, email, password_hash, created_at, updated_at, is_active) \
                 VALUES ($1, $2, $3, '', NOW(), NOW(), true) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<diesel::sql_types::Uuid, _>(derived)
            .bind::<diesel::sql_types::Text, _>(username)
            .bind::<diesel::sql_types::Text, _>(lookup_email.as_str())
            .execute(conn)
            {
                Ok(_) => {
                    tracing::info!(
                        "Provisioned users row {derived} for verified legacy login {lookup_email}"
                    );
                    Some(derived.to_string())
                }
                Err(e) => {
                    tracing::warn!(
                        "users row provisioning failed for {lookup_email}: {e}"
                    );
                    None
                }
            }
        }
    }
}

/// First active branch of the caller's verified org membership.
///
/// Used instead of the address-keyed lookup so tenant scope follows the
/// authenticated subject. A numeric Zitadel id (not a UUID) has no users row to
/// resolve here and returns `None`.
pub(crate) fn branch_for_subject(
    conn: &mut diesel::PgConnection,
    subject: &str,
) -> Option<Uuid> {
    let user_id = Uuid::parse_str(subject).ok()?;
    #[derive(diesel::QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT b.id FROM user_organizations uo \
           JOIN branches b ON b.org_id = uo.org_id \
          WHERE uo.user_id = $1 AND b.is_active = true \
          ORDER BY uo.is_default DESC, b.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<BranchRow>(conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.id)
}

/// Workspace bucket claim (`{branch_slug}.gborg`) for a resolved branch.
pub(crate) fn branch_bucket_claim(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Option<String> {
    #[derive(diesel::QueryableByName)]
    struct SlugRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        slug: String,
    }
    diesel::sql_query("SELECT slug FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<SlugRow>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| format!("{}.gborg", row.slug))
}

#[cfg(test)]
mod tests {
    use super::normalize_login_email;

    #[test]
    fn rejects_json_members_in_the_address() {
        let injection = concat!(
            "attacker@ignored\",\"email\":\"victim@example.com\",",
            "\"sub\":\"victim-id\",\"pad\":\"x@y"
        );
        assert!(normalize_login_email(injection).is_none());
    }

    #[test]
    fn rejects_control_and_markup_characters() {
        assert!(normalize_login_email("a<b@example.com").is_none());
        assert!(normalize_login_email("a\"b@example.com").is_none());
        assert!(normalize_login_email("a\\b@example.com").is_none());
        assert!(normalize_login_email("a\nb@example.com").is_none());
        assert!(normalize_login_email("a@exa mple.com").is_none());
    }

    #[test]
    fn accepts_and_preserves_a_normal_address() {
        assert_eq!(
            normalize_login_email("  user.name+tag@example.com "),
            Some("user.name+tag@example.com".to_string())
        );
    }

    #[test]
    fn rejects_malformed_addresses() {
        assert!(normalize_login_email("no-at-sign").is_none());
        assert!(normalize_login_email("@example.com").is_none());
        assert!(normalize_login_email("user@localhost").is_none());
        assert!(normalize_login_email("user@.example.com").is_none());
        assert!(normalize_login_email("two@at@example.com").is_none());
    }
}

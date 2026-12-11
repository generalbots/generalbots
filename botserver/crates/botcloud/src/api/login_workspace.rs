//! Workspace landing URL for a successful cloud login.
//!
//! A login at `login.generalbots.org` must land the user in their own suite
//! workspace (`https://{branch}.generalbots.org/suite/desktop.html`), not in
//! the cloud dashboard. The host is derived from the caller's verified
//! `branch_scope` only: an explicit `bot_domains` mapping under the platform
//! domain is preferred, and the branch's workspace bucket (`{slug}.gborg`)
//! supplies the platform subdomain when no such mapping exists. Nothing from
//! the request body or headers can influence the result.

use diesel::prelude::*;
use diesel::QueryableByName;
use uuid::Uuid;

use super::branch_bucket_claim;

/// Validates a `bot_domains` value as a public platform host.
///
/// Accepts a bare DNS name under `.{platform}` (never a URL, port or path) and
/// returns it normalized to lower case without the root dot.
fn workspace_domain(raw: &str, platform: &str) -> Option<String> {
    let domain = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty()
        || domain.len() > 253
        || domain.contains('/')
        || domain.contains(':')
        || domain.contains('@')
    {
        return None;
    }
    if !domain.ends_with(&format!(".{platform}")) {
        return None;
    }
    let labels_ok = domain.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
            && label.chars().last().is_some_and(|c| c.is_ascii_alphanumeric())
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    labels_ok.then_some(domain)
}

/// Derives `{prefix}.{platform}` from a workspace bucket claim (`x.gborg`).
///
/// The bucket comes from `branches.slug` (verified branch), so the prefix is
/// already a single label; it is still validated to refuse anything a future
/// schema change might smuggle in (dots, schemes, ports).
fn workspace_host(bucket: &str, platform: &str) -> Option<String> {
    let prefix = bucket.trim().strip_suffix(".gborg")?;
    let label_ok = !prefix.is_empty()
        && prefix.len() <= 63
        && prefix.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !prefix.starts_with('-')
        && !prefix.ends_with('-');
    label_ok.then(|| format!("{}.{platform}", prefix.to_ascii_lowercase()))
}

/// Shortest `*.generalbots.org` mapping owned by the branch, if any.
fn mapped_workspace_domain(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    platform: &str,
) -> Option<String> {
    #[derive(QueryableByName)]
    struct DomainRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        domain: String,
    }
    let pattern = format!("%.{platform}");
    diesel::sql_query(
        "SELECT domain FROM bot_domains WHERE branch_id = $1 AND domain LIKE $2 \
         ORDER BY length(domain) LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(pattern)
    .get_result::<DomainRow>(conn)
    .optional()
    .ok()
    .flatten()
    .and_then(|row| workspace_domain(&row.domain, platform))
}

/// Picks the workspace URL from the branch's mapped domains and bucket claim.
///
/// A platform-domain mapping wins; the shortest is chosen so a
/// `{branch}.generalbots.org` entry beats any longer alias. Without one, the
/// bucket claim supplies the platform subdomain. `.com.br` custom domains never
/// become the landing host — the cookie that authenticates them is scoped to
/// the platform domain only.
fn workspace_url_from<'a>(
    domains: impl IntoIterator<Item = &'a str>,
    bucket: Option<&str>,
    platform: &str,
) -> Option<String> {
    let mapped = domains
        .into_iter()
        .filter_map(|raw| workspace_domain(raw, platform))
        .min_by_key(|domain| domain.len());
    if let Some(domain) = mapped {
        return Some(format!("https://{domain}"));
    }
    bucket
        .and_then(|value| workspace_host(value, platform))
        .map(|host| format!("https://{host}"))
}

/// Absolute workspace URL (`https://host`, no trailing slash) for a branch.
///
/// Returns `None` when the branch has neither a platform-domain mapping nor a
/// workspace bucket: callers then keep their previous default destination.
pub(crate) fn workspace_url_for_branch(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Option<String> {
    let platform = crate::domains::platform_domain();
    let mapped = mapped_workspace_domain(conn, branch, &platform);
    let bucket = branch_bucket_claim(conn, branch);
    workspace_url_from(
        mapped.iter().map(String::as_str),
        bucket.as_deref(),
        &platform,
    )
}

#[cfg(test)]
mod tests {
    use super::{workspace_domain, workspace_host, workspace_url_from};

    const PLATFORM: &str = "generalbots.org";

    #[test]
    fn platform_host_wins_when_both_domains_exist() {
        assert_eq!(
            workspace_url_from(
                ["pragmatismo.com.br", "chat.pragmatismo.com.br", "pragmatismo.generalbots.org"],
                Some("pragmatismo.gborg"),
                PLATFORM,
            )
            .as_deref(),
            Some("https://pragmatismo.generalbots.org")
        );
    }

    #[test]
    fn com_br_only_branch_falls_back_to_the_bucket_host() {
        // chat.pragmatismo.com.br is the branch's public domain, but the SSO
        // cookie does not reach it: landing must be the workspace host.
        assert_eq!(
            workspace_url_from(
                ["chat.pragmatismo.com.br", "pragmatismo.com.br"],
                Some("pragmatismo.gborg"),
                PLATFORM,
            )
            .as_deref(),
            Some("https://pragmatismo.generalbots.org")
        );
    }

    #[test]
    fn no_mapping_and_no_bucket_has_no_workspace_url() {
        assert_eq!(workspace_url_from(["pragmatismo.com.br"], None, PLATFORM), None);
        assert_eq!(workspace_url_from([], None, PLATFORM), None);
    }

    #[test]
    fn platform_mapping_is_kept_and_normalized() {
        assert_eq!(
            workspace_domain("Pragmatismo.GeneralBots.org.", PLATFORM).as_deref(),
            Some("pragmatismo.generalbots.org")
        );
    }

    #[test]
    fn foreign_and_decorated_domains_are_rejected() {
        for raw in [
            "pragmatismo.com.br",
            "evilgeneralbots.org",
            "generalbots.org.evil.example",
            "https://pragmatismo.generalbots.org",
            "pragmatismo.generalbots.org:8443",
            "pragmatismo.generalbots.org/suite",
            "",
        ] {
            assert_eq!(workspace_domain(raw, PLATFORM), None, "raw: {raw}");
        }
    }

    #[test]
    fn bucket_claim_derives_the_platform_subdomain() {
        assert_eq!(
            workspace_host("pragmatismo.gborg", PLATFORM).as_deref(),
            Some("pragmatismo.generalbots.org")
        );
    }

    #[test]
    fn bucket_without_the_workspace_suffix_has_no_host() {
        for bucket in ["pragmatismo.gbai", "pragmatismo", ".gborg", "a.b.gborg"] {
            assert_eq!(workspace_host(bucket, PLATFORM), None, "bucket: {bucket}");
        }
    }
}

//! `domains::ownership` — platform-subdomain ownership (GHSA-79rf-pwwm-hg8j).
//!
//! A host on the platform wildcard (`{label}.{published_domain()}`) is
//! platform-managed: DNS verification is skipped (#1268) because the zone is
//! ours, so ownership has to be derived from the candidate project's own rows.
//! `vibe_projects.name` cannot be that proof — the caller chooses it and the
//! unique index is only `(branch_id, name)`, so two branches may legally hold
//! the same name and a name equality check lets one branch claim another
//! branch's host.
//!
//! A project therefore owns a label only when it is:
//!
//! * the project's branch-tagged site slug (`site_slug(name, branch_id)`,
//!   production or `-test` twin) — unique across branches by construction
//!   (#2648); or
//! * for `bot` projects, a `bots` row in the project's org/branch matching the
//!   project's bot slug (`{bot}` / `{bot}-test`) — `bots.slug` is globally
//!   unique and the row is adopted/created by the platform, never by the
//!   caller.
//!
//! A bare name match survives only as a legacy fallback for `bot` projects
//! that have no `bots` row yet, and only while no other branch owns a project
//! with that name.

use super::*;

/// Single labels reserved for platform services. A project can never own them,
/// even if a bot slug or project slug happens to normalize to one.
pub(crate) const RESERVED_PLATFORM_LABELS: &[&str] = &[
    "www", "auth", "login", "api", "admin", "app", "cloud", "cdn", "mail", "smtp", "imap",
    "webmail", "status", "support", "docs", "proxy", "dns",
];

/// Everything the ownership decision depends on, resolved from the database.
pub(crate) struct PlatformLabelFacts<'a> {
    /// Candidate single label (domain validation already lowercases it).
    pub(crate) label: &'a str,
    pub(crate) project_type: &'a str,
    /// `site_slug(project.name, project.branch_id)`.
    pub(crate) project_slug: &'a str,
    /// `bootstrap::bot_slug(project.name)`.
    pub(crate) bot_slug: &'a str,
    /// Lowercased `name`/`slug` of the project's own `bots` rows.
    pub(crate) owned_bot_labels: &'a [String],
    /// `false` when another branch owns a project with the same name.
    pub(crate) name_unique_across_branches: bool,
}

/// Pure ownership predicate — no I/O, unit-testable.
pub(crate) fn platform_label_is_owned(facts: &PlatformLabelFacts<'_>) -> bool {
    let label = facts.label.to_ascii_lowercase();
    if !facts.project_slug.is_empty() {
        let slug = facts.project_slug.to_ascii_lowercase();
        if label == slug || label == format!("{slug}-test") {
            return true;
        }
    }
    if !facts.project_type.eq_ignore_ascii_case("bot") {
        return false;
    }
    if facts
        .owned_bot_labels
        .iter()
        .any(|owned| label == owned.to_ascii_lowercase())
    {
        return true;
    }
    // Legacy fallback: the project has no bots row yet, so a name-only match is
    // allowed only while the caller-chosen name is unambiguous across branches.
    if !facts.name_unique_across_branches || facts.bot_slug.is_empty() {
        return false;
    }
    let bot = facts.bot_slug.to_ascii_lowercase();
    label == bot || label == format!("{bot}-test")
}

impl ProjectDomains {
    /// GHSA-79rf-pwwm-hg8j — rejects a platform label the candidate project
    /// does not own. Called from both `bind` (new/updated binding) and
    /// `verify_dns` (pre-existing binding row) so neither path can grant a
    /// host to a project that only guessed the name.
    pub(crate) fn require_owned_platform_label(
        &self,
        project: &ProjectRow,
        label: &str,
    ) -> Result<(), String> {
        if label.is_empty() || label.contains('.') {
            return Err("platform subdomain must have exactly one label".to_string());
        }
        let lower = label.to_ascii_lowercase();
        if RESERVED_PLATFORM_LABELS.contains(&lower.as_str()) {
            return Err(format!("'{label}' is a reserved platform label"));
        }
        let project_slug = crate::proxy_sites::site_slug(&project.name, project.branch_id);
        let bot_slug = crate::bootstrap::bot_slug(&project.name);
        let mut conn = self.conn()?;
        let owned_bot_labels = Self::owned_bot_labels(&mut conn, project, &bot_slug)?;
        let name_unique_across_branches = match diesel::sql_query(
            "SELECT COUNT(DISTINCT branch_id) AS n FROM vibe_projects WHERE lower(name) = lower($1)",
        )
        .bind::<diesel::sql_types::Text, _>(&project.name)
        .get_result::<BranchCount>(&mut conn)
        {
            Ok(count) => count.n <= 1,
            Err(e) => {
                log::warn!(
                    "platform label ownership: project-name uniqueness for '{}' unavailable: {e}",
                    project.name
                );
                false
            }
        };
        let facts = PlatformLabelFacts {
            label: &lower,
            project_type: &project.project_type,
            project_slug: &project_slug,
            bot_slug: &bot_slug,
            owned_bot_labels: &owned_bot_labels,
            name_unique_across_branches,
        };
        if platform_label_is_owned(&facts) {
            Ok(())
        } else {
            Err(format!(
                "platform subdomain '{label}' is not owned by project '{}'",
                project.name
            ))
        }
    }

    /// Lowercased `name`/`slug` of the `bots` rows this project owns: the PROD
    /// `{bot}` and TEST `{bot}-test` pair created/adopted for its branch.
    fn owned_bot_labels(
        conn: &mut diesel::PgConnection,
        project: &ProjectRow,
        bot_slug: &str,
    ) -> Result<Vec<String>, String> {
        if bot_slug.is_empty() {
            return Ok(Vec::new());
        }
        let rows = diesel::sql_query(
            "SELECT name, slug FROM bots \
             WHERE org_id = $1 AND branch_id = $2 \
               AND (lower(slug) = lower($3) OR lower(name) = lower($3) \
                    OR lower(slug) = lower($3) || '-test' \
                    OR lower(name) = lower($3) || '-test')",
        )
        .bind::<diesel::sql_types::Uuid, _>(project.org_id)
        .bind::<diesel::sql_types::Uuid, _>(project.branch_id)
        .bind::<diesel::sql_types::Text, _>(bot_slug)
        .load::<BotLabelRow>(conn)
        .map_err(|e| format!("platform label ownership lookup: {e}"))?;
        let mut labels = Vec::with_capacity(rows.len() * 2);
        for row in rows {
            labels.push(row.name.to_ascii_lowercase());
            labels.push(row.slug.to_ascii_lowercase());
        }
        Ok(labels)
    }
}

#[derive(diesel::QueryableByName)]
struct BotLabelRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
}

#[derive(diesel::QueryableByName)]
struct BranchCount {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    n: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(
        label: &'a str,
        project_type: &'a str,
        project_slug: &'a str,
        bot_slug: &'a str,
        owned_bot_labels: &'a [String],
        name_unique_across_branches: bool,
    ) -> PlatformLabelFacts<'a> {
        PlatformLabelFacts {
            label,
            project_type,
            project_slug,
            bot_slug,
            owned_bot_labels,
            name_unique_across_branches,
        }
    }

    #[test]
    fn app_project_owns_its_branch_tagged_slug_only() {
        let none: [String; 0] = [];
        let owned = facts(
            "shop-1a2b3c4d",
            "apps",
            "shop-1a2b3c4d",
            "shop",
            &none,
            true,
        );
        assert!(platform_label_is_owned(&owned));
        let test = facts(
            "shop-1a2b3c4d-test",
            "apps",
            "shop-1a2b3c4d",
            "shop",
            &none,
            true,
        );
        assert!(platform_label_is_owned(&test));
        let bare_name = facts("shop", "apps", "shop-1a2b3c4d", "shop", &none, true);
        assert!(!platform_label_is_owned(&bare_name));
    }

    #[test]
    fn app_project_cannot_take_another_branchs_slug() {
        let none: [String; 0] = [];
        // Same caller-chosen name, different branch tag.
        let other = facts(
            "shop-ffffffff",
            "website",
            "shop-1a2b3c4d",
            "shop",
            &none,
            true,
        );
        assert!(!platform_label_is_owned(&other));
    }

    #[test]
    fn bot_project_owns_its_bots_rows_even_when_name_is_shared() {
        let labels = vec!["victim".to_string(), "victim-test".to_string()];
        let prod = facts("victim", "bot", "victim-1a2b3c4d", "victim", &labels, false);
        assert!(platform_label_is_owned(&prod));
        let test = facts(
            "victim-test",
            "bot",
            "victim-1a2b3c4d",
            "victim",
            &labels,
            false,
        );
        assert!(platform_label_is_owned(&test));
    }

    #[test]
    fn bot_project_name_only_match_requires_cross_branch_uniqueness() {
        let none: [String; 0] = [];
        let not_unique = facts("victim", "bot", "victim-1a2b3c4d", "victim", &none, false);
        assert!(!platform_label_is_owned(&not_unique));
        let unique = facts("victim", "bot", "victim-1a2b3c4d", "victim", &none, true);
        assert!(platform_label_is_owned(&unique));
    }

    #[test]
    fn bot_project_cannot_take_another_bot_in_its_branch() {
        let labels = vec!["sales".to_string()];
        let hijack = facts("sales", "bot", "crm-1a2b3c4d", "crm", &labels, false);
        assert!(!platform_label_is_owned(&hijack));
    }

    #[test]
    fn empty_bot_slug_never_matches() {
        let none: [String; 0] = [];
        let facts = facts("-test", "bot", "app-1a2b3c4d", "", &none, true);
        assert!(!platform_label_is_owned(&facts));
    }
}

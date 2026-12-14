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
//! A project therefore owns a label only when it is one of:
//!
//! * the project's branch-tagged site slug (`site_slug(name, branch_id)`,
//!   production or `-test` twin) — unique across branches by construction
//!   (#2648); or
//! * the project's own untagged slug (`VmLifecycle::alm_repo(name)`) while no
//!   other branch owns a project with that name and no other tenant's bot
//!   already holds it; or
//! * for `bot` projects, a `bots` row in the project's org/branch matching the
//!   project's bot slug (`{bot}` / `{bot}-test`) — `bots.slug` is globally
//!   unique and the row is created/adopted by the platform, never by the
//!   caller.
//!
//! All three are exclusivity-checked: a label that another branch's bot or
//! branch-tagged site slug already owns is refused even when the candidate
//! project could derive it from its own name.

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
    /// `site_slug(project.name, project.branch_id)` — branch-tagged.
    pub(crate) project_slug: &'a str,
    /// `VmLifecycle::alm_repo(project.name)` — the project's own (untagged)
    /// slug.
    pub(crate) project_base_slug: &'a str,
    /// `bootstrap::bot_slug(project.name)`.
    pub(crate) bot_slug: &'a str,
    /// Lowercased `name`/`slug` of the project's own `bots` rows.
    pub(crate) owned_bot_labels: &'a [String],
    /// `true` when another branch's project owns this label as its branch-tagged
    /// site slug, so an untagged or bot claim would shadow that host.
    pub(crate) foreign_site_slug_owns_label: bool,
    /// `false` when another branch owns a project with the same name.
    pub(crate) name_unique_across_branches: bool,
    /// `true` when a project in another branch is literally named the label, so
    /// an untagged claim on that label would shadow its host.
    pub(crate) foreign_project_named_label: bool,
    /// `true` when a `bots` row outside the project's org/branch already uses
    /// this label as its slug (`bots.slug` is globally unique).
    pub(crate) foreign_bot_owns_label: bool,
}

/// Pure ownership predicate — no I/O, unit-testable.
pub(crate) fn platform_label_is_owned(facts: &PlatformLabelFacts<'_>) -> bool {
    let label = facts.label.to_ascii_lowercase();
    // Branch-tagged site slug: exclusive across branches by construction.
    if !facts.project_slug.is_empty() {
        let slug = facts.project_slug.to_ascii_lowercase();
        if label == slug || label == format!("{slug}-test") {
            return true;
        }
    }
    // Another tenant's host already owns this label; it is not ours.
    if facts.foreign_site_slug_owns_label || facts.foreign_bot_owns_label {
        return false;
    }
    let is_bot = facts.project_type.eq_ignore_ascii_case("bot");
    // The label must still derive from the project's own bot slug; an owned row
    // for any other bot never authorizes this project.
    let bot = facts.bot_slug.to_ascii_lowercase();
    let bot_label = is_bot && !bot.is_empty() && (label == bot || label == format!("{bot}-test"));
    // A `bots` row the platform created for this exact project is proof of
    // ownership even when the caller-chosen project name is shared elsewhere.
    if bot_label
        && facts
            .owned_bot_labels
            .iter()
            .any(|owned| label == owned.to_ascii_lowercase())
    {
        return true;
    }
    // Untagged slugs derive from the caller-chosen name, so they are accepted
    // only while that name is unambiguous across branches.
    if !facts.name_unique_across_branches || facts.foreign_project_named_label {
        return false;
    }
    if bot_label {
        // Legacy fallback: no bots row yet, but the name is unambiguous.
        return true;
    }
    if is_bot || facts.project_base_slug.is_empty() {
        return false;
    }
    let base = facts.project_base_slug.to_ascii_lowercase();
    label == base || label == format!("{base}-test")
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
        // Fast path: the branch-tagged site slug is owned by construction, so
        // no ownership lookups are needed.
        let tagged = project_slug.to_ascii_lowercase();
        if lower == tagged || lower == format!("{tagged}-test") {
            return Ok(());
        }
        let project_base_slug = VmLifecycle::alm_repo(&project.name);
        let bot_slug = crate::bootstrap::bot_slug(&project.name);
        let mut conn = self.conn()?;
        let owned_bot_labels = Self::owned_bot_labels(&mut conn, project, &bot_slug)?;
        let foreign_bot_owns_label = Self::foreign_bot_owns_label(&mut conn, project, &lower)?;
        let foreign_site_slug_owns_label =
            Self::foreign_site_slug_owns_label(&mut conn, project, &lower)?;
        let foreign_project_named_label =
            Self::foreign_project_named_label(&mut conn, project, &lower)?;
        let name_unique_across_branches = match count_rows(
            &mut conn,
            "SELECT COUNT(DISTINCT branch_id) AS n FROM vibe_projects WHERE lower(name) = lower($1)",
            &project.name,
        ) {
            Ok(n) => n <= 1,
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
            project_base_slug: &project_base_slug,
            bot_slug: &bot_slug,
            owned_bot_labels: &owned_bot_labels,
            name_unique_across_branches,
            foreign_site_slug_owns_label,
            foreign_project_named_label,
            foreign_bot_owns_label,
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
                    OR lower(slug) = (lower($3) || '-test') \
                    OR lower(name) = (lower($3) || '-test'))",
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

    /// `true` when a bot in another org/branch already holds this host slug.
    fn foreign_bot_owns_label(
        conn: &mut diesel::PgConnection,
        project: &ProjectRow,
        label: &str,
    ) -> Result<bool, String> {
        let n = diesel::sql_query(
            "SELECT COUNT(*) AS n FROM bots \
             WHERE lower(slug) = lower($1) AND NOT (org_id = $2 AND branch_id = $3)",
        )
        .bind::<diesel::sql_types::Text, _>(label)
        .bind::<diesel::sql_types::Uuid, _>(project.org_id)
        .bind::<diesel::sql_types::Uuid, _>(project.branch_id)
        .get_result::<CountRow>(conn)
        .map(|row| row.n)
        .map_err(|e| format!("platform label conflict lookup: {e}"))?;
        Ok(n > 0)
    }

    /// `true` when another branch holds a project literally named the label.
    fn foreign_project_named_label(
        conn: &mut diesel::PgConnection,
        project: &ProjectRow,
        label: &str,
    ) -> Result<bool, String> {
        let n = diesel::sql_query(
            "SELECT COUNT(*) AS n FROM vibe_projects \
             WHERE lower(name) = lower($1) AND branch_id <> $2",
        )
        .bind::<diesel::sql_types::Text, _>(label)
        .bind::<diesel::sql_types::Uuid, _>(project.branch_id)
        .get_result::<CountRow>(conn)
        .map(|row| row.n)
        .map_err(|e| format!("platform label conflict lookup: {e}"))?;
        Ok(n > 0)
    }

    /// `true` when another branch's project owns this label as its branch-tagged
    /// site slug (`{slug}-{8 hex tag}`), so a bot or untagged claim must not
    /// shadow that host.
    fn foreign_site_slug_owns_label(
        conn: &mut diesel::PgConnection,
        project: &ProjectRow,
        label: &str,
    ) -> Result<bool, String> {
        let tag = match label.rsplit_once('-') {
            Some((_, tag)) if tag.len() == 8 && tag.chars().all(|c| c.is_ascii_hexdigit()) => tag,
            _ => return Ok(false),
        };
        let rows = diesel::sql_query(
            "SELECT name, branch_id FROM vibe_projects \
             WHERE branch_id <> $1 \
               AND substr(replace(branch_id::text, '-', ''), 1, 8) = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(project.branch_id)
        .bind::<diesel::sql_types::Text, _>(tag)
        .load::<ProjectBranchRow>(conn)
        .map_err(|e| format!("platform site-slug conflict lookup: {e}"))?;
        Ok(rows.iter().any(|row| {
            crate::proxy_sites::site_slug(&row.name, row.branch_id).eq_ignore_ascii_case(label)
        }))
    }
}

/// Single-column `COUNT(...)` helper (PostgreSQL returns `BIGINT`).
fn count_rows(conn: &mut diesel::PgConnection, sql: &str, text: &str) -> Result<i64, String> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Text, _>(text)
        .get_result::<CountRow>(conn)
        .map(|row| row.n)
        .map_err(|e| format!("count query: {e}"))
}

#[derive(diesel::QueryableByName)]
struct BotLabelRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    slug: String,
}

#[derive(diesel::QueryableByName)]
struct ProjectBranchRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    n: i64,
}

//! Role vocabulary shared by the ISO competence and handover checks.
//!
//! The names here are the system roles that migration `6.0.4-01-core` seeds in
//! `rbac_roles`. Competence requirements must be keyed by the role a user
//! really holds, so a custom role is never silently treated as `standard_user`
//! and an administrator is never matched by a substring such as "admin".

use botsecurity_auth::rbac_middleware::is_admin_group_name;
use std::collections::HashSet;

/// Every role seeded by `botserver/migrations/6.0.4-01-core/up.sql`.
pub const SEEDED_ROLES: &[&str] = &[
    "global_admin",
    "billing_admin",
    "compliance_admin",
    "security_admin",
    "user_admin",
    "groups_admin",
    "helpdesk_admin",
    "password_admin",
    "exchange_admin",
    "sharepoint_admin",
    "teams_admin",
    "knowledge_admin",
    "reports_reader",
    "power_user",
    "standard_user",
    "guest_user",
    "viewer",
];

/// Seeded roles that can change security settings or other people's access.
pub const PRIVILEGED_ROLES: &[&str] = &[
    "global_admin",
    "billing_admin",
    "compliance_admin",
    "security_admin",
    "user_admin",
    "groups_admin",
    "helpdesk_admin",
    "password_admin",
    "exchange_admin",
    "sharepoint_admin",
    "teams_admin",
    "power_user",
];

/// Lowercase, trim and fold spaces/hyphens so `Global Admin` and
/// `global-admin` resolve to the stored `global_admin` role.
pub fn normalize_role(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|character| match character {
            ' ' | '-' => '_',
            other => other,
        })
        .collect()
}

/// The roles that exist for one server, loaded from `rbac_roles`.
///
/// A `RoleRegistry` is built from the database when the request is served, so a
/// deployment that added a custom role can still hand that role over. The
/// seeded constructor exists for tests and for the no-database paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoleRegistry {
    names: HashSet<String>,
}

impl RoleRegistry {
    pub fn seeded() -> Self {
        Self::from_names(SEEDED_ROLES.iter().copied())
    }

    pub fn from_names<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let names = names
            .into_iter()
            .map(|name| normalize_role(name.as_ref()))
            .filter(|name| !name.is_empty())
            .collect();
        Self { names }
    }

    /// Whether `role` is an active role of this server.
    pub fn contains(&self, role: &str) -> bool {
        self.names.contains(&normalize_role(role))
    }

    /// A privileged role can grant access or change security configuration.
    ///
    /// The seeded administrator roles are matched exactly; the broader
    /// `is_admin_group_name` check also covers directory groups such as
    /// `Admin`/`SuperAdmin` that the authentication layer treats as admin.
    pub fn is_privileged(&self, role: &str) -> bool {
        let normalized = normalize_role(role);
        PRIVILEGED_ROLES.contains(&normalized.as_str()) || is_admin_group_name(&normalized)
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.names.iter().cloned().collect();
        names.sort();
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_variants_resolve_to_the_stored_role() {
        assert_eq!(normalize_role(" Global-Admin "), "global_admin");
        assert_eq!(normalize_role("STANDARD USER"), "standard_user");
    }

    #[test]
    fn only_seeded_and_directory_admin_names_are_privileged() {
        let registry = RoleRegistry::seeded();
        assert!(registry.is_privileged("security_admin"));
        assert!(registry.is_privileged("Admin"));
        assert!(!registry.is_privileged("standard_user"));
        assert!(!registry.is_privileged("notadmin"));
        assert!(!registry.is_privileged("admins-in-training"));
    }

    #[test]
    fn custom_roles_are_known_when_loaded_from_the_database() {
        let registry = RoleRegistry::from_names(["custom_reviewer", "standard_user"]);
        assert!(registry.contains("Custom Reviewer"));
        assert!(!registry.contains("global_admin"));
        assert!(!registry.is_privileged("custom_reviewer"));
    }
}

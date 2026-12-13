//! #3154 — a configurable map from directory (Zitadel) groups to GB roles.
//!
//! Before this module the only group→role rule was a hardcoded list of
//! administrator group *names* duplicated in `auth_routes/login/resolve_role.rs`
//! and `group_authz.rs`. An operator running Zitadel could not express "the
//! `gb-platform-admins` group is our Admin role" without renaming the group in
//! the identity provider, and there was no way to see or test the mapping.
//!
//! The rule this module implements is deliberately narrow:
//!
//! * a group is mapped by **exact, case-insensitive name**;
//! * an **unmapped group grants nothing** — it is never guessed from a
//!   substring, an "admin" in the middle of the name, or the group's id;
//! * `Admin` is granted **only** by an entry whose target is `admin`;
//! * the built-in administrator names stay mapped to `Admin` by default, so
//!   existing installations keep working while the map becomes explicit.
//!
//! The map is a **code table** ([`BUILTIN_ADMIN_GROUPS`]) that an operator can
//! widen with rows in the settings store. It is never read from the environment:
//! the environment is not a settings store (#3241/#3247). The store side —
//! `bot_configuration` keys and the deployment anchor bot — lives in
//! [`crate::rbac_settings`].

use std::collections::BTreeMap;

/// The GB session role a mapped directory group may grant.
///
/// Only the two values the suite session understands are representable: the
/// RBAC matrix treats every non-admin role identically, so a broader enum would
/// promise differences the server does not implement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GbRole {
    Admin,
    User,
}

impl GbRole {
    /// The role string minted into the session (`SessionUserData.roles`).
    pub fn session_role(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::User => "user",
        }
    }

    /// The `rbac_roles.name` row this role maps onto (seeded by
    /// `6.0.4-01-core`).
    pub fn rbac_role_name(self) -> &'static str {
        match self {
            Self::Admin => "global_admin",
            Self::User => "standard_user",
        }
    }

    /// Parses a configured target. Unknown targets are rejected — a typo must
    /// never silently degrade into "no role" or, worse, "admin".
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "admin" | "administrator" | "superadmin" | "super_admin" => Some(Self::Admin),
            "user" | "member" | "standard_user" | "standard-user" => Some(Self::User),
            _ => None,
        }
    }
}

/// Administrator group names that keep their historical meaning. They are the
/// **code default**: grouped as an explicit table instead of a scattered name
/// heuristic, and an operator can add more groups through the settings store.
pub const BUILTIN_ADMIN_GROUPS: &[&str] = &[
    "admin",
    "administrator",
    "superadmin",
    "super_admin",
    "super-admin",
    "super",
];

/// What a set of directory groups resolves to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResolvedRoles {
    pub admin: bool,
    pub user: bool,
}

impl ResolvedRoles {
    /// Roles in the order the session expects them (admin first).
    pub fn to_session_roles(self) -> Vec<String> {
        match (self.admin, self.user) {
            (true, _) => vec![GbRole::Admin.session_role().to_string()],
            (false, true) => vec![GbRole::User.session_role().to_string()],
            (false, false) => Vec::new(),
        }
    }
}

/// The group → role map. Keys are lowercased so matching is case-insensitive
/// but the persisted spelling is kept in [`GroupRoleMap::pairs`] for display.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupRoleMap {
    entries: BTreeMap<String, GbRole>,
}

impl GroupRoleMap {
    /// A map that grants nothing. Not used as a default: see
    /// [`GroupRoleMap::builtin`].
    pub fn empty() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// The historical administrator names mapped to `Admin`.
    pub fn builtin() -> Self {
        Self::from_pairs(
            BUILTIN_ADMIN_GROUPS
                .iter()
                .map(|name| ((*name).to_string(), "admin".to_string())),
        )
    }

    /// Builds a map from `(group name, role target)` pairs. Pairs whose target
    /// is not a known GB role are dropped (a typo grants nothing).
    pub fn from_pairs<I>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (String, String)>,
    {
        let mut entries = BTreeMap::new();
        for (group, target) in pairs {
            let key = group.trim().to_ascii_lowercase();
            if key.is_empty() {
                continue;
            }
            if let Some(role) = GbRole::parse(&target) {
                entries.insert(key, role);
            }
        }
        Self { entries }
    }

    /// Merges the code default in, without ever overriding a configured entry.
    ///
    /// The built-in administrator names stay administrators even when the
    /// settings store only adds new ones — an override can widen the map, never
    /// silently demote the account that is supposed to administer it.
    pub fn with_defaults(mut self) -> Self {
        for (group, role) in Self::builtin().entries {
            self.entries.entry(group).or_insert(role);
        }
        self
    }

    /// The role a single group grants, or `None` when the group is unmapped.
    pub fn role_for(&self, group: &str) -> Option<GbRole> {
        self.entries.get(&group.trim().to_ascii_lowercase()).copied()
    }

    /// Resolves a set of directory group names. Unknown names contribute
    /// nothing; `Admin` wins over `User`.
    pub fn resolve<'a, I>(&self, groups: I) -> ResolvedRoles
    where
        I: IntoIterator<Item = &'a str>,
    {
        let mut resolved = ResolvedRoles::default();
        for group in groups {
            match self.role_for(group) {
                Some(GbRole::Admin) => resolved.admin = true,
                Some(GbRole::User) => resolved.user = true,
                None => {}
            }
        }
        resolved
    }

    /// Whether the group is mapped at all.
    pub fn is_mapped(&self, group: &str) -> bool {
        self.role_for(group).is_some()
    }

    /// True when the map has no entries (nothing can ever be granted).
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of configured entries, for the status endpoint.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The entries, for the status endpoint and for the admin UI payload.
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.entries
            .iter()
            .map(|(group, role)| (group.clone(), role.session_role().to_string()))
            .collect()
    }
}

/// Whether granting `requested` for a group configured as `configured` would
/// exceed the configured role.
///
/// This is the guard the group-mutation path uses: an endpoint that accepts a
/// role from a request body may only ever go *down* from the mapping, never up.
pub fn would_escalate(configured: GbRole, requested: GbRole) -> bool {
    matches!((configured, requested), (GbRole::User, GbRole::Admin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unmapped_group_grants_no_role() {
        let map = GroupRoleMap::from_pairs([("gb-finance".to_string(), "user".to_string())]);
        assert_eq!(map.role_for("gb-engineering"), None);
        assert_eq!(map.resolve(["gb-engineering"]), ResolvedRoles::default());
        assert!(!map.is_mapped("super-duper-admins"));
        assert_eq!(map.resolve(["gb-engineering"]).to_session_roles(), Vec::<String>::new());
    }

    #[test]
    fn an_admin_in_the_middle_of_a_name_is_not_an_admin_role() {
        let map = GroupRoleMap::from_pairs([("gb-support".to_string(), "user".to_string())]);
        // Substring matching is exactly the bug this map removes.
        assert_eq!(map.role_for("gb-support-administrators"), None);
        assert!(!map.resolve(["gb-support-admins", "notadmin"]).admin);
    }

    #[test]
    fn a_group_mapped_to_admin_grants_admin() {
        let map = GroupRoleMap::from_pairs([("gb-platform-admins".to_string(), "admin".to_string())]);
        let resolved = map.resolve(["GB-Platform-Admins"]);
        assert!(resolved.admin);
        assert_eq!(resolved.to_session_roles(), vec!["admin".to_string()]);
    }

    #[test]
    fn admin_wins_over_user_and_roles_are_deduplicated() {
        let map = GroupRoleMap::from_pairs([
            ("staff".to_string(), "user".to_string()),
            ("owners".to_string(), "admin".to_string()),
        ]);
        assert_eq!(
            map.resolve(["staff", "owners", "STAFF"]).to_session_roles(),
            vec!["admin".to_string()]
        );
    }

    #[test]
    fn the_builtin_map_keeps_the_historical_administrator_names() {
        let map = GroupRoleMap::builtin();
        for name in BUILTIN_ADMIN_GROUPS {
            assert!(map.resolve([*name]).admin, "{name} must still be admin");
        }
        assert!(
            !map.resolve(["everyone"]).admin,
            "an unrelated group must not become admin"
        );
    }

    #[test]
    fn an_unknown_target_is_dropped_instead_of_guessed() {
        let map = GroupRoleMap::from_pairs([
            ("typo-admins".to_string(), "superuser".to_string()),
            ("real".to_string(), "Admin".to_string()),
        ]);
        assert_eq!(map.role_for("typo-admins"), None);
        assert_eq!(map.role_for("real"), Some(GbRole::Admin));
    }

    #[test]
    fn a_mapping_cannot_escalate_beyond_the_configured_role() {
        assert!(would_escalate(GbRole::User, GbRole::Admin));
        assert!(!would_escalate(GbRole::Admin, GbRole::User));
        assert!(!would_escalate(GbRole::Admin, GbRole::Admin));
        assert!(!would_escalate(GbRole::User, GbRole::User));
    }

    #[test]
    fn role_names_match_the_seeded_rbac_rows() {
        assert_eq!(GbRole::Admin.rbac_role_name(), "global_admin");
        assert_eq!(GbRole::User.rbac_role_name(), "standard_user");
        assert_eq!(GbRole::Admin.session_role(), "admin");
        assert_eq!(GbRole::User.session_role(), "user");
    }
}

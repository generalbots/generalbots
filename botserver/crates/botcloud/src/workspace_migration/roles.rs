//! Exact role matching for migration approvals. Role strings can be a single
//! role or a comma/space separated list; substring checks are never accepted
//! (`not_owner` is not an owner).

pub(super) fn role_tokens(role: &str) -> Vec<String> {
    role.split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect()
}

pub(super) fn has_any_role(role: &str, allowed: &[&str]) -> bool {
    role_tokens(role)
        .iter()
        .any(|token| allowed.iter().any(|allowed_role| token == allowed_role))
}

pub(super) fn is_owner_role(role: &str) -> bool {
    has_any_role(
        role,
        &[
            "owner",
            "customer_owner",
            "org_owner",
            "organization_owner",
            "workspace_owner",
            "tenant_owner",
            "account_owner",
        ],
    )
}

pub(super) fn is_elevated_role(role: &str) -> bool {
    is_owner_role(role)
        || has_any_role(
            role,
            &[
                "admin",
                "administrator",
                "org_admin",
                "organization_admin",
                "platform_admin",
                "super_admin",
                "operator",
                "migration_operator",
                "operations",
            ],
        )
}

pub(super) fn is_seller_role(role: &str) -> bool {
    has_any_role(
        role,
        &[
            "seller",
            "seller_admin",
            "seller_owner",
            "provider_admin",
            "platform_admin",
            "super_admin",
            "admin",
            "org_admin",
            "operator",
            "migration_operator",
        ],
    )
}

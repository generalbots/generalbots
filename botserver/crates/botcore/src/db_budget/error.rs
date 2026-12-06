//! Typed refusal for an over-budget tenant pool (#3281).
//!
//! A refusal is a *decision*, not a failure: the caller must not open another
//! connection, and the HTTP layer answers with `503` and the machine code
//! [`ConnectionBudgetError::CODE`]. The message never names a database, a
//! host, a role or a tenant identifier — only sizes.

use std::fmt;

/// Why an admission was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetRefusal {
    /// The deployment-wide tenant capacity is already reserved.
    Capacity,
    /// This tenant would exceed its own connection share.
    TenantShare,
    /// The pool cache is at its cardinality bound and no pool is idle.
    PoolCacheFull,
}

impl BudgetRefusal {
    /// Stable machine token (safe for logs and API bodies).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Capacity => "capacity",
            Self::TenantShare => "tenant_share",
            Self::PoolCacheFull => "pool_cache_full",
        }
    }

    /// What the operator should do about it.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Capacity => {
                "Raise GB_DB_MAX_CONNECTIONS (and PostgreSQL max_connections), or reduce active tenants"
            }
            Self::TenantShare => {
                "Raise GB_DB_TENANT_POOL_CONNECTIONS, or stop concurrent work on this tenant"
            }
            Self::PoolCacheFull => {
                "Raise GB_DB_MAX_TENANT_POOLS, or wait for an idle tenant pool to be reclaimed"
            }
        }
    }
}

impl fmt::Display for BudgetRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The typed, sanitized refusal returned when a tenant pool would push the
/// deployment past its connection budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionBudgetError {
    pub refusal: BudgetRefusal,
    /// The limit that was hit (connections, or pools for `PoolCacheFull`).
    pub limit: usize,
    /// What was already in use against that limit.
    pub in_use: usize,
    /// What the refused request asked for.
    pub requested: usize,
}

impl ConnectionBudgetError {
    /// Machine code used in the API body and in logs.
    pub const CODE: &'static str = "db_connection_budget_exhausted";

    pub fn new(refusal: BudgetRefusal, limit: usize, in_use: usize, requested: usize) -> Self {
        Self {
            refusal,
            limit,
            in_use,
            requested,
        }
    }

    /// Machine code (`db_connection_budget_exhausted`).
    pub fn code(&self) -> &'static str {
        Self::CODE
    }

    /// Machine reason (`capacity`, `tenant_share`, `pool_cache_full`).
    pub fn reason(&self) -> &'static str {
        self.refusal.as_str()
    }

    /// Operator-facing hint, already free of tenant data.
    pub fn hint(&self) -> &'static str {
        self.refusal.hint()
    }

    /// Sanitized API body. Every field is a machine token or a size.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "error": "The deployment connection budget is exhausted",
            "code": self.code(),
            "reason": self.reason(),
            "hint": self.hint(),
            "limit": self.limit,
            "in_use": self.in_use,
            "requested": self.requested,
            "retryable": true,
        })
    }
}

impl fmt::Display for ConnectionBudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (reason={}, limit={}, in_use={}, requested={})",
            self.code(),
            self.reason(),
            self.limit,
            self.in_use,
            self.requested
        )
    }
}

impl std::error::Error for ConnectionBudgetError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_carries_the_machine_code_and_no_tenant_data() {
        let error = ConnectionBudgetError::new(BudgetRefusal::Capacity, 45, 45, 5);
        let body = error.to_json();
        assert_eq!(body["code"], "db_connection_budget_exhausted");
        assert_eq!(body["reason"], "capacity");
        assert_eq!(body["retryable"], true);
        let text = body.to_string();
        assert!(!text.contains("postgres"), "DSN leaked: {text}");
        assert!(!text.contains('@'), "host leaked: {text}");
    }

    #[test]
    fn every_refusal_has_its_own_reason() {
        let reasons: Vec<&str> = [
            BudgetRefusal::Capacity,
            BudgetRefusal::TenantShare,
            BudgetRefusal::PoolCacheFull,
        ]
        .iter()
        .map(|refusal| refusal.as_str())
        .collect();
        assert_eq!(reasons, vec!["capacity", "tenant_share", "pool_cache_full"]);
    }
}

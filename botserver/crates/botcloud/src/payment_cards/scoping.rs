//! Pure branch-scoping rules for Stripe customer/card resolution (issue #2869).
//!
//! An email address is not an identity boundary: the same address can belong
//! to admins in several branches. A Stripe customer discovered by email may
//! only be adopted by a branch when no *other* branch already owns that
//! customer id. These helpers contain no I/O so the rule is unit-testable in
//! isolation.

use uuid::Uuid;

/// Decides whether `caller_branch` may adopt a Stripe customer id that is
/// already mapped (in `billing_customers`) to `existing_owner`.
///
/// - `None` — the id has no local branch mapping: safe to adopt.
/// - `Some(owner)` where `owner == caller_branch` — the caller already owns
///   it, so re-adoption is idempotent and safe.
/// - `Some(owner)` where `owner != caller_branch` — reject. A different branch
///   owns the customer, and adopting it would bind the caller's cards to the
///   victim branch's Stripe customer (and re-attribute them on webhook sync).
pub(crate) fn customer_adoptable_by_branch(
    existing_owner: Option<Uuid>,
    caller_branch: Uuid,
) -> bool {
    match existing_owner {
        None => true,
        Some(owner) => owner == caller_branch,
    }
}

/// Owner of one external processor customer identifier. The email is not part
/// of identity: two sellers/providers may legitimately share a buyer email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CustomerScopeOwner {
    pub branch_id: Uuid,
    pub processor: String,
    pub environment: String,
    pub settlement_account: String,
    pub external_customer_id: String,
}

impl CustomerScopeOwner {
    fn same_scope_and_branch(&self, caller: &Self) -> bool {
        self.branch_id == caller.branch_id
            && self.processor == caller.processor
            && self.environment == caller.environment
            && self.settlement_account == caller.settlement_account
            && self.external_customer_id == caller.external_customer_id
    }
}

/// A Stripe customer id may be adopted only when every existing row with that
/// external id already belongs to the same seller branch and the exact same
/// processor/environment/settlement account. A nil branch or incomplete scope
/// is never adoptable.
pub(crate) fn customer_adoptable_in_processor_scope(
    existing_owners: &[CustomerScopeOwner],
    caller: &CustomerScopeOwner,
) -> bool {
    if caller.branch_id.is_nil()
        || caller.external_customer_id.trim().is_empty()
        || caller.processor.trim().is_empty()
        || caller.environment.trim().is_empty()
        || caller.settlement_account.trim().is_empty()
    {
        return false;
    }
    existing_owners
        .iter()
        .filter(|owner| owner.external_customer_id == caller.external_customer_id)
        .all(|owner| owner.same_scope_and_branch(caller))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn unowned_customer_can_be_adopted() {
        assert!(customer_adoptable_by_branch(None, branch(1)));
    }

    #[test]
    fn customer_owned_by_caller_can_be_adopted_again() {
        let caller = branch(1);
        assert!(customer_adoptable_by_branch(Some(caller), caller));
    }

    #[test]
    fn customer_owned_by_another_branch_is_rejected() {
        assert!(!customer_adoptable_by_branch(Some(branch(1)), branch(2)));
    }

    #[test]
    fn same_email_two_branches_never_share_a_customer() {
        // Two callers carrying the same email must not converge on one id.
        let branch_a = branch(1);
        let branch_b = branch(2);
        // Branch A already owns the customer found by the shared email.
        assert!(customer_adoptable_by_branch(Some(branch_a), branch_a));
        // Branch B must not adopt it; it creates a fresh, unowned customer.
        assert!(!customer_adoptable_by_branch(Some(branch_a), branch_b));
        assert!(customer_adoptable_by_branch(None, branch_b));
    }

    fn owner(branch_id: Uuid, account: &str, customer: &str) -> CustomerScopeOwner {
        CustomerScopeOwner {
            branch_id,
            processor: "stripe".to_string(),
            environment: "live".to_string(),
            settlement_account: account.to_string(),
            external_customer_id: customer.to_string(),
        }
    }

    #[test]
    fn processor_scope_keeps_same_external_customer_in_one_settlement_account() {
        let existing = vec![owner(branch(1), "seller-a", "cus_shared")];
        let same_scope = owner(branch(1), "seller-a", "cus_shared");
        assert!(customer_adoptable_in_processor_scope(&existing, &same_scope));

        let other_branch = owner(branch(2), "seller-a", "cus_shared");
        assert!(!customer_adoptable_in_processor_scope(&existing, &other_branch));

        let other_account = owner(branch(1), "seller-b", "cus_shared");
        assert!(!customer_adoptable_in_processor_scope(&existing, &other_account));

        let other_environment = CustomerScopeOwner {
            environment: "test".to_string(),
            ..same_scope.clone()
        };
        assert!(!customer_adoptable_in_processor_scope(&existing, &other_environment));

        let fresh_customer = owner(branch(2), "seller-b", "cus_new");
        assert!(customer_adoptable_in_processor_scope(&existing, &fresh_customer));
    }

    #[test]
    fn incomplete_customer_scope_is_rejected() {
        let nil_branch = owner(Uuid::nil(), "seller-a", "cus_1");
        assert!(!customer_adoptable_in_processor_scope(&[], &nil_branch));
        let empty_account = owner(branch(1), "", "cus_1");
        assert!(!customer_adoptable_in_processor_scope(&[], &empty_account));
        let empty_customer = owner(branch(1), "seller-a", " ");
        assert!(!customer_adoptable_in_processor_scope(&[], &empty_customer));
    }
}

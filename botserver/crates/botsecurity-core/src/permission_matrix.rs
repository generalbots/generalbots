//! #3570 — one reusable permission matrix for authorization tests.
//!
//! Every resource that carries an ACL (Docs, Slides, Sheets, Drive links) writes
//! its own table of "principal × action → allowed/denied" expectations. When the
//! table is written inline, a new action is easy to add to the policy and easy
//! to forget in the test, so the missing case silently keeps whatever behaviour
//! a refactor produces.
//!
//! This module is deliberately data-only: a case list plus a caller-supplied
//! pure decision function. It has no dependency on any crate that owns a
//! policy, so the same harness can check Docs, Sheets and link readers. The
//! failure path returns a report instead of panicking, so the harness itself
//! obeys the "no panics outside tests" rule and a caller can decide how to
//! render it.

use std::fmt::Debug;
use std::hash::Hash;

/// What a case expects the policy to decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expectation {
    Allow,
    Deny,
}

impl Expectation {
    /// Whether an observed boolean matches this expectation.
    #[must_use]
    pub fn matches(self, allowed: bool) -> bool {
        match self {
            Self::Allow => allowed,
            Self::Deny => !allowed,
        }
    }

    /// Stable label used in the failure report.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }
}

/// One principal/action expectation.
#[derive(Debug, Clone)]
pub struct PermissionCase<A, P> {
    pub name: &'static str,
    pub principal: P,
    pub action: A,
    pub expectation: Expectation,
}

impl<A, P> PermissionCase<A, P> {
    /// Builds a case that must be allowed.
    #[must_use]
    pub fn allow(name: &'static str, principal: P, action: A) -> Self {
        Self {
            name,
            principal,
            action,
            expectation: Expectation::Allow,
        }
    }

    /// Builds a case that must be denied.
    #[must_use]
    pub fn deny(name: &'static str, principal: P, action: A) -> Self {
        Self {
            name,
            principal,
            action,
            expectation: Expectation::Deny,
        }
    }
}

/// Runs every case through `decide` and returns a human-readable failure per
/// mismatched case. An empty report means the matrix holds.
///
/// `decide` must be the same pure function the production path calls; the
/// harness never re-implements policy.
pub fn check_matrix<A, P, F>(cases: &[PermissionCase<A, P>], decide: F) -> Vec<String>
where
    A: Copy + Debug,
    P: Debug,
    F: Fn(&P, A) -> bool,
{
    let mut failures = Vec::new();
    for case in cases {
        let observed = decide(&case.principal, case.action);
        if !case.expectation.matches(observed) {
            failures.push(format!(
                "{}: expected {} for action {:?} on principal {:?}, observed {}",
                case.name,
                case.expectation.label(),
                case.action,
                case.principal,
                if observed { "allow" } else { "deny" }
            ));
        }
    }
    failures
}

/// Actions present in `all` but absent from `covered`.
///
/// A policy that grows a new action must grow its test matrix in the same
/// change; this helper turns the omission into a failing test instead of an
/// untested branch.
#[must_use]
pub fn uncovered_actions<A>(all: &[A], covered: &[A]) -> Vec<A>
where
    A: Copy + Eq + Hash,
{
    let covered: std::collections::HashSet<A> = covered.iter().copied().collect();
    all.iter()
        .copied()
        .filter(|action| !covered.contains(action))
        .collect()
}

/// Same check for principals, kept separate because a principal usually has
/// more state than an action and callers build the covered set from the cases.
#[must_use]
pub fn uncovered_principals<P>(all: &[P], covered: &[P]) -> Vec<P>
where
    P: Clone + Eq + Hash,
{
    let covered: std::collections::HashSet<P> = covered.iter().cloned().collect();
    all.iter()
        .cloned()
        .filter(|principal| !covered.contains(principal))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    enum TestAction {
        View,
        Edit,
    }

    #[test]
    fn a_complete_matrix_passes() {
        let cases = [
            PermissionCase::allow("owner", "owner", TestAction::Edit),
            PermissionCase::deny("guest", "guest", TestAction::Edit),
        ];
        let failures = check_matrix(&cases, |principal, action| {
            *principal == "owner" && action == TestAction::Edit
        });
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn a_wrong_expectation_reports_principal_action_and_observation() {
        let cases = [PermissionCase::allow(
            "stranger",
            "stranger",
            TestAction::View,
        )];
        let failures = check_matrix(&cases, |_, _| false);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("stranger"));
        assert!(failures[0].contains("View"));
        assert!(failures[0].contains("observed deny"));
    }

    #[test]
    fn missing_actions_are_named_and_duplicates_are_ignored() {
        let all = [TestAction::View, TestAction::Edit];
        assert_eq!(
            uncovered_actions(&all, &[TestAction::View, TestAction::View]),
            vec![TestAction::Edit]
        );
        assert!(uncovered_actions(&all, &all).is_empty());
    }

    #[test]
    fn missing_principals_are_named() {
        let all = ["owner".to_string(), "guest".to_string()];
        let covered = ["owner".to_string()];
        assert_eq!(
            uncovered_principals(&all, &covered),
            vec!["guest".to_string()]
        );
    }
}

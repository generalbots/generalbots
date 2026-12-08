//! Range-to-role access rules and their write gate (#3303).
//!
//! The Enterprise controls workspace has always offered a *range access* editor:
//! a range, the roles that may see it and the roles hidden from it. Until now
//! that list never left the browser (`44_controls_core.js` dropped it from the
//! wire), so a rule was a preview with no effect on a write. This module is the
//! server half: the rule is part of the workbook policy, and the write handlers
//! refuse a cell the rule denies to the caller's share role.
//!
//! What a role *is* here is deliberately narrow: the role is derived from the
//! workbook's own grant table ([`super::super::state::shared_role`]), so a rule
//! names `owner`, `editor` or `viewer`. Those are the only roles the server can
//! prove. A rule naming anything else never matches a caller, which fails
//! closed where it should: an *allowed* list naming only such a role leaves the
//! owner as the sole writer of the range, while a *hidden* list naming it denies
//! nobody.
//!
//! Reading is *not* enforced by this module: the grid still loads the whole
//! worksheet, so hiding a range from a role stays a UI preview. The rules deny
//! writes only, and the documentation says exactly that.

use super::enterprise_policy::{codes, EnterprisePolicy, PolicyError};
use super::enterprise_policy_rules::parse_range;
use serde::{Deserialize, Serialize};

/// Upper bound on the persisted rules, so a workbook JSON cannot grow without
/// limit. The newest rules win when a document exceeds it.
pub const MAX_RANGE_ACCESS_RULES: usize = 200;

/// One range-to-role rule.
///
/// The shape mirrors the browser editor exactly (`47_controls_acl.js`): the
/// same `range`/`readable`/`hidden` fields, so both sides read one object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RangeAccessRule {
    /// An A1 range (`B2:D9`), normalised to upper case.
    #[serde(default)]
    pub range: String,
    /// Roles that may write the range. Empty means "no allowlist".
    #[serde(default)]
    pub readable: Vec<String>,
    /// Roles the range is hidden from. They never write it.
    #[serde(default)]
    pub hidden: Vec<String>,
}

impl EnterprisePolicy {
    /// Trims and canonicalises the rules the client sent: ranges upper-cased,
    /// roles lower-cased and de-duplicated, empty rules dropped, the newest
    /// winning when two rules name the same range.
    #[must_use]
    pub fn normalized_range_access(&self) -> Vec<RangeAccessRule> {
        let mut out: Vec<RangeAccessRule> = Vec::new();
        for rule in &self.range_access {
            let range = rule.range.trim().to_ascii_uppercase();
            if range.is_empty() {
                continue;
            }
            let readable = normalize_roles(&rule.readable);
            let hidden = normalize_roles(&rule.hidden);
            if readable.is_empty() && hidden.is_empty() {
                continue;
            }
            out.retain(|seen| seen.range != range);
            out.push(RangeAccessRule {
                range,
                readable,
                hidden,
            });
        }
        if out.len() > MAX_RANGE_ACCESS_RULES {
            let drop = out.len() - MAX_RANGE_ACCESS_RULES;
            out.drain(0..drop);
        }
        out
    }

    /// A persisted rule must be executable: every range has to parse as A1.
    pub fn validate_range_access(&self) -> Result<(), PolicyError> {
        if let Some(bad) = self
            .range_access
            .iter()
            .find(|rule| !rule.range.trim().is_empty() && parse_range(&rule.range).is_none())
        {
            log::warn!("policy rejected a range access rule: {}", bad.range);
            return Err(PolicyError::unprocessable(
                codes::RANGE_TARGET_INVALID,
                "A range access rule needs an A1 range such as A1:C10",
            ));
        }
        Ok(())
    }

    /// Refuses a write when a rule covering the rectangle hides `role`, or
    /// restricts the range to roles that do not include it.
    ///
    /// The owner administers the policy, so the owner is never refused here.
    /// A role that may not read a range may not write it either, which is why
    /// a non-empty `readable` list gates writes as well.
    #[must_use]
    pub fn range_access_denial(
        &self,
        role: &str,
        start_row: u32,
        start_col: u32,
        end_row: u32,
        end_col: u32,
    ) -> Option<PolicyError> {
        let role = role.trim().to_ascii_lowercase();
        if role == "owner" {
            return None;
        }
        for rule in &self.range_access {
            let Some(((row_a, col_a), (row_b, col_b))) = parse_range(&rule.range) else {
                continue;
            };
            let intersects =
                start_row <= row_b && end_row >= row_a && start_col <= col_b && end_col >= col_a;
            if !intersects {
                continue;
            }
            // Compared case-insensitively: a hand-written or legacy document may
            // not have gone through normalization.
            let hidden = rule
                .hidden
                .iter()
                .any(|listed| listed.eq_ignore_ascii_case(&role));
            let outside_allowlist = !rule.readable.is_empty()
                && !rule
                    .readable
                    .iter()
                    .any(|listed| listed.eq_ignore_ascii_case(&role));
            if hidden || outside_allowlist {
                return Some(PolicyError::forbidden(
                    codes::RANGE_ROLE_DENIED,
                    "The caller's role may not write this range",
                ));
            }
        }
        None
    }
}

fn normalize_roles(roles: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for role in roles {
        let clean = role.trim().to_ascii_lowercase();
        if clean.is_empty() || out.contains(&clean) {
            continue;
        }
        out.push(clean);
    }
    out
}

#[cfg(test)]
#[path = "enterprise_policy_access_tests.rs"]
mod enterprise_policy_access_tests;

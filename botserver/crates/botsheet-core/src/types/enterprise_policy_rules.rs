//! Rule evaluation for the workbook enterprise policy (#3197).
//!
//! Split from [`super::enterprise_policy`] (types, defaults, validation) so each
//! file stays readable: every method here answers one question the handlers ask
//! before they mutate or release anything.

use chrono::{DateTime, Utc};

use super::enterprise_policy::{
    codes, trim_tail, AuditEntry, EnterprisePolicy, ExportPolicy, ExternalShare, PolicyAction,
    PolicyChange, PolicyError, ProtectionPolicy, ProtectionScope, MAX_AUDIT_ENTRIES,
    MAX_HISTORY_ENTRIES,
};

impl EnterprisePolicy {
    /// Entries inside the retention window (older ones are no longer effective). (older ones are no longer effective).
    #[must_use]
    pub fn live_entries(&self, now: DateTime<Utc>) -> Vec<&AuditEntry> {
        let cutoff = now - chrono::Duration::days(i64::from(self.audit.retention_days));
        self.audit
            .entries
            .iter()
            .filter(|entry| entry.at >= cutoff)
            .collect()
    }

    /// The policy a reviewer sees: bounded, with expired audit entries dropped.
    #[must_use]
    pub fn effective(&self, now: DateTime<Utc>) -> Self {
        let mut policy = self.clone().normalized();
        policy.audit.entries = self
            .live_entries(now)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        policy
    }

    /// Decisions shared by every entry point. `now` is passed in so the rule is
    /// deterministic in tests and identical in every handler.
    pub fn evaluate(
        &self,
        action: PolicyAction<'_>,
        now: DateTime<Utc>,
    ) -> Result<(), PolicyError> {
        match action {
            PolicyAction::WriteCell {
                row,
                col,
                formatting,
            } => {
                if !self.protection.locked || !protection_covers(&self.protection, row, col) {
                    return Ok(());
                }
                if formatting && self.allowance("format") {
                    return Ok(());
                }
                Err(PolicyError::forbidden(
                    codes::RANGE_PROTECTED,
                    "The range is protected by the workbook policy",
                ))
            }
            PolicyAction::Export { format } => {
                log::debug!("policy export check for format {format}");
                match self.classification.export_policy {
                    ExportPolicy::Allow => {}
                    ExportPolicy::Deny => {
                        return Err(PolicyError::forbidden(
                            codes::EXPORT_DENIED,
                            "The workbook policy denies export",
                        ))
                    }
                    ExportPolicy::Approve => {
                        return Err(PolicyError::unprocessable(
                            codes::EXPORT_APPROVAL_REQUIRED,
                            "The workbook policy requires approval before export",
                        ))
                    }
                }
                if self.watermark.required && self.watermark.text.trim().is_empty() {
                    return Err(PolicyError::unprocessable(
                        codes::WATERMARK_TEXT_REQUIRED,
                        "The workbook requires a watermark but none is configured",
                    ));
                }
                if self.audit.on_export && self.live_entries(now).len() >= MAX_AUDIT_ENTRIES {
                    return Err(PolicyError::unprocessable(
                        codes::AUDIT_FULL,
                        "The audit trail is full; exports stay blocked until it is pruned",
                    ));
                }
                Ok(())
            }
            PolicyAction::Share { external } => {
                if external && self.external_share == ExternalShare::Deny {
                    return Err(PolicyError::forbidden(
                        codes::EXTERNAL_SHARE_DENIED,
                        "The workbook policy forbids sharing outside the organisation",
                    ));
                }
                Ok(())
            }
            PolicyAction::AppendAudit { at } => {
                let cutoff = now - chrono::Duration::days(i64::from(self.audit.retention_days));
                if at < cutoff {
                    return Err(PolicyError::unprocessable(
                        codes::AUDIT_ENTRY_EXPIRED,
                        "The audit entry is older than the retention window",
                    ));
                }
                if self.live_entries(now).len() >= MAX_AUDIT_ENTRIES {
                    return Err(PolicyError::unprocessable(
                        codes::AUDIT_FULL,
                        "The audit trail is full",
                    ));
                }
                Ok(())
            }
        }
    }

    #[must_use]
    pub fn allowance(&self, key: &str) -> bool {
        self.protection
            .allowances
            .get(key)
            .copied()
            .unwrap_or(false)
    }

    /// Appends an audit entry after enforcing the retention and capacity rules.
    /// The caller supplies the server identity and timestamp; the client cannot.
    /// `now` is the wall clock the window is measured against — passing `at`
    /// here instead would make every entry trivially "inside" the window.
    pub fn append_audit(
        &mut self,
        kind: &str,
        who: &str,
        detail: &str,
        at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<AuditEntry, PolicyError> {
        self.evaluate(PolicyAction::AppendAudit { at }, now)?;
        let entry = AuditEntry {
            id: format!("a{}-{:04}", at.timestamp_millis(), self.audit.entries.len()),
            kind: kind.trim().to_ascii_lowercase(),
            who: who.to_string(),
            at,
            detail: detail.trim().to_string(),
        };
        let cutoff = now - chrono::Duration::days(i64::from(self.audit.retention_days));
        self.audit.entries.retain(|entry| entry.at >= cutoff);
        self.audit.entries.push(entry.clone());
        trim_tail(&mut self.audit.entries, MAX_AUDIT_ENTRIES);
        Ok(entry)
    }

    /// Records that `by` changed the policy, with a compact description of the
    /// changed rules. The history is what the review surface lists.
    pub fn record_change(&mut self, by: &str, summary: &str, at: DateTime<Utc>) {
        self.updated_at = Some(at);
        self.updated_by = Some(by.to_string());
        self.history.push(PolicyChange {
            at,
            by: by.to_string(),
            summary: summary.trim().to_string(),
        });
        trim_tail(&mut self.history, MAX_HISTORY_ENTRIES);
    }

    /// Diff summary between the stored policy and the incoming one, used as the
    /// history entry so a reviewer sees *what* changed, not just *that* it did.
    #[must_use]
    pub fn change_summary(&self, next: &Self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.classification != next.classification {
            parts.push(format!(
                "classification={:?}/export={:?}",
                next.classification.level, next.classification.export_policy
            ));
        }
        if self.watermark != next.watermark {
            parts.push(if next.watermark.required {
                "watermark=required".to_string()
            } else {
                "watermark=off".to_string()
            });
        }
        if self.external_share != next.external_share {
            parts.push(format!("external_share={:?}", next.external_share));
        }
        if self.audit.retention_days != next.audit.retention_days
            || self.audit.on_export != next.audit.on_export
        {
            parts.push(format!(
                "audit={}d/on_export={}",
                next.audit.retention_days, next.audit.on_export
            ));
        }
        if self.protection != next.protection {
            parts.push(format!(
                "protection={:?}:{}{}",
                next.protection.scope,
                next.protection.target,
                if next.protection.locked {
                    " (locked)"
                } else {
                    " (open)"
                }
            ));
        }
        if self.range_access != next.range_access {
            parts.push(format!("range_access={}", next.range_access.len()));
        }
        if parts.is_empty() {
            "policy saved without rule changes".to_string()
        } else {
            parts.join("; ")
        }
    }
}

/// True when `(row, col)` falls under the protection rule.
#[must_use]
pub fn protection_covers(protection: &ProtectionPolicy, row: u32, col: u32) -> bool {
    match protection.scope {
        ProtectionScope::Workbook | ProtectionScope::Sheet => true,
        ProtectionScope::Range => match parse_range(&protection.target) {
            Some(((start_row, start_col), (end_row, end_col))) => {
                row >= start_row && row <= end_row && col >= start_col && col <= end_col
            }
            None => false,
        },
    }
}

/// Parses an A1 reference or range, ignoring a `Sheet1!` prefix, `$` anchors
/// and reversed bounds (`C10:A1`). `A1` is the 1×1 range A1:A1.
#[must_use]
pub fn parse_range(text: &str) -> Option<((u32, u32), (u32, u32))> {
    let local = text.rsplit('!').next()?.trim();
    if local.is_empty() {
        return None;
    }
    let (first, second) = match local.split_once(':') {
        Some((first, second)) => (first, second),
        None => (local, local),
    };
    let (row_a, col_a) = parse_cell(first)?;
    let (row_b, col_b) = parse_cell(second)?;
    Some((
        (row_a.min(row_b), col_a.min(col_b)),
        (row_a.max(row_b), col_a.max(col_b)),
    ))
}

fn parse_cell(text: &str) -> Option<(u32, u32)> {
    let clean = text.trim().replace('$', "").to_ascii_uppercase();
    let split = clean.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = clean.split_at(split);
    if letters.is_empty() || digits.is_empty() || !letters.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let mut col: u32 = 0;
    for letter in letters.chars() {
        col = col
            .checked_mul(26)?
            .checked_add(u32::from(letter as u8 - b'A' + 1))?;
    }
    let row: u32 = digits.parse().ok()?;
    if row == 0 {
        return None;
    }
    // Back to 0-based to match the grid's `"row,col"` keys.
    Some((row - 1, col - 1))
}

#[cfg(test)]
#[path = "enterprise_policy_rules_tests.rs"]
mod enterprise_policy_rules_tests;

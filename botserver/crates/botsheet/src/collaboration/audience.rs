//! #3719 — the collaboration audience a workbook classification permits.
//!
//! Presence and cursor metadata are not a side effect of "may open the
//! workbook". A restricted workbook exposes a participant count only; a
//! confidential workbook keeps a coarse roster but no cursor, selection or
//! typing position. Unclassified, public and internal workbooks keep the
//! historical behaviour.
//!
//! The socket path uses this before it stores or broadcasts a peer frame, and
//! the REST presence routes use it before returning a roster. The browser has a
//! mirror of the same rules in `botui/ui/suite/js/collab-audience.js`; keeping
//! the decision server-side means a client cannot opt itself into more data.

use super::{SelectionInfo, UserPresence};
use botsheet_core::types::{enterprise_policy, ClassificationLevel};
use chrono::Utc;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceAudience {
    /// Names, colours, cursors, selections, typing and follow are allowed.
    Full,
    /// A roster is present but peer identities and positions are masked.
    Coarse,
    /// Only the number of connected participants may be exposed.
    CountOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudiencePolicy {
    pub presence: PresenceAudience,
    pub cursor: bool,
    pub selection: bool,
    pub typing: bool,
}

impl AudiencePolicy {
    pub const fn full() -> Self {
        Self {
            presence: PresenceAudience::Full,
            cursor: true,
            selection: true,
            typing: true,
        }
    }

    pub const fn coarse() -> Self {
        Self {
            presence: PresenceAudience::Coarse,
            cursor: false,
            selection: false,
            typing: false,
        }
    }

    pub const fn count_only() -> Self {
        Self {
            presence: PresenceAudience::CountOnly,
            cursor: false,
            selection: false,
            typing: false,
        }
    }
}

/// Maps the workbook's classification to the collaboration audience. The
/// default (`Internal`) is the historical behaviour, so a workbook without
/// classification metadata is unchanged.
pub const fn for_classification(level: ClassificationLevel) -> AudiencePolicy {
    match level {
        ClassificationLevel::Public | ClassificationLevel::Internal => AudiencePolicy::full(),
        ClassificationLevel::Confidential => AudiencePolicy::coarse(),
        ClassificationLevel::Restricted => AudiencePolicy::count_only(),
    }
}

/// Reads the effective policy for a sheet id. The registry returns the default
/// internal policy for an unknown id, which keeps unclassified workbooks on the
/// historical path.
pub fn sheet_audience(sheet_id: &str) -> AudiencePolicy {
    for_classification(enterprise_policy(sheet_id).effective(Utc::now()).classification.level)
}

/// Breaks the link between a peer's account id and the roster entry. The hash
/// is only a stable room-local key; it is not reversible and is not the user id.
fn opaque_id(user_id: &str) -> String {
    let mut hasher = DefaultHasher::new();
    user_id.hash(&mut hasher);
    format!("participant-{:x}", hasher.finish())
}

/// Applies the audience to a presence roster.
pub fn scrub_presence(policy: AudiencePolicy, users: &[UserPresence]) -> Vec<UserPresence> {
    match policy.presence {
        PresenceAudience::Full => users.to_vec(),
        PresenceAudience::Coarse => users
            .iter()
            .map(|user| UserPresence {
                user_id: opaque_id(&user.user_id),
                user_name: "Participant".to_string(),
                user_color: "#64748b".to_string(),
                current_cell: None,
                current_worksheet: None,
                last_active: user.last_active,
                status: user.status.clone(),
            })
            .collect(),
        // Count-only still needs one row per participant so the client can
        // count a room, but the row carries no account id, name, colour or
        // position. The room-local key is the only thing two frames share.
        PresenceAudience::CountOnly => users
            .iter()
            .map(|user| UserPresence {
                user_id: opaque_id(&user.user_id),
                user_name: "Participant".to_string(),
                user_color: "#64748b".to_string(),
                current_cell: None,
                current_worksheet: None,
                last_active: user.last_active,
                status: user.status.clone(),
            })
            .collect(),
    }
}

/// Applies the audience to a selection roster.
pub fn scrub_selections(policy: AudiencePolicy, selections: &[SelectionInfo]) -> Vec<SelectionInfo> {
    if policy.selection {
        selections.to_vec()
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presence(id: &str) -> UserPresence {
        UserPresence {
            user_id: id.to_string(),
            user_name: format!("Name {id}"),
            user_color: "#ff0000".to_string(),
            current_cell: Some("B2".to_string()),
            current_worksheet: Some(0),
            last_active: Utc::now(),
            status: "active".to_string(),
        }
    }

    #[test]
    fn unclassified_workbooks_keep_full_presence() {
        let policy = for_classification(ClassificationLevel::Internal);
        assert_eq!(policy, AudiencePolicy::full());
        let users = vec![presence("u1"), presence("u2")];
        let visible = scrub_presence(policy, &users);
        assert_eq!(visible.len(), 2);
        assert_eq!(visible[0].user_name, "Name u1");
        assert_eq!(visible[0].current_cell.as_deref(), Some("B2"));
    }

    #[test]
    fn confidential_masks_identity_and_position() {
        let policy = for_classification(ClassificationLevel::Confidential);
        assert_eq!(policy.presence, PresenceAudience::Coarse);
        assert!(!policy.cursor && !policy.selection && !policy.typing);
        let visible = scrub_presence(policy, &[presence("u1")]);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].user_name, "Participant");
        assert_eq!(visible[0].current_cell, None);
        assert!(!visible[0].user_id.contains("u1"));
    }

    #[test]
    fn restricted_exposes_a_count_without_identity_or_selection_rows() {
        let policy = for_classification(ClassificationLevel::Restricted);
        assert_eq!(policy.presence, PresenceAudience::CountOnly);
        let count = scrub_presence(policy, &[presence("u1")]);
        assert_eq!(count.len(), 1, "the row remains countable");
        assert_eq!(count[0].user_name, "Participant");
        assert_eq!(count[0].current_cell, None);
        assert!(!count[0].user_id.contains("u1"));
        let selection = SelectionInfo {
            user_id: "u1".to_string(),
            user_name: "Name u1".to_string(),
            user_color: "#ff0000".to_string(),
            start_row: 0,
            start_col: 0,
            end_row: 1,
            end_col: 1,
            worksheet_index: 0,
        };
        assert!(scrub_selections(policy, &[selection]).is_empty());
    }
}

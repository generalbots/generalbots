//! #3209 — the per-role permissions matrix, server-side.
//!
//! The editor used to read a static constant
//! (`docs/modules/55_review_permissions.js`); the table now lives on the server
//! beside the document and every review/permission operation is checked against
//! it. The rows are the four [`Role`]s of the Docs ACL and the columns are the
//! six capabilities the review panel shows.
//!
//! `owner` is normalised to all-true on every read and write: an owner that
//! could lock itself out of its own document is a lockout bug, not a policy.

use serde::{Deserialize, Serialize};

use crate::access_control::Role;

use super::model::timestamp;
use chrono::{DateTime, Utc};

/// One capability a role may hold. Wire words match the editor's column ids so
/// the UI can render the matrix without a translation layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability {
    Edit,
    Suggest,
    Comment,
    Review,
    Signoff,
    Manage,
}

impl Capability {
    /// Stable wire word used in logs, denials and the matrix object.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Edit => "edit",
            Self::Suggest => "suggest",
            Self::Comment => "comment",
            Self::Review => "review",
            Self::Signoff => "signoff",
            Self::Manage => "manage",
        }
    }
}

/// The capabilities of one role. Field names are the wire shape the editor
/// already used, so a locale-independent JSON object can drive the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolePermissions {
    pub edit: bool,
    pub suggest: bool,
    pub comment: bool,
    pub review: bool,
    pub signoff: bool,
    pub manage: bool,
}

impl RolePermissions {
    const fn all() -> Self {
        Self {
            edit: true,
            suggest: true,
            comment: true,
            review: true,
            signoff: true,
            manage: true,
        }
    }

    const fn new(edit: bool, suggest: bool, comment: bool, review: bool) -> Self {
        Self {
            edit,
            suggest,
            comment,
            review,
            signoff: false,
            manage: false,
        }
    }

    #[must_use]
    pub const fn allows(&self, capability: Capability) -> bool {
        match capability {
            Capability::Edit => self.edit,
            Capability::Suggest => self.suggest,
            Capability::Comment => self.comment,
            Capability::Review => self.review,
            Capability::Signoff => self.signoff,
            Capability::Manage => self.manage,
        }
    }
}

/// The full matrix, one row per ACL role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionsMatrix {
    pub owner: RolePermissions,
    pub editor: RolePermissions,
    pub commenter: RolePermissions,
    pub viewer: RolePermissions,
}

impl Default for PermissionsMatrix {
    /// Identical to the constant the editor shipped, so a document that was
    /// never configured keeps today's behaviour.
    fn default() -> Self {
        Self {
            owner: RolePermissions::all(),
            editor: RolePermissions::new(true, true, true, true),
            commenter: RolePermissions::new(false, true, true, false),
            viewer: RolePermissions::new(false, false, true, false),
        }
    }
}

impl PermissionsMatrix {
    /// The row for a role.
    #[must_use]
    pub fn row(&self, role: Role) -> &RolePermissions {
        match role {
            Role::Owner => &self.owner,
            Role::Editor => &self.editor,
            Role::Commenter => &self.commenter,
            Role::Viewer => &self.viewer,
        }
    }

    /// Whether `role` holds `capability` under this matrix.
    #[must_use]
    pub fn allows(&self, role: Role, capability: Capability) -> bool {
        self.row(role).allows(capability)
    }

    /// Forces the owner row to all-true. Applied on every write so a matrix can
    /// never deprive the owner of its own document.
    pub fn normalize(&mut self) {
        self.owner = RolePermissions::all();
    }
}

/// Persisted matrix plus its version, so a concurrent editor cannot overwrite a
/// newer policy by accident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionsState {
    pub version: i64,
    pub matrix: PermissionsMatrix,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub updated_by: String,
}

impl PermissionsState {
    #[must_use]
    pub fn new(matrix: PermissionsMatrix) -> Self {
        Self {
            version: 0,
            matrix,
            updated_at: String::new(),
            updated_by: String::new(),
        }
    }

    /// Versions the state after a successful write.
    pub fn apply(
        &mut self,
        matrix: PermissionsMatrix,
        author: &str,
        now: DateTime<Utc>,
    ) {
        self.version += 1;
        self.matrix = matrix;
        self.updated_at = timestamp(now);
        self.updated_by = author.to_string();
    }
}

/// Stable wire word for a role, used in responses and denials.
#[must_use]
pub const fn role_key(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Editor => "editor",
        Role::Commenter => "commenter",
        Role::Viewer => "viewer",
    }
}

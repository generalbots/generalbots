//! The typed shape shared by the resolver, the JSON endpoint and the panel.

use super::grammar::{EntityRef, LinkKind};
use serde::Serialize;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Who is asking. Every relation is filtered through this before it leaves
/// the server, so the panel can never prove another tenant's record exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caller {
    pub user_id: Option<Uuid>,
    pub org_id: Option<Uuid>,
    pub is_admin: bool,
}

impl Caller {
    /// Anonymous desktop callers see only the global (nil) tenant, matching
    /// the permission model of `GET /api/ui/search`.
    pub fn anonymous() -> Self {
        Self {
            user_id: None,
            org_id: Some(Uuid::nil()),
            is_admin: false,
        }
    }

    pub fn for_tenant(
        user_id: Option<Uuid>,
        org_id: Option<Uuid>,
        is_admin: bool,
    ) -> Self {
        Self {
            user_id,
            org_id: Some(org_id.unwrap_or_else(Uuid::nil)),
            is_admin,
        }
    }

    /// Organization the panel reads. `None` means unrestricted (admin with no
    /// organization binding); an anonymous caller is pinned to the nil tenant.
    fn org_filter(&self) -> Option<Uuid> {
        if self.is_admin && self.org_id == Some(Uuid::nil()) {
            return None;
        }
        self.org_id
    }
}

/// True when `caller` may read an objective/KR owned by `owner_id`.
///
/// Private goals are the one entity with an explicit visibility column: a
/// colleague in the same organization must not learn its title through the
/// Related panel, including when the colleague is an administrator.
pub fn can_read_goal(caller: &Caller, owner_id: Uuid, visibility: &str) -> bool {
    caller.user_id == Some(owner_id)
        || ["team", "organization", "public"]
            .iter()
            .any(|scope| visibility.eq_ignore_ascii_case(scope))
}

/// True when `caller` may read a row of `org_id`.
pub fn can_read_org(caller: &Caller, org_id: Uuid) -> bool {
    match caller.org_filter() {
        Some(scope) => scope == org_id,
        None => true,
    }
}

/// One related entity, already permission-checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkRow {
    /// Entity kind in the link grammar (`goal`, `task`, …).
    pub kind: &'static str,
    /// Entity id.
    pub id: String,
    /// Human title used by the chip; never empty.
    pub title: String,
    /// Canonical `gb://<kind>/<id>` link.
    pub link: String,
    /// Suite app that renders the entity.
    pub app: &'static str,
    /// i18n key for the app badge (`app-xrm-name`).
    pub app_title_key: &'static str,
    /// Why the row is related: `owner`, `deal`, `assignee`, `explicit`, …
    pub relation: &'static str,
}

impl LinkRow {
    pub fn new(kind: LinkKind, id: impl Into<String>, title: impl Into<String>, relation: &'static str) -> Self {
        let id = id.into();
        let title = title.into();
        let link = EntityRef::new(kind, id.clone())
            .map(|reference| reference.link())
            .unwrap_or_default();
        Self {
            kind: kind.as_str(),
            id,
            title: if title.trim().is_empty() {
                kind.as_str().to_string()
            } else {
                title
            },
            link,
            app: kind.app(),
            app_title_key: kind.title_key(),
            relation,
        }
    }
}

/// The whole answer for one subject: the subject itself (title only when the
/// caller could read it), the rows, and the per-kind counts the badges show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RelatedPanel {
    pub subject: String,
    pub kind: &'static str,
    pub id: String,
    pub found: bool,
    pub title: Option<String>,
    pub counts: BTreeMap<&'static str, usize>,
    pub rows: Vec<LinkRow>,
}

impl RelatedPanel {
    /// The subject itself is unknown, foreign or unreadable: an empty panel,
    /// never an error and never a hint that the record exists.
    pub fn unavailable(reference: &EntityRef) -> Self {
        Self {
            subject: reference.link(),
            kind: reference.kind().as_str(),
            id: reference.id().to_string(),
            found: false,
            title: None,
            counts: BTreeMap::new(),
            rows: Vec::new(),
        }
    }

    pub fn new(reference: &EntityRef, title: impl Into<String>) -> Self {
        Self {
            subject: reference.link(),
            kind: reference.kind().as_str(),
            id: reference.id().to_string(),
            found: true,
            title: Some(title.into()),
            counts: BTreeMap::new(),
            rows: Vec::new(),
        }
    }

    /// Adds a row, ignoring duplicates (the same edge can be produced by a
    /// natural relation and by an explicit link) and its own subject.
    pub fn push(&mut self, row: LinkRow) {
        if row.link.is_empty() || row.link == self.subject {
            return;
        }
        if self.rows.iter().any(|existing| existing.link == row.link) {
            return;
        }
        *self.counts.entry(row.kind).or_insert(0) += 1;
        self.rows.push(row);
    }

    /// Stable ordering: kind then title then id, so a re-query never reshuffles
    /// the chips a user is reading.
    pub fn finish(mut self) -> Self {
        self.rows
            .sort_by(|a, b| (a.kind, &a.title, &a.id).cmp(&(b.kind, &b.title, &b.id)));
        self
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod model_tests;

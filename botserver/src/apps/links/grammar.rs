//! #3219 — the one link grammar shared by every suite app.
//!
//! A cross-app link names exactly one entity:
//!
//! ```text
//! gb://<kind>/<id>
//! ```
//!
//! `kind` is a stable, lower-case noun (`contact`, `goal`, `task`, `ticket`,
//! `document`, `message`, `event`, `deal`, `account`, `lead`, `person`,
//! `sheet`); `id` is the entity's primary key, or a stable record reference
//! (a ticket number, a spreadsheet id). Nothing else may appear in a link:
//! no query string, no fragment, no path traversal, no percent-encoding. A
//! raw path or an unknown scheme is rejected instead of being "cleaned up" —
//! the resolver never trusts a caller-supplied URL.
//!
//! The resolver endpoint also accepts the compact subject form used by
//! `GET /api/links`:
//!
//! ```text
//! <app>:<kind>:<id>   (three parts, app must match the kind's owner)
//! <kind>:<id>         (two parts)
//! ```

use std::fmt;

/// Longest accepted entity id. UUIDs are 36 characters; a ticket number or a
/// spreadsheet id stays well under this bound.
const MAX_ID_LEN: usize = 128;

/// Longest accepted link, so a crafted megabyte is refused before parsing.
pub const MAX_LINK_LEN: usize = 512;

/// Entity kinds that can be named by a `gb://` link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkKind {
    Contact,
    Person,
    Deal,
    Lead,
    Account,
    Goal,
    KeyResult,
    Task,
    Ticket,
    Document,
    Message,
    Event,
    Sheet,
    Project,
    Product,
    Branch,
    Supplier,
}

impl LinkKind {
    /// Canonical grammar name. Aliases map onto the same kind.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Contact => "contact",
            Self::Person => "person",
            Self::Deal => "deal",
            Self::Lead => "lead",
            Self::Account => "account",
            Self::Goal => "goal",
            Self::KeyResult => "key_result",
            Self::Task => "task",
            Self::Ticket => "ticket",
            Self::Document => "document",
            Self::Message => "message",
            Self::Event => "event",
            Self::Sheet => "sheet",
            Self::Project => "project",
            Self::Product => "product",
            Self::Branch => "branch",
            Self::Supplier => "supplier",
        }
    }

    /// Suite app that renders the entity. This is the ONLY mapping: a link
    /// grammar that let one kind open two apps would fork the resolver.
    pub fn app(self) -> &'static str {
        match self {
            Self::Contact | Self::Deal | Self::Lead | Self::Account => "crm",
            Self::Person => "people",
            Self::Goal | Self::KeyResult => "goals",
            Self::Task => "tasks",
            Self::Ticket => "tickets",
            Self::Document => "docs",
            Self::Message => "mail",
            Self::Event => "calendar",
            Self::Sheet => "sheet",
            Self::Project => "project",
            Self::Product => "pos",
            Self::Branch | Self::Supplier => "retail",
        }
    }

    /// Deep-link query key the owning app reads (`app://crm?person_id=…`).
    pub fn param(self) -> &'static str {
        match self {
            Self::Contact | Self::Person => "person_id",
            Self::Deal => "deal_id",
            Self::Lead => "lead_id",
            Self::Account => "account_id",
            Self::Goal => "okr_id",
            Self::KeyResult => "kr_id",
            Self::Task => "task_id",
            Self::Ticket => "ticket_id",
            Self::Document => "id",
            Self::Message => "message_id",
            Self::Event => "event_id",
            Self::Sheet => "file_id",
            Self::Project => "project_id",
            Self::Product => "product_id",
            Self::Branch => "branch_id",
            Self::Supplier => "supplier_id",
        }
    }

    /// Launcher label key (registered in every `apps.ftl` catalog).
    pub fn title_key(self) -> &'static str {
        match self.app() {
            "crm" => "app-crm-name",
            "people" => "nav-people",
            "goals" => "app-goals-name",
            "tasks" => "nav-tasks",
            "tickets" => "nav-tickets",
            "docs" => "nav-docs",
            "mail" => "nav-mail",
            "calendar" => "nav-calendar",
            "project" => "nav-project",
            "retail" => "app-retail-name",
            "pos" => "app-pos-name",
            _ => "app-sheet-name",
        }
    }

    /// Recognises a grammar name, including the aliases other apps emit.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "contact" | "contacts" => Some(Self::Contact),
            "person" | "people" => Some(Self::Person),
            "deal" | "deals" | "opportunity" | "opportunities" => Some(Self::Deal),
            "lead" | "leads" => Some(Self::Lead),
            "account" | "accounts" => Some(Self::Account),
            "goal" | "goals" | "objective" | "objectives" => Some(Self::Goal),
            "key_result" | "key-result" | "kr" => Some(Self::KeyResult),
            "task" | "tasks" => Some(Self::Task),
            "ticket" | "tickets" => Some(Self::Ticket),
            "document" | "doc" | "docs" => Some(Self::Document),
            "message" | "mail" => Some(Self::Message),
            "event" | "calendar" => Some(Self::Event),
            "sheet" | "spreadsheet" => Some(Self::Sheet),
            "project" | "projects" => Some(Self::Project),
            "product" | "products" => Some(Self::Product),
            "branch" | "branches" => Some(Self::Branch),
            "supplier" | "suppliers" => Some(Self::Supplier),
            _ => None,
        }
    }
}

/// One parsed entity reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityRef {
    kind: LinkKind,
    id: String,
}

impl EntityRef {
    /// Builds a reference. The id is validated exactly as a parsed one is.
    pub fn new(kind: LinkKind, id: impl Into<String>) -> Result<Self, LinkError> {
        let id = id.into();
        validate_id(&id)?;
        Ok(Self { kind, id })
    }

    pub fn kind(&self) -> LinkKind {
        self.kind
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// Canonical link, e.g. `gb://contact/<id>`.
    pub fn link(&self) -> String {
        format!("gb://{}/{}", self.kind.as_str(), self.id)
    }

    /// App id the shell must open for this entity.
    pub fn app(&self) -> &'static str {
        self.kind.app()
    }

    /// Query key the app reads the entity id from.
    pub fn param(&self) -> &'static str {
        self.kind.param()
    }

    /// `app://` link the desktop shell understands, for callers that already
    /// have the app open or prefer the legacy form.
    pub fn app_link(&self) -> String {
        format!("app://{}?{}={}", self.app(), self.param(), self.id)
    }
}

impl fmt::Display for EntityRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.link())
    }
}

/// Why a link or subject was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    Empty,
    TooLong,
    UnknownScheme,
    Malformed,
    UnknownKind,
    InvalidId,
    AppMismatch,
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "empty link",
            Self::TooLong => "link is too long",
            Self::UnknownScheme => "unknown link scheme",
            Self::Malformed => "malformed link",
            Self::UnknownKind => "unknown entity kind",
            Self::InvalidId => "invalid entity id",
            Self::AppMismatch => "app does not own the entity kind",
        })
    }
}

impl std::error::Error for LinkError {}

/// Parses `gb://<kind>/<id>`.
///
/// Deliberately strict: no trimming of interior text, no percent-decoding and
/// no assumption about the id's shape beyond the character set.
pub fn parse_link(input: &str) -> Result<EntityRef, LinkError> {
    let text = input.trim();
    if text.is_empty() {
        return Err(LinkError::Empty);
    }
    if text.len() > MAX_LINK_LEN {
        return Err(LinkError::TooLong);
    }
    let rest = text
        .strip_prefix("gb://")
        .ok_or(LinkError::UnknownScheme)?;
    let (kind, id) = rest.split_once('/').ok_or(LinkError::Malformed)?;
    if kind.is_empty() || id.is_empty() || id.contains('/') {
        return Err(LinkError::Malformed);
    }
    let kind = LinkKind::from_name(kind).ok_or(LinkError::UnknownKind)?;
    EntityRef::new(kind, id)
}

/// Parses the `subject=` query form used by `GET /api/links`.
pub fn parse_subject(input: &str) -> Result<EntityRef, LinkError> {
    let text = input.trim();
    if text.is_empty() {
        return Err(LinkError::Empty);
    }
    if text.starts_with("gb://") {
        return parse_link(text);
    }
    // A foreign URL is not a subject. Without this, "http" would be read as an
    // entity kind and the caller would get "unknown kind" instead of the real
    // problem (a raw path/URL was handed to the resolver).
    if text.contains("://") {
        return Err(LinkError::UnknownScheme);
    }
    let parts: Vec<&str> = text.split(':').collect();
    let (app, kind, id) = match parts.as_slice() {
        [kind, id] => (None, *kind, *id),
        [app, kind, id] => (Some(*app), *kind, *id),
        _ => return Err(LinkError::Malformed),
    };
    let kind = LinkKind::from_name(kind).ok_or(LinkError::UnknownKind)?;
    if let Some(app) = app {
        if !app.is_empty() && app != kind.app() {
            return Err(LinkError::AppMismatch);
        }
    }
    EntityRef::new(kind, id)
}

/// Id character set: identifiers the database or a ticket number can hold,
/// and nothing that could be read as a path, a query or markup.
fn validate_id(id: &str) -> Result<(), LinkError> {
    if id.is_empty() || id.len() > MAX_ID_LEN {
        return Err(LinkError::InvalidId);
    }
    if id == "." || id == ".." || id.contains("..") {
        return Err(LinkError::InvalidId);
    }
    let valid = id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'));
    if valid {
        Ok(())
    } else {
        Err(LinkError::InvalidId)
    }
}

#[cfg(test)]
#[path = "grammar_tests.rs"]
mod grammar_tests;

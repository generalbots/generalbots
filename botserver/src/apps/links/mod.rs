//! #3219 — one link grammar, one resolver, one Related panel.
//!
//! Every suite app names another app's entity the same way (`gb://kind/id`)
//! and renders the same panel fragment; the server decides what is related
//! and whether the caller may read it.

pub mod grammar;
pub mod html;
pub mod model;
pub mod resolve;
pub mod resolve_sql;
pub mod routes;

pub use grammar::{parse_link, parse_subject, EntityRef, LinkError, LinkKind, MAX_LINK_LEN};
pub use html::{render_panel, render_placeholder};
pub use model::{can_read_goal, can_read_org, Caller, LinkRow, RelatedPanel};
pub use resolve::{relation_queries, resolve, subject_sql};
pub use routes::configure_links_routes;

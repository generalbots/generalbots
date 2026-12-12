//! #3219 — the entity-link resolver is a chat-callable verb, so "what is
//! related to this contact?" answers from the same endpoint the panel uses.

use super::{bind, VerbEndpoint};

pub const LINKS_ENDPOINTS: &[VerbEndpoint] = &[
    bind("xrm.links.related", "GET", "/api/links", &[], &[]),
    bind("goals.links.related", "GET", "/api/links", &[], &[]),
];

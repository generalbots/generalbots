//! Facade re-exporting the small Rust mirror of the shipped command palette
//! ranking/catalog/chat/navigation rules used by the offline regression ports.

pub use super::palette_actions::{chat_prompt_text, run_nav, DeepLink};
pub use super::palette_fixtures::default_catalog;
pub use super::palette_rank::{
    rank, App, Command, LocalCommand, RankOptions, RankRow, RowKind,
};
pub use super::palette_render::{body_html, row_aria_label, row_html};
pub use super::palette_score::parse_query;

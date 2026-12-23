//! Pure Rust core boundary for General Bots Office rendering.
//!
//! This crate deliberately has no dependencies: every type here is plain Rust
//! (`std` only) so the same code compiles natively and to
//! `wasm32-unknown-unknown`. It owns:
//!
//! * named, checked unit conversions ([`units`]);
//! * the versioned portable display list ([`display_list`]);
//! * deterministic, pinned text shaping and grapheme segmentation ([`text`]);
//! * the bounded worksheet viewport ([`viewport`]);
//! * static slide scene composition ([`scene`]);
//! * constrained document pagination ([`pagination`]);
//! * Project Gantt geometry ([`gantt`]);
//! * the bounded native/WASM bridge protocol ([`bridge`]);
//! * semantic-first native/browser preview comparison ([`compare`]);
//! * deterministic hand-authored fixtures ([`fixture`]).
//!
//! Original document bytes never enter this crate. Rendering produces a
//! display list separate from any source edit; preview failures cannot mutate
//! source bytes because no source mutator exists here.

pub mod bridge;
pub mod compare;
pub mod display_list;
pub mod fixture;
pub mod gantt;
pub mod pagination;
pub mod scene;
pub mod text;
pub mod units;
pub mod viewport;

#[cfg(target_arch = "wasm32")]
pub mod wasm;

/// Version of the portable display-list record schema.
pub const SCHEMA_VERSION: u32 = 1;

/// Crate version string included in render environment records.
pub const RENDERER_VERSION: &str = concat!("botooxml/", env!("CARGO_PKG_VERSION"));

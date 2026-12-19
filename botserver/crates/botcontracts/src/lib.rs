//! Stable contracts shared across General Bots processes and roles.
//!
//! The crate deliberately depends only on focused contract crates and
//! `serde`/`serde_json`: no database pool, HTTP router, provider SDK or
//! document engine belongs in a contract boundary. Concrete implementations
//! live in `botscale` and the application crates; the existing single-process
//! behavior remains the reference adapter behind these traits.

pub use botcontracts_ai as ai;
pub use botcontracts_auth as auth;
pub use botcontracts_events as events;
pub use botcontracts_storage as storage;

pub mod build;
pub mod capacity;
pub mod cell;
pub mod cluster;
pub mod compat;
pub mod dispatch;
pub mod jobs;
pub mod placement;
pub mod roles;
pub mod run;
pub mod ui;

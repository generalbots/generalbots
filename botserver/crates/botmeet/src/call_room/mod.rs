//! Calls hosted by a meet room or channel (#3151).
//!
//! Builds on the messaging model from #3149/#3150: a call belongs to a
//! conversation, one call is active per room, joining is decided by a join
//! policy, guests with a signed link wait in a lobby, and recording exists only
//! when a recorder is configured and consent was given.

pub mod link;
pub mod recording;
pub mod routes;
pub mod routes_recording;
pub mod schema;
pub mod store;
pub mod store_history;
pub mod store_lifecycle;
pub mod types;
pub mod waiting;

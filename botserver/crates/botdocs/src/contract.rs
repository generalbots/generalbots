//! Focused Docs state contract re-export (#4558).
//!
//! Handlers can depend on `botcontracts-storage` for storage, authorization
//! and event publication instead of the full botcore/AppState. The existing
//! `state::DocState` remains the local adapter and is unchanged.

pub use botcontracts_storage::{
    Authorization, DocsState, DocumentStorage, EventPublisher, ObjectVersion, Scope,
    StoredDocument,
};

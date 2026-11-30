//! Process-wide meeting service.
//!
//! [`MeetingService`] keeps live rooms in memory. Every handler used to build
//! its own instance, so a room created by one request was invisible to the
//! next (#3045-#3048): the create response carried a room id, but the rooms
//! list and the join call each looked at an empty map.
//!
//! The service has no per-request state beyond that map (plus the shared
//! [`AppState`] handle), so one instance per process is the correct scope.

use super::*;
use std::sync::OnceLock;

static SHARED: OnceLock<Arc<MeetingService>> = OnceLock::new();

/// Returns the process-wide meeting service, creating it on first use.
///
/// The `AppState` captured on first use is the same process-wide handle every
/// request receives, so no request can bind the service to a foreign state.
pub fn shared_meeting_service(state: &Arc<AppState>) -> Arc<MeetingService> {
    SHARED
        .get_or_init(|| {
            Arc::new(MeetingService::new(
                state.clone(),
                Arc::new(DefaultTranscriptionService),
            ))
        })
        .clone()
}

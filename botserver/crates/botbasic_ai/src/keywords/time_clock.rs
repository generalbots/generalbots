use botbasic_types::BasicRuntime;
use bottimeclock::TimeClockRequest;
use botbasic_types::UserSession;
use log::trace;
use rhai::{Dynamic, Engine};

use std::sync::Arc;

/// HR time clock BASIC keywords for issue #623.
///
/// Provides: CLOCK IN, CLOCK OUT.
pub fn register_time_clock_keywords(
    state: Arc<dyn BasicRuntime>,
    user: UserSession,
    engine: &mut Engine,
) {
    register_clock_in(state.clone(), user.clone(), engine);
    register_clock_out(state, user, engine);
}

fn register_clock_in(
    state: Arc<dyn BasicRuntime>,
    _user: UserSession,
    engine: &mut Engine,
) {
    let _state_clone = state;

    if let Err(e) = engine
        .register_custom_syntax(["CLOCK", "IN"], false, move |_context, _inputs| {
            trace!("CLOCK IN");
            Ok(serde_json_to_dynamic(&TimeClockRequest::clock_in()))
        })
    {
        log::error!("valid CLOCK IN syntax failed: {e}");
    }
}

fn register_clock_out(
    state: Arc<dyn BasicRuntime>,
    _user: UserSession,
    engine: &mut Engine,
) {
    let _state_clone = state;

    if let Err(e) = engine
        .register_custom_syntax(["CLOCK", "OUT"], false, move |_context, _inputs| {
            trace!("CLOCK OUT");
            Ok(serde_json_to_dynamic(&TimeClockRequest::clock_out()))
        })
    {
        log::error!("valid CLOCK OUT syntax failed: {e}");
    }
}

fn serde_json_to_dynamic<T: serde::Serialize>(value: &T) -> Dynamic {
    match serde_json::to_value(value) {
        Ok(json) => Dynamic::from(json.to_string()),
        Err(e) => {
            log::error!("time-clock request serialization failed: {e}");
            Dynamic::UNIT
        }
    }
}

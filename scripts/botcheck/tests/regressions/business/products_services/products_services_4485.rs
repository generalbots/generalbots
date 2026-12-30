//! Offline Rust botcheck regression for issue #4485.
//!
//! Executes the shipped Plan modules inside QuickJS with a minimal DOM that
//! models direct open, desktop late script injection, close/reopen cycles and
//! two simultaneous windows. No JavaScript test file or Node runtime is used.

#[cfg(test)]
#[path = "products_services_4485/mounted_plan_desktop_windows_and_states.rs"]
mod mounted_plan_desktop_windows_and_states;


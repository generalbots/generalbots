//! Offline Rust botcheck regression for issue #4340.
//!
//! Reads the shipped Vibe pipeline and UI sources and exercises the stage
//! state model in Rust. It never starts Node, a browser or the server.

#[cfg(test)]
#[path = "vibe_pipeline/deploy_fixture_fails_publish_and_skips_dependents.rs"]
mod deploy_fixture_fails_publish_and_skips_dependents;


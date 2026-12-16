//! Offline Rust ports of the #3363/#3370/#3372/#3373 UI regression files.
//! Every check reads the shipped frontend/server sources and reimplements the
//! relevant DOM/VM state machines in Rust; no node/python process is spawned.

#[cfg(test)]
mod ui_tests_batch_23;

fn main() {}

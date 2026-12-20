//! Converted feature test module (was `ui-tests-batch-23` / `src/bin/ui_tests_batch_23/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of the #3363/#3370/#3372/#3373 UI regression files.
//! Every check reads the shipped frontend/server sources and reimplements the
//! relevant DOM/VM state machines in Rust; no node/python process is spawned.

#[cfg(test)]
#[path = "mod.rs"]
mod folder_impl_src;

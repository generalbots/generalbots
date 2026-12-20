//! Converted feature test module (was `ui-tests-batch-129` / `src/bin/ui_tests_batch_129/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 129).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 993-1000):
//!   - botui/ui/suite/tests/webtest-slides-large/01_sources.js
//!   - botui/ui/suite/tests/webtest-slides-large/02_sandbox.js
//!   - botui/ui/suite/tests/webtest-slides-large/10_media.js
//!   - botui/ui/suite/tests/webtest-slides-large/11_writes.js
//!   - botui/ui/suite/tests/webtest-slides-large/12_render.js
//!   - botui/ui/suite/tests/webtest-slides-large/13_delta_vm.js
//!   - botui/ui/suite/tests/webtest-slides-large/14_static_deferred.js
//!   - botui/ui/suite/tests/webtest-slides-masters.js
//!
//! The JavaScript suites execute shipped modules inside a Node `vm` sandbox.
//! These ports use std/regex/serde_json only and never spawn Node/Python or a
//! JS VM. Runtime assertions are mirrored by pure-Rust fixture models plus
//! static source contracts against the shipped modules; vm/DOM execution
//! remains a reported gap. Adapters that diverged from the original JS
//! assertions (03_canvas.js geometry parser, 04_events.js signature, insert
//! dialog module split) are documented in their modules.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "slides_large_sources.rs"]
pub mod slides_large_sources;

#[cfg(test)]
#[path = "slides_large_sandbox.rs"]
pub mod slides_large_sandbox;

#[cfg(test)]
#[path = "slides_large_media.rs"]
pub mod slides_large_media;

#[cfg(test)]
#[path = "slides_large_writes.rs"]
pub mod slides_large_writes;

#[cfg(test)]
#[path = "slides_large_render.rs"]
pub mod slides_large_render;

#[cfg(test)]
#[path = "slides_delta_model.rs"]
pub mod slides_delta_model;

#[cfg(test)]
#[path = "slides_large_delta_vm.rs"]
pub mod slides_large_delta_vm;

#[cfg(test)]
#[path = "slides_large_static_deferred.rs"]
pub mod slides_large_static_deferred;

#[cfg(test)]
#[path = "slides_masters_entry.rs"]
pub mod slides_masters_entry;


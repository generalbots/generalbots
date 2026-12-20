//! Converted feature test module (was `ui-tests-batch-20` / `src/bin/ui_tests_batch_20/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline UI regression batch 20 (pending lines 153-160):
//! 3379_taskbar_close_all, 3402_tax_sped, 3410_slides_anim_persist,
//! 3422_3423_shared_ui, 3433_docs_page_numbers, 3457_vibe_projects,
//! 3464_3465_selection_chat and 3467_canvas_storage.
//!
//! These tests use only std, regex and serde_json. They read the committed
//! sources and reimplement the DOM/VM/file behaviours in Rust instead of
//! spawning node or python. Add assertions and fixtures mirrored from the
//! JavaScript tests; live/browser-only gaps are noted in the module docs.

#[cfg(test)]
#[path = "mod.rs"]
mod folder_impl_src;

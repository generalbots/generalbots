//! Rust port of pending UI tests 217-224:
//!   - issue_3491_offline.js — keyboard-first terminal tabs/find/live/disconnect
//!   - issue_3492_offline.js — Preview host-selection browsing and fallbacks
//!   - issue_3493_offline.js — Memory review, cancel/forget/recheck contract
//!   - issue_3494_offline.js — Drive move picker/undo and Drive-scoped Chat
//!   - issue_3495_offline.js — Editor diff navigation and per-tab caret memory
//!   - issue_3497_offline.js — Browser navigation/embed failure/Chat context
//!   - issue_3498_offline.js — Canvas snap/group/layers/v3 codec
//!   - issue_3499_offline.js — Database typed diff row editor and atomic save

#[cfg(test)]
#[path = "ui_tests_batch_28/mod.rs"]
mod batch;

fn main() {
    println!("ui-tests-batch-28: run with `cargo test --bin ui-tests-batch-28`");
}

//! Rust port of botcheck pending UI tests batch 33.
//!
//! Mapped JS files:
//!   * botui/ui/suite/tests/issue_3551_offline.js  -> issue3551.rs
//!   * botui/ui/suite/tests/issue_3552_offline.js  -> issue3552.rs
//!   * botui/ui/suite/tests/issue_3553_offline.js  -> issue3553.rs
//!   * botui/ui/suite/tests/issue_3554_offline.js  -> issue3554.rs
//!   * botui/ui/suite/tests/issue_3555_offline.js  -> issue3555.rs
//!   * botui/ui/suite/tests/issue_3598_offline.js  -> issue3598.rs
//!   * botui/ui/suite/tests/issue_3612_offline.js  -> issue3612.rs
//!   * botui/ui/suite/tests/issue_3614_offline.js  -> issue3614.rs + issue3614_flows.rs
//!
//! The JavaScript VM/DOM fixtures are reimplemented as small Rust models with
//! the same inputs and assertions; source checks still pin the shipped modules.
//! Gaps: no JavaScript engine is executed, so runtime-only regressions inside
//! the shipped JS that are not mirrored by a model assertion require the
//! legacy node runner or a future QuickJS backend.

#[cfg(test)]
#[path = "ui_tests_batch_33/common.rs"]
mod common;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3551.rs"]
mod issue3551;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3552.rs"]
mod issue3552;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3553.rs"]
mod issue3553;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3554.rs"]
mod issue3554;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3554_retail.rs"]
mod issue3554_retail;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3554_banking.rs"]
mod issue3554_banking;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3555.rs"]
mod issue3555;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3598.rs"]
mod issue3598;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3612.rs"]
mod issue3612;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3614.rs"]
mod issue3614;
#[cfg(test)]
#[path = "ui_tests_batch_33/issue3614_flows.rs"]
mod issue3614_flows;

fn main() {
    println!("ui-tests-batch-33: run with --test to execute the ported offline assertions");
}

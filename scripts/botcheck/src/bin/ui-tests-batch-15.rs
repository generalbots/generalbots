//! Rust port of the Calendar UI regression tests from `pending.txt` lines 113-120.
//!
//! Ported files:
//!   * botui/ui/suite/calendar/tests/2950_calendar_invites_test.js
//!   * botui/ui/suite/calendar/tests/3156_calendar_parity_test.js
//!   * botui/ui/suite/calendar/tests/3156_calendar_select_test.js
//!   * botui/ui/suite/calendar/tests/3212_calendar_rsvp_test.js
//!   * botui/ui/suite/calendar/tests/3463_calendar_direct_test.js
//!   * botui/ui/suite/calendar/tests/3510_calendar_free_slots_test.js
//!   * botui/ui/suite/calendar/tests/3752_calendar_mobile_live.js
//!   * botui/ui/suite/calendar/tests/3752_calendar_mobile_test.js
//!
//! The JavaScript suites load shipped browser modules into a Node vm. This port
//! reimplements the relevant DOM/VM/fetch/file behaviour in Rust so the tests
//! stay offline and spawn neither node nor python. The live Chromium geometry
//! checks in 3752_calendar_mobile_live.js have static/controller equivalents
//! here; real browser layout measurement is reported as a porting gap.

use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "ui_tests_batch_15/calendar_core.rs"]
mod calendar_core;
use calendar_core::*;

#[path = "ui_tests_batch_15/calendar_invites.rs"]
mod calendar_invites;
use calendar_invites::*;

#[path = "ui_tests_batch_15/calendar_select.rs"]
mod calendar_select;
use calendar_select::*;

#[path = "ui_tests_batch_15/calendar_slots.rs"]
mod calendar_slots;
use calendar_slots::*;

#[path = "ui_tests_batch_15/calendar_dom.rs"]
mod calendar_dom;
use calendar_dom::*;

#[cfg(test)]
#[path = "ui_tests_batch_15/tests_a.rs"]
mod tests_a;

#[cfg(test)]
#[path = "ui_tests_batch_15/tests_b.rs"]
mod tests_b;

#[cfg(test)]
#[path = "ui_tests_batch_15/tests_c.rs"]
mod tests_c;

fn main() {
    println!(
        "ui-tests-batch-15 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-15"
    );
}

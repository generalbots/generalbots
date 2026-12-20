//! The one-release `config.csv` import shim (#3240, epic #3233).
//!
//! `config.csv` is no longer a configuration source. The importer runs at most
//! once per bot: it reads the file, copies every key a Settings screen now owns
//! into the settings store, reports every other key with its owner and reason,
//! and records that the file was imported. The next scan sees the marker and
//! writes nothing.
//!
//! - [`mapping`] — the `key -> owner` table and the lookup.
//! - [`mapping_rows`] — the table data.
//! - [`plan`] — parse a `config.csv` document into imported/reported rows.
//! - [`apply`] — write a plan into the settings store, idempotently.
//! - [`import_once`] — the Drive entry point used by the monitor.

mod apply;
mod import_once;
mod mapping;
mod mapping_rows;
mod plan;
#[cfg(test)]
pub(crate) mod retirement_guard;

#[cfg(test)]
#[path = "mapping_tests.rs"]
mod mapping_tests;

#[cfg(test)]
#[path = "plan_tests.rs"]
mod plan_tests;

#[cfg(test)]
#[path = "apply_tests.rs"]
mod apply_tests;

#[cfg(test)]
#[path = "import_once_tests.rs"]
mod import_once_tests;

#[cfg(test)]
#[path = "guard_tests.rs"]
mod guard_tests;

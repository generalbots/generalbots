//! Converted feature test module (was `ui-tests-batch-10` / `src/bin/ui_tests_batch_10/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline botui test helpers assigned in batch 10.
//!
//! Mapped JS sources:
//!   * botui/tests/lib/apps_dom.js
//!   * botui/tests/lib/browser_contract.cjs
//!   * botui/tests/lib/browser_contract_selftest.cjs
//!   * botui/tests/lib/campaigns_harness.js
//!   * botui/tests/lib/catalog_live_probe.js
//!   * botui/tests/lib/cdp_client.cjs
//!   * botui/tests/lib/cdp_page.cjs
//!   * botui/tests/lib/cdp_ws.cjs
//!
//! The tests reimplement the DOM sandbox, CDP HTTP/WebSocket wire protocol,
//! page driver, campaign fixture and catalog probe in Rust (std + regex +
//! serde_json) and never spawn node/python.

#[cfg(test)]
#[path = "common.rs"]
pub mod common;
#[cfg(test)]
#[path = "common_tests.rs"]
pub mod common_tests;

#[cfg(test)]
#[path = "apps_dom.rs"]
pub mod apps_dom;
#[cfg(test)]
#[path = "apps_dom_doc.rs"]
pub mod apps_dom_doc;
#[cfg(test)]
#[path = "apps_dom_tests.rs"]
pub mod apps_dom_tests;

#[cfg(test)]
#[path = "cdp_ws.rs"]
pub mod cdp_ws;
#[cfg(test)]
#[path = "cdp_ws_tests.rs"]
pub mod cdp_ws_tests;

#[cfg(test)]
#[path = "cdp_client.rs"]
pub mod cdp_client;
#[cfg(test)]
#[path = "cdp_client_tests.rs"]
pub mod cdp_client_tests;
#[cfg(test)]
#[path = "cdp_client_ws_tests.rs"]
pub mod cdp_client_ws_tests;

#[cfg(test)]
#[path = "cdp_page.rs"]
pub mod cdp_page;
#[cfg(test)]
#[path = "cdp_page_scripts.rs"]
pub mod cdp_page_scripts;
#[cfg(test)]
#[path = "cdp_page_tests.rs"]
pub mod cdp_page_tests;
#[cfg(test)]
#[path = "cdp_page_tests_more.rs"]
pub mod cdp_page_tests_more;

#[cfg(test)]
#[path = "browser_contract.rs"]
pub mod browser_contract;
#[cfg(test)]
#[path = "browser_contract_tests.rs"]
pub mod browser_contract_tests;

#[cfg(test)]
#[path = "browser_contract_selftest.rs"]
pub mod browser_contract_selftest;

#[cfg(test)]
#[path = "campaigns_harness.rs"]
pub mod campaigns_harness;
#[cfg(test)]
#[path = "campaigns_harness_tests.rs"]
pub mod campaigns_harness_tests;

#[cfg(test)]
#[path = "catalog_live_probe.rs"]
pub mod catalog_live_probe;
#[cfg(test)]
#[path = "catalog_live_probe_tests.rs"]
pub mod catalog_live_probe_tests;


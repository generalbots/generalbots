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
#[path = "ui_tests_batch_10/common.rs"]
mod common;
#[cfg(test)]
#[path = "ui_tests_batch_10/common_tests.rs"]
mod common_tests;

#[cfg(test)]
#[path = "ui_tests_batch_10/apps_dom.rs"]
mod apps_dom;
#[cfg(test)]
#[path = "ui_tests_batch_10/apps_dom_doc.rs"]
mod apps_dom_doc;
#[cfg(test)]
#[path = "ui_tests_batch_10/apps_dom_tests.rs"]
mod apps_dom_tests;

#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_ws.rs"]
mod cdp_ws;
#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_ws_tests.rs"]
mod cdp_ws_tests;

#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_client.rs"]
mod cdp_client;
#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_client_tests.rs"]
mod cdp_client_tests;
#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_client_ws_tests.rs"]
mod cdp_client_ws_tests;

#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_page.rs"]
mod cdp_page;
#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_page_scripts.rs"]
mod cdp_page_scripts;
#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_page_tests.rs"]
mod cdp_page_tests;
#[cfg(test)]
#[path = "ui_tests_batch_10/cdp_page_tests_more.rs"]
mod cdp_page_tests_more;

#[cfg(test)]
#[path = "ui_tests_batch_10/browser_contract.rs"]
mod browser_contract;
#[cfg(test)]
#[path = "ui_tests_batch_10/browser_contract_tests.rs"]
mod browser_contract_tests;

#[cfg(test)]
#[path = "ui_tests_batch_10/browser_contract_selftest.rs"]
mod browser_contract_selftest;

#[cfg(test)]
#[path = "ui_tests_batch_10/campaigns_harness.rs"]
mod campaigns_harness;
#[cfg(test)]
#[path = "ui_tests_batch_10/campaigns_harness_tests.rs"]
mod campaigns_harness_tests;

#[cfg(test)]
#[path = "ui_tests_batch_10/catalog_live_probe.rs"]
mod catalog_live_probe;
#[cfg(test)]
#[path = "ui_tests_batch_10/catalog_live_probe_tests.rs"]
mod catalog_live_probe_tests;

fn main() {
    println!(
        "ui-tests-batch-10: Rust tests porting eight botui test helpers \
         (run the #[cfg(test)] suite with the tools feature)"
    );
}

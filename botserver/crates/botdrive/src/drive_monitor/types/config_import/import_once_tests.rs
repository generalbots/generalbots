//! The shim speaks once per bot per process (#3240).
//!
//! The monitor calls [`first_time`] on every scan of a bot that still has a
//! `config.csv`. It has to answer "no" afterwards, otherwise the boot-time
//! `already imported` line repeats every few seconds and operators learn to
//! ignore it.

use super::import_once::first_time;

#[test]
fn the_first_call_reports_and_every_later_call_does_not() {
    let key = "test-bucket/first-time-bot";
    assert!(first_time(key), "the first scan reports the bot");
    assert!(!first_time(key), "the second scan must stay silent");
    assert!(!first_time(key), "and so must every scan after it");
}

#[test]
fn two_bots_are_tracked_separately() {
    // `bucket/bot` is the key, so one tenant's import cannot silence another's.
    assert!(first_time("test-bucket/bot-a"));
    assert!(first_time("test-bucket/bot-b"));
    assert!(!first_time("test-bucket/bot-a"));
}

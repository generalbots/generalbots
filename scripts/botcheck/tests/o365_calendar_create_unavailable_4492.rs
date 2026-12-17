//! Offline O365 calendar creation availability contract for issue #4492.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect("O365 source file")
}

#[test]
fn unsupported_calendar_write_is_not_exposed_or_sent() {
    let html = read("botui/ui/suite/o365/o365.html");
    let js = read("botui/ui/suite/o365/o365.js");
    assert!(html.contains("data-i18n=\"o365-calendar-create-unavailable\""));
    assert!(html.contains("role=\"status\" aria-live=\"polite\""));
    for dead_entry in ["show-create-meeting", "create-meeting", "meeting-modal", "meeting-subject"] {
        assert!(!html.contains(dead_entry), "the UI still exposes {dead_entry}");
        assert!(!js.contains(dead_entry), "the client still handles {dead_entry}");
    }
    // The calendar tab must still load its events. Only a read without
    // request options is allowed, and no other call site may use this route.
    let read_call = "apiCall('/api/o365/calendar')";
    assert!(js.contains(read_call), "calendar must still load events");
    assert_eq!(js.matches("/api/o365/calendar").count(), 1, "unexpected calendar request");

    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/apps.ftl"));
        assert!(catalog.contains("o365-calendar-create-unavailable = "), "missing {locale} explanation");
        assert!(catalog.contains("o365-create-meeting = "), "existing {locale} O365 catalog entry was removed");
    }
}

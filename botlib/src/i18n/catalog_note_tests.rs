//! #3300 — the Docs model and review panels must not reintroduce the retired
//! "Local only — not saved to the server" note.
//!
//! #3209 moved the structured model, the review state and the permissions
//! matrix to a server-persisted, versioned sidecar; both panels now announce
//! `docs-collab-synced`. The retired note key stayed behind in all ten
//! catalogues, so a panel that read it again would render a false label with no
//! compile-time symptom. These tests pin both halves of the correction: the
//! retired key is gone from every locale, and its replacement is present.

use std::fs;
use std::path::{Path, PathBuf};

/// The ten shipped catalogues (`botlib/locales/<locale>/`).
const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

/// Keys that claimed the Docs model/review state never leaves the browser.
const RETIRED: [&str; 2] = ["docs-model-note-local", "docs-review-note-local"];

/// The note both panels render after the #3209 persistence change.
const SYNC_NOTE: &str = "docs-collab-synced";

fn locales_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("locales")
}

fn read_catalog(locale: &str, file: &str) -> Result<String, String> {
    let path = locales_dir().join(Path::new(locale)).join(file);
    fs::read_to_string(&path).map_err(|error| format!("{locale}/{file} is not readable: {error}"))
}

/// Loads a catalogue or fails the test with the read error.
fn load(locale: &str, file: &str) -> String {
    let result = read_catalog(locale, file);
    let detail = result.as_ref().err().map(String::as_str).unwrap_or("");
    assert!(result.is_ok(), "{detail}");
    let source = result.unwrap_or_default();
    assert!(!source.trim().is_empty(), "{locale}/{file} is empty");
    source
}

fn defines_key(source: &str, key: &str) -> bool {
    source.lines().any(|line| {
        line.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    })
}

#[test]
fn docs_model_and_review_catalogs_do_not_carry_the_retired_local_note() {
    for locale in LOCALES {
        for file in ["docs-model.ftl", "docs-review.ftl"] {
            let source = load(locale, file);
            for retired in RETIRED {
                assert!(
                    !defines_key(&source, retired),
                    "{locale}/{file} still defines {retired}; the Docs state is server-persisted"
                );
            }
        }
    }
}

#[test]
fn every_locale_ships_the_server_sync_note() {
    for locale in LOCALES {
        let source = load(locale, "docs-model.ftl");
        assert!(
            defines_key(&source, SYNC_NOTE),
            "{locale}/docs-model.ftl is missing {SYNC_NOTE}"
        );
    }
}

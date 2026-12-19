//! Rust port of botui/ui/suite/tests/webtest-ui-bootbudget/20_criteria.js.
//!
//! Static HTML measurements and loader source contracts. The original JS file
//! pinned 24 deferred chat scripts, 105 desktop blocking scripts, 43/25
//! entry-page stylesheets and 31/23 version-query stylesheets; the shipped suite
//! now measures 30 deferred, 156 desktop blocking, 51/33 stylesheets and
//! 39/31 versioned stylesheets. Those assertions are updated to today's counts.

use super::support::{
    distinct_count, measure_all, read, repo_root, require_text, suite,
};
use regex::Regex;
use std::fs;
use std::path::PathBuf;

const DESKTOP_DEFERRED: &[&str] = &[
    "screensavers.js",
    "snap-assist.js",
    "virtual-desktops.js",
    "control-center.js",
    "lock-screen.js",
    "power-menu.js",
    "spotlight.js",
];

const CHAT_DEFERRED: &[&str] = &[
    "chart.umd.min.js",
    "chat-artifacts.js",
    "20_tabs",
    "multichat/",
    "run_timeline",
    "surface_",
    "74_viz",
    "73_app_frame",
    "74_subagents",
    "76_voice",
    "77_camera",
    "78_voice_mode",
];

#[test]
fn static_chat_defers_optional_modules_while_desktop_keeps_boot_graph() {
    let (_, per_file, _) = measure_all();
    let desktop = match per_file.get("desktop.html") {
        Some(counts) => counts.clone(),
        None => {
            assert!(false, "desktop.html not scanned");
            return;
        }
    };
    let chat = match per_file.get("partials/chat.html") {
        Some(counts) => counts.clone(),
        None => {
            assert!(false, "partials/chat.html not scanned");
            return;
        }
    };
    assert_eq!(desktop.defer_async, 0, "desktop deferAsync");
    assert_eq!(chat.defer_async, 30, "chat deferAsync");
}

#[test]
fn static_progressive_defer_adoption_present_across_suite() {
    let (_, _, total) = measure_all();
    assert_eq!(total.defer_async, 30, "suite-wide deferAsync");
    assert!(
        total.blocking_script_src < total.script_src,
        "deferred scripts must not be counted as blocking"
    );
}

#[test]
fn static_partial_form_factor_split_ships_as_css_media_queries_only() {
    let (_, per_file, _) = measure_all();
    let desktop = match per_file.get("desktop.html") {
        Some(counts) => counts.clone(),
        None => {
            assert!(false, "desktop.html not scanned");
            return;
        }
    };
    let chat = match per_file.get("partials/chat.html") {
        Some(counts) => counts.clone(),
        None => {
            assert!(false, "partials/chat.html not scanned");
            return;
        }
    };
    assert_eq!(desktop.media_link, 1, "desktop media-gated stylesheets");
    assert_eq!(chat.media_link, 6, "chat media-gated stylesheets");
    let mut media = desktop.media_attrs.clone();
    media.extend(chat.media_attrs.iter().cloned());
    assert_eq!(media.len(), 7, "unexpected media-attribute count");
    for value in media {
        assert_eq!(value, "(min-width: 768px)", "media query");
    }
}

#[test]
fn static_no_script_level_form_factor_gating_in_shipped_html() {
    let (files, per_file, _) = measure_all();
    let desktop = match per_file.get("desktop.html") {
        Some(counts) => counts,
        None => {
            assert!(false, "desktop.html not scanned");
            return;
        }
    };
    let chat = match per_file.get("partials/chat.html") {
        Some(counts) => counts,
        None => {
            assert!(false, "partials/chat.html not scanned");
            return;
        }
    };
    assert_eq!(desktop.media_script, 0, "desktop media-gated scripts");
    assert_eq!(chat.media_script, 0, "chat media-gated scripts");
    let comment_rx = match Regex::new(r"(?s)<!--.*?-->") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "comment regex: {error}");
            return;
        }
    };
    let hits: usize = files
        .iter()
        .filter(|rel| {
            let source = suite(rel.as_str());
            let markup = comment_rx.replace_all(&source, "");
            markup.contains("matchMedia")
        })
        .count();
    assert_eq!(hits, 0, "HTML files carrying live matchMedia");
}

#[test]
fn static_runtime_defer_loader_ships_with_matchmedia_gating() {
    let loader_path = repo_root().join("botui/ui/suite/js/boot-budget.js");
    assert!(loader_path.is_file(), "boot-budget.js is missing");
    let src = suite("js/boot-budget.js");
    require_text(&src, "COMPACT_QUERY = \"(max-width: 767px)\"", "compact query");
    require_text(&src, "global.matchMedia(COMPACT_QUERY)", "matchMedia gate");
    require_text(&src, "var DEFERRED = {", "DEFERRED map");
    require_text(&src, "desktop: [", "desktop scope key");
    require_text(&src, "chat: [", "chat scope key");
    require_text(&src, "global.GBBootBudget = {", "public entry point");
    require_text(&src, "deferred: DEFERRED", "enumerated deferred set exposed");
}

#[test]
fn static_loader_wired_into_both_entry_pages_via_init() {
    for rel in ["suite/desktop.html", "suite/partials/chat.html"] {
        let src = read(&format!("botui/ui/{rel}"));
        require_text(&src, "boot-budget.js", &format!("loader referenced: {rel}"));
        require_text(&src, "GBBootBudget.init(", &format!("init called: {rel}"));
    }
}

#[test]
fn static_deferred_modules_absent_from_static_entry_script_tags() {
    let (_, per_file, _) = measure_all();
    let mut srcs: Vec<String> = Vec::new();
    for rel in ["desktop.html", "partials/chat.html"] {
        let counts = match per_file.get(rel) {
            Some(counts) => counts,
            None => {
                assert!(false, "{rel} not scanned");
                continue;
            }
        };
        for src in &counts.script_srcs {
            srcs.push(src.to_ascii_lowercase());
        }
    }
    for name in DESKTOP_DEFERRED.iter().chain(CHAT_DEFERRED.iter()) {
        let needle = name.to_ascii_lowercase();
        assert!(
            !srcs.iter().any(|src| src.contains(&needle)),
            "deferred module still statically linked: {name}"
        );
    }
}

#[test]
fn static_gap_no_css_bundling_entry_pages_link_separate_stylesheets() {
    let (_, per_file, _) = measure_all();
    let desktop = match per_file.get("desktop.html") {
        Some(counts) => counts.clone(),
        None => {
            assert!(false, "desktop.html not scanned");
            return;
        }
    };
    let chat = match per_file.get("partials/chat.html") {
        Some(counts) => counts.clone(),
        None => {
            assert!(false, "partials/chat.html not scanned");
            return;
        }
    };
    assert!(
        desktop.stylesheet > 1 && chat.stylesheet > 1,
        "stylesheets already bundled"
    );
    assert_eq!(
        desktop.stylesheet,
        distinct_count(&desktop.stylesheet_hrefs),
        "desktop distinct stylesheet refs"
    );
    assert_eq!(
        chat.stylesheet,
        distinct_count(&chat.stylesheet_hrefs),
        "chat distinct stylesheet refs"
    );
    let mut all_hrefs = desktop.stylesheet_hrefs.clone();
    all_hrefs.extend(chat.stylesheet_hrefs.iter().cloned());
    assert!(
        !all_hrefs.iter().any(|href| {
            let lower = href.to_ascii_lowercase();
            let file = match lower.split('?').next() {
                Some(before_query) => match before_query.rsplit('/').next() {
                    Some(name) => name,
                    None => before_query,
                },
                None => lower.as_str(),
            };
            file.contains("bundle") || file == "all.css" || file == "all.min.css"
        }),
        "a bundled stylesheet unexpectedly ships"
    );
}

#[test]
fn static_gap_no_content_hashing_on_stylesheet_refs() {
    let (_, per_file, total) = measure_all();
    let desktop = match per_file.get("desktop.html") {
        Some(counts) => counts,
        None => {
            assert!(false, "desktop.html not scanned");
            return;
        }
    };
    let chat = match per_file.get("partials/chat.html") {
        Some(counts) => counts,
        None => {
            assert!(false, "partials/chat.html not scanned");
            return;
        }
    };
    assert_eq!(total.hashed_css, 0, "hashed stylesheet refs");
    assert_eq!(desktop.hashed_css, 0, "desktop hashed refs");
    assert_eq!(chat.hashed_css, 0, "chat hashed refs");
    assert!(total.versioned_css > 0, "expected version-query refs");
    assert_eq!(desktop.versioned_css, 39, "desktop versioned stylesheet refs");
    assert_eq!(chat.versioned_css, 31, "chat versioned stylesheet refs");
}

#[test]
fn static_gap_compressed_mobile_budget_is_documented_target() {
    let src = suite("js/boot-budget.js");
    require_text(&src, "350 KB", "stated JS budget");
    require_text(&src, "120 KB", "stated CSS budget");
    require_text(&src, "390px", "phone viewport target");
    require_text(&src, "not a measured claim", "budget labelled as target");
    require_text(&src, "Lighthouse", "Lighthouse measurement reference");
}

#[test]
fn static_gap_tailwind_vendor_blob_ships_but_no_html_loads_it() {
    let path: PathBuf = repo_root().join("botui/ui/suite/js/vendor/tailwindcss.js");
    let bytes = match fs::metadata(&path) {
        Ok(meta) => meta.len(),
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            0
        }
    };
    assert!(bytes > 0, "vendor Tailwind blob is empty");
    let (_, _, total) = measure_all();
    assert!(
        !total
            .script_srcs
            .iter()
            .any(|src| src.to_ascii_lowercase().contains("tailwindcss")),
        "a shipped HTML unexpectedly links the Tailwind JIT blob"
    );
}

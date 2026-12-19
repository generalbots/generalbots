//! Offline Rust regression for #4453 — Research keeps expanded Sources
//! readable on compact layouts and preserves the active answer and selection.
//!
//! Static repository checks run by the Rust `botcheck` package:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test research_mobile_4453`.

use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN",
];

const NEW_KEYS: [&str; 2] = ["research-close-sources", "research-sources-unavailable"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = repo_root().join(relative);
    let text = fs::read_to_string(&path).map_err(|error| {
        std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
    })?;
    Ok(text)
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "{label}: missing `{needle}`"
    );
}

#[test]
fn expanded_sources_follow_the_research_container_not_the_viewport(
) -> Result<(), Box<dyn std::error::Error>> {
    let results = read_repo("botui/ui/suite/research/research-results.css")?;
    let inline_results = read_repo("botui/ui/suite/research/research-inline-results.css")?;
    let responsive = read_repo("botui/ui/suite/research/research-responsive.css")?;
    let inline_responsive =
        read_repo("botui/ui/suite/research/research-inline-responsive.css")?;

    for css in [&results, &inline_results] {
        assert_contains(css, "min-width: 0;", "sources panel can shrink");
        assert_contains(css, "max-width: 100%;", "sources panel stays inside its column");
        assert_contains(css, "overflow: hidden;", "sources panel clips long content");
        assert_contains(css, "min-height: 0;", "sources panel can shrink vertically");
        assert_contains(
            css,
            "width: min(480px, 100%);",
            "expanded width uses the available Research container width",
        );
        assert_contains(
            css,
            "overflow-wrap: anywhere;",
            "long source text wraps inside the panel",
        );
        assert_contains(
            css,
            "overscroll-behavior: contain;",
            "the source list owns its scroll",
        );
    }

    assert_contains(
        &results,
        "container-type: inline-size;",
        "Research container is a size query container",
    );
    assert_contains(
        &results,
        "container-name: research-shell;",
        "Research container exposes its named query surface",
    );
    assert_contains(
        &results,
        "position: relative;",
        "absolute Sources states anchor inside Research",
    );
    assert!(
        !results.contains("min(480px, 42vw)"),
        "expanded width must not be derived from the viewport"
    );
    assert_contains(
        &results,
        "min-width: 0;",
        "source detail flex children can shrink",
    );
    assert_contains(
        &results,
        "word-break: break-word;",
        "long source titles and identifiers wrap",
    );
    assert_contains(
        &results,
        "overscroll-behavior: contain;",
        "source list scroll stays inside the pane",
    );
    assert_contains(
        &results,
        "touch-action: pan-y pinch-zoom;",
        "source list supports touch scrolling",
    );
    assert_contains(
        &results,
        "box-shadow: var(--id-focus);",
        "sources controls keep the focus token",
    );
    assert_contains(
        &inline_results,
        "width: min(480px, 100%);",
        "inline bundle agrees on expanded width",
    );
    assert!(
        !inline_results.contains("top: 60px;"),
        "inline responsive sources panel no longer uses a viewport offset"
    );

    for css in [&responsive, &inline_responsive] {
        assert_contains(
            css,
            "@container research-shell (max-width: 1024px)",
            "sources overlay follows the app container",
        );
        assert_contains(
            css,
            "@container research-shell (max-width: 768px)",
            "compact Sources state follows the app container",
        );
        assert_contains(
            css,
            ".sources-panel,\n    .sources-panel.is-expanded {",
            "expanded and compact panel widths share one rule",
        );
        assert_contains(css, "inset: 0;", "expanded compact panel fills the reading area");
        assert_contains(
            css,
            "width: 100%;",
            "compact Sources panel takes the available reading width",
        );
        assert_contains(
            css,
            "max-block-size: min(100%, calc(var(--gb-vv-height, 100dvh) - var(--gb-vv-top, 0px)));",
            "Sources panel stays reachable while the software keyboard is open",
        );
        assert_contains(
            css,
            ".gb-window-narrow #research-app .sources-panel",
            "phone-width suite window inside a wider desktop is covered",
        );
        assert_contains(
            css,
            "min-inline-size: 44px;",
            "compact source controls keep a 44px touch target",
        );
        assert_contains(
            css,
            "min-block-size: 44px;",
            "compact source controls keep a 44px touch height",
        );
        assert_contains(css, "@media (max-width: 1024px)", "responsive fallback remains");
    }

    Ok(())
}

#[test]
fn panel_content_and_error_text_stay_inside_the_panel(
) -> Result<(), Box<dyn std::error::Error>> {
    let pins_css = read_repo("botui/ui/suite/research/research-pins.css")?;
    assert_contains(
        &pins_css,
        "flex: 0 0 auto;",
        "pinned and status regions keep their natural block size",
    );
    assert_contains(
        &pins_css,
        "max-block-size: 35%;",
        "pinned sources do not crowd out the scrollable source list",
    );
    assert_contains(
        &pins_css,
        "overflow-y: auto;",
        "pinned list can scroll independently when height is short",
    );
    assert_contains(
        &pins_css,
        "min-inline-size: 0;",
        "pinned rows can shrink inside the panel",
    );
    assert_contains(
        &pins_css,
        "white-space: normal;",
        "pin controls wrap long localized labels",
    );
    assert_contains(
        &pins_css,
        "overflow-wrap: anywhere;",
        "pin controls and error text wrap inside the panel",
    );
    assert_contains(
        &pins_css,
        "max-inline-size: calc(100% - 24px);",
        "status text respects panel padding",
    );
    assert_contains(
        &pins_css,
        "box-shadow: var(--id-focus);",
        "pin and card focus states use the focus token",
    );
    Ok(())
}

#[test]
fn sources_state_close_reopen_and_focus_after_swap_are_consistent(
) -> Result<(), Box<dyn std::error::Error>> {
    let html = read_repo("botui/ui/suite/research/research.html")?;
    let inline = read_repo("botui/ui/suite/research/research-inline.js")?;
    let pins = read_repo("botui/ui/suite/research/research-pins.js")?;

    assert_contains(
        &html,
        "data-i18n-aria-label=\"research-close-sources\"",
        "Close Sources has a localized accessible name",
    );
    assert_contains(
        &html,
        "data-i18n-title=\"research-close-sources\"",
        "Close Sources has a localized title",
    );
    assert_contains(&html, "aria-label=\"Close Sources\"", "existing source string stays");

    assert_contains(&inline, "function syncSourcesPanel(open, expanded)", "panel state owner exists");
    assert_contains(&inline, "sourcesPanel.classList.remove(\"hidden\");", "open reveals the panel");
    assert_contains(
        &inline,
        "sourcesPanel.classList.toggle(\"is-expanded\", Boolean(expanded));",
        "expanded state is synchronized",
    );
    assert_contains(&inline, "sourcesPanel.classList.add(\"hidden\");", "close hides the panel");
    assert_contains(
        &inline,
        "sourcesPanel.classList.remove(\"is-expanded\");",
        "close clears the expanded state",
    );
    assert_contains(
        &inline,
        "viewAll.setAttribute(\"aria-expanded\", open && expanded ? \"true\" : \"false\");",
        "View All Sources exposes expanded state",
    );
    assert_contains(&inline, "sourcesPanel.setAttribute(\"inert\", \"\");", "hidden panel cannot take focus");
    assert_contains(&inline, "sourcesPanel.removeAttribute(\"inert\");", "visible panel is focusable");
    assert_contains(&inline, "closeSourcesPanel();", "Close Sources uses the shared state transition");
    assert_contains(
        &inline,
        "openSourcesPanel({ expanded: true });",
        "View All Sources expands the panel",
    );
    assert_contains(
        &inline,
        "if (sourcesView === \"search\" && sourcesListHasCards()) return;",
        "reopening a search answer does not replace its citation order",
    );
    assert_contains(&inline, "sourcesPanel.querySelector(`[data-source=\"${sourceNum}\"]`)", "citation mapping stays");
    assert_contains(&pins, "function closeOverlaySources()", "overlay return path exists");
    assert_contains(
        &pins,
        "window.GBResearchSources.close({ restoreFocus: false });",
        "return closes the overlay without stealing focus",
    );
    assert_contains(&pins, "reading.source = citation.dataset ? citation.dataset.source : null;", "return remembers the selected citation");
    assert_contains(&pins, "const fresh = document.querySelector('#main-results .citation", "return can re-focus a fresh citation after a swap");
    assert_contains(&pins, "function restoreSourcesFocus(targetId)", "source list focus restoration exists");
    assert_contains(&pins, "document.addEventListener(\"htmx:beforeSwap\"", "focus state is captured before swaps");
    assert_contains(
        &pins,
        "if (!saved || saved.type === \"none\" || !panel || panel.classList.contains(\"hidden\")) return;",
        "a hidden panel never takes focus after a swap",
    );
    assert_contains(
        &pins,
        "if (panel && targetId === \"main-results\") {",
        "sources-list swaps do not reopen a hidden panel",
    );
    assert_contains(
        &pins,
        "setStatus(t(\"research-sources-unavailable\", \"Could not load sources.\"), \"error\");",
        "a denied or failed source read reports inline",
    );
    assert_contains(&pins, "function sourcesFailedFrom(event)", "source fetch failures are detected");
    assert_contains(&pins, "source-detail-card", "pins decorate swapped source cards");
    Ok(())
}

#[test]
fn all_locale_catalogs_define_the_new_sources_keys(
) -> Result<(), Box<dyn std::error::Error>> {
    for locale in LOCALES {
        let catalog = read_repo(&format!("botlib/locales/{locale}/ui-productivity.ftl"))?;
        for key in NEW_KEYS {
            let prefix = format!("{key} = ");
            let Some(line) = catalog.lines().find(|line| line.starts_with(&prefix)) else {
                panic!("{locale} catalog missing `{key}`");
            };
            let value = line[prefix.len()..].trim();
            assert!(!value.is_empty(), "{locale} `{key}` has an empty translation");
        }
    }
    Ok(())
}

//! Offline regression for #4502: a narrow Mail window inside a wide desktop
//! shell must own its single grid track instead of inheriting the shared
//! viewport-wide two-track panel layout from
//! `css/desktop/windows-partials/05_panels.css`.
//!
//! The test loads both stylesheets in the desktop load order, resolves the
//! CSS cascade (media queries, container queries and selector specificity)
//! for `.mail-layout`, and records the computed tracks and rendered widths
//! at 360, 550, 560, 719, 720 and 721 CSS px.

#[path = "mail_narrow_desktop_support/mod.rs"]
mod mail_narrow_4502;

use mail_narrow_4502::{
    load_cascade, nav_width, resolve_property, rule_has, tracks,
};
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?)
}

fn read(root: &Path, relative: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(root.join(relative))?)
}

#[test]
fn compact_mail_layout_owns_its_column_with_desktop_stylesheet(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = root()?;
    let suite_root = root.join("botui/ui/suite");
    let panels = read(
        &root,
        "botui/ui/suite/css/desktop/windows-partials/05_panels.css",
    )?;
    assert!(
        panels.contains("--gb-panel-nav-w: clamp(208px, 20%, 280px);"),
        "desktop rail width token stays the shared clamp"
    );
    assert!(
        panels.contains("grid-template-columns: var(--gb-panel-nav-w) minmax(0, 1fr);"),
        "desktop panel contract still owns the expanded rail"
    );
    let rules = load_cascade(
        &suite_root,
        &["css/desktop/windows.css", "mail/mail.css"],
    )?;

    for width in [360.0, 550.0, 560.0, 719.0, 720.0] {
        for collapsed in [false, true] {
            let resolved = resolve_property(&rules, width, collapsed, "grid-template-columns");
            let Some((selector, grid)) = resolved else {
                assert!(false, "no grid-template-columns resolved at {width}px");
                continue;
            };
            assert_eq!(
                grid, "minmax(0, 1fr)",
                "compact {width}px window (collapsed={collapsed}) must not inherit the desktop rail track; winner was {selector}"
            );
            assert!(
                selector.contains("#mailTplSlot1"),
                "compact rule must outrank the desktop panel selector: {selector}"
            );
            let Some(computed) = tracks(&grid, width) else {
                assert!(false, "unexpected compact grid: {grid}");
                continue;
            };
            assert_eq!(computed, vec![width], "compact tracks at {width}px");
            assert_eq!(
                computed.iter().sum::<f64>(),
                width,
                "main fills the full compact container at {width}px"
            );
        }
    }

    for width in [721.0, 800.0, 1100.0, 1400.0] {
        let resolved = resolve_property(&rules, width, false, "grid-template-columns");
        let Some((_, grid)) = resolved else {
            assert!(false, "no expanded grid at {width}px");
            continue;
        };
        assert_eq!(
            grid, "var(--gb-panel-nav-w) minmax(0, 1fr)",
            "wide expanded window keeps the shared rail track at {width}px"
        );
        let Some(computed) = tracks(&grid, width) else {
            assert!(false, "unexpected expanded grid: {grid}");
            continue;
        };
        assert_eq!(
            computed,
            vec![nav_width(width), width - nav_width(width)],
            "wide expanded tracks at {width}px"
        );
    }

    for width in [800.0, 1100.0, 1400.0] {
        let resolved = resolve_property(&rules, width, true, "grid-template-columns");
        let Some((_, grid)) = resolved else {
            assert!(false, "no collapsed grid at {width}px");
            continue;
        };
        assert_eq!(
            grid, "52px minmax(0, 1fr)",
            "wide collapsed window keeps the 52px rail at {width}px"
        );
        let Some(computed) = tracks(&grid, width) else {
            assert!(false, "unexpected collapsed grid: {grid}");
            continue;
        };
        assert_eq!(computed, vec![52.0, width - 52.0]);
    }
    Ok(())
}

#[test]
fn compact_toolbar_targets_containment_and_locales() -> Result<(), Box<dyn std::error::Error>> {
    let root = root()?;
    let suite_root = root.join("botui/ui/suite");
    let rules = load_cascade(&suite_root, &["mail/mail.css"])?;
    let shell = Some("mail-shell");

    assert!(
        rule_has(
            &rules,
            shell,
            None,
            "#mailTplSlot1 .mail-layout",
            "grid-template-columns",
            "minmax(0, 1fr)",
        ),
        "compact container owns the single grid track"
    );
    assert!(
        rule_has(
            &rules,
            shell,
            None,
            ".mail-toolbar .mail-toolbar-actions .icon-btn",
            "inline-size",
            "44px",
        ),
        "density, reading pane, refresh and help keep 44px targets through 720px"
    );
    assert!(
        rule_has(
            &rules,
            shell,
            None,
            ".mail-toolbar .search-box .btn-icon",
            "block-size",
            "44px",
        ),
        "search filter toggle keeps a 44px target through 720px"
    );
    assert!(
        rule_has(
            &rules,
            shell,
            None,
            ".mail-toolbar .search-box",
            "flex-basis",
            "100%",
        ) && rule_has(
            &rules,
            shell,
            None,
            ".mail-toolbar .search-box",
            "min-block-size",
            "44px",
        ),
        "search owns a full-width usable row"
    );
    assert!(
        rule_has(
            &rules,
            shell,
            None,
            ".mail-toolbar .mail-mobile-actions",
            "order",
            "2",
        ) && rule_has(
            &rules,
            shell,
            None,
            ".mail-toolbar .mail-mobile-actions",
            "margin-inline-start",
            "auto",
        ),
        "drawer toggle stays pinned inside the toolbar"
    );
    assert!(
        rule_has(
            &rules,
            shell,
            None,
            ".mail-toolbar .mail-current",
            "min-inline-size",
            "0",
        ),
        "mailbox title can shrink in a narrow Portuguese or English toolbar"
    );
    assert!(
        rule_has(
            &rules,
            None,
            Some("max-width: 720px"),
            "#mailTplSlot1 .mail-layout",
            "grid-template-columns",
            "minmax(0, 1fr)",
        ),
        "viewport fallback also keeps the compact single column"
    );

    let layout = read(&root, "botui/ui/suite/mail/mail-layout.js")?;
    let keys = [
        "mail-placeholder-search-emails",
        "search-filters",
        "mail-density-compact",
        "mail-density-toggle",
        "mail-reading-pane-hide",
        "mail-refresh",
        "mail-shortcuts-title",
    ];
    for key in keys {
        assert!(
            layout.contains(key),
            "toolbar control must keep its catalogue key: {key}"
        );
    }
    for locale in ["en", "pt-BR"] {
        let email = read(&root, &format!("botlib/locales/{locale}/email.ftl"))?;
        for key in keys {
            if key == "search-filters" {
                continue;
            }
            assert!(
                email
                    .lines()
                    .any(|line| line.trim_start().starts_with(&format!("{key} ="))),
                "{locale} email.ftl misses {key}"
            );
        }
        let shell_catalog = read(&root, &format!("botlib/locales/{locale}/ui-shell.ftl"))?;
        assert!(
            shell_catalog
                .lines()
                .any(|line| line.trim_start().starts_with("search-filters =")),
            "{locale} ui-shell.ftl misses search-filters"
        );
    }
    Ok(())
}

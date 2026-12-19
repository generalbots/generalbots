use crate::apps_ui::batch_34::folder_root::support::{has_ftl_key, is_match, line_count, read_locale_catalog, read_rel, require, LOCALES};
use std::path::Path;

fn require_no_cdn_or_colors(label: &str, source: &str) -> Result<(), String> {
    require(!is_match(source, r"https?://")?, format!("{label} must not load a CDN"))?;
    require(!is_match(source, r"(?i)#[0-9a-f]{3,8}\b")?, format!("{label} must not add hex colours"))?;
    require(!is_match(source, r"(?i)rgba?\(")?, format!("{label} must not add rgb colours"))?;
    Ok(())
}

fn require_order(html: &str, first: &str, second: &str, label: &str) -> Result<(), String> {
    let a = html.find(first).ok_or_else(|| format!("{label}: missing {first}"))?;
    let b = html.find(second).ok_or_else(|| format!("{label}: missing {second}"))?;
    require(a < b, format!("{label}: {first} must load before {second}"))
}

fn require_locale_keys(root: &Path, keys: &[&str], label: &str) -> Result<(), String> {
    for locale in LOCALES {
        let catalog = read_locale_catalog(root, locale)?;
        for key in keys {
            require(
                has_ftl_key(&catalog, key)?,
                format!("{locale} misses {key} ({label})"),
            )?;
        }
    }
    Ok(())
}

pub fn run_3659_shared_static(root: &Path) -> Result<(), String> {
    for rel in [
        "botui/ui/suite/js/toolbar-command.js",
        "botui/ui/suite/js/toolbar-overflow.js",
    ] {
        let source = read_rel(root, rel)?;
        require_no_cdn_or_colors(rel, &source)?;
        require(line_count(&source) < 450, format!("{rel} has {} lines", line_count(&source)))?;
    }
    let docs = read_rel(root, "botui/ui/suite/docs/docs.html")?;
    require(docs.contains("/suite/js/toolbar-command.js"), "docs loads toolbar-command")?;
    require_order(&docs, "/suite/js/toolbar-command.js", "/suite/js/toolbar-overflow.js", "docs")?;
    require_order(&docs, "/suite/js/toolbar-overflow.js", "/suite/docs/modules/18_toolbar_overflow.js", "docs")?;
    let slides = read_rel(root, "botui/ui/suite/slides/slides.html")?;
    require(slides.contains("/suite/js/toolbar-command.js"), "slides loads toolbar-command")?;
    require_order(&slides, "/suite/js/toolbar-command.js", "/suite/js/toolbar-overflow.js", "slides")?;
    require_order(&slides, "/suite/js/toolbar-overflow.js", "/suite/slides/modules/08_toolbar_overflow.js", "slides")?;

    let docs_css = read_rel(root, "botui/ui/suite/docs/docs-mobile.css")?;
    let slides_css = read_rel(root, "botui/ui/suite/slides/slides.css")?;
    let btn = r"\.toolbar-overflow-btn\s*\{\s*min-width:\s*44px;\s*min-height:\s*44px;";
    let item = r"\.toolbar-overflow-menu \.tb-overflow-item\s*\{[^}]*min-height:\s*44px;";
    require(is_match(&docs_css, btn)? && is_match(&docs_css, item)?, "docs 44px targets preserved")?;
    require(is_match(&slides_css, btn)? && is_match(&slides_css, item)?, "slides 44px targets preserved")?;

    require_locale_keys(
        root,
        &[
            "docs-overflow-more",
            "docs-overflow-empty",
            "slides-overflow-more",
            "slides-overflow-empty",
            "toolbar-overflow-command",
        ],
        "shared overflow",
    )?;
    Ok(())
}

pub fn run_3659_sheet_static(root: &Path) -> Result<(), String> {
    let html = read_rel(root, "botui/ui/suite/sheet/sheet.html")?;
    require(html.contains("/suite/js/toolbar-command.js"), "sheet loads toolbar-command")?;
    require_order(&html, "/suite/js/toolbar-command.js", "/suite/js/toolbar-overflow.js", "sheet")?;
    require_order(&html, "/suite/js/toolbar-overflow.js", "/suite/sheet/sheet-inline/04_toolbar_overflow.js", "sheet")?;
    for rel in [
        "botui/ui/suite/js/toolbar-command.js",
        "botui/ui/suite/js/toolbar-overflow.js",
        "botui/ui/suite/sheet/sheet-inline/04_toolbar_overflow.js",
    ] {
        let source = read_rel(root, rel)?;
        require(line_count(&source) < 450, format!("{rel} has {} lines", line_count(&source)))?;
    }
    let adapter = read_rel(root, "botui/ui/suite/sheet/sheet-inline/04_toolbar_overflow.js")?;
    require(is_match(&adapter, r"typePanel:\s*true")?, "type panel stays behind flag")?;
    require_locale_keys(root, &["sheet-overflow-more", "sheet-overflow-empty"], "sheet overflow")?;
    Ok(())
}

pub fn run_3659_xrm_static(root: &Path) -> Result<(), String> {
    let html = read_rel(root, "botui/ui/suite/xrm/xrm.html")?;
    require(html.contains("/suite/js/toolbar-command.js"), "xrm loads toolbar-command")?;
    require_order(&html, "/suite/js/toolbar-command.js", "/suite/js/toolbar-overflow.js", "xrm")?;
    require_order(&html, "/suite/js/toolbar-overflow.js", "/suite/xrm/toolbar-overflow.js", "xrm")?;
    for rel in [
        "botui/ui/suite/js/toolbar-command.js",
        "botui/ui/suite/js/toolbar-overflow.js",
        "botui/ui/suite/xrm/toolbar-overflow.js",
    ] {
        let source = read_rel(root, rel)?;
        require(line_count(&source) < 450, format!("{rel} has {} lines", line_count(&source)))?;
    }
    require_locale_keys(root, &["xrm-overflow-more", "xrm-overflow-empty"], "xrm overflow")?;
    Ok(())
}

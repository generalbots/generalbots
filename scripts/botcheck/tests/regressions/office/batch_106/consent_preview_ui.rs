use super::support::{between, forbid_text, locale_catalog, require_text, LOCALES};
use regex::Regex;

const CARD: &str = "botui/ui/suite/chat/modules/40_consent_cards.js";
const GATE: &str = "botserver/src/core/bot/consent_gate.rs";

#[test]
fn consent_preview_renders_text_only_status_region_with_mirrored_caps() {
    let src = super::support::read(CARD);

    require_text(
        &src,
        "function buildPreview(preview) {",
        "buildPreview renderer is shipped",
    );
    require_text(
        &src,
        "function buildCard(req) {",
        "consent card builder is shipped",
    );
    require_text(
        &src,
        "window.GBBuildConsentCard = buildCard;",
        "card builder hook is shipped",
    );
    require_text(
        &src,
        "var PREVIEW_MAX_ROWS = 10, PREVIEW_VALUE_CHARS = 80;",
        "client preview caps are shipped",
    );

    let preview = between(
        &src,
        "  function buildPreview(preview) {",
        "  function buildCard(req) {",
        "preview span",
    );

    require_text(
        &preview,
        "document.createElement(\"div\")",
        "renderer creates DOM nodes",
    );
    require_text(
        &preview,
        "region.className = \"gb-consent-preview\"",
        "gb-consent-preview region is built",
    );
    require_text(
        &preview,
        "region.setAttribute(\"role\", \"status\")",
        "region has role=status",
    );
    require_text(
        &preview,
        "region.setAttribute(\"aria-live\", \"polite\")",
        "region has aria-live=polite",
    );

    require_text(&preview, "title.textContent =", "preview title uses textContent");
    require_text(
        &preview,
        "line.textContent =",
        "affected-count line uses textContent",
    );
    require_text(&preview, "row.textContent =", "preview row uses textContent");
    require_text(
        &preview,
        "region.appendChild(row)",
        "rows are appended to the region",
    );
    forbid_text(
        &preview,
        "innerHTML",
        "consent preview must build rows via textContent only",
    );

    require_text(
        &preview,
        "preview.entries.slice(0, PREVIEW_MAX_ROWS)",
        "entries are capped client-side",
    );
    require_text(
        &src,
        "PREVIEW_VALUE_CHARS - 1",
        "values are truncated client-side",
    );
    let server = super::support::read(GATE);
    require_text(
        &server,
        "const PREVIEW_MAX_ENTRIES: usize = 10;",
        "server entry cap is shipped",
    );
    require_text(
        &server,
        "const PREVIEW_VALUE_CHARS: usize = 80;",
        "server value cap is shipped",
    );

    require_text(
        &preview,
        "if (!preview || typeof preview !== \"object\") return null;",
        "absent preview yields no region",
    );
    require_text(
        &preview,
        "if (!rows.length && (count === undefined || count === null)) return null;",
        "empty preview yields no region",
    );

    let card = between(
        &src,
        "  function buildCard(req) {",
        "window.GBBuildConsentCard = buildCard;",
        "card span",
    );
    require_text(
        &card,
        "var previewRegion = buildPreview(req.preview);",
        "card builds the optional preview",
    );
    require_text(
        &card,
        "if (previewRegion) card.insertBefore(previewRegion, risk);",
        "card inserts preview only when present",
    );
}

#[test]
fn consent_preview_affected_count_key_ships_in_all_catalogs() {
    let src = super::support::read(CARD);

    require_text(
        &src,
        "function buildPreview(preview) {",
        "buildPreview renderer is shipped",
    );
    require_text(
        &src,
        "function t(k, fb, params) {",
        "renderer defines the translation helper",
    );
    require_text(
        &src,
        "var text = typeof gbT === \"function\" ? gbT(k, fb, params) : fb;",
        "renderer routes labels through gbT",
    );
    require_text(
        &src,
        "title.textContent = t(\"chat-preview\", \"Preview\");",
        "preview title label uses gbT",
    );
    require_text(
        &src,
        "line.textContent = t(\"chat-consent-affected-count\", \"Affected records\") + \": \" + count;",
        "affected-count label uses gbT",
    );

    let pattern = r"(?m)^chat-consent-affected-count\s*=\s*(\S.*)$";
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    let mut values: Vec<String> = Vec::new();
    for loc in LOCALES {
        let rel = format!("botlib/locales/{loc}/ui-chat.ftl");
        let catalog = locale_catalog(loc, "ui-chat.ftl");
        assert!(!catalog.is_empty(), "{rel} must be a non-empty catalog");
        require_text(
            &catalog,
            "chat-consent-affected-count = ",
            &format!("{rel} must define chat-consent-affected-count"),
        );
        let captured = rx.captures(&catalog);
        let value = match captured {
            Some(caps) => match caps.get(1) {
                Some(m) => m.as_str().trim().to_string(),
                None => String::new(),
            },
            None => String::new(),
        };
        assert!(
            !value.is_empty(),
            "{rel} key must have a non-empty value on its own line"
        );
        values.push(value);
    }
    assert_eq!(values.len(), 8, "all 8 catalogs must be checked");

    let mut distinct: Vec<&str> = Vec::new();
    for value in &values {
        if !distinct.iter().any(|seen| *seen == value.as_str()) {
            distinct.push(value.as_str());
        }
    }
    assert!(
        distinct.len() >= 2,
        "catalogs must carry per-locale translations, found <{}>",
        values.join(" | ")
    );
}

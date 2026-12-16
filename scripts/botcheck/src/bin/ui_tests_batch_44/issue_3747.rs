use super::support::{
    block_at, declaration, matches, px, ranked, read, regex, suite,
};
use std::collections::{BTreeMap, BTreeSet};

struct Blocks {
    map: BTreeMap<(String, String), Option<String>>,
}

impl Blocks {
    fn build() -> Self {
        let css = suite("drive/styles/drive-mobile.css");
        let sidebar_css = suite("drive/styles/explorer-sidebar.css");
        let variants = [("narrow window", ".gb-window-narrow "), ("phone viewport", "")];
        let selectors: &[(&str, &str)] = &[
            ("strip", ".drive-top-tabs"),
            ("tab", ".drive-top-tabs .top-tab"),
            ("focus", ".drive-top-tabs .top-tab:focus-visible"),
            ("toolbar", ".drive-toolbar"),
            ("left", ".drive-toolbar-left"),
            ("breadcrumb", ".drive-breadcrumb"),
            ("crumb", ".breadcrumb-item"),
            ("right", ".drive-toolbar-right"),
            ("rightButton", ".drive-toolbar-right .btn-icon,"),
            ("center", ".drive-toolbar-center"),
            ("searchBox", ".drive-toolbar .search-box,"),
            ("searchInput", ".drive-toolbar .search-box input,"),
            ("shortcut", ".drive-search-kbd"),
        ];
        let mut map = BTreeMap::new();
        for (variant, prefix) in variants {
            for (key, selector) in selectors {
                let full = format!("{prefix}#drive-app {selector}");
                map.insert(
                    (variant.to_string(), key.to_string()),
                    block_at(&css, &full),
                );
            }
            let sidebar_selector = format!(
                "{prefix}#drive-app .drive-sidebar:not([data-drive-sidebar=\"overlay\"])"
            );
            map.insert(
                (variant.to_string(), "sidebar".to_string()),
                block_at(&sidebar_css, &sidebar_selector),
            );
        }
        Self { map }
    }

    fn option(&self, variant: &str, key: &str) -> Option<String> {
        self.map
            .get(&(variant.to_string(), key.to_string()))
            .cloned()
            .flatten()
    }

    fn get(&self, variant: &str, key: &str) -> String {
        self.option(variant, key).unwrap_or_default()
    }
}

fn assert_re(text: &str, pattern: &str, label: &str) {
    assert!(matches(text, pattern), "{label}: missing /{pattern}/ in {text:?}");
}

#[test]
fn narrow_strip_tabs_and_sidebar_rail_contract() {
    let blocks = Blocks::build();
    for variant in ["narrow window", "phone viewport"] {
        let label = format!("[{variant}] ");
        let strip = blocks.option(variant, "strip");
        assert!(strip.is_some(), "{label}strip rule exists");
        let strip = strip.unwrap_or_default();
        assert_re(&strip, r"flex-wrap\s*:\s*nowrap", &format!("{label}tabs one row"));
        assert_re(&strip, r"overflow-x\s*:\s*auto", &format!("{label}strip scrolls x"));
        assert_re(&strip, r"overflow-y\s*:\s*hidden", &format!("{label}strip no y scroll"));
        assert_re(&strip, r"max-width\s*:\s*100%", &format!("{label}strip max width"));
        assert!(
            px(&declaration(&strip, "min-height")).unwrap_or(0.0) >= 44.0,
            "{label}strip at least 44px tall"
        );
        let tab = blocks.get(variant, "tab");
        assert_re(&tab, r"flex\s*:\s*0\s+0\s+auto", &format!("{label}tabs never shrink"));
        assert_re(&tab, r"white-space\s*:\s*nowrap", &format!("{label}tab labels one line"));
        assert_re(&tab, r"min-inline-size\s*:\s*max-content", &format!("{label}tab max-content"));
        assert!(
            px(&declaration(&tab, "min-height")).unwrap_or(0.0) >= 44.0,
            "{label}tab touch target 44px"
        );
        assert_re(
            &blocks.get(variant, "focus"),
            r"box-shadow\s*:\s*var\(--id-focus\)",
            &format!("{label}focus visible"),
        );
        let sidebar = blocks.get(variant, "sidebar");
        assert!(
            matches(&sidebar, r"width\s*:\s*var\(--drive-sidebar-rail-width\)")
                && !matches(&sidebar, r"display\s*:\s*none"),
            "{label}sidebar becomes icon rail"
        );
    }
}

struct Rect {
    label: String,
    left: f64,
    right: f64,
    top: f64,
    height: f64,
}

fn rects_for(blocks: &Blocks, variant: &str, labels: &[&str]) -> (Vec<Rect>, f64) {
    let tab = blocks.get(variant, "tab");
    let strip = blocks.get(variant, "strip");
    let pad = px(&declaration(&tab, "padding-inline")).unwrap_or(12.0);
    let gap = px(&declaration(&tab, "gap")).unwrap_or(0.0);
    let row_gap = px(&declaration(&strip, "gap")).unwrap_or(0.0);
    let start = px(&declaration(&strip, "padding-inline")).unwrap_or(0.0);
    let height = px(&declaration(&strip, "min-height"))
        .unwrap_or(0.0)
        .max(px(&declaration(&tab, "min-height")).unwrap_or(0.0));
    let mut cursor = start;
    let mut rects = Vec::new();
    for label in labels {
        let char_width = (*label).chars().count() as f64 * 7.2;
        let width = pad * 2.0 + 18.0 + gap + char_width.ceil();
        rects.push(Rect {
            label: (*label).to_string(),
            left: cursor,
            right: cursor + width,
            top: 0.0,
            height,
        });
        cursor += width + row_gap;
    }
    let scroll_width = cursor - row_gap;
    (rects, scroll_width)
}

#[test]
fn tabs_have_44px_targets_never_overlap_and_scroll_when_needed() {
    let blocks = Blocks::build();
    let en = ["Root", "My Files", "Conversations", "Attachments", "Shared", "Public"];
    let pt = [
        "Raiz",
        "Meus arquivos",
        "Conversas",
        "Attachments",
        "Compartilhado",
        "P\u{00fablico}",
    ];
    for viewport in [320.0_f64, 360.0, 390.0] {
        for (locale, labels) in [("en", &en), ("pt-BR", &pt)] {
            for variant in ["narrow window", "phone viewport"] {
                let label = format!("[{variant} {locale} {viewport}px] ");
                let (rects, scroll_width) = rects_for(&blocks, variant, labels);
                for (index, rect) in rects.iter().enumerate() {
                    assert!(rect.height >= 44.0, "{label}{} 44px target", rect.label);
                    assert!(
                        rect.right - rect.left >= 44.0,
                        "{label}{} 44px wide",
                        rect.label
                    );
                    if index == 0 {
                        continue;
                    }
                    let previous = &rects[index - 1];
                    assert!(
                        previous.right <= rect.left,
                        "{label}{} does not overlap {}",
                        previous.label,
                        rect.label
                    );
                    assert_eq!(previous.top, rect.top, "{label}both labels share one row");
                }
                assert!(
                    scroll_width > viewport,
                    "{label}full strip wider than frame ({scroll_width}px)"
                );
            }
        }
    }
}

#[test]
fn search_field_toolbar_actions_and_breadcrumb_geometry() {
    let blocks = Blocks::build();
    for viewport in [320.0_f64, 360.0, 390.0] {
        for variant in ["narrow window", "phone viewport"] {
            let label = format!("[{variant} {viewport}px] ");
            let toolbar = blocks.get(variant, "toolbar");
            let center = blocks.get(variant, "center");
            let search_box = blocks.get(variant, "searchBox");
            let search_input = blocks.get(variant, "searchInput");
            let right = blocks.get(variant, "right");
            let right_button = blocks.get(variant, "rightButton");
            let toolbar_pad = px(&declaration(&toolbar, "padding")).unwrap_or(0.0);
            let center_pad = px(&declaration(&center, "padding")).unwrap_or(0.0);
            let margin = toolbar_pad + center_pad;
            let box_width = viewport - margin * 2.0;
            let input_width = box_width - 2.0;
            assert_re(&toolbar, r"flex-wrap\s*:\s*wrap", &format!("{label}toolbar wraps"));
            assert_re(&center, r"flex\s*:\s*1\s+1\s+100%", &format!("{label}search full row"));
            assert_re(&center, r"min-inline-size\s*:\s*0", &format!("{label}search shrinks"));
            assert_re(&search_box, r"inline-size\s*:\s*100%", &format!("{label}box fills row"));
            assert_re(&search_box, r"max-width\s*:\s*none", &format!("{label}box drops 400px cap"));
            assert_re(&search_box, r"box-sizing\s*:\s*border-box", &format!("{label}box border-box"));
            assert_re(&search_input, r"box-sizing\s*:\s*border-box", &format!("{label}input border-box"));
            assert!(
                px(&declaration(&search_box, "min-height")).unwrap_or(0.0) >= 44.0,
                "{label}search box 44px tall"
            );
            assert!(
                px(&declaration(&search_input, "min-height")).unwrap_or(0.0) >= 44.0,
                "{label}search input 44px tall"
            );
            assert!(
                input_width >= viewport - 24.0,
                "{label}search at least viewport minus margins ({input_width}px)"
            );
            assert!(input_width >= 280.0, "{label}search leaves room to type");
            assert_re(
                &blocks.get(variant, "shortcut"),
                r"display\s*:\s*none",
                &format!("{label}shortcut hidden"),
            );
            assert_re(&right, r"flex-wrap\s*:\s*wrap", &format!("{label}actions wrap"));
            assert!(
                px(&declaration(&right_button, "min-width")).unwrap_or(0.0) >= 44.0
                    && px(&declaration(&right_button, "min-height")).unwrap_or(0.0) >= 44.0,
                "{label}action buttons 44px targets"
            );
        }
    }

    for viewport in [320.0_f64, 360.0] {
        for variant in ["narrow window", "phone viewport"] {
            let label = format!("[{variant} {viewport}px] ");
            let toolbar = blocks.get(variant, "toolbar");
            let left = blocks.get(variant, "left");
            let breadcrumb = blocks.get(variant, "breadcrumb");
            let crumb = blocks.get(variant, "crumb");
            let center = blocks.get(variant, "center");
            let toolbar_pad = px(&declaration(&toolbar, "padding")).unwrap_or(0.0);
            let crumb_pad = px(&declaration(&crumb, "padding-inline")).unwrap_or(0.0);
            let crumb_left = toolbar_pad + px(&declaration(&breadcrumb, "padding-inline")).unwrap_or(0.0);
            let crumb_width = px(&declaration(&crumb, "min-width"))
                .unwrap_or(0.0)
                .max((5.0_f64 * 7.2).ceil() + crumb_pad * 2.0);
            assert_re(&left, r"min-width\s*:\s*0", &format!("{label}left shrinks"));
            assert_re(&breadcrumb, r"overflow-x\s*:\s*auto", &format!("{label}breadcrumb scrolls"));
            assert_re(&left, r"order\s*:\s*1", &format!("{label}breadcrumb first"));
            assert!(
                ranked(&declaration(&center, "order")).unwrap_or(0.0) > 1.0,
                "{label}search after breadcrumb"
            );
            assert!(
                px(&declaration(&crumb, "min-height")).unwrap_or(0.0) >= 44.0,
                "{label}crumb root 44px"
            );
            assert!(
                crumb_left >= 0.0 && crumb_left + crumb_width <= viewport,
                "{label}breadcrumb root inside frame ({crumb_left}..{})",
                crumb_left + crumb_width
            );
            assert_re(&crumb, r"flex\s*:\s*0\s+0\s+auto", &format!("{label}crumb keeps width"));
        }
    }
}

#[test]
fn variants_agree_markup_ids_are_unique_and_scripts_reveal_active_tab() {
    let blocks = Blocks::build();
    for key in [
        "strip",
        "tab",
        "toolbar",
        "left",
        "breadcrumb",
        "crumb",
        "right",
        "center",
        "searchBox",
        "searchInput",
    ] {
        for prop in ["min-height", "flex", "overflow-x", "padding", "box-sizing"] {
            let narrow = declaration(&blocks.get("narrow window", key), prop);
            let phone = declaration(&blocks.get("phone viewport", key), prop);
            if narrow.is_empty() && phone.is_empty() {
                continue;
            }
            assert_eq!(narrow, phone, "both narrow variants agree on {key} {prop}");
        }
    }

    let html = suite("drive/drive.html");
    let ids_re = regex(r#"\sid="([^"]+)""#);
    let ids: Vec<String> = ids_re
        .captures_iter(&html)
        .filter_map(|captures| captures.get(1).map(|value| value.as_str().to_string()))
        .collect();
    let unique: BTreeSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "drive.html has no duplicate ids");
    for id in [
        "tab-branchdrive",
        "tab-myfiles",
        "tab-conversations",
        "tab-attachments",
        "tab-shared",
        "tab-public",
    ] {
        assert!(ids.iter().any(|value| value.as_str() == id), "tab id preserved: {id}");
    }
    for tab in [
        "branchdrive",
        "myfiles",
        "conversations",
        "attachments",
        "shared",
        "public",
    ] {
        assert!(
            html.contains(&format!("data-tab=\"{tab}\"")),
            "data-tab handler preserved: {tab}"
        );
    }
    assert!(html.contains("/suite/drive/drive.css?v=2"), "drive.css cache-busted");
    let drive_css = suite("drive/drive.css");
    assert!(
        drive_css.contains("drive-mobile.css"),
        "drive.css ships mobile layout partial"
    );

    let tabs_js = suite("drive/modules/07_events.js");
    assert_re(&tabs_js, r"function revealActiveTopTab\(\)", "active-tab helper");
    assert_re(
        &tabs_js,
        r#"scrollIntoView\(\{\s*block:\s*"nearest",\s*inline:\s*"nearest"\s*\}\)"#,
        "nearest inline scrolling",
    );
    let click_body = tabs_js
        .find("function bindTopTabs")
        .map(|index| &tabs_js[index..])
        .unwrap_or("");
    let active_at = click_body.find("this.classList.add(\"active\")");
    let reveal_at = click_body.find("revealActiveTopTab();");
    assert!(
        active_at.unwrap_or(usize::MAX) < reveal_at.unwrap_or(0),
        "a tab switch reveals the selected source"
    );
    assert_re(
        &tabs_js,
        r"(?m)revealActiveTopTab\(\);\s*\}\s*$",
        "saved tab revealed on boot",
    );
    let helper_start = tabs_js.find("function revealActiveTopTab").unwrap_or(0);
    let helper_end = tabs_js
        .find("function bindTopTabs")
        .unwrap_or(tabs_js.len());
    let helper = &tabs_js[helper_start..helper_end.max(helper_start)];
    assert!(
        !helper.contains("loadFiles(") && !helper.contains("apiRequest("),
        "reveal helper never dispatches a second listing call"
    );

    let pkg: serde_json::Value =
        serde_json::from_str(&read("botui/package.json")).unwrap_or(serde_json::Value::Null);
    let test_script = pkg
        .get("scripts")
        .and_then(|value| value.get("test"))
        .and_then(|value| value.as_str())
        .unwrap_or("");
    assert!(
        test_script.contains("issue_3747_explorer_mobile_offline.js"),
        "npm test runs the #3747 contract"
    );
}

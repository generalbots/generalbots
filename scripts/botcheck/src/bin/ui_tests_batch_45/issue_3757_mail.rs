use super::support::OrAssert;
use super::support::{css_blocks, matches, norm_ws, regex as regex_fn, repo_root, require_text, suite};
use regex::Captures;
use std::fs;
use std::path::{Path, PathBuf};

fn read_css(path: &Path) -> String {
    if !path.exists() {
        return String::new();
    }
    let text = fs::read_to_string(path).unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); loop {} });
    let import_re = regex_fn(r#"@import\s+url\(\s*["']?([^"')]+)["']?\s*\)\s*;"#);
    import_re
        .replace_all(&text, |caps: &Captures<'_>| {
            let href = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let target = href.split('?').next().unwrap_or(href);
            let resolved = if let Some(rest) = target.strip_prefix("/suite/") {
                repo_root().join("botui/ui/suite").join(rest)
            } else {
                path.parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(target)
            };
            read_css(&resolved)
        })
        .to_string()
}

#[derive(Clone, Debug)]
struct Rule {
    selector: String,
    body: String,
}

fn flatten(source: &str) -> Vec<Rule> {
    let mut out = Vec::new();
    for (selector, body) in css_blocks(source) {
        if selector.starts_with('@') {
            out.extend(flatten(&body));
        } else {
            out.push(Rule { selector, body });
        }
    }
    out
}

fn rules_for(rules: &[Rule], selector: &str) -> Vec<String> {
    rules
        .iter()
        .filter(|rule| {
            rule.selector
                .split(',')
                .any(|part| norm_ws(part) == norm_ws(selector))
        })
        .map(|rule| norm_ws(&rule.body))
        .collect()
}

fn joined(rules: &[Rule], selector: &str) -> String {
    rules_for(rules, selector).join(";")
}

#[test]
fn mail_inbox_height_css_pins_slot_grid_and_scroll_owners() {
    let css_path: PathBuf = repo_root().join("botui/ui/suite/mail/mail.css");
    let css = read_css(&css_path);
    let rules = flatten(&css);

    let slot_rules = {
        let mut list = rules_for(&rules, "[data-gb-window-app=\"mail\"] #mailTplSlot1");
        list.extend(rules_for(
            &rules,
            ":is(.window-body, .window-body-glass) #mailTplSlot1",
        ));
        list
    };
    assert!(!slot_rules.is_empty(), "shipped CSS sizes the Mail window slot");
    let slot = slot_rules.join(";");
    assert!(matches(&slot, r"block-size:\s*100%"), "slot has definite block size");
    assert!(matches(&slot, r"min-block-size:\s*0"), "slot keeps zero block floor");
    assert!(matches(&slot, r"min-inline-size:\s*0"), "slot cannot widen shell");
    assert!(
        !matches(&slot, r"overflow-y:\s*(auto|scroll)"),
        "slot is not itself a scroller"
    );

    let layout_row = joined(&rules, "#mailTplSlot1 > .mail-layout");
    assert!(matches(&layout_row, r"block-size:\s*100%"), "layout row fills slot");
    assert!(matches(&layout_row, r"min-block-size:\s*0"), "layout row can shrink");
    assert!(
        matches(&layout_row, r"grid-template-rows:\s*minmax\(0,\s*1fr\)"),
        "single layout row is minmax(0, 1fr)"
    );
    assert!(
        !matches(&layout_row, r"overflow-y:\s*(auto|scroll)"),
        "layout row is not a scroller"
    );

    let ancestors = [
        (".mail-layout", vec![r"height:\s*100%", r"min-height:\s*0"]),
        (".mail-main", vec![r"display:\s*flex", r"min-height:\s*0"]),
        (".mail-panes", vec![r"min-height:\s*0"]),
    ];
    for (selector, patterns) in ancestors {
        let body = joined(&rules, selector);
        assert!(!body.is_empty(), "{selector} ships a rule");
        for pattern in patterns {
            assert!(matches(&body, pattern), "{selector} keeps {pattern}: {body}");
        }
        assert!(
            !matches(&body, r"overflow-y:\s*(auto|scroll)"),
            "{selector} is not a competing vertical scroll owner"
        );
    }

    let list_rule = format!(
        "{};{}",
        joined(&rules, "#mail-list"),
        joined(&rules, ".mail-panes > #mail-list")
    );
    assert!(
        matches(&list_rule, r"overflow-y:\s*(auto|scroll)"),
        "#mail-list owns list-pane scroll: {list_rule}"
    );
    assert!(matches(&list_rule, r"min-height:\s*0"), "#mail-list can shrink");

    let detail_rule = joined(&rules, ".mail-panes > #mail-content");
    assert!(
        matches(&detail_rule, r"min-height:\s*0"),
        "reader pane can shrink too"
    );
}

#[test]
fn mail_layout_rail_injects_one_list_and_reader_in_the_expected_chain() {
    let rail_js = suite("mail/mail-layout.js");
    require_text(
        &rail_js,
        "inject(\"mailTplSlot1\", rail);",
        "rail injects into the mail slot",
    );
    let start = rail_js
        .find("var rail = [")
        .or_assert("rail string array starts") + "var rail = [".len();
    let end = rail_js[start..]
        .find("].join(\"\\n\");")
        .or_assert("rail string array ends")
        + start;
    let mut html = String::new();
    for line in rail_js[start..end].lines() {
        let trimmed = line.trim().trim_end_matches(',');
        let Some(open) = trimmed.find('\'') else {
            continue;
        };
        let Some(close) = trimmed.rfind('\'') else {
            continue;
        };
        if close <= open {
            continue;
        }
        let piece = &trimmed[open + 1..close];
        html.push_str(&piece.replace("\\'", "'"));
        html.push('\n');
    }
    let markers = [
        "<div class=\"mail-layout\"",
        "<section class=\"mail-main\">",
        "<div class=\"mail-panes",
        "<div id=\"mail-list\"",
        "<div id=\"mail-content\"",
    ];
    let mut last = 0usize;
    for marker in markers {
        let at = html
            .find(marker)
            .unwrap_or_else(|| { assert!(false, "rail markup is missing {marker}"); loop {} });
        assert!(at >= last, "rail markup out of order at {marker}");
        last = at;
    }
    assert_eq!(html.matches("id=\"mail-list\"").count(), 1);
    assert_eq!(html.matches("id=\"mail-content\"").count(), 1);
    assert_eq!(html.matches("class=\"mail-panes").count(), 1);

    // The list and reader are both inside .mail-panes: list closes before the
    // reader pane opens, and the layout closes last.
    let panes_at = html.find("class=\"mail-panes").or_assert("panes");
    let list_at = html.find("id=\"mail-list\"").or_assert("list");
    let content_at = html.find("id=\"mail-content\"").or_assert("reader");
    let panes_close = html[panes_at..]
        .rfind("</div>")
        .map(|offset| panes_at + offset)
        .unwrap_or(html.len());
    assert!(list_at > panes_at && content_at > list_at);
    assert!(
        content_at < panes_close,
        "reader pane is the list's sibling inside .mail-panes"
    );
    let layout_count = html.matches("class=\"mail-layout\"").count();
    assert_eq!(layout_count, 1, "layout has one list pane, not nested copy");
}

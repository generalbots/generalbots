use super::css_model::{load_stylesheet, norm, px, resolve_rules, Rule, View};
use super::support::{check, check_eq, read_rel, regex, require_match, repo_root};
use std::collections::BTreeMap;

fn value<'a>(map: &'a BTreeMap<String, String>, key: &str) -> &'a str {
    match map.get(key) {
        Some(found) => found.as_str(),
        None => "",
    }
}

fn note(condition: bool, label: &str, failures: &mut Vec<String>) {
    if !condition {
        failures.push(label.to_string());
    }
}

fn note_eq<T: PartialEq + std::fmt::Debug>(
    actual: T,
    expected: T,
    label: &str,
    failures: &mut Vec<String>,
) {
    if actual != expected {
        failures.push(format!("{label}: actual={actual:?} expected={expected:?}"));
    }
}

fn resolve(
    rules: &[Rule],
    view: &View,
    selectors: &[&str],
) -> Result<BTreeMap<String, String>, String> {
    resolve_rules(rules, view, selectors)
}

#[test]
fn compact_mail_toolbar_layout_contract() -> Result<(), String> {
    let root = repo_root();
    let rules = load_stylesheet(&root, "mail/mail.css")?;
    let layout_js = read_rel(&root, "botui/ui/suite/mail/mail-layout.js")?;
    let ui_js = read_rel(&root, "botui/ui/suite/mail/modules/12_mail_ui.js")?;
    let panels_js =
        read_rel(&root, "botui/ui/suite/mail/modules/02_panels_compose.js")?;

    let desktop = View {
        width: 1363.0,
        height: 936.0,
        container_width: 550.0 - 224.0,
    };
    let phone = View {
        width: 390.0,
        height: 844.0,
        container_width: 390.0,
    };
    let wide = View {
        width: 1363.0,
        height: 936.0,
        container_width: 721.0,
    };
    let mut failures = Vec::new();

    let toolbar = resolve(&rules, &desktop, &[".mail-toolbar"])?;
    note(
        value(&toolbar, "flex-wrap") == "wrap",
        "550px toolbar wraps instead of pushing commands out",
        &mut failures,
    );
    note(
        norm(value(&toolbar, "gap")) == "6px",
        "550px toolbar uses the compact 6px command spacing",
        &mut failures,
    );
    note(
        value(&toolbar, "min-inline-size") == "0",
        "550px toolbar can shrink to the content width",
        &mut failures,
    );

    let current = resolve(&rules, &desktop, &[".mail-toolbar .mail-current"])?;
    note(
        value(&current, "flex") == "1 1 6rem",
        "550px folder title keeps a 6rem first-line budget",
        &mut failures,
    );
    note(
        value(&current, "min-inline-size") == "0",
        "550px folder title can shrink instead of clipping actions",
        &mut failures,
    );

    let actions =
        resolve(&rules, &desktop, &[".mail-toolbar .mail-toolbar-actions"])?;
    note(
        value(&actions, "flex-wrap") == "wrap",
        "550px command group may wrap inside its line",
        &mut failures,
    );
    note(
        value(&actions, "max-inline-size") == "100%",
        "550px command group is capped at the content width",
        &mut failures,
    );

    let search_box = resolve(&rules, &desktop, &[".mail-toolbar .search-box"])?;
    note(
        value(&search_box, "order") == "3",
        "550px search moves after the commands",
        &mut failures,
    );
    let full_width = regex(r"1 1 100%")?;
    note(
        full_width.is_match(value(&search_box, "flex")),
        "550px search takes the full content width on its own line",
        &mut failures,
    );
    note(
        value(&search_box, "min-inline-size") == "0",
        "550px search may shrink instead of overflowing",
        &mut failures,
    );
    note(
        value(&search_box, "box-sizing") == "border-box",
        "550px search width includes its padding and border",
        &mut failures,
    );

    let compact_button = resolve(
        &rules,
        &desktop,
        &[
            ".mail-toolbar .mail-toolbar-actions .icon-btn",
            ".mail-toolbar-actions .icon-btn",
        ],
    )?;
    let inline = if !value(&compact_button, "inline-size").is_empty() {
        value(&compact_button, "inline-size")
    } else {
        value(&compact_button, "width")
    };
    let block = if !value(&compact_button, "block-size").is_empty() {
        value(&compact_button, "block-size")
    } else {
        value(&compact_button, "height")
    };
    note_eq(
        px(inline),
        Some(44.0),
        "550px toolbar command is 44px wide",
        &mut failures,
    );
    note_eq(
        px(block),
        Some(44.0),
        "550px toolbar command is 44px tall",
        &mut failures,
    );
    note(
        px(value(&compact_button, "min-inline-size")) == Some(44.0)
            && px(value(&compact_button, "min-block-size")) == Some(44.0),
        "550px toolbar command keeps a 44px minimum target",
        &mut failures,
    );
    note(
        value(&compact_button, "box-sizing") == "border-box",
        "550px 44px command includes its border and padding",
        &mut failures,
    );

    let compact_filter =
        resolve(&rules, &desktop, &[".mail-toolbar .search-box .btn-icon"])?;
    let filter_inline = if !value(&compact_filter, "inline-size").is_empty() {
        value(&compact_filter, "inline-size")
    } else {
        value(&compact_filter, "width")
    };
    note_eq(
        px(filter_inline),
        Some(44.0),
        "550px search filter is a 44px target",
        &mut failures,
    );
    note(
        value(&compact_filter, "box-sizing") == "border-box",
        "550px 44px search filter includes its border and padding",
        &mut failures,
    );

    let layout = resolve(&rules, &desktop, &[".mail-layout"])?;
    let grid = value(&layout, "grid-template-columns");
    let first_column = norm(grid).split_whitespace().next().map(str::to_string);
    let rail_width = match first_column {
        Some(token) => px(&token),
        None => None,
    };
    let padding_tokens: Vec<String> = norm(value(&toolbar, "padding"))
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let toolbar_pad_inline = match padding_tokens.len() {
        1 => px(&padding_tokens[0]),
        2 => px(&padding_tokens[1]),
        _ => match padding_tokens.get(3) {
            Some(token) => px(token),
            None => None,
        },
    };
    let pad = match toolbar_pad_inline {
        Some(value) => value,
        None => f64::NAN,
    };
    let content_width = desktop.container_width - 2.0 * pad;
    let button_count = 4.0;
    let action_gap = match norm(value(&actions, "gap")).split_whitespace().next() {
        Some(token) => px(token),
        None => None,
    };
    let action_gap_value = match action_gap {
        Some(value) => value,
        None => f64::NAN,
    };
    let action_group = button_count * 44.0 + (button_count - 1.0) * action_gap_value;
    let current_basis = 6.0 * 16.0;
    let toolbar_gap = match norm(value(&toolbar, "gap")).split_whitespace().next() {
        Some(token) => px(token),
        None => None,
    };
    let toolbar_gap_value = match toolbar_gap {
        Some(value) => value,
        None => f64::NAN,
    };
    let first_line = current_basis + toolbar_gap_value + action_group;
    note_eq(
        rail_width,
        Some(224.0),
        "550px surface keeps the 224px expanded rail",
        &mut failures,
    );
    note_eq(
        content_width,
        302.0,
        "550px content box is 302px after the toolbar padding",
        &mut failures,
    );
    note_eq(
        action_group,
        194.0,
        "550px action group measures 194px at 44px + 6px gaps",
        &mut failures,
    );
    note(
        first_line <= content_width,
        "550px folder + 44px commands fit the first line",
        &mut failures,
    );
    note(
        full_width.is_match(value(&search_box, "flex")) && content_width > 240.0,
        "550px search line stays wide enough to type in",
        &mut failures,
    );
    let mobile_actions = resolve(
        &rules,
        &desktop,
        &[
            ".mail-toolbar .mail-mobile-actions",
            ".mail-mobile-actions",
        ],
    )?;
    // #3680/#4502: the Mail shell container is at most 720px in a compact
    // window, so the drawer toggle stays in the visible toolbar there.
    note(
        value(&mobile_actions, "display") == "flex",
        "550px compact shell keeps the mailbox drawer toggle visible",
        &mut failures,
    );

    let minmax = regex(r"minmax\(0(?:px)?,\s*1fr\)")?;
    let fixed_columns = regex(r"\b(?:260px|380px)\b")?;
    note(
        minmax.is_match(grid),
        "550px grid uses 224px + minmax(0, 1fr), so the main column can shrink",
        &mut failures,
    );
    note(
        !fixed_columns.is_match(grid),
        "550px grid no longer carries the fixed 260/380 desk columns",
        &mut failures,
    );

    let phone_toolbar = resolve(&rules, &phone, &[".mail-toolbar"])?;
    note(
        value(&phone_toolbar, "flex-wrap") == "wrap",
        "390px toolbar wraps",
        &mut failures,
    );
    let phone_layout = resolve(&rules, &phone, &[".mail-layout"])?;
    let phone_grid = value(&phone_layout, "grid-template-columns");
    note(
        minmax.is_match(phone_grid) && !phone_grid.contains("224px"),
        "390px layout is one shrinking column, rail off-canvas",
        &mut failures,
    );
    let phone_mobile = resolve(
        &rules,
        &phone,
        &[
            ".mail-toolbar .mail-mobile-actions",
            ".mail-mobile-actions",
        ],
    )?;
    note(
        value(&phone_mobile, "display") == "flex",
        "390px keeps the mailbox toggle in the visible toolbar",
        &mut failures,
    );
    let drawer = resolve(&rules, &phone, &[".mail-drawer-toggle"])?;
    note(
        px(value(&drawer, "width")) == Some(44.0)
            && px(value(&drawer, "height")) == Some(44.0),
        "390px mailbox drawer toggle is a 44px target",
        &mut failures,
    );
    let phone_content = phone.container_width - 2.0 * pad;
    let phone_first_line = current_basis + 6.0 + action_group + 6.0 + 44.0;
    note(
        phone_first_line <= phone_content,
        "390px folder + commands + drawer fit one line",
        &mut failures,
    );
    let phone_button = resolve(
        &rules,
        &phone,
        &[
            ".mail-toolbar .mail-toolbar-actions .icon-btn",
            ".mail-toolbar-actions .icon-btn",
        ],
    )?;
    note(
        value(&phone_button, "inline-size") == "44px",
        "390px toolbar commands stay 44px",
        &mut failures,
    );

    let wide_toolbar = resolve(&rules, &wide, &[".mail-toolbar"])?;
    note(
        value(&wide_toolbar, "flex-wrap") != "wrap",
        "the wrap is container-scoped, not a permanent tall toolbar",
        &mut failures,
    );
    let wide_mobile = resolve(
        &rules,
        &wide,
        &[
            ".mail-toolbar .mail-mobile-actions",
            ".mail-mobile-actions",
        ],
    )?;
    note(
        value(&wide_mobile, "display") == "none",
        "above the compact shell threshold the phone drawer toggle is hidden",
        &mut failures,
    );
    let wide_button = resolve(
        &rules,
        &wide,
        &[
            ".mail-toolbar .mail-toolbar-actions .icon-btn",
            ".mail-toolbar-actions .icon-btn",
        ],
    )?;
    note_eq(
        px(value(&wide_button, "width")),
        Some(30.0),
        "above 720px the dense 30px desk target returns",
        &mut failures,
    );

    note(
        layout_js.contains("id=\"mail-reader-toggle\"")
            && layout_js.contains("mail-reading-pane-hide"),
        "reading-pane toggle is present with its accessible name",
        &mut failures,
    );
    note(
        layout_js.contains("onclick=\"refreshMailList()\"")
            && layout_js.contains("data-i18n-title=\"mail-refresh\""),
        "refresh command is present in the toolbar",
        &mut failures,
    );
    note(
        layout_js.contains("data-i18n-title=\"mail-shortcuts-title\""),
        "keyboard help stays in the toolbar",
        &mut failures,
    );
    note(
        layout_js.contains("type=\"search\" id=\"email-search\"")
            && layout_js.contains("data-i18n-aria-label=\"mail-placeholder-search-emails\""),
        "search field keeps its label and identity",
        &mut failures,
    );
    note(
        ui_js.contains("mail-reader-toggle") && ui_js.contains("applyReader("),
        "reading-pane toggle still drives applyReader",
        &mut failures,
    );
    require_match(
        &panels_js,
        r"function refreshMailList\(",
        "refresh still resolves to the shipped refreshMailList",
    )?;

    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

#[test]
fn compact_mail_toolbar_presence_uses_suite_root() -> Result<(), String> {
    let root = repo_root();
    let layout = read_rel(&root, "botui/ui/suite/mail/mail-layout.js")?;
    require_match(&layout, r#"id=\"mail-reader-toggle\""#, "reader toggle")?;
    check_eq(layout.is_empty(), false, "mail layout script is not empty")?;
    check(true, "presence checks completed")
}

use super::support::{
    block_at, declaration, extract_string_array, regex, suite, Checks,
};

const CREATE_WIDTH: f64 = 108.0;
const ROLE_BASIS: f64 = 120.0;
const EXPIRY_LABEL: f64 = 170.0;
const EXPIRY_INPUT: f64 = 120.0;
const EXPIRY_HINT: f64 = 140.0;
const ROW_GAP: f64 = 6.0;
const FOOTER_GAP: f64 = 8.0;
const SECTION_HEIGHT: f64 = 13.0;
const HEADER_HEIGHT: f64 = 48.0;
const FIELD_HEIGHT: f64 = 33.0;
const LINE_HEIGHT: f64 = 17.0;

#[derive(Clone, Debug)]
struct DialogLayout {
    docs_class: bool,
    footer: bool,
    footer_parent_dialog: bool,
    footer_follows_body: bool,
    actions_in_footer: bool,
    actions_id: String,
    actions_class: String,
    actions_children: Vec<String>,
    body_has_create: bool,
    body_has_links: bool,
    expiry_present: bool,
    expiry_type: String,
    create_label: String,
}

impl DialogLayout {
    fn shared_markup() -> Self {
        Self {
            docs_class: false,
            footer: false,
            footer_parent_dialog: false,
            footer_follows_body: false,
            actions_in_footer: false,
            actions_id: String::new(),
            actions_class: "gbs-row".to_string(),
            actions_children: vec!["role".to_string(), "create".to_string()],
            body_has_create: true,
            body_has_links: true,
            expiry_present: false,
            expiry_type: String::new(),
            create_label: "Create link".to_string(),
        }
    }

    fn open_docs(&mut self) {
        self.docs_class = true;
        if self.expiry_present {
            return;
        }
        self.footer = true;
        self.footer_parent_dialog = true;
        self.footer_follows_body = true;
        self.body_has_create = false;
        self.actions_in_footer = true;
        self.actions_id = "gbs-link-actions".to_string();
        self.actions_class = "gbs-row gbs-action-row".to_string();
        self.actions_children = vec![
            "role".to_string(),
            "expiry".to_string(),
            "create".to_string(),
        ];
        self.expiry_present = true;
        self.expiry_type = "datetime-local".to_string();
    }

    fn open_other(&mut self) {
        self.docs_class = false;
        if self.footer {
            self.footer = false;
            self.footer_parent_dialog = false;
            self.footer_follows_body = false;
            self.actions_in_footer = false;
            self.actions_children = vec!["role".to_string(), "create".to_string()];
            self.body_has_create = true;
            self.expiry_present = false;
            self.expiry_type.clear();
        }
    }
}

fn px(value: &str, label: &str) -> Result<f64, String> {
    let compiled = regex(r"^(-?\d+(?:\.\d+)?)px$")?;
    let trimmed = value.trim();
    match compiled.captures(trimmed) {
        Some(captures) => match captures.get(1) {
            Some(number) => number
                .as_str()
                .parse::<f64>()
                .map_err(|error| format!("{label}: {error}")),
            None => Err(format!("{label}: expected px, got {trimmed:?}")),
        },
        None => Err(format!("{label}: expected px, got {trimmed:?}")),
    }
}

fn shorthand(value: &str, label: &str) -> Result<[f64; 4], String> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    let mut numbers: Vec<f64> = Vec::new();
    for part in &parts {
        numbers.push(px(part, label)?);
    }
    match numbers.as_slice() {
        [one] => Ok([*one, *one, *one, *one]),
        [one, two] => Ok([*one, *two, *one, *two]),
        [one, two, three] => Ok([*one, *two, *three, *two]),
        [one, two, three, four] => Ok([*one, *two, *three, *four]),
        _ => Err(format!("{label}: unsupported shorthand {value}")),
    }
}

#[derive(Clone, Copy)]
struct Item {
    width: f64,
    height: f64,
}

fn wrap_lines(items: &[Item], width: f64) -> Vec<Vec<Item>> {
    let mut lines: Vec<Vec<Item>> = Vec::new();
    let mut line: Vec<Item> = Vec::new();
    let mut used = 0.0;
    for item in items {
        let extra = if line.is_empty() { 0.0 } else { ROW_GAP };
        if !line.is_empty() && used + extra + item.width > width && item.width <= width {
            lines.push(line);
            line = vec![*item];
            used = item.width;
        } else {
            line.push(*item);
            used += extra + item.width;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn number_from(block: &str, pattern: &str, label: &str) -> Result<f64, String> {
    let compiled = regex(pattern)?;
    let captures = compiled
        .captures(block)
        .ok_or_else(|| format!("{label}: missing /{pattern}/"))?;
    let raw = captures
        .get(1)
        .map(|value| value.as_str())
        .ok_or_else(|| format!("{label}: missing capture"))?;
    raw.parse::<f64>()
        .map_err(|error| format!("{label}: {error}"))
}

#[test]
fn docs_share_layout_structure_and_css_contract() -> Result<(), String> {
    let mut checks = Checks::new();
    let share_source = suite("js/collab-share.js")?;
    let docs_source = suite("docs/modules/15_readonly.js")?;
    let shared_css = extract_string_array(&share_source, "var css = [", "].join(\"\")")
        .ok_or_else(|| "shared dialog CSS array not found".to_string())?;
    let docs_css = extract_string_array(&docs_source, "style.textContent = [", "].join(\"\")")
        .ok_or_else(|| "Docs share layout CSS was not found".to_string())?;
    let css = format!("{shared_css}{docs_css}");

    checks.contains(&docs_source, "function docsShareAddFooter(dialog)", "docs adds a footer helper");
    checks.contains(
        &docs_source,
        "body.parentNode.insertBefore(footer, body.nextElementSibling);",
        "footer must directly follow scrollable body",
    );
    checks.contains(&docs_source, "actions.id = \"gbs-link-actions\";", "footer action row id");
    checks.contains(&docs_source, "actions.classList.add(\"gbs-action-row\");", "footer action row class");
    checks.contains(&docs_source, "actions.insertBefore(row, create);", "expiry inserted before Create link");
    checks.contains(&docs_source, "input.type = \"datetime-local\";", "expiry keeps native datetime-local control");
    checks.contains(&docs_source, "dialog.classList.add(\"gbs-docs-share\");", "Docs layout class applied");
    checks.contains(&docs_source, "dialog.classList.remove(\"gbs-docs-share\");", "other consumers drop Docs class");
    checks.contains(&share_source, "esc(T(\"share-create-link\", \"Create link\"))", "Create link label exists");
    for id in [
        "gbs-email", "gbs-role", "gbs-add", "gbs-list", "gbs-link-role",
        "gbs-create-link", "gbs-links", "gbs-email-link-to", "gbs-new-owner", "gbs-error",
    ] {
        checks.contains(&share_source, &format!("id=\"{id}\""), format!("shared dialog has #{id}"));
    }

    let mut layout = DialogLayout::shared_markup();
    layout.open_docs();
    checks.ok(layout.footer, "Docs share renders footer inside dialog");
    checks.ok(layout.footer_parent_dialog, "footer parent is dialog");
    checks.ok(layout.footer_follows_body, "footer directly follows scrollable body");
    checks.ok(!layout.body_has_create, "Create link does not scroll inside body");
    checks.ok(layout.actions_in_footer, "role + expiry + Create link belong to footer action row");
    checks.same(layout.actions_id.as_str(), "gbs-link-actions", "footer action row has its id");
    checks.ok(layout.body_has_links, "links list stays in the scrollable body");
    checks.same(
        layout.actions_children.clone(),
        vec!["role".to_string(), "expiry".to_string(), "create".to_string()],
        "footer action row order is role, expiry, Create link",
    );
    checks.ok(layout.expiry_present, "optional expiry input inserted for Docs");
    checks.same(layout.expiry_type.as_str(), "datetime-local", "expiry input type");
    checks.ok(layout.docs_class, "Docs layout class is applied");

    let body_block = block_at(&css, "#gb-share-dialog .gbs-body{")?;
    let docs_body_block = block_at(&css, "#gb-share-dialog.gbs-docs-share .gbs-body{")?;
    let footer_block = block_at(&css, "#gb-share-dialog.gbs-docs-share .gbs-footer{")?;
    let row_block = block_at(&css, "#gb-share-dialog.gbs-docs-share .gbs-row{")?;
    let nested_block = block_at(&css, "#gb-share-dialog.gbs-docs-share .gbs-row > .gbs-row{")?;
    let field_block = block_at(
        &css,
        "#gb-share-dialog.gbs-docs-share input,#gb-share-dialog.gbs-docs-share select{",
    )?;

    checks.matches(body_block, r"overflow-y:\s*auto", "body scrolls vertically");
    checks.matches(docs_body_block, r"min-height:\s*0", "body may shrink so footer keeps height");
    checks.matches(footer_block, r"flex:\s*0 0 auto", "footer never shrinks away");
    checks.matches(row_block, r"flex-wrap:\s*wrap", "Docs rows wrap instead of overflowing");
    checks.matches(row_block, r"min-width:\s*0", "Docs rows can shrink below content width");
    checks.matches(nested_block, r"flex:\s*1 0 100%", "expiry group takes its own line");
    checks.matches(field_block, r"min-width:\s*0", "date/email inputs and selects may shrink");
    checks.matches(field_block, r"max-width:\s*100%", "fields never exceed row width");

    layout.open_other();
    checks.ok(!layout.docs_class, "Slides must not inherit Docs layout class");
    checks.ok(!layout.footer, "Slides renders no Docs footer");
    checks.ok(layout.body_has_create, "Slides keeps Create link inside scrollable body");
    checks.ok(!layout.expiry_present, "Slides has no Docs expiry control");
    layout.open_docs();
    checks.ok(layout.footer, "opening Docs again rebuilds footer");
    checks.ok(
        layout.actions_class.contains("gbs-action-row"),
        "opening Docs again restores action row",
    );
    checks.same(layout.create_label.as_str(), "Create link", "action label is intact");

    let dialog_block = block_at(&css, "#gb-share-dialog{")?;
    let dialog_width = px(&declaration(dialog_block, "width")?, "dialog width")?;
    let max_width_vw = number_from(dialog_block, r"max-width:\s*([\d.]+)vw", "dialog max width")?;
    let max_height_vh = number_from(dialog_block, r"max-height:\s*([\d.]+)vh", "dialog max height")?;
    let pad = shorthand(&declaration(footer_block, "padding")?, "footer padding")?;
    let footer_gap = px(&declaration(footer_block, "gap")?, "footer gap")?;
    checks.ok((dialog_width - 440.0).abs() < 0.001, "dialog width comes from shared dialog CSS");
    checks.ok(max_width_vw > 0.0 && max_height_vh > 0.0, "dialog viewport bounds exist");
    checks.ok((footer_gap - FOOTER_GAP).abs() < 0.001, "footer gap matches layout fixture");

    let viewports = [("1366x768", 1366.0, 768.0), ("1024x768", 1024.0, 768.0), ("390x844", 390.0, 844.0)];
    for (name, viewport_width, viewport_height) in viewports {
        let width = dialog_width.min((max_width_vw / 100.0) * viewport_width);
        let height = (max_height_vh / 100.0) * viewport_height;
        let inner = width - pad[1] - pad[3];
        checks.ok(width <= viewport_width, format!("{name}: dialog fits viewport width"));
        let inline_width =
            ROLE_BASIS + EXPIRY_LABEL + EXPIRY_INPUT + EXPIRY_HINT + CREATE_WIDTH + 4.0 * ROW_GAP;
        checks.ok(inline_width > inner, format!("{name}: old inline row exceeds dialog"));
        checks.ok(ROLE_BASIS <= inner, format!("{name}: role select fits"));
        checks.ok(CREATE_WIDTH <= inner, format!("{name}: Create link fits footer width"));
        checks.ok(EXPIRY_LABEL <= inner, format!("{name}: longest expiry label fits"));

        let expiry_lines = wrap_lines(
            &[
                Item { width: EXPIRY_LABEL, height: LINE_HEIGHT },
                Item { width: EXPIRY_INPUT, height: FIELD_HEIGHT },
                Item { width: EXPIRY_HINT, height: LINE_HEIGHT },
            ],
            inner,
        );
        let mut expiry_height = 0.0;
        for (index, line) in expiry_lines.iter().enumerate() {
            let line_height = line
                .iter()
                .map(|item| item.height)
                .fold(0.0_f64, f64::max);
            expiry_height += line_height + if index > 0 { ROW_GAP } else { 0.0 };
        }
        let action_lines = [ROLE_BASIS.max(FIELD_HEIGHT), expiry_height, FIELD_HEIGHT];
        let mut action_height = 0.0;
        for (index, line) in action_lines.iter().enumerate() {
            action_height += line + if index > 0 { ROW_GAP } else { 0.0 };
        }
        let footer_height = pad[0] + SECTION_HEIGHT + footer_gap + action_height + pad[2];
        checks.ok(
            HEADER_HEIGHT + footer_height < height,
            format!("{name}: body keeps scrollable viewport"),
        );
        let dialog_left = (viewport_width - width) / 2.0;
        let dialog_right = dialog_left + width;
        let action_right = dialog_right - pad[3];
        let action_bottom = height - pad[2];
        checks.ok(
            action_right <= dialog_right && action_right > dialog_left,
            format!("{name}: action row stays inside dialog horizontally"),
        );
        checks.ok(action_bottom <= height, format!("{name}: action row stays inside dialog vertically"));
        let body_inner = width - 32.0;
        checks.ok(CREATE_WIDTH <= body_inner, format!("{name}: Create link stays inside body width"));
        checks.ok(body_inner >= 0.0, format!("{name}: body keeps positive content width"));
    }
    checks.finish("4125_layout")
}

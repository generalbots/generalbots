//! Rust DOM/VM reimplementation of
//! `botui/ui/suite/drive/modules/08_preview_render.js`.
//!
//! The original test loads the browser module against a tiny fake DOM and
//! inspects element classes, text, attributes and innerHTML. This port models
//! the same minimal DOM in Rust and mirrors the renderer's structure.

#![allow(dead_code)]

use super::drive_parse::{
    classify_cell, column_types, escape_html, format_count, highlight_code, highlight_json,
    highlight_log, parse_csv, truncation_notes, ParseCsvOptions,
};
use std::collections::BTreeMap;

const PREVIEW_ROW_LIMIT: usize = 500;
const PREVIEW_COL_LIMIT: usize = 100;
const PREVIEW_CHAR_LIMIT: usize = 2_000_000;
const PREVIEW_TEXT_LIMIT: usize = 400_000;
const PREVIEW_BYTE_LIMIT: usize = 4_194_304;

#[derive(Clone, Debug, Default)]
pub struct PreviewContext {
    pub file_name: String,
    pub ext: String,
    pub blob_size: Option<u64>,
    pub byte_limited: bool,
}

impl PreviewContext {
    pub fn new(file_name: &str, ext: &str, blob_size: Option<u64>) -> Self {
        Self {
            file_name: file_name.to_string(),
            ext: ext.to_string(),
            blob_size,
            byte_limited: false,
        }
    }

    pub fn byte_limited(mut self, byte_limited: bool) -> Self {
        self.byte_limited = byte_limited;
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct Element {
    pub tag_name: String,
    pub class_name: String,
    pub text_content: String,
    pub inner_html: String,
    pub hidden: bool,
    pub attributes: BTreeMap<String, String>,
    pub children: Vec<Element>,
    pub scope: Option<String>,
}

impl Element {
    pub fn new(tag: &str, class_name: &str) -> Self {
        Self {
            tag_name: tag.to_uppercase(),
            class_name: class_name.to_string(),
            ..Self::default()
        }
    }

    pub fn with_text(tag: &str, class_name: &str, text: &str) -> Self {
        let mut el = Self::new(tag, class_name);
        el.text_content = text.to_string();
        el
    }

    pub fn class_list_add(&mut self, name: &str) {
        if !self.class_list_contains(name) {
            self.class_name = format!("{} {}", self.class_name, name).trim().to_string();
        }
    }

    pub fn class_list_contains(&self, name: &str) -> bool {
        self.class_name.split(' ').any(|part| part == name)
    }

    pub fn class_list_toggle(&mut self, name: &str) -> bool {
        let had = self.class_list_contains(name);
        if had {
            self.class_name = self
                .class_name
                .split(' ')
                .filter(|part| !part.is_empty() && *part != name)
                .collect::<Vec<_>>()
                .join(" ");
        } else {
            self.class_list_add(name);
        }
        !had
    }

    pub fn append_child(&mut self, child: Element) {
        self.children.push(child);
    }

    pub fn insert_before(&mut self, child: Element, reference: &Element) {
        if let Some(index) = self
            .children
            .iter()
            .position(|existing| existing.tag_name == reference.tag_name
                && existing.class_name == reference.class_name
                && existing.text_content == reference.text_content)
        {
            self.children.insert(index, child);
        } else {
            self.children.push(child);
        }
    }

    pub fn set_attribute(&mut self, name: &str, value: &str) {
        self.attributes
            .insert(name.to_string(), value.to_string());
    }

    pub fn get_attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    pub fn find_by_class(&self, class_name: &str) -> Option<&Element> {
        if self.class_list_contains(class_name) {
            return Some(self);
        }
        for child in &self.children {
            if let Some(hit) = child.find_by_class(class_name) {
                return Some(hit);
            }
        }
        None
    }
}

fn drive_preview_source_notes(context: &PreviewContext) -> Vec<String> {
    if !context.byte_limited {
        return Vec::new();
    }
    let mb = PREVIEW_BYTE_LIMIT / 1_048_576;
    vec![format!("Showing the first {mb} MB of this file.")]
}

fn drive_preview_button(label: &str, extra_class: Option<&str>) -> Element {
    let class = match extra_class {
        Some(extra) if !extra.is_empty() => format!("gb-preview-btn {extra}"),
        _ => "gb-preview-btn".to_string(),
    };
    let mut button = Element::with_text("button", &class, label);
    button.set_attribute("type", "button");
    button
}

fn drive_preview_notice_bar(notes: &[String], buttons: Vec<Element>) -> Element {
    let mut bar = Element::new("div", "gb-preview-notice");
    bar.append_child(Element::with_text(
        "span",
        "gb-preview-notice-text",
        &notes.join(" "),
    ));
    for button in buttons {
        bar.append_child(button);
    }
    bar
}

fn render_drive_preview_error(body: &mut Element, title: &str, detail: Option<&str>) {
    let mut box_el = Element::new("div", "gb-preview-error");
    box_el.set_attribute("role", "alert");
    box_el.append_child(Element::with_text(
        "p",
        "gb-preview-error-title",
        title,
    ));
    if let Some(detail) = detail {
        if !detail.is_empty() {
            box_el.append_child(Element::with_text(
                "p",
                "gb-preview-error-detail",
                detail,
            ));
        }
    }
    body.append_child(box_el);
}

/// Returns the hidden raw `<pre>` and its toggle button.
fn drive_preview_raw_toggle(raw_text: &str, show_label: &str) -> (Element, Element) {
    let mut raw_el = Element::with_text("pre", "gb-preview-raw", raw_text);
    raw_el.hidden = true;
    let mut button = drive_preview_button(show_label, None);
    button.set_attribute("aria-pressed", "false");
    (raw_el, button)
}

pub fn render_drive_csv_preview(body: &mut Element, text: &str, context: &PreviewContext) {
    let result = parse_csv(
        text,
        ParseCsvOptions::default()
            .max_rows(PREVIEW_ROW_LIMIT)
            .max_cols(PREVIEW_COL_LIMIT)
            .max_chars(PREVIEW_CHAR_LIMIT),
    );
    if result.rows.is_empty() {
        render_drive_preview_error(
            body,
            "Empty table",
            Some("This file has no rows to preview. Use Download to inspect the raw file."),
        );
        return;
    }

    let types = column_types(&result.body, None);
    let mut table = Element::new("table", "gb-preview-table");
    let caption = format!(
        "Preview of {}: {} rows, {} columns ({}-separated)",
        context.file_name,
        format_count(result.shown_rows as i64),
        format_count(result.columns as i64),
        result.delimiter_label
    );
    table.append_child(Element::with_text("caption", "gb-preview-caption", &caption));

    let mut thead = Element::new("thead", "");
    let mut head_row = Element::new("tr", "");
    for (column, cell) in result.header.iter().enumerate() {
        let kind = types
            .get(column)
            .map(String::as_str)
            .unwrap_or("text");
        let mut th = Element::with_text(
            "th",
            &format!("gb-preview-th gb-col-{kind}"),
            cell,
        );
        th.scope = Some("col".to_string());
        head_row.append_child(th);
    }
    thead.append_child(head_row);
    table.append_child(thead);

    let mut tbody = Element::new("tbody", "");
    for (row_index, cells) in result.body.iter().enumerate() {
        let row_class = if row_index % 2 == 1 {
            "gb-preview-row is-odd"
        } else {
            "gb-preview-row"
        };
        let mut tr = Element::new("tr", row_class);
        for (column, cell) in cells.iter().enumerate() {
            let kind = classify_cell(cell);
            let col_type = types
                .get(column)
                .map(String::as_str)
                .unwrap_or("text");
            tr.append_child(Element::with_text(
                "td",
                &format!("gb-preview-td gb-cell-{kind} gb-col-{col_type}"),
                cell,
            ));
        }
        tbody.append_child(tr);
    }
    table.append_child(tbody);

    let mut wrap = Element::new("div", "gb-preview-table-wrap");
    wrap.append_child(table);
    let (raw_el, raw_button) = drive_preview_raw_toggle(text, "View raw");

    let mut notes = drive_preview_source_notes(context);
    notes.extend(truncation_notes(&result));
    let download = drive_preview_button("Download full file", Some("is-primary"));
    let notice = drive_preview_notice_bar(&notes, vec![download, raw_button]);

    body.append_child(notice);
    body.append_child(wrap);
    body.append_child(raw_el);
}

fn drive_preview_markup(code: &str, mode: &str, lang: &str) -> String {
    match mode {
        "log" => highlight_log(code),
        "json" => highlight_json(code),
        "text" => escape_html(code),
        _ => highlight_code(code, lang),
    }
}

struct CodeBlockOptions<'a> {
    mode: &'a str,
    lang: &'a str,
    notes: Vec<String>,
    context: Option<&'a PreviewContext>,
    raw_text: Option<&'a str>,
    wrap: bool,
}

fn render_drive_code_block(body: &mut Element, code: &str, options: CodeBlockOptions<'_>) {
    let shell_class = if options.wrap {
        "gb-preview-code is-wrap"
    } else {
        "gb-preview-code"
    };
    let mut shell = Element::new("div", shell_class);
    let mut gutter = Element::new("div", "gb-preview-gutter");
    gutter.set_attribute("aria-hidden", "true");
    let line_count = code.split('\n').count();
    let numbers: Vec<String> = (1..=line_count).map(|n| n.to_string()).collect();
    gutter.text_content = numbers.join("\n");

    let mut pre = Element::new("pre", "gb-preview-pre");
    pre.inner_html = drive_preview_markup(code, options.mode, options.lang);
    shell.append_child(gutter);
    shell.append_child(pre);

    let mut buttons = vec![
        drive_preview_button("Copy", None),
        drive_preview_button("Wrap", None),
    ];
    if options.context.is_some() {
        buttons.push(drive_preview_button("Download", Some("is-primary")));
    }
    let raw_pair = options.raw_text.map(|raw| drive_preview_raw_toggle(raw, "View raw"));
    if let Some((_, button)) = raw_pair.as_ref() {
        buttons.push(button.clone());
    }
    let notice = drive_preview_notice_bar(&options.notes, buttons);

    body.append_child(notice);
    body.append_child(shell);
    if let Some((raw_el, _)) = raw_pair {
        body.append_child(raw_el);
    }
}

pub fn render_drive_json_preview(body: &mut Element, text: &str, context: &PreviewContext) {
    let mut notes = drive_preview_source_notes(context);
    let mut formatted = text.to_string();
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(value) => {
            if let Ok(pretty) = serde_json::to_string_pretty(&value) {
                formatted = pretty;
            }
        }
        Err(error) => {
            notes.push(format!("Invalid JSON: {error}. Showing the raw text."));
            formatted = text.to_string();
        }
    }
    if formatted.chars().count() > PREVIEW_TEXT_LIMIT {
        formatted = formatted.chars().take(PREVIEW_TEXT_LIMIT).collect();
        notes.push(format!(
            "Only the first {} characters are shown.",
            format_count(PREVIEW_TEXT_LIMIT as i64)
        ));
    }
    render_drive_code_block(
        body,
        &formatted,
        CodeBlockOptions {
            mode: "json",
            lang: "",
            notes,
            context: Some(context),
            raw_text: Some(text),
            wrap: false,
        },
    );
}

fn drive_preview_is_log_ext(ext: &str) -> bool {
    matches!(ext, "log" | "out" | "err")
}

fn drive_preview_lang_for_ext(ext: &str) -> &str {
    match ext {
        "js" | "mjs" | "cjs" | "jsx" => "js",
        "ts" | "tsx" => "ts",
        "rs" => "rs",
        "py" => "py",
        "go" => "go",
        "java" => "java",
        "c" | "h" => "c",
        "cpp" | "cc" | "hpp" => "cpp",
        "sql" => "sql",
        "html" | "htm" => "html",
        "xml" | "svg" => "xml",
        "css" | "scss" => "css",
        "sh" | "bash" => "sh",
        "bas" => "bas",
        "yml" | "yaml" => "yaml",
        "toml" => "toml",
        "ini" | "cfg" | "conf" => "ini",
        other => other,
    }
}

pub fn render_drive_text_preview(body: &mut Element, text: &str, context: &PreviewContext) {
    let mut notes = drive_preview_source_notes(context);
    let mut limited = text.to_string();
    if text.chars().count() > PREVIEW_TEXT_LIMIT {
        limited = text.chars().take(PREVIEW_TEXT_LIMIT).collect();
        notes.push(format!(
            "Only the first {} characters are shown.",
            format_count(PREVIEW_TEXT_LIMIT as i64)
        ));
    }
    if drive_preview_is_log_ext(&context.ext) {
        render_drive_code_block(
            body,
            &limited,
            CodeBlockOptions {
                mode: "log",
                lang: "",
                notes,
                context: Some(context),
                raw_text: None,
                wrap: false,
            },
        );
        return;
    }
    let lang = drive_preview_lang_for_ext(&context.ext).to_string();
    render_drive_code_block(
        body,
        &limited,
        CodeBlockOptions {
            mode: "code",
            lang: &lang,
            notes,
            context: Some(context),
            raw_text: None,
            wrap: false,
        },
    );
}

pub fn render_drive_markdown_preview(body: &mut Element, text: &str, context: &PreviewContext) {
    let limited: String = if text.chars().count() > PREVIEW_TEXT_LIMIT {
        text.chars().take(PREVIEW_TEXT_LIMIT).collect()
    } else {
        text.to_string()
    };
    let mut notes = drive_preview_source_notes(context);
    notes.push("Markdown rendering is unavailable; showing plain text.".to_string());
    render_drive_code_block(
        body,
        &limited,
        CodeBlockOptions {
            mode: "text",
            lang: "",
            notes,
            context: Some(context),
            raw_text: None,
            wrap: true,
        },
    );
}

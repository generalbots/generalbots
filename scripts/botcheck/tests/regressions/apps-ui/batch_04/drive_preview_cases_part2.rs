use super::*;

pub fn drive_preview_render_checks(root: &Path) -> Checks {
    let mut checks = Checks::new();
    let parse_source = read_rel(root, "botui/ui/suite/drive/modules/08_preview_parse.js");
    let render_source = read_rel(root, "botui/ui/suite/drive/modules/08_preview_render.js");
    checks.check(
        parse_source.contains("root.DrivePreviewParse = {"),
        "parser available to the renderer",
    );
    checks.check(
        render_source.contains("function renderDriveCsvPreview"),
        "csv renderer is present",
    );

    let mut body = Element::new("div", "");
    render_drive_csv_preview(
        &mut body,
        "name,age\n\"Doe, John\",31\nBob,42",
        &PreviewContext::new("people.csv", "csv", Some(42)),
    );
    match body.find_by_class("gb-preview-table") {
        Some(table) => {
            checks.check(true, "table rendered");
            let caption = &table.children[0];
            checks.check(caption.tag_name == "CAPTION", "caption is first");
            checks.check_with(
                caption.text_content.contains("people.csv"),
                "caption names the file",
                caption.text_content.clone(),
            );
            checks.check_with(
                caption.text_content.contains("comma-separated"),
                "caption names the delimiter",
                caption.text_content.clone(),
            );
            checks.check_with(
                caption.text_content.contains("3 rows"),
                "caption counts rows",
                caption.text_content.clone(),
            );

            let header_cells = &table.children[1].children[0].children;
            checks.check(header_cells.len() == 2, "two header cells");
            checks.check(
                header_cells[0].tag_name == "TH"
                    && header_cells[0].scope.as_deref() == Some("col"),
                "scoped headers",
            );
            checks.check_with(
                header_cells[1].text_content == "age",
                "header text",
                header_cells[1].text_content.clone(),
            );

            let rows = &table.children[2].children;
            checks.check_with(
                rows.len() == 2,
                "two body rows",
                rows.len().to_string(),
            );
            checks.check(
                rows[0].children[0].text_content == "Doe, John",
                "quoted comma kept in one cell",
            );
            checks.check(
                rows[0].children[1]
                    .class_name
                    .split(' ')
                    .any(|class| class == "gb-cell-number"),
                "numeric cell marked",
            );
            checks.check(
                rows[0].children[0].inner_html.is_empty(),
                "cells use textContent, never innerHTML",
            );
        }
        None => checks.check(false, "table rendered"),
    }

    let mut big_rows: Vec<String> = vec!["h1,h2".to_string()];
    for index in 0..1000 {
        big_rows.push(format!("{index},x{index}"));
    }
    let big_text = big_rows.join("\n");
    let mut body = Element::new("div", "");
    render_drive_csv_preview(
        &mut body,
        &big_text,
        &PreviewContext::new("big.csv", "csv", Some(9000)),
    );
    match body.find_by_class("gb-preview-notice") {
        Some(notice) => {
            checks.check(true, "notice bar rendered");
            let text = &notice.children[0].text_content;
            checks.check_with(
                text.contains("Showing first 499 of 1,000 rows."),
                "row count notice",
                text.clone(),
            );
            checks.check(
                notice
                    .children
                    .iter()
                    .any(|child| child.text_content == "Download full file"),
                "download action offered",
            );
            checks.check(
                notice
                    .children
                    .iter()
                    .any(|child| child.text_content == "View raw"),
                "raw toggle offered",
            );
        }
        None => {
            checks.check(false, "notice bar rendered");
            checks.check(false, "row count notice");
            checks.check(false, "download action offered");
            checks.check(false, "raw toggle offered");
        }
    }
    match body.find_by_class("gb-preview-raw") {
        Some(raw) => {
            checks.check(raw.hidden == true, "raw view starts hidden");
            checks.check(
                raw.text_content.contains("x999"),
                "raw view keeps the full text",
            );
        }
        None => {
            checks.check(false, "raw view starts hidden");
            checks.check(false, "raw view keeps the full text");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_csv_preview(
        &mut body,
        "a,b\n\"<img src=x onerror=alert(1)>\",2",
        &PreviewContext::new("evil.csv", "csv", Some(10)),
    );
    match body.find_by_class("gb-preview-table") {
        Some(table) => {
            let evil_cell = &table.children[2].children[0].children[0];
            checks.check(
                evil_cell.text_content.starts_with("<img"),
                "markup kept as text",
            );
            checks.check(
                evil_cell.inner_html.is_empty(),
                "markup never reaches innerHTML",
            );
        }
        None => {
            checks.check(false, "markup kept as text");
            checks.check(false, "markup never reaches innerHTML");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_csv_preview(
        &mut body,
        "",
        &PreviewContext::new("empty.csv", "csv", Some(0)),
    );
    match body.find_by_class("gb-preview-error") {
        Some(error) => {
            checks.check(true, "empty CSV shows an error");
            checks.check(
                error.get_attribute("role") == Some("alert"),
                "error is announced",
            );
        }
        None => {
            checks.check(false, "empty CSV shows an error");
            checks.check(false, "error is announced");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_json_preview(
        &mut body,
        "{\"a\": }",
        &PreviewContext::new("broken.json", "json", Some(8)),
    );
    match body.find_by_class("gb-preview-notice") {
        Some(notice) => {
            let text = &notice.children[0].text_content;
            checks.check_with(
                text.contains("Invalid JSON"),
                "invalid JSON explained",
                text.clone(),
            );
        }
        None => checks.check(false, "invalid JSON explained"),
    }
    checks.check(
        body.find_by_class("gb-tok-key").is_none(),
        "no token spans for malformed input",
    );
    checks.check(
        matches!(
            body.find_by_class("gb-preview-pre"),
            Some(pre) if pre.text_content.is_empty()
        ),
        "pre is filled via innerHTML tokens",
    );

    let mut body = Element::new("div", "");
    render_drive_text_preview(
        &mut body,
        "const a = \"x\";\n// done",
        &PreviewContext::new("a.js", "js", Some(20)),
    );
    match body.find_by_class("gb-preview-gutter") {
        Some(gutter) => checks.check_with(
            gutter.text_content == "1\n2",
            "line numbers",
            gutter.text_content.clone(),
        ),
        None => checks.check(false, "line numbers"),
    }
    checks.check(
        matches!(
            body.find_by_class("gb-preview-code"),
            Some(shell) if !shell.class_list_contains("is-wrap")
        ),
        "long lines start unwrapped",
    );
    match body.find_by_class("gb-preview-pre") {
        Some(pre) => {
            checks.check(
                pre.inner_html.contains("gb-tok-kw"),
                "keywords coloured",
            );
            checks.check(
                pre.inner_html.contains("gb-tok-com"),
                "comments coloured",
            );
        }
        None => {
            checks.check(false, "keywords coloured");
            checks.check(false, "comments coloured");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_text_preview(
        &mut body,
        "2026-11-10T10:00:00Z ERROR boom",
        &PreviewContext::new("app.log", "log", Some(30)),
    );
    match body.find_by_class("gb-preview-pre") {
        Some(pre) => {
            checks.check(
                pre.inner_html.contains("gb-tok-err"),
                "log level coloured",
            );
            checks.check(
                pre.inner_html.contains("gb-tok-ts"),
                "log timestamp coloured",
            );
        }
        None => {
            checks.check(false, "log level coloured");
            checks.check(false, "log timestamp coloured");
        }
    }

    let mut body = Element::new("div", "");
    render_drive_markdown_preview(
        &mut body,
        "# Title",
        &PreviewContext::new("r.md", "md", Some(7)),
    );
    match body.find_by_class("gb-preview-notice") {
        Some(notice) => {
            let text = &notice.children[0].text_content;
            checks.check_with(
                text.contains("Markdown rendering is unavailable"),
                "markdown fallback explained",
                text.clone(),
            );
        }
        None => checks.check(false, "markdown fallback explained"),
    }

    let mut body = Element::new("div", "");
    render_drive_text_preview(
        &mut body,
        "line",
        &PreviewContext::new("huge.log", "log", Some(99_999_999)).byte_limited(true),
    );
    match body.find_by_class("gb-preview-notice") {
        Some(notice) => {
            let text = &notice.children[0].text_content;
            checks.check_with(
                text.contains("Showing the first 4 MB of this file."),
                "byte cap note",
                text.clone(),
            );
        }
        None => checks.check(false, "byte cap note"),
    }

    checks
}

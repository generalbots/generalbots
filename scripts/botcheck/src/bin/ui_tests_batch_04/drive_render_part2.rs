use super::*;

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

use super::*;

pub async fn handle_undo(
    State(_state): State<Arc<AppState>>,
    Query(query): Query<EditorQuery>,
    Form(payload): Form<FormContent>,
) -> impl IntoResponse {
    let key = query.path.unwrap_or_else(|| "untitled".to_string());
    let registry = editor_registry();
    let mut map = registry.lock().unwrap_or_else(|e| e.into_inner());
    let session = map.entry(key.clone()).or_insert_with(|| EditorSession {
        undo_stack: Vec::new(),
        redo_stack: Vec::new(),
    });
    let current = payload.content.unwrap_or_default();
    session.redo_stack.push(current.clone());
    if session.undo_stack.is_empty() {
        session.undo_stack.push(current.clone());
        return Html(html_escape(&current));
    }
    let restored = session.undo_stack.pop().unwrap_or(current);
    Html(html_escape(&restored))
}

pub async fn handle_redo(
    State(_state): State<Arc<AppState>>,
    Query(query): Query<EditorQuery>,
    Form(payload): Form<FormContent>,
) -> impl IntoResponse {
    let key = query.path.unwrap_or_else(|| "untitled".to_string());
    let registry = editor_registry();
    let mut map = registry.lock().unwrap_or_else(|e| e.into_inner());
    let session = map.entry(key.clone()).or_insert_with(|| EditorSession {
        undo_stack: Vec::new(),
        redo_stack: Vec::new(),
    });
    let current = payload.content.unwrap_or_default();
    session.undo_stack.push(current.clone());
    let restored = session.redo_stack.pop().unwrap_or(current);
    Html(html_escape(&restored))
}

fn format_content(content: &str, path: Option<&str>) -> (String, bool, bool) {
    let looks_json = path
        .map(|value| value.to_ascii_lowercase().ends_with(".json"))
        .unwrap_or(false)
        || content.trim_start().starts_with('{')
        || content.trim_start().starts_with('[');
    if looks_json {
        match serde_json::from_str::<serde_json::Value>(content.trim()) {
            Ok(value) => match serde_json::to_string_pretty(&value) {
                Ok(mut pretty) => {
                    if content.ends_with('\n') || !content.is_empty() {
                        pretty.push('\n');
                    }
                    let changed = pretty != content;
                    return (pretty, changed, true);
                }
                Err(_) => return (content.to_string(), false, false),
            },
            Err(_) => return (content.to_string(), false, false),
        }
    }
    let mut normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    let trailing_newline = normalized.ends_with('\n');
    let parts: Vec<String> = normalized.split('\n').map(|line| line.trim_end().to_string()).collect();
    let joined = parts.join("\n");
    normalized = joined;
    if trailing_newline && !normalized.ends_with('\n') {
        normalized.push('\n');
    }
    let changed = normalized != content;
    (normalized, changed, true)
}

pub async fn handle_format(headers: HeaderMap, body: Bytes) -> impl IntoResponse {
    let payload: FormContent = match decode_form_or_json(&headers, &body, "boteditor::handle_format")
    {
        Ok(payload) => payload,
        Err((status, message)) => {
            return (status, Html(html_escape(&message))).into_response();
        }
    };
    let content = payload.content.unwrap_or_default();
    let (formatted, changed, valid) = format_content(&content, payload.path.as_deref());
    if is_json_request(&headers) {
        return Json(serde_json::json!({
            "success": true,
            "content": formatted,
            "changed": changed,
            "formatted": valid,
        }))
        .into_response();
    }
    Html(html_escape(&formatted)).into_response()
}

#[cfg(test)]
mod tests {
    use super::format_content;

    #[test]
    fn valid_json_is_pretty_printed() {
        let input = "{\"name\":\"Sample\",\"version\":2}";
        let (output, changed, valid) = format_content(input, Some("config.json"));
        assert!(valid);
        assert!(changed);
        assert!(output.contains("\n  \"name\": \"Sample\""));
        assert!(output.ends_with('\n'));
    }

    #[test]
    fn invalid_json_is_returned_unchanged_and_marked_unformatted() {
        let input = "{\"name\":";
        let (output, changed, valid) = format_content(input, Some("config.json"));
        assert!(!valid);
        assert!(!changed);
        assert_eq!(output, input);
    }

    #[test]
    fn plain_text_trims_trailing_space() {
        let input = "line one  \nline two\n";
        let (output, changed, valid) = format_content(input, Some("README.md"));
        assert!(valid);
        assert!(changed);
        assert_eq!(output, "line one\nline two\n");
    }
}

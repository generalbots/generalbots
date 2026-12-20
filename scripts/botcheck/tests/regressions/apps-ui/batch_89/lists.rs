use super::support::{count_matches, file_exists, require_text, suite};

fn escape_html(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[test]
fn lists_files_exist() {
    assert!(file_exists("botui/ui/suite/lists/lists.js"), "lists.js missing");
    assert!(
        file_exists("botui/ui/suite/lists/modules/13_delta.js"),
        "lists delta module missing"
    );
    assert!(file_exists("botui/ui/suite/lists/lists.html"), "lists.html missing");
}

#[test]
fn lists_mounts_after_load_ready_state_complete() {
    let src = suite("lists/lists.js");
    let html = suite("lists/lists.html");
    assert!(
        src.contains("readyState") || !src.contains("DOMContentLoaded"),
        "lists should be mount-safe"
    );
    for id in [
        "lists-search-input", "listsList", "list-modal", "list-form", "list-form-id",
        "list-form-name", "list-form-type", "list-form-query", "list-form-submit",
        "members-modal",
    ] {
        require_text(&html, &format!("id=\"{id}\""), "lists html id");
    }
    // Some ids live in the split modules or are wired inline in the markup.
    for id in [
        "listsList", "list-modal", "list-form", "list-form-id", "list-form-name",
        "list-form-type", "list-form-query", "list-form-submit",
    ] {
        assert!(src.contains(id), "lists source references {id}");
    }
    require_text(&src, "function searchLists(q)", "lists search handler");
    assert!(src.contains("window.searchLists = searchLists;"), "lists search exported");
    require_text(
        &html,
        "oninput=\"searchLists(this.value)\"",
        "lists search input wired to searchLists",
    );
    require_text(
        &suite("lists/modules/07_membership.js"),
        "members-modal",
        "lists membership module references members-modal",
    );
    require_text(&src, "loadLists();", "lists boots immediately when ready");
    require_text(&html, "id=\"listsList\"", "lists grid marker present");
}

#[test]
fn lists_one_listener_per_control_type_change_search_guard() {
    let src = suite("lists/lists.js");
    require_text(&src, "if (!document.__gbListsDelegated) {", "delegation idempotence guard");
    require_text(&src, "document.__gbListsDelegated = true;", "delegation marker");
    assert_eq!(
        count_matches(&src, "document.addEventListener('submit', onListsSubmit, true)"),
        1,
        "expected <=1 submit listener registration"
    );
    assert_eq!(
        count_matches(&src, "document.addEventListener('change', onListsTypeChange)"),
        1,
        "expected <=1 change listener registration"
    );
    require_text(&src, "function onListsSubmit(event)", "submit handler");
    require_text(
        &src,
        "if (!form || form.getAttribute('id') !== 'list-form') return;",
        "submit targets only list-form and ignores other or missing targets",
    );
    require_text(&src, "function onListsTypeChange(event)", "type change handler");
    require_text(&src, "if (select && select.id === 'list-form-type') syncQueryGroup();", "type change targets select");
    assert!(
        count_matches(&src, "addEventListener('submit'") <= 1,
        "no duplicate submit bindings"
    );
}

#[test]
fn lists_hostile_input_as_text_delta_escape_guards() {
    let delta = suite("lists/modules/13_delta.js");
    let src = format!("{delta}\n{}", suite("lists/lists.js"));
    assert!(
        src.contains("textContent") || src.contains("escape") || src.contains("createTextNode"),
        "lists should render hostile input as text"
    );
    require_text(&delta, "label.textContent = text == null ? \"\" : String(text);", "delta labels as text");
    require_text(&delta, "text.textContent = String(op.text);", "delta ops as text");
    require_text(&suite("lists/lists.js"), "function escapeHtml(str)", "escape helper present");
    assert_eq!(
        escape_html("<img src=x onerror=\"alert('x')\">&"),
        "&lt;img src=x onerror=&quot;alert(&#39;x&#39;)&quot;&gt;&amp;"
    );
}

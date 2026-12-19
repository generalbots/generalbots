use super::issue_3746_search_model::{SearchUi, THREE_CHIP_CURSOR};
use super::support::{parse_query, read, require_text, suite};

#[test]
fn chips_serialize_sender_folder_attachment_date_unread_and_filters_toggle() {
    let mut ui = SearchUi::boot();
    ui.fill();
    ui.search("invoice");

    assert_eq!(ui.calls.len(), 1, "one search request was sent");
    let call = &ui.calls[0];
    assert_eq!(call.method, "GET", "search is a GET");
    let params = parse_query(&call.url);
    assert_eq!(params.get("q").map(String::as_str), Some("invoice"));
    assert_eq!(
        params.get("from").map(String::as_str),
        Some("ana@example.invalid"),
        "sender is its own from parameter"
    );
    assert!(
        !params.get("q").map(String::as_str).unwrap_or("").contains("ana@"),
        "sender is not folded into free text"
    );
    assert_eq!(params.get("folder").map(String::as_str), Some("inbox"));
    assert_eq!(params.get("has_attachment").map(String::as_str), Some("true"));
    assert_eq!(params.get("unread_only").map(String::as_str), Some("true"));
    assert_eq!(params.get("date_from").map(String::as_str), Some("2024-01-15"));
    assert_eq!(
        params.get("account").map(String::as_str),
        Some("11111111-1111-1111-1111-111111111111")
    );
    assert_eq!(params.get("limit").map(String::as_str), Some("50"));
    assert!(!params.contains_key("cursor"), "the first page has no cursor");

    let labels = ui.chip_text();
    assert!(!ui.chips_hidden, "chips are visible");
    for needle in [
        "invoice",
        "From: ana@example.invalid",
        "Folder: inbox",
        "Unread",
        "Has attachment",
        "Since 2024-01-15",
    ] {
        assert!(labels.contains(needle), "missing chip {needle}: {labels}");
    }

    assert_eq!(ui.panel_state(), (true, false), "panel starts hidden and collapsed");
    ui.toggle_filters();
    assert_eq!(ui.panel_state(), (false, true), "first click opens panel and aria");
    ui.toggle_filters();
    assert_eq!(ui.panel_state(), (true, false), "second click closes panel and aria");
}

#[test]
fn reload_restores_query_chips_and_complete_request() {
    let mut ui = SearchUi::boot();
    ui.fill();
    ui.search("invoice");
    assert_eq!(ui.memory.len(), 1, "the active query was stored");

    ui.reload_controls();
    assert!(ui.restore(), "the stored active query is restored");
    assert_eq!(ui.input_text, "invoice");
    assert_eq!(ui.input_from, "ana@example.invalid");
    assert!(ui.input_unread && ui.input_attachment);
    assert_eq!(ui.input_date, "2024-01-15");
    assert!(!ui.chips_hidden, "the chips render again");
    assert!(ui.chip_text().contains("From: ana@example.invalid"));
    assert!(ui.chip_text().contains("Folder: inbox"));
    assert_eq!(ui.calls.len(), 1, "the restored query requests results");
    let params = parse_query(&ui.calls[0].url);
    assert_eq!(params.get("from").map(String::as_str), Some("ana@example.invalid"));
    assert_eq!(params.get("folder").map(String::as_str), Some("inbox"));
    assert_eq!(params.get("has_attachment").map(String::as_str), Some("true"));
    assert_eq!(params.get("unread_only").map(String::as_str), Some("true"));
    assert_eq!(params.get("date_from").map(String::as_str), Some("2024-01-15"));
}

#[test]
fn page_two_adds_cursor_keeps_filters_and_appends_rows() {
    let mut ui = SearchUi::boot();
    ui.fill();
    ui.search("invoice");
    ui.clear_calls();
    ui.append_page_one(50);
    let cursor = "2024-01-15T10:30:00.123456Z:8e9d3f37-6d9f-4f2f-9d0d-9e7b46c1a5aa";
    assert!(ui.load_more(cursor), "the continuation is requested");
    assert!(!ui.sentinel_present, "the old sentinel is removed so page 2 cannot replay");
    assert_eq!(ui.calls.len(), 1, "one page 2 request was sent");
    let call = &ui.calls[0];
    assert_eq!(call.target.as_deref(), Some("#mail-list .search-results"));
    assert_eq!(call.swap.as_deref(), Some("beforeend"));
    let params = parse_query(&call.url);
    assert_eq!(params.get("cursor").map(String::as_str), Some(cursor));
    assert_eq!(params.get("from").map(String::as_str), Some("ana@example.invalid"));
    assert_eq!(params.get("folder").map(String::as_str), Some("inbox"));
    assert_eq!(params.get("has_attachment").map(String::as_str), Some("true"));
    assert_eq!(params.get("unread_only").map(String::as_str), Some("true"));
    assert_eq!(params.get("date_from").map(String::as_str), Some("2024-01-15"));
    assert_eq!(params.get("limit").map(String::as_str), Some("50"));
    assert_eq!(ui.results_rows, 51, "one extra row appends after the first 50");
}

#[test]
fn three_chips_persist_and_are_removed_one_at_a_time() {
    let mut ui = SearchUi::boot();
    ui.input_from = "ana@example.invalid".to_string();
    ui.input_attachment = true;
    ui.search("");

    assert!(!ui.chips_hidden, "the chip row is visible");
    assert_eq!(ui.chips.len(), 4, "sender, folder, attachment and Clear render");
    assert!(ui.chips[0].starts_with("From: ana@example.invalid"));
    assert!(ui.chips[1].starts_with("Folder: inbox"));
    assert!(ui.chips[2].starts_with("Has attachment"));
    let first = parse_query(&ui.calls[0].url);
    assert_eq!(first.get("from").map(String::as_str), Some("ana@example.invalid"));
    assert_eq!(first.get("folder").map(String::as_str), Some("inbox"));
    assert_eq!(first.get("has_attachment").map(String::as_str), Some("true"));
    assert!(!first.contains_key("q"), "empty free text is not sent");

    ui.clear_calls();
    ui.remove_chip("Has attachment");
    let no_attachment = parse_query(&ui.calls[0].url);
    assert_eq!(no_attachment.get("from").map(String::as_str), Some("ana@example.invalid"));
    assert_eq!(no_attachment.get("folder").map(String::as_str), Some("inbox"));
    assert!(!no_attachment.contains_key("has_attachment"));
    assert_eq!(ui.chips.len(), 3);

    ui.clear_calls();
    ui.remove_chip("Folder:");
    let no_folder = parse_query(&ui.calls[0].url);
    assert_eq!(no_folder.get("from").map(String::as_str), Some("ana@example.invalid"));
    assert_eq!(no_folder.get("folder").map(String::as_str), Some("inbox"));
    assert!(!no_folder.contains_key("has_attachment"));
    assert_eq!(ui.chips.len(), 3);
    assert!(ui.chips[0].starts_with("From: ana@example.invalid"));
    assert!(ui.chips[1].starts_with("Folder: inbox"));

    ui.clear_calls();
    ui.remove_chip("From:");
    assert!(ui.chips_hidden, "the row hides when nothing is left");
    assert_eq!(ui.calls.len(), 1);
    assert!(
        ui.calls[0].url.starts_with("/api/ui/email/unified-list"),
        "removing the last chip returns to unified inbox"
    );
}

#[test]
fn new_search_replaces_chips_categories_keep_their_own_row_and_page_three_chip() {
    let mut ui = SearchUi::boot();
    ui.input_from = "ana@example.invalid".to_string();
    ui.input_attachment = true;
    ui.search("");
    ui.input_from = "bob@example.invalid".to_string();
    ui.search("");
    assert_eq!(ui.chips.len(), 4);
    let joined = ui.chips.join(" | ");
    assert!(!joined.contains("ana@"));
    assert!(ui.chips[0].starts_with("From: bob@example.invalid"));

    let mut ui = SearchUi::boot();
    ui.input_from = "ana@example.invalid".to_string();
    ui.input_attachment = true;
    ui.search("");
    let before = ui.chips.join(" | ");
    assert!(before.contains("From: ana@example.invalid"));
    assert!(before.contains("Folder: inbox"));
    assert!(before.contains("Has attachment"));
    ui.clear_calls();
    ui.set_categories(&["Projects"]);
    assert_eq!(ui.chips.join(" | "), before, "search chips untouched");
    assert!(!ui.category_hidden, "the category row becomes visible");
    assert!(ui
        .category_chips
        .join(" | ")
        .contains("Category filter: Projects"));
    assert_eq!(ui.calls.len(), 1);
    assert!(ui.calls[0].url.contains("label=Projects"));
    ui.clear_calls();
    ui.set_categories(&[]);
    assert!(ui.category_hidden, "clearing the category hides its row");
    assert_eq!(ui.chips.join(" | "), before);

    let mut ui = SearchUi::boot();
    ui.input_from = "ana@example.invalid".to_string();
    ui.input_attachment = true;
    ui.search("");
    ui.clear_calls();
    ui.append_page_one(50);
    assert!(ui.load_more(THREE_CHIP_CURSOR));
    assert!(!ui.sentinel_present);
    let call = &ui.calls[0];
    assert_eq!(call.target.as_deref(), Some("#mail-list .search-results"));
    assert_eq!(call.swap.as_deref(), Some("beforeend"));
    let params = parse_query(&call.url);
    assert_eq!(params.get("cursor").map(String::as_str), Some(THREE_CHIP_CURSOR));
    assert_eq!(params.get("from").map(String::as_str), Some("ana@example.invalid"));
    assert_eq!(params.get("folder").map(String::as_str), Some("inbox"));
    assert_eq!(params.get("has_attachment").map(String::as_str), Some("true"));
    assert!(!params.contains_key("q"));
    assert_eq!(params.get("limit").map(String::as_str), Some("50"));
    assert_eq!(ui.results_rows, 51);
}

#[test]
fn shipped_search_modules_and_server_keep_independent_binds() {
    let search = suite("mail/modules/04_search_accounts.js");
    let categories = suite("mail/modules/10b_mail_categories.js");
    for needle in [
        "var MAIL_SEARCH_LIMIT = 50;",
        "params.set(\"from\", state.from)",
        "params.set(\"folder\", state.folder)",
        "params.set(\"has_attachment\", \"true\")",
        "params.set(\"unread_only\", \"true\")",
        "params.set(\"date_from\", state.dateFrom)",
        "params.set(\"limit\", String(MAIL_SEARCH_LIMIT))",
        "var shouldShow = !!filters.hidden;",
        "filters.hidden = !shouldShow;",
        "toggle.setAttribute(\"aria-expanded\", String(shouldShow))",
        "var MAIL_SEARCH_STORE = \"gb-mail-search-state\";",
        "This row is owned by search alone",
        "target: append ? \"#mail-list .search-results\" : \"#mail-list\"",
        "swap: append ? \"beforeend\" : \"innerHTML\"",
        "params.set(\"cursor\", record.cursor)",
    ] {
        require_text(&search, needle, "mail search contract");
    }
    for needle in [
        "function categoryChipHost()",
        "document.getElementById(\"mail-category-chips\")",
        "\"Category filter: {names}\"",
        "params.push(\"label=\" + encodeURIComponent(activeFilter.join(\",\")))",
        "clear.addEventListener(\"click\", function () { setCategories([]); });",
    ] {
        require_text(&categories, needle, "mail category contract");
    }
    let render_start = categories
        .find("function renderFilterChips()")
        .unwrap_or(0);
    let render_end = categories.find("function listUrl()").unwrap_or(categories.len());
    let render_body = &categories[render_start..render_end.max(render_start)];
    assert!(
        !render_body.contains("mail-search-chips"),
        "category renderer never writes the search chip host"
    );

    let query = read("botserver/crates/botemail/src/search_query.rs");
    let handler = read("botserver/crates/botemail/src/search_handler.rs");
    for needle in [
        "LOWER(from_address) LIKE $9",
        "received_at < $6",
        "id < $7",
        "LIMIT $8",
        "parse_bool_filter",
        "\"true\"",
    ] {
        require_text(&query, needle, "server query binds");
    }
    assert!(!query.contains("LIMIT 50"), "page size is bound, not hard-coded");
    for needle in [".get(\"from\")", "params.get(\"cursor\")", "params.get(\"limit\")"] {
        require_text(&handler, needle, "server handler binds");
    }
}

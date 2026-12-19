use super::support::{count_matches, file_exists, require_match, require_text, suite};

#[test]
fn store_files_exist() {
    assert!(file_exists("botui/ui/suite/store/store.js"), "store.js missing");
    assert!(file_exists("botui/ui/suite/store/store.html"), "store.html missing");
}

#[test]
fn store_mounts_after_load_when_ready_state_complete() {
    let src = suite("store/store.js");
    require_match(&src, r"readyState", "store.js missing readyState guard");
    require_text(&src, r#"if (document.readyState === "loading")"#, "loading guard");
    require_text(
        &src,
        r#"document.addEventListener("DOMContentLoaded", bootStore, { once: true });"#,
        "deferred boot when loading",
    );
    require_text(&src, "bootStore();", "immediate boot when ready");
    let html = suite("store/store.html");
    for id in ["gb-store", "storeSearch", "storeCats", "storeGrid"] {
        require_text(&html, &format!(r#"id="{id}""#), "store shell id");
    }
    require_text(&src, r#"document.getElementById("storeGrid")"#, "store grid marker");
}

#[test]
fn store_search_input_has_at_most_one_listener() {
    let src = suite("store/store.js");
    require_text(&src, "search.dataset.gbStoreInit", "search init guard");
    require_text(&src, r#"search.dataset.gbStoreInit = "1";"#, "search guard set");
    require_text(&src, r#"search.addEventListener("input""#, "search input listener");
    assert!(
        count_matches(&src, r#"search.addEventListener("input""#) <= 1,
        "expected <=1 input listener on storeSearch"
    );
    require_text(&src, r#"search.addEventListener("keydown""#, "enter key listener");
}

#[test]
fn store_renders_hostile_input_as_text() {
    let src = suite("store/store.js");
    require_text(&src, "function escapeHtml(s)", "escapeHtml helper");
    require_text(&src, "escapeHtml(a.title)", "catalog title escaped");
    require_text(&src, "escapeHtml(a.description || \"\")", "catalog description escaped");
    require_text(&src, "escapeHtml(app.category)", "detail category escaped");
}

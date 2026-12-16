use super::support::{count_matches, file_exists, require_match, require_text, suite};

fn recycle_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[test]
fn recycle_files_exist() {
    assert!(file_exists("botui/ui/suite/recycle/recycle.js"), "recycle.js missing");
    assert!(file_exists("botui/ui/suite/recycle/recycle.html"), "recycle.html missing");
    assert!(
        file_exists("botui/ui/suite/recycle/modules/01_helpers.js"),
        "recycle helper module missing"
    );
}

#[test]
fn recycle_mounts_after_load_ready_state_complete() {
    let src = suite("recycle/recycle.js");
    let html = suite("recycle/recycle.html");
    require_match(&src, r"readyState", "recycle.js missing readyState guard");
    require_text(&src, "if (document.readyState === \"loading\")", "loading guard");
    require_text(
        &src,
        "document.addEventListener(\"DOMContentLoaded\", bootRecycle, { once: true });",
        "deferred boot",
    );
    for id in ["gb-recycle", "recycleList", "recycleEmpty", "recycleRefresh"] {
        require_text(&html, &format!("id=\"{id}\""), "recycle html id");
    }
    require_text(&html, "id=\"recycleList\"", "recycle list marker present");
    require_text(&src, "function bootRecycle()", "boot function");
    require_text(&src, "window.GBRecycle = { load: load, restore: restore, empty: empty };", "recycle api export");
}

#[test]
fn recycle_one_listener_per_control_refresh() {
    let src = suite("recycle/recycle.js");
    assert_eq!(
        count_matches(&src, "if (refresh) refresh.addEventListener(\"click\", load);"),
        1,
        "expected <=1 click listener on recycleRefresh"
    );
    assert_eq!(
        count_matches(&src, "refresh.addEventListener(\"click\", load)"),
        1,
        "refresh binding appears once"
    );
    assert_eq!(
        count_matches(&src, "if (emptyButton) emptyButton.addEventListener(\"click\", empty);"),
        1,
        "empty trash binding appears once"
    );
    require_text(&src, "function bootRecycle()", "single boot entry point");
}

#[test]
fn recycle_hostile_input_as_text_escape_html_present() {
    let src = suite("recycle/recycle.js");
    assert!(
        src.contains("escapeHtml") || src.contains("textContent"),
        "recycle should escape/render hostile names as text"
    );
    let helpers = suite("recycle/modules/01_helpers.js");
    require_text(&helpers, "function escapeHtml(value)", "escape helper present");
    require_text(
        &helpers,
        ".replace(/&/g, \"&amp;\")\n      .replace(/</g, \"&lt;\")\n      .replace(/>/g, \"&gt;\")\n      .replace(/\"/g, \"&quot;\")\n      .replace(/'/g, \"&#39;\");",
        "escape replacements",
    );
    assert_eq!(
        recycle_escape("<img src=x onerror=\"alert('x')\">&"),
        "&lt;img src=x onerror=&quot;alert(&#39;x&#39;)&quot;&gt;&amp;"
    );
    for needle in ["escapeHtml(name)", "escapeAttr(destination)"] {
        require_text(&src, needle, "recycle uses escape helpers");
    }
}

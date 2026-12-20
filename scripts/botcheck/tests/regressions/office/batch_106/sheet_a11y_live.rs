use super::support::{between, count_matches, forbid_text, ordered, read, require_text};

const A11Y: &str = "botui/ui/suite/sheet/js/constants/03a_grid_a11y.js";
const RENDER: &str = "botui/ui/suite/sheet/js/constants/03_grid_render.js";

fn contains(rel: &str, needle: &str, message: &str) {
    let src = read(rel);
    assert!(
        src.contains(needle),
        "{message} <{needle}> in {rel}"
    );
}

#[test]
fn sheet_a11y_live_region_is_body_hosted_window_scoped_and_idempotent() {
    let a11y = read(A11Y);

    contains(A11Y, "VirtualGrid.initA11y = function () {", "initA11y is shipped");
    contains(
        A11Y,
        "var liveId = \"gb-sheet-a11y-live-\" + (this.windowId || \"main\");",
        "window-scoped live-region id expression is shipped",
    );

    let live = between(
        &a11y,
        "var liveId = \"gb-sheet-a11y-live-\" + (this.windowId || \"main\");",
        "this.a11yRowGroup = document.createElement(\"div\");",
        "live region setup",
    );

    require_text(
        &live,
        "\"gb-sheet-a11y-live-\" + (this.windowId || \"main\")",
        "live-region id is scoped per window",
    );
    require_text(&live, "this.a11yLive.id = liveId;", "computed id is assigned to the node");

    require_text(
        &live,
        "var existingLive = document.getElementById(liveId);",
        "existing live region is looked up by window-scoped id",
    );
    require_text(&live, "if (existingLive) {", "reuse branch guards on an existing node");
    require_text(
        &live,
        "this.a11yLive = existingLive;",
        "existing node is repointed/reused",
    );
    ordered(
        &live,
        "document.getElementById(liveId)",
        "document.body.appendChild(this.a11yLive);",
        "idempotency lookup must precede any body append",
    );

    require_text(
        &live,
        "this.a11yLive.setAttribute(\"role\", \"status\");",
        "role=status retained",
    );
    require_text(
        &live,
        "this.a11yLive.setAttribute(\"aria-live\", \"polite\");",
        "aria-live=polite retained",
    );
    require_text(
        &live,
        "this.a11yLive.setAttribute(\"aria-atomic\", \"true\");",
        "aria-atomic=true retained",
    );

    require_text(
        &live,
        "document.body.appendChild(this.a11yLive);",
        "live region is hosted on document.body",
    );
    forbid_text(
        &live,
        "this.root.appendChild(this.a11yLive)",
        "live region must NOT be hosted on this.root (detaches on root rebuild)",
    );
}

#[test]
fn announce_rehosts_detached_live_region_and_uses_text_content_only() {
    let a11y = read(A11Y);

    contains(
        A11Y,
        "VirtualGrid.announce = function (text, immediate) {",
        "announce prototype method is shipped",
    );

    let announce = between(
        &a11y,
        "VirtualGrid.announce = function (text, immediate) {",
        "VirtualGrid.cellLabel = function (",
        "announce method",
    );

    require_text(
        &announce,
        "if (!text || !this.a11yLive) return;",
        "empty text / missing node is guarded",
    );
    require_text(&announce, "var live = this.a11yLive;", "live node is captured locally");

    let rehost = "if (!live.isConnected && document.body) document.body.appendChild(live);";
    require_text(&announce, rehost, "detached node is re-hosted on document.body");
    ordered(
        &announce,
        rehost,
        "live.textContent = text + suffix;",
        "defensive re-host must run before writing text",
    );

    require_text(
        &announce,
        "live.textContent === text ?",
        "repeated-message alternation reads textContent",
    );
    require_text(
        &announce,
        "live.textContent = text + suffix;",
        "message is written via textContent",
    );
    forbid_text(
        &announce,
        "innerHTML",
        "announce must write textContent only (no innerHTML)",
    );

    require_text(&announce, "if (immediate) write();", "immediate write path retained");
    require_text(
        &announce,
        "this.a11yAnnounceTimer = setTimeout(write, A11Y_DEBOUNCE_MS);",
        "debounced write path retained",
    );
}

#[test]
fn repeated_grid_init_keeps_single_body_live_region_and_announce_api_unchanged() {
    let a11y = read(A11Y);
    let render = read(RENDER);

    contains(RENDER, "VirtualGrid.init = function (host) {", "grid init is shipped");
    contains(A11Y, "VirtualGrid.initA11y = function () {", "initA11y is shipped");
    contains(
        A11Y,
        "if (!this.root || this.a11yGridId) return;",
        "initA11y early-return guard is shipped",
    );

    let init = between(
        &render,
        "VirtualGrid.init = function (host) {",
        "VirtualGrid.renderHeaders = function () {",
        "VirtualGrid.init body",
    );
    require_text(
        &init,
        "this.root = document.createElement(\"div\");",
        "init rebuilds the grid root on every (re-)init",
    );
    require_text(
        &init,
        "if (typeof this.initA11y === \"function\") this.initA11y();",
        "init invokes initA11y on the rebuilt grid",
    );
    ordered(
        &init,
        "this.root = document.createElement(\"div\");",
        "if (typeof this.initA11y === \"function\") this.initA11y();",
        "root must be rebuilt before a11y is initialized",
    );

    let live = between(
        &a11y,
        "var liveId = \"gb-sheet-a11y-live-\" + (this.windowId || \"main\");",
        "this.a11yRowGroup = document.createElement(\"div\");",
        "live region setup",
    );
    require_text(
        &live,
        "var existingLive = document.getElementById(liveId);",
        "repeated init reuses the existing node by window-scoped id",
    );
    require_text(&live, "if (existingLive) {", "reuse branch prevents a duplicate node");

    assert_eq!(
        count_matches(&a11y, "this.a11yLive = document.createElement(\"div\");"),
        1,
        "live node is created exactly once (reuse branch otherwise)"
    );
    assert_eq!(
        count_matches(&a11y, "document.body.appendChild(this.a11yLive);"),
        1,
        "live node is appended to body exactly once"
    );

    contains(
        A11Y,
        "VirtualGrid.announce = function (text, immediate) {",
        "grid.announce(text, immediate) signature is unchanged",
    );
    contains(
        A11Y,
        "D.GridProto[k] = VirtualGrid[k];",
        "announce is synced onto GridProto (per-window grids) in a11y module",
    );
    contains(
        RENDER,
        "D.GridProto[_k3] = VirtualGrid[_k3];",
        "announce is synced onto GridProto (per-window grids) in render module",
    );
    assert!(
        count_matches(&a11y, "this.announce(") >= 2,
        "grid.announce() call sites are retained"
    );
}

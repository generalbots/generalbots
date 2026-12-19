use super::support::{absent, between, ordered, require_file, require_text};

const SUITE_CSS: &str = "botui/ui/suite/css/suite.css";
const THEME_CSS: &str = "botui/ui/suite/sheet/css/99_theme.css";
const TOOLBAR_CSS: &str = "botui/ui/suite/sheet/css/01_toolbar.css";

const TOOLBAR_SELECTORS: &str =
    ".docs-toolbar, .sheet-toolbar, .slides-toolbar, .editor-toolbar, .paper-toolbar {";
const ROW_OVERRIDE_START: &str = ".sheet-app.sheet-app .sheet-toolbar-row-main,";
const ROW_OVERRIDE_END: &str = ".sheet-app.sheet-app .sheet-name-input {";

#[test]
fn sheet_toolbar_and_both_rows_resolve_suite_surface_to_office_skin() {
    let suite = between(
        SUITE_CSS,
        TOOLBAR_SELECTORS,
        ".docs-toolbar .btn-icon, .sheet-toolbar .btn-icon, .slides-toolbar .btn-icon,",
    );
    require_text(
        &suite,
        "background: var(--surface-raised, var(--surface)) !important;",
        "office toolbars are painted with the surface tokens under !important",
    );
    require_text(
        &suite,
        "border-bottom: 1px solid var(--border-color, var(--border)) !important;",
        "office toolbar separator is !important too",
    );

    let scope = between(
        THEME_CSS,
        ".sheet-app.sheet-app {",
        ".sheet-app.sheet-app .sheet-toolbar {",
    );
    require_text(
        &scope,
        "#theme",
        "suite.css toolbar theming rationale is documented",
    );
    ordered(
        &scope,
        &[
            "--surface: var(--id-surface);",
            "--surface-raised: var(--id-surface-solid);",
            "--surface-hover: var(--id-fill);",
        ],
        "scoped office surface tokens",
    );

    require_file(TOOLBAR_CSS, ".sheet-toolbar-row {", "shared row base is shipped");
    require_file(TOOLBAR_CSS, ".sheet-toolbar-row-main", "first row class is shipped");
    require_file(TOOLBAR_CSS, ".sheet-toolbar-row-format", "format row class is shipped");

    let rows = between(THEME_CSS, ROW_OVERRIDE_START, ROW_OVERRIDE_END);
    ordered(
        &rows,
        &[
            ".sheet-app.sheet-app .sheet-toolbar-row-main,",
            ".sheet-app.sheet-app .sheet-toolbar-row-format {",
            "background: var(--surface-raised, var(--id-surface-solid));",
        ],
        "themed row override",
    );
}

#[test]
fn no_hardcoded_near_white_background_remains_on_first_toolbar_row() {
    let rows = between(THEME_CSS, ROW_OVERRIDE_START, ROW_OVERRIDE_END);
    require_text(
        &rows,
        "background: var(--surface-raised, var(--id-surface-solid));",
        "row background is the themed office surface token",
    );
    absent(
        &rows,
        &[
            "#fff",
            "#ffffff",
            "white",
            "--palette-ffffff",
            "--palette-f1f5f9",
            "--palette-f8fafc",
        ],
        "hardcoded near-white fill in the themed row override",
    );

    let main = between(
        TOOLBAR_CSS,
        ".sheet-toolbar-row-main {",
        ".sheet-toolbar-row-format {",
    );
    require_text(
        &main,
        "border-bottom: 1px solid var(--id-line);",
        "first-row base rule is the themed separator rule",
    );
    absent(
        &main,
        &["background:", "background-color:"],
        "hardcoded first-row background in base CSS",
    );
}

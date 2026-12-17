//! Product-source check retained from `webtest-docs-table/00_harness.js`.

use super::support::require_file;

#[test]
fn table_harness_contract_covers_table_modules_and_css() {
    for rel in [
        "docs/modules/33_tables_model.js",
        "docs/modules/33b_tables_commit.js",
        "docs/modules/35_tables_ui.js",
        "docs/modules/35c_tables_toolbar_placement.js",
        "docs/modules/35b_tables_dialogs.js",
        "docs/modules/34b_tables_format.js",
        "docs/modules/37_tables_nav.js",
        "docs/docs-tables.css",
        "docs/docs.html",
    ] {
        require_file(rel);
    }
}

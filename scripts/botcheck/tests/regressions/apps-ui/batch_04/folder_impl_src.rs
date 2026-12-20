//! Converted feature test module (was `ui-tests-batch-04` / `src/bin/ui_tests_batch_04/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of botui/tests batch 04 (pending.txt lines 25-32):
//!
//!   * delayed_work_authorization.test.js
//!   * desktop_surfaces.test.js
//!   * drive_knowledge_toggle.test.js
//!   * drive_preview_parse.test.js
//!   * drive_preview_render.test.js
//!   * fragment_escaping_regression.test.js
//!   * i18n_catalog.test.js
//!   * i18n_ui_audit.test.js
//!
//! The static suites read the repository directly. The Drive preview and
//! knowledge-toggle VM/DOM tests are reimplemented in Rust under
//! `ui_tests_batch_04/` with the original fixtures and assertions; no Node or
//! Python process is spawned.


#[cfg(test)]
mod tests {
    use super::folder_impl_src::drive_preview_cases::{
        drive_preview_parse_checks, drive_preview_render_checks,
    };
    use super::folder_impl_src::find_repo_root;
    use super::folder_impl_src::knowledge_toggle::drive_knowledge_toggle_checks;
    use super::folder_impl_src::static_suites::{
        delayed_work_authorization_checks, desktop_surfaces_checks,
        fragment_escaping_regression_checks, i18n_catalog_checks, i18n_ui_audit_checks,
    };

    #[test]
    fn delayed_work_authorization() {
        let root = find_repo_root();
        delayed_work_authorization_checks(&root).assert_clean("delayed_work_authorization");
    }

    #[test]
    fn desktop_surfaces() {
        let root = find_repo_root();
        desktop_surfaces_checks(&root).assert_clean("desktop_surfaces");
    }

    #[test]
    fn drive_knowledge_toggle() {
        let root = find_repo_root();
        drive_knowledge_toggle_checks(&root).assert_clean("drive_knowledge_toggle");
    }

    #[test]
    fn drive_preview_parse() {
        let root = find_repo_root();
        drive_preview_parse_checks(&root).assert_clean("drive_preview_parse");
    }

    #[test]
    fn drive_preview_render() {
        let root = find_repo_root();
        drive_preview_render_checks(&root).assert_clean("drive_preview_render");
    }

    #[test]
    fn fragment_escaping_regression() {
        let root = find_repo_root();
        fragment_escaping_regression_checks(&root)
            .assert_clean("fragment_escaping_regression");
    }

    #[test]
    fn i18n_catalog() {
        let root = find_repo_root();
        i18n_catalog_checks(&root).assert_clean("i18n_catalog");
    }

    #[test]
    fn i18n_ui_audit() {
        let root = find_repo_root();
        i18n_ui_audit_checks(&root).assert_clean("i18n_ui_audit");
    }
}

#[cfg(test)]
#[path = "mod.rs"]
mod folder_impl_src;

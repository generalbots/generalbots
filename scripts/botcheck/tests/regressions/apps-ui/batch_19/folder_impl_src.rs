//! Converted feature test module (was `ui-tests-batch-19` / `src/bin/ui_tests_batch_19/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the assigned offline UI regression tests (pending list 145-152).
//!
//! Mapped JavaScript files:
//!   * botui/ui/suite/mail/tests/4141_compose_close_test.js
//!   * botui/ui/suite/mail/tests/issue_3890_template_compose_test.js
//!   * botui/ui/suite/people/tests/dedupe_test.js
//!   * botui/ui/suite/tests/3270_fidelity_notice_test.js
//!   * botui/ui/suite/tests/3301_docs_refusal_notice_test.js
//!   * botui/ui/suite/tests/3314_edition_precedence.js
//!   * botui/ui/suite/tests/3357_business_areas_test.js
//!   * botui/ui/suite/tests/3379_close_all_test.js
//!
//! The DOM/VM behaviour is reimplemented in Rust. Node and Python are never
//! spawned, and all static/CSS/HTML fixtures are read from the checkout.

#[cfg(test)]

#[cfg(test)]
mod tests {
    #[test]
    fn compose_close_4141() {
        crate::apps_ui::batch_19::folder_impl_src::mail_compose_close::run();
    }

    #[test]
    fn template_compose_3890() {
        crate::apps_ui::batch_19::folder_impl_src::mail_template_compose::run();
    }

    #[test]
    fn people_dedupe_3388() {
        crate::apps_ui::batch_19::folder_impl_src::people_dedupe::run();
    }

    #[test]
    fn fidelity_notice_3270() {
        crate::apps_ui::batch_19::folder_impl_src::office_tests::run_3270();
    }

    #[test]
    fn docs_refusal_notice_3301() {
        crate::apps_ui::batch_19::folder_impl_src::office_tests::run_3301();
    }

    #[test]
    fn edition_precedence_3314() {
        crate::apps_ui::batch_19::folder_impl_src::edition_tests::run();
    }

    #[test]
    fn business_areas_3357() {
        crate::apps_ui::batch_19::folder_impl_src::business_areas::run();
    }

    #[test]
    fn close_all_windows_3379() {
        crate::apps_ui::batch_19::folder_impl_src::close_all::run();
    }
}

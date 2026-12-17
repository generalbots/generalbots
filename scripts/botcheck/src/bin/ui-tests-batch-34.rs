//! Rust port of the offline UI regression tests assigned in pending lines 265-272.
//!
//! Ported JavaScript suites:
//!   * botui/ui/suite/tests/issue_3622_security_hygiene_test.js
//!   * botui/ui/suite/tests/issue_3654_gbopen_popup_migration_offline.js
//!   * botui/ui/suite/tests/issue_3655_shared_session_offline.js
//!   * botui/ui/suite/tests/issue_3657_offline.js
//!   * botui/ui/suite/tests/issue_3658_offline.js
//!   * botui/ui/suite/tests/issue_3659_toolbar_overflow_shared_offline.js
//!   * botui/ui/suite/tests/issue_3659_toolbar_overflow_sheet_offline.js
//!   * botui/ui/suite/tests/issue_3659_toolbar_overflow_xrm_offline.js
//!
//! The JavaScript VM/DOM suites are re-modelled in Rust (no node/python spawn).

#[cfg(test)]
#[path = "ui_tests_batch_34/support.rs"]
mod support;
#[cfg(test)]
#[path = "ui_tests_batch_34/dom.rs"]
mod dom;
#[cfg(test)]
#[path = "ui_tests_batch_34/static_guards.rs"]
mod static_guards;
#[cfg(test)]
#[path = "ui_tests_batch_34/suite_session.rs"]
mod suite_session;
#[cfg(test)]
#[path = "ui_tests_batch_34/gbopen.rs"]
mod gbopen;
#[cfg(test)]
#[path = "ui_tests_batch_34/theme.rs"]
mod theme;
#[cfg(test)]
#[path = "ui_tests_batch_34/frame.rs"]
mod frame;
#[cfg(test)]
#[path = "ui_tests_batch_34/overflow.rs"]
mod overflow;
#[cfg(test)]
#[path = "ui_tests_batch_34/overflow_fixtures.rs"]
mod overflow_fixtures;
#[cfg(test)]
#[path = "ui_tests_batch_34/overflow_sheet.rs"]
mod overflow_sheet;
#[cfg(test)]
#[path = "ui_tests_batch_34/overflow_xrm.rs"]
mod overflow_xrm;
#[cfg(test)]
#[path = "ui_tests_batch_34/overflow_static.rs"]
mod overflow_static;
#[cfg(test)]
#[path = "ui_tests_batch_34/frame_static.rs"]
mod frame_static;
#[cfg(test)]
#[path = "ui_tests_batch_34/theme_fixtures.rs"]
mod theme_fixtures;

fn main() {
    println!("ui-tests-batch-34: run with --test to execute the ported offline assertions");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{find_root, is_match, read_rel, LOCALES};

    fn expect_ok(result: Result<(), String>) {
        if let Err(error) = result {
            assert!(false, "{error}");
        }
    }

    #[test]
    fn issue_3622_security_hygiene_guards() {
        let root = match find_root() {
            Ok(root) => root,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        expect_ok(static_guards::run_3622(&root));
    }

    #[test]
    fn issue_3654_gbopen_popup_model() {
        expect_ok(gbopen::run_fixture_checks());
    }

    #[test]
    fn issue_3654_static_surfaces_and_modal_queue() {
        let root = match find_root() {
            Ok(root) => root,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        expect_ok(static_guards::run_3654_static(&root));
        match static_guards::modal_queue_fixture() {
            Ok((queue, first, second)) => {
                assert_eq!(queue.result(first), Some(true));
                assert!(queue.result(second).is_none());
            }
            Err(error) => assert!(false, "{error}"),
        }
        let guard = match read_rel(&root, "scripts/botcheck/src/bin/check-native-dialogs.rs") {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        assert!(guard.contains("ALLOWED_OPEN_FILES"), "Rust native dialog guard present");
        assert!(guard.contains("--self-test"), "Rust native dialog guard self-test present");
    }

    #[test]
    fn issue_3655_shared_session_guard() {
        let root = match find_root() {
            Ok(root) => root,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        expect_ok(suite_session::run_3655(&root));
    }

    #[test]
    fn issue_3657_theme_atomic_switch() {
        expect_ok(theme_fixtures::run_fixture_checks());
        let root = match find_root() {
            Ok(root) => root,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        for locale in LOCALES {
            let rel = format!("botlib/locales/{locale}/ui-settings.ftl");
            let catalog = match read_rel(&root, &rel) {
                Ok(text) => text,
                Err(error) => {
                    assert!(false, "{error}");
                    return;
                }
            };
            assert!(
                is_match(&catalog, r"(?m)^theme-load-failed-title\s*=").unwrap_or(false),
                "{locale} missing theme-load-failed-title"
            );
            assert!(
                is_match(&catalog, r"(?m)^theme-load-failed-body\s*=").unwrap_or(false),
                "{locale} missing theme-load-failed-body"
            );
            assert!(
                is_match(&catalog, r"(?m)^theme-updated\s*=\s*\S").unwrap_or(false),
                "{locale} missing theme-updated"
            );
        }
    }

    #[test]
    fn issue_3658_frame_adopt_and_registry() {
        expect_ok(frame_static::run_fixture_checks());
    }

    #[test]
    fn issue_3658_frame_static_contract() {
        let root = match find_root() {
            Ok(root) => root,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        expect_ok(frame_static::run_3658_static(&root));
    }

    #[test]
    fn issue_3659_shared_overflow_fixtures() {
        expect_ok(overflow_fixtures::run_shared_fixture_checks());
    }

    #[test]
    fn issue_3659_shared_overflow_static() {
        let root = match find_root() {
            Ok(root) => root,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        expect_ok(overflow_static::run_3659_shared_static(&root));
    }

    #[test]
    fn issue_3659_sheet_overflow_fixtures() {
        expect_ok(overflow_sheet::run_sheet_fixture_checks());
    }

    #[test]
    fn issue_3659_sheet_overflow_static() {
        let root = match find_root() {
            Ok(root) => root,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        expect_ok(overflow_static::run_3659_sheet_static(&root));
    }

    #[test]
    fn issue_3659_xrm_overflow_fixtures_and_presets() {
        expect_ok(overflow_xrm::run_xrm_fixture_checks());
        expect_ok(overflow_xrm::run_preset_checks());
    }

    #[test]
    fn issue_3659_xrm_overflow_static() {
        let root = match find_root() {
            Ok(root) => root,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        expect_ok(overflow_static::run_3659_xrm_static(&root));
    }
}

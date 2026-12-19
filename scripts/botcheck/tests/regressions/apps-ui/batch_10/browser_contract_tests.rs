use crate::apps_ui::batch_10::batch_common::browser_contract::*;
use crate::apps_ui::batch_10::batch_common::cdp_client::BrowserInfo;
use crate::apps_ui::batch_10::batch_common::cdp_page::OpenOptions;
use crate::apps_ui::batch_10::batch_common::cdp_ws::CdpError;
use crate::apps_ui::batch_10::common;
use serde_json::json;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

struct MockPage {
    browser: String,
    closed: Rc<Cell<bool>>,
}

impl ContractPage for MockPage {
    fn browser_name(&self) -> String {
        self.browser.clone()
    }

    fn close(&mut self) {
        self.closed.set(true);
    }
}

#[test]
fn exit_codes_and_no_browser_classification_match_contract() {
    assert_eq!(EXIT_OK, 0);
    assert_eq!(EXIT_ASSERTION, 1);
    assert_eq!(EXIT_LAUNCH, 2);
    assert_eq!(EXIT_HARNESS, 3);
    assert_eq!(EXIT_SKIP, 4);
    assert_eq!(NO_BROWSER_CODES.len(), 2);
    assert_eq!(NO_BROWSER_CODES[0], "CDP_ENDPOINT_UNREACHABLE");
    assert_eq!(NO_BROWSER_CODES[1], "CDP_NOT_BROWSER");
    assert!(is_no_browser(&ContractError::launch_failure(
        "CDP_ENDPOINT_UNREACHABLE",
        "x",
        None
    )));
    assert!(is_no_browser(&ContractError::launch_failure(
        "CDP_NOT_BROWSER",
        "x",
        None
    )));
    assert!(!is_no_browser(&ContractError::launch_failure(
        "CDP_TAB_LIMIT",
        "x",
        None
    )));
    assert!(!is_no_browser(&ContractError::assertion("x")));
    assert_eq!(
        classify_failure(&ContractError::assertion("expected true")),
        "assertion"
    );
    assert_eq!(
        classify_failure(&ContractError::launch_failure("X", "no browser", None)),
        "launch"
    );
    assert!(format_failure(&ContractError::assertion("expected true")).starts_with("FAIL expected true"));
    let launch = ContractError::launch_failure("X", "no browser", None);
    assert_eq!(format_failure(&launch), "LAUNCH-FAIL X: no browser");
    assert_eq!(
        skip_message("missing browser contract", &launch),
        "SKIP missing browser contract: no Chrome/Firefox DevTools browser (X: no browser)"
    );
    let stacked = format_failure_with_stack(
        &ContractError::assertion("boom"),
        Some("line1\nline2\nline3\nline4\nline5"),
    );
    assert_eq!(stacked, "FAIL boom\nline1\nline2\nline3\nline4");
    assert_eq!(format_failure_with_stack(&launch, Some("ignored")), "LAUNCH-FAIL X: no browser");
    let with_cause = launch_failure_from_json(Some(&json!({"code": 1})), "Y", "msg");
    assert_eq!(with_cause.cause, Some("{\"code\":1}".to_string()));
}

#[test]
fn detect_browser_and_open_page_wrap_client_failures_as_launch() {
    let env = HashMap::new();
    let detected = detect_browser_with(&env, |_env| -> Result<BrowserInfo, CdpError> {
        Err(CdpError::failure("CDP_NOT_BROWSER", "not a browser"))
    });
    match detected {
        Ok(_) => assert!(false, "must fail"),
        Err(error) => {
            assert_eq!(error.name, "LaunchFailure");
            assert_eq!(error.kind.as_deref(), Some("launch"));
            assert_eq!(error.code.as_deref(), Some("CDP_NOT_BROWSER"));
            assert_eq!(error.message, "not a browser");
            assert_eq!(error.cause.as_deref(), Some("not a browser"));
        }
    }
    let missing_code = detect_browser_with(&env, |_env| -> Result<BrowserInfo, CdpError> {
        Err(CdpError::failure("", "no code"))
    });
    match missing_code {
        Ok(_) => assert!(false, "must fail"),
        Err(error) => {
            assert_eq!(error.code.as_deref(), Some("CDP_ERROR"));
        }
    }
    let mut dead_env = HashMap::new();
    if let Some(port) = common::dead_port() {
        dead_env.insert(
            "GB_CDP_ENDPOINT".to_string(),
            format!("http://127.0.0.1:{port}"),
        );
        match open_page_with_env(OpenOptions::default(), &dead_env) {
            Ok(_) => assert!(false, "closed port must not open a page"),
            Err(error) => {
                assert_eq!(error.code.as_deref(), Some("CDP_ENDPOINT_UNREACHABLE"));
                assert!(is_no_browser(&error));
            }
        }
    }
    match detect_browser_with(&env, |_env| -> Result<BrowserInfo, CdpError> {
        Ok(BrowserInfo {
            endpoint: "http://127.0.0.1:9222".to_string(),
            browser: "Chrome/999.0.0.0".to_string(),
            version: json!({}),
            websocket_debugger_url: "ws://127.0.0.1:9222/devtools/browser/x".to_string(),
            family: "chrome".to_string(),
        })
    }) {
        Ok(info) => assert_eq!(info.browser, "Chrome/999.0.0.0"),
        Err(_) => assert!(false, "expected detection to succeed"),
    }
}

#[test]
fn run_contract_reports_pass_assertion_launch_and_skip_with_exit_codes() {
    let closed = Rc::new(Cell::new(false));
    let close_flag = Rc::clone(&closed);
    let passed = run_contract::<MockPage, _, _>(
        "offline fake contract",
        move || -> Result<MockPage, ContractError> {
            Ok(MockPage {
                browser: "Chrome/999.0.0.0".to_string(),
                closed: Rc::clone(&close_flag),
            })
        },
        |_page: &mut MockPage| -> Result<(), ContractError> { Ok(()) },
    );
    assert_eq!(passed.status, "passed");
    assert_eq!(passed.exit_code, EXIT_OK);
    assert_eq!(passed.reason, None);
    assert_eq!(passed.stdout, vec!["PASS offline fake contract (Chrome/999.0.0.0)".to_string()]);
    assert!(passed.stderr.is_empty());
    assert!(closed.get());

    let closed = Rc::new(Cell::new(false));
    let close_flag = Rc::clone(&closed);
    let failed = run_contract::<MockPage, _, _>(
        "assertion contract",
        move || -> Result<MockPage, ContractError> {
            Ok(MockPage {
                browser: "Chrome/999.0.0.0".to_string(),
                closed: Rc::clone(&close_flag),
            })
        },
        |_page: &mut MockPage| -> Result<(), ContractError> {
            Err(ContractError::assertion("expected true"))
        },
    );
    assert_eq!(failed.status, "assertion");
    assert_eq!(failed.exit_code, EXIT_ASSERTION);
    assert_eq!(failed.reason.as_deref(), Some("expected true"));
    assert!(failed.stderr.iter().any(|line| line.starts_with("FAIL expected true")));
    assert!(closed.get());

    let closed = Rc::new(Cell::new(false));
    let close_flag = Rc::clone(&closed);
    let launch_failed = run_contract::<MockPage, _, _>(
        "launch body contract",
        move || -> Result<MockPage, ContractError> {
            Ok(MockPage {
                browser: "Chrome/999.0.0.0".to_string(),
                closed: Rc::clone(&close_flag),
            })
        },
        |_page: &mut MockPage| -> Result<(), ContractError> {
            Err(ContractError::launch_failure("LAUNCHY", "body launch", None))
        },
    );
    assert_eq!(launch_failed.status, "launch");
    assert_eq!(launch_failed.exit_code, EXIT_LAUNCH);
    assert!(closed.get());

    let body_ran = Rc::new(Cell::new(false));
    let body_flag = Rc::clone(&body_ran);
    let skipped = run_contract::<MockPage, _, _>(
        "missing browser contract",
        || -> Result<MockPage, ContractError> {
            Err(ContractError::launch_failure("CDP_ENDPOINT_UNREACHABLE", "dead", None))
        },
        move |_page: &mut MockPage| -> Result<(), ContractError> {
            body_flag.set(true);
            Err(ContractError::assertion("the contract body must not run without a browser"))
        },
    );
    assert_eq!(skipped.status, "skipped");
    assert_eq!(skipped.exit_code, EXIT_SKIP);
    assert_eq!(skipped.reason.as_deref(), Some("CDP_ENDPOINT_UNREACHABLE"));
    assert!(skipped.stdout.iter().any(|line| line.starts_with("SKIP missing browser contract: no Chrome/Firefox DevTools browser (CDP_ENDPOINT_UNREACHABLE: dead)")));
    assert!(!body_ran.get());

    let launch_open = run_contract::<MockPage, _, _>(
        "tab limit contract",
        || -> Result<MockPage, ContractError> {
            Err(ContractError::launch_failure("CDP_TAB_LIMIT", "4 tabs are already open", None))
        },
        |_page: &mut MockPage| -> Result<(), ContractError> { Ok(()) },
    );
    assert_eq!(launch_open.status, "launch");
    assert_eq!(launch_open.exit_code, EXIT_LAUNCH);
    assert_eq!(launch_open.reason.as_deref(), Some("CDP_TAB_LIMIT"));
    assert!(launch_open.stderr.iter().any(|line| line.starts_with("LAUNCH-FAIL CDP_TAB_LIMIT:")));

    let harness_failure = run_contract::<MockPage, _, _>(
        "harness contract",
        || -> Result<MockPage, ContractError> {
            Err(ContractError::assertion("open helper failed"))
        },
        |_page: &mut MockPage| -> Result<(), ContractError> { Ok(()) },
    );
    assert_eq!(harness_failure.status, "assertion");
    assert_eq!(harness_failure.exit_code, EXIT_HARNESS);
    assert_eq!(harness_failure.reason.as_deref(), Some("unknown"));
    assert!(harness_failure.stderr.iter().any(|line| line.starts_with("FAIL open helper failed")));
}

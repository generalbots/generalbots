//! Port of botui/tests/lib/browser_contract.cjs — Playwright-free contract bootstrap.

use serde_json::Value;
use std::collections::HashMap;

use crate::apps_ui::batch_10::batch_common::cdp_client::BrowserInfo;
use crate::apps_ui::batch_10::batch_common::cdp_page::{CdpPage, OpenOptions};
use crate::apps_ui::batch_10::batch_common::cdp_ws::CdpError;

pub const EXIT_OK: i32 = 0;
pub const EXIT_ASSERTION: i32 = 1;
pub const EXIT_LAUNCH: i32 = 2;
pub const EXIT_HARNESS: i32 = 3;
pub const EXIT_SKIP: i32 = 4;
pub const NO_BROWSER_CODES: &[&str] = &["CDP_ENDPOINT_UNREACHABLE", "CDP_NOT_BROWSER"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractError {
    pub name: String,
    pub kind: Option<String>,
    pub code: Option<String>,
    pub message: String,
    pub cause: Option<String>,
}

impl ContractError {
    pub fn assertion(message: impl Into<String>) -> Self {
        Self {
            name: "Error".to_string(),
            kind: None,
            code: None,
            message: message.into(),
            cause: None,
        }
    }

    pub fn launch_failure(code: &str, message: impl Into<String>, cause: Option<String>) -> Self {
        Self {
            name: "LaunchFailure".to_string(),
            kind: Some("launch".to_string()),
            code: Some(code.to_string()),
            message: message.into(),
            cause,
        }
    }
}

pub fn detect_browser_with<F>(
    env: &HashMap<String, String>,
    detect: F,
) -> Result<BrowserInfo, ContractError>
where
    F: FnOnce(&HashMap<String, String>) -> Result<BrowserInfo, CdpError>,
{
    match detect(env) {
        Ok(info) => Ok(info),
        Err(error) => {
            let code = if error.code.is_empty() {
                "CDP_ERROR".to_string()
            } else {
                error.code.clone()
            };
            Err(ContractError::launch_failure(
                &code,
                error.message.clone(),
                Some(error.message),
            ))
        }
    }
}

pub fn detect_browser(
    env: &HashMap<String, String>,
) -> Result<BrowserInfo, ContractError> {
    detect_browser_with(env, crate::apps_ui::batch_10::batch_common::cdp_client::detect_browser)
}

pub fn open_page_with_env(
    options: OpenOptions,
    env: &HashMap<String, String>,
) -> Result<CdpPage, ContractError> {
    let browser = detect_browser(env)?;
    match CdpPage::open(&browser, options) {
        Ok(page) => Ok(page),
        Err(error) => {
            let code = if error.code.is_empty() {
                "CDP_OPEN_FAILED".to_string()
            } else {
                error.code.clone()
            };
            Err(ContractError::launch_failure(
                &code,
                error.message.clone(),
                Some(error.message),
            ))
        }
    }
}

pub fn open_page(options: OpenOptions) -> Result<CdpPage, ContractError> {
    let mut env = HashMap::new();
    if let Ok(value) = std::env::var("GB_CDP_ENDPOINT") {
        env.insert("GB_CDP_ENDPOINT".to_string(), value);
    }
    open_page_with_env(options, &env)
}

pub fn is_no_browser(error: &ContractError) -> bool {
    error.kind.as_deref() == Some("launch")
        && error
            .code
            .as_deref()
            .map(|code| NO_BROWSER_CODES.contains(&code))
            .unwrap_or(false)
}

pub fn classify_failure(error: &ContractError) -> &'static str {
    if error.kind.as_deref() == Some("launch") {
        "launch"
    } else {
        "assertion"
    }
}

pub fn format_failure(error: &ContractError) -> String {
    let message = if error.message.is_empty() {
        "".to_string()
    } else {
        error.message.clone()
    };
    if error.kind.as_deref() == Some("launch") {
        return format!(
            "LAUNCH-FAIL {}: {message}",
            error.code.clone().unwrap_or_default()
        );
    }
    format!("FAIL {message}")
}

pub fn format_failure_with_stack(error: &ContractError, stack: Option<&str>) -> String {
    if error.kind.as_deref() == Some("launch") {
        return format_failure(error);
    }
    let where_text = stack
        .map(|value| {
            value
                .split('\n')
                .take(4)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let message = if error.message.is_empty() {
        "".to_string()
    } else {
        error.message.clone()
    };
    if where_text.is_empty() {
        format!("FAIL {message}")
    } else {
        format!("FAIL {message}\n{where_text}")
    }
}

pub fn skip_message(name: &str, error: &ContractError) -> String {
    format!(
        "SKIP {name}: no Chrome/Firefox DevTools browser ({}: {})",
        error.code.clone().unwrap_or_default(),
        error.message
    )
}

pub trait ContractPage {
    fn browser_name(&self) -> String;
    fn close(&mut self);
}

impl ContractPage for CdpPage {
    fn browser_name(&self) -> String {
        self.browser_info.browser.clone()
    }

    fn close(&mut self) {
        CdpPage::close(self);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutcome {
    pub status: String,
    pub reason: Option<String>,
    pub exit_code: i32,
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
}

pub fn run_contract<P, O, B>(name: &str, open_page: O, mut body: B) -> RunOutcome
where
    P: ContractPage,
    O: FnOnce() -> Result<P, ContractError>,
    B: FnMut(&mut P) -> Result<(), ContractError>,
{
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut page = match open_page() {
        Ok(page) => page,
        Err(error) => {
            if is_no_browser(&error) {
                stdout.push(skip_message(name, &error));
                return RunOutcome {
                    status: "skipped".to_string(),
                    reason: error.code,
                    exit_code: EXIT_SKIP,
                    stdout,
                    stderr,
                };
            }
            let kind = classify_failure(&error);
            stderr.push(format_failure(&error));
            return RunOutcome {
                status: kind.to_string(),
                reason: Some(error.code.unwrap_or_else(|| "unknown".to_string())),
                exit_code: if kind == "launch" {
                    EXIT_LAUNCH
                } else {
                    EXIT_HARNESS
                },
                stdout,
                stderr,
            };
        }
    };
    let browser_name = page.browser_name();
    let result = body(&mut page);
    page.close();
    match result {
        Ok(()) => {
            stdout.push(format!("PASS {name} ({browser_name})"));
            RunOutcome {
                status: "passed".to_string(),
                reason: None,
                exit_code: EXIT_OK,
                stdout,
                stderr,
            }
        }
        Err(error) => {
            let kind = classify_failure(&error);
            stderr.push(format_failure(&error));
            RunOutcome {
                status: kind.to_string(),
                reason: Some(error.message),
                exit_code: if kind == "launch" {
                    EXIT_LAUNCH
                } else {
                    EXIT_ASSERTION
                },
                stdout,
                stderr,
            }
        }
    }
}

pub fn launch_failure_from_json(value: Option<&Value>, code: &str, message: &str) -> ContractError {
    let cause = value.map(|item| item.to_string());
    ContractError::launch_failure(code, message, cause)
}

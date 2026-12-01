//! Consent grants inside a code execution (#3097, TS-11).
//!
//! Running a loop of tool calls must not become a way around the consent
//! system: the network and the scope of every call stay governed by the
//! session's grants. So the runner asks this gate *before* it dispatches
//! anything, and a call the session has no grant for never reaches a backend —
//! it is recorded as a refusal, exactly like any other command refusal.
//!
//! A code execution is a batch that must not stall: it never raises a consent
//! card and never waits for a person. Only a grant the session already holds
//! lets a call through, and a call that would need a fresh approval is a
//! refusal with an explicit reason. The person can grant the permission and
//! run the same program again.
//!
//! The gate is behind a trait so the runner can be exercised without a live
//! consent service, and so a node built without the `consent` feature keeps
//! the legacy open gate it had before.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};
use uuid::Uuid;

/// One tool call the loop is about to dispatch.
#[derive(Debug, Clone)]
pub struct CallRequest<'a> {
    /// The tool name the program called.
    pub tool: &'a str,
    /// The resolved arguments of this call.
    pub args: &'a Value,
    /// The person whose grants apply; `None` for a guest session.
    pub user_id: Option<Uuid>,
    /// The run thread, so a "this run" grant can be correlated.
    pub thread_id: &'a str,
    pub run_id: &'a str,
}

/// What the gate decided for one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantDecision {
    /// A stored grant covers this call: it may be dispatched.
    Allowed,
    /// No grant: the call is refused and recorded as one.
    Denied { reason: String },
}

impl GrantDecision {
    /// True when the call may reach a backend.
    #[must_use]
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allowed)
    }
}

/// The gate the runner consults before every dispatch.
#[async_trait]
pub trait GrantGate: Send + Sync {
    async fn decide(&self, request: &CallRequest<'_>) -> GrantDecision;
}

/// The app a tool belongs to: the first segment of its name. A tool with no
/// segment belongs to the workspace, which is what a consent card shows too.
#[must_use]
pub fn app_for(tool: &str) -> String {
    let head = tool.split('.').next().unwrap_or(tool).trim();
    if head.is_empty() {
        "workspace".to_string()
    } else {
        head.to_string()
    }
}

/// The verb of a tool name, its last segment.
fn verb_of(tool: &str) -> &str {
    match tool.rsplit('.').next() {
        Some(verb) if !verb.trim().is_empty() => verb,
        _ => tool,
    }
}

/// The consent action class of a tool, from its name alone.
///
/// The same three-way split the api-catalog path uses: read-only verbs are
/// auto-grantable, destructive verbs are never satisfied by a stored grant and
/// everything else is an update.
#[must_use]
pub fn action_class_for(tool: &str) -> &'static str {
    let verb = verb_of(tool).to_ascii_lowercase();
    match verb.as_str() {
        "find" | "list" | "search" | "get" | "status" | "read" | "stats" | "open" | "dashboard" => {
            "read"
        }
        "delete" | "batch_delete" | "revoke" | "remove" | "purge" => "delete",
        _ => "update",
    }
}

/// Reads the grants the session already holds (#1176).
#[cfg(feature = "consent")]
pub struct StoredGrantGate;

#[cfg(feature = "consent")]
#[async_trait]
impl GrantGate for StoredGrantGate {
    async fn decide(&self, request: &CallRequest<'_>) -> GrantDecision {
        let Some(user_id) = request.user_id else {
            return GrantDecision::Denied {
                reason: "refused: a code execution needs the signed-in user's grants, and this \
                         session has none"
                    .to_string(),
            };
        };
        let app = app_for(request.tool);
        let action_class = action_class_for(request.tool);
        let outcome = crate::core::bot::consent_gate::check_with_context(
            user_id,
            &app,
            action_class,
            json!({ "command": request.tool, "params": request.args, "code_execution": true }),
            Some(request.thread_id.to_string()),
            Some(request.run_id.to_string()),
        )
        .await;
        if outcome.allowed {
            return GrantDecision::Allowed;
        }
        let reason = if outcome.pending_request.is_some() {
            format!(
                "refused: no stored grant for '{action_class}' on '{app}'; a code execution \
                 cannot wait for an approval"
            )
        } else {
            format!(
                "refused: {}",
                crate::core::bot::consent_gate::deny_message(&app)
            )
        };
        GrantDecision::Denied { reason }
    }
}

/// A node built without the `consent` feature has no consent service at all,
/// which is the legacy open gate: the deployment opted out of grants, so every
/// call is allowed and the sandbox guard remains the only boundary.
#[cfg(not(feature = "consent"))]
pub struct NoConsentServiceGate;

#[cfg(not(feature = "consent"))]
#[async_trait]
impl GrantGate for NoConsentServiceGate {
    async fn decide(&self, request: &CallRequest<'_>) -> GrantDecision {
        botlog::safe_debug!(
            "no consent service on this node; the sandbox guard is the only boundary for '{}'",
            request.tool
        );
        GrantDecision::Allowed
    }
}

/// The gate this node uses.
#[must_use]
pub fn default_gate() -> Arc<dyn GrantGate> {
    #[cfg(feature = "consent")]
    let gate: Arc<dyn GrantGate> = Arc::new(StoredGrantGate);
    #[cfg(not(feature = "consent"))]
    let gate: Arc<dyn GrantGate> = Arc::new(NoConsentServiceGate);
    gate
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A gate that answers one scripted decision, so the refusal path is
    /// exercised without a live consent service.
    struct ScriptedGate {
        allowed: bool,
        seen: std::sync::Mutex<Vec<String>>,
    }

    impl ScriptedGate {
        fn denying() -> Self {
            Self {
                allowed: false,
                seen: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn allowing() -> Self {
            Self {
                allowed: true,
                seen: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn tools(&self) -> Vec<String> {
            match self.seen.lock() {
                Ok(guard) => guard.clone(),
                Err(poisoned) => poisoned.into_inner().clone(),
            }
        }
    }

    #[async_trait]
    impl GrantGate for ScriptedGate {
        async fn decide(&self, request: &CallRequest<'_>) -> GrantDecision {
            let mut seen = match self.seen.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            seen.push(request.tool.to_string());
            drop(seen);
            if self.allowed {
                GrantDecision::Allowed
            } else {
                GrantDecision::Denied {
                    reason: format!("no grant for '{}'", request.tool),
                }
            }
        }
    }

    #[test]
    fn the_app_is_the_first_segment_of_the_tool_name() {
        assert_eq!(app_for("inventory.lookup"), "inventory");
        assert_eq!(app_for("curl"), "curl");
        assert_eq!(app_for("  "), "workspace");
        assert_eq!(app_for(".leading"), "workspace");
    }

    #[test]
    fn the_action_class_comes_from_the_tool_verb() {
        assert_eq!(action_class_for("inventory.lookup"), "read");
        assert_eq!(action_class_for("contacts.find"), "read");
        assert_eq!(action_class_for("inventory.update"), "update");
        assert_eq!(action_class_for("inventory.delete"), "delete");
        assert_eq!(action_class_for("license.revoke"), "delete");
    }

    #[tokio::test]
    async fn a_denied_gate_refuses_and_names_the_tool() {
        let gate = ScriptedGate::denying();
        let request = CallRequest {
            tool: "inventory.update",
            args: &json!({ "sku": "A1" }),
            user_id: Some(Uuid::new_v4()),
            thread_id: "thread-1",
            run_id: "run-1",
        };
        let decision = gate.decide(&request).await;
        assert!(!decision.is_allowed());
        let GrantDecision::Denied { reason } = decision else {
            panic!("a denying gate must refuse");
        };
        assert!(reason.contains("inventory.update"), "{reason}");
        assert_eq!(gate.tools(), vec!["inventory.update".to_string()]);
    }

    #[tokio::test]
    async fn an_allowing_gate_lets_the_call_through() {
        let gate = ScriptedGate::allowing();
        let request = CallRequest {
            tool: "curl",
            args: &json!({}),
            user_id: None,
            thread_id: "thread-1",
            run_id: "run-1",
        };
        assert_eq!(gate.decide(&request).await, GrantDecision::Allowed);
    }
}

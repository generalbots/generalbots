//! Which backend a run uses (#3093).
//!
//! Three layers decide, most specific first: a per-run override, the session's
//! setting, the agent's setting. When none of them is set the configured
//! default applies. A name that is not one of the four backends fails the run —
//! it is never read as `local`, which would quietly move an isolated run onto
//! the botserver host.

use serde::{Deserialize, Serialize};

use super::kind::SandboxBackendKind;

/// A per-run override decided the backend.
pub const SCOPE_RUN: &str = "run";
/// The session's setting decided the backend.
pub const SCOPE_SESSION: &str = "session";
/// The agent's setting decided the backend.
pub const SCOPE_AGENT: &str = "agent";
/// No override was set, so the configured default applies.
pub const SCOPE_CONFIGURED: &str = "configured";

/// Why a selection could not be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionError {
    /// A name outside the four backends.
    UnknownBackend { value: String, scope: &'static str },
}

impl std::fmt::Display for SelectionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message())
    }
}

impl SelectionError {
    /// The refusal text: it names the value and the layer, never a backend.
    pub fn message(&self) -> String {
        match self {
            Self::UnknownBackend { value, scope } => format!(
                "the {scope} sandbox backend '{value}' is not one of local, container, ssh or \
                 serverless"
            ),
        }
    }
}

/// The three layers of backend selection for one agent and its sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxSelection {
    /// The agent's setting.
    #[serde(default)]
    pub agent: Option<String>,
    /// The session's setting; it wins over the agent's.
    #[serde(default)]
    pub session: Option<String>,
    /// A per-run override; it wins over both.
    #[serde(default)]
    pub run: Option<String>,
}

impl SandboxSelection {
    /// A selection with no override set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves the backend and reports which layer decided it.
    pub fn resolve_detail(
        &self,
        configured: SandboxBackendKind,
    ) -> Result<(SandboxBackendKind, &'static str), SelectionError> {
        let layers = [
            (SCOPE_RUN, self.run.as_deref()),
            (SCOPE_SESSION, self.session.as_deref()),
            (SCOPE_AGENT, self.agent.as_deref()),
        ];
        for (scope, value) in layers {
            let Some(value) = value else {
                continue;
            };
            if value.trim().is_empty() {
                continue;
            }
            return match SandboxBackendKind::parse(value) {
                Some(kind) => Ok((kind, scope)),
                None => Err(SelectionError::UnknownBackend {
                    value: value.to_string(),
                    scope,
                }),
            };
        }
        Ok((configured, SCOPE_CONFIGURED))
    }

    /// Resolves the backend, discarding the layer that decided it.
    pub fn resolve(
        &self,
        configured: SandboxBackendKind,
    ) -> Result<SandboxBackendKind, SelectionError> {
        self.resolve_detail(configured).map(|(kind, _scope)| kind)
    }

    /// The requested name, when a run or session override carried one. It is
    /// recorded on the run next to the backend that actually ran.
    pub fn requested(&self) -> Option<String> {
        for value in [self.run.as_deref(), self.session.as_deref()] {
            if let Some(value) = value {
                if !value.trim().is_empty() {
                    return Some(value.to_string());
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SCOPE_AGENT, SCOPE_CONFIGURED, SCOPE_RUN, SCOPE_SESSION, SandboxBackendKind,
        SandboxSelection,
    };

    fn selection(
        agent: Option<&str>,
        session: Option<&str>,
        run: Option<&str>,
    ) -> SandboxSelection {
        SandboxSelection {
            agent: agent.map(str::to_string),
            session: session.map(str::to_string),
            run: run.map(str::to_string),
        }
    }

    #[test]
    fn a_run_override_wins_over_the_session_and_the_agent() {
        let chosen = selection(Some("local"), Some("container"), Some("ssh"));
        assert_eq!(
            chosen.resolve_detail(SandboxBackendKind::Serverless),
            Ok((SandboxBackendKind::Ssh, SCOPE_RUN))
        );
    }

    #[test]
    fn the_session_wins_over_the_agent() {
        let chosen = selection(Some("local"), Some("container"), None);
        assert_eq!(
            chosen.resolve_detail(SandboxBackendKind::Serverless),
            Ok((SandboxBackendKind::Container, SCOPE_SESSION))
        );
    }

    #[test]
    fn the_agent_setting_is_used_when_nothing_overrides_it() {
        let chosen = selection(Some("serverless"), None, None);
        assert_eq!(
            chosen.resolve_detail(SandboxBackendKind::Local),
            Ok((SandboxBackendKind::Serverless, SCOPE_AGENT))
        );
    }

    #[test]
    fn an_empty_selection_uses_the_configured_default() {
        let chosen = selection(None, Some("   "), Some(""));
        assert_eq!(
            chosen.resolve_detail(SandboxBackendKind::Local),
            Ok((SandboxBackendKind::Local, SCOPE_CONFIGURED))
        );
    }

    #[test]
    fn an_unknown_name_fails_instead_of_becoming_local() {
        let chosen = selection(None, None, Some("vm"));
        let Err(error) = chosen.resolve(SandboxBackendKind::Local) else {
            panic!("an unknown backend name must fail the run");
        };
        assert!(error.message().contains("run"));
        assert!(error.message().contains("vm"));
    }

    #[test]
    fn the_requested_override_is_recorded() {
        assert_eq!(
            selection(None, Some("container"), None)
                .requested()
                .as_deref(),
            Some("container")
        );
        assert_eq!(
            selection(None, Some("container"), Some("ssh"))
                .requested()
                .as_deref(),
            Some("ssh")
        );
        assert_eq!(selection(None, None, None).requested(), None);
    }
}

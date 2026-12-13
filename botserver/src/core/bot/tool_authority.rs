//! #3574 — a suggestion requests an action; it never grants authority.
//!
//! `ADD_SUGGESTION_TOOL` puts an `invoke_tool` chip in front of the user. The
//! chip is convenient, but its payload comes from a bot script, not from the
//! request that clicked it. The authority to run the tool is still the server's
//! declarative association (`USE TOOL`, usually behind a role check), so both
//! entry points — the chip and a model-emitted tool call — run through this
//! one gate before any script executes.
//!
//! Pure and dependency-free so the four combinations are testable without a
//! database or a websocket.

/// Why a tool request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolDenial {
    /// The tool was not associated with this session (`USE TOOL`).
    NotAssociated,
    /// The session has no script to run for the requested tool.
    NoScript,
}

impl ToolDenial {
    /// Stable log token; contains no tool name from the client.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::NotAssociated => "tool-not-associated",
            Self::NoScript => "tool-no-script",
        }
    }
}

/// The single decision shared by the chip path and the model tool-call path.
///
/// Association is checked first: a missing script is only meaningful when the
/// session was actually granted the tool, and the log should say which gate
/// refused the request.
#[must_use]
pub fn tool_action_is_authorized(
    associated_with_session: bool,
    script_present: bool,
) -> Result<(), ToolDenial> {
    if !associated_with_session {
        return Err(ToolDenial::NotAssociated);
    }
    if !script_present {
        return Err(ToolDenial::NoScript);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_associated_tool_with_a_script_may_run() {
        assert_eq!(tool_action_is_authorized(true, true), Ok(()));
    }

    #[test]
    fn a_suggestion_without_session_authority_is_refused() {
        assert_eq!(
            tool_action_is_authorized(false, true),
            Err(ToolDenial::NotAssociated)
        );
        // Even a present script cannot make an unassociated chip executable.
        assert_eq!(
            tool_action_is_authorized(false, false),
            Err(ToolDenial::NotAssociated)
        );
    }

    #[test]
    fn an_associated_tool_without_a_script_is_refused() {
        assert_eq!(
            tool_action_is_authorized(true, false),
            Err(ToolDenial::NoScript)
        );
    }

    #[test]
    fn refusal_codes_are_stable() {
        assert_eq!(ToolDenial::NotAssociated.code(), "tool-not-associated");
        assert_eq!(ToolDenial::NoScript.code(), "tool-no-script");
    }
}

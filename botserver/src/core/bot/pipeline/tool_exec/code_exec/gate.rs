//! Authorization for one call inside a program (#3097, TS-11).
//!
//! A code execution grants nothing. Every tool a program names must already be
//! associated with the conversation — the same `USE TOOL` association the single
//! tool-call path enforces ([`crate::core::bot::tool_context`]). A call with no
//! association never reaches a backend: it is recorded as a refusal with the
//! typed code [`TOOL_NOT_ASSOCIATED`], so the model can tell "this tool is not
//! mine to use" from "the sandbox refused the command".
//!
//! The sandbox allowlist still runs afterwards: being associated with a tool is
//! necessary, never sufficient.

use botcore::shared::utils::DbPool;
use uuid::Uuid;

/// Typed code of a call refused because the session was never given the tool.
pub const TOOL_NOT_ASSOCIATED: &str = "tool_not_associated";

/// Why one call was refused before dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denial {
    /// The stable machine code the structured report carries.
    pub code: &'static str,
    /// The sentence the model reads; it names the tool, never a payload.
    pub message: String,
}

impl Denial {
    fn not_associated(tool: &str) -> Self {
        Self {
            code: TOOL_NOT_ASSOCIATED,
            message: format!(
                "refused: the tool '{tool}' is not associated with this session; a program can \
                 only call tools the conversation already has"
            ),
        }
    }
}

/// Admits one call of a program: `Ok(())` when the session was given the tool.
pub fn admit(db: &DbPool, session_id: &Uuid, tool: &str) -> Result<(), Denial> {
    if crate::core::bot::tool_context::is_tool_associated_with_session(db, session_id, tool) {
        Ok(())
    } else {
        Err(Denial::not_associated(tool))
    }
}

#[cfg(test)]
mod tests {
    use super::{Denial, TOOL_NOT_ASSOCIATED};

    #[test]
    fn the_denial_carries_a_typed_code_and_names_the_tool() {
        let denial = Denial::not_associated("pandoc");
        assert_eq!(denial.code, TOOL_NOT_ASSOCIATED);
        assert_eq!(denial.code, "tool_not_associated");
        assert!(denial.message.contains("pandoc"));
        assert!(denial.message.contains("not associated"));
    }
}

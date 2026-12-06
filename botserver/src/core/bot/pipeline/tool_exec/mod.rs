//! Tool execution entry points.
//!
//! `run_tool_exec` answers a `TOOL_EXEC` (message type 6) by running the tool
//! script directly; `run_llm_tool_call` executes a tool the model requested in
//! a `__tool_call__` block. Both share the script runner in `script`; the
//! reply dialects and extraction live in `parse`.
//!
//! A tool call that names `sandbox_exec` runs its command on the selected
//! sandbox backend instead (`sandbox`), and the three layers that pick that
//! backend live in `sandbox_settings`.
//!
//! A tool call that names `code_exec` runs a bounded `gbcode/1` program — many
//! gated tool calls in one step — through the same sandbox (`code_exec`).
//!
//! Split out of a single 751-line file: the public surface (`run_tool_exec`,
//! `run_llm_tool_call`, the placeholder and greeting gates) is unchanged.

mod args_log;
mod code_exec;
mod direct;
mod envelope;
mod is_placeholder_value;
mod llm_call;
mod parse;
mod sandbox;
mod sandbox_settings;
mod script;

pub(crate) use args_log::args_summary;
pub use direct::run_tool_exec;
#[cfg(feature = "agent-vm")]
pub(crate) use is_placeholder_value::bot_llm_credentials;
pub use is_placeholder_value::{is_generic_greeting, is_placeholder_value};
pub use llm_call::run_llm_tool_call;
pub(crate) use sandbox::{registry, run_and_record, StepRef};
pub(crate) use sandbox_settings::{selection_for, write_session_backend, AGENT_CONFIG_KEY};

pub mod activity;
pub mod agent_turn;
pub mod agent_vm_context;
pub mod api_call;
pub mod attachment_text;
pub mod attachments;
pub mod channel_entry;
pub mod chat_controls;
#[cfg(feature = "integrations")]
pub mod connector_hints;
#[cfg(feature = "integrations")]
pub mod connector_match;
#[cfg(feature = "drive")]
pub mod doc_delta;
#[cfg(feature = "drive")]
pub mod drive_context;
pub mod enriched_llm;
pub mod event_sink;
pub mod exec;
#[cfg(all(feature = "browser", feature = "drive"))]
pub mod front_page;
pub mod history;
pub mod kb;
pub mod llm;
pub mod llm_budget;
#[cfg(feature = "saas")]
pub mod llm_subscription_budget;
pub mod mentions;
pub mod native_args;
#[cfg(all(feature = "agent-vm", feature = "drive"))]
pub mod native_drive;
#[cfg(all(feature = "agent-vm", feature = "drive"))]
pub mod native_external_save;
pub mod native_tools;
#[cfg(all(feature = "agent-vm", feature = "drive"))]
pub mod output_publish;
pub mod sink;
pub mod start_bas;
pub mod start_gate;
pub mod surface_catalog;
pub mod surface_tools;
pub mod system_prompt;
pub mod tool_exec;
pub mod tool_paths;
pub mod turn_context;
pub mod turn_emails;
pub mod turn_events;
pub mod turn_hooks;
pub mod turn_progress;
pub mod turn_record;
pub mod turn_watch;
pub mod types;
pub mod vibe_route;
#[cfg(feature = "agent-vm")]
pub mod vm_consent;
#[cfg(any(feature = "research", feature = "web-search"))]
pub mod web_context;
#[cfg(any(feature = "research", feature = "web-search"))]
pub mod web_sources;
pub mod workspace_progress;
#[cfg(feature = "agent-vm")]
mod workspace_start;

pub use channel_entry::run_pipeline_for_channel;
pub use exec::{process_message_internal, PipelineFn};
pub use kb::inject_kb;
pub use llm::stream_llm_response;
pub use sink::{ChannelSink, MpscChannelSink};
pub use start_bas::run_start_bas;
pub use tool_exec::{run_llm_tool_call, run_tool_exec};
pub use types::{LlmTarget, PipelineError, PipelineResult, SessionIdentity};

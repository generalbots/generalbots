mod agent_turn;
pub mod handler;
pub mod message;
mod origin_guard;
pub(crate) use origin_guard::upgrade_allowed;
pub mod prompt;
#[cfg(feature = "agent-vm")]
mod roster_route;
pub mod session;
pub mod stream;
pub mod suggestions;

pub use handler::{
    validate_bot_name, verify_path_within_workdir, websocket_handler, websocket_handler_with_bot,
    WsQuery,
};
pub use message::{
    load_bot_styles_css, load_system_prompt, run_start_bas_on_connect, send_start_suggestions,
};

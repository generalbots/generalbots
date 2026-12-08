//! Admission control for the engine on this machine (#3279).
//!
//! The local engine answers one generation at a time — its own `--parallel`
//! slot count — and every caller in this process shares that capacity: chat
//! turns, agent runs, conversation titles, translation, repairs. Before this
//! gate a burst of agent work queued *inside* llama.cpp, where nothing could
//! see it, while chat kept accepting turns: the engine looked locked and the
//! person waited behind an invisible backlog.
//!
//! [`LocalAdmission`] is the single admission point in front of the local
//! endpoint:
//!
//! - **Bounded**: at most `slots` generations run. `slots` comes from
//!   [`policy::SLOTS_ENV`], which the launcher sets from the engine's real
//!   `--parallel`; it is not a universal hardcoded count.
//! - **Fair**: [`WorkClass::Interactive`] turns (a person in chat) are served
//!   first. [`WorkClass::Agent`] work — agent runs, background tasks — never
//!   takes a slot while chat is waiting and, when the engine offers more than
//!   one slot, is limited to all but one of them. A named tenant (a person)
//!   holds at most `max(1, slots / 2)` slots, so one caller cannot occupy the
//!   whole engine.
//! - **Bounded queue**: a caller that cannot be admitted within its class
//!   deadline is refused with a typed [`AdmissionRefusal`] (`local_llm_busy`,
//!   HTTP `429` when the queue is full, `503` on a wait timeout) instead of
//!   waiting forever.
//! - **Observable**: [`snapshot`] reports active and queued requests per
//!   class, queue wait, time to first token, decode throughput and completion
//!   latency, and refusals by reason; every refusal and every queue transition
//!   is logged with the `gb.llm_admission` target. Time to first token and
//!   decode throughput are measured by the stream itself
//!   ([`LocalPermit::observe_first_token`],
//!   [`LocalPermit::observe_content_bytes`]) so a stalled prefill is visible
//!   separately from a slow decode.
//!
//! Only loopback endpoints go through the gate; remote providers keep their
//! existing behaviour (`retry::call_gate`). The caller declares its class with
//! [`CallContext`]; a call with no declaration is agent/background work and
//! yields to chat.

mod context;
mod gate;
mod permit;
pub mod policy;
mod refusal;
mod state;

pub use context::{current, CallContext};
pub use gate::{local_gate, AdmissionSnapshot, ClassSnapshot, LocalAdmission};
pub use permit::LocalPermit;
pub use policy::{AdmissionPolicy, QueueNotice, WorkClass};
pub use refusal::{AdmissionRefusal, RefusalReason, BUSY_CODE};

/// Ask the process-wide gate for a slot under the current task's context.
///
/// Callers apply this only to the local endpoint: a remote provider has its
/// own limits and keeps using [`crate::retry::call_gate`].
pub async fn acquire() -> Result<LocalPermit, AdmissionRefusal> {
    local_gate().acquire(&current()).await
}

/// Active slots, queue depth, waits, latency and refusals — no prompt content.
pub fn snapshot() -> AdmissionSnapshot {
    local_gate().snapshot()
}

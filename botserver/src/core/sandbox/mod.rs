//! Pluggable sandbox backends for agent commands (#3093).
//!
//! One command contract, four execution backends:
//!
//! | Backend | Isolation contract |
//! |---------|--------------------|
//! | `local` | same host as botserver; the shared command allowlist is the only boundary |
//! | `container` | an Incus instance (`incus` CLI, `images:ubuntu/24.04`) per run or the configured workspace instance |
//! | `ssh` | a remote exec session on the configured host; nothing runs on this host |
//! | `serverless` | a remote execution endpoint; the command never reaches this process |
//!
//! Three invariants hold on every backend:
//!
//! 1. **The guard runs first.** [`guard::evaluate`] turns a [`command::SandboxCommand`]
//!    into a [`command::SandboxPlan`] or refuses it. The allowlist is the shared
//!    one the rest of botserver uses, so a command that escapes it is refused
//!    with the same text and the same status no matter which backend was
//!    selected — including backends that are not reachable.
//! 2. **No silent fallback.** A selected backend that is not configured, not
//!    reachable, or unwilling to run the plan fails the run with a sanitized
//!    error. The command is never retried on the local backend.
//! 3. **Uniform capture.** Every run — executed, refused, unavailable, timed
//!    out — reports stdout, stderr, exit code, artifacts, wall time and the
//!    backend name, which [`ledger`] surfaces in the run detail and on the
//!    `run_events` audit log.
//!
//! Selection is per agent, per session and per run ([`selection`]), resolved on
//! every call: the registry keeps no per-session state, so switching backend
//! mid-flight records the new backend on the next step and the run timeline
//! keeps every frame.
//!
//! Configuration comes from the environment ([`config`]). The `desktop-local`
//! edition works offline, so it pins the default to the local backend and
//! ignores an inherited `GB_SANDBOX_BACKEND`; a server node points the same
//! variable at any of the four.

pub mod backend;
pub mod command;
pub mod config;
pub mod container;
pub mod exec;
pub mod guard;
pub mod kind;
pub mod ledger;
pub mod local;
pub mod outcome;
pub mod registry;
pub mod selection;
pub mod serverless;
pub mod ssh;

pub use backend::{finish, SandboxBackend};
pub use command::{confine_cwd, SandboxCommand, SandboxPlan};
pub use config::SandboxConfig;
pub use exec::{run_guarded, ExecFailure};
pub use guard::{evaluate, GuardDecision, GuardRefusal};
pub use kind::SandboxBackendKind;
pub use ledger::{append as append_to_run_log, pending, run_detail, SANDBOX_EVENT};
pub use outcome::{
    clip, sanitize_detail, ExecutionCapture, SandboxArtifact, SandboxOutcome, SandboxStatus,
};
pub use registry::SandboxRegistry;
pub use selection::{SandboxSelection, SelectionError};

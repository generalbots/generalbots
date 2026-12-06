//! Who is asking: the class and tenant every local call is admitted under.
//!
//! The provider trait only receives the prompt, the messages and the model, so
//! the caller declares its intent with a task-local context instead of a new
//! trait argument. The declaration lives inside the task that performs the
//! request (a spawned LLM task does not inherit it), and a request without a
//! declaration is treated as agent/background work: it yields to chat.

use std::future::Future;

use super::policy::{QueueNotice, WorkClass};

tokio::task_local! {
    static CONTEXT: CallContext;
}

/// The class, tenant and queue channel of the request running in this task.
#[derive(Debug, Clone)]
pub struct CallContext {
    pub class: WorkClass,
    pub tenant: Option<String>,
    pub notices: Option<tokio::sync::mpsc::Sender<QueueNotice>>,
}

impl CallContext {
    /// A claim for a person waiting in chat.
    pub fn interactive(tenant: impl Into<String>) -> Self {
        Self::new(WorkClass::Interactive, Some(tenant.into()))
    }

    /// A claim for agent, background or scaffolding work (the default).
    pub fn agent() -> Self {
        Self::new(WorkClass::Agent, None)
    }

    fn new(class: WorkClass, tenant: Option<String>) -> Self {
        let tenant = tenant.and_then(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        });
        Self {
            class,
            tenant,
            notices: None,
        }
    }

    /// Report queue transitions (waiting / admitted) to the caller so it can
    /// tell the client it is waiting for the engine, not generating.
    pub fn with_notices(mut self, notices: tokio::sync::mpsc::Sender<QueueNotice>) -> Self {
        self.notices = Some(notices);
        self
    }

    /// Run `future` with this context visible to the provider inside it.
    pub fn scope<F>(self, future: F) -> impl Future<Output = F::Output>
    where
        F: Future,
    {
        CONTEXT.scope(self, future)
    }

    /// Never blocks: a caller that is not reading the channel (or dropped it)
    /// must not change the admission decision.
    pub fn notify(&self, notice: QueueNotice) {
        if let Some(notices) = self.notices.as_ref() {
            if let Err(error) = notices.try_send(notice) {
                log::debug!("[llm_admission] queue notice not delivered: {error}");
            }
        }
    }
}

/// The context of the current task; agent/background when none was declared.
pub fn current() -> CallContext {
    CONTEXT
        .try_with(Clone::clone)
        .unwrap_or_else(|_| CallContext::agent())
}

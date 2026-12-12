use super::*;

// ---------------------------------------------------------------------------
// Subscriber setup
// ---------------------------------------------------------------------------

/// Initialize the tracing subscriber with sensible defaults.
///
/// Safe to call multiple times — subsequent calls are silently ignored.
pub fn setup_tracing_subscriber() {
    if let Err(e) = tracing_subscriber::fmt()
        .with_target(true)
        .with_level(true)
        .with_thread_ids(true)
        .try_init()
    {
        log::warn!("Tracing subscriber initialization failed or was already set: {e}");
    }
}

// ---------------------------------------------------------------------------
// Header name constants
// ---------------------------------------------------------------------------

/// Axum middleware function used by `axum::middleware::from_fn` to attach
/// distributed-tracing headers and log the request span. Kept as a free
/// function so it can be re-used across routers without taking ownership of
/// the layer.
pub async fn tracing_middleware_fn(
    name: String,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let parent = extract_context(req.headers());
    let span = start_span(&name, parent.as_ref());
    let method = req.method().clone();
    // Path only: a query string can carry an access token (`?token=`,
    // `?access_token=`), and request logs must never hold a credential.
    let path = req.uri().path().to_owned();
    log::debug!(
        "tracing.span.start name={} method={} uri={} trace_id={}",
        name,
        method,
        path,
        span.trace_id
    );
    let mut response = next.run(req).await;
    if let Some(ctx) = parent.as_ref() {
        inject_context(ctx, response.headers_mut());
    }
    log::debug!(
        "tracing.span.end name={} trace_id={} status={}",
        name,
        span.trace_id,
        response.status()
    );
    response
}

pub fn traceparent_header() -> &'static str {
    "traceparent"
}

pub fn tracestate_header() -> &'static str {
    "tracestate"
}

// ---------------------------------------------------------------------------
// RAII SpanGuard
// ---------------------------------------------------------------------------

/// A guard that automatically ends a span when dropped (RAII pattern).
pub struct SpanGuard {
    ctx: SpanContext,
    finished: bool,
}

impl SpanGuard {
    pub fn new(operation_name: impl Into<String>, parent: Option<&SpanContext>) -> Self {
        Self {
            ctx: start_span(&operation_name.into(), parent),
            finished: false,
        }
    }

    pub fn context(&self) -> &SpanContext {
        &self.ctx
    }

    pub fn child(&self, operation_name: impl Into<String>) -> Self {
        Self::new(operation_name, Some(&self.ctx))
    }

    pub fn finish(&mut self) {
        if !self.finished {
            end_span(&self.ctx);
            self.finished = true;
        }
    }
}

impl Drop for SpanGuard {
    fn drop(&mut self) {
        self.finish();
    }
}

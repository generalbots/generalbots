//! Cooperative cancellation probe (#4718).
//!
//! The office libraries are synchronous, so the adapter measures cancellation
//! at a bounded library-operation boundary: a worker performs one real bounded
//! app operation, signals readiness, then repeats until the cancel flag is set.
//! The reported latency is from setting the flag to joining the worker.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

use super::metrics::elapsed_ms;

pub(crate) fn measure_cancellation<F>(mut probe: F) -> Result<f64, String>
where
    F: FnMut() -> usize + Send + 'static,
{
    let (ready_tx, ready_rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let handle = std::thread::Builder::new()
        .name("q04-cancel-probe".to_string())
        .spawn(move || {
            let mut total = probe();
            if ready_tx.send(()).is_err() {
                return total;
            }
            while !worker_cancel.load(Ordering::Acquire) {
                total = total.wrapping_add(probe());
            }
            total
        })
        .map_err(|error| format!("spawn cancellation probe: {error}"))?;
    ready_rx
        .recv()
        .map_err(|_| "cancellation probe stopped before it became ready".to_string())?;
    let started = Instant::now();
    cancel.store(true, Ordering::Release);
    handle
        .join()
        .map_err(|_| "cancellation probe panicked".to_string())?;
    Ok(elapsed_ms(started))
}

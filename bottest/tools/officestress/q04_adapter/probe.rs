//! Cooperative cancellation probe (#4718).
//!
//! The office libraries are synchronous, so the adapter measures cancellation
//! at a bounded library-operation boundary: a worker performs one real bounded
//! app operation, signals readiness, then repeats until the cancel flag is set.
//! The reported latency is from setting the flag to joining the worker.
//!
//! A single cancellation cycle on a small fixture completes well below timer
//! resolution and scheduler jitter, so the probe averages repeated cancellation
//! cycles until the measured time spans at least `BATCH_MIN_MS`. This keeps the
//! cancellation metric meaningful for the 10% median regression gate.

use super::metrics::{round_ms, BATCH_MIN_MS};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

const MAX_CANCELLATION_CYCLES: u64 = 100_000;

pub(crate) fn measure_cancellation<F>(probe: F) -> Result<f64, String>
where
    F: FnMut() -> usize + Send + 'static,
{
    let probe = Arc::new(Mutex::new(probe));
    let mut total_ms = 0.0f64;
    let mut cycles = 0u64;
    loop {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_probe = Arc::clone(&probe);
        let (ready_tx, ready_rx) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("q04-cancel-probe".to_string())
            .spawn(move || {
                let mut guard = worker_probe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let mut total = (*guard)();
                if ready_tx.send(()).is_err() {
                    return total;
                }
                while !worker_cancel.load(Ordering::Acquire) {
                    total = total.wrapping_add((*guard)());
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
        total_ms += started.elapsed().as_secs_f64() * 1000.0;
        cycles += 1;
        if cycles >= 8 && total_ms >= BATCH_MIN_MS {
            break;
        }
        if cycles >= MAX_CANCELLATION_CYCLES {
            return Err("cancellation probe did not reach minimum timed duration".to_string());
        }
    }
    Ok(round_ms(total_ms / cycles as f64))
}

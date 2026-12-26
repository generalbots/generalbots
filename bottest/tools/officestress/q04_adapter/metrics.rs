//! Measured Q04 sample fields and timing helpers (#4718).

use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Metrics {
    pub decoded_bytes: u64,
    pub open_latency_ms: f64,
    pub first_viewport_ms: f64,
    pub edit_latency_ms: f64,
    pub save_latency_ms: f64,
    pub cancellation_time_ms: f64,
    pub bytes_rewritten: u64,
}

impl Metrics {
    pub(crate) fn validate(&self) -> Result<(), String> {
        let latencies = [
            ("open_latency_ms", self.open_latency_ms),
            ("first_viewport_ms", self.first_viewport_ms),
            ("edit_latency_ms", self.edit_latency_ms),
            ("save_latency_ms", self.save_latency_ms),
            ("cancellation_time_ms", self.cancellation_time_ms),
        ];
        for (label, value) in latencies {
            if !value.is_finite() || value < 0.0 {
                return Err(format!("{label} must be finite and non-negative"));
            }
        }
        if self.decoded_bytes == 0 {
            return Err("decoded_bytes must be positive for a non-empty workload".to_string());
        }
        if self.bytes_rewritten == 0 {
            return Err("bytes_rewritten must be positive after a save".to_string());
        }
        Ok(())
    }
}

pub(crate) fn elapsed_ms(started: Instant) -> f64 {
    round_ms(started.elapsed().as_secs_f64() * 1000.0)
}

pub(crate) fn round_ms(value: f64) -> f64 {
    if !value.is_finite() || value < 0.0 {
        return 0.0;
    }
    (value * 1_000_000.0).round() / 1_000_000.0
}

/// Minimum measured batch duration for the edit/viewport latency phases. A
/// single operation on a small fixture can complete in a few microseconds or
/// Deterministic edit text used by every Q04 workload; also checked after the
/// saved package is reopened from fresh bytes.
pub(crate) const EDIT_MARKER: &str = "q04 deterministic edit";

/// Minimum measured batch duration for the edit/viewport latency phases. A
/// single operation on a small fixture can complete in a few microseconds or
/// less, below usable timer resolution; averaging a batch that spans at least
/// this duration produces a repeatable per-operation latency without loosening
/// the regression gate.
pub(crate) const BATCH_MIN_MS: f64 = 5.0;
const BATCH_MAX_ITERATIONS: u64 = 1_000_000;

/// Measure the average per-operation latency over a batch of repeated
/// operations. One unmeasured warm-up operation faults in code and allocator
/// paths; the timed batch then runs until it spans `BATCH_MIN_MS` and reports
/// total elapsed time divided by the number of measured operations.
pub(crate) fn measure_batch_latency_ms<F>(mut operation: F) -> Result<f64, String>
where
    F: FnMut() -> Result<(), String>,
{
    operation()?;
    let started = Instant::now();
    let mut iterations: u64 = 0;
    loop {
        operation()?;
        iterations += 1;
        if iterations >= 16 && started.elapsed().as_secs_f64() * 1000.0 >= BATCH_MIN_MS {
            break;
        }
        if iterations >= BATCH_MAX_ITERATIONS {
            return Err("operation batch did not reach minimum timed duration".to_string());
        }
    }
    let total_ms = started.elapsed().as_secs_f64() * 1000.0;
    Ok(round_ms(total_ms / iterations as f64))
}

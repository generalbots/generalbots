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
    (value * 10_000.0).round() / 10_000.0
}

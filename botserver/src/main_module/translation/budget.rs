//! Cost accounting for the translation workspace (#3096).
//!
//! Every translated batch is charged to the caller's ledger, and every run
//! carries a hard cap that stops the next model call instead of letting an
//! oversized document spend without a limit. Cost is estimated from characters
//! (four characters per token, the same approximation the chat run caps use)
//! and priced from the deployment's per-1k-token rates, so no provider, price
//! or key is hardcoded: an install that sets no rates pays nothing and reports
//! zero, and a deployment that wants a cap sets one number.

/// Ledger of one run against its cap. `cap_micro == 0` means unlimited, the
/// same convention the chat run caps use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostLedger {
    cap_micro: i64,
    spent_micro: i64,
}

/// What the cap stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapBreach {
    pub cap_micro: i64,
    pub spent_micro: i64,
}

impl CostLedger {
    /// A ledger for one run. A zero cap is unlimited.
    #[must_use]
    pub fn new(cap_micro: i64) -> Self {
        Self {
            cap_micro: cap_micro.max(0),
            spent_micro: 0,
        }
    }

    /// Charges one batch. The charge is rejected when it would take the run
    /// past the cap, so the caller stops before spending.
    pub fn charge(&mut self, amount_micro: i64) -> Result<(), CapBreach> {
        let amount = amount_micro.max(0);
        let next = self.spent_micro.saturating_add(amount);
        if self.cap_micro > 0 && next > self.cap_micro {
            return Err(CapBreach {
                cap_micro: self.cap_micro,
                spent_micro: self.spent_micro,
            });
        }
        self.spent_micro = next;
        Ok(())
    }

    /// What the run has spent so far.
    #[must_use]
    pub fn spent_micro(&self) -> i64 {
        self.spent_micro
    }

    /// The cap this run answers to.
    #[must_use]
    pub fn cap_micro(&self) -> i64 {
        self.cap_micro
    }

    /// What is left of the cap. A zero cap is unlimited, so it answers zero
    /// remaining rather than a negative number.
    #[must_use]
    pub fn remaining_micro(&self) -> i64 {
        if self.cap_micro <= 0 {
            return 0;
        }
        (self.cap_micro - self.spent_micro).max(0)
    }
}

/// Per-1k-token rates in micro-USD, read from the deployment environment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pricing {
    pub input_micro_per_1k: f64,
    pub output_micro_per_1k: f64,
}

impl Pricing {
    /// Rates from `GB_TRANSLATION_INPUT_MICRO_PER_1K` and
    /// `GB_TRANSLATION_OUTPUT_MICRO_PER_1K`. Missing or unusable values mean
    /// zero, which reports a zero cost instead of inventing a price.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            input_micro_per_1k: rate_from_env("GB_TRANSLATION_INPUT_MICRO_PER_1K"),
            output_micro_per_1k: rate_from_env("GB_TRANSLATION_OUTPUT_MICRO_PER_1K"),
        }
    }

    /// Estimated cost of one call, in micro-USD.
    #[must_use]
    pub fn estimate_micro(&self, input_chars: usize, output_chars: usize) -> i64 {
        let input = tokens(input_chars) as f64 / 1000.0 * self.input_micro_per_1k;
        let output = tokens(output_chars) as f64 / 1000.0 * self.output_micro_per_1k;
        (input + output).max(0.0).round() as i64
    }
}

/// The per-run cap for one request: the request's own limit when it is
/// stricter, else the deployment default. Zero disables the cap.
#[must_use]
pub fn cap_for(requested: i64, deployment: i64) -> i64 {
    match (requested > 0, deployment > 0) {
        (true, true) => requested.min(deployment),
        (true, false) => requested,
        _ => deployment,
    }
}

/// The deployment default cap, from `GB_TRANSLATION_MAX_COST_MICRO`.
#[must_use]
pub fn cap_from_env() -> i64 {
    std::env::var("GB_TRANSLATION_MAX_COST_MICRO")
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(0)
}

/// Approximate token count: four characters per token, rounded up.
fn tokens(chars: usize) -> usize {
    chars.div_ceil(4)
}

fn rate_from_env(key: &str) -> f64 {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_cap_means_unlimited() {
        let mut ledger = CostLedger::new(0);
        assert!(ledger.charge(1_000_000).is_ok());
        assert_eq!(ledger.spent_micro(), 1_000_000);
        assert_eq!(ledger.cap_micro(), 0);
    }

    #[test]
    fn charges_accumulate_and_breach_at_the_cap() {
        let mut ledger = CostLedger::new(100);
        assert!(ledger.charge(60).is_ok());
        assert_eq!(ledger.spent_micro(), 60);
        assert_eq!(ledger.remaining_micro(), 40);
        if let Err(breach) = ledger.charge(50) {
            assert_eq!(breach.cap_micro, 100);
            assert_eq!(breach.spent_micro, 60);
        }
        assert_eq!(ledger.spent_micro(), 60);
    }

    #[test]
    fn a_negative_charge_is_ignored() {
        let mut ledger = CostLedger::new(10);
        ledger.charge(-50).ok();
        assert_eq!(ledger.spent_micro(), 0);
    }

    #[test]
    fn the_request_limit_can_only_tighten_the_cap() {
        assert_eq!(cap_for(0, 500), 500);
        assert_eq!(cap_for(250, 500), 250);
        assert_eq!(cap_for(900, 500), 500);
        assert_eq!(cap_for(250, 0), 250);
        assert_eq!(cap_for(0, 0), 0);
    }

    #[test]
    fn cost_scales_with_the_text_and_stays_an_integer() {
        let priced = Pricing {
            input_micro_per_1k: 1_000.0,
            output_micro_per_1k: 2_000.0,
        };
        assert_eq!(priced.estimate_micro(4_000, 4_000), 3_000);
        let free = Pricing {
            input_micro_per_1k: 0.0,
            output_micro_per_1k: 0.0,
        };
        assert_eq!(free.estimate_micro(10_000, 10_000), 0);
    }
}

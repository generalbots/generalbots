//! Recording ledger fixture for issue #4515 using the production accounting
//! arithmetic from `agent_loop/metering.rs`.

#[path = "../../../../../../botserver/crates/botvibe/src/agent_loop/metering.rs"]
mod metering;

#[derive(Clone, Copy)]
pub(crate) enum VerificationOutcome {
    Verified(Option<(u32, u32)>),
    Rejected(Option<(u32, u32)>),
    Malformed(Option<(u32, u32)>),
    ProviderFailure,
}

#[derive(Default)]
pub(crate) struct RecordingLedger {
    pub(crate) entries: Vec<metering::LlmUsageEntry>,
    pub(crate) provider_calls: usize,
}

impl RecordingLedger {
    pub(crate) fn seed_cents(&mut self, cents: f64) {
        self.entries.push(metering::LlmUsageEntry {
            model: "ledger-fixture".to_string(),
            purpose: "prior".to_string(),
            input_tokens: None,
            output_tokens: None,
            total_tokens: None,
            estimated_cost: cents / 100.0,
            usage_known: true,
            success: true,
        });
    }

    pub(crate) fn total_cost(&self) -> f64 {
        self.entries.iter().map(|entry| entry.estimated_cost).sum()
    }

    pub(crate) fn decision(&self, budget_cents: u64) -> metering::BudgetDecision {
        metering::budget_decision(self.total_cost(), budget_cents)
    }

    fn paid_request_allowed(&self, budget_cents: u64) -> bool {
        !self.decision(budget_cents).reached
    }

    pub(crate) fn run_paid_turn(
        &mut self,
        budget_cents: u64,
        model: &str,
        prompt_tokens: u32,
        completion_tokens: u32,
        fallback_per_1m: f64,
    ) -> bool {
        if !self.paid_request_allowed(budget_cents) {
            return false;
        }
        self.provider_calls += 1;
        self.entries.push(metering::LlmUsageEntry::from_usage(
            model,
            "agent_step",
            Some(prompt_tokens),
            Some(completion_tokens),
            fallback_per_1m,
            true,
        ));
        true
    }

    pub(crate) fn execute_verification(
        &mut self,
        budget_cents: u64,
        model: &str,
        outcome: VerificationOutcome,
        fallback_per_1m: f64,
    ) -> bool {
        if !self.paid_request_allowed(budget_cents) {
            return false;
        }
        self.provider_calls += 1;
        match outcome {
            VerificationOutcome::Verified(usage)
            | VerificationOutcome::Rejected(usage)
            | VerificationOutcome::Malformed(usage) => {
                let (prompt_tokens, completion_tokens) = match usage {
                    Some((prompt, completion)) => (Some(prompt), Some(completion)),
                    None => (None, None),
                };
                self.entries.push(metering::LlmUsageEntry::from_usage(
                    model,
                    "workspace_review",
                    prompt_tokens,
                    completion_tokens,
                    fallback_per_1m,
                    true,
                ));
            }
            VerificationOutcome::ProviderFailure => {
                self.entries.push(metering::LlmUsageEntry::from_usage(
                    model,
                    "workspace_review",
                    None,
                    None,
                    fallback_per_1m,
                    false,
                ));
            }
        }
        true
    }

    pub(crate) fn verification_entries(&self) -> Vec<&metering::LlmUsageEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.purpose == "workspace_review")
            .collect()
    }
}

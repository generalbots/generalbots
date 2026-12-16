//! Approved-order constraints for compute provisioning (#4236).

use botproviders::MachineSpec;

use crate::compute_provisioning::SkuSpec;

/// Constraints derived from the approved Private Cloud order (#4236). A
/// compute fallback may only use approved region, hardware, infrastructure
/// provider and contractual cost; the commercial seller is never switched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisioningConstraints {
    pub approved_region: String,
    pub approved_machine: Option<MachineSpec>,
    /// Infrastructure vendor names allowed for this order. Empty means the
    /// SKU's normal candidate chain.
    pub allowed_provider_names: Vec<String>,
    /// Contractual monthly price in cents, used to report any provider variance.
    pub approved_monthly_cents: Option<i64>,
    /// Commercial seller of record; retained on failures for audit.
    pub commercial_seller: Option<String>,
}

impl ProvisioningConstraints {
    /// Rejects a request outside the approved region, hardware or vendor chain
    /// before any provider API call is made.
    pub fn validate(&self, sku: &SkuSpec, requested_region: &str) -> Result<(), String> {
        let region = requested_region.trim();
        if region.is_empty() {
            return Err("approved region is required before provisioning".to_string());
        }
        if !self.approved_region.trim().eq_ignore_ascii_case(region) {
            return Err(format!(
                "region `{region}` is not approved (approved region: `{}`)",
                self.approved_region.trim()
            ));
        }
        if let Some(machine) = &self.approved_machine {
            if machine != &sku.machine {
                return Err(format!(
                    "SKU hardware does not match the approved configuration in region `{region}`"
                ));
            }
        }
        if !self.allowed_provider_names.is_empty()
            && !sku.candidates.iter().any(|name| self.allows_provider(name))
        {
            return Err(format!(
                "no approved infrastructure provider available in chain [{}]",
                sku.candidates.join(", ")
            ));
        }
        Ok(())
    }

    #[must_use]
    pub fn allows_provider(&self, name: &str) -> bool {
        self.allowed_provider_names.is_empty()
            || self
                .allowed_provider_names
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(name))
    }

    #[must_use]
    pub fn effective_candidates<'a>(&self, candidates: &[&'a str]) -> Vec<&'a str> {
        candidates
            .iter()
            .copied()
            .filter(|name| self.allows_provider(name))
            .collect()
    }
}

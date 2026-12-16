//! Explicit authorization for domain registration in a Private Cloud
//! deployment (#4236). Customer-managed installations never silently buy
//! domains on the customer's behalf; the seller of record is fixed before the
//! registrar chain is called.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainProvisioningPolicy {
    pub deployment_mode: botbilling::private_cloud::DeploymentMode,
    pub approved_seller: String,
    pub customer_authorized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainProvisioningRefusal {
    SellerMissing,
    SellerMismatch { approved: String, requested: String },
    CustomerAuthorizationRequired,
}

impl std::fmt::Display for DomainProvisioningRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SellerMissing => write!(f, "approved seller of record is required"),
            Self::SellerMismatch { approved, requested } => write!(
                f,
                "domain registration requested for seller `{requested}`, expected `{approved}`"
            ),
            Self::CustomerAuthorizationRequired => write!(
                f,
                "customer-managed installation requires explicit domain registration authorization"
            ),
        }
    }
}

impl std::error::Error for DomainProvisioningRefusal {}

/// Validates the offer/deployment policy before any registrar is contacted.
pub fn validate_domain_policy(
    policy: &DomainProvisioningPolicy,
    requested_seller: &str,
) -> Result<(), DomainProvisioningRefusal> {
    let approved = policy.approved_seller.trim();
    if approved.is_empty() {
        return Err(DomainProvisioningRefusal::SellerMissing);
    }
    let requested = requested_seller.trim();
    if !approved.eq_ignore_ascii_case(requested) {
        return Err(DomainProvisioningRefusal::SellerMismatch {
            approved: approved.to_string(),
            requested: requested.to_string(),
        });
    }
    if policy.deployment_mode == botbilling::private_cloud::DeploymentMode::CustomerManaged
        && !policy.customer_authorized
    {
        return Err(DomainProvisioningRefusal::CustomerAuthorizationRequired);
    }
    Ok(())
}

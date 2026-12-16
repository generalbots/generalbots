//! Error type for Private Cloud deployment jobs and transitions (#4236).

use botbilling::private_cloud::OfferValidationError;
use std::fmt;

use crate::private_cloud_deployment::{DeploymentAction, DeploymentState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeploymentError {
    Validation(OfferValidationError),
    UnknownState(String),
    UnknownAction(String),
    InvalidTransition {
        current: DeploymentState,
        action: DeploymentAction,
    },
    CustomerManagedDoesNotProvisionInfrastructure,
    PaymentOrApprovalGateRequired,
    ValidationFailed(Vec<String>),
    CleanupRefused(String),
    ExternalResourceMismatch { stored: String, observed: String },
    ExternalResourceMissing(String),
    ProvisioningFailed(String),
    NotFound,
    Db(String),
}

impl fmt::Display for DeploymentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(err) => write!(f, "{err}"),
            Self::UnknownState(state) => write!(f, "unknown deployment state `{state}`"),
            Self::UnknownAction(action) => write!(f, "unknown deployment action `{action}`"),
            Self::InvalidTransition { current, action } => write!(
                f,
                "cannot {} a deployment in state `{}`",
                action.as_str(),
                current.as_str()
            ),
            Self::CustomerManagedDoesNotProvisionInfrastructure => write!(
                f,
                "customer-managed installations never provision infrastructure through the provider"
            ),
            Self::PaymentOrApprovalGateRequired => write!(
                f,
                "provider-managed provisioning requires the agreed payment/approval gate"
            ),
            Self::ValidationFailed(failed) => {
                write!(f, "validation failed: {}", failed.join(", "))
            }
            Self::CleanupRefused(reason) => write!(f, "cleanup refused: {reason}"),
            Self::ExternalResourceMismatch { stored, observed } => write!(
                f,
                "external resource id mismatch: stored {stored}, observed {observed}"
            ),
            Self::ExternalResourceMissing(id) => write!(
                f,
                "stored external resource {id} was not found; reconcile before retrying"
            ),
            Self::ProvisioningFailed(message) => write!(f, "provisioning failed: {message}"),
            Self::NotFound => write!(f, "Deployment not found"),
            Self::Db(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for DeploymentError {}

impl From<OfferValidationError> for DeploymentError {
    fn from(value: OfferValidationError) -> Self {
        Self::Validation(value)
    }
}

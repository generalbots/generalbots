use axum::http::StatusCode;
use std::fmt;

/// Authorization and key-ownership failures are typed so callers can branch on
/// them without parsing strings. No variant carries prompt, response, secret or
/// attachment content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiAuthorizationError {
    Unauthenticated,
    Forbidden,
    OfferNotPublished,
    SubscriptionNotFound,
    SellerMismatch,
    BotOutsideCustomer,
    KeyOwnershipUnavailable { provider: String },
    PaymentNotVerified,
}

impl AiAuthorizationError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthenticated => "ai_unauthenticated",
            Self::Forbidden => "ai_forbidden",
            Self::OfferNotPublished => "ai_offer_not_published",
            Self::SubscriptionNotFound => "ai_subscription_not_found",
            Self::SellerMismatch => "ai_seller_mismatch",
            Self::BotOutsideCustomer => "ai_bot_outside_customer",
            Self::KeyOwnershipUnavailable { .. } => "ai_key_ownership_unavailable",
            Self::PaymentNotVerified => "ai_payment_not_verified",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::Forbidden
            | Self::SellerMismatch
            | Self::BotOutsideCustomer
            | Self::KeyOwnershipUnavailable { .. } => StatusCode::FORBIDDEN,
            Self::OfferNotPublished => StatusCode::CONFLICT,
            Self::SubscriptionNotFound => StatusCode::NOT_FOUND,
            Self::PaymentNotVerified => StatusCode::PAYMENT_REQUIRED,
        }
    }
}

/// Quota and allowance failures are typed separately from authorization so an
/// opted-out overage, a hard cap and a missing BYOK key are distinguishable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiQuotaError {
    SubscriptionInactive,
    InsufficientAllowance { requested: i64, available: i64 },
    OverageNotConsented { requested: i64, available: i64 },
    HardCapExceeded { requested: i64, remaining_cap: i64 },
    ReservationExceeded { reserved: i64, actual: i64 },
    InvalidAmount { requested: i64 },
    PeriodClosed,
}

impl AiQuotaError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::SubscriptionInactive => "ai_subscription_inactive",
            Self::InsufficientAllowance { .. } => "ai_insufficient_allowance",
            Self::OverageNotConsented { .. } => "ai_overage_not_consented",
            Self::HardCapExceeded { .. } => "ai_hard_cap_exceeded",
            Self::ReservationExceeded { .. } => "ai_reservation_exceeded",
            Self::InvalidAmount { .. } => "ai_invalid_amount",
            Self::PeriodClosed => "ai_period_closed",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::SubscriptionInactive => StatusCode::FORBIDDEN,
            Self::InsufficientAllowance { .. }
            | Self::OverageNotConsented { .. }
            | Self::HardCapExceeded { .. } => StatusCode::PAYMENT_REQUIRED,
            Self::ReservationExceeded { .. } | Self::PeriodClosed => StatusCode::CONFLICT,
            Self::InvalidAmount { .. } => StatusCode::UNPROCESSABLE_ENTITY,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiSubscriptionError {
    Authorization(AiAuthorizationError),
    Quota(AiQuotaError),
    Validation(&'static str),
    NotFound,
    Conflict,
    PaymentMismatch,
    Storage(&'static str),
}

impl AiSubscriptionError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Authorization(err) => err.code(),
            Self::Quota(err) => err.code(),
            Self::Validation(_) => "ai_validation_failed",
            Self::NotFound => "ai_not_found",
            Self::Conflict => "ai_conflict",
            Self::PaymentMismatch => "ai_payment_mismatch",
            Self::Storage(_) => "ai_storage_unavailable",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::Authorization(err) => err.status(),
            Self::Quota(err) => err.status(),
            Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Conflict | Self::PaymentMismatch => StatusCode::CONFLICT,
            Self::Storage(_) => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    pub fn is_quota_error(&self) -> bool {
        matches!(self, Self::Quota(_))
    }

    pub fn is_authorization_error(&self) -> bool {
        matches!(self, Self::Authorization(_))
    }
}

impl fmt::Display for AiSubscriptionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Authorization(err) => write!(f, "{}", err.code()),
            Self::Quota(err) => match err {
                AiQuotaError::SubscriptionInactive => {
                    write!(f, "AI subscription is not active")
                }
                AiQuotaError::InsufficientAllowance {
                    requested,
                    available,
                } => write!(
                    f,
                    "requested {requested} units but only {available} are available"
                ),
                AiQuotaError::OverageNotConsented {
                    requested,
                    available,
                } => write!(
                    f,
                    "requested {requested} units but only {available} are included and overage is not consented"
                ),
                AiQuotaError::HardCapExceeded {
                    requested,
                    remaining_cap,
                } => write!(
                    f,
                    "requested {requested} units exceeds the remaining hard cap of {remaining_cap}"
                ),
                AiQuotaError::ReservationExceeded { reserved, actual } => write!(
                    f,
                    "reported {actual} units exceeds the reserved {reserved} units"
                ),
                AiQuotaError::InvalidAmount { requested } => {
                    write!(f, "invalid usage quantity {requested}")
                }
                AiQuotaError::PeriodClosed => {
                    write!(f, "the subscription billing period is closed")
                }
            },
            Self::Validation(reason) => write!(f, "validation failed: {reason}"),
            Self::NotFound => write!(f, "AI subscription resource was not found"),
            Self::Conflict => write!(f, "AI subscription state conflict"),
            Self::PaymentMismatch => write!(f, "verified payment does not match the credit pack"),
            Self::Storage(_) => write!(f, "AI subscription storage is unavailable"),
        }
    }
}

impl std::error::Error for AiSubscriptionError {}

impl From<AiAuthorizationError> for AiSubscriptionError {
    fn from(value: AiAuthorizationError) -> Self {
        Self::Authorization(value)
    }
}

impl From<AiQuotaError> for AiSubscriptionError {
    fn from(value: AiQuotaError) -> Self {
        Self::Quota(value)
    }
}

impl From<diesel::result::Error> for AiSubscriptionError {
    fn from(value: diesel::result::Error) -> Self {
        tracing::error!(error = %value, "AI subscription database operation failed");
        Self::Storage("database")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_errors_map_to_typed_codes_and_statuses() {
        let err = AiSubscriptionError::from(AiAuthorizationError::SellerMismatch);
        assert_eq!(err.code(), "ai_seller_mismatch");
        assert_eq!(err.status(), StatusCode::FORBIDDEN);
        assert!(err.is_authorization_error());
        assert_eq!(
            AiAuthorizationError::Unauthenticated.status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            AiAuthorizationError::PaymentNotVerified.status(),
            StatusCode::PAYMENT_REQUIRED
        );
    }

    #[test]
    fn quota_errors_are_distinct_from_authorization() {
        let err = AiSubscriptionError::from(AiQuotaError::OverageNotConsented {
            requested: 10,
            available: 3,
        });
        assert_eq!(err.code(), "ai_overage_not_consented");
        assert_eq!(err.status(), StatusCode::PAYMENT_REQUIRED);
        assert!(err.is_quota_error());
        assert!(!err.is_authorization_error());
        assert_ne!(
            AiQuotaError::HardCapExceeded {
                requested: 2,
                remaining_cap: 1
            }
            .code(),
            AiQuotaError::InsufficientAllowance {
                requested: 2,
                available: 1
            }
            .code()
        );
    }

    #[test]
    fn storage_errors_do_not_leak_database_details() {
        let err = AiSubscriptionError::Storage("database");
        assert_eq!(err.to_string(), "AI subscription storage is unavailable");
        assert_eq!(err.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}

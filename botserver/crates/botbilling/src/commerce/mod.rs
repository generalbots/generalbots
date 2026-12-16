//! Commercial commerce primitives shared by Products, Billing and Cloud:
//! exact minor-unit money, versioned seller-local offers, the single offer
//! resolver, immutable quote snapshots and one-time legacy draft seeds.

pub mod legacy;
pub mod money;
pub mod offer;
pub mod quote;
pub mod quote_snapshot;
pub mod resolver;

pub use legacy::{legacy_offer_seeds, LegacyOfferSeed};
pub use money::{
    apply_tax_rate, checked_add_minor, checked_mul_minor, currency_exponent, format_minor,
    from_minor_units, normalize_currency, to_minor_units, MoneyError,
};
pub use offer::{
    build_published_revision, validate_offer_draft, BillingPeriod, CloudOfferDraft,
    FulfillmentMode, OfferAvailability, OfferSourceSnapshot, OfferValidationError, PublicOffer,
    PublishedOfferRevision, TrialPolicy,
};
pub use resolver::{
    resolve_offer, OfferResolutionError, OfferResolutionRequest, ResolvedOffer,
};
pub use quote::{
    compute_quote, QuoteAddon, QuoteError, QuoteInput, QuoteLine, QuoteLineKind, QuoteStatus,
    TaxStatus,
};
pub use quote_snapshot::QuoteSnapshot;

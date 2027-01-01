use crate::ai_subscription::errors::{
    AiAuthorizationError, AiQuotaError, AiSubscriptionError,
};
use crate::ai_subscription::types::{
    AiAdjustmentKind, AiAllowanceMeter, AiAllowanceMode, AiBillableUnit, AiCreditPack,
    AiExpiryPolicy, AiNextUseCharge, AiResetPeriod, CreateCreditPackRequest, KeyOwnership,
    OfferDefinition,
};
use chrono::{DateTime, Datelike, Days, TimeZone, Utc};
use chrono_tz::Tz;

pub const MAX_UNITS: i64 = 1_000_000_000_000;
pub const MAX_EXPIRY_DAYS: i32 = 36_500;

pub fn valid_currency(raw: &str) -> bool {
    raw.len() == 3 && raw.chars().all(|c| c.is_ascii_alphabetic())
}

pub fn normalize_currency(raw: &str) -> Result<String, AiSubscriptionError> {
    if !valid_currency(raw) {
        return Err(AiSubscriptionError::Validation(
            "currency must be a three-letter code",
        ));
    }
    Ok(raw.to_ascii_uppercase())
}

pub fn parse_timezone(raw: &str) -> Result<Tz, AiSubscriptionError> {
    raw.trim()
        .parse::<Tz>()
        .map_err(|_| AiSubscriptionError::Validation("reset_timezone is not a valid IANA zone"))
}

pub fn validate_offer(def: &OfferDefinition) -> Result<(), AiSubscriptionError> {
    if def.provider_org_id.is_nil() || def.provider_branch_id.is_nil() {
        return Err(AiSubscriptionError::Validation(
            "offer must belong to a provider organization and branch",
        ));
    }
    if def.sku.trim().is_empty() || def.sku.len() > 128 {
        return Err(AiSubscriptionError::Validation(
            "sku must be 1..=128 characters",
        ));
    }
    if def.name.trim().is_empty() || def.name.len() > 255 {
        return Err(AiSubscriptionError::Validation(
            "name must be 1..=255 characters",
        ));
    }
    if def.model_class.trim().is_empty() || def.model_class.len() > 64 {
        return Err(AiSubscriptionError::Validation(
            "model_class must be 1..=64 characters",
        ));
    }
    if def.entitlement.trim().is_empty() || def.entitlement.len() > 128 {
        return Err(AiSubscriptionError::Validation(
            "entitlement must be 1..=128 characters",
        ));
    }
    normalize_currency(&def.currency)?;
    parse_timezone(&def.reset_timezone)?;

    match def.allowance_mode {
        AiAllowanceMode::Limited => match def.included_units {
            Some(units) if (0..=MAX_UNITS).contains(&units) => {}
            _ => {
                return Err(AiSubscriptionError::Validation(
                    "limited allowance requires non-negative included_units",
                ))
            }
        },
        AiAllowanceMode::Unlimited | AiAllowanceMode::Unknown => {
            if def.included_units.is_some() {
                return Err(AiSubscriptionError::Validation(
                    "unlimited or unknown allowance must not carry included_units",
                ));
            }
        }
    }

    if let Some(cap) = def.hard_cap_units {
        if cap <= 0 || cap > MAX_UNITS {
            return Err(AiSubscriptionError::Validation(
                "hard_cap_units must be positive and bounded",
            ));
        }
        if let Some(included) = def.included_units {
            if included > cap {
                return Err(AiSubscriptionError::Validation(
                    "hard_cap_units must not be below included_units",
                ));
            }
        }
    }

    match (def.overage_opt_in_allowed, def.overage_rate_micros_per_unit) {
        (true, Some(rate)) if (0..=MAX_UNITS).contains(&rate) => {}
        (false, None) => {}
        _ => {
            return Err(AiSubscriptionError::Validation(
                "overage requires both opt-in permission and a non-negative rate",
            ))
        }
    }

    if def.wholesale_cost_micros_per_unit < 0
        || def.retail_price_micros_per_unit < 0
        || def.platform_fee_micros_per_unit < 0
    {
        return Err(AiSubscriptionError::Validation(
            "wholesale, retail and platform fee must be non-negative",
        ));
    }

    match def.billable_unit {
        AiBillableUnit::TokenInput if !def.measure_input => {
            return Err(AiSubscriptionError::Validation(
                "token_input requires measure_input",
            ))
        }
        AiBillableUnit::TokenOutput if !def.measure_output => {
            return Err(AiSubscriptionError::Validation(
                "token_output requires measure_output",
            ))
        }
        AiBillableUnit::TokenTotal if !(def.measure_input || def.measure_output) => {
            return Err(AiSubscriptionError::Validation(
                "token_total requires input or output measurement",
            ))
        }
        _ => {}
    }

    validate_inline_prepaid_pack(def)
}

fn validate_inline_prepaid_pack(def: &OfferDefinition) -> Result<(), AiSubscriptionError> {
    match def.prepaid_pack_units {
        Some(units) => {
            if units <= 0 || units > MAX_UNITS {
                return Err(AiSubscriptionError::Validation(
                    "prepaid_pack_units must be positive",
                ));
            }
            if def
                .prepaid_pack_sku
                .as_deref()
                .map_or(true, |sku| sku.trim().is_empty() || sku.len() > 128)
            {
                return Err(AiSubscriptionError::Validation(
                    "prepaid pack requires a sku",
                ));
            }
            if def
                .prepaid_pack_price_micros
                .map_or(true, |price| !(0..=MAX_UNITS).contains(&price))
            {
                return Err(AiSubscriptionError::Validation(
                    "prepaid pack requires a non-negative price",
                ));
            }
        }
        None => {
            if def.prepaid_pack_sku.is_some()
                || def.prepaid_pack_price_micros.is_some()
                || def.prepaid_expiry_days.is_some()
                || def.prepaid_expiry_policy != AiExpiryPolicy::Never
            {
                return Err(AiSubscriptionError::Validation(
                    "prepaid pack fields require prepaid_pack_units",
                ));
            }
        }
    }
    match def.prepaid_expiry_policy {
        AiExpiryPolicy::FixedDaysFromPurchase => match def.prepaid_expiry_days {
            Some(days) if (1..=MAX_EXPIRY_DAYS).contains(&days) => {}
            _ => {
                return Err(AiSubscriptionError::Validation(
                    "fixed-day prepaid expiry requires expiry_days in 1..=36500",
                ))
            }
        },
        AiExpiryPolicy::Never | AiExpiryPolicy::EndOfBillingPeriod => {
            if def.prepaid_expiry_days.is_some() {
                return Err(AiSubscriptionError::Validation(
                    "expiry_days is only valid for fixed-day expiry",
                ));
            }
        }
    }
    Ok(())
}

pub fn validate_credit_pack(
    req: &CreateCreditPackRequest,
    offer_currency: &str,
) -> Result<AiCreditPack, AiSubscriptionError> {
    if req.offer_id.is_nil() || req.provider_org_id.is_nil() {
        return Err(AiSubscriptionError::Validation(
            "credit pack requires offer and provider ids",
        ));
    }
    if req.sku.trim().is_empty() || req.sku.len() > 128 {
        return Err(AiSubscriptionError::Validation(
            "credit pack sku must be 1..=128 characters",
        ));
    }
    if req.name.trim().is_empty() || req.name.len() > 255 {
        return Err(AiSubscriptionError::Validation(
            "credit pack name must be 1..=255 characters",
        ));
    }
    if req.units <= 0 || req.units > MAX_UNITS {
        return Err(AiSubscriptionError::Validation(
            "credit pack units must be positive",
        ));
    }
    if !(0..=MAX_UNITS).contains(&req.price_micros) {
        return Err(AiSubscriptionError::Validation(
            "credit pack price must be non-negative",
        ));
    }
    let currency = normalize_currency(&req.currency)?;
    if currency != offer_currency.to_ascii_uppercase() {
        return Err(AiSubscriptionError::Validation(
            "credit pack currency must match the offer",
        ));
    }
    match req.expiry_policy {
        AiExpiryPolicy::FixedDaysFromPurchase => match req.expiry_days {
            Some(days) if (1..=MAX_EXPIRY_DAYS).contains(&days) => {}
            _ => {
                return Err(AiSubscriptionError::Validation(
                    "fixed-day credit pack expiry requires expiry_days in 1..=36500",
                ))
            }
        },
        AiExpiryPolicy::Never | AiExpiryPolicy::EndOfBillingPeriod => {
            if req.expiry_days.is_some() {
                return Err(AiSubscriptionError::Validation(
                    "expiry_days is only valid for fixed-day expiry",
                ));
            }
        }
    }
    Ok(AiCreditPack {
        id: uuid::Uuid::nil(),
        offer_id: req.offer_id,
        provider_org_id: req.provider_org_id,
        sku: req.sku.clone(),
        name: req.name.clone(),
        units: req.units,
        price_micros: req.price_micros,
        currency,
        expiry_days: req.expiry_days,
        expiry_policy: req.expiry_policy,
        revision: 1,
    })
}

/// A capped product may never be advertised as unlimited.
pub fn advertised_unlimited(allowance_mode: AiAllowanceMode, hard_cap_units: Option<i64>) -> bool {
    allowance_mode == AiAllowanceMode::Unlimited && hard_cap_units.is_none()
}

pub fn resolve_key_ownership(
    has_byok_key: bool,
    provider_funded_available: bool,
) -> Result<KeyOwnership, AiAuthorizationError> {
    if has_byok_key {
        Ok(KeyOwnership::Byok)
    } else if provider_funded_available {
        Ok(KeyOwnership::ProviderPaid)
    } else {
        Err(AiAuthorizationError::KeyOwnershipUnavailable {
            provider: String::new(),
        })
    }
}

pub fn period_for(
    instant: DateTime<Utc>,
    period: AiResetPeriod,
    timezone: &str,
) -> Result<(DateTime<Utc>, DateTime<Utc>), AiSubscriptionError> {
    let tz = parse_timezone(timezone)?;
    if period == AiResetPeriod::None {
        let start = utc_from_ymd(1970, 1, 1)?;
        let end = utc_from_ymd(9999, 12, 31)?;
        return Ok((start, end));
    }
    let local = instant.with_timezone(&tz);
    let date = local.date_naive();
    let (start_date, end_date) = match period {
        AiResetPeriod::Daily => (
            date,
            date.checked_add_days(Days::new(1))
                .ok_or(AiSubscriptionError::Validation("period overflow"))?,
        ),
        AiResetPeriod::Weekly => {
            let offset = i64::from(date.weekday().num_days_from_monday());
            let start = date
                .checked_sub_days(Days::new(offset as u64))
                .ok_or(AiSubscriptionError::Validation("period overflow"))?;
            let end = start
                .checked_add_days(Days::new(7))
                .ok_or(AiSubscriptionError::Validation("period overflow"))?;
            (start, end)
        }
        AiResetPeriod::Monthly => {
            let start = chrono::NaiveDate::from_ymd_opt(date.year(), date.month(), 1)
                .ok_or(AiSubscriptionError::Validation("period overflow"))?;
            let (year, month) = if date.month() == 12 {
                (date.year().saturating_add(1), 1)
            } else {
                (date.year(), date.month() + 1)
            };
            let end = chrono::NaiveDate::from_ymd_opt(year, month, 1)
                .ok_or(AiSubscriptionError::Validation("period overflow"))?;
            (start, end)
        }
        AiResetPeriod::Yearly => {
            let start = chrono::NaiveDate::from_ymd_opt(date.year(), 1, 1)
                .ok_or(AiSubscriptionError::Validation("period overflow"))?;
            let end = chrono::NaiveDate::from_ymd_opt(date.year().saturating_add(1), 1, 1)
                .ok_or(AiSubscriptionError::Validation("period overflow"))?;
            (start, end)
        }
        AiResetPeriod::None => (date, date),
    };
    let start = local_midnight_utc(tz, start_date)?;
    let end = local_midnight_utc(tz, end_date)?;
    Ok((start, end))
}

fn utc_from_ymd(
    year: i32,
    month: u32,
    day: u32,
) -> Result<DateTime<Utc>, AiSubscriptionError> {
    let date = chrono::NaiveDate::from_ymd_opt(year, month, day)
        .ok_or(AiSubscriptionError::Validation("period overflow"))?;
    let naive = date
        .and_hms_opt(0, 0, 0)
        .ok_or(AiSubscriptionError::Validation("period overflow"))?;
    Ok(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
}

fn local_midnight_utc(
    tz: Tz,
    date: chrono::NaiveDate,
) -> Result<DateTime<Utc>, AiSubscriptionError> {
    let naive = date
        .and_hms_opt(0, 0, 0)
        .ok_or(AiSubscriptionError::Validation("invalid period boundary"))?;
    // A DST transition can skip local midnight (or an entire calendar day in
    // zones such as Pacific/Apia). Walk forward in quarter-hour steps until a
    // real local instant exists, bounded to 24 hours so an invalid zone/date
    // cannot loop forever.
    for step in 0..=96i64 {
        let candidate = naive
            .checked_add_signed(chrono::Duration::minutes(step * 15))
            .ok_or(AiSubscriptionError::Validation("invalid period boundary"))?;
        match tz.from_local_datetime(&candidate) {
            chrono::LocalResult::Single(dt) => return Ok(dt.with_timezone(&Utc)),
            chrono::LocalResult::Ambiguous(earliest, _) => {
                return Ok(earliest.with_timezone(&Utc))
            }
            chrono::LocalResult::None => continue,
        }
    }
    Err(AiSubscriptionError::Validation(
        "invalid period boundary",
    ))
}

pub fn quote_total_micros(
    quantity: i64,
    retail_price_micros_per_unit: i64,
) -> Result<i64, AiSubscriptionError> {
    if quantity <= 0 || quantity > MAX_UNITS {
        return Err(AiSubscriptionError::Validation(
            "quote quantity must be positive and bounded",
        ));
    }
    if !(0..=MAX_UNITS).contains(&retail_price_micros_per_unit) {
        return Err(AiSubscriptionError::Validation(
            "retail price must be non-negative and bounded",
        ));
    }
    quantity
        .checked_mul(retail_price_micros_per_unit)
        .ok_or(AiSubscriptionError::Validation("quote total overflow"))
}

pub fn compute_expiry(
    paid_at: DateTime<Utc>,
    policy: AiExpiryPolicy,
    expiry_days: Option<i32>,
    subscription_period_end: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, AiSubscriptionError> {
    match policy {
        AiExpiryPolicy::Never => Ok(None),
        AiExpiryPolicy::FixedDaysFromPurchase => {
            let days = expiry_days.ok_or(AiSubscriptionError::Validation(
                "fixed-day expiry requires expiry_days",
            ))?;
            if !(1..=MAX_EXPIRY_DAYS).contains(&days) {
                return Err(AiSubscriptionError::Validation(
                    "expiry_days must be in 1..=36500",
                ));
            }
            let delta = chrono::Duration::days(i64::from(days));
            paid_at
                .checked_add_signed(delta)
                .map(Some)
                .ok_or(AiSubscriptionError::Validation("expiry overflow"))
        }
        AiExpiryPolicy::EndOfBillingPeriod => Ok(Some(subscription_period_end)),
    }
}

/// How a hosted subscription allowance may spend credits for one reservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostedAllowanceRouting {
    /// Spend included/prepaid buckets and explicitly consented overage.
    Bucketed,
    /// No included cap; optional hard cap still bounds the reservation.
    Unlimited,
    /// Fail closed until the allowance mode is known.
    BlockedUnknown,
}

pub fn route_hosted_allowance(mode: AiAllowanceMode) -> HostedAllowanceRouting {
    match mode {
        AiAllowanceMode::Limited => HostedAllowanceRouting::Bucketed,
        AiAllowanceMode::Unlimited => HostedAllowanceRouting::Unlimited,
        AiAllowanceMode::Unknown => HostedAllowanceRouting::BlockedUnknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiReservationPlan {
    pub included_units: i64,
    pub prepaid_units: i64,
    pub overage_units: i64,
    pub overage_charge_micros: i64,
}

impl AiReservationPlan {
    pub fn total_units(&self) -> i64 {
        self.included_units
            .saturating_add(self.prepaid_units)
            .saturating_add(self.overage_units)
    }
}

/// Documented order: included allowance, then eligible prepaid balance, then
/// explicitly consented overage. A hard cap bounds the total reserved units for
/// the current period regardless of bucket.
pub fn allocate_reservation(
    available_included: i64,
    available_prepaid: i64,
    overage_consented: bool,
    overage_rate_micros_per_unit: Option<i64>,
    hard_cap_remaining: Option<i64>,
    requested: i64,
) -> Result<AiReservationPlan, AiQuotaError> {
    if requested <= 0 || requested > MAX_UNITS {
        return Err(AiQuotaError::InvalidAmount { requested });
    }
    if let Some(remaining_cap) = hard_cap_remaining {
        if requested > remaining_cap {
            return Err(AiQuotaError::HardCapExceeded {
                requested,
                remaining_cap,
            });
        }
    }
    let available_included = available_included.max(0);
    let available_prepaid = available_prepaid.max(0);
    let included_units = requested.min(available_included);
    let after_included = requested - included_units;
    let prepaid_units = after_included.min(available_prepaid);
    let overage_units = after_included - prepaid_units;
    let mut overage_charge_micros = 0;
    if overage_units > 0 {
        if !overage_consented {
            return Err(AiQuotaError::OverageNotConsented {
                requested,
                available: available_included.saturating_add(available_prepaid),
            });
        }
        let rate = match overage_rate_micros_per_unit {
            Some(rate) if rate >= 0 => rate,
            _ => {
                return Err(AiQuotaError::OverageNotConsented {
                    requested,
                    available: available_included.saturating_add(available_prepaid),
                })
            }
        };
        overage_charge_micros = overage_units
            .checked_mul(rate)
            .ok_or(AiQuotaError::InvalidAmount { requested })?;
    }
    Ok(AiReservationPlan {
        included_units,
        prepaid_units,
        overage_units,
        overage_charge_micros,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiSettlementPlan {
    pub included_units: i64,
    pub prepaid_units: i64,
    pub overage_units: i64,
    pub released_included: i64,
    pub released_prepaid: i64,
    pub released_overage: i64,
}

pub fn settle_reservation(
    reserved: &AiReservationPlan,
    actual_units: Option<i64>,
) -> Result<AiSettlementPlan, AiQuotaError> {
    let actual = match actual_units {
        Some(actual) if actual >= 0 => actual,
        Some(actual) => return Err(AiQuotaError::InvalidAmount { requested: actual }),
        None => return Err(AiQuotaError::InvalidAmount { requested: 0 }),
    };
    if actual > reserved.total_units() {
        return Err(AiQuotaError::ReservationExceeded {
            reserved: reserved.total_units(),
            actual,
        });
    }
    let included_units = actual.min(reserved.included_units);
    let after_included = actual - included_units;
    let prepaid_units = after_included.min(reserved.prepaid_units);
    let overage_units = after_included - prepaid_units;
    Ok(AiSettlementPlan {
        included_units,
        prepaid_units,
        overage_units,
        released_included: reserved.included_units - included_units,
        released_prepaid: reserved.prepaid_units - prepaid_units,
        released_overage: reserved.overage_units - overage_units,
    })
}

pub fn allowance_meter(
    allowance_mode: AiAllowanceMode,
    included_units: Option<i64>,
    used_included_units: i64,
) -> Option<AiAllowanceMeter> {
    match (allowance_mode, included_units) {
        (AiAllowanceMode::Limited, Some(limit)) if limit > 0 => {
            let used = used_included_units.clamp(0, limit);
            Some(AiAllowanceMeter {
                limit_units: limit,
                used_units: used,
                remaining_units: limit - used,
            })
        }
        _ => None,
    }
}

/// Replayed adjustments must bind the same units as the original request.
/// A clamped negative adjustment that is retried with a different reduction
/// conflicts instead of silently pretending the larger reduction was applied.
pub fn adjustment_replay_units_match(
    kind: AiAdjustmentKind,
    prior_delta: i64,
    requested_delta: i64,
) -> bool {
    match kind {
        AiAdjustmentKind::Expiry => prior_delta <= 0,
        AiAdjustmentKind::Refund => requested_delta <= 0 && prior_delta == requested_delta,
        AiAdjustmentKind::Correction if requested_delta < 0 => prior_delta == requested_delta,
        AiAdjustmentKind::Correction => prior_delta == requested_delta,
    }
}

pub fn next_use_charge(
    key_ownership: KeyOwnership,
    included_remaining: i64,
    prepaid_remaining: i64,
    overage_consented: bool,
    overage_rate_micros_per_unit: Option<i64>,
    hard_cap_remaining: Option<i64>,
    currency: &str,
    platform_fee_micros_per_unit: i64,
) -> AiNextUseCharge {
    if key_ownership == KeyOwnership::Byok {
        return AiNextUseCharge::Byok {
            platform_fee_micros: platform_fee_micros_per_unit,
            currency: currency.to_string(),
        };
    }
    if matches!(hard_cap_remaining, Some(remaining) if remaining <= 0) {
        return AiNextUseCharge::Blocked {
            reason: "hard_cap_reached".to_string(),
        };
    }
    if included_remaining > 0 {
        return AiNextUseCharge::Included;
    }
    if prepaid_remaining > 0 {
        return AiNextUseCharge::Prepaid;
    }
    match overage_rate_micros_per_unit {
        Some(rate) if overage_consented => AiNextUseCharge::Overage {
            micros: rate,
            currency: currency.to_string(),
        },
        Some(rate) => AiNextUseCharge::OverageRequiresConsent {
            quoted_micros: rate,
            currency: currency.to_string(),
        },
        None => AiNextUseCharge::Blocked {
            reason: "allowance_exhausted".to_string(),
        },
    }
}

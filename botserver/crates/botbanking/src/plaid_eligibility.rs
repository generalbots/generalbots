//! Plaid institution eligibility and read-only permission checks (#4391).

use serde_json::Value;

use crate::plaid::{
    expected_currency, normalize_country, PlaidError, LIMIT_MISSING_TRANSACTIONS_PRODUCT,
    LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT, LIMIT_UNSUPPORTED_COUNTRY, SUPPORTED_COUNTRIES,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstitutionEligibility {
    pub institution_id: String,
    pub institution_name: String,
    pub country: String,
    pub currency: String,
    pub products: Vec<String>,
    pub business_accounts_supported: bool,
    pub transactions_product: bool,
    pub eligible: bool,
    pub reason_code: Option<&'static str>,
    pub limitation: Option<String>,
}

impl InstitutionEligibility {
    pub fn ensure_eligible(&self) -> Result<(), PlaidError> {
        if self.eligible {
            return Ok(());
        }
        Err(match self.reason_code {
            Some(LIMIT_UNSUPPORTED_COUNTRY) => PlaidError::UnsupportedCountry {
                country: self.country.clone(),
            },
            Some(LIMIT_MISSING_TRANSACTIONS_PRODUCT) => PlaidError::MissingTransactionsProduct {
                institution_id: self.institution_id.clone(),
            },
            Some(LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT) => PlaidError::UnsupportedBusinessAccount {
                institution_id: self.institution_id.clone(),
            },
            _ => PlaidError::UnsupportedMarket {
                country: self.country.clone(),
                currency: self.currency.clone(),
                account_type: "institution".to_string(),
            },
        })
    }
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Evaluate a Plaid institution (from `/institutions/get_by_id` or a Link
/// metadata callback) for one selected country and business-account request.
pub fn evaluate_institution(
    raw: &Value,
    selected_country: &str,
    business_requested: bool,
) -> InstitutionEligibility {
    let institution = raw.get("institution").unwrap_or(raw);
    let institution_id = institution
        .get("institution_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let institution_name = institution
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let country = normalize_country(selected_country);
    let country_codes: Vec<String> = string_list(institution.get("country_codes"))
        .into_iter()
        .map(|code| normalize_country(&code))
        .collect();
    let products: Vec<String> = string_list(institution.get("products"))
        .into_iter()
        .map(|product| product.to_ascii_lowercase())
        .collect();
    let requested_in_country = if country.is_empty() {
        country_codes.iter().any(|code| SUPPORTED_COUNTRIES.contains(&code.as_str()))
    } else {
        SUPPORTED_COUNTRIES.contains(&country.as_str()) && country_codes.contains(&country)
    };
    let business_accounts_supported = institution
        .get("supports_business_accounts")
        .or_else(|| institution.get("business_accounts"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let transactions_product = products.iter().any(|product| product == "transactions");
    let mut eligible = !institution_id.is_empty()
        && !institution_name.is_empty()
        && requested_in_country
        && transactions_product
        && (!business_requested || business_accounts_supported);
    let mut reason_code = None;
    let mut limitation = None;
    if institution_id.is_empty() || institution_name.is_empty() {
        eligible = false;
        reason_code = Some(LIMIT_UNSUPPORTED_COUNTRY);
        limitation = Some("Plaid institution identity is incomplete; select another institution".to_string());
    } else if !requested_in_country {
        eligible = false;
        reason_code = Some(LIMIT_UNSUPPORTED_COUNTRY);
        limitation = Some(format!(
            "Plaid institution is not available in the selected country {country}; only US and CA institutions are supported"
        ));
    } else if business_requested && !business_accounts_supported {
        eligible = false;
        reason_code = Some(LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT);
        limitation = Some(
            "Plaid institution does not support business accounts for read-only transaction feeds".to_string(),
        );
    } else if !transactions_product {
        eligible = false;
        reason_code = Some(LIMIT_MISSING_TRANSACTIONS_PRODUCT);
        limitation = Some(
            "Plaid institution does not list the Transactions product; transaction history cannot be imported"
                .to_string(),
        );
    }
    let country = if country.is_empty() {
        "US".to_string()
    } else {
        country
    };
    let currency = expected_currency(&country)
        .unwrap_or("USD")
        .to_string();
    InstitutionEligibility {
        institution_id,
        institution_name,
        country,
        currency,
        products,
        business_accounts_supported,
        transactions_product,
        eligible,
        reason_code,
        limitation,
    }
}

/// Validate the read-only permission set returned by a Plaid grant. Payment,
/// transfer, funding or write permissions are always refused.
pub fn validate_read_only_permissions(permissions: &[String]) -> Result<(), PlaidError> {
    if permissions.is_empty() {
        return Err(PlaidError::MissingPermission {
            permission: "accounts:read".to_string(),
        });
    }
    for permission in permissions {
        let normalized = permission.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            continue;
        }
        if ["transfer", "payment", "funding", "write", "create", "delete", "mandate"]
            .iter()
            .any(|fragment| normalized.contains(fragment))
        {
            return Err(PlaidError::ForbiddenProduct(permission.clone()));
        }
        if !normalized.contains("read") && normalized != "accounts" && normalized != "transactions"
            && normalized != "balance"
        {
            return Err(PlaidError::MissingPermission {
                permission: permission.clone(),
            });
        }
    }
    let joined = permissions.join(" ").to_ascii_lowercase();
    for required in [
        "accounts.read",
        "transactions.read",
    ] {
        let base = required.trim_end_matches(".read");
        let present = permissions.iter().any(|value| {
            let normalized = value.trim().to_ascii_lowercase();
            let canonical = normalized.replace(':', ".");
            canonical == required || canonical == base
        });
        if !present && !joined.contains(required) {
            return Err(PlaidError::MissingPermission {
                permission: required.to_string(),
            });
        }
    }
    Ok(())
}

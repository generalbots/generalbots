//! Offline Rust botcheck regression for issue #4399.
//!
//! Pure source/contract assertions (no JavaScript/Python runtime): the New
//! Price List form posts typed JSON to the hyphenated API, the server rejects
//! unsupported rules and invalid dates/percentages before inserting, the HTML
//! table filters by currency before limiting, and Compare only applies
//! same-currency lists inside inclusive validity boundaries.

#[cfg(test)]
#[path = "products_services_error_contracts/issue_4399.rs"]
mod issue_4399;


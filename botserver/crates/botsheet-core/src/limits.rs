//! Configurable recalculation limits (#3202).
//!
//! The per-edit recalculation cap has one definition here so the HTTP cell and
//! grid handlers, the cash-flow builder and the collaboration WebSocket all
//! bound a pass the same way. Operators raise it with
//! `BOTSHEET_MAX_RECALC_CELLS` (clamped to a safe upper bound) without a
//! rebuild; when the variable is absent the historical default applies.

/// Default number of formula cells one incremental pass evaluates.
pub const DEFAULT_MAX_RECALC_CELLS: usize = 1000;

/// Highest value accepted from configuration. Past this a single edit could
/// monopolize a worker thread again, which is exactly what the cap prevents.
pub const MAX_RECALC_CELLS_UPPER_BOUND: usize = 100_000;

/// Environment variable that overrides [`DEFAULT_MAX_RECALC_CELLS`].
pub const MAX_RECALC_CELLS_ENV: &str = "BOTSHEET_MAX_RECALC_CELLS";

/// Resolves a configured value without touching the process environment.
///
/// Missing keeps the default; a valid value is clamped to
/// `[1, MAX_RECALC_CELLS_UPPER_BOUND]`; a malformed value falls back to the
/// default with a warning so a typo never disables the guard silently.
pub fn resolve_max_recalc_cells(configured: Option<&str>) -> usize {
    let Some(raw) = configured else {
        return DEFAULT_MAX_RECALC_CELLS;
    };
    match raw.trim().parse::<usize>() {
        Ok(value) => value.clamp(1, MAX_RECALC_CELLS_UPPER_BOUND),
        Err(error) => {
            log::warn!(
                "ignoring {MAX_RECALC_CELLS_ENV}={raw:?} ({error}); using the default of \
                 {DEFAULT_MAX_RECALC_CELLS} cells"
            );
            DEFAULT_MAX_RECALC_CELLS
        }
    }
}

/// The cap in force for this process, read per call so an operator change takes
/// effect on the next edit without a rebuild.
pub fn max_recalc_cells() -> usize {
    match std::env::var(MAX_RECALC_CELLS_ENV) {
        Ok(raw) => resolve_max_recalc_cells(Some(&raw)),
        Err(std::env::VarError::NotPresent) => DEFAULT_MAX_RECALC_CELLS,
        Err(error) => {
            log::warn!("cannot read {MAX_RECALC_CELLS_ENV}: {error}; using the default cap");
            DEFAULT_MAX_RECALC_CELLS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_configuration_keeps_the_default_cap() {
        assert_eq!(
            resolve_max_recalc_cells(None),
            DEFAULT_MAX_RECALC_CELLS,
            "no override must keep the historical 1,000-cell cap"
        );
    }

    #[test]
    fn configured_value_replaces_the_default_cap() {
        assert_eq!(resolve_max_recalc_cells(Some("5000")), 5000);
        assert_eq!(resolve_max_recalc_cells(Some(" 2500 ")), 2500);
    }

    #[test]
    fn configured_value_is_clamped_to_the_supported_range() {
        assert_eq!(resolve_max_recalc_cells(Some("0")), 1);
        assert_eq!(
            resolve_max_recalc_cells(Some("999999999")),
            MAX_RECALC_CELLS_UPPER_BOUND
        );
    }

    #[test]
    fn malformed_configuration_falls_back_to_the_default() {
        assert_eq!(
            resolve_max_recalc_cells(Some("one thousand")),
            DEFAULT_MAX_RECALC_CELLS
        );
        assert_eq!(
            resolve_max_recalc_cells(Some("-10")),
            DEFAULT_MAX_RECALC_CELLS
        );
    }
}

/// Canonical ECMA-376 error literals plus the engine's internal catch-all.
/// One list serves parsing, display and formula normalization so an error code
/// cannot drift between the JSON store and an exported workbook (#2572).
pub const CANONICAL_ERROR_CODES: &[&str] = &[
    "#DIV/0!",
    "#N/A",
    "#NAME?",
    "#NULL!",
    "#NUM!",
    "#REF!",
    "#VALUE!",
    "#SPILL!",
    "#CALC!",
    "#FIELD!",
    "#BLOCK!",
    "#CONNECT!",
    "#UNKNOWN!",
    "#BUSY!",
    "#GETTING_DATA",
    "#ERROR!",
];

/// Returns the canonical spelling of a recognized error literal, regardless
/// of case. XLSX writes the canonical uppercase form.
pub fn canonical_error_literal(s: &str) -> Option<&'static str> {
    CANONICAL_ERROR_CODES
        .iter()
        .copied()
        .find(|code| code.eq_ignore_ascii_case(s))
}

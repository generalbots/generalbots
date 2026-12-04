use super::*;

impl ComplianceStatus {
    /// Canonical label persisted in `compliance_checks.status` and returned on
    /// the wire. Every writer and every reader goes through this method, so the
    /// API, the dashboard and the parser can never disagree (#3199).
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Compliant => "compliant",
            Self::PartialCompliance => "partial_compliance",
            Self::NonCompliant => "non_compliant",
            Self::InProgress => "in_progress",
            Self::NotApplicable => "not_applicable",
        }
    }

    /// Every label this state has ever been stored under, canonical first.
    ///
    /// The dashboard scan used to write `pass`/`fail` while the parser only
    /// accepted the canonical labels, so a freshly scanned row read back as
    /// `in_progress`. Rows already written with those two legacy labels are
    /// still recognised here instead of being discarded (#3199).
    pub const fn stored_labels(&self) -> &'static [&'static str] {
        match self {
            Self::Compliant => &["compliant", "pass"],
            Self::PartialCompliance => &["partial_compliance"],
            Self::NonCompliant => &["non_compliant", "fail"],
            Self::InProgress => &["in_progress"],
            Self::NotApplicable => &["not_applicable"],
        }
    }
}

impl std::fmt::Display for ComplianceStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for ComplianceStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let normalized = s.trim();
        [
            Self::Compliant,
            Self::PartialCompliance,
            Self::NonCompliant,
            Self::InProgress,
            Self::NotApplicable,
        ]
        .into_iter()
        .find(|status| {
            status
                .stored_labels()
                .iter()
                .any(|label| label.eq_ignore_ascii_case(normalized))
        })
        .ok_or_else(|| format!("Unknown status: {s}"))
    }
}

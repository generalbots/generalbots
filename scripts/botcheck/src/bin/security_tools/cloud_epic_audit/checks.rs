//! Check model and result aggregation for the #4223 epic audit.

use super::snapshot::Snapshot;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Contract,
    Wiring,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Pass,
    Fail,
    Warn,
}

impl Status {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Warn => "WARN",
        }
    }
}

pub(super) struct Check {
    pub(super) issue: &'static str,
    pub(super) id: &'static str,
    pub(super) kind: Kind,
    pub(super) title: &'static str,
    pub(super) status: Status,
    pub(super) detail: String,
}

pub(super) fn contract(
    issue: &'static str,
    id: &'static str,
    title: &'static str,
    ok: bool,
    pass_detail: &str,
    fail_detail: impl Into<String>,
) -> Check {
    Check {
        issue,
        id,
        kind: Kind::Contract,
        title,
        status: if ok { Status::Pass } else { Status::Fail },
        detail: if ok {
            pass_detail.to_string()
        } else {
            fail_detail.into()
        },
    }
}

pub(super) fn wiring(
    issue: &'static str,
    id: &'static str,
    title: &'static str,
    ok: bool,
    pass_detail: &str,
    gap_detail: &str,
) -> Check {
    Check {
        issue,
        id,
        kind: Kind::Wiring,
        title,
        status: if ok { Status::Pass } else { Status::Warn },
        detail: if ok {
            pass_detail.to_string()
        } else {
            gap_detail.to_string()
        },
    }
}

pub(super) fn evaluate(snap: &Snapshot) -> Vec<Check> {
    let mut checks = super::contract_checks::run(snap);
    checks.extend(super::wiring_checks::run(snap));
    checks
}

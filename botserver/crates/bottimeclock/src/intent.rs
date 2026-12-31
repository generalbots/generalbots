//! Canonical request payloads for the time-clock BASIC keywords.
//!
//! `CLOCK IN` and `CLOCK OUT` only bind arguments; the shape of what they ask
//! for belongs to this crate (#1506).

use serde::{Deserialize, Serialize};

/// Which time-clock request a keyword asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeClockRequestKind {
    ClockEntry,
}

impl TimeClockRequestKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ClockEntry => "clock_entry",
        }
    }
}

/// Direction of a clock entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockDirection {
    In,
    Out,
}

impl ClockDirection {
    pub fn entry_type(&self) -> &'static str {
        match self {
            Self::In => "clock_in",
            Self::Out => "clock_out",
        }
    }

    pub fn action(&self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
        }
    }
}

/// A time-clock request ready to be dispatched.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeClockRequest {
    pub kind: TimeClockRequestKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry_type: Option<&'static str>,
    /// `"now"` — resolved by the runtime that dispatches the request.
    pub timestamp: &'static str,
}

impl TimeClockRequest {
    fn empty(kind: TimeClockRequestKind) -> Self {
        Self {
            kind,
            action: None,
            entry_type: None,
            timestamp: "now",
        }
    }

    /// `CLOCK IN`
    pub fn clock_in() -> Self {
        let mut r = Self::empty(TimeClockRequestKind::ClockEntry);
        r.action = Some(ClockDirection::In.action());
        r.entry_type = Some(ClockDirection::In.entry_type());
        r
    }

    /// `CLOCK OUT`
    pub fn clock_out() -> Self {
        let mut r = Self::empty(TimeClockRequestKind::ClockEntry);
        r.action = Some(ClockDirection::Out.action());
        r.entry_type = Some(ClockDirection::Out.entry_type());
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_entries_carry_direction() {
        let json = serde_json::to_value(TimeClockRequest::clock_in()).unwrap();
        assert_eq!(json["kind"], "clock_entry");
        assert_eq!(json["action"], "in");
        assert_eq!(json["entry_type"], "clock_in");
        assert_eq!(json["timestamp"], "now");

        let out = serde_json::to_value(TimeClockRequest::clock_out()).unwrap();
        assert_eq!(out["entry_type"], "clock_out");
    }

    #[test]
    fn a_clock_out_is_the_opposite_direction_of_clock_in() {
        let clock_in = serde_json::to_value(TimeClockRequest::clock_in()).unwrap();
        let clock_out = serde_json::to_value(TimeClockRequest::clock_out()).unwrap();
        assert_eq!(clock_out["action"], "out");
        assert_eq!(clock_out["entry_type"], "clock_out");
        assert_ne!(clock_in["action"], clock_out["action"]);
    }

    #[test]
    fn every_request_kind_has_its_snake_case_name() {
        let kind = TimeClockRequestKind::ClockEntry;
        let label = "clock_entry";
        assert_eq!(kind.as_str(), label);
        let json = serde_json::to_value(kind).unwrap();
        assert_eq!(json, label);
    }

    #[test]
    fn absent_fields_are_not_serialised() {
        let json = serde_json::to_value(TimeClockRequest::clock_in()).unwrap();
        let object = json.as_object().expect("object");
        // A clock entry must not carry report-only fields.
        assert!(!object.contains_key("period"));
        assert!(!object.contains_key("total_hours_worked"));
        assert!(!object.contains_key("days_available"));
    }
}

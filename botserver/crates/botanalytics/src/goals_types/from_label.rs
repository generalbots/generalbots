use super::*;

impl ObjectiveStatus {
    pub fn from_label(s: &str) -> Self {
        match s {
            "active" => Self::Active,
            "on_track" => Self::OnTrack,
            "at_risk" => Self::AtRisk,
            // `behind` is the pre-#3248 spelling of `off_track`; both are read
            // and the derived writer emits the lifecycle label.
            "behind" => Self::Behind,
            "off_track" => Self::OffTrack,
            "completed" => Self::Completed,
            "cancelled" => Self::Cancelled,
            _ => Self::Draft,
        }
    }

    pub fn to_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Active => "active",
            Self::OnTrack => "on_track",
            Self::AtRisk => "at_risk",
            Self::Behind => "behind",
            Self::OffTrack => "off_track",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl ScoreSource {
    pub fn from_label(s: &str) -> Self {
        match s {
            "manual" => Self::Manual,
            _ => Self::Derived,
        }
    }

    pub fn to_str(&self) -> &'static str {
        match self {
            Self::Derived => "derived",
            Self::Manual => "manual",
        }
    }
}

impl StatusSource {
    pub fn from_label(s: &str) -> Self {
        match s {
            "manual" => Self::Manual,
            _ => Self::Derived,
        }
    }

    pub fn to_str(&self) -> &'static str {
        match self {
            Self::Derived => "derived",
            Self::Manual => "manual",
        }
    }
}

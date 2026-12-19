//! Cargo build measurement and profile comparison contracts (#4548/#4573).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildEnvironment {
    pub git_sha: String,
    pub rust_version: String,
    pub cargo_version: String,
    pub os: String,
    pub cores: u32,
    pub memory_mb: u64,
    pub linker: String,
    pub cache: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildMeasurement {
    pub case: String,
    pub profile: String,
    pub command: String,
    pub wall_ms: u64,
    pub peak_memory_mb: u64,
    pub rebuilt_units: u32,
    pub cache_hits: u32,
    pub link_ms: u64,
}

impl BuildMeasurement {
    #[must_use]
    pub fn valid(&self) -> bool {
        !self.case.trim().is_empty() && !self.command.trim().is_empty() && self.wall_ms > 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildBaselineReport {
    pub environment: BuildEnvironment,
    pub measurements: Vec<BuildMeasurement>,
    pub duplicate_crates: Vec<String>,
    pub dependency_edges_removed: Vec<String>,
    pub goal_checks: Vec<GoalCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalCheck {
    pub operation: String,
    pub target_ms: u64,
    pub measured_ms: Option<u64>,
    pub met: Option<bool>,
}

impl GoalCheck {
    #[must_use]
    pub fn evaluate(&self) -> Option<bool> {
        self.measured_ms.map(|measured| measured <= self.target_ms)
    }
}

/// Median of measured wall times; returns `None` for an empty sample.
#[must_use]
pub fn median_ms(samples: &[u64]) -> Option<u64> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        Some((sorted[middle - 1].saturating_add(sorted[middle])) / 2)
    } else {
        Some(sorted[middle])
    }
}

/// Spread expressed as max - min for the repeated trials.
#[must_use]
pub fn spread_ms(samples: &[u64]) -> Option<u64> {
    if samples.is_empty() {
        return None;
    }
    let min = samples.iter().min().copied().unwrap_or(0);
    let max = samples.iter().max().copied().unwrap_or(0);
    Some(max.saturating_sub(min))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildProfileKind {
    Dev,
    Ci,
    Fast,
    LowMemory,
    Release,
}

impl BuildProfileKind {
    #[must_use]
    pub fn recommended_incremental(self) -> bool {
        matches!(self, Self::Dev)
    }

    #[must_use]
    pub fn recommended_lto(self) -> &'static str {
        match self {
            Self::Dev => "off",
            Self::Fast => "off",
            Self::Ci => "off",
            Self::LowMemory => "thin",
            Self::Release => "true",
        }
    }

    #[must_use]
    pub fn recommended_codegen_units(self) -> u32 {
        match self {
            Self::Dev => 128,
            Self::Fast | Self::Ci | Self::LowMemory => 16,
            Self::Release => 1,
        }
    }
}

/// Check that the production profile keeps its intentional optimization and
/// that development profiles do not accidentally inherit release LTO.
#[must_use]
pub fn validate_profile_invariants(
    profile: BuildProfileKind,
    incremental: bool,
    lto: &str,
    codegen_units: u32,
) -> Result<(), String> {
    if profile == BuildProfileKind::Release && (lto != "true" || codegen_units != 1) {
        return Err("release must keep full LTO and codegen-units=1".to_string());
    }
    if profile == BuildProfileKind::Dev && incremental != true {
        return Err("dev profile should keep incremental compilation enabled".to_string());
    }
    if profile != BuildProfileKind::Release && lto == "true" {
        return Err(format!("{profile:?} must not inherit full LTO"));
    }
    if codegen_units == 0 {
        return Err("codegen-units must be positive".to_string());
    }
    Ok(())
}

/// Decide whether a shared compiler cache is worth adopting given measured
/// hit rate, transfer time and storage cost.
#[must_use]
pub fn sccache_go_no_go(hit_rate_percent: f64, transfer_saved_ms: u64, storage_cost_percent: f64) -> bool {
    hit_rate_percent >= 30.0 && transfer_saved_ms > 0 && storage_cost_percent <= 25.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_and_spread_are_reproducible() {
        assert_eq!(median_ms(&[300, 100, 200]), Some(200));
        assert_eq!(median_ms(&[100, 400, 200, 300]), Some(250));
        assert_eq!(median_ms(&[]), None);
        assert_eq!(spread_ms(&[100, 400, 200, 300]), Some(300));
    }

    #[test]
    fn profile_invariants_protect_release_and_dev() {
        assert!(validate_profile_invariants(BuildProfileKind::Release, false, "true", 1).is_ok());
        assert!(validate_profile_invariants(BuildProfileKind::Release, false, "off", 1).is_err());
        assert!(validate_profile_invariants(BuildProfileKind::Dev, true, "off", 128).is_ok());
        assert!(validate_profile_invariants(BuildProfileKind::Dev, false, "off", 128).is_err());
        assert!(!sccache_go_no_go(10.0, 5_000, 5.0));
        assert!(sccache_go_no_go(55.0, 5_000, 10.0));
    }
}

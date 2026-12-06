//! Request validation for a motion template (#3098): a template plus the
//! duration and aspect it will render at. Pure, so every refusal is unit-tested
//! without a database or a media binary.

use super::{AspectRatio, MotionTemplate, TemplateRefusal, TemplateSelection};

impl MotionTemplate {
    /// Requested duration, clamped into the template limits. Used by the
    /// renderer as a defence in depth for an already-queued job; the submit
    /// path is strict and refuses an out-of-range duration instead.
    pub fn clamp_duration_ms(&self, requested_ms: Option<i64>) -> i64 {
        let raw = requested_ms.unwrap_or(self.limits.default_duration_ms);
        raw.clamp(self.limits.min_duration_ms, self.limits.max_duration_ms)
    }

    /// Validates the request parameters against this template: duration inside
    /// the declared bounds and an aspect the template declares. A missing
    /// duration/aspect falls back to the catalog defaults.
    pub fn resolve(
        &self,
        duration_ms: Option<i64>,
        aspect: Option<&str>,
    ) -> Result<TemplateSelection, TemplateRefusal> {
        let min_ms = self.limits.min_duration_ms;
        let max_ms = self.limits.max_duration_ms;
        let duration_ms = match duration_ms {
            None => self.limits.default_duration_ms,
            Some(ms) if ms <= 0 => {
                return Err(TemplateRefusal::InvalidDuration(
                    "duration_ms must be a positive number".to_string(),
                ))
            }
            Some(ms) if ms < min_ms || ms > max_ms => {
                return Err(TemplateRefusal::DurationOutOfRange {
                    requested_ms: ms,
                    min_ms,
                    max_ms,
                })
            }
            Some(ms) => ms,
        };

        let aspect = match aspect.map(str::trim).filter(|raw| !raw.is_empty()) {
            None => self.default_aspect(),
            Some(raw) => {
                let parsed = AspectRatio::parse(raw).map_err(TemplateRefusal::InvalidAspect)?;
                if !self.aspects().contains(&parsed) {
                    return Err(TemplateRefusal::UnsupportedAspect {
                        requested: parsed.label(),
                        supported: self.required_aspects.clone(),
                    });
                }
                parsed
            }
        };

        Ok(TemplateSelection {
            duration_ms,
            aspect,
        })
    }

    /// Deterministic cost of the resolved selection.
    pub fn selection_cost_usd(&self, selection: &TemplateSelection) -> f64 {
        self.estimate_cost_usd(selection.duration_ms)
    }
}

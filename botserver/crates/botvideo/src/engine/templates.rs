//! Data-driven catalog of image-to-video motion templates (#3098).
//!
//! Templates are catalog data, not handler code: the embedded
//! `templates.json` ships the defaults and the `VIDEO_MOTION_TEMPLATES` env
//! var points at a replacement file, so publishing a new motion effect is a
//! catalog edit and never a code change. Every entry carries the prompt
//! pattern, the ffmpeg motion recipe and the output limits (duration, fps,
//! resolution) the renderer clamps every request against, plus the cost model
//! the per-run cap is checked against.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Embedded default catalog shipped with the crate.
const EMBEDDED_CATALOG: &str = include_str!("templates.json");

/// Env var naming a JSON catalog that replaces the embedded defaults.
pub const CATALOG_PATH_ENV: &str = "VIDEO_MOTION_TEMPLATES";

/// Env var with the per-run cost cap, in USD.
pub const COST_CAP_ENV: &str = "VIDEO_RUN_COST_CAP_USD";

/// Cap used when `COST_CAP_ENV` is absent, empty or unparseable.
pub const DEFAULT_COST_CAP_USD: f64 = 5.0;

static CATALOG: OnceLock<TemplateCatalog> = OnceLock::new();

/// Motion part of a template: the ffmpeg filter that animates the still image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionRecipe {
    /// Filter with `{W}`, `{H}`, `{fps}`, `{frames}`, `{seconds}` and
    /// `{fade_out_st}` placeholders; [`MotionTemplate::filter`] substitutes
    /// them and prepends the scale/pad prelude every effect needs.
    pub filter: String,
    pub fps: i32,
    pub width: i32,
    pub height: i32,
}

/// Output limits the renderer clamps a request against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateLimits {
    pub default_duration_ms: i64,
    pub min_duration_ms: i64,
    pub max_duration_ms: i64,
    pub max_output_width: i32,
    pub max_output_height: i32,
}

/// One catalog entry: a motion effect the user can pick in the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Local asset path (never a remote URL) shown by the template picker.
    pub thumbnail: String,
    pub category: String,
    /// Pattern the optional user prompt is combined with.
    pub prompt_pattern: String,
    pub motion: MotionRecipe,
    pub limits: TemplateLimits,
    pub base_cost_usd: f64,
    pub cost_per_second_usd: f64,
}

impl MotionTemplate {
    /// Requested duration, clamped into the template limits.
    pub fn clamp_duration_ms(&self, requested_ms: Option<i64>) -> i64 {
        let raw = requested_ms.unwrap_or(self.limits.default_duration_ms);
        raw.clamp(self.limits.min_duration_ms, self.limits.max_duration_ms)
    }

    /// Output width, clamped by the template ceiling.
    pub fn output_width(&self) -> i32 {
        self.motion
            .width
            .clamp(16, self.limits.max_output_width.max(16))
    }

    /// Output height, clamped by the template ceiling.
    pub fn output_height(&self) -> i32 {
        self.motion
            .height
            .clamp(16, self.limits.max_output_height.max(16))
    }

    /// Frame rate, clamped to a sane broadcast range.
    pub fn fps(&self) -> i32 {
        self.motion.fps.clamp(1, 120)
    }

    /// Full ffmpeg filter: scale/pad prelude, the motion recipe with every
    /// placeholder substituted, then a pixel-format conversion.
    pub fn filter(&self, duration_ms: i64) -> String {
        let width = self.output_width();
        let height = self.output_height();
        let fps = self.fps();
        let seconds = (duration_ms.max(0) as f64) / 1000.0;
        let frames = (duration_ms.max(0) as i64 / 1000) * i64::from(fps);
        let fade_out_st = (seconds - 1.0).max(0.0);

        let mut motion = self.motion.filter.clone();
        for (placeholder, value) in [
            ("{W}", width.to_string()),
            ("{H}", height.to_string()),
            ("{fps}", fps.to_string()),
            ("{frames}", frames.to_string()),
            ("{seconds}", format!("{seconds:.3}")),
            ("{fade_out_st}", format!("{fade_out_st:.3}")),
        ] {
            motion = motion.replace(placeholder, &value);
        }

        format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,{motion},format=yuv420p"
        )
    }

    /// Deterministic cost of one clip of `duration_ms`.
    pub fn estimate_cost_usd(&self, duration_ms: i64) -> f64 {
        let seconds = (duration_ms.max(0) as f64) / 1000.0;
        self.base_cost_usd.max(0.0) + seconds * self.cost_per_second_usd.max(0.0)
    }

    /// Prompt actually used for the run: the pattern, plus the user's prompt
    /// when one was supplied.
    pub fn combined_prompt(&self, prompt: Option<&str>) -> String {
        match prompt.map(str::trim).filter(|p| !p.is_empty()) {
            Some(extra) => format!("{} {extra}", self.prompt_pattern),
            None => self.prompt_pattern.clone(),
        }
    }

    /// Structural check; a failing entry is dropped from the catalog with a
    /// warning instead of rendering a broken run.
    fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("empty id".to_string());
        }
        if self.name.trim().is_empty() {
            return Err("empty name".to_string());
        }
        if self.motion.filter.trim().is_empty() {
            return Err("empty motion filter".to_string());
        }
        if !(1..=120).contains(&self.motion.fps) {
            return Err(format!("fps {} outside 1..120", self.motion.fps));
        }
        if self.limits.max_duration_ms < self.limits.min_duration_ms {
            return Err("max duration below min duration".to_string());
        }
        if self.limits.min_duration_ms <= 0 {
            return Err("min duration must be positive".to_string());
        }
        if self.limits.max_output_width < 16 || self.limits.max_output_height < 16 {
            return Err("output ceiling below 16px".to_string());
        }
        if self.base_cost_usd < 0.0 || self.cost_per_second_usd < 0.0 {
            return Err("negative cost".to_string());
        }
        Ok(())
    }
}

/// Parsed catalog: the list of selectable motion effects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TemplateCatalog {
    templates: Vec<MotionTemplate>,
}

impl TemplateCatalog {
    /// Catalog parsed from the embedded defaults.
    pub fn embedded() -> Self {
        match parse_catalog(EMBEDDED_CATALOG) {
            Ok(catalog) => catalog,
            Err(e) => {
                log::error!("embedded motion template catalog is invalid: {e}");
                Self::default()
            }
        }
    }

    /// Lookup by catalog id.
    pub fn find(&self, id: &str) -> Option<&MotionTemplate> {
        self.templates.iter().find(|template| template.id == id)
    }

    /// Every valid entry, in catalog order.
    pub fn templates(&self) -> &[MotionTemplate] {
        &self.templates
    }

    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    fn from_entries(entries: Vec<MotionTemplate>) -> Self {
        let mut templates: Vec<MotionTemplate> = Vec::new();
        for entry in entries {
            match entry.validate() {
                Ok(()) => {
                    if templates.iter().any(|kept| kept.id == entry.id) {
                        log::warn!(
                            "motion template {} duplicated; keeping the first entry",
                            entry.id
                        );
                    } else {
                        templates.push(entry);
                    }
                }
                Err(reason) => {
                    log::warn!("motion template entry rejected ({reason})");
                }
            }
        }
        Self { templates }
    }
}

/// Parses a catalog document, dropping structurally invalid entries.
pub fn parse_catalog(raw: &str) -> Result<TemplateCatalog, serde_json::Error> {
    let entries: Vec<MotionTemplate> = serde_json::from_str(raw)?;
    Ok(TemplateCatalog::from_entries(entries))
}

/// The process-wide catalog: env override when readable, embedded otherwise.
pub fn catalog() -> &'static TemplateCatalog {
    CATALOG.get_or_init(load_catalog)
}

/// Loads the catalog, preferring `CATALOG_PATH_ENV` and never failing: a
/// missing or broken file falls back to the embedded defaults.
pub fn load_catalog() -> TemplateCatalog {
    if let Ok(path) = std::env::var(CATALOG_PATH_ENV) {
        let path = path.trim().to_string();
        if !path.is_empty() {
            match std::fs::read_to_string(&path) {
                Ok(raw) => match parse_catalog(&raw) {
                    Ok(catalog) if !catalog.is_empty() => {
                        log::info!(
                            "motion template catalog loaded from {path} ({} entries)",
                            catalog.templates().len()
                        );
                        return catalog;
                    }
                    Ok(_) => {
                        log::warn!("motion template catalog {path} has no usable entries; using embedded defaults")
                    }
                    Err(e) => {
                        log::error!("motion template catalog {path} is invalid: {e}; using embedded defaults")
                    }
                },
                Err(e) => {
                    log::error!(
                        "motion template catalog {path} unreadable: {e}; using embedded defaults"
                    )
                }
            }
        }
    }
    TemplateCatalog::embedded()
}

/// Per-run cost cap in USD. A missing or broken value falls back to the
/// default so a typo can never disable the cap.
pub fn run_cost_cap_usd() -> f64 {
    match std::env::var(COST_CAP_ENV) {
        Ok(raw) => match raw.trim().parse::<f64>() {
            Ok(value) if value.is_finite() && value > 0.0 => value,
            _ => {
                log::warn!("{COST_CAP_ENV} is not a positive number; using {DEFAULT_COST_CAP_USD}");
                DEFAULT_COST_CAP_USD
            }
        },
        Err(_) => DEFAULT_COST_CAP_USD,
    }
}

/// USD to integer micro-dollars, the scale costs are compared and echoed at.
pub fn usd_to_micros(value: f64) -> i64 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    (value * 1_000_000.0).round() as i64
}

/// Integer micro-dollars back to USD, for display and JSON payloads.
pub fn micros_to_usd(micros: i64) -> f64 {
    (micros.max(0) as f64) / 1_000_000.0
}

#[cfg(test)]
#[path = "templates_tests.rs"]
mod templates_tests;

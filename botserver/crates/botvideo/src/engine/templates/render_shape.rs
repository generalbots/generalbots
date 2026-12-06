//! Render shape of a motion template: the declared aspects in preference order,
//! the output dimensions for one aspect and the ffmpeg filter with every
//! catalog placeholder substituted (#3098).

use super::{AspectRatio, MotionTemplate};

impl MotionTemplate {
    /// Parsed aspect ratios, in catalog order. Entries with a malformed label
    /// are dropped by [`super::TemplateCatalog`] validation, so a template that
    /// is in the catalog always yields at least one aspect here.
    pub fn aspects(&self) -> Vec<AspectRatio> {
        self.required_aspects
            .iter()
            .filter_map(|raw| AspectRatio::parse(raw).ok())
            .collect()
    }

    /// Aspect used when the request does not select one.
    pub fn default_aspect(&self) -> AspectRatio {
        self.aspects().first().copied().unwrap_or(AspectRatio {
            width: 16,
            height: 9,
        })
    }

    /// Output width for the default aspect.
    pub fn output_width(&self) -> i32 {
        self.output_dimensions(self.default_aspect()).0
    }

    /// Output height for the default aspect.
    pub fn output_height(&self) -> i32 {
        self.output_dimensions(self.default_aspect()).1
    }

    /// Output size for one aspect: the template's short side is kept and the
    /// long side follows the ratio, then both are clamped by the template
    /// ceiling and rounded to even numbers (x264 needs even dimensions).
    pub fn output_dimensions(&self, aspect: AspectRatio) -> (i32, i32) {
        let short = i64::from(self.motion.width.min(self.motion.height).max(16));
        let (width, height) = if aspect.width >= aspect.height {
            (
                short * i64::from(aspect.width) / i64::from(aspect.height),
                short,
            )
        } else {
            (
                short,
                short * i64::from(aspect.height) / i64::from(aspect.width),
            )
        };

        let ceiling_width = i64::from(self.limits.max_output_width.max(16));
        let ceiling_height = i64::from(self.limits.max_output_height.max(16));
        let even = |value: i64| ((value / 2) * 2).clamp(16, i64::MAX) as i32;
        (
            even(width.min(ceiling_width)),
            even(height.min(ceiling_height)),
        )
    }

    /// Frame rate, clamped to a sane broadcast range.
    pub fn fps(&self) -> i32 {
        self.motion.fps.clamp(1, 120)
    }

    /// Full ffmpeg filter for the default aspect.
    pub fn filter(&self, duration_ms: i64) -> String {
        self.filter_for(duration_ms, self.default_aspect())
    }

    /// Full ffmpeg filter for one aspect: scale/pad prelude, the motion recipe
    /// with every placeholder substituted, then a pixel-format conversion.
    pub fn filter_for(&self, duration_ms: i64, aspect: AspectRatio) -> String {
        let (width, height) = self.output_dimensions(aspect);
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
}

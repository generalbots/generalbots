use std::collections::BTreeMap;

use super::{
    ApprovedBaseline, CandidatePreview, ChangedRegion, ComparisonFailure, ComparisonReport,
    ComparisonVerdict, EffectDelta, GeometryDelta, ImageFrame, RenderTolerance, SemanticNode,
    UnverifiedReason,
};

pub fn compare_previews(
    baseline: Option<&ApprovedBaseline>,
    candidate: &CandidatePreview,
    tolerance: Option<&RenderTolerance>,
) -> ComparisonReport {
    let baseline = match baseline {
        Some(baseline) => baseline,
        None => return super::unverified(candidate, None, UnverifiedReason::MissingBaseline),
    };
    let tolerance = match tolerance {
        Some(tolerance) => tolerance,
        None => return super::unverified(candidate, Some(baseline), UnverifiedReason::MissingTolerance),
    };
    if let Err(error) = baseline.environment.validate() {
        return super::unverified(
            candidate,
            Some(baseline),
            UnverifiedReason::EnvironmentMismatch(error.to_string()),
        );
    }
    if let Err(error) = candidate.environment.validate() {
        return super::unverified(
            candidate,
            Some(baseline),
            UnverifiedReason::EnvironmentMismatch(error.to_string()),
        );
    }
    if let Err(error) = tolerance.validate() {
        return super::unverified(
            candidate,
            Some(baseline),
            UnverifiedReason::EnvironmentMismatch(error.to_string()),
        );
    }
    for font in &baseline.environment.fonts {
        if !candidate.environment.fonts.contains(font) {
            return super::unverified(
                candidate,
                Some(baseline),
                UnverifiedReason::MissingFont(font.clone()),
            );
        }
    }
    if baseline.environment.locale != candidate.environment.locale {
        return super::unverified(candidate, Some(baseline), UnverifiedReason::EnvironmentMismatch("locale".to_string()));
    }
    if baseline.environment.time_zone != candidate.environment.time_zone {
        return super::unverified(candidate, Some(baseline), UnverifiedReason::EnvironmentMismatch("time zone".to_string()));
    }
    if baseline.environment.scale_css_px != candidate.environment.scale_css_px {
        return super::unverified(candidate, Some(baseline), UnverifiedReason::EnvironmentMismatch("scale".to_string()));
    }
    if baseline.environment.viewport != candidate.environment.viewport {
        return super::unverified(candidate, Some(baseline), UnverifiedReason::EnvironmentMismatch("viewport".to_string()));
    }
    if baseline.environment.renderer_version != candidate.environment.renderer_version {
        return super::unverified(
            candidate,
            Some(baseline),
            UnverifiedReason::EnvironmentMismatch("renderer version".to_string()),
        );
    }
    let mut failures = Vec::new();
    let mut geometry_deltas = Vec::new();
    let mut effects = Vec::new();
    let mut baseline_nodes: BTreeMap<&str, &SemanticNode> = BTreeMap::new();
    for node in &baseline.semantic {
        if baseline_nodes.insert(node.uid.as_str(), node).is_some() {
            failures.push(ComparisonFailure::InvalidBaseline(format!("duplicate uid {}", node.uid)));
        }
    }
    let mut candidate_nodes: BTreeMap<&str, &SemanticNode> = BTreeMap::new();
    for node in &candidate.semantic {
        if candidate_nodes.insert(node.uid.as_str(), node).is_some() {
            failures.push(ComparisonFailure::InvalidCandidate(format!("duplicate uid {}", node.uid)));
        }
    }
    let mut matched = 0usize;
    for node in &baseline.semantic {
        match candidate_nodes.get(node.uid.as_str()) {
            Some(candidate_node) => {
                matched += 1;
                compare_semantic_node(node, candidate_node, tolerance, &mut failures, &mut geometry_deltas, &mut effects);
            }
            None => {
                if let Some(other) = candidate.semantic.iter().find(|candidate_node| {
                    candidate_node.kind == node.kind
                        && candidate_node.label == node.label
                        && candidate_node.text == node.text
                }) {
                    failures.push(ComparisonFailure::UidMismatch {
                        expected: node.uid.clone(),
                        actual: other.uid.clone(),
                    });
                } else {
                    failures.push(ComparisonFailure::MissingSemanticUid(node.uid.clone()));
                }
            }
        }
    }
    for candidate_node in &candidate.semantic {
        if !baseline_nodes.contains_key(candidate_node.uid.as_str()) {
            let already_reported = failures.iter().any(|failure| matches!(
                failure,
                ComparisonFailure::UidMismatch { actual, .. } if actual == &candidate_node.uid
            ));
            if !already_reported {
                failures.push(ComparisonFailure::ExtraSemanticUid(candidate_node.uid.clone()));
            }
        }
        for control in &candidate_node.controls {
            if control.clipped {
                failures.push(ComparisonFailure::ClippedControl {
                    uid: candidate_node.uid.clone(),
                    control_uid: control.uid.clone(),
                });
            }
        }
    }
    if !failures.is_empty() {
        return ComparisonReport {
            app: candidate.app.clone(),
            case_id: baseline.case_id.clone(),
            verdict: ComparisonVerdict::Failed,
            failures,
            unverified: None,
            geometry_deltas,
            effects,
            changed_regions: Vec::new(),
            compared_nodes: matched,
            compared_pixels: 0,
            semantic_first: true,
            image_compared: false,
        };
    }
    let mut changed_regions = Vec::new();
    let mut compared_pixels = 0usize;
    let mut image_compared = false;
    match (&baseline.reference_image, &candidate.image) {
        (Some(reference), Some(image)) => {
            image_compared = true;
            if let Err(error) = reference.validate() {
                failures.push(ComparisonFailure::InvalidBaseline(error.to_string()));
            } else if let Err(error) = image.validate() {
                failures.push(ComparisonFailure::InvalidImage(error.to_string()));
            } else if reference.width != image.width || reference.height != image.height {
                failures.push(ComparisonFailure::ImageSizeMismatch {
                    expected: (reference.width, reference.height),
                    actual: (image.width, image.height),
                });
            } else {
                compared_pixels = reference.width * reference.height;
                let diff = compare_images(reference, image, tolerance.allowed_antialias_delta, &mut changed_regions);
                if diff > 0 {
                    let fraction = diff as f64 / compared_pixels.max(1) as f64;
                    if fraction > tolerance.max_changed_region_fraction {
                        failures.push(ComparisonFailure::ImageChangedRegions {
                            changed_pixels: diff,
                            fraction,
                            max_fraction: tolerance.max_changed_region_fraction,
                        });
                    }
                }
            }
        }
        (Some(_), None) => {
            return super::unverified(candidate, Some(baseline), UnverifiedReason::MissingImageBaseline);
        }
        (None, Some(_)) => {
            return super::unverified(candidate, Some(baseline), UnverifiedReason::MissingImageBaseline);
        }
        (None, None) => {}
    }
    let verdict = if failures.is_empty() {
        ComparisonVerdict::Passed
    } else {
        ComparisonVerdict::Failed
    };
    ComparisonReport {
        app: candidate.app.clone(),
        case_id: baseline.case_id.clone(),
        verdict,
        failures,
        unverified: None,
        geometry_deltas,
        effects,
        changed_regions,
        compared_nodes: matched,
        compared_pixels,
        semantic_first: true,
        image_compared,
    }
}

fn compare_semantic_node(
    expected: &SemanticNode,
    actual: &SemanticNode,
    tolerance: &RenderTolerance,
    failures: &mut Vec<ComparisonFailure>,
    geometry_deltas: &mut Vec<GeometryDelta>,
    effects: &mut Vec<EffectDelta>,
) {
    let dx = actual.bounds_css_px.x_css_px - expected.bounds_css_px.x_css_px;
    let dy = actual.bounds_css_px.y_css_px - expected.bounds_css_px.y_css_px;
    let dw = actual.bounds_css_px.width_css_px - expected.bounds_css_px.width_css_px;
    let dh = actual.bounds_css_px.height_css_px - expected.bounds_css_px.height_css_px;
    let max_abs = dx.abs().max(dy.abs()).max(dw.abs()).max(dh.abs());
    geometry_deltas.push(GeometryDelta {
        uid: expected.uid.clone(),
        dx_css_px: dx,
        dy_css_px: dy,
        dw_css_px: dw,
        dh_css_px: dh,
        max_abs_css_px: max_abs,
    });
    if !max_abs.is_finite() || max_abs > tolerance.geometry_delta_css_px {
        failures.push(ComparisonFailure::GeometryDelta {
            uid: expected.uid.clone(),
            delta_css_px: max_abs,
            tolerance_css_px: tolerance.geometry_delta_css_px,
        });
    }
    if expected.text != actual.text {
        failures.push(ComparisonFailure::TextChanged {
            uid: expected.uid.clone(),
        });
    }
    for glyph in &expected.glyphs {
        if !actual.glyphs.contains(glyph) {
            failures.push(ComparisonFailure::LostGlyph {
                uid: expected.uid.clone(),
                glyph: glyph.clone(),
            });
        }
    }
    if expected.glyphs.len() != actual.glyphs.len() && failures.iter().all(|f| !matches!(f, ComparisonFailure::LostGlyph { uid, .. } if uid == &expected.uid)) {
        failures.push(ComparisonFailure::LostGlyph {
            uid: expected.uid.clone(),
            glyph: format!("count {} -> {}", expected.glyphs.len(), actual.glyphs.len()),
        });
    }
    for control in &expected.controls {
        match actual.controls.iter().find(|candidate| candidate.uid == control.uid) {
            Some(candidate_control) => {
                if candidate_control.clipped && !control.clipped {
                    // Reported by the candidate-wide clipped-control pass below.
                    let _ = candidate_control;
                }
            }
            None => failures.push(ComparisonFailure::MissingControl {
                uid: expected.uid.clone(),
                control_uid: control.uid.clone(),
            }),
        }
    }
    if expected.effect != actual.effect {
        effects.push(EffectDelta {
            uid: expected.uid.clone(),
            expected: expected.effect.clone(),
            actual: actual.effect.clone(),
        });
        failures.push(ComparisonFailure::EffectChanged {
            uid: expected.uid.clone(),
            expected: expected.effect.clone(),
            actual: actual.effect.clone(),
        });
    }
}

fn compare_images(
    reference: &ImageFrame,
    candidate: &ImageFrame,
    allowed_antialias_delta: u8,
    changed_regions: &mut Vec<ChangedRegion>,
) -> usize {
    let mut changed_pixels = 0usize;
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    for y in 0..reference.height {
        for x in 0..reference.width {
            let offset = (y * reference.width + x) * 4;
            let reference_pixel = reference.rgba.get(offset..offset + 4);
            let candidate_pixel = candidate.rgba.get(offset..offset + 4);
            let (reference_pixel, candidate_pixel) = match (reference_pixel, candidate_pixel) {
                (Some(a), Some(b)) => (a, b),
                _ => continue,
            };
            let differs = reference_pixel
                .iter()
                .zip(candidate_pixel.iter())
                .any(|(a, b)| a.abs_diff(*b) > allowed_antialias_delta);
            if differs {
                changed_pixels += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if changed_pixels > 0 {
        changed_regions.push(ChangedRegion {
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
            changed_pixels,
        });
    }
    changed_pixels
}

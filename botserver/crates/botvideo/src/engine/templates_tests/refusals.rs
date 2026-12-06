//! Registry and refusal tests for the motion template catalog (#3098): every
//! shipped template is parsed and validated, and every refusal variant has a
//! case. Offline, no database and no media binary.

use crate::engine::templates::*;

/// A minimal catalog entry with the given parameters, for the validation and
/// refusal tests below.
fn probe_entry(aspects: &str, default_ms: i64, min_ms: i64, max_ms: i64) -> String {
    format!(
        r#"{{
          "id": "probe",
          "name": "Probe",
          "description": "",
          "thumbnail": "",
          "category": "",
          "required_aspects": {aspects},
          "prompt_pattern": "",
          "base_cost_usd": 0.0,
          "cost_per_second_usd": 0.0,
          "motion": {{ "filter": "null", "fps": 30, "width": 1920, "height": 1080 }},
          "limits": {{
            "default_duration_ms": {default_ms},
            "min_duration_ms": {min_ms},
            "max_duration_ms": {max_ms},
            "max_output_width": 3840,
            "max_output_height": 2160
          }}
        }}"#
    )
}

fn probe_catalog(aspects: &str, default_ms: i64, min_ms: i64, max_ms: i64) -> TemplateCatalog {
    parse_catalog(&format!("[{}]", probe_entry(aspects, default_ms, min_ms, max_ms)))
        .expect("probe catalog is valid json")
}

#[test]
fn every_embedded_template_declares_valid_parameters() {
    let catalog = TemplateCatalog::embedded();
    assert_eq!(
        catalog.templates().len(),
        9,
        "the shipped registry is the nine motion effects"
    );

    for template in catalog.templates() {
        assert!(
            template.validate().is_ok(),
            "template {} does not validate: {:?}",
            template.id,
            template.validate()
        );
        assert!(!template.name.trim().is_empty());

        let aspects = template.aspects();
        assert!(
            !aspects.is_empty() && aspects.len() == template.required_aspects.len(),
            "template {} must declare parseable aspects",
            template.id
        );
        for aspect in &aspects {
            assert_eq!(
                AspectRatio::parse(&aspect.label()).ok(),
                Some(*aspect),
                "template {} aspect {} does not round-trip",
                template.id,
                aspect.label()
            );
        }

        let limits = &template.limits;
        assert!(limits.min_duration_ms > 0);
        assert!(limits.min_duration_ms <= limits.default_duration_ms);
        assert!(limits.default_duration_ms <= limits.max_duration_ms);
        assert!(limits.max_output_width >= 16 && limits.max_output_height >= 16);
        assert!((1..=120).contains(&template.motion.fps));
        assert!(template.base_cost_usd >= 0.0 && template.cost_per_second_usd >= 0.0);
    }
}

#[test]
fn every_embedded_template_resolves_at_its_declared_bounds() {
    let catalog = TemplateCatalog::embedded();
    for template in catalog.templates() {
        let (resolved, selection) = catalog
            .resolve(&template.id, None, None)
            .expect("defaults resolve for every template");
        assert_eq!(resolved.id, template.id);
        assert_eq!(selection.duration_ms, template.limits.default_duration_ms);
        assert_eq!(selection.aspect, template.default_aspect());

        for aspect in template.aspects() {
            for duration_ms in [template.limits.min_duration_ms, template.limits.max_duration_ms] {
                let (_, selection) = catalog
                    .resolve(&template.id, Some(duration_ms), Some(&aspect.label()))
                    .expect("declared bounds resolve");
                assert_eq!(selection.duration_ms, duration_ms);
                assert_eq!(selection.aspect, aspect);
            }
        }
    }
}

#[test]
fn every_declared_aspect_renders_even_dimensions_inside_its_ceiling() {
    let catalog = TemplateCatalog::embedded();
    for template in catalog.templates() {
        for aspect in template.aspects() {
            let (width, height) = template.output_dimensions(aspect);
            assert!(width >= 16 && height >= 16);
            assert_eq!(width % 2, 0, "{} {width} is not even", template.id);
            assert_eq!(height % 2, 0, "{} {height} is not even", template.id);
            assert!(width <= template.limits.max_output_width);
            assert!(height <= template.limits.max_output_height);
            if aspect.width > aspect.height {
                assert!(width > height);
            } else if aspect.width < aspect.height {
                assert!(height > width);
            } else {
                assert_eq!(width, height);
            }
            assert!(
                template
                    .filter_for(template.limits.default_duration_ms, aspect)
                    .contains(&format!("scale={width}:{height}")),
                "{} {} does not size the filter to its aspect",
                template.id,
                aspect.label()
            );
        }
    }
}

#[test]
fn aspect_labels_parse_strictly() {
    assert_eq!(
        AspectRatio::parse("16:9"),
        Ok(AspectRatio {
            width: 16,
            height: 9
        })
    );
    assert_eq!(
        AspectRatio::parse(" 9 : 16 "),
        Ok(AspectRatio {
            width: 9,
            height: 16
        })
    );
    assert!(AspectRatio::parse("16x9").is_err());
    assert!(AspectRatio::parse("16").is_err());
    assert!(AspectRatio::parse("0:9").is_err());
    assert!(AspectRatio::parse("16:-9").is_err());
    assert!(AspectRatio::parse("wide:tall").is_err());
    assert_eq!(AspectRatio::parse("16:9").map(|a| a.label()), Ok("16:9".to_string()));
}

#[test]
fn an_unknown_template_is_refused() {
    let catalog = TemplateCatalog::embedded();
    assert_eq!(
        catalog.resolve("ghost-effect", None, None),
        Err(TemplateRefusal::UnknownTemplate("ghost-effect".to_string()))
    );
    assert!(catalog
        .resolve("ghost-effect", None, None)
        .expect_err("unknown template")
        .to_string()
        .contains("ghost-effect"));
}

#[test]
fn a_duration_below_the_template_minimum_is_refused() {
    let catalog = probe_catalog(r#"["16:9"]"#, 4000, 1000, 8000);
    assert_eq!(
        catalog.resolve("probe", Some(999), None),
        Err(TemplateRefusal::DurationOutOfRange {
            requested_ms: 999,
            min_ms: 1000,
            max_ms: 8000,
        })
    );
    assert_eq!(
        catalog
            .resolve("probe", Some(999), None)
            .expect_err("below minimum")
            .to_string(),
        "duration_ms 999 is outside the 1000..8000 range of this template"
    );
}

#[test]
fn a_duration_above_the_template_maximum_is_refused() {
    let catalog = probe_catalog(r#"["16:9"]"#, 4000, 1000, 8000);
    assert_eq!(
        catalog.resolve("probe", Some(8001), None),
        Err(TemplateRefusal::DurationOutOfRange {
            requested_ms: 8001,
            min_ms: 1000,
            max_ms: 8000,
        })
    );
}

#[test]
fn the_duration_bounds_are_inclusive() {
    let catalog = probe_catalog(r#"["16:9"]"#, 4000, 1000, 8000);
    assert_eq!(
        catalog.resolve("probe", Some(1000), None).map(|(_, s)| s.duration_ms),
        Ok(1000)
    );
    assert_eq!(
        catalog.resolve("probe", Some(8000), None).map(|(_, s)| s.duration_ms),
        Ok(8000)
    );
}

#[test]
fn a_non_positive_duration_is_refused() {
    let catalog = probe_catalog(r#"["16:9"]"#, 4000, 1000, 8000);
    for duration_ms in [0, -1, -30_000] {
        match catalog.resolve("probe", Some(duration_ms), None) {
            Err(TemplateRefusal::InvalidDuration(message)) => {
                assert_eq!(message, "duration_ms must be a positive number");
            }
            other => panic!("duration {duration_ms} was not refused: {other:?}"),
        }
    }
}

#[test]
fn an_undeclared_aspect_is_refused() {
    let catalog = probe_catalog(r#"["16:9", "9:16"]"#, 4000, 1000, 8000);
    assert_eq!(
        catalog.resolve("probe", None, Some("4:3")),
        Err(TemplateRefusal::UnsupportedAspect {
            requested: "4:3".to_string(),
            supported: vec!["16:9".to_string(), "9:16".to_string()],
        })
    );
    assert!(catalog
        .resolve("probe", None, Some("4:3"))
        .expect_err("undeclared aspect")
        .to_string()
        .contains("16:9, 9:16"));
}

#[test]
fn a_malformed_aspect_is_refused() {
    let catalog = probe_catalog(r#"["16:9"]"#, 4000, 1000, 8000);
    for raw in ["wide", "16x9", "0:9", "16:-9"] {
        match catalog.resolve("probe", None, Some(raw)) {
            Err(TemplateRefusal::InvalidAspect(_)) => {}
            other => panic!("aspect {raw} was not refused: {other:?}"),
        }
    }
}

#[test]
fn an_omitted_aspect_falls_back_to_the_first_declared_one() {
    let catalog = probe_catalog(r#"["9:16", "16:9"]"#, 4000, 1000, 8000);
    let (_, selection) = catalog
        .resolve("probe", None, Some("   "))
        .expect("blank aspect is no aspect");
    assert_eq!(selection.aspect.label(), "9:16");
}

#[test]
fn an_entry_without_aspects_is_dropped() {
    let catalog = probe_catalog("[]", 4000, 1000, 8000);
    assert!(catalog.is_empty());
    assert_eq!(
        catalog.resolve("probe", None, None),
        Err(TemplateRefusal::UnknownTemplate("probe".to_string()))
    );
}

#[test]
fn an_entry_with_a_malformed_or_duplicate_aspect_is_dropped() {
    for aspects in [r#"["16:9", "banana"]"#, r#"["16:9", "16:9"]"#, r#"["0:9"]"#] {
        let catalog = probe_catalog(aspects, 4000, 1000, 8000);
        assert!(catalog.is_empty(), "entry with {aspects} survived");
    }
}

#[test]
fn an_entry_whose_default_duration_is_outside_its_bounds_is_dropped() {
    let catalog = probe_catalog(r#"["16:9"]"#, 20_000, 1000, 8000);
    assert!(catalog.is_empty());
}

#[test]
fn template_selection_cost_uses_the_resolved_duration() {
    let catalog = probe_catalog(r#"["16:9"]"#, 4000, 1000, 8000);
    let (template, selection) = catalog
        .resolve("probe", Some(2000), None)
        .expect("resolves");
    assert_eq!(template.selection_cost_usd(&selection), 0.0);
}

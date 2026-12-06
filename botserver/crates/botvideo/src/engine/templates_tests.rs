//! Offline unit tests for the motion template catalog (#3098).
//!
//! The catalog is the product surface for this feature: a malformed entry, a
//! limit that does not clamp or a missing placeholder substitution all render
//! a broken clip, so they are caught here without a database or ffmpeg.

use super::*;

const MINIMAL_CATALOG: &str = r#"[
  {
    "id": "test-push",
    "name": "Test Push",
    "description": "Catalog test entry",
    "thumbnail": "/video/templates/test-push.svg",
    "category": "cinematic",
    "required_aspects": ["16:9", "9:16"],
    "prompt_pattern": "Push into {subject}",
    "base_cost_usd": 0.1,
    "cost_per_second_usd": 0.5,
    "motion": {
      "filter": "zoompan=z='min(zoom+0.001,1.2)':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={frames}:s={W}x{H}:fps={fps}",
      "fps": 25,
      "width": 1280,
      "height": 720
    },
    "limits": {
      "default_duration_ms": 4000,
      "min_duration_ms": 1000,
      "max_duration_ms": 8000,
      "max_output_width": 1920,
      "max_output_height": 1080
    }
  }
]"#;

#[test]
fn embedded_catalog_parses_with_unique_valid_entries() {
    let catalog = TemplateCatalog::embedded();
    assert!(!catalog.is_empty());

    let mut ids: Vec<&str> = catalog.templates().iter().map(|t| t.id.as_str()).collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "catalog ids must be unique");
}

#[test]
fn every_embedded_template_substitutes_every_placeholder() {
    let catalog = TemplateCatalog::embedded();
    for template in catalog.templates() {
        let filter = template.filter(template.limits.default_duration_ms);
        for placeholder in [
            "{W}",
            "{H}",
            "{fps}",
            "{frames}",
            "{seconds}",
            "{fade_out_st}",
        ] {
            assert!(
                !filter.contains(placeholder),
                "template {} left {placeholder} in {filter}",
                template.id
            );
        }
        assert!(
            filter.contains("format=yuv420p"),
            "template {} loses the pixel format",
            template.id
        );
        assert!(
            filter.contains(&format!(
                "scale={}:{}:",
                template.output_width(),
                template.output_height()
            )),
            "template {} does not size the output",
            template.id
        );
    }
}

#[test]
fn parse_drops_structurally_invalid_entries_and_keeps_the_rest() {
    let raw = r#"[
      {
        "id": "ok",
        "name": "Fine",
        "description": "",
        "thumbnail": "",
        "category": "",
        "required_aspects": ["16:9"],
        "prompt_pattern": "",
        "base_cost_usd": 0.0,
        "cost_per_second_usd": 0.0,
        "motion": { "filter": "fade=t=in:st=0:d=1", "fps": 30, "width": 640, "height": 360 },
        "limits": {
          "default_duration_ms": 3000,
          "min_duration_ms": 1000,
          "max_duration_ms": 6000,
          "max_output_width": 1920,
          "max_output_height": 1080
        }
      },
      {
        "id": "no-filter",
        "name": "Broken",
        "description": "",
        "thumbnail": "",
        "category": "",
        "required_aspects": ["16:9"],
        "prompt_pattern": "",
        "base_cost_usd": 0.0,
        "cost_per_second_usd": 0.0,
        "motion": { "filter": "", "fps": 30, "width": 640, "height": 360 },
        "limits": {
          "default_duration_ms": 3000,
          "min_duration_ms": 1000,
          "max_duration_ms": 6000,
          "max_output_width": 1920,
          "max_output_height": 1080
        }
      }
    ]"#;

    let catalog = parse_catalog(raw).expect("valid json with one bad entry");
    assert_eq!(catalog.templates().len(), 1);
    assert_eq!(catalog.templates()[0].id, "ok");
}

#[test]
fn a_broken_document_is_an_error_not_a_panic() {
    assert!(parse_catalog("not json").is_err());
}

#[test]
fn lookup_by_id_returns_the_entry_or_none() {
    let catalog = parse_catalog(MINIMAL_CATALOG).expect("test catalog");
    assert!(catalog.find("test-push").is_some());
    assert!(catalog.find("does-not-exist").is_none());
}

#[test]
fn duration_is_clamped_into_the_template_limits() {
    let catalog = parse_catalog(MINIMAL_CATALOG).expect("test catalog");
    let template = catalog.find("test-push").expect("entry");

    assert_eq!(template.clamp_duration_ms(None), 4000);
    assert_eq!(template.clamp_duration_ms(Some(100)), 1000);
    assert_eq!(template.clamp_duration_ms(Some(99_000)), 8000);
    assert_eq!(template.clamp_duration_ms(Some(2500)), 2500);
}

#[test]
fn output_and_fps_stay_inside_their_ceilings() {
    let raw = r#"[
      {
        "id": "oversized",
        "name": "Oversized",
        "description": "",
        "thumbnail": "",
        "category": "",
        "required_aspects": ["16:9"],
        "prompt_pattern": "",
        "base_cost_usd": 0.0,
        "cost_per_second_usd": 0.0,
        "motion": { "filter": "null", "fps": 60, "width": 9000, "height": 9000 },
        "limits": {
          "default_duration_ms": 3000,
          "min_duration_ms": 1000,
          "max_duration_ms": 6000,
          "max_output_width": 1920,
          "max_output_height": 1080
        }
      }
    ]"#;
    let catalog = parse_catalog(raw).expect("test catalog");
    let template = catalog.find("oversized").expect("entry");

    assert_eq!(template.output_width(), 1920);
    assert_eq!(template.output_height(), 1080);

    // The catalog rejects an out-of-range fps, so the clamp is asserted on a
    // mutated entry rather than through a dropped catalog row.
    let mut hostile = template.clone();
    hostile.motion.fps = 240;
    assert_eq!(hostile.fps(), 120);
    hostile.motion.fps = 0;
    assert_eq!(hostile.fps(), 1);
}

#[test]
fn cost_is_the_base_plus_per_second_rate() {
    let catalog = parse_catalog(MINIMAL_CATALOG).expect("test catalog");
    let template = catalog.find("test-push").expect("entry");

    // base 0.10 + 4 s x 0.50
    assert_eq!(template.estimate_cost_usd(4000), 2.1);
    assert_eq!(template.estimate_cost_usd(1000), 0.6);
    assert_eq!(template.estimate_cost_usd(0), 0.1);
    assert_eq!(template.estimate_cost_usd(-5), 0.1);
}

#[test]
fn micros_round_trip_and_never_go_negative() {
    assert_eq!(usd_to_micros(1.5), 1_500_000);
    assert_eq!(usd_to_micros(0.000001), 1);
    assert_eq!(usd_to_micros(-3.0), 0);
    assert_eq!(usd_to_micros(f64::NAN), 0);
    assert_eq!(micros_to_usd(1_500_000), 1.5);
    assert_eq!(micros_to_usd(-10), 0.0);
}

#[test]
fn the_prompt_pattern_absorbs_the_optional_prompt() {
    let catalog = parse_catalog(MINIMAL_CATALOG).expect("test catalog");
    let template = catalog.find("test-push").expect("entry");

    assert_eq!(template.combined_prompt(None), "Push into {subject}");
    assert_eq!(
        template.combined_prompt(Some("  extra detail  ")),
        "Push into {subject} extra detail"
    );
    assert_eq!(template.combined_prompt(Some("   ")), "Push into {subject}");
}

#[test]
fn an_env_catalog_file_replaces_the_embedded_defaults() {
    let path = std::env::temp_dir().join("gb_video_motion_templates_3098.json");
    if std::fs::write(&path, MINIMAL_CATALOG).is_err() {
        return;
    }
    let previous = std::env::var(CATALOG_PATH_ENV).ok();
    std::env::set_var(CATALOG_PATH_ENV, &path);

    let catalog = load_catalog();
    assert_eq!(catalog.templates().len(), 1);
    assert_eq!(catalog.templates()[0].id, "test-push");

    match previous {
        Some(value) => std::env::set_var(CATALOG_PATH_ENV, value),
        None => std::env::remove_var(CATALOG_PATH_ENV),
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_missing_env_catalog_file_falls_back_to_the_embedded_defaults() {
    let previous = std::env::var(CATALOG_PATH_ENV).ok();
    std::env::set_var(
        CATALOG_PATH_ENV,
        "/tmp/opencode/definitely-absent-3098.json",
    );

    let catalog = load_catalog();
    assert!(!catalog.is_empty());

    match previous {
        Some(value) => std::env::set_var(CATALOG_PATH_ENV, value),
        None => std::env::remove_var(CATALOG_PATH_ENV),
    }
}

#[test]
fn the_cost_cap_falls_back_when_the_env_value_is_broken() {
    let previous = std::env::var(COST_CAP_ENV).ok();

    std::env::set_var(COST_CAP_ENV, "not-a-number");
    assert_eq!(run_cost_cap_usd(), DEFAULT_COST_CAP_USD);

    std::env::set_var(COST_CAP_ENV, "-2");
    assert_eq!(run_cost_cap_usd(), DEFAULT_COST_CAP_USD);

    std::env::set_var(COST_CAP_ENV, "2.5");
    assert_eq!(run_cost_cap_usd(), 2.5);

    std::env::remove_var(COST_CAP_ENV);
    assert_eq!(run_cost_cap_usd(), DEFAULT_COST_CAP_USD);

    if let Some(value) = previous {
        std::env::set_var(COST_CAP_ENV, value);
    }
}

#[path = "templates_tests/refusals.rs"]
mod refusals;

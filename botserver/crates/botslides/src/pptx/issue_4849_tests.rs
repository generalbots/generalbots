//! #4849 — rebuilt PPTX export writes ordered fade effects and a slide
//! transition as native PowerPoint timing.

use std::collections::BTreeSet;

use super::export_pptx_with_original;
use super::export_to_pptx;
use super::test_support::part;
use crate::ooxml::timing::scan_timing;
use crate::types::*;
use chrono::Utc;

fn animation(kind: &str, trigger: &str, duration: f64, delay: f64) -> Animation {
    Animation {
        animation_type: kind.to_string(),
        trigger: trigger.to_string(),
        duration,
        delay,
        direction: Some("left".to_string()),
    }
}

fn element(id: &str, kind: &str, text: Option<&str>, animations: Vec<Animation>) -> SlideElement {
    SlideElement {
        id: id.to_string(),
        element_type: kind.to_string(),
        x: 10.0,
        y: 20.0,
        width: 400.0,
        height: 120.0,
        rotation: 0.0,
        content: ElementContent {
            text: text.map(str::to_string),
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations,
        z_index: 0,
        locked: false,
    }
}

fn slide(id: &str, elements: Vec<SlideElement>) -> Slide {
    Slide {
        id: id.to_string(),
        layout: "blank".to_string(),
        elements,
        background: SlideBackground::default(),
        hidden: false,
        notes: None,
        transition: None,
        transition_config: None,
        media: None,
        diagrams: Vec::new(),
        groups: Vec::new(),
        connectors: Vec::new(),
    }
}

fn deck(slides: Vec<Slide>) -> Presentation {
    Presentation {
        id: "deck-4849".to_string(),
        name: "Timing deck".to_string(),
        owner_id: "owner".to_string(),
        slides,
        theme: crate::utils::create_default_theme(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        source_bucket: None,
        source_path: None,
        slide_size: None,
        classification: None,
        sections: Vec::new(),
    }
}

fn fade() -> TransitionConfig {
    TransitionConfig {
        transition_type: "fade".to_string(),
        duration: 500.0,
        direction: Some("left".to_string()),
        easing: Some("ease".to_string()),
        advance_on_click: true,
        advance_after_time: None,
        sound: None,
    }
}

fn timing_subtree(xml: &str) -> String {
    let Some(start) = xml.find("<p:timing>") else {
        return String::new();
    };
    let Some(offset) = xml[start..].find("</p:timing>") else {
        return String::new();
    };
    xml[start..start + offset + "</p:timing>".len()].to_string()
}

fn ctn_ids(xml: &str) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = xml[cursor..].find("<p:cTn ") {
        let start = cursor + offset;
        let Some(close) = xml[start..].find('>') else {
            break;
        };
        let tag = &xml[start..start + close];
        if let Some(id_start) = tag.find("id=\"") {
            let value_start = id_start + 4;
            if let Some(value_end) = tag[value_start..].find('"') {
                if let Ok(id) = tag[value_start..value_start + value_end].parse::<u32>() {
                    ids.push(id);
                }
            }
        }
        cursor = start + close + 1;
    }
    ids
}

#[test]
fn export_writes_ordered_fade_timing_and_native_transition() {
    let mut first = slide(
        "s1",
        vec![
            element(
                "e1",
                "text",
                Some("First"),
                vec![animation("fade", "on_click", 0.5, 0.0)],
            ),
            element(
                "e2",
                "text",
                Some("Second"),
                vec![
                    animation("fade", "on_click", 0.25, 0.1),
                    animation("fade-out", "with_previous", 0.4, 0.0),
                ],
            ),
        ],
    );
    first.transition_config = Some(TransitionConfig {
        transition_type: "wipe".to_string(),
        duration: 750.0,
        direction: Some("right".to_string()),
        easing: Some("ease".to_string()),
        advance_on_click: false,
        advance_after_time: Some(5.0),
        sound: None,
    });

    let bytes = export_to_pptx(&deck(vec![first])).expect("export timing deck");
    let xml = part(&bytes, "ppt/slides/slide1.xml");

    let transition_at = xml.find("<p:transition").expect("native transition");
    let timing_at = xml.find("<p:timing>").expect("native timing");
    let clr_at = xml.find("<p:clrMapOvr>").expect("colour map");
    assert!(clr_at < transition_at && transition_at < timing_at, "{xml}");
    assert!(
        xml.contains("spd=\"med\"")
            && xml.contains("p14:dur=\"750\"")
            && xml.contains("advClick=\"0\"")
            && xml.contains("advTm=\"5000\"")
            && xml.contains("<p:wipe dir=\"r\"/>"),
        "transition attributes: {xml}"
    );

    let timing = timing_subtree(&xml);
    assert_eq!(timing.matches("<p:animEffect ").count(), 3, "{timing}");
    let first_target = timing.find("spid=\"2\"").expect("first shape target");
    let second_target = timing.find("spid=\"3\"").expect("second shape target");
    let exit_target = timing
        .rfind("spid=\"3\"")
        .expect("repeated second shape target");
    assert!(
        first_target < second_target && second_target < exit_target,
        "effects keep authored order: {timing}"
    );
    assert!(
        timing.contains("transition=\"in\" filter=\"fade\""),
        "entrance fade: {timing}"
    );
    assert!(
        timing.contains("transition=\"out\" filter=\"fade\""),
        "exit fade: {timing}"
    );
    assert!(timing.contains("dur=\"500\""), "{timing}");
    assert!(timing.contains("dur=\"250\""), "{timing}");
    assert!(timing.contains("dur=\"400\""), "{timing}");
    assert!(timing.contains("<p:cond delay=\"100\"/>"), "{timing}");
    assert!(timing.contains("nodeType=\"clickEffect\""), "{timing}");
    assert!(timing.contains("nodeType=\"withEffect\""), "{timing}");
    assert!(timing.contains("<p:bldP spid=\"2\" grpId=\"0\""), "{timing}");
    assert!(timing.contains("<p:bldP spid=\"3\" grpId=\"1\""), "{timing}");

    let ids = ctn_ids(&timing);
    let unique: BTreeSet<u32> = ids.iter().copied().collect();
    assert_eq!(ids.len(), unique.len(), "timing node ids must be unique: {ids:?}");

    let info = scan_timing(&xml);
    let targets: Vec<u32> = info
        .effect_targets
        .iter()
        .map(|target| target.shape_id)
        .collect();
    assert_eq!(targets, vec![2, 3, 3]);
    assert_eq!(info.transitions.len(), 1);
    let scanned = &info.transitions[0];
    assert_eq!(scanned.effect.as_deref(), Some("wipe"));
    assert_eq!(scanned.direction.as_deref(), Some("r"));
    assert_eq!(scanned.advance_on_click, Some(false));
    assert_eq!(scanned.attributes.get("advTm").map(String::as_str), Some("5000"));
}

#[test]
fn transition_none_unsupported_and_legacy_settings_stay_valid() {
    let mut timed = slide(
        "s1",
        vec![element(
            "e1",
            "text",
            Some("Body"),
            Vec::new(),
        )],
    );
    timed.transition_config = Some(TransitionConfig {
        duration: 1200.0,
        ..fade()
    });
    let mut legacy = slide(
        "s2",
        vec![element("e2", "shape", None, Vec::new())],
    );
    legacy.transition = Some(SlideTransition {
        transition_type: "push".to_string(),
        duration: 400.0,
        direction: Some("up".to_string()),
    });
    let mut ignored = slide(
        "s3",
        vec![element(
            "e3",
            "text",
            Some("Ignored"),
            vec![animation("spin", "on_click", 1.0, 0.0)],
        )],
    );
    ignored.transition_config = Some(TransitionConfig {
        transition_type: "morph".to_string(),
        ..fade()
    });

    let bytes = export_to_pptx(&deck(vec![timed, legacy, ignored])).expect("export variants");
    let first = part(&bytes, "ppt/slides/slide1.xml");
    assert!(first.contains("spd=\"slow\""), "{first}");
    assert!(first.contains("p14:dur=\"1200\""), "{first}");
    assert!(first.contains("advClick=\"1\""), "{first}");
    assert!(!first.contains("advTm="), "{first}");
    assert!(first.contains("<p:fade/>"), "fade ignores side direction: {first}");

    let second = part(&bytes, "ppt/slides/slide2.xml");
    assert!(second.contains("spd=\"fast\""), "{second}");
    assert!(second.contains("advClick=\"1\""), "{second}");
    assert!(second.contains("<p:push dir=\"u\"/>"), "{second}");

    let third = part(&bytes, "ppt/slides/slide3.xml");
    assert!(!third.contains("<p:transition"), "{third}");
    assert!(!third.contains("<p:timing"), "{third}");
}

#[test]
fn preserved_package_rebuilds_when_the_model_carries_authored_timing() {
    let mut untimed = deck(vec![slide(
        "s1",
        vec![element("e1", "text", Some("First"), Vec::new())],
    )]);
    let original = export_to_pptx(&untimed).expect("source package");
    let preserved = export_pptx_with_original(&untimed, Some(&original)).expect("preserve timing-free package");
    assert_eq!(preserved.fidelity, "preserved");
    assert_eq!(preserved.reason, None);
    assert!(preserved.in_place);
    assert_eq!(preserved.bytes, original);

    let slide = &mut untimed.slides[0];
    slide.elements[0].animations = vec![animation("fade", "on_click", 0.5, 0.0)];
    slide.transition_config = Some(fade());
    let exported = export_pptx_with_original(&untimed, Some(&original))
        .expect("rebuild package with authored timing");
    assert!(!exported.refused, "timing changes are representable in a rebuild");
    assert!(!exported.in_place, "the preserved package must not be rewritten in place");
    assert_eq!(exported.reason, Some("timing_change"));
    assert!(
        exported.fidelity.starts_with("regenerated"),
        "timing edits rebuild the package: {}",
        exported.fidelity
    );
    let xml = part(&exported.bytes, "ppt/slides/slide1.xml");
    assert!(xml.contains("<p:transition"), "{xml}");
    assert!(xml.contains("<p:fade/>"), "{xml}");
    assert!(xml.contains("<p:timing>"), "{xml}");
    assert!(xml.contains("spid=\"2\""), "{xml}");
    let info = scan_timing(&xml);
    assert_eq!(info.effect_targets.len(), 1, "one authored fade effect");
    assert_eq!(info.transitions.len(), 1, "one authored transition");
}

#[test]
fn hostile_values_and_unembeddable_elements_never_emit_invalid_timing() {
    let mut hostile = slide(
        "s1",
        vec![
            element(
                "image",
                "image",
                None,
                vec![animation("fade", "on_click", 0.5, 0.0)],
            ),
            element(
                "text",
                "text",
                Some("Safe"),
                vec![animation("fade", "on_click", f64::NAN, f64::INFINITY)],
            ),
            element(
                "unknown",
                "text",
                Some("Unknown"),
                vec![animation("spiral", "after_previous", 1.0, 0.0)],
            ),
        ],
    );
    hostile.transition_config = Some(TransitionConfig {
        transition_type: "cover".to_string(),
        duration: f64::NAN,
        direction: Some("left".to_string()),
        easing: None,
        advance_on_click: true,
        advance_after_time: Some(f64::INFINITY),
        sound: None,
    });

    let bytes = export_to_pptx(&deck(vec![hostile])).expect("export hostile timing");
    let xml = part(&bytes, "ppt/slides/slide1.xml");
    assert!(!xml.contains("NaN") && !xml.contains("inf"), "{xml}");
    assert!(xml.contains("<p:cover dir=\"l\"/>"), "{xml}");
    assert!(!xml.contains("advTm="), "{xml}");
    assert!(!xml.contains("p14:dur="), "{xml}");
    let timing = timing_subtree(&xml);
    assert!(timing.is_empty(), "invalid/unsupported timing is omitted: {timing}");
    assert!(!xml.contains("dur=\"1\""), "{xml}");
}

#[test]
fn reversed_paint_order_keeps_click_then_after_target_ids() {
    let mut first = slide(
        "s1",
        vec![
            element(
                "el-a",
                "text",
                Some("A"),
                vec![animation("fade", "on_click", 0.5, 0.0)],
            ),
            element(
                "el-b",
                "text",
                Some("B"),
                vec![animation("fade", "after_previous", 0.3, 0.2)],
            ),
        ],
    );
    first.elements.reverse();
    let bytes = export_to_pptx(&deck(vec![first])).expect("export reversed timing");
    let xml = part(&bytes, "ppt/slides/slide1.xml");
    let timing = timing_subtree(&xml);
    let a_target = timing.find("spid=\"3\"").expect("A keeps shape id 3");
    let b_target = timing.find("spid=\"2\"").expect("B keeps shape id 2");
    assert!(a_target < b_target, "click A precedes after B: {timing}");
    assert!(timing.contains("nodeType=\"clickEffect\""), "{timing}");
    assert!(timing.contains("nodeType=\"afterEffect\""), "{timing}");
    assert_eq!(timing.matches("<p:animEffect ").count(), 2, "{timing}");
    assert!(timing.contains("dur=\"500\""), "{timing}");
    assert!(timing.contains("dur=\"300\""), "{timing}");
    assert!(timing.contains("<p:cond delay=\"200\"/>"), "{timing}");
}

#[test]
fn payload_validation_refuses_invalid_effects_and_duplicate_targets() {
    let base_slide = slide(
        "s1",
        vec![
            element("el-a", "text", Some("A"), Vec::new()),
            element("el-b", "text", Some("B"), Vec::new()),
        ],
    );
    let bad = serde_json::json!([
        { "animation_type": "fade", "trigger": "on_click", "duration": 0, "delay": -2 }
    ]);
    assert_eq!(
        crate::timing_validate::parse_animations_payload(
            bad.as_array().map(|items| items.as_slice()).unwrap_or(&[]),
            &base_slide,
            "el-a"
        ).err().as_deref(),
        Some("invalid-duration")
    );
    for (entry, code) in [
        (serde_json::json!({ "animation_type": "fade", "trigger": "on_click", "duration": 0.5, "delay": -2 }), "invalid-delay"),
        (serde_json::json!({ "animation_type": "spiral", "trigger": "on_click", "duration": 0.5, "delay": 0 }), "unsupported-effect"),
        (serde_json::json!({ "animation_type": "fade", "trigger": "on_click", "duration": 0.5, "delay": 0, "target_id": "missing-id" }), "missing-target"),
    ] {
        assert_eq!(
            crate::timing_validate::parse_animations_payload(&[entry], &base_slide, "el-a")
                .err().as_deref(),
            Some(code)
        );
    }
    let valid = serde_json::json!([
        { "animation_type": "fade", "trigger": "on_click", "duration": 0.5, "delay": 0, "target_id": "el-a" },
        { "animation_type": "fade", "trigger": "after_previous", "duration": 0.3, "delay": 0.2 }
    ]);
    assert!(crate::timing_validate::parse_animations_payload(
        valid.as_array().map(|items| items.as_slice()).unwrap_or(&[]),
        &base_slide,
        "el-a"
    )
    .is_ok());
    let mut duplicate = base_slide;
    duplicate.elements[1].id = duplicate.elements[0].id.clone();
    assert_eq!(
        crate::timing_validate::validate_slide_timeline(&duplicate),
        Err("duplicate-target".to_string())
    );
}

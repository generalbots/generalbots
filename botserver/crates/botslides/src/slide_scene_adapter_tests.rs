use super::*;
use crate::pptx::{
    InheritedElement, InheritedElementKind, PartKind, ResolvedFrame, ResolvedTextStyle,
};
use crate::types::{
    Animation, ElementContent, ElementStyle, ImageCrop as ModelImageCrop, Presentation,
    PresentationTheme, ShadowStyle, Slide, SlideBackground, SlideElement, SlideSize, ThemeColors,
    ThemeFonts,
};
use botooxml::display_list::{Color, Rect};
use botooxml::scene::{SceneError, ShapeOrigin, UnsupportedKind};
use std::collections::BTreeSet;

fn theme() -> PresentationTheme {
    PresentationTheme {
        name: "Aurora".to_string(),
        colors: ThemeColors {
            primary: "#2563eb".to_string(),
            secondary: "#dc2626".to_string(),
            accent: "#2563eb".to_string(),
            background: "#ffffff".to_string(),
            text: "#101820".to_string(),
            text_light: "#fafbfd".to_string(),
        },
        fonts: ThemeFonts {
            heading: "Aptos Display".to_string(),
            body: "Aptos".to_string(),
        },
    }
}

fn inherited(
    origin: PartKind,
    name: &str,
    x: f64,
    y: f64,
    fill: &str,
    text: &str,
) -> InheritedElement {
    InheritedElement {
        origin,
        part: if origin == PartKind::Master {
            "ppt/slideMasters/slideMaster1.xml".to_string()
        } else {
            "ppt/slideLayouts/slideLayout1.xml".to_string()
        },
        id: Some(format!("id-{name}")),
        name: Some(name.to_string()),
        kind: InheritedElementKind::Shape,
        frame: ResolvedFrame {
            x,
            y,
            width: 240.0,
            height: 60.0,
            rotation: 0.0,
        },
        rotation: 0.0,
        preset: Some("rect".to_string()),
        fill: Some(fill.to_string()),
        stroke: None,
        opacity: Some(1.0),
        text: Some(text.to_string()),
        style: ResolvedTextStyle {
            font_family: Some("Aptos".to_string()),
            font_size: Some(12.0),
            bold: Some(false),
            italic: Some(false),
            color: Some("#ffffff".to_string()),
            color_approximated: false,
            align: Some("left".to_string()),
            line_height: None,
        },
        image_src: None,
        media_part: None,
    }
}

fn element(
    id: &str,
    kind: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    text: Option<&str>,
) -> SlideElement {
    SlideElement {
        id: id.to_string(),
        element_type: kind.to_string(),
        x,
        y,
        width,
        height,
        rotation: 0.0,
        content: ElementContent {
            text: text.map(str::to_string),
            ..ElementContent::default()
        },
        style: ElementStyle {
            fill: Some("#2563eb".to_string()),
            font_family: Some("Aptos Display".to_string()),
            font_size: Some(28.0),
            font_weight: Some("bold".to_string()),
            color: Some("#f8fafc".to_string()),
            ..ElementStyle::default()
        },
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    }
}

fn presentation_fixture() -> Presentation {
    let master_art = inherited(PartKind::Master, "Master logo", 40.0, 620.0, "#2563eb", "Footer");
    let layout_art = inherited(PartKind::Layout, "Layout rule", 80.0, 160.0, "#dc2626", "Rule");

    let mut title = element("title-1", "text", 100.0, 80.0, 800.0, 100.0, Some("Deck title\nSubtitle"));
    title.rotation = 15.0;
    title.z_index = 1;
    title.animations = vec![Animation {
        animation_type: "fade".to_string(),
        trigger: "click".to_string(),
        duration: 0.5,
        delay: 0.0,
        direction: None,
    }];

    let mut shape = element("shape-1", "shape", 100.0, 220.0, 400.0, 120.0, Some("Body"));
    shape.content.shape_type = Some("rounded".to_string());
    shape.z_index = 2;
    shape.style.shadow = Some(ShadowStyle {
        color: "#000000".to_string(),
        blur: 4.0,
        offset_x: 1.0,
        offset_y: 1.0,
    });

    let mut image = element("image-1", "image", 600.0, 220.0, 300.0, 180.0, None);
    image.z_index = 3;
    image.style.fill = None;
    image.content.src = Some("data:image/png;base64,AA==".to_string());
    image.content.crop = Some(ModelImageCrop {
        left: 0.1,
        top: 0.2,
        right: 0.05,
        bottom: 0.1,
    });

    let mut unsupported = element(
        "smart-1",
        "unsupported",
        600.0,
        420.0,
        300.0,
        100.0,
        Some("SmartArt diagram (preserved, read-only)"),
    );
    unsupported.z_index = 4;

    let slide_one = Slide {
        id: "slide-1".to_string(),
        layout: "title".to_string(),
        elements: vec![title, shape, image, unsupported],
        background: SlideBackground {
            color: Some("#ffffff".to_string()),
            inherited_elements: vec![master_art.clone(), layout_art.clone()],
            ..SlideBackground::default()
        },
        hidden: false,
        notes: None,
        transition: None,
        transition_config: None,
        media: None,
        diagrams: Vec::new(),
        groups: Vec::new(),
        connectors: Vec::new(),
    };

    let mut body = element("body-2", "text", 120.0, 180.0, 720.0, 240.0, Some("Second slide"));
    body.style.font_weight = Some("normal".to_string());
    body.style.font_size = Some(20.0);
    body.z_index = 1;
    let shape_two = element("shape-2", "shape", 860.0, 180.0, 240.0, 240.0, None);
    let slide_two = Slide {
        id: "slide-2".to_string(),
        layout: "content".to_string(),
        elements: vec![body, shape_two],
        background: SlideBackground {
            color: Some("#ffffff".to_string()),
            inherited_elements: vec![master_art, layout_art],
            ..SlideBackground::default()
        },
        hidden: false,
        notes: None,
        transition: None,
        transition_config: None,
        media: None,
        diagrams: Vec::new(),
        groups: Vec::new(),
        connectors: Vec::new(),
    };

    Presentation {
        id: "deck-1".to_string(),
        name: "Fixture deck".to_string(),
        owner_id: "owner".to_string(),
        slides: vec![slide_one, slide_two],
        theme: theme(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        slide_size: Some(SlideSize::new(1280.0, 720.0)),
        source_bucket: None,
        source_path: None,
        classification: None,
        sections: Vec::new(),
    }
}

#[test]
fn composes_multi_slide_geometry_and_serializable_scene() {
    let deck = presentation_fixture();
    let options = SlideSceneOptions::default();
    let scenes = compose_presentation_scenes(&deck, &options).expect("compose");
    assert_eq!(scenes.slides.len(), 2);
    assert_eq!(scenes.width_css_px, 1280.0);
    assert_eq!(scenes.height_css_px, 720.0);
    assert_eq!(scenes.theme_font_family, "Aptos");

    let first = &scenes.slides[0].scene;
    assert_eq!(first.validate(), Ok(()));
    assert_eq!(first.slide_name, "Slide 1");
    assert!(first.static_frame_only);
    assert!(!first.animation_playback_validated);
    let master = first
        .shapes
        .iter()
        .find(|shape| shape.name == "Master logo")
        .expect("master art");
    assert_eq!(master.origin, ShapeOrigin::Master);
    assert_eq!(master.fill, Some(Color { r: 0x25, g: 0x63, b: 0xeb, a: 255 }));
    let layout = first
        .shapes
        .iter()
        .find(|shape| shape.name == "Layout rule")
        .expect("layout art");
    assert_eq!(layout.origin, ShapeOrigin::Layout);

    let title = first
        .shapes
        .iter()
        .find(|shape| shape.name == "Deck title")
        .expect("title");
    assert_eq!(title.origin, ShapeOrigin::Slide);
    assert_eq!(title.rotation_deg, 15.0);
    assert_eq!(title.authored_bounds_css_px, Rect::new(100.0, 80.0, 800.0, 100.0));
    let text = title.text_box.as_ref().expect("title text");
    assert_eq!(text.paragraphs, vec!["Deck title".to_string(), "Subtitle".to_string()]);
    assert_eq!(text.format.font_family.as_deref(), Some("Aptos Display"));
    assert_eq!(text.format.font_size_css_px, Some(28.0));
    assert!(text.format.bold);
    assert_eq!(text.format.color, Some(Color { r: 0xf8, g: 0xfa, b: 0xfc, a: 255 }));
    let cropped = first
        .shapes
        .iter()
        .find(|shape| shape.crop.is_some())
        .expect("cropped image");
    let crop = cropped.crop.expect("crop");
    assert!((crop.left - 0.1).abs() < 1.0e-9 && (crop.bottom - 0.1).abs() < 1.0e-9);

    let hit = first.hit_target(title.uid).expect("title hit target");
    assert_eq!(hit.expanded_css_px, 4.0);
    assert_eq!(hit.hit_bounds_css_px, Rect::new(96.0, 76.0, 808.0, 108.0));

    let second = &scenes.slides[1].scene;
    assert_eq!(second.slide_name, "Slide 2");
    assert_eq!(second.validate(), Ok(()));
    assert!(second
        .shapes
        .iter()
        .any(|shape| shape.text_box.as_ref().is_some_and(|box_| box_.paragraphs == vec!["Second slide"])));

    let again = compose_presentation_scenes(&deck, &options).expect("again");
    let first_uids: Vec<u32> = first.shapes.iter().map(|shape| shape.uid).collect();
    let second_uids: Vec<u32> = again.slides[0].scene.shapes.iter().map(|shape| shape.uid).collect();
    assert_eq!(first_uids, second_uids);
    assert_eq!(first_uids.iter().collect::<BTreeSet<_>>().len(), first_uids.len());

    let geometry = scenes.geometry();
    assert_eq!(geometry.slide_count, 2);
    let json = serde_json::to_value(&geometry).expect("serialize geometry");
    assert_eq!(json["width_css_px"], serde_json::json!(1280.0));
    assert_eq!(json["slides"].as_array().map(Vec::len), Some(2));
    let shapes = json["slides"][0]["shapes"].as_array().expect("json shapes");
    assert!(shapes.iter().any(|shape| shape["name"] == "Deck title"
        && shape["origin"] == "slide"
        && shape["text"]["paragraphs"][0] == "Deck title"));
    assert!(shapes.iter().any(|shape| shape["origin"] == "master"));
    assert!(shapes.iter().any(|shape| shape["origin"] == "layout"));
    assert!(json["slides"][0]["hit_targets"]
        .as_array()
        .is_some_and(|hits| hits.iter().any(|hit| hit["expanded_css_px"] == serde_json::json!(4.0))));
    assert_eq!(json["slides"][0]["static_frame_only"], serde_json::json!(true));
    assert_eq!(json["slides"][0]["animation_playback_validated"], serde_json::json!(false));
}

#[test]
fn flags_unsupported_features_and_refuses_static_animation_playback() {
    let scenes = compose_presentation_scenes(&presentation_fixture(), &SlideSceneOptions::default())
        .expect("compose");
    let first = &scenes.slides[0].scene;
    for kind in [
        UnsupportedKind::Animation,
        UnsupportedKind::Effect,
        UnsupportedKind::EmbeddedMedia,
        UnsupportedKind::SmartArt,
    ] {
        assert!(
            first.diagnostics.iter().any(|diagnostic| diagnostic.kind == kind && diagnostic.preserved),
            "missing preserved diagnostic for {:?}",
            kind
        );
    }
    assert!(first.static_frame_only);
    assert_eq!(
        first.validate_animation_playback(true),
        Err(SceneError::StaticFrameCannotValidateAnimation)
    );
    assert_eq!(
        scenes.validate_animation_playback(true),
        Err(SceneError::StaticFrameCannotValidateAnimation)
    );
    assert_eq!(
        scenes.validate_animation_playback(false),
        Err(SceneError::StaticFrameCannotValidateAnimation)
    );
    let json = serde_json::to_value(&scenes.geometry()).expect("serialize geometry");
    let diagnostics = json["slides"][0]["diagnostics"].as_array().expect("diagnostics");
    assert!(diagnostics
        .iter()
        .any(|entry| entry["kind"] == "animation" && entry["preserved"] == serde_json::json!(true)));
}

#[test]
fn invalid_scene_options_and_slide_sizes_are_refused() {
    let deck = presentation_fixture();
    let mut options = SlideSceneOptions::default();
    options.hit_expansion_css_px = -1.0;
    assert_eq!(
        compose_presentation_scenes(&deck, &options),
        Err(SlideSceneAdapterError::Scene(SceneError::NonFinite("hit expansion")))
    );
    let mut bad = deck;
    bad.slide_size = Some(SlideSize::new(0.0, 720.0));
    assert_eq!(
        compose_presentation_scenes(&bad, &SlideSceneOptions::default()),
        Err(SlideSceneAdapterError::Scene(SceneError::InvalidSlideSize))
    );
}

use super::*;
use crate::display_list::Point;

fn text_box(text: &str, format: TextFormat) -> TextBox {
    TextBox {
        paragraphs: vec![text.to_string()],
        format,
    }
}

fn master_fixture() -> MasterSlide {
    let mut title = ShapeRecord::new(2, "Title Placeholder", Rect::new(100.0, 80.0, 800.0, 100.0));
    title.placeholder = Some(PlaceholderRef {
        kind: "title".to_string(),
        idx: Some(0),
    });
    title.text_box = Some(text_box(
        "Master Title",
        TextFormat {
            font_family: Some("Aptos Display".to_string()),
            font_size_css_px: Some(44.0),
            ..TextFormat::default()
        },
    ));
    title.unsupported.push(UnsupportedFeature::preserved(UnsupportedKind::Effect, "master-shadow"));
    MasterSlide {
        name: "Office Theme".to_string(),
        theme_font_family: "Aptos".to_string(),
        shapes: vec![title],
        unsupported: vec![UnsupportedFeature::preserved(UnsupportedKind::EmbeddedMedia, "master-video")],
    }
}

fn layout_fixture() -> LayoutSlide {
    let mut title = ShapeRecord::new(3, "Title Placeholder", Rect::new(100.0, 80.0, 800.0, 100.0));
    title.placeholder = Some(PlaceholderRef {
        kind: "TITLE".to_string(),
        idx: Some(0),
    });
    title.text_box = Some(text_box(
        "Layout Title",
        TextFormat {
            font_size_css_px: Some(32.0),
            ..TextFormat::default()
        },
    ));
    LayoutSlide {
        name: "Title Slide".to_string(),
        shapes: vec![title],
        unsupported: Vec::new(),
    }
}

fn slide_fixture() -> Slide {
    let mut title = ShapeRecord::new(4, "Title Placeholder", Rect::new(120.0, 90.0, 800.0, 100.0));
    title.placeholder = Some(PlaceholderRef {
        kind: "title".to_string(),
        idx: Some(0),
    });
    title.rotation_deg = 30.0;
    title.text_box = Some(text_box("Moved Title", TextFormat::default()));
    title.unsupported.push(UnsupportedFeature::preserved(UnsupportedKind::Animation, "slide-fade"));
    let mut shape = ShapeRecord::new(10, "Body Shape", Rect::new(60.0, 220.0, 400.0, 120.0));
    shape.text_box = Some(text_box("Body", TextFormat::default()));
    shape.unsupported.push(UnsupportedFeature::preserved(UnsupportedKind::SmartArt, "diagram"));
    Slide {
        name: "Slide 1".to_string(),
        shapes: vec![title, shape],
        unsupported: Vec::new(),
    }
}

#[test]
fn fixed_theme_and_dimensions_match_approved_scene() {
    let scene = compose_slide(
        1280.0,
        720.0,
        &master_fixture(),
        &layout_fixture(),
        &slide_fixture(),
        4.0,
    );
    assert!(scene.is_ok());
    if let Ok(scene) = scene {
        assert_eq!(scene.validate(), Ok(()));
        assert_eq!(scene.width_css_px, 1280.0);
        assert_eq!(scene.height_css_px, 720.0);
        assert_eq!(scene.theme_font_family, "Aptos");
        assert_eq!(scene.slide_name, "Slide 1");
    }
}

#[test]
fn moved_shape_retains_rotation_and_placeholder_keeps_master_font() {
    let scene = match compose_slide(
        1280.0,
        720.0,
        &master_fixture(),
        &layout_fixture(),
        &slide_fixture(),
        4.0,
    ) {
        Ok(scene) => scene,
        Err(_) => return,
    };
    let title = scene.shape(2);
    assert!(title.is_some());
    if let Some(title) = title {
        assert_eq!(title.authored_bounds_css_px, Rect::new(120.0, 90.0, 800.0, 100.0));
        assert_eq!(title.rotation_deg, 30.0);
        assert_eq!(title.origin, ShapeOrigin::Slide);
        assert_eq!(title.uid, 2);
        let text_box = title.text_box.as_ref();
        assert!(text_box.is_some());
        if let Some(text_box) = text_box {
            assert_eq!(text_box.paragraphs, vec!["Moved Title".to_string()]);
            assert_eq!(text_box.format.font_family.as_deref(), Some("Aptos Display"));
            assert_eq!(text_box.format.font_size_css_px, Some(32.0));
        }
        let center = title.transform.apply(Point {
            x_css_px: title.authored_bounds_css_px.width_css_px / 2.0,
            y_css_px: title.authored_bounds_css_px.height_css_px / 2.0,
        });
        assert!((center.x_css_px - 520.0).abs() < 1.0e-9);
        assert!((center.y_css_px - 140.0).abs() < 1.0e-9);
    }
    let body = scene.shape(10);
    assert!(body.is_some());
    if let Some(body) = body {
        assert_eq!(body.text_box.as_ref().map(|t| t.format.font_family.as_deref()), Some(Some("Aptos")));
    }
}

#[test]
fn stacking_order_is_composed_and_stable() {
    let mut slide = slide_fixture();
    let mut back = ShapeRecord::new(20, "Back", Rect::new(0.0, 0.0, 50.0, 50.0));
    back.z_index = -1;
    slide.shapes.push(back);
    let scene = match compose_slide(
        1280.0,
        720.0,
        &master_fixture(),
        &layout_fixture(),
        &slide,
        4.0,
    ) {
        Ok(scene) => scene,
        Err(_) => return,
    };
    let order: Vec<u32> = scene.shapes.iter().map(|shape| shape.uid).collect();
    assert_eq!(order.first(), Some(&20));
    assert!(order.contains(&2));
    assert!(order.contains(&10));
    let mut previous = 0usize;
    for shape in &scene.shapes {
        assert_eq!(shape.stacking_order, previous);
        previous += 1;
    }
}

#[test]
fn authored_bounds_are_separate_from_expanded_hit_targets() {
    let scene = match compose_slide(
        1280.0,
        720.0,
        &master_fixture(),
        &layout_fixture(),
        &slide_fixture(),
        4.0,
    ) {
        Ok(scene) => scene,
        Err(_) => return,
    };
    let shape = scene.shape(2);
    let hit = scene.hit_target(2);
    assert!(shape.is_some() && hit.is_some());
    if let (Some(shape), Some(hit)) = (shape, hit) {
        assert_eq!(hit.authored_bounds_css_px, shape.authored_bounds_css_px);
        assert_eq!(hit.hit_bounds_css_px, Rect::new(116.0, 86.0, 808.0, 108.0));
        assert_eq!(hit.expanded_css_px, 4.0);
    }
    let mut diverged = scene.clone();
    if let Some(first) = diverged.hit_targets.first_mut() {
        first.authored_bounds_css_px = Rect::new(0.0, 0.0, 1.0, 1.0);
    }
    assert!(diverged.validate().is_err());
}

#[test]
fn unsupported_features_stay_preserved_and_flagged() {
    let scene = match compose_slide(
        1280.0,
        720.0,
        &master_fixture(),
        &layout_fixture(),
        &slide_fixture(),
        4.0,
    ) {
        Ok(scene) => scene,
        Err(_) => return,
    };
    for kind in [
        UnsupportedKind::SmartArt,
        UnsupportedKind::Effect,
        UnsupportedKind::EmbeddedMedia,
        UnsupportedKind::Animation,
    ] {
        assert!(scene
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == kind && diagnostic.preserved));
    }
    let mut broken = scene.clone();
    broken.diagnostics.push(UnsupportedFeature {
        kind: UnsupportedKind::Unknown,
        source: "broken".to_string(),
        preserved: false,
    });
    assert!(matches!(broken.validate(), Err(SceneError::UnsupportedNotPreserved(_))));
}

#[test]
fn static_frame_never_counts_as_validated_animation_playback() {
    let scene = match compose_slide(
        1280.0,
        720.0,
        &master_fixture(),
        &layout_fixture(),
        &slide_fixture(),
        4.0,
    ) {
        Ok(scene) => scene,
        Err(_) => return,
    };
    assert!(scene.static_frame_only);
    assert!(!scene.animation_playback_validated);
    assert_eq!(
        scene.validate_animation_playback(true),
        Err(SceneError::StaticFrameCannotValidateAnimation)
    );
    assert_eq!(
        scene.validate_animation_playback(false),
        Err(SceneError::StaticFrameCannotValidateAnimation)
    );
    let mut claimed = scene;
    claimed.animation_playback_validated = true;
    assert_eq!(claimed.validate(), Err(SceneError::StaticFrameCannotValidateAnimation));
}

#[test]
fn placeholder_master_layout_slide_precedence_keeps_crop_fill_and_style_overrides() {
    let mut master = master_fixture();
    let mut master_picture =
        ShapeRecord::new(30, "Master Picture", Rect::new(10.0, 10.0, 100.0, 80.0));
    master_picture.placeholder = Some(PlaceholderRef {
        kind: "picture".to_string(),
        idx: Some(0),
    });
    master_picture.rotation_deg = 10.0;
    master_picture.fill = Some(Color { r: 1, g: 2, b: 3, a: 255 });
    master_picture.crop = Some(ImageCrop {
        left: 0.1,
        top: 0.1,
        right: 0.1,
        bottom: 0.1,
    });
    master_picture.text_box = Some(text_box(
        "Master Picture",
        TextFormat {
            font_family: Some("Aptos Display".to_string()),
            font_size_css_px: Some(18.0),
            ..TextFormat::default()
        },
    ));
    master.shapes.push(master_picture);

    let mut layout = layout_fixture();
    let mut layout_picture =
        ShapeRecord::new(30, "Layout Picture", Rect::new(20.0, 20.0, 120.0, 90.0));
    layout_picture.placeholder = Some(PlaceholderRef {
        kind: "PICTURE".to_string(),
        idx: Some(0),
    });
    layout_picture.fill = Some(Color { r: 4, g: 5, b: 6, a: 255 });
    layout_picture.crop = Some(ImageCrop {
        left: 0.25,
        top: 0.05,
        right: 0.25,
        bottom: 0.05,
    });
    layout_picture.text_box = Some(text_box(
        "Layout Picture",
        TextFormat {
            font_size_css_px: Some(20.0),
            ..TextFormat::default()
        },
    ));
    layout.shapes.push(layout_picture);

    let mut slide = slide_fixture();
    let mut slide_picture =
        ShapeRecord::new(30, "Slide Picture", Rect::new(30.0, 40.0, 140.0, 100.0));
    slide_picture.placeholder = Some(PlaceholderRef {
        kind: "picture".to_string(),
        idx: Some(0),
    });
    slide_picture.rotation_deg = 15.0;
    slide_picture.text_box = Some(text_box(
        "Slide Picture",
        TextFormat {
            font_size_css_px: Some(22.0),
            ..TextFormat::default()
        },
    ));
    slide.shapes.push(slide_picture);

    let scene = match compose_slide(1280.0, 720.0, &master, &layout, &slide, 4.0) {
        Ok(scene) => scene,
        Err(error) => panic!("scene composition failed: {error}"),
    };
    let picture = scene.shape(30).expect("overlaid placeholder keeps master UID");
    assert_eq!(picture.origin, ShapeOrigin::Slide);
    assert_eq!(picture.authored_bounds_css_px, Rect::new(30.0, 40.0, 140.0, 100.0));
    assert_eq!(picture.rotation_deg, 15.0);
    assert_eq!(picture.fill, Some(Color { r: 4, g: 5, b: 6, a: 255 }));
    assert_eq!(
        picture.crop,
        Some(ImageCrop {
            left: 0.25,
            top: 0.05,
            right: 0.25,
            bottom: 0.05,
        }),
        "slide override without crop inherits the layout crop"
    );
    let text = picture.text_box.as_ref().expect("picture text box");
    assert_eq!(text.paragraphs, vec!["Slide Picture".to_string()]);
    assert_eq!(text.format.font_size_css_px, Some(22.0));
    assert_eq!(text.format.font_family.as_deref(), Some("Aptos Display"));
    assert_eq!(scene.shapes.iter().filter(|shape| shape.uid == 30).count(), 1);
}

#[test]
fn invalid_slide_size_and_duplicate_uid_are_refused() {
    let result = compose_slide(
        0.0,
        720.0,
        &master_fixture(),
        &layout_fixture(),
        &slide_fixture(),
        4.0,
    );
    assert_eq!(result, Err(SceneError::InvalidSlideSize));
    let mut slide = slide_fixture();
    slide.shapes.push(ShapeRecord::new(10, "Duplicate", Rect::new(0.0, 0.0, 10.0, 10.0)));
    let result = compose_slide(
        1280.0,
        720.0,
        &master_fixture(),
        &layout_fixture(),
        &slide,
        4.0,
    );
    assert_eq!(result, Err(SceneError::DuplicateUid(10)));
}

use crate::display_list::*;

fn simple_list() -> DisplayList {
    let mut list = DisplayList::empty();
    list.pages.push(Page {
        id: PageId(1),
        bounds_css_px: Rect::new(0.0, 0.0, 800.0, 600.0),
        scale: Some(ScaleMetadata::unity()),
    });
    list.transforms.push(TransformRecord {
        id: 100,
        transform: Transform::translate(10.0, 20.0),
    });
    list.clips.push(Clip {
        id: 101,
        rect_css_px: Rect::new(0.0, 0.0, 400.0, 300.0),
        radius_css_px: 0.0,
    });
    list.text_runs.push(TextRun {
        id: 1,
        text: "Hello".to_string(),
        font_family: "Helvetica".to_string(),
        font_size_css_px: 12.0,
        direction: TextDirection::Ltr,
        glyphs: vec![Glyph {
            glyph_index: 1,
            cluster_byte_offset: 0,
            advance_css_px: 7.0,
            x_offset_css_px: 0.0,
            y_offset_css_px: 0.0,
        }],
        bounds_css_px: Rect::new(0.0, 0.0, 50.0, 14.0),
        baseline_css_px: 11.0,
        transform_id: Some(100),
        clip_id: Some(101),
    });
    list.images.push(Image {
        id: 2,
        bounds_css_px: Rect::new(60.0, 0.0, 80.0, 40.0),
        image_id: "img-1".to_string(),
        crop: Some(ImageCrop {
            left: 0.1,
            top: 0.1,
            right: 0.1,
            bottom: 0.1,
        }),
        alt: "diagram".to_string(),
        transform_id: None,
        clip_id: None,
    });
    list.paths.push(Path {
        id: 3,
        commands: vec![
            PathCommand::MoveTo(Point { x_css_px: 0.0, y_css_px: 0.0 }),
            PathCommand::LineTo(Point { x_css_px: 5.0, y_css_px: 5.0 }),
            PathCommand::Close,
        ],
        fill: Some(Color { r: 1, g: 2, b: 3, a: 255 }),
        stroke: Some(Stroke {
            color: Color { r: 0, g: 0, b: 0, a: 255 },
            width_css_px: 1.0,
        }),
        bounds_css_px: Rect::new(0.0, 0.0, 5.0, 5.0),
        transform_id: None,
        clip_id: None,
    });
    list.viewports.push(Viewport {
        page: PageId(1),
        origin_css_px: Point { x_css_px: 0.0, y_css_px: 0.0 },
        size_css_px: Size { width_css_px: 800.0, height_css_px: 600.0 },
        zoom: 1.0,
        scale: Some(ScaleMetadata::unity()),
    });
    list.hit_rects.push(HitRect {
        node: 1,
        authored_bounds_css_px: Rect::new(0.0, 0.0, 50.0, 14.0),
        hit_bounds_css_px: Rect::new(-4.0, -4.0, 58.0, 22.0),
        expanded_css_px: 4.0,
    });
    list.accessibility.push(Accessibility {
        node: 1,
        role: "paragraph".to_string(),
        label: "Hello".to_string(),
        description: None,
        hidden: false,
    });
    list
}

#[test]
fn valid_display_list_passes_and_has_version() {
    let list = simple_list();
    assert_eq!(list.version, DISPLAY_LIST_VERSION);
    assert_eq!(list.validate(), Ok(()));
}

#[test]
fn output_is_separate_from_source_revision() {
    let output = RenderOutput {
        display_list: simple_list(),
        source_revision: 7,
        approximations: Vec::new(),
    };
    assert_eq!(output.validate(), Ok(()));
    assert_eq!(output.source_revision, 7);
}

#[test]
fn rejects_wrong_version_and_missing_scale() {
    let mut list = simple_list();
    list.version = 99;
    assert_eq!(list.validate(), Err(DisplayListError::UnsupportedVersion(99)));

    let mut list = simple_list();
    list.pages[0].scale = None;
    assert_eq!(list.validate(), Err(DisplayListError::MissingScale("page")));

    let mut list = simple_list();
    list.viewports[0].scale = None;
    assert_eq!(list.validate(), Err(DisplayListError::MissingScale("viewport")));
}

#[test]
fn rejects_nan_and_overflow() {
    let mut list = simple_list();
    list.text_runs[0].font_size_css_px = f64::NAN;
    assert_eq!(list.validate(), Err(DisplayListError::NonFinite("font size")));

    let mut list = simple_list();
    list.pages[0].bounds_css_px.width_css_px = 1.0e12;
    assert_eq!(list.validate(), Err(DisplayListError::Overflow("page bounds")));

    let mut list = simple_list();
    list.transforms[0].transform.e_css_px = f64::INFINITY;
    assert_eq!(list.validate(), Err(DisplayListError::NonFinite("transform e")));
}

#[test]
fn rejects_broken_references_and_invalid_glyph_clusters() {
    let mut list = simple_list();
    list.text_runs[0].transform_id = Some(999);
    assert_eq!(list.validate(), Err(DisplayListError::UnknownReference("transform", 999)));

    let mut list = simple_list();
    list.text_runs[0].glyphs[0].cluster_byte_offset = 99;
    assert_eq!(list.validate(), Err(DisplayListError::InvalidGlyphCluster(99)));

    let mut list = simple_list();
    list.viewports[0].page = PageId(42);
    assert_eq!(list.validate(), Err(DisplayListError::UnknownPage(42)));
}

#[test]
fn hit_target_expansion_never_mutates_authored_bounds() {
    let list = simple_list();
    let authored = list.node_authored_bounds(1);
    assert_eq!(authored, Some(Rect::new(0.0, 0.0, 50.0, 14.0)));
    let hit = HitRect::expand(1, Rect::new(0.0, 0.0, 50.0, 14.0), 10.0);
    assert!(hit.is_ok());
    if let Ok(hit) = hit {
        assert_eq!(hit.authored_bounds_css_px, Rect::new(0.0, 0.0, 50.0, 14.0));
        assert_eq!(hit.hit_bounds_css_px, Rect::new(-10.0, -10.0, 70.0, 34.0));
    }
    assert_eq!(list.node_authored_bounds(1), authored);

    let mut diverged = simple_list();
    diverged.hit_rects[0].authored_bounds_css_px = Rect::new(1.0, 0.0, 50.0, 14.0);
    assert_eq!(
        diverged.validate(),
        Err(DisplayListError::HitsAuthoredBoundsDiverged(1))
    );
}

#[test]
fn rejects_invalid_image_crop_and_path_geometry() {
    let mut list = simple_list();
    list.images[0].crop = Some(ImageCrop {
        left: 0.8,
        top: 0.0,
        right: 0.3,
        bottom: 0.0,
    });
    assert_eq!(list.validate(), Err(DisplayListError::InvalidImageCrop));

    let mut list = simple_list();
    list.paths[0].commands = vec![PathCommand::MoveTo(Point {
        x_css_px: f64::NAN,
        y_css_px: 0.0,
    })];
    assert_eq!(list.validate(), Err(DisplayListError::NonFinite("path point x")));
}

#[test]
fn transform_composition_preserves_rotation_and_translation() {
    let rotate = Transform::rotate_radians(std::f64::consts::FRAC_PI_2);
    let moved = rotate.then(Transform::translate(10.0, 20.0));
    let rotated = moved.apply(Point { x_css_px: 1.0, y_css_px: 0.0 });
    assert!((rotated.x_css_px - 10.0).abs() < 1.0e-9);
    assert!((rotated.y_css_px - 21.0).abs() < 1.0e-9);
}

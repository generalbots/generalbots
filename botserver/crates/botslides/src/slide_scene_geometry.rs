//! Serializable geometry conversion for composed slide scenes.

use botooxml::display_list::{Color, Rect};
use botooxml::scene::{
    SceneShape, ShapeOrigin, SlideScene, TextBox, UnsupportedFeature,
};
use botooxml::text::TextDirection;

use super::{
    PresentationSceneGeometry, PresentationScenes, SceneColor, SceneCrop, SceneDiagnostic,
    SceneHitGeometry, ScenePlaceholder, SceneRect, SceneShapeGeometry, SceneTextBox,
    SceneTransform, SlideSceneGeometry,
};

pub(super) fn presentation_geometry(scenes: &PresentationScenes) -> PresentationSceneGeometry {
    PresentationSceneGeometry {
        slide_count: scenes.slides.len(),
        width_css_px: scenes.width_css_px,
        height_css_px: scenes.height_css_px,
        theme_font_family: scenes.theme_font_family.clone(),
        slides: scenes
            .slides
            .iter()
            .map(|entry| slide_geometry(entry.slide_index, &entry.scene))
            .collect(),
    }
}

fn slide_geometry(index: usize, scene: &SlideScene) -> SlideSceneGeometry {
    SlideSceneGeometry {
        slide_index: index,
        slide_name: scene.slide_name.clone(),
        width_css_px: scene.width_css_px,
        height_css_px: scene.height_css_px,
        theme_font_family: scene.theme_font_family.clone(),
        shapes: scene.shapes.iter().map(shape_geometry).collect(),
        hit_targets: scene
            .hit_targets
            .iter()
            .map(|hit| SceneHitGeometry {
                uid: hit.uid,
                authored_bounds_css_px: rect_dto(hit.authored_bounds_css_px),
                hit_bounds_css_px: rect_dto(hit.hit_bounds_css_px),
                expanded_css_px: hit.expanded_css_px,
            })
            .collect(),
        diagnostics: scene
            .diagnostics
            .iter()
            .map(diagnostic_dto)
            .collect(),
        static_frame_only: scene.static_frame_only,
        animation_playback_validated: scene.animation_playback_validated,
    }
}

fn shape_geometry(shape: &SceneShape) -> SceneShapeGeometry {
    SceneShapeGeometry {
        uid: shape.uid,
        name: shape.name.clone(),
        origin: match shape.origin {
            ShapeOrigin::Master => "master",
            ShapeOrigin::Layout => "layout",
            ShapeOrigin::Slide => "slide",
        }
        .to_string(),
        placeholder: shape.placeholder.as_ref().map(|placeholder| ScenePlaceholder {
            kind: placeholder.kind.clone(),
            idx: placeholder.idx,
        }),
        authored_bounds_css_px: rect_dto(shape.authored_bounds_css_px),
        transform: SceneTransform {
            a: shape.transform.a,
            b: shape.transform.b,
            c: shape.transform.c,
            d: shape.transform.d,
            e_css_px: shape.transform.e_css_px,
            f_css_px: shape.transform.f_css_px,
        },
        rotation_deg: shape.rotation_deg,
        z_index: shape.z_index,
        stacking_order: shape.stacking_order,
        fill: shape.fill.map(color_dto),
        crop: shape.crop.map(|crop| SceneCrop {
            left: crop.left,
            top: crop.top,
            right: crop.right,
            bottom: crop.bottom,
        }),
        text: shape.text_box.as_ref().map(text_box_dto),
        unsupported: shape
            .unsupported
            .iter()
            .map(diagnostic_dto)
            .collect(),
    }
}

fn text_box_dto(text_box: &TextBox) -> SceneTextBox {
    SceneTextBox {
        paragraphs: text_box.paragraphs.clone(),
        font_family: text_box.format.font_family.clone(),
        font_size_css_px: text_box.format.font_size_css_px,
        bold: text_box.format.bold,
        italic: text_box.format.italic,
        color: text_box.format.color.map(color_dto),
        direction: text_box.format.direction.map(|direction| {
            match direction {
                TextDirection::Ltr => "ltr",
                TextDirection::Rtl => "rtl",
            }
            .to_string()
        }),
    }
}

fn diagnostic_dto(feature: &UnsupportedFeature) -> SceneDiagnostic {
    SceneDiagnostic {
        kind: feature.kind.name().to_string(),
        source: feature.source.clone(),
        preserved: feature.preserved,
    }
}

fn rect_dto(rect: Rect) -> SceneRect {
    SceneRect {
        x_css_px: rect.x_css_px,
        y_css_px: rect.y_css_px,
        width_css_px: rect.width_css_px,
        height_css_px: rect.height_css_px,
    }
}

fn color_dto(color: Color) -> SceneColor {
    SceneColor {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    }
}

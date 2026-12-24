//! Bridges the botslides model into the pure `botooxml` slide scene composer.
//!
//! The adapter maps theme fonts/colours, inherited layout/master artwork,
//! placeholder metadata, slide text/geometry, crops and fills into portable
//! scene records. Unsupported animations, effects, embedded media and diagram
//! objects stay in the scene as preserved diagnostics; a static scene always
//! refuses animation playback validation. The serializable geometry DTO is an
//! additive module API, so existing editor/export JSON remains unchanged.

use std::collections::BTreeSet;
use std::io::{Cursor, Read};

use botooxml::scene::{
    compose_slide, LayoutSlide as SceneLayout, MasterSlide as SceneMaster, SceneError,
    Slide as SceneSlide, SlideScene, UnsupportedFeature, UnsupportedKind,
};
use zip::ZipArchive;

use crate::pptx::{load_pptx, MasterChain, PartKind, ResolvedPlaceholder};
use crate::types::{Presentation, Slide, SlideSize};

#[path = "slide_scene_spec.rs"]
mod spec;
pub use spec::*;

#[path = "slide_scene_convert.rs"]
mod convert;
use convert::{
    inherited_key, inherited_record, placeholder_ref, slide_element_key, slide_element_record,
};

#[path = "slide_scene_geometry.rs"]
mod geometry;
#[derive(Debug, Clone, PartialEq)]
pub struct PresentationScenes {
    pub width_css_px: f64,
    pub height_css_px: f64,
    pub theme_font_family: String,
    pub slides: Vec<ComposedSlideScene>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComposedSlideScene {
    pub slide_index: usize,
    pub slide_id: String,
    pub scene: SlideScene,
}

impl PresentationScenes {
    /// Serializable geometry, authored bounds, transforms, hit targets and
    /// preserved diagnostics for every slide in presentation order.
    pub fn geometry(&self) -> PresentationSceneGeometry {
        geometry::presentation_geometry(self)
    }

    /// Delegates to every composed static scene; no static scene validates
    /// animation playback, with or without claimed evidence.
    pub fn validate_animation_playback(&self, playback_evidence: bool) -> Result<(), SceneError> {
        for entry in &self.slides {
            entry.scene.validate_animation_playback(playback_evidence)?;
        }
        Ok(())
    }
}

struct PackageSlideInfo {
    placeholders: Vec<ResolvedPlaceholder>,
    unsupported: Vec<UnsupportedFeature>,
}

/// Composes every slide of an in-memory presentation model.
pub fn compose_presentation_scenes(
    presentation: &Presentation,
    options: &SlideSceneOptions,
) -> Result<PresentationScenes, SlideSceneAdapterError> {
    compose_with_slide_info(presentation, &[], options)
}

/// Composes every slide of a `.pptx` package using the existing importer and
/// master/layout/theme resolution plus a bounded slide XML scan for placeholder
/// metadata and static timing/transition declarations.
pub fn compose_presentation_scenes_from_pptx(
    bytes: &[u8],
    options: &SlideSceneOptions,
) -> Result<PresentationScenes, SlideSceneAdapterError> {
    let presentation = load_pptx(bytes).map_err(SlideSceneAdapterError::Package)?;
    let info = package_slide_info(bytes).map_err(SlideSceneAdapterError::Package)?;
    let aligned = if info.len() == presentation.slides.len() {
        info.as_slice()
    } else {
        &[]
    };
    compose_with_slide_info(&presentation, aligned, options)
}

fn compose_with_slide_info(
    presentation: &Presentation,
    slide_info: &[PackageSlideInfo],
    options: &SlideSceneOptions,
) -> Result<PresentationScenes, SlideSceneAdapterError> {
    let theme_font_family = theme_font_family(presentation);
    let slide_size = presentation.slide_size.unwrap_or_else(|| {
        SlideSize::new(options.default_width_css_px, options.default_height_css_px)
    });
    let mut slides = Vec::with_capacity(presentation.slides.len());
    for (index, slide) in presentation.slides.iter().enumerate() {
        let info = slide_info.get(index);
        let scene = compose_one_slide(
            index,
            slide,
            info,
            presentation.theme.name.as_str(),
            &theme_font_family,
            slide_size,
            options,
        )?;
        slides.push(ComposedSlideScene {
            slide_index: index,
            slide_id: slide.id.clone(),
            scene,
        });
    }
    Ok(PresentationScenes {
        width_css_px: slide_size.width,
        height_css_px: slide_size.height,
        theme_font_family,
        slides,
    })
}

fn compose_one_slide(
    index: usize,
    slide: &Slide,
    info: Option<&PackageSlideInfo>,
    theme_name: &str,
    theme_font_family: &str,
    slide_size: SlideSize,
    options: &SlideSceneOptions,
) -> Result<SlideScene, SlideSceneAdapterError> {
    let mut uids = UidAllocator::default();
    let mut master_shapes = Vec::new();
    let mut layout_shapes = Vec::new();
    for (position, inherited) in slide.background.inherited_elements.iter().enumerate() {
        if !matches!(inherited.origin, PartKind::Master | PartKind::Layout) {
            continue;
        }
        let uid = uids.assign(&inherited_key(inherited, position));
        let record = inherited_record(inherited, uid);
        if inherited.origin == PartKind::Master {
            master_shapes.push(record);
        } else {
            layout_shapes.push(record);
        }
    }

    let placeholders = info.map(|value| value.placeholders.as_slice()).unwrap_or(&[]);
    let mut shape_cursor = 0usize;
    let mut slide_shapes = Vec::with_capacity(slide.elements.len());
    for (position, element) in slide.elements.iter().enumerate() {
        let placeholder = if matches!(element.element_type.as_str(), "text" | "shape") {
            let found = placeholders
                .iter()
                .find(|placeholder| placeholder.shape_index == shape_cursor)
                .map(placeholder_ref);
            shape_cursor += 1;
            found
        } else {
            None
        };
        let uid = uids.assign(&slide_element_key(slide, element, position));
        slide_shapes.push(slide_element_record(element, uid, placeholder));
    }

    let mut slide_unsupported = info
        .map(|value| value.unsupported.clone())
        .unwrap_or_default();
    if let Some(transition) = &slide.transition {
        slide_unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::Animation,
            &format!("transition:{}", transition.transition_type),
        ));
    }
    if slide.transition_config.is_some() {
        slide_unsupported.push(UnsupportedFeature::preserved(
            UnsupportedKind::Animation,
            "transition-config",
        ));
        if slide
            .transition_config
            .as_ref()
            .and_then(|config| config.sound.as_ref())
            .is_some()
        {
            slide_unsupported.push(UnsupportedFeature::preserved(
                UnsupportedKind::EmbeddedMedia,
                "transition-sound",
            ));
        }
    }
    if let Some(media) = &slide.media {
        for item in media {
            slide_unsupported.push(UnsupportedFeature::preserved(
                UnsupportedKind::EmbeddedMedia,
                &format!("media:{}", item.media_type),
            ));
        }
    }

    let master_name = if theme_name.trim().is_empty() {
        "Theme master".to_string()
    } else {
        format!("{} master", theme_name.trim())
    };
    let layout_name = if slide.layout.trim().is_empty() {
        "Layout".to_string()
    } else {
        slide.layout.clone()
    };
    let master = SceneMaster {
        name: master_name,
        theme_font_family: theme_font_family.to_string(),
        shapes: master_shapes,
        unsupported: Vec::new(),
    };
    let layout = SceneLayout {
        name: layout_name,
        shapes: layout_shapes,
        unsupported: Vec::new(),
    };
    let scene_slide = SceneSlide {
        name: format!("Slide {}", index + 1),
        shapes: slide_shapes,
        unsupported: slide_unsupported,
    };
    let scene = compose_slide(
        slide_size.width,
        slide_size.height,
        &master,
        &layout,
        &scene_slide,
        options.hit_expansion_css_px,
    )?;
    if !scene.static_frame_only
        || scene.animation_playback_validated
        || scene.validate_animation_playback(true).is_ok()
    {
        return Err(SlideSceneAdapterError::AnimationPlaybackRefused);
    }
    scene.validate()?;
    Ok(scene)
}

fn theme_font_family(presentation: &Presentation) -> String {
    let body = presentation.theme.fonts.body.trim();
    if !body.is_empty() {
        return body.to_string();
    }
    let heading = presentation.theme.fonts.heading.trim();
    if !heading.is_empty() {
        return heading.to_string();
    }
    "Helvetica".to_string()
}

fn package_slide_info(bytes: &[u8]) -> Result<Vec<PackageSlideInfo>, String> {
    let chain = MasterChain::load(bytes)?;
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|error| format!("open pptx: {error}"))?;
    let mut info = Vec::new();
    for part in chain.slide_parts() {
        let mut file = archive
            .by_name(part)
            .map_err(|error| format!("open {part}: {error}"))?;
        let mut xml = String::new();
        file.read_to_string(&mut xml)
            .map_err(|error| format!("read {part}: {error}"))?;
        let resolved = chain.resolve_slide(part, &xml);
        let mut unsupported = Vec::new();
        if xml.contains("<p:timing") {
            unsupported.push(UnsupportedFeature::preserved(
                UnsupportedKind::Animation,
                "slide-timing",
            ));
        }
        if xml.contains("<p:transition") {
            unsupported.push(UnsupportedFeature::preserved(
                UnsupportedKind::Animation,
                "slide-transition",
            ));
        }
        info.push(PackageSlideInfo {
            placeholders: resolved.placeholders,
            unsupported,
        });
    }
    Ok(info)
}

#[derive(Default)]
struct UidAllocator {
    used: BTreeSet<u32>,
}

impl UidAllocator {
    fn assign(&mut self, key: &str) -> u32 {
        let mut hash = 0x811c_9dc5u32;
        for byte in key.as_bytes() {
            hash ^= u32::from(*byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        let mut uid = if hash == 0 { 1 } else { hash };
        while !self.used.insert(uid) {
            uid = uid.wrapping_add(1);
            if uid == 0 {
                uid = 1;
            }
        }
        uid
    }
}

#[cfg(test)]
#[path = "slide_scene_adapter_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "slide_scene_package_tests.rs"]
mod package_tests;

//! Content fingerprints used to prove slide identity when no stable source id
//! matched (#4259).
//!
//! The source package and the editor model describe the same attributes with
//! different Rust shapes (EMU vs pixels, `ShapeFormat` vs `TextFormat`). Both
//! sides are normalised into one token list here so the fingerprint is a real
//! proof of identical content, never a format that can only match itself.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::ooxml::package::{part_names, read_part_bytes};
use crate::ooxml::plan::EMU_PER_PX;
use crate::ooxml::xml::{element_matches, Document, PRESENTATION_NS};
use crate::ooxml::{extent_px, TextFormat};

use super::graph_parts::{relationships, target_label, Relationship};
use super::model::ModelSlide;
use super::source::SourceSlide;

pub(super) fn source_signature(slide: &SourceSlide) -> String {
    let mut parts = vec![
        format!("text:{}", flatten(&slide.texts)),
        format!(
            "notes:{}",
            slide
                .notes
                .as_ref()
                .map(|notes| notes.paragraphs.join("\u{1e}"))
                .unwrap_or_default()
        ),
        format!("pics:{}", slide.pictures),
    ];
    for frame in &slide.picture_frames {
        parts.push(format!(
            "pf:{:.2},{:.2},{:.2},{:.2}",
            frame.x, frame.y, frame.width, frame.height
        ));
    }
    for rotation in &slide.picture_rotations {
        parts.push(format!("pr:{rotation:.2}"));
    }
    parts.push(format!("charts:{}", slide.charts));
    for rotation in &slide.chart_rotations {
        parts.push(format!("cr:{rotation:.2}"));
    }
    for shape in &slide.shapes {
        let geometry = match &shape.geometry {
            Some(geometry) => {
                let (x, y, cx, cy) = geometry.emu;
                format!(
                    "{:.2},{:.2},{:.2},{:.2}",
                    x as f64 / EMU_PER_PX,
                    y as f64 / EMU_PER_PX,
                    extent_px(cx),
                    extent_px(cy)
                )
            }
            None => "nogeom".to_string(),
        };
        let paragraphs = shape
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.trim())
            .collect::<Vec<_>>()
            .join("\u{1e}");
        parts.push(format!(
            "sp:{geometry}:{:.2}:{}:{}:{paragraphs}",
            shape.rotation,
            shape.grouped,
            format_token(&shape.format.baseline())
        ));
    }
    for table in &slide.tables {
        for row in &table.rows {
            parts.push(format!(
                "tr:{}",
                row.iter()
                    .map(|cell| cell.text.trim())
                    .collect::<Vec<_>>()
                    .join("\u{1e}")
            ));
        }
        parts.push(format!("trr:{:.2}", table.rotation));
    }
    parts.join("\u{1f}")
}

pub(super) fn model_signature(slide: &ModelSlide) -> String {
    let mut parts = vec![
        format!("text:{}", slide.flat_text()),
        format!("notes:{}", slide.notes.join("\u{1e}")),
        format!("pics:{}", slide.pictures),
    ];
    for frame in &slide.picture_frames {
        parts.push(format!(
            "pf:{:.2},{:.2},{:.2},{:.2}",
            frame.x, frame.y, frame.width, frame.height
        ));
    }
    for rotation in &slide.picture_rotations {
        parts.push(format!("pr:{rotation:.2}"));
    }
    parts.push(format!("charts:{}", slide.charts));
    for rotation in &slide.chart_rotations {
        parts.push(format!("cr:{rotation:.2}"));
    }
    for shape in &slide.shapes {
        let paragraphs = shape
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.trim())
            .collect::<Vec<_>>()
            .join("\u{1e}");
        parts.push(format!(
            "sp:{:.2},{:.2},{:.2},{:.2}:{:.2}:false:{}:{paragraphs}",
            shape.rect.x,
            shape.rect.y,
            shape.rect.width,
            shape.rect.height,
            shape.rotation,
            format_token(&shape.format)
        ));
    }
    for (index, table) in slide.tables.iter().enumerate() {
        for row in &table.rows {
            parts.push(format!(
                "tr:{}",
                row.iter()
                    .map(|cell| cell.trim())
                    .collect::<Vec<_>>()
                    .join("\u{1e}")
            ));
        }
        if let Some(rotation) = slide.table_rotations.get(index) {
            parts.push(format!("trr:{rotation:.2}"));
        }
    }
    parts.join("\u{1f}")
}

fn format_token(text_format: &TextFormat) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}",
        text_format.bold.map(|value| value as u8).unwrap_or(2),
        text_format.italic.map(|value| value as u8).unwrap_or(2),
        text_format
            .size_px
            .map(|value| format!("{value:.2}"))
            .unwrap_or_default(),
        text_format.color.clone().unwrap_or_default(),
        text_format.font.clone().unwrap_or_default(),
        text_format.align.clone().unwrap_or_default(),
    )
}

fn flatten(paragraphs: &[String]) -> String {
    paragraphs
        .iter()
        .map(|paragraph| paragraph.trim())
        .filter(|paragraph| !paragraph.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A reference fingerprint failure: the package no longer points at the same
/// layout ancestry, theme, timing target, transition, chart or media object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReferenceFailure {
    pub slide_part: String,
    pub kind: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SlideReferences {
    slide_part: String,
    /// Required relationship edges per owner part: `(rId, type, target, kind)`.
    edges: BTreeMap<String, BTreeSet<(String, String, String, &'static str)>>,
    /// Raw `p:timing` / `p:transition` blocks in document order.
    blocks: Vec<(&'static str, String)>,
    /// Shape ids referenced by animation timing.
    targets: BTreeSet<u32>,
    /// Referenced layout/master/theme/media parts, byte for byte.
    parts: BTreeMap<String, Vec<u8>>,
}

/// Independent per-slide fingerprints for layout ancestry, theme, timing,
/// transitions, chart links and embedded media (#4697). Capture before a patch
/// and verify after it; any changed reference refuses the save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ReferenceFingerprints {
    slides: Vec<SlideReferences>,
}

impl ReferenceFingerprints {
    pub(super) fn capture(
        package: &[u8],
        slide_parts: &[String],
    ) -> Result<Self, ReferenceFailure> {
        let names: BTreeSet<String> = part_names(package)
            .map_err(|error| reference_failure("", "reference", format!("could not list parts: {error}")))?
            .into_iter()
            .collect();
        let mut slides = Vec::new();
        for slide_part in slide_parts {
            let bytes = read_part_bytes(package, slide_part)
                .map_err(|error| reference_failure(slide_part, "reference", format!("could not read slide: {error}")))?
                .ok_or_else(|| reference_failure(slide_part, "reference", "slide part is missing"))?;
            let xml = String::from_utf8_lossy(&bytes).into_owned();
            let document = Document::parse(&xml).map_err(|error| {
                reference_failure(slide_part, "reference", format!("slide XML: {error}"))
            })?;
            let timing = crate::ooxml::timing::scan_timing(&xml);
            let targets = timing.referenced_shape_ids();
            let shape_ids: BTreeSet<u32> = timing.shape_index.keys().copied().collect();
            if let Some(missing) = targets.iter().find(|id| !shape_ids.contains(*id)) {
                return Err(reference_failure(
                    slide_part,
                    "timing",
                    format!("animation target shape {missing} is missing from the slide"),
                ));
            }
            let mut blocks = Vec::new();
            for kind in ["timing", "transition"] {
                if let Some(element) = document
                    .elements
                    .iter()
                    .find(|element| element.local == kind && element_matches(element, kind, PRESENTATION_NS))
                {
                    let raw = xml
                        .get(element.start..element.end)
                        .unwrap_or_default()
                        .to_string();
                    blocks.push((kind, raw));
                }
            }

            let mut edges: BTreeMap<String, BTreeSet<(String, String, String, &'static str)>> =
                BTreeMap::new();
            let mut parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            let mut queue: VecDeque<String> = VecDeque::new();
            let mut visited: BTreeSet<String> = BTreeSet::new();
            queue.push_back(slide_part.clone());
            while let Some(owner) = queue.pop_front() {
                if !visited.insert(owner.clone()) {
                    continue;
                }
                let rels = relationships(package, &owner).map_err(|failure| {
                    reference_failure(slide_part, "reference", format!("{failure:?}"))
                })?;
                let mut owner_edges = BTreeSet::new();
                for rel in rels.values() {
                    let Some(kind) = reference_kind(rel) else {
                        continue;
                    };
                    owner_edges.insert((
                        rel.id.clone(),
                        rel.rel_type.clone(),
                        target_label(rel),
                        kind,
                    ));
                    if rel.external {
                        continue;
                    }
                    let Some(target) = &rel.target else {
                        return Err(reference_failure(
                            slide_part,
                            kind,
                            format!("relationship {} has no target", rel.id),
                        ));
                    };
                    if !names.contains(target) {
                        return Err(reference_failure(
                            slide_part,
                            kind,
                            format!("relationship {} targets missing part {target}", rel.id),
                        ));
                    }
                    match kind {
                        "layout" | "master" | "theme" => {
                            if !parts.contains_key(target) {
                                let part_bytes = read_part_bytes(package, target)
                                    .map_err(|error| reference_failure(slide_part, kind, format!("could not read {target}: {error}")))?
                                    .ok_or_else(|| {
                                        reference_failure(
                                            slide_part,
                                            kind,
                                            format!("referenced part {target} is missing"),
                                        )
                                    })?;
                                parts.insert(target.clone(), part_bytes);
                            }
                            queue.push_back(target.clone());
                        }
                        "media" => {
                            if !parts.contains_key(target) {
                                let part_bytes = read_part_bytes(package, target)
                                    .map_err(|error| reference_failure(slide_part, kind, format!("could not read {target}: {error}")))?
                                    .ok_or_else(|| {
                                        reference_failure(
                                            slide_part,
                                            kind,
                                            format!("media part {target} is missing"),
                                        )
                                    })?;
                                parts.insert(target.clone(), part_bytes);
                            }
                        }
                        // Chart XML has its own graph guard (with an allowed
                        // cache refresh); the edge itself is fingerprinted.
                        "chart" => {}
                        _ => {}
                    }
                }
                if !owner_edges.is_empty() {
                    edges.insert(owner.clone(), owner_edges);
                }
            }

            slides.push(SlideReferences {
                slide_part: slide_part.clone(),
                edges,
                blocks,
                targets,
                parts,
            });
        }
        Ok(Self { slides })
    }

    pub(super) fn verify(&self, patched: &[u8]) -> Result<(), ReferenceFailure> {
        for slide in &self.slides {
            let bytes = read_part_bytes(patched, &slide.slide_part)
                .map_err(|error| reference_failure(&slide.slide_part, "reference", format!("could not read patched slide: {error}")))?
                .ok_or_else(|| {
                    reference_failure(&slide.slide_part, "reference", "patched slide is missing")
                })?;
            let xml = String::from_utf8_lossy(&bytes).into_owned();
            let document = Document::parse(&xml).map_err(|error| {
                reference_failure(
                    &slide.slide_part,
                    "reference",
                    format!("patched slide XML: {error}"),
                )
            })?;
            for (kind, expected) in &slide.blocks {
                let kind = *kind;
                let actual = document
                    .elements
                    .iter()
                    .find(|element| element.local.as_str() == kind && element_matches(element, kind, PRESENTATION_NS))
                    .and_then(|element| xml.get(element.start..element.end).map(str::to_string));
                if actual.as_deref() != Some(expected.as_str()) {
                    return Err(reference_failure(
                        &slide.slide_part,
                        kind,
                        format!("{kind} XML changed"),
                    ));
                }
            }
            let timing = crate::ooxml::timing::scan_timing(&xml);
            let targets = timing.referenced_shape_ids();
            if targets != slide.targets {
                return Err(reference_failure(
                    &slide.slide_part,
                    "timing",
                    "animation target ids changed".to_string(),
                ));
            }
            let shape_ids: BTreeSet<u32> = timing.shape_index.keys().copied().collect();
            if let Some(missing) = targets.iter().find(|id| !shape_ids.contains(*id)) {
                return Err(reference_failure(
                    &slide.slide_part,
                    "timing",
                    format!("animation target shape {missing} was removed"),
                ));
            }
            for (owner, expected_edges) in &slide.edges {
                let rels = relationships(patched, owner).map_err(|failure| {
                    reference_failure(
                        &slide.slide_part,
                        "reference",
                        format!("{failure:?}"),
                    )
                })?;
                let actual_edges: BTreeSet<(String, String, String, &'static str)> = rels
                    .values()
                    .filter_map(|rel| {
                        reference_kind(rel).map(|kind| {
                            (
                                rel.id.clone(),
                                rel.rel_type.clone(),
                                target_label(rel),
                                kind,
                            )
                        })
                    })
                    .collect();
                for edge in expected_edges {
                    if !actual_edges.contains(edge) {
                        return Err(reference_failure(
                            &slide.slide_part,
                            edge.3,
                            format!(
                                "relationship {} ({} -> {}) on {owner} changed or was removed",
                                edge.0, edge.1, edge.2
                            ),
                        ));
                    }
                }
            }
            for (name, expected) in &slide.parts {
                let actual = read_part_bytes(patched, name)
                    .map_err(|error| reference_failure(&slide.slide_part, "reference", format!("could not read referenced part {name}: {error}")))?
                    .ok_or_else(|| {
                        reference_failure(
                            &slide.slide_part,
                            "reference",
                            format!("referenced part {name} was dropped"),
                        )
                    })?;
                if &actual != expected {
                    return Err(reference_failure(
                        &slide.slide_part,
                        part_kind(name),
                        format!("referenced part {name} changed"),
                    ));
                }
            }
        }
        Ok(())
    }
}

fn reference_kind(rel: &Relationship) -> Option<&'static str> {
    let kind = rel
        .rel_type
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let target = rel.target.as_deref().unwrap_or("");
    if kind == "slidelayout" || target.starts_with("ppt/slideLayouts/") {
        Some("layout")
    } else if kind == "slidemaster" || target.starts_with("ppt/slideMasters/") {
        Some("master")
    } else if kind == "theme" || target.starts_with("ppt/theme/") {
        Some("theme")
    } else if kind.ends_with("chart") || target.starts_with("ppt/charts/") {
        Some("chart")
    } else if matches!(kind.as_str(), "image" | "media" | "video" | "audio")
        || target.starts_with("ppt/media/")
    {
        Some("media")
    } else {
        None
    }
}

fn part_kind(name: &str) -> &'static str {
    if name.starts_with("ppt/slideLayouts/") {
        "layout"
    } else if name.starts_with("ppt/slideMasters/") {
        "master"
    } else if name.starts_with("ppt/theme/") {
        "theme"
    } else {
        "media"
    }
}

fn reference_failure(
    slide_part: &str,
    kind: &'static str,
    detail: impl Into<String>,
) -> ReferenceFailure {
    ReferenceFailure {
        slide_part: slide_part.to_string(),
        kind,
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::ReferenceFingerprints;
    use std::io::{Cursor, Read, Write};

    fn package(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (name, content) in entries {
                zip.start_file(*name, options).expect("entry");
                zip.write_all(content.as_bytes()).expect("write");
            }
            zip.finish().expect("finish");
        }
        buf.into_inner()
    }

    const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const REL_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    fn layout_deck(layout_target: &str) -> Vec<u8> {
        let slide = concat!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
            "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
            "<p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/>",
            "<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>",
            "<p:txBody><a:p><a:r><a:t>Deck</a:t></a:r></a:p></p:txBody></p:sp>",
            "</p:spTree></p:cSld></p:sld>"
        );
        let slide_rels = format!(
            "<Relationships xmlns=\"{REL_NS}\">\
             <Relationship Id=\"rId1\" Type=\"{REL_BASE}/slideLayout\" Target=\"{layout_target}\"/>\
             <Relationship Id=\"rIdImg\" Type=\"{REL_BASE}/image\" Target=\"../media/image1.png\"/>\
             </Relationships>"
        );
        let layout1 = format!(
            "<Relationships xmlns=\"{REL_NS}\">\
             <Relationship Id=\"rIdM\" Type=\"{REL_BASE}/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/>\
             </Relationships>"
        );
        let layout2 = format!(
            "<Relationships xmlns=\"{REL_NS}\">\
             <Relationship Id=\"rIdM\" Type=\"{REL_BASE}/slideMaster\" Target=\"../slideMasters/slideMaster2.xml\"/>\
             </Relationships>"
        );
        let master1 = format!(
            "<Relationships xmlns=\"{REL_NS}\">\
             <Relationship Id=\"rIdT\" Type=\"{REL_BASE}/theme\" Target=\"../theme/theme1.xml\"/>\
             </Relationships>"
        );
        let master2 = format!(
            "<Relationships xmlns=\"{REL_NS}\">\
             <Relationship Id=\"rIdT\" Type=\"{REL_BASE}/theme\" Target=\"../theme/theme2.xml\"/>\
             </Relationships>"
        );
        package(&[
            ("ppt/slides/slide1.xml", slide),
            ("ppt/slides/_rels/slide1.xml.rels", slide_rels.as_str()),
            ("ppt/slideLayouts/slideLayout1.xml", "<p:sldLayout/>"),
            ("ppt/slideLayouts/slideLayout2.xml", "<p:sldLayout/>"),
            (
                "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
                layout1.as_str(),
            ),
            (
                "ppt/slideLayouts/_rels/slideLayout2.xml.rels",
                layout2.as_str(),
            ),
            ("ppt/slideMasters/slideMaster1.xml", "<p:sldMaster/>"),
            ("ppt/slideMasters/slideMaster2.xml", "<p:sldMaster/>"),
            (
                "ppt/slideMasters/_rels/slideMaster1.xml.rels",
                master1.as_str(),
            ),
            (
                "ppt/slideMasters/_rels/slideMaster2.xml.rels",
                master2.as_str(),
            ),
            ("ppt/theme/theme1.xml", "<a:theme/>"),
            ("ppt/theme/theme2.xml", "<a:theme/>"),
            ("ppt/media/image1.png", "PNG"),
        ])
    }

    fn timing_slide(with_shape: bool, with_target: bool) -> String {
        let shape = if with_shape {
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
             <p:spPr/><p:txBody><a:p><a:r><a:t>Timed</a:t></a:r></a:p></p:txBody></p:sp>"
        } else {
            ""
        };
        let target = if with_target {
            "<p:tgtEl><p:spTgt spid=\"2\"/></p:tgtEl>"
        } else {
            ""
        };
        format!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
             xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
             <p:cSld><p:spTree>{shape}</p:spTree></p:cSld>\
             <p:transition spd=\"slow\"/>\
             <p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\"><p:childTnLst>\
             <p:animEffect><p:cBhvr><p:cTn id=\"2\" dur=\"500\"/>{target}</p:cBhvr></p:animEffect>\
             </p:childTnLst></p:cTn></p:par></p:tnLst></p:timing></p:sld>"
        )
    }

    #[test]
    fn a_swapped_layout_target_is_refused_even_when_both_layouts_exist() {
        let original = layout_deck("../slideLayouts/slideLayout1.xml");
        let swapped = layout_deck("../slideLayouts/slideLayout2.xml");
        let parts = vec!["ppt/slides/slide1.xml".to_string()];
        let guards = ReferenceFingerprints::capture(&original, &parts).expect("capture");
        guards.verify(&original).expect("unchanged package verifies");
        let failure = guards
            .verify(&swapped)
            .expect_err("a swapped layout target must be refused");
        assert_eq!(failure.kind, "layout");
        assert!(
            failure.detail.contains("slideLayout1.xml")
                || failure.detail.contains("slideLayout2.xml"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_removed_timing_target_or_changed_transition_is_refused() {
        let original_xml = timing_slide(true, true);
        let removed_xml = timing_slide(false, true);
        let no_target_xml = timing_slide(true, false);
        let transition_xml = original_xml.replace("spd=\"slow\"", "spd=\"fast\"");
        let original = package(&[("ppt/slides/slide1.xml", original_xml.as_str())]);
        let removed = package(&[("ppt/slides/slide1.xml", removed_xml.as_str())]);
        let no_target = package(&[("ppt/slides/slide1.xml", no_target_xml.as_str())]);
        let transition = package(&[("ppt/slides/slide1.xml", transition_xml.as_str())]);
        let parts = vec!["ppt/slides/slide1.xml".to_string()];
        let guards = ReferenceFingerprints::capture(&original, &parts).expect("capture");
        guards.verify(&original).expect("unchanged timing verifies");
        let failure = guards
            .verify(&removed)
            .expect_err("removing the animation target shape must be refused");
        assert_eq!(failure.kind, "timing");
        let failure = guards
            .verify(&no_target)
            .expect_err("changing the timing target list must be refused");
        assert_eq!(failure.kind, "timing");
        let failure = guards
            .verify(&transition)
            .expect_err("changing the transition must be refused");
        assert_eq!(failure.kind, "transition");
    }

    fn rewrite_entry(bytes: &[u8], target: &str, replacement: &str) -> Vec<u8> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
        let mut rebuilt = Vec::new();
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).expect("entry");
            let name = file
                .name()
                .map(|name| name.to_string())
                .unwrap_or_default();
            let mut content = String::new();
            file.read_to_string(&mut content).expect("read");
            if name == target {
                content = replacement.to_string();
            }
            rebuilt.push((name, content));
        }
        let borrowed: Vec<(&str, &str)> = rebuilt
            .iter()
            .map(|(name, content)| (name.as_str(), content.as_str()))
            .collect();
        package(&borrowed)
    }

    #[test]
    fn changed_media_bytes_or_theme_part_are_refused() {
        let original = layout_deck("../slideLayouts/slideLayout1.xml");
        let parts = vec!["ppt/slides/slide1.xml".to_string()];
        let guards = ReferenceFingerprints::capture(&original, &parts).expect("capture");
        let changed_theme = rewrite_entry(&original, "ppt/theme/theme1.xml", "<a:theme name=\"changed\"/>");
        let failure = guards
            .verify(&changed_theme)
            .expect_err("changed theme bytes must be refused");
        assert_eq!(failure.kind, "theme");
        let changed_media = rewrite_entry(&original, "ppt/media/image1.png", "JPG");
        let failure = guards
            .verify(&changed_media)
            .expect_err("changed shared media bytes must be refused");
        assert_eq!(failure.kind, "media");
    }
}

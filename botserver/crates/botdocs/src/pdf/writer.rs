//! PDF writer: turns laid-out pages into a tagged PDF 1.4 document.
//!
//! The writer only serialises what [`super::layout`] produced — it never wraps
//! or paginates — so the layout pipeline stays testable without PDF bytes.
//!
//! Accessibility, as far as this in-tree writer can provide it: the catalogue
//! carries `/Lang`, `/MarkInfo << /Marked true >>`, a `/StructTreeRoot` with one
//! structure element per block (paragraph, heading, list item, table cell,
//! figure), a parent tree linking every MCID, and an `/Outlines` tree built from
//! the headings. The two gaps this crate cannot close without new dependencies
//! are documented: base-14 Helvetica is not embedded (no glyph subsetter), and
//! `/Alt`/`ActualText` are not attached per run — the `Figure` alt text is
//! written as a visible placeholder instead of an image description.

use super::content::{build as build_content, PageContent};
use super::image::jpeg_info;
use super::model::{Page, PdfMetadata, MARGIN};
use super::structure::{
    build as build_structure, plan as structure_plan, CATALOG_ID, FIRST_FREE_ID, INFO_ID,
    OUTLINES_ID, PAGES_ID, PARENT_TREE_ID, STRUCT_ROOT_ID,
};
use super::text::pdf_escape;

struct PdfObject {
    id: u32,
    content: Vec<u8>,
}

/// Builds the PDF bytes with default metadata.
pub fn write_pdf(pages: &[Page]) -> Vec<u8> {
    write_document(pages, &PdfMetadata::default())
}

/// Builds the PDF bytes with a title and language.
pub fn write_document(pages: &[Page], metadata: &PdfMetadata) -> Vec<u8> {
    let contents: Vec<PageContent> = pages.iter().map(build_content).collect();
    let plan = structure_plan(pages, &contents);

    let first_outline = FIRST_FREE_ID;
    let first_elem = first_outline + plan.outlines as u32;
    let first_page = first_elem + plan.elems as u32;
    let page_ids: Vec<u32> = (0..pages.len())
        .map(|index| first_page + index as u32 * 2)
        .collect();
    let first_image = first_page + pages.len() as u32 * 2;

    let structure = build_structure(pages, &contents, &page_ids, first_outline, first_elem);
    let destinations = collect_destinations(pages);

    let mut objects: Vec<PdfObject> = Vec::new();
    objects.push(PdfObject {
        id: CATALOG_ID,
        content: catalogue(metadata, &destinations, &page_ids, plan.outlines > 0).into_bytes(),
    });

    let kids: Vec<String> = page_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect();
    objects.push(PdfObject {
        id: PAGES_ID,
        content: format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        )
        .into_bytes(),
    });

    for (offset, base_font) in ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Courier"]
        .iter()
        .enumerate()
    {
        objects.push(PdfObject {
            id: 3 + offset as u32,
            content: format!(
                "<< /Type /Font /Subtype /Type1 /BaseFont /{base_font} /Encoding /WinAnsiEncoding >>"
            )
            .into_bytes(),
        });
    }

    objects.push(PdfObject {
        id: STRUCT_ROOT_ID,
        content: structure.struct_root.into_bytes(),
    });
    objects.push(PdfObject {
        id: PARENT_TREE_ID,
        content: structure.parent_tree.into_bytes(),
    });
    objects.push(PdfObject {
        id: INFO_ID,
        content: info_dictionary(metadata).into_bytes(),
    });
    objects.push(PdfObject {
        id: OUTLINES_ID,
        content: structure.outlines_root.into_bytes(),
    });

    for (offset, item) in structure.outline_items.into_iter().enumerate() {
        objects.push(PdfObject {
            id: first_outline + offset as u32,
            content: item.into_bytes(),
        });
    }
    for (offset, element) in structure.elems.into_iter().enumerate() {
        objects.push(PdfObject {
            id: first_elem + offset as u32,
            content: element.into_bytes(),
        });
    }

    let mut image_id = first_image;
    let mut image_objects: Vec<PdfObject> = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let page_id = page_ids[index];
        let content_id = page_id + 1;
        let content = &contents[index];
        let annots = link_annotations(page, &destinations);
        let xobjects: Vec<String> = content
            .jpegs
            .iter()
            .enumerate()
            .map(|(offset, _)| format!("/Im{offset} {} 0 R", image_id + offset as u32))
            .collect();

        let mut page_dict = format!(
            "<< /Type /Page /Parent {PAGES_ID} 0 R /MediaBox [0 0 {:.1} {:.1}] \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >>",
            page.width.max(1.0),
            page.height.max(1.0)
        );
        if !xobjects.is_empty() {
            page_dict.push_str(&format!(" /XObject << {} >>", xobjects.join(" ")));
        }
        page_dict.push_str(&format!(
            " >> /Contents {content_id} 0 R /StructParents {index} /Tabs /S"
        ));
        if !annots.is_empty() {
            page_dict.push_str(&format!(" /Annots [{}]", annots.join(" ")));
        }
        page_dict.push_str(" >>");
        objects.push(PdfObject {
            id: page_id,
            content: page_dict.into_bytes(),
        });

        objects.push(PdfObject {
            id: content_id,
            content: stream_object(&content.stream),
        });

        for jpeg in &content.jpegs {
            image_objects.push(PdfObject {
                id: image_id,
                content: image_xobject(jpeg),
            });
            image_id += 1;
        }
    }

    // Image XObjects are numbered after every page/content pair, so the object
    // list stays in ascending id order — which the xref section requires.
    objects.extend(image_objects);

    assemble_pdf(&objects)
}

fn catalogue(
    metadata: &PdfMetadata,
    destinations: &[(String, usize, f32)],
    page_ids: &[u32],
    use_outlines: bool,
) -> String {
    let names: Vec<String> = destinations
        .iter()
        .map(|(name, page_index, y)| {
            let page_id = page_ids.get(*page_index).copied().unwrap_or(PAGES_ID);
            format!(
                "({}) [{page_id} 0 R /XYZ {MARGIN:.1} {y:.1} 0]",
                pdf_escape(name)
            )
        })
        .collect();
    let mut catalog = format!(
        "<< /Type /Catalog /Pages {PAGES_ID} 0 R /Lang ({}) \
         /MarkInfo << /Marked true >> /StructTreeRoot {STRUCT_ROOT_ID} 0 R \
         /Outlines {OUTLINES_ID} 0 R /ViewerPreferences << /DisplayDocTitle true >>",
        pdf_escape(&metadata.language)
    );
    if use_outlines {
        catalog.push_str(" /PageMode /UseOutlines");
    }
    if !names.is_empty() {
        catalog.push_str(&format!(
            " /Names << /Dests << /Names [{}] >> >>",
            names.join(" ")
        ));
    }
    catalog.push_str(" >>");
    catalog
}

fn info_dictionary(metadata: &PdfMetadata) -> String {
    let title = metadata.title.trim();
    if title.is_empty() {
        "<< /Producer (General Bots Docs) /Creator (General Bots) >>".to_string()
    } else {
        format!(
            "<< /Title ({}) /Producer (General Bots Docs) /Creator (General Bots) >>",
            pdf_escape(title)
        )
    }
}

fn collect_destinations(pages: &[Page]) -> Vec<(String, usize, f32)> {
    let mut out: Vec<(String, usize, f32)> = Vec::new();
    for (page_index, page) in pages.iter().enumerate() {
        for (name, y) in &page.anchors {
            if out.iter().any(|(existing, _, _)| existing == name) {
                continue;
            }
            out.push((name.clone(), page_index, *y));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn link_annotations(page: &Page, destinations: &[(String, usize, f32)]) -> Vec<String> {
    let mut annotations = Vec::new();
    for line in &page.lines {
        let Some(target) = line.link.as_deref() else {
            continue;
        };
        if !destinations.iter().any(|(name, _, _)| name == target) {
            continue;
        }
        let left = line.x;
        let right = (line.x + line.width.max(4.0)).min(page.width - page.margin * 0.5);
        let bottom = line.y - 2.0;
        let top = line.y + line.size;
        annotations.push(format!(
            "<< /Type /Annot /Subtype /Link /Rect [{left:.1} {bottom:.1} {right:.1} {top:.1}] \
             /Border [0 0 0] /Dest ({}) >>",
            pdf_escape(target)
        ));
    }
    annotations
}

fn image_xobject(jpeg: &[u8]) -> Vec<u8> {
    let (width, height, components) = match jpeg_info(jpeg) {
        Some(info) => (info.width, info.height, info.components),
        None => {
            // A JPEG without an SOF header cannot be decoded by a viewer.
            log::warn!("docs pdf: JPEG payload without a frame header, exported as 1x1");
            (1, 1, 3)
        }
    };
    let color_space = match components {
        1 => "/DeviceGray",
        4 => "/DeviceCMYK",
        _ => "/DeviceRGB",
    };
    let mut out = format!(
        "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} \
         /ColorSpace {color_space} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        jpeg.len()
    )
    .into_bytes();
    out.extend_from_slice(jpeg);
    out.extend_from_slice(b"\nendstream");
    out
}

fn stream_object(stream: &[u8]) -> Vec<u8> {
    let mut content = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
    content.extend_from_slice(stream);
    content.extend_from_slice(b"\nendstream");
    content
}

fn assemble_pdf(objects: &[PdfObject]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = Vec::with_capacity(objects.len());
    for object in objects {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", object.id).as_bytes());
        out.extend_from_slice(&object.content);
        out.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }

    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root {CATALOG_ID} 0 R /Info {INFO_ID} 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

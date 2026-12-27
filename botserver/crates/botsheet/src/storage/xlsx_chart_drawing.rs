//! Drawing anchor helpers for preserve-path chart patching (#4214).

use super::xlsx_chart_patch::{append_xml_child, escape_attr, normalize_path};
use crate::types::ChartConfig;

pub(super) fn add_drawing_ref(sheet_xml: &str, rid: u32) -> String {
    if sheet_xml.is_empty() {
        return sheet_xml.to_string();
    }
    let xml = ensure_r_namespace(sheet_xml);
    append_xml_child(
        &xml,
        "</worksheet>",
        &format!(r#"<drawing r:id="rId{rid}"/>"#),
    )
}

fn ensure_r_namespace(sheet_xml: &str) -> String {
    if sheet_xml.contains("xmlns:r=") {
        return sheet_xml.to_string();
    }
    let Some(start) = sheet_xml.find("<worksheet") else {
        return sheet_xml.to_string();
    };
    let Some(relative_end) = sheet_xml[start..].find('>') else {
        return sheet_xml.to_string();
    };
    let end = start + relative_end;
    let mut out = String::with_capacity(sheet_xml.len() + 64);
    out.push_str(&sheet_xml[..end]);
    out.push_str(r#" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#);
    out.push_str(&sheet_xml[end..]);
    out
}

pub(super) fn update_anchor(
    drawing_xml: &str,
    drawing_rels_xml: &str,
    chart_part: &str,
    chart: &ChartConfig,
) -> Option<String> {
    let rel_id = super::xlsx_pivots_xml::parse_relationships(drawing_rels_xml.as_bytes())
        .into_iter()
        .find(|relationship| {
            normalize_path("xl/drawings", &relationship.target).as_deref() == Some(chart_part)
        })
        .map(|relationship| relationship.id)?;
    let marker = format!(r#"r:id="{rel_id}""#);
    let mut cursor = 0usize;
    while let Some(relative) = drawing_xml[cursor..]
        .find("<xdr:twoCellAnchor")
        .or_else(|| drawing_xml[cursor..].find("<xdr:oneCellAnchor"))
    {
        let start = cursor + relative;
        let tag_name = if drawing_xml[start..].starts_with("<xdr:twoCellAnchor") {
            "twoCellAnchor"
        } else {
            "oneCellAnchor"
        };
        let closing = format!("</xdr:{tag_name}>");
        let end = drawing_xml[start..]
            .find(&closing)
            .map(|offset| start + offset + closing.len())?;
        let block = &drawing_xml[start..end];
        if block.contains(&marker) {
            let position = chart.position.clone();
            let to_col = position.col + (position.width / 64).max(4);
            let to_row = position.row + (position.height / 20).max(8);
            let from_matches = anchor_coord(block, "from", "col") == Some(position.col)
                && anchor_coord(block, "from", "row") == Some(position.row);
            let to_matches = !block.contains("<xdr:to>")
                || (anchor_coord(block, "to", "col") == Some(to_col)
                    && anchor_coord(block, "to", "row") == Some(to_row));
            if from_matches && to_matches {
                return None;
            }
            let from_xml = format!(
                "<xdr:from><xdr:col>{}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>",
                position.col, position.row
            );
            let to_xml = format!(
                "<xdr:to><xdr:col>{to_col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{to_row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>"
            );
            let mut updated_block = block.to_string();
            updated_block =
                replace_between(&updated_block, "<xdr:from>", "</xdr:from>", &from_xml)?;
            if updated_block.contains("<xdr:to>") {
                updated_block =
                    replace_between(&updated_block, "<xdr:to>", "</xdr:to>", &to_xml)?;
            }
            let mut out = String::with_capacity(drawing_xml.len());
            out.push_str(&drawing_xml[..start]);
            out.push_str(&updated_block);
            out.push_str(&drawing_xml[end..]);
            return Some(out);
        }
        cursor = end;
    }
    None
}

fn anchor_coord(block: &str, section: &str, tag: &str) -> Option<u32> {
    let open = format!("<xdr:{section}>");
    let close = format!("</xdr:{section}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    let part = &block[start..end];
    let tag_open = format!("<xdr:{tag}>");
    let tag_close = format!("</xdr:{tag}>");
    let tag_start = part.find(&tag_open)? + tag_open.len();
    let tag_end = part[tag_start..].find(&tag_close)? + tag_start;
    part[tag_start..tag_end].trim().parse().ok()
}

fn replace_between(xml: &str, open: &str, close: &str, replacement: &str) -> Option<String> {
    let start = xml.find(open)?;
    let end = xml[start..]
        .find(close)
        .map(|offset| start + offset + close.len())?;
    let mut out = String::with_capacity(xml.len() + replacement.len());
    out.push_str(&xml[..start]);
    out.push_str(replacement);
    out.push_str(&xml[end..]);
    Some(out)
}

pub(super) fn append_anchor(drawing_xml: &str, rid: u32, chart: &ChartConfig) -> String {
    let position = chart.position.clone();
    let to_col = position.col + (position.width / 64).max(4);
    let to_row = position.row + (position.height / 20).max(8);
    let shape_id = chart
        .id
        .bytes()
        .fold(2u32, |acc, byte| acc.wrapping_add(byte as u32) % 100_000)
        + 2;
    let anchor = format!(
        r#"<xdr:twoCellAnchor editAs="oneCell"><xdr:from><xdr:col>{from_col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{from_row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>{to_col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{to_row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="{shape_id}" name="{}"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId{rid}"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>"#,
        escape_attr(&chart.id),
        from_col = position.col,
        from_row = position.row,
    );
    append_xml_child(drawing_xml, "</xdr:wsDr>", &anchor)
}

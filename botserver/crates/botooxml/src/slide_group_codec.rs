//! #4847 — compact bounded text codec for the shared slide group translation.
//!
//! The native server and the browser Web Worker exchange the same
//! `gb-slide-group-v1` lines so parity tests compare identical bytes and
//! refusal codes. A worker response is always a preview: only the server writes
//! the presentation package.

use crate::units::Unit;

use super::slide_group::{
    translate_slide_group, GroupBoxEmu, SlideEndpoint, SlideGroupChild,
    SlideGroupConnectorLink, SlideGroupMoveInput, SlideGroupMoveOutput, SlideGroupRefusal,
    MAX_GROUP_CHILDREN, MAX_GROUP_CONNECTORS,
};

const HEADER: &str = "gb-slide-group-v1";

fn format_number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        return "0".to_string();
    }
    if rounded.fract() == 0.0 {
        return format!("{}", rounded as i64);
    }
    let mut text = format!("{rounded:.3}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

fn parse_number(value: &str) -> Result<f64, String> {
    let parsed = value
        .trim()
        .parse::<f64>()
        .map_err(|_| "invalid number".to_string())?;
    if parsed.is_finite() {
        Ok(parsed)
    } else {
        Err("non-finite number".to_string())
    }
}

fn parse_i64(value: &str) -> Result<i64, String> {
    value
        .trim()
        .parse::<i64>()
        .map_err(|_| "invalid integer".to_string())
}

fn parse_u32(value: &str) -> Result<u32, String> {
    value
        .trim()
        .parse::<u32>()
        .map_err(|_| "invalid id".to_string())
}

fn parse_u64(value: &str) -> Result<u64, String> {
    value
        .trim()
        .parse::<u64>()
        .map_err(|_| "invalid revision".to_string())
}

fn parse_flag(value: &str) -> Result<bool, String> {
    match value.trim() {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err("invalid flag".to_string()),
    }
}

fn flag(value: bool) -> &'static str {
    if value {
        "1"
    } else {
        "0"
    }
}

fn parse_unit(value: &str) -> Result<Unit, String> {
    match value.trim() {
        "twip" | "twips" => Ok(Unit::Twip),
        "pt" | "point" | "editor_px" | "px" => Ok(Unit::Point),
        "emu" | "emus" => Ok(Unit::Emu),
        "css_px" | "csspx" => Ok(Unit::CssPx),
        _ => Err("unsupported unit".to_string()),
    }
}

fn unit_name(unit: Unit) -> &'static str {
    match unit {
        Unit::Twip => "twip",
        Unit::Point => "pt",
        Unit::Emu => "emu",
        Unit::CssPx => "css_px",
    }
}

/// Encodes one group translation request.
pub fn encode_slide_group_request(input: &SlideGroupMoveInput) -> String {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    out.push_str(&format!(
        "G\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        input.group_id,
        input.source_revision,
        flag(input.group_present),
        flag(input.group_duplicate),
        flag(input.group_top_level),
        flag(input.group_nested),
        flag(input.group_rotated),
        flag(input.group_flipped),
    ));
    out.push_str(&format!(
        "P\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        input.parent_origin_emu.0,
        input.parent_origin_emu.1,
        input.parent_extent_emu.0,
        input.parent_extent_emu.1,
        input.child_origin_emu.0,
        input.child_origin_emu.1,
        input.child_extent_emu.0,
        input.child_extent_emu.1,
    ));
    out.push_str(&format!(
        "D\t{}\t{}\t{}\n",
        format_number(input.delta.0),
        format_number(input.delta.1),
        unit_name(input.delta_unit),
    ));
    for child in &input.children {
        out.push_str(&format!(
            "C\t{}\t{}\t{}\t{}\t{}\n",
            child.id,
            child.local_bounds_emu.x,
            child.local_bounds_emu.y,
            child.local_bounds_emu.width,
            child.local_bounds_emu.height,
        ));
    }
    for link in &input.connectors {
        out.push_str(&format!(
            "K\t{}\t{}\t{}\t{}\t{}\n",
            link.connector_id,
            link.endpoint.as_str(),
            link.target_id,
            flag(link.connector_in_group),
            flag(link.target_in_group),
        ));
    }
    out
}

/// Decodes a request produced by [`encode_slide_group_request`].
pub fn decode_slide_group_request(text: &str) -> Result<SlideGroupMoveInput, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err("unsupported slide group protocol".to_string());
    }
    let mut group: Option<(u32, u64, bool, bool, bool, bool, bool, bool)> = None;
    let mut geometry: Option<((i64, i64), (i64, i64), (i64, i64), (i64, i64))> = None;
    let mut delta: Option<((f64, f64), Unit)> = None;
    let mut children = Vec::new();
    let mut connectors = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("G") => {
                if fields.len() != 9 || group.is_some() {
                    return Err("malformed group row".to_string());
                }
                group = Some((
                    parse_u32(fields[1])?,
                    parse_u64(fields[2])?,
                    parse_flag(fields[3])?,
                    parse_flag(fields[4])?,
                    parse_flag(fields[5])?,
                    parse_flag(fields[6])?,
                    parse_flag(fields[7])?,
                    parse_flag(fields[8])?,
                ));
            }
            Some("P") => {
                if fields.len() != 9 || geometry.is_some() {
                    return Err("malformed geometry row".to_string());
                }
                geometry = Some((
                    (parse_i64(fields[1])?, parse_i64(fields[2])?),
                    (parse_i64(fields[3])?, parse_i64(fields[4])?),
                    (parse_i64(fields[5])?, parse_i64(fields[6])?),
                    (parse_i64(fields[7])?, parse_i64(fields[8])?),
                ));
            }
            Some("D") => {
                if fields.len() != 4 || delta.is_some() {
                    return Err("malformed delta row".to_string());
                }
                delta = Some((
                    (parse_number(fields[1])?, parse_number(fields[2])?),
                    parse_unit(fields[3])?,
                ));
            }
            Some("C") => {
                if fields.len() != 6 {
                    return Err("malformed child row".to_string());
                }
                if children.len() >= MAX_GROUP_CHILDREN {
                    return Err("too many children".to_string());
                }
                children.push(SlideGroupChild {
                    id: parse_u32(fields[1])?,
                    local_bounds_emu: GroupBoxEmu {
                        x: parse_i64(fields[2])?,
                        y: parse_i64(fields[3])?,
                        width: parse_i64(fields[4])?,
                        height: parse_i64(fields[5])?,
                    },
                });
            }
            Some("K") => {
                if fields.len() != 6 {
                    return Err("malformed connector row".to_string());
                }
                if connectors.len() >= MAX_GROUP_CONNECTORS {
                    return Err("too many connectors".to_string());
                }
                let endpoint = SlideEndpoint::parse(fields[2])
                    .ok_or_else(|| "invalid connector endpoint".to_string())?;
                connectors.push(SlideGroupConnectorLink {
                    connector_id: parse_u32(fields[1])?,
                    endpoint,
                    target_id: parse_u32(fields[3])?,
                    connector_in_group: parse_flag(fields[4])?,
                    target_in_group: parse_flag(fields[5])?,
                });
            }
            _ => return Err("unknown slide group row".to_string()),
        }
    }
    let (
        Some((group_id, source_revision, present, duplicate, top_level, nested, rotated, flipped)),
        Some((
            parent_origin_emu,
            parent_extent_emu,
            child_origin_emu,
            child_extent_emu,
        )),
        Some((delta, delta_unit)),
    ) = (group, geometry, delta)
    else {
        return Err("missing required slide group row".to_string());
    };
    Ok(SlideGroupMoveInput {
        group_id,
        source_revision,
        group_present: present,
        group_duplicate: duplicate,
        group_top_level: top_level,
        group_nested: nested,
        group_rotated: rotated,
        group_flipped: flipped,
        parent_origin_emu,
        parent_extent_emu,
        child_origin_emu,
        child_extent_emu,
        delta,
        delta_unit,
        children,
        connectors,
    })
}

/// Encodes a successful translation canonically.
pub fn encode_slide_group_output(output: &SlideGroupMoveOutput) -> String {
    let mut out = String::from("ok\n");
    out.push_str(&format!(
        "H\t{}\t{}\t{}\t{}\n",
        output.group_id,
        output.source_revision,
        output.new_parent_off_emu.0,
        output.new_parent_off_emu.1,
    ));
    for child in &output.projected_children {
        out.push_str(&format!(
            "C\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            child.id,
            format_number(child.center.x_css_px),
            format_number(child.center.y_css_px),
            format_number(child.bounds.x_css_px),
            format_number(child.bounds.y_css_px),
            format_number(child.bounds.width_css_px),
            format_number(child.bounds.height_css_px),
        ));
    }
    for endpoint in &output.endpoints {
        out.push_str(&format!(
            "K\t{}\t{}\t{}\n",
            endpoint.connector_id,
            endpoint.endpoint.as_str(),
            endpoint.target_id,
        ));
    }
    out.push_str("I\t");
    out.push_str(
        &output
            .endpoint_ids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    out
}

/// Encodes a refusal canonically.
pub fn encode_slide_group_refusal(refusal: &SlideGroupRefusal) -> String {
    format!("refused\t{}\n", refusal.code())
}

/// Runs the shared translation over encoded text.
pub fn translate_slide_group_text(text: &str) -> String {
    let Ok(input) = decode_slide_group_request(text) else {
        return "refused\tmalformed-encoding\n".to_string();
    };
    match translate_slide_group(&input) {
        Ok(output) => encode_slide_group_output(&output),
        Err(refusal) => encode_slide_group_refusal(&refusal),
    }
}

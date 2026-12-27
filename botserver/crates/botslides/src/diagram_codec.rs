//! Compact, dependency-free text codec for the shared process-diagram scene.
//! Native and browser worker exchange the same bounded `gb-diagram-v1` lines.

use super::diagram::{
    layout_process_graph, DiagramEdgeInput, DiagramError, DiagramNodeInput, DiagramScene, Port,
};

const HEADER: &str = "gb-diagram-v1";

fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_field(value: &str) -> Result<String, String> {
    let mut bytes: Vec<u8> = Vec::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            let mut buffer = [0u8; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        let missing = || "invalid escape".to_string();
        let high = u8::try_from(chars.next().ok_or_else(missing)?).map_err(|_| missing())?;
        let low = u8::try_from(chars.next().ok_or_else(missing)?).map_err(|_| missing())?;
        let pair = [high, low];
        let text = std::str::from_utf8(&pair).map_err(|_| missing())?;
        bytes.push(u8::from_str_radix(text, 16).map_err(|_| missing())?);
    }
    String::from_utf8(bytes).map_err(|_| "invalid escaped text".to_string())
}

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

fn parse_f64(value: &str) -> Result<f64, String> {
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

fn parse_opt_f64(value: &str) -> Result<Option<f64>, String> {
    if value.is_empty() {
        Ok(None)
    } else {
        Ok(Some(parse_f64(value)?))
    }
}

/// Encodes a process graph request for the browser worker / native parity test.
pub fn encode_diagram_request(nodes: &[DiagramNodeInput], edges: &[DiagramEdgeInput]) -> String {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    for node in nodes {
        out.push_str(&format!(
            "N\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            escape_field(&node.id),
            escape_field(&node.text),
            node.x.map(format_number).unwrap_or_default(),
            node.y.map(format_number).unwrap_or_default(),
            format_number(node.w),
            format_number(node.h),
            node.color
                .as_deref()
                .map(escape_field)
                .unwrap_or_default(),
            node.level
        ));
    }
    for edge in edges {
        out.push_str(&format!(
            "E\t{}\t{}\t{}\t{}\t{}\n",
            escape_field(&edge.id),
            escape_field(&edge.from),
            escape_field(&edge.to),
            edge.from_port
                .as_deref()
                .map(escape_field)
                .unwrap_or_default(),
            edge.to_port
                .as_deref()
                .map(escape_field)
                .unwrap_or_default()
        ));
    }
    out
}

/// Decodes a request produced by [`encode_diagram_request`].
pub fn decode_diagram_request(
    text: &str,
) -> Result<(Vec<DiagramNodeInput>, Vec<DiagramEdgeInput>), String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err("unsupported diagram protocol".to_string());
    }
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("N") => {
                if fields.len() != 9 {
                    return Err("malformed node row".to_string());
                }
                let level = fields[8]
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| "invalid node level".to_string())?;
                let color = if fields[7].is_empty() {
                    None
                } else {
                    Some(unescape_field(fields[7])?)
                };
                nodes.push(DiagramNodeInput {
                    id: unescape_field(fields[1])?,
                    text: unescape_field(fields[2])?,
                    x: parse_opt_f64(fields[3])?,
                    y: parse_opt_f64(fields[4])?,
                    w: parse_f64(fields[5])?,
                    h: parse_f64(fields[6])?,
                    color,
                    level,
                });
            }
            Some("E") => {
                if fields.len() != 6 {
                    return Err("malformed connector row".to_string());
                }
                let opt = |value: &str| -> Result<Option<String>, String> {
                    if value.is_empty() {
                        Ok(None)
                    } else {
                        Ok(Some(unescape_field(value)?))
                    }
                };
                edges.push(DiagramEdgeInput {
                    id: unescape_field(fields[1])?,
                    from: unescape_field(fields[2])?,
                    to: unescape_field(fields[3])?,
                    from_port: opt(fields[4])?,
                    to_port: opt(fields[5])?,
                });
            }
            _ => return Err("unknown diagram row".to_string()),
        }
    }
    Ok((nodes, edges))
}

fn port_str(port: Port) -> &'static str {
    port.as_str()
}

/// Encodes a successful deterministic scene canonically.
pub fn encode_diagram_scene(scene: &DiagramScene) -> String {
    let mut out = String::from("ok\n");
    for node in &scene.nodes {
        out.push_str(&format!(
            "N\t{}\t{}\t{}\t{}\t{}\n",
            escape_field(&node.id),
            format_number(node.x),
            format_number(node.y),
            format_number(node.w),
            format_number(node.h)
        ));
    }
    for edge in &scene.edges {
        let path: Vec<String> = edge
            .path
            .iter()
            .map(|(x, y)| format!("{},{}", format_number(*x), format_number(*y)))
            .collect();
        out.push_str(&format!(
            "E\t{}\t{}\t{}\t{}\t{}\t{}\n",
            escape_field(&edge.id),
            escape_field(&edge.from),
            escape_field(&edge.to),
            port_str(edge.from_port),
            port_str(edge.to_port),
            path.join(";")
        ));
    }
    out
}

/// Encodes a validation refusal canonically.
pub fn encode_diagram_refusal(error: &DiagramError) -> String {
    format!("refused\t{}\n", error.code())
}

/// Runs the shared layout over encoded text.
pub fn layout_process_graph_text(text: &str) -> String {
    let Ok((nodes, edges)) = decode_diagram_request(text) else {
        return "refused\tmalformed-encoding\n".to_string();
    };
    match layout_process_graph(&nodes, &edges) {
        Ok(scene) => encode_diagram_scene(&scene),
        Err(error) => encode_diagram_refusal(&error),
    }
}

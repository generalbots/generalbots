use super::shape::MAX_SHAPE_FONT_FAMILY_BYTES;
use super::{
    server_revalidate_response, BridgeEngine, BridgeEnvelope, BridgeError, BridgeOperation,
    BridgeOutcome, BridgeResponse, HostFocus, OpaqueId, SaveStatus, MAX_BRIDGE_MESSAGE_BYTES,
};

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn hex_decode(input: &str) -> Result<Vec<u8>, BridgeError> {
    if input.len() % 2 != 0 {
        return Err(BridgeError::MalformedEncoding);
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0usize;
    while index < bytes.len() {
        let high = hex_nibble(bytes[index])?;
        let low = hex_nibble(bytes[index + 1])?;
        out.push((high << 4) | low);
        index += 2;
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Result<u8, BridgeError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(BridgeError::MalformedEncoding),
    }
}

pub fn encode_envelope(envelope: &BridgeEnvelope) -> Vec<u8> {
    let mut lines = vec![
        "GBR1".to_string(),
        format!("version={}", envelope.protocol_version),
        format!("id={}", envelope.opaque_id.to_hex()),
        format!("revision={}", envelope.document_revision),
        format!("sequence={}", envelope.sequence),
        format!("budget={}", envelope.max_memory_bytes),
    ];
    match &envelope.operation {
        BridgeOperation::ApplyTextEdit {
            start_byte,
            end_byte,
            replacement,
            composition_id,
        } => {
            lines.push("op=edit".to_string());
            lines.push(format!("range={start_byte}:{end_byte}"));
            lines.push(format!("text={}", hex_encode(replacement.as_bytes())));
            if let Some(composition_id) = composition_id {
                lines.push(format!("composition={composition_id}"));
            }
        }
        BridgeOperation::Undo => lines.push("op=undo".to_string()),
        BridgeOperation::Rerender => lines.push("op=rerender".to_string()),
        BridgeOperation::Shape {
            font_family,
            font_size_milli_css_px,
            bold,
            italic,
            selection,
        } => {
            lines.push("op=shape".to_string());
            lines.push(format!("font={}", hex_encode(font_family.as_bytes())));
            lines.push(format!("size_milli={font_size_milli_css_px}"));
            lines.push(format!("bold={}", u8::from(*bold)));
            lines.push(format!("italic={}", u8::from(*italic)));
            if let Some((start, end)) = selection {
                lines.push(format!("selection={start}:{end}"));
            }
        }
    }
    lines.join("\n").into_bytes()
}

pub fn decode_envelope(input: &[u8]) -> Result<BridgeEnvelope, BridgeError> {
    if input.len() > MAX_BRIDGE_MESSAGE_BYTES {
        return Err(BridgeError::TooLarge);
    }
    let text = std::str::from_utf8(input).map_err(|_| BridgeError::MalformedEncoding)?;
    let mut lines = text.split('\n');
    if lines.next() != Some("GBR1") {
        return Err(BridgeError::MalformedEncoding);
    }
    let version = parse_prefixed_u64(lines.next(), "version=")?;
    let version = u32::try_from(version).map_err(|_| BridgeError::MalformedEncoding)?;
    let id_line = lines.next().and_then(|line| line.strip_prefix("id=")).ok_or(BridgeError::MalformedEncoding)?;
    let opaque_id = OpaqueId::from_hex(id_line)?;
    let revision = parse_prefixed_u64(lines.next(), "revision=")?;
    let sequence = parse_prefixed_u64(lines.next(), "sequence=")?;
    let budget = parse_prefixed_usize(lines.next(), "budget=")?;
    let operation_line = lines.next().ok_or(BridgeError::MalformedEncoding)?;
    let operation = match operation_line {
        "op=undo" => BridgeOperation::Undo,
        "op=rerender" => BridgeOperation::Rerender,
        "op=edit" => {
            let range = lines.next().and_then(|line| line.strip_prefix("range=")).ok_or(BridgeError::MalformedEncoding)?;
            let (start, end) = parse_range(range)?;
            let replacement_hex = lines
                .next()
                .and_then(|line| line.strip_prefix("text="))
                .ok_or(BridgeError::MalformedEncoding)?;
            let replacement_bytes = hex_decode(replacement_hex)?;
            let replacement = String::from_utf8(replacement_bytes).map_err(|_| BridgeError::MalformedEncoding)?;
            let composition_id = match lines.next() {
                Some(line) => {
                    let value = line
                        .strip_prefix("composition=")
                        .ok_or(BridgeError::MalformedEncoding)?;
                    Some(value.parse::<u64>().map_err(|_| BridgeError::MalformedEncoding)?)
                }
                None => None,
            };
            BridgeOperation::ApplyTextEdit {
                start_byte: start,
                end_byte: end,
                replacement,
                composition_id,
            }
        }
        "op=shape" => {
            let font_hex = lines
                .next()
                .and_then(|line| line.strip_prefix("font="))
                .ok_or(BridgeError::MalformedEncoding)?;
            let font_bytes = hex_decode(font_hex)?;
            if font_bytes.len() > MAX_SHAPE_FONT_FAMILY_BYTES {
                return Err(BridgeError::TooLarge);
            }
            let font_family =
                String::from_utf8(font_bytes).map_err(|_| BridgeError::MalformedEncoding)?;
            let size_line = parse_prefixed_u64(lines.next(), "size_milli=")?;
            let font_size_milli_css_px =
                u32::try_from(size_line).map_err(|_| BridgeError::MalformedEncoding)?;
            let bold = parse_bool_line(lines.next(), "bold=")?;
            let italic = parse_bool_line(lines.next(), "italic=")?;
            let selection = match lines.next() {
                Some(line) => {
                    let raw = line
                        .strip_prefix("selection=")
                        .ok_or(BridgeError::MalformedEncoding)?;
                    Some(parse_range(raw)?)
                }
                None => None,
            };
            BridgeOperation::Shape {
                font_family,
                font_size_milli_css_px,
                bold,
                italic,
                selection,
            }
        }
        _ => return Err(BridgeError::UnsupportedOperation),
    };
    if lines.next().is_some() {
        return Err(BridgeError::MalformedEncoding);
    }
    Ok(BridgeEnvelope {
        protocol_version: version,
        opaque_id,
        document_revision: revision,
        sequence,
        max_memory_bytes: budget,
        operation,
    })
}

fn parse_prefixed_u64<'a>(line: Option<&'a str>, prefix: &str) -> Result<u64, BridgeError> {
    let value = line
        .and_then(|line| line.strip_prefix(prefix))
        .ok_or(BridgeError::MalformedEncoding)?;
    value.parse::<u64>().map_err(|_| BridgeError::MalformedEncoding)
}

fn parse_prefixed_usize<'a>(line: Option<&'a str>, prefix: &str) -> Result<usize, BridgeError> {
    let value = line
        .and_then(|line| line.strip_prefix(prefix))
        .ok_or(BridgeError::MalformedEncoding)?;
    value.parse::<usize>().map_err(|_| BridgeError::MalformedEncoding)
}

fn parse_bool_line(line: Option<&str>, prefix: &str) -> Result<bool, BridgeError> {
    let value = line
        .and_then(|line| line.strip_prefix(prefix))
        .ok_or(BridgeError::MalformedEncoding)?;
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(BridgeError::MalformedEncoding),
    }
}

fn parse_range(value: &str) -> Result<(usize, usize), BridgeError> {
    let (left, right) = value.split_once(':').ok_or(BridgeError::MalformedEncoding)?;
    let start = left.parse::<usize>().map_err(|_| BridgeError::MalformedEncoding)?;
    let end = right.parse::<usize>().map_err(|_| BridgeError::MalformedEncoding)?;
    Ok((start, end))
}

pub fn normalize_response(response: &BridgeResponse) -> String {
    let outcome = match &response.outcome {
        BridgeOutcome::Applied { changed } => format!("applied:{changed}"),
        BridgeOutcome::Rendered { glyph_count } => format!("rendered:{glyph_count}"),
        BridgeOutcome::Shaped { .. } => match &response.shaping {
            Some(report) => format!("shaped:{}", report.encode()),
            None => "shaped:missing".to_string(),
        },
        BridgeOutcome::Duplicate { already_applied } => format!("duplicate:{already_applied}"),
        BridgeOutcome::DuplicateComposition { composition_id } => format!("duplicate-composition:{composition_id}"),
        BridgeOutcome::Cancelled => "cancelled".to_string(),
        BridgeOutcome::Rejected(error) => format!("rejected:{}", error.code()),
    };
    let save = match response.save_status {
        SaveStatus::NotSaved => "not-saved",
        SaveStatus::SavedVerified { .. } => "saved-verified",
    };
    format!(
        "GBR1|id={}|seq={}|rev={}|outcome={}|save={}|focus={}:{}-{}:{}|text={}",
        response.opaque_id.to_hex(),
        response.sequence,
        response.document_revision,
        outcome,
        save,
        response.host_focus.node_id,
        response.host_focus.selection_start,
        response.host_focus.selection_end,
        response.host_focus.ime_composing,
        hex_encode(response.text.as_bytes())
    )
}

pub fn process_bridge_request_bytes(
    engine: &mut BridgeEngine,
    input: &[u8],
    host_focus: HostFocus,
) -> Result<BridgeResponse, BridgeError> {
    if input.len() > MAX_BRIDGE_MESSAGE_BYTES {
        return Err(BridgeError::TooLarge);
    }
    let envelope = decode_envelope(input)?;
    Ok(engine.process(&envelope, host_focus))
}

/// Deterministic fixture shared by native tests and the WASM ABI test.
pub fn parity_fixture_request() -> Vec<u8> {
    encode_envelope(&BridgeEnvelope::new(
        OpaqueId([7u8; 16]),
        0,
        1,
        BridgeOperation::ApplyTextEdit {
            start_byte: 0,
            end_byte: 5,
            replacement: "Final".to_string(),
            composition_id: Some(42),
        },
    ))
}

pub fn run_parity_fixture() -> Result<String, BridgeError> {
    let input = parity_fixture_request();
    let envelope = decode_envelope(&input)?;
    let audit_focus = HostFocus {
        node_id: 9,
        selection_start: 0,
        selection_end: 5,
        ime_composing: false,
    };
    let mut engine = BridgeEngine::new("Draft", 0);
    let response = process_bridge_request_bytes(&mut engine, &input, audit_focus)?;
    server_revalidate_response("Draft", &envelope, &response)?;
    Ok(normalize_response(&response))
}

//! Bounded, deterministic text-shaping parity CLI for R02 (#4710).
//!
//! The standalone botcheck workspace must not gain a dependency or lockfile
//! change, so this module includes the pure-Rust botooxml text module by path
//! and calls the exact same `shape_text` API used by the server and WASM core.

#[path = "../../../../../botserver/crates/botooxml/src/text.rs"]
mod botooxml_text;

use self::botooxml_text::{
    shape_text, FontRegistry, Script, ShapingError, ShapingWarning, TextDirection, TextStyle,
    MAX_FONT_SIZE_CSS_PX, MAX_TEXT_BYTES,
};
use serde_json::{json, Value};

pub const SCHEMA: &str = "office-shape-text-v1";
pub const EXIT_OK: i32 = 0;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_REFUSED: i32 = 3;
pub const MAX_CLI_TEXT_BYTES: usize = 65_536;
const USAGE: &str = "usage: office_shape_text (--text TEXT | --text-hex HEX) [--font FAMILY] [--size CSS_PX] [--bold] [--italic] [--selection START:END]";

struct Options {
    text: String,
    font_family: String,
    font_size_css_px: f64,
    bold: bool,
    italic: bool,
    selection: Option<(usize, usize)>,
}

fn refusal(code: i32, error: &str) -> (i32, String) {
    let value = json!({"ok": false, "schema": SCHEMA, "error": error});
    (code, value.to_string())
}

fn usage_refusal(error: &str) -> (i32, String) {
    refusal(EXIT_USAGE, error)
}

fn refused_shaping(error: &str) -> (i32, String) {
    refusal(EXIT_REFUSED, error)
}

fn hex_decode(input: &str) -> Result<Vec<u8>, ()> {
    if input.len() % 2 != 0 {
        return Err(());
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

fn hex_nibble(byte: u8) -> Result<u8, ()> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(()),
    }
}

fn flag_value(
    args: &[String],
    index: &mut usize,
    inline: &Option<String>,
) -> Result<String, (i32, String)> {
    if let Some(value) = inline {
        return Ok(value.clone());
    }
    if *index + 1 >= args.len() {
        return Err(usage_refusal("missing-value"));
    }
    *index += 1;
    Ok(args[*index].clone())
}

fn parse_options(args: &[String]) -> Result<Result<Options, String>, (i32, String)> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Err(USAGE.to_string()));
    }
    let mut text: Option<String> = None;
    let mut text_hex: Option<String> = None;
    let mut font_family = "Helvetica".to_string();
    let mut font_size_css_px = 12.0f64;
    let mut bold = false;
    let mut italic = false;
    let mut selection: Option<(usize, usize)> = None;
    let mut index = 0usize;
    while index < args.len() {
        let raw = &args[index];
        let (flag, inline) = match raw.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (raw.as_str(), None),
        };
        match flag {
            "--text" => text = Some(flag_value(args, &mut index, &inline)?),
            "--text-hex" => text_hex = Some(flag_value(args, &mut index, &inline)?),
            "--font" => font_family = flag_value(args, &mut index, &inline)?,
            "--size" => {
                let value = flag_value(args, &mut index, &inline)?;
                match value.parse::<f64>() {
                    Ok(parsed) => font_size_css_px = parsed,
                    Err(_) => return Err(usage_refusal("invalid-size-argument")),
                }
            }
            "--bold" => bold = true,
            "--italic" => italic = true,
            "--selection" => {
                let value = flag_value(args, &mut index, &inline)?;
                let (start, end) = match value.split_once(':') {
                    Some((left, right)) => match (left.parse::<usize>(), right.parse::<usize>()) {
                        (Ok(start), Ok(end)) => (start, end),
                        _ => return Err(usage_refusal("invalid-selection-argument")),
                    },
                    None => return Err(usage_refusal("invalid-selection-argument")),
                };
                selection = Some((start, end));
            }
            other => return Err(usage_refusal(&format!("unrecognized-argument:{other}"))),
        }
        index += 1;
    }
    if text.is_some() == text_hex.is_some() {
        return Err(usage_refusal("missing-or-conflicting-text"));
    }
    let text = match (text, text_hex) {
        (Some(text), None) => text,
        (None, Some(encoded)) => {
            let bytes = match hex_decode(&encoded) {
                Ok(bytes) => bytes,
                Err(()) => return Err(usage_refusal("malformed-hex")),
            };
            match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => return Err(usage_refusal("invalid-utf8")),
            }
        }
        _ => return Err(usage_refusal("missing-or-conflicting-text")),
    };
    Ok(Ok(Options {
        text,
        font_family,
        font_size_css_px,
        bold,
        italic,
        selection,
    }))
}

fn direction_name(direction: TextDirection) -> &'static str {
    match direction {
        TextDirection::Ltr => "ltr",
        TextDirection::Rtl => "rtl",
    }
}

fn script_name(script: Script) -> &'static str {
    match script {
        Script::Latin => "latin",
        Script::Arabic => "arabic",
        Script::Hebrew => "hebrew",
        Script::Cjk => "cjk",
        Script::Emoji => "emoji",
        Script::Common => "common",
    }
}

fn warning_json(warning: &ShapingWarning) -> Value {
    match warning {
        ShapingWarning::MissingFont { requested, used } => json!({
            "code": "missing-font",
            "requested": requested,
            "used": used,
        }),
        ShapingWarning::UnsupportedShaping { script, approximation } => json!({
            "code": "unsupported-shaping",
            "script": script_name(*script),
            "approximation": approximation,
        }),
        ShapingWarning::UnknownGlyph { cluster_byte_offset, replacement_advance_css_px } => json!({
            "code": "unknown-glyph",
            "cluster_byte_offset": cluster_byte_offset,
            "replacement_advance_css_px": replacement_advance_css_px,
        }),
        ShapingWarning::DirectionalApproximation { mixed_rtl_numbers } => json!({
            "code": "directional-approximation",
            "mixed_rtl_numbers": mixed_rtl_numbers,
        }),
    }
}

fn execute(options: Options) -> (i32, String) {
    if options.text.len() > MAX_CLI_TEXT_BYTES || options.text.len() > MAX_TEXT_BYTES {
        return refused_shaping("too-large");
    }
    if !options.font_size_css_px.is_finite()
        || options.font_size_css_px <= 0.0
        || options.font_size_css_px > MAX_FONT_SIZE_CSS_PX
    {
        return refused_shaping("invalid-size");
    }
    let style = TextStyle {
        font_family: options.font_family,
        font_size_css_px: options.font_size_css_px,
        bold: options.bold,
        italic: options.italic,
    };
    let registry = FontRegistry::pinned_defaults();
    let shaped = match shape_text(&options.text, &style, &registry) {
        Ok(shaped) => shaped,
        Err(ShapingError::InvalidSize) => return refused_shaping("invalid-size"),
        Err(ShapingError::TooLarge) => return refused_shaping("too-large"),
        Err(ShapingError::InvalidRange) => return refused_shaping("invalid-selection"),
    };
    let glyphs: Vec<Value> = shaped
        .glyphs
        .iter()
        .map(|glyph| {
            let cluster = shaped.cluster_for_byte(glyph.cluster_byte_offset as usize);
            json!({
                "glyph_index": glyph.glyph_index,
                "cluster_byte_offset": glyph.cluster_byte_offset,
                "cluster_start_byte": cluster.map(|entry| entry.start_byte),
                "cluster_end_byte": cluster.map(|entry| entry.end_byte),
                "x_css_px": glyph.x_css_px,
                "advance_css_px": glyph.advance_css_px,
                "y_offset_css_px": glyph.y_offset_css_px,
            })
        })
        .collect();
    let clusters: Vec<Value> = shaped
        .clusters
        .iter()
        .map(|cluster| {
            json!({
                "start_byte": cluster.start_byte,
                "end_byte": cluster.end_byte,
                "glyph_start": cluster.glyph_start,
                "glyph_end": cluster.glyph_end,
                "x_css_px": cluster.x_css_px,
                "advance_css_px": cluster.advance_css_px,
                "is_rtl": cluster.is_rtl,
                "script": script_name(cluster.script),
            })
        })
        .collect();
    let cursor_stops: Vec<Value> = shaped
        .cursor_stops
        .iter()
        .map(|stop| json!({"byte_offset": stop.byte_offset, "x_css_px": stop.x_css_px}))
        .collect();
    let selection = match options.selection {
        Some((start, end)) => match shaped.selection_range(start, end) {
            Ok(range) => json!({
                "start_byte": range.start_byte,
                "end_byte": range.end_byte,
                "x_css_px": range.x_css_px,
                "width_css_px": range.width_css_px,
                "is_rtl": range.is_rtl,
            }),
            Err(_) => return refused_shaping("invalid-selection"),
        },
        None => Value::Null,
    };
    let warnings: Vec<Value> = shaped.warnings.iter().map(warning_json).collect();
    let value = json!({
        "ok": true,
        "schema": SCHEMA,
        "metrics_version": shaped.metrics.metrics_version,
        "text": shaped.text,
        "direction": direction_name(shaped.direction),
        "script": script_name(shaped.script),
        "font_family": shaped.font_family,
        "font_size_css_px": style.font_size_css_px,
        "bold": style.bold,
        "italic": style.italic,
        "glyph_count": shaped.glyphs.len(),
        "cluster_count": shaped.clusters.len(),
        "advance_css_px": shaped.advance_css_px,
        "line_height_css_px": shaped.metrics.line_height_css_px,
        "glyphs": glyphs,
        "clusters": clusters,
        "cursor_stops": cursor_stops,
        "selection": selection,
        "break_opportunities": shaped.break_opportunities,
        "warnings": warnings,
    });
    (EXIT_OK, value.to_string())
}

pub fn evaluate(args: &[String]) -> (i32, String) {
    match parse_options(args) {
        Ok(Ok(options)) => execute(options),
        Ok(Err(usage)) => {
            let value = json!({"ok": true, "schema": SCHEMA, "usage": usage});
            (EXIT_OK, value.to_string())
        }
        Err(result) => result,
    }
}

pub fn cli(args: &[String]) -> i32 {
    let (code, line) = evaluate(args);
    println!("{line}");
    code
}

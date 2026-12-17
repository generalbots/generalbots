//! Rust port of botui/ui/suite/tests/3467_canvas_storage_test.js.
//!
//! Drives the Rust reimplementation of 00_draw_codec.js (t3467_canvas_codec)
//! with the same v2 fixture, special-number/unknown-key round trip, measured
//! compaction, 64-element board and SQL migration assertions.

use super::common::{check, repo_file, suite_file};
use super::t3467_canvas_codec::{
    decode_document, decode_element, encode_document, encode_element, json_stringify, measure, nan,
    neg_inf, neg_zero, num, pos_inf, same_value, type_codes, JVal, Num,
};

fn obj(entries: Vec<(&str, JVal)>) -> JVal {
    JVal::object(entries)
}

fn s(value: &str) -> JVal {
    JVal::Str(value.to_string())
}

fn legacy_fixture() -> (JVal, f64) {
    let high_precision = 0.1 + 0.2;
    let rectangle = obj(vec![
        ("id", s("rect-1")),
        ("type", s("rectangle")),
        ("x", num(high_precision)),
        ("y", num(1.0 / 3.0)),
        ("width", num(std::f64::consts::PI)),
        ("height", num(1e-300)),
        ("stroke", s("#101828")),
        ("fill", s("#ffffff")),
        ("strokeWidth", num(0.5)),
        ("rotation", num(123.45678901234567)),
        ("opacity", num(0.30000000000000004)),
        ("layer", s("layer_1")),
        ("custom", obj(vec![("keep", JVal::Bool(true)), ("nested", JVal::Arr(vec![num(1.0), num(2.0), num(3.0)]))])),
    ]);
    let line = obj(vec![
        ("id", s("line-1")),
        ("type", s("line")),
        ("x", num(1.0)),
        ("y", num(2.0)),
        ("width", num(3.0)),
        ("height", num(4.0)),
        ("x1", neg_zero()),
        ("y1", pos_inf()),
        ("x2", nan()),
        ("y2", neg_inf()),
        ("stroke", s("#000000")),
        ("strokeWidth", num(2.0)),
    ]);
    let text = obj(vec![
        ("id", num(1700000000000.0)),
        ("type", s("text")),
        ("x", num(5.0)),
        ("y", num(6.0)),
        ("width", num(300.0)),
        ("height", num(25.2)),
        ("fontSize", num(18.0)),
        ("text", s("Olá\nsecond line — 100%")),
        ("stroke", s("#111111")),
        ("imgSrc", s("data:image/png;base64,AAAA")),
    ]);
    let path = obj(vec![
        ("id", s("path-1")),
        ("type", s("pencil")),
        ("x", num(0.0)),
        ("y", num(0.0)),
        ("width", num(10.0)),
        ("height", num(10.0)),
        ("stroke", s("#222222")),
        ("strokeWidth", num(3.0)),
        ("points", JVal::Arr(vec![
            obj(vec![("x", num(0.1)), ("y", num(0.2))]),
            obj(vec![("x", num(0.30000000000000004)), ("y", num(4.0 / 7.0))]),
            obj(vec![("x", neg_zero()), ("y", num(1e-300))]),
        ])),
    ]);
    let unknown = obj(vec![
        ("id", s("unknown-1")),
        ("type", s("callout")),
        ("x", num(1.0)),
        ("y", num(2.0)),
        ("width", num(3.0)),
        ("height", num(4.0)),
        ("fill", s("#fef3c7")),
    ]);
    let generated = obj(vec![("svg", s("<svg><rect/></svg>"))]);
    let legacy = obj(vec![
        ("kind", s("canvas-draw")),
        ("version", num(2.0)),
        ("title", s("Quarterly board")),
        ("elements", JVal::Arr(vec![rectangle, line, text, path, unknown])),
        ("connectors", JVal::Arr(vec![obj(vec![("from", s("rect-1")), ("to", s("line-1"))])])),
        ("generated", generated),
        ("createdBy", s("tester")),
    ]);
    (legacy, high_precision)
}

static EMPTY_ELEMENTS: Vec<JVal> = Vec::new();

fn elements_of(doc: &JVal) -> &Vec<JVal> {
    match doc.get("elements").and_then(JVal::as_arr) {
        Some(value) => value,
        None => {
            assert!(false, "document has elements");
            &EMPTY_ELEMENTS
        }
    }
}

#[test]
fn issue_3467_stable_type_codes() {
    let codes: std::collections::HashMap<&str, i64> = type_codes().into_iter().collect();
    for (label, code) in type_codes() {
        check(
            codes.get(label) == Some(&code),
            &format!("{label} -> {code}"),
        );
        let source = obj(vec![
            ("id", num(1.0)),
            ("type", s(label)),
            ("x", num(0.0)),
            ("y", num(0.0)),
            ("width", num(1.0)),
            ("height", num(1.0)),
        ]);
        let stored = encode_element(&source);
        check(same_value(stored.get("t").unwrap_or(&JVal::Null), &num(code as f64)),
            &format!("{label} must store code {code}"));
        let decoded = decode_element(&stored);
        check(
            decoded.get("type").and_then(JVal::as_str) == Some(label),
            &format!("code {code} -> {label}"),
        );
    }
}

#[test]
fn issue_3467_v2_load_and_lossless_roundtrip() {
    let source = suite_file("canvas/modules/00_draw_codec.js");
    for needle in [
        "root.GBCanvasDrawCodec = {",
        "version: 3,",
        "encodeElement: encodeElement,",
        "decodeElement: decodeElement,",
        "encodeDocument: encodeDocument,",
        "decodeDocument: decodeDocument,",
        "measure: measure,",
        "\"~-0\": -0,",
        "\"~nan\": NaN,",
        "\"~inf\": Infinity,",
        "\"~-inf\": -Infinity,",
    ] {
        check(source.contains(needle), &format!("00_draw_codec.js lost contract: {needle}"));
    }

    let (legacy, high_precision) = legacy_fixture();
    let legacy_text = json_stringify(&legacy);
    let from_legacy = match decode_document(&legacy_text) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "v2 decode failed: {error}");
            return;
        }
    };
    check(
        same_value(from_legacy.get("version").unwrap_or(&JVal::Null), &num(3.0)),
        "v2 document loads as version 3",
    );
    check(
        json_stringify(from_legacy.get("elements").unwrap_or(&JVal::Null))
            == json_stringify(legacy.get("elements").unwrap_or(&JVal::Null)),
        "v2 elements load unchanged",
    );
    check(
        same_value(
            from_legacy.get("connectors").unwrap_or(&JVal::Null),
            legacy.get("connectors").unwrap_or(&JVal::Null),
        ),
        "connectors must survive v2 load",
    );
    check(
        same_value(
            from_legacy.get("generated").unwrap_or(&JVal::Null),
            legacy.get("generated").unwrap_or(&JVal::Null),
        ),
        "generated background must survive v2 load",
    );
    check(
        from_legacy.get("createdBy").and_then(JVal::as_str) == Some("tester"),
        "unknown document fields survive v2 load",
    );

    let encoded = encode_document(&legacy);
    check(same_value(encoded.get("version").unwrap_or(&JVal::Null), &num(3.0)), "encode writes version 3");
    let encoded_elements = elements_of(&encoded);
    let first = &encoded_elements[0];
    check(same_value(first.get("t").unwrap_or(&JVal::Null), &num(1.0)), "rectangle stores code 1");
    check(
        same_value(first.get("x").unwrap_or(&JVal::Null), &num(high_precision)),
        "high precision x is untouched",
    );
    check(
        same_value(first.get("w").unwrap_or(&JVal::Null), &num(std::f64::consts::PI)),
        "width is compacted to w without rounding",
    );
    check(!first.has("width"), "long width key is not emitted");
    let expected_custom = obj(vec![
        ("custom", obj(vec![("keep", JVal::Bool(true)), ("nested", JVal::Arr(vec![num(1.0), num(2.0), num(3.0)]))])),
    ]);
    check(
        same_value(first.get("$x").unwrap_or(&JVal::Null), &expected_custom),
        "unknown element keys are stored under $x",
    );
    check(!encoded_elements[1].has("p"), "line without points has no p field");
    let expected_points = JVal::Arr(vec![
        num(0.1),
        num(0.2),
        num(0.30000000000000004),
        num(4.0 / 7.0),
        s("~-0"),
        num(1e-300),
    ]);
    check(
        same_value(encoded_elements[3].get("p").unwrap_or(&JVal::Null), &expected_points),
        "points compact to flat pairs with special-number sentinels",
    );
    check(
        same_value(encoded_elements[4].get("t").unwrap_or(&JVal::Null), &num(0.0)),
        "unknown element type stores code 0",
    );
    check(
        encoded_elements[4].get("$t").and_then(JVal::as_str) == Some("callout"),
        "unknown element type keeps its original label",
    );
    check(!encoded.has("createdBy"), "document extras leave the top level");
    let expected_doc_extras = obj(vec![("createdBy", s("tester"))]);
    check(
        same_value(encoded.get("$x").unwrap_or(&JVal::Null), &expected_doc_extras),
        "document extras are stored under $x",
    );

    let round_trip = match decode_document(&json_stringify(&encoded)) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "v3 decode failed: {error}");
            return;
        }
    };
    check(
        same_value(
            round_trip.get("elements").unwrap_or(&JVal::Null),
            legacy.get("elements").unwrap_or(&JVal::Null),
        ),
        "encode/decode must keep every value including -0, NaN and infinities",
    );
    check(
        same_value(
            round_trip.get("connectors").unwrap_or(&JVal::Null),
            legacy.get("connectors").unwrap_or(&JVal::Null),
        ),
        "connectors round-trip",
    );
    check(
        same_value(
            round_trip.get("generated").unwrap_or(&JVal::Null),
            legacy.get("generated").unwrap_or(&JVal::Null),
        ),
        "generated background round-trips",
    );
    check(
        round_trip.get("createdBy").and_then(JVal::as_str) == Some("tester"),
        "createdBy round-trips from $x",
    );
    let encoded_again = encode_document(&round_trip);
    check(
        json_stringify(&encoded_again) == json_stringify(&encoded),
        "compaction is idempotent",
    );

    let measured = measure(&legacy);
    check(measured.after < measured.before, "v3 must be smaller than v2");
    let mut board_elements = Vec::new();
    for index in 0..64usize {
        let base = &legacy_elements_of(&legacy)[index % 4];
        let mut clone = base.clone();
        let kind = clone.get("type").and_then(JVal::as_str).unwrap_or("").to_string();
        let x = number_at(base.get("x")) + index as f64;
        let y = number_at(base.get("y")) + index as f64;
        clone.set("id", s(&format!("{kind}-{index}")));
        clone.set("x", num(x));
        clone.set("y", num(y));
        board_elements.push(clone);
    }
    let board = obj(vec![
        ("kind", s("canvas-draw")),
        ("version", num(2.0)),
        ("title", s("64-element board")),
        ("elements", JVal::Arr(board_elements)),
    ]);
    let board_measured = measure(&board);
    let per_element = ((board_measured.saved as f64 / 64.0) * 100.0).round() / 100.0;
    println!(
        "#3467 canvas storage: sample before={}B after={}B saved={}B ({}%)",
        measured.before, measured.after, measured.saved, measured.percent
    );
    println!(
        "#3467 canvas storage: 64 elements before={}B after={}B saved={}B ({}%, {}B/element)",
        board_measured.before,
        board_measured.after,
        board_measured.saved,
        board_measured.percent,
        per_element
    );
    check(board_measured.after < board_measured.before, "64-element board is smaller in v3");
}

fn legacy_elements_of(doc: &JVal) -> &Vec<JVal> {
    elements_of(doc)
}

fn number_at(value: Option<&JVal>) -> f64 {
    match value {
        Some(JVal::Num(Num::Fin(number))) => *number,
        Some(JVal::Num(Num::NegZero)) => 0.0,
        _ => 0.0,
    }
}

#[test]
fn issue_3467_migration_is_reversible() {
    let dir = "botserver/migrations/6.9.46-canvas-element-storage";
    let up = repo_file(&format!("{dir}/up.sql"));
    let down = repo_file(&format!("{dir}/down.sql"));
    let property_keys = [
        ("fill_color", "$f"),
        ("stroke_color", "$s"),
        ("stroke_width", "$w"),
        ("opacity", "$o"),
        ("text", "$t"),
        ("font_size", "$z"),
        ("font_family", "$ff"),
        ("text_align", "$ta"),
        ("image_url", "$i"),
        ("path_data", "$p"),
        ("corner_radius", "$r"),
        ("start_arrow", "$sa"),
        ("end_arrow", "$ea"),
    ];
    for (long, short) in property_keys {
        check(
            up.contains(format!("WHEN '{long}' THEN '{short}'").as_str()),
            &format!("{long} compacted in the up migration"),
        );
        check(
            down.contains(format!("WHEN '{short}' THEN '{long}'").as_str()),
            &format!("{short} restored in the down migration"),
        );
    }
    check(
        up.contains("jsonb_set(properties, '{$type}', to_jsonb(element_type), true)"),
        "the up migration preserves an unknown/original element label",
    );
    check(
        up.contains("element_type NOT IN ("),
        "only values the enum knows are replaced without a preserved label",
    );
    for label in [
        "Rectangle", "Ellipse", "Line", "Arrow", "Freehand", "Text", "Image",
        "Sticky", "Polygon", "Triangle", "Diamond", "Star",
    ] {
        check(
            down.contains(format!("COALESCE(properties->>'$type', '{label}')").as_str()),
            &format!("{label} rollback prefers the original spelling"),
        );
    }
    check(
        up.contains("ALTER TABLE canvas_elements")
            && up.contains("ALTER COLUMN element_type TYPE SMALLINT"),
        "the canvas element type is stored as a smallint",
    );
    check(
        down.contains("ALTER COLUMN element_type TYPE VARCHAR(255)"),
        "the down migration restores the documented varchar",
    );
    for column in ["x", "y", "width", "height", "rotation", "position_x", "position_y"] {
        let clause = format!("ALTER COLUMN {column}");
        check(!up.contains(clause.as_str()), &format!("{column} geometry keeps its type in the up migration"));
        check(!down.contains(clause.as_str()), &format!("{column} geometry keeps its type in the down migration"));
    }
    check(
        !up.contains("TYPE DOUBLE PRECISION") && !down.contains("TYPE DOUBLE PRECISION"),
        "no geometry is cast to or from DOUBLE PRECISION",
    );
    check(
        !up.contains("TYPE NUMERIC") && !down.contains("TYPE NUMERIC"),
        "no NUMERIC scale is redefined",
    );
}

use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn cell(value: &str, extra: Option<Value>) -> Value {
    let mut cell = json!({"value": value, "formula": null});
    if let Some(Value::Object(extra)) = extra {
        if let Some(object) = cell.as_object_mut() {
            for (key, value) in extra {
                object.insert(key, value);
            }
        }
    }
    cell
}

pub fn fixture() -> Value {
    let mut input_data = BTreeMap::new();
    input_data.insert(
        "0,0".to_string(),
        cell("1", Some(json!({"style": {"bold": true}}))),
    );
    input_data.insert("0,1".to_string(), cell("2", None));
    input_data.insert("1,0".to_string(), cell("3", None));
    input_data.insert("1,1".to_string(), cell("4", None));
    input_data.insert("2,0".to_string(), cell("seed-a", None));

    let mut summary_data = BTreeMap::new();
    summary_data.insert("0,0".to_string(), cell("10", None));
    summary_data.insert("0,1".to_string(), cell("=A1*2", None));

    let to_value = |map: BTreeMap<String, Value>| Value::Object(map.into_iter().collect());
    json!({
        "id": "wb-3705-five-editors",
        "name": "Five editors",
        "owner_id": "owner-3705",
        "acl": {
            "owner-3705": "owner",
            "alice-3705": "editor",
            "bob-3705": "editor",
            "carol-3705": "editor",
            "dave-3705": "editor",
            "erin-3705": "editor"
        },
        "worksheets": [
            {"name": "Inputs", "data": to_value(input_data)},
            {"name": "Summary", "data": to_value(summary_data)}
        ],
        "comments": [{"id": "c1", "worksheet": 0, "row": 0, "col": 0, "text": "seed comment"}],
        "import_identity": {"bucket": "fixture", "path": "five-editors.xlsx", "bytes": 2048}
    })
}

fn cell_sort_key(key: &str) -> (i64, i64) {
    let mut parts = key.split(',');
    let row = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let col = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (row, col)
}

pub fn normalize_workbook(workbook: &Value) -> Value {
    let empty = Vec::new();
    let worksheets = workbook
        .get("worksheets")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let normalized_worksheets: Vec<Value> = worksheets
        .iter()
        .map(|worksheet| {
            let data = worksheet
                .get("data")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let mut keys: Vec<String> = data.keys().cloned().collect();
            keys.sort_by(|left, right| cell_sort_key(left).cmp(&cell_sort_key(right)));
            let cells: Vec<Value> = keys
                .iter()
                .map(|key| {
                    let item = data.get(key).cloned().unwrap_or_else(|| json!({}));
                    let value = match item.get("value") {
                        None | Some(Value::Null) => String::new(),
                        Some(Value::String(text)) => text.clone(),
                        Some(other) => other.to_string(),
                    };
                    let formula = item
                        .get("formula")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let style = item.get("style").cloned().unwrap_or(Value::Null);
                    let format = item.get("format").cloned().unwrap_or(Value::Null);
                    let note = item.get("note").cloned().unwrap_or(Value::Null);
                    json!([key, value, formula, style, format, note])
                })
                .collect();
            json!({
                "name": worksheet.get("name").cloned().unwrap_or(Value::Null),
                "cells": cells,
            })
        })
        .collect();

    let mut comments = workbook
        .get("comments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    comments.sort_by(|left, right| {
        let a = left.get("id").and_then(Value::as_str).unwrap_or("");
        let b = right.get("id").and_then(Value::as_str).unwrap_or("");
        a.cmp(b)
    });

    json!({
        "id": workbook.get("id").cloned().unwrap_or(Value::Null),
        "name": workbook.get("name").cloned().unwrap_or(Value::Null),
        "worksheets": normalized_worksheets,
        "comments": comments,
        "import_identity": workbook.get("import_identity").cloned().unwrap_or(Value::Null),
    })
}

pub fn sha256_hex(input: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
        0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
        0x1f83d9ab, 0x5be0cd19,
    ];
    let mut data = input.to_vec();
    let bit_length = (data.len() as u64) * 8;
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_length.to_be_bytes());
    for chunk in data.chunks(64) {
        let mut w = [0u32; 64];
        for (index, slot) in w.iter_mut().take(16).enumerate() {
            let at = index * 4;
            *slot = u32::from_be_bytes([
                chunk[at],
                chunk[at + 1],
                chunk[at + 2],
                chunk[at + 3],
            ]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

pub fn normalized_hash(workbook: &Value) -> String {
    let normalized = normalize_workbook(workbook);
    let text = serde_json::to_string(&normalized).unwrap_or_default();
    sha256_hex(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::require_text;

    #[test]
    fn fixture_normalization_sorts_cells_and_keeps_identity_style_comments() {
        let source = crate::support::suite("tests/issue_3705_five_editor_harness.js");
        for marker in ["normalizeWorkbook", "normalizedHash", "fixture", "createEnvironment"] {
            require_text(&source, marker, "harness exports");
        }
        let seed = fixture();
        assert_eq!(seed["id"], "wb-3705-five-editors");
        assert_eq!(seed["comments"][0]["text"], "seed comment");
        let normalized = normalize_workbook(&seed);
        let cells = normalized["worksheets"][0]["cells"]
            .as_array()
            .expect("cells array");
        let keys: Vec<&str> = cells
            .iter()
            .map(|cell| cell[0].as_str().unwrap_or(""))
            .collect();
        assert_eq!(keys, vec!["0,0", "0,1", "1,0", "1,1", "2,0"]);
        assert_eq!(cells[0][1], "1");
        assert_eq!(cells[0][3]["bold"], true);
        assert_eq!(normalized["import_identity"]["path"], "five-editors.xlsx");
        let mut changed = seed.clone();
        changed["worksheets"][0]["data"]["2,0"]["value"] = json!("seed-b");
        assert_ne!(normalized_hash(&seed), normalized_hash(&changed));
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

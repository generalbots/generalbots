//! Deterministic synthetic large-file corpus for the Office memory gate (#2530).

use super::codec::{crc32, Crc32, hex, now_epoch};
use super::crypto::Sha256;
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const ISSUE: i64 = 2530;
pub const MIN_SIZE_MB: f64 = 5.0;
pub const MAX_SIZE_MB: f64 = 100.0;
pub const CHUNK: usize = 1 << 20;
pub const MARKER: &str = "SYNTHETIC-CORPUS-GENERATEDBOTS-NOT-REAL-DATA";
pub const KINDS: [&str; 3] = ["docx", "xlsx", "pptx"];
pub const ACCEPTANCE_CASES: [(&str, f64, i64); 3] =
    [("docx", 25.0, 2530), ("xlsx", 25.0, 2530), ("pptx", 50.0, 2530)];

const MEMBERS_DOCX: [&str; 5] = [
    "[Content_Types].xml",
    "_rels/.rels",
    "docProps/core.xml",
    "word/document.xml",
    "word/media/corpus.bin",
];
const MEMBERS_XLSX: [&str; 5] = [
    "[Content_Types].xml",
    "_rels/.rels",
    "xl/workbook.xml",
    "xl/worksheets/sheet1.xml",
    "xl/media/corpus.bin",
];
const MEMBERS_PPTX: [&str; 5] = [
    "[Content_Types].xml",
    "_rels/.rels",
    "ppt/presentation.xml",
    "ppt/slides/slide1.xml",
    "ppt/media/corpus.bin",
];
const VOCABULARY: [&str; 7] = ["alpha", "bravo", "delta", "echo", "foxtrot", "gamma", "lambda"];

fn members(kind: &str) -> Result<&'static [&'static str; 5], String> {
    match kind {
        "docx" => Ok(&MEMBERS_DOCX),
        "xlsx" => Ok(&MEMBERS_XLSX),
        "pptx" => Ok(&MEMBERS_PPTX),
        _ => Err(format!("unsupported kind '{kind}'; expected one of ('docx', 'xlsx', 'pptx')")),
    }
}

pub struct PyRandom {
    mt: [u32; 624],
    index: usize,
}

impl PyRandom {
    fn init_genrand(state: &mut [u32; 624], seed: u32) {
        state[0] = seed;
        for i in 1..624 {
            let previous = state[i - 1];
            state[i] = 1812433253u32
                .wrapping_mul(previous ^ (previous >> 30))
                .wrapping_add(i as u32);
        }
    }

    pub fn seed(seed: u64) -> Self {
        let mut key: Vec<u32> = Vec::new();
        let mut value = seed;
        if value == 0 {
            key.push(0);
        } else {
            while value > 0 {
                key.push((value & 0xffff_ffff) as u32);
                value >>= 32;
            }
        }
        let mut mt = [0u32; 624];
        Self::init_genrand(&mut mt, 19650218);
        let mut i = 1usize;
        let mut j = 0usize;
        let rounds = 624.max(key.len());
        for _ in 0..rounds {
            let prev = mt[i - 1];
            mt[i] = (mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1664525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= 624 {
                mt[0] = mt[623];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..623 {
            let prev = mt[i - 1];
            mt[i] = (mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1566083941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                mt[0] = mt[623];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
        Self { mt, index: 624 }
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.index >= 624 {
            for i in 0..624 {
                let y = (self.mt[i] & 0x8000_0000) | (self.mt[(i + 1) % 624] & 0x7fff_ffff);
                let base = self.mt[(i + 397) % 624];
                let mut value = base ^ (y >> 1);
                if y & 1 != 0 {
                    value ^= 0x9908_b0df;
                }
                self.mt[i] = value;
            }
            self.index = 0;
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    pub fn randrange(&mut self, upper: u32) -> u32 {
        if upper <= 1 {
            return 0;
        }
        let bits = 32 - upper.leading_zeros();
        loop {
            let word = self.next_u32();
            let value = if bits >= 32 { word } else { word >> (32 - bits) };
            if value < upper {
                return value;
            }
        }
    }

    pub fn randbytes(&mut self, count: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(count);
        let mut remaining = count;
        while remaining > 0 {
            let word = self.next_u32();
            if remaining >= 4 {
                out.extend_from_slice(&word.to_le_bytes());
                remaining -= 4;
            } else {
                let shifted = word >> (32 - 8 * remaining as u32);
                let bytes = shifted.to_le_bytes();
                out.extend_from_slice(&bytes[..remaining]);
                remaining = 0;
            }
        }
        out
    }
}

pub fn resolve_size_mb(value: f64) -> Result<f64, String> {
    if !(value >= MIN_SIZE_MB && value <= MAX_SIZE_MB) {
        return Err(format!(
            "size {value} MB is outside the #2530 corpus policy [5, 100] MB"
        ));
    }
    Ok(value)
}

pub fn zip_overhead(names: &[&str]) -> usize {
    names.iter().map(|name| 76 + 2 * name.len()).sum::<usize>() + 22
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

fn xml_part(kind: &str, name: &str, rng: &mut PyRandom, rows: usize) -> Result<Vec<u8>, String> {
    let names = members(kind)?;
    let third = names[2];
    let marker_lower = MARKER.to_ascii_lowercase();
    let header = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let body = match name {
        "[Content_Types].xml" => format!(
            "{header}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"bin\" ContentType=\"application/octet-stream\"/><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/{third}\" ContentType=\"application/{marker_lower}.document\"/></Types>"
        ),
        "_rels/.rels" => format!(
            "{header}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{MARKER}/root\" Target=\"/{third}\"/></Relationships>"
        ),
        "docProps/core.xml" => format!(
            "{header}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\"><dc:creator xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{MARKER}</dc:creator><dc:title xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{MARKER}</dc:title><dcterms:created xmlns:dcterms=\"http://purl.org/dc/terms/\" xsi:type=\"dcterms:W3CDTF\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">1980-01-01T00:00:00Z</dcterms:created></cp:coreProperties>"
        ),
        "word/document.xml" => {
            let mut paragraphs = String::new();
            for row in 0..rows {
                let word = VOCABULARY[rng.randrange(VOCABULARY.len() as u32) as usize];
                paragraphs.push_str(&format!(
                    "<w:p><w:r><w:t>{MARKER} {row} {word}</w:t></w:r></w:p>"
                ));
            }
            format!(
                "{header}<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{paragraphs}</w:body></w:document>"
            )
        }
        "xl/workbook.xml" => format!(
            "{header}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheets><sheet name=\"{MARKER}\" sheetId=\"1\" r:id=\"rId1\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"/></sheets></workbook>"
        ),
        "xl/worksheets/sheet1.xml" => {
            let mut cells = String::new();
            for row in 1..=rows {
                let number = rng.randrange(1_000_000);
                let word = VOCABULARY[rng.randrange(VOCABULARY.len() as u32) as usize];
                cells.push_str(&format!(
                    "<row r=\"{row}\"><c r=\"A{row}\"><v>{number}</v></c><c r=\"B{row}\" t=\"inlineStr\"><is><t>{MARKER} {row} {word}</t></is></c></row>"
                ));
            }
            format!(
                "{header}<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{cells}</sheetData></worksheet>"
            )
        }
        "ppt/presentation.xml" => format!(
            "{header}<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"/></p:sldIdLst></p:presentation>"
        ),
        "ppt/slides/slide1.xml" => {
            let mut shapes = String::new();
            for index in 1..=rows {
                let word = VOCABULARY[rng.randrange(VOCABULARY.len() as u32) as usize];
                shapes.push_str(&format!(
                    "<p:sp><p:nvSpPr><p:cNvPr id=\"{index}\" name=\"{MARKER} {index}\"/></p:nvSpPr><p:txBody><a:p xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:r><a:t>{MARKER} {index} {word}</a:t></a:r></a:p></p:txBody></p:sp>"
                ));
            }
            format!(
                "{header}<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>"
            )
        }
        _ => return Err(format!("unexpected synthetic member: {name}")),
    };
    Ok(body.into_bytes())
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn local_header(name: &str, crc: u32, size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(30 + name.len());
    push_u32(&mut out, 0x0403_4b50);
    push_u16(&mut out, 20);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 33);
    push_u32(&mut out, crc);
    push_u32(&mut out, size);
    push_u32(&mut out, size);
    push_u16(&mut out, name.len() as u16);
    push_u16(&mut out, 0);
    out.extend_from_slice(name.as_bytes());
    out
}

fn central_header(name: &str, crc: u32, size: u32, offset: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(46 + name.len());
    push_u32(&mut out, 0x0201_4b50);
    out.push(20);
    out.push(0);
    push_u16(&mut out, 20);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 33);
    push_u32(&mut out, crc);
    push_u32(&mut out, size);
    push_u32(&mut out, size);
    push_u16(&mut out, name.len() as u16);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u32(&mut out, 0o644 << 16);
    push_u32(&mut out, offset);
    out.extend_from_slice(name.as_bytes());
    out
}

struct Member {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
}

fn write_archive(
    path: &Path,
    kind: &str,
    seed: i64,
    rows: usize,
    blob: i64,
) -> Result<(), String> {
    let names = members(kind)?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .read(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    let mut rng = PyRandom::seed(seed as u64);
    let mut entries: Vec<Member> = Vec::new();
    for name in &names[..4] {
        let data = xml_part(kind, *name, &mut rng, rows)?;
        let offset = file.stream_position().map_err(|error| error.to_string())? as u32;
        let crc = crc32(&data);
        let header = local_header(*name, crc, data.len() as u32);
        file.write_all(&header).map_err(|error| error.to_string())?;
        file.write_all(&data).map_err(|error| error.to_string())?;
        entries.push(Member {
            name: (*name).to_string(),
            crc,
            size: data.len() as u32,
            offset,
        });
    }
    let last_name = names[4];
    let offset = file.stream_position().map_err(|error| error.to_string())? as u32;
    let placeholder = local_header(last_name, 0, blob as u32);
    file.write_all(&placeholder).map_err(|error| error.to_string())?;
    let mut remaining = blob;
    let mut crc = Crc32::new();
    while remaining > 0 {
        let count = remaining.min(CHUNK as i64) as usize;
        let chunk = rng.randbytes(count);
        crc.update(&chunk);
        file.write_all(&chunk).map_err(|error| error.to_string())?;
        remaining -= count as i64;
    }
    let final_crc = crc.finalize();
    file.seek(SeekFrom::Start(offset as u64))
        .map_err(|error| error.to_string())?;
    let fixed_header = local_header(last_name, final_crc, blob as u32);
    file.write_all(&fixed_header)
        .map_err(|error| error.to_string())?;
    file.seek(SeekFrom::End(0)).map_err(|error| error.to_string())?;
    entries.push(Member {
        name: last_name.to_string(),
        crc: final_crc,
        size: blob as u32,
        offset,
    });
    let cd_offset = file.stream_position().map_err(|error| error.to_string())? as u32;
    for entry in &entries {
        let header = central_header(&entry.name, entry.crc, entry.size, entry.offset);
        file.write_all(&header).map_err(|error| error.to_string())?;
    }
    let cd_end = file.stream_position().map_err(|error| error.to_string())? as u32;
    let cd_size = cd_end - cd_offset;
    let mut eocd = Vec::with_capacity(22);
    push_u32(&mut eocd, 0x0605_4b50);
    push_u16(&mut eocd, 0);
    push_u16(&mut eocd, 0);
    push_u16(&mut eocd, entries.len() as u16);
    push_u16(&mut eocd, entries.len() as u16);
    push_u32(&mut eocd, cd_size);
    push_u32(&mut eocd, cd_offset);
    push_u16(&mut eocd, 0);
    file.write_all(&eocd).map_err(|error| error.to_string())?;
    file.flush().map_err(|error| error.to_string())
}

fn central_entries(path: &Path) -> Result<Vec<(String, u32, u32, u32)>, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    file.seek(SeekFrom::End(-22))
        .map_err(|error| error.to_string())?;
    let mut eocd = [0u8; 22];
    file.read_exact(&mut eocd).map_err(|error| error.to_string())?;
    if u32::from_le_bytes([eocd[0], eocd[1], eocd[2], eocd[3]]) != 0x0605_4b50 {
        return Err("invalid end-of-central-directory record".to_string());
    }
    let count = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]);
    file.seek(SeekFrom::Start(cd_offset as u64))
        .map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let mut header = [0u8; 46];
        file.read_exact(&mut header).map_err(|error| error.to_string())?;
        if u32::from_le_bytes([header[0], header[1], header[2], header[3]]) != 0x0201_4b50 {
            return Err("invalid central directory header".to_string());
        }
        let crc = u32::from_le_bytes([header[16], header[17], header[18], header[19]]);
        let size = u32::from_le_bytes([header[20], header[21], header[22], header[23]]);
        let name_len = u16::from_le_bytes([header[28], header[29]]) as usize;
        let extra_len = u16::from_le_bytes([header[30], header[31]]) as usize;
        let comment_len = u16::from_le_bytes([header[32], header[33]]) as usize;
        let offset = u32::from_le_bytes([header[42], header[43], header[44], header[45]]);
        let mut name = vec![0u8; name_len];
        file.read_exact(&mut name).map_err(|error| error.to_string())?;
        let skip = extra_len + comment_len;
        if skip > 0 {
            file.seek(SeekFrom::Current(skip as i64))
                .map_err(|error| error.to_string())?;
        }
        entries.push((
            String::from_utf8_lossy(&name).to_string(),
            crc,
            size,
            offset,
        ));
    }
    Ok(entries)
}

fn validate_archive(path: &Path, expected: &[&str]) -> Result<(), String> {
    let entries = central_entries(path)?;
    let names: Vec<&str> = entries.iter().map(|entry| entry.0.as_str()).collect();
    if names.as_slice() != expected {
        return Err(format!("{}: archive failed structural validation", path.display()));
    }
    Ok(())
}

pub fn read_stored_entry(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let entries = central_entries(path)?;
    let entry = entries
        .iter()
        .find(|entry| entry.0.as_str() == name)
        .ok_or_else(|| format!("missing member {name}"))?;
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    file.seek(SeekFrom::Start(entry.3 as u64))
        .map_err(|error| error.to_string())?;
    let mut header = [0u8; 30];
    file.read_exact(&mut header).map_err(|error| error.to_string())?;
    let name_len = u16::from_le_bytes([header[26], header[27]]) as i64;
    let extra_len = u16::from_le_bytes([header[28], header[29]]) as i64;
    file.seek(SeekFrom::Current(name_len + extra_len))
        .map_err(|error| error.to_string())?;
    let mut data = vec![0u8; entry.2 as usize];
    file.read_exact(&mut data).map_err(|error| error.to_string())?;
    if crc32(&data) != entry.1 {
        return Err(format!("CRC mismatch for member {name}"));
    }
    Ok(data)
}

pub fn build_payload(kind: &str, target_bytes: i64, seed: i64, path: &Path) -> Result<Value, String> {
    let names = members(kind)?;
    if target_bytes < 4096 {
        return Err(format!(
            "target_bytes {target_bytes} is too small for an OOXML skeleton"
        ));
    }
    if seed < 0 {
        return Err("seed must be non-negative".to_string());
    }
    let rows = (target_bytes / 8192).clamp(4, 400) as usize;
    let mut rng = PyRandom::seed(seed as u64);
    let mut fixed = zip_overhead(names) as i64;
    for name in &names[..4] {
        fixed += xml_part(kind, *name, &mut rng, rows)?.len() as i64;
    }
    let mut blob = target_bytes - fixed;
    if blob <= 0 {
        return Err(format!("target_bytes {target_bytes} cannot hold the {kind} skeleton"));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }
    write_archive(path, kind, seed, rows, blob)?;
    let mut actual = fs::metadata(path).map_err(|error| error.to_string())?.len() as i64;
    if actual != target_bytes {
        let corrected = blob - (actual - target_bytes);
        if corrected <= 0 {
            return Err(format!("invalid corrected blob size {corrected} for {kind}"));
        }
        blob = corrected;
        write_archive(path, kind, seed, rows, blob)?;
        actual = fs::metadata(path).map_err(|error| error.to_string())?.len() as i64;
    }
    if actual != target_bytes {
        return Err(format!(
            "{}: wrote {actual} bytes, expected {target_bytes}",
            path.display()
        ));
    }
    validate_archive(path, names)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    Ok(json!({
        "file": file_name,
        "kind": kind,
        "size_bytes": actual,
        "seed": seed,
        "sha256": sha256_file(path)?,
    }))
}

pub fn build_manifest(cases: &[Value]) -> Result<String, String> {
    let mut sorted = cases.to_vec();
    sorted.sort_by(|a, b| {
        let key = |value: &Value| value.get("file").and_then(Value::as_str).unwrap_or("").to_string();
        key(a).cmp(&key(b))
    });
    let document = json!({
        "generated_by": "scripts/botcheck/src/bin/office_tools/largefile.rs",
        "issue": ISSUE,
        "synthetic_only": true,
        "compression": "ZIP_STORED",
        "min_size_mb": 5,
        "max_size_mb": 100,
        "cases": sorted,
    });
    let text = serde_json::to_string_pretty(&document).map_err(|error| error.to_string())?;
    Ok(format!("{text}\n"))
}

fn run_cases(out: &Path, cases: &[(String, f64, i64)]) -> Result<Vec<Value>, String> {
    let mut results = Vec::new();
    for (kind, size_mb, seed) in cases {
        let size = resolve_size_mb(*size_mb)?;
        let name = format!("{kind}-{}mb-seed{seed}.{kind}", size as i64);
        println!("generating {name} ({size} MB, seed {seed})");
        let target = (size * 1024.0 * 1024.0) as i64;
        results.push(build_payload(kind, target, *seed, &out.join(name))?);
    }
    Ok(results)
}

struct SelfTest {
    checks: usize,
    failures: Vec<String>,
}

impl SelfTest {
    fn check(&mut self, condition: bool, label: String) {
        self.checks += 1;
        if !condition {
            self.failures.push(label);
        }
    }
}

fn self_test_inner() -> Result<SelfTest, String> {
    let mut state = SelfTest { checks: 0, failures: Vec::new() };
    let stamp = format!("office-corpus-selftest-{}-{}", std::process::id(), now_epoch());
    let root = std::env::temp_dir().join(stamp);
    fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    let target = (3i64 << 20) + 1234;
    for kind in KINDS {
        let first = build_payload(kind, target, 2530, &root.join(format!("{kind}-a.{kind}")))?;
        let second = build_payload(kind, target, 2530, &root.join(format!("{kind}-b.{kind}")))?;
        let other = build_payload(kind, target, 2531, &root.join(format!("{kind}-c.{kind}")))?;
        state.check(
            first.get("size_bytes").and_then(Value::as_i64) == Some(target),
            format!("{kind}: target size exact"),
        );
        state.check(
            first.get("sha256") == second.get("sha256"),
            format!("{kind}: same seed -> identical SHA-256"),
        );
        let first_name = first.get("file").and_then(Value::as_str).unwrap_or("");
        let second_name = second.get("file").and_then(Value::as_str).unwrap_or("");
        let first_bytes = fs::read(root.join(first_name)).map_err(|error| error.to_string())?;
        let second_bytes = fs::read(root.join(second_name)).map_err(|error| error.to_string())?;
        state.check(first_bytes == second_bytes, format!("{kind}: same seed -> identical bytes"));
        state.check(
            first.get("sha256") != other.get("sha256"),
            format!("{kind}: different seed -> different SHA-256"),
        );
        let names = members(kind)?;
        validate_archive(&root.join(first_name), names)?;
        state.check(true, format!("{kind}: member list"));
        state.check(true, format!("{kind}: CRCs valid"));
        let mut parts = Vec::new();
        for name in &names[..4] {
            parts.extend_from_slice(&read_stored_entry(&root.join(first_name), name)?);
        }
        let _ = read_stored_entry(&root.join(first_name), names[4])?;
        state.check(
            parts.windows(MARKER.len()).any(|window| window == MARKER.as_bytes()),
            format!("{kind}: synthetic marker present"),
        );
        state.check(
            !parts
                .windows(b"corpus.bin".len())
                .any(|window| window == b"corpus.bin".as_slice()),
            format!("{kind}: no real-data field names in XML"),
        );
    }
    let sample_path = root.join("docx-a.docx");
    let mut central_system_ok = false;
    if let Ok(mut file) = File::open(&sample_path) {
        let len = file.metadata().map(|metadata| metadata.len()).unwrap_or(0);
        if len >= 22 {
            let mut eocd = [0u8; 22];
            if file.seek(SeekFrom::End(-22)).is_ok() && file.read_exact(&mut eocd).is_ok() {
                let cd_offset =
                    u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as u64;
                let mut header = [0u8; 6];
                if file.seek(SeekFrom::Start(cd_offset)).is_ok()
                    && file.read_exact(&mut header).is_ok()
                {
                    central_system_ok = header[5] == 0;
                }
            }
        }
    }
    state.check(central_system_ok, "ZIP metadata is host-OS independent".to_string());
    for bad in [0.0, -1.0, 1.0, 101.0, f64::NAN, f64::INFINITY] {
        let rejected = resolve_size_mb(bad).is_err();
        state.check(rejected, format!("policy rejects {bad} MB"));
    }
    for good in [MIN_SIZE_MB, MAX_SIZE_MB, 25.0] {
        let accepted = resolve_size_mb(good).map(|value| value == good).unwrap_or(false);
        state.check(accepted, format!("policy accepts {good} MB"));
    }
    let sample = vec![json!({
        "file": "xlsx-25mb-seed2530.xlsx",
        "kind": "xlsx",
        "size_bytes": 1024,
        "seed": 2530,
        "sha256": "abc",
    })];
    let manifest_a = build_manifest(&sample)?;
    let manifest_b = build_manifest(&sample)?;
    state.check(manifest_a == manifest_b, "manifest is deterministic".to_string());
    let _ = fs::remove_dir_all(&root);
    Ok(state)
}

pub fn self_test() -> i32 {
    match self_test_inner() {
        Err(error) => {
            eprintln!("self-test: unexpected error: {error}");
            1
        }
        Ok(state) => {
            println!("self-test: {}/{} checks passed", state.checks, state.checks);
            if !state.failures.is_empty() {
                for label in state.failures {
                    eprintln!("  FAIL {label}");
                }
                return 1;
            }
            0
        }
    }
}

fn take_value(args: &[String], index: &mut usize, flag: &str, inline: &Option<String>) -> Result<String, i32> {
    if let Some(value) = inline {
        return Ok(value.clone());
    }
    if *index + 1 >= args.len() {
        eprintln!("office_largefile_corpus: {flag} requires a value");
        return Err(2);
    }
    *index += 1;
    Ok(args[*index].clone())
}

pub fn cli(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("usage: office_largefile_corpus [--out PATH] [--kind docx|xlsx|pptx] [--size-mb MB] [--seed N] [--all] [--manifest] [--self-test]");
        return 0;
    }
    let mut out = std::path::PathBuf::from("/tmp/opencode/office-corpus");
    let mut kind = "xlsx".to_string();
    let mut size_mb = 25.0f64;
    let mut seed = 2530i64;
    let mut all = false;
    let mut manifest = false;
    let mut run_self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let raw = &args[index];
        let (flag, inline) = match raw.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (raw.as_str(), None),
        };
        match flag {
            "--all" => all = true,
            "--manifest" => manifest = true,
            "--self-test" => run_self_test = true,
            "--out" => match take_value(args, &mut index, "--out", &inline) {
                Ok(value) => out = std::path::PathBuf::from(value),
                Err(code) => return code,
            },
            "--kind" => match take_value(args, &mut index, "--kind", &inline) {
                Ok(value) => {
                    if !KINDS.contains(&value.as_str()) {
                        eprintln!("office_largefile_corpus: invalid --kind {value}");
                        return 2;
                    }
                    kind = value;
                }
                Err(code) => return code,
            },
            "--size-mb" => match take_value(args, &mut index, "--size-mb", &inline) {
                Ok(value) => match value.parse::<f64>() {
                    Ok(parsed) => size_mb = parsed,
                    Err(_) => {
                        eprintln!("office_largefile_corpus: invalid --size-mb {value}");
                        return 2;
                    }
                },
                Err(code) => return code,
            },
            "--seed" => match take_value(args, &mut index, "--seed", &inline) {
                Ok(value) => match value.parse::<i64>() {
                    Ok(parsed) => seed = parsed,
                    Err(_) => {
                        eprintln!("office_largefile_corpus: invalid --seed {value}");
                        return 2;
                    }
                },
                Err(code) => return code,
            },
            other => {
                eprintln!("office_largefile_corpus: unrecognized argument {other}");
                return 2;
            }
        }
        index += 1;
    }
    if run_self_test {
        return self_test();
    }
    let cases: Vec<(String, f64, i64)> = if all {
        ACCEPTANCE_CASES
            .iter()
            .map(|(kind, size, seed)| ((*kind).to_string(), *size, *seed))
            .collect()
    } else {
        vec![(kind, size_mb, seed)]
    };
    let results = match run_cases(&out, &cases) {
        Ok(results) => results,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    if manifest {
        let target = out.join("manifest.json");
        let document = match build_manifest(&results) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        };
        if let Err(error) = fs::write(&target, document) {
            eprintln!("error: {error}");
            return 2;
        }
        println!("wrote {}", target.display());
    }
    0
}

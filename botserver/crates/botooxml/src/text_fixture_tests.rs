use super::{FontFace, FontRegistry, PINNED_FONT_METRICS_VERSION};
use std::path::PathBuf;

#[path = "sha256.rs"]
mod local_sha256;

const MANIFEST: &str = include_str!("../tests/fixtures/4710/pinned_fonts.txt");
const METRICS_REFERENCE: &str =
    include_str!("../tests/fixtures/4710/metrics_reference.json");
const PROVENANCE: &str = include_str!("../tests/fixtures/4710/provenance.txt");

fn repo_root() -> PathBuf {
    let mut current = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        if current.join("botui/ui/suite/vendor/pdfjs/standard_fonts").is_dir() {
            return current;
        }
        if !current.pop() {
            panic!("cannot locate repository root for pinned font manifest");
        }
    }
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split_whitespace()
        .find_map(|token| token.strip_prefix(&format!("{name}=")))
}

#[test]
fn pinned_font_manifest_hashes_existing_redistributable_fonts_without_loading_them() {
    assert!(MANIFEST.contains(&format!("metrics_version={PINNED_FONT_METRICS_VERSION}")));
    assert!(MANIFEST.contains("real_font_shaping=blocked-single-dependency-wasm-contract"));
    assert!(METRICS_REFERENCE.contains(&format!(
        "\"metricsVersion\": \"{PINNED_FONT_METRICS_VERSION}\""
    )));
    let mut verified = 0usize;
    for line in MANIFEST.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let path = match field(line, "path") {
            Some(path) => path,
            None => continue,
        };
        let expected_hash = field(line, "sha256").unwrap_or("");
        let expected_bytes = field(line, "bytes").and_then(|value| value.parse::<usize>().ok());
        assert_eq!(expected_hash.len(), 64, "{path}");
        assert_eq!(field(line, "loaded_by_botooxml"), Some("false"), "{path}");
        assert!(path.starts_with("botui/ui/suite/vendor/pdfjs/standard_fonts/"), "{path}");
        let full_path = repo_root().join(path);
        let bytes = std::fs::read(&full_path).expect("recorded font source exists");
        assert_eq!(Some(bytes.len()), expected_bytes, "{path}");
        assert_eq!(
            local_sha256::hex(&local_sha256::sha256(&bytes)),
            expected_hash,
            "{path}"
        );
        assert!(METRICS_REFERENCE.contains(&format!("\"sha256\": \"{expected_hash}\"")));
        assert!(METRICS_REFERENCE.contains(&format!("\"bytes\": {expected_bytes}")));
        verified += 1;
    }
    assert_eq!(verified, 4);
    assert!(!MANIFEST.contains("loaded_by_botooxml=true"));
    assert!(!MANIFEST.contains("real_font_shaping=verified"));
}

#[test]
fn pinned_metrics_reference_records_real_font_oracle_without_claiming_approximation_parity() {
    assert!(METRICS_REFERENCE.contains("\"schema\": \"r02-pinned-font-metrics-reference-v1\""));
    assert!(METRICS_REFERENCE.contains("\"parserDependencies\": []"));
    assert!(METRICS_REFERENCE.contains("\"botooxmlLoadsFontBinaries\": false"));
    assert!(METRICS_REFERENCE.contains("\"realFontShaping\": \"blocked-single-dependency-wasm-contract\""));
    assert!(!METRICS_REFERENCE.contains("\"botooxmlLoadsFontBinaries\": true"));

    let license = repo_root().join("botui/ui/suite/vendor/pdfjs/standard_fonts/LICENSE_LIBERATION");
    let license_bytes = std::fs::read(&license).expect("Liberation license exists");
    let license_hash = local_sha256::hex(&local_sha256::sha256(&license_bytes));
    assert!(METRICS_REFERENCE.contains(&format!("\"sha256\": \"{license_hash}\"")));
    assert!(METRICS_REFERENCE.contains(&format!("\"bytes\": {}", license_bytes.len())));
    assert!(PROVENANCE.contains(&format!("license_sha256={license_hash}")));
    assert!(PROVENANCE.contains("botooxml_loads_font_binaries=false"));
    assert!(PROVENANCE.contains("real_font_shaping=blocked-single-dependency-wasm-contract"));

    // Four pinned faces: Liberation Sans unitsPerEm=2048 and real hhea/OS2 values.
    assert_eq!(METRICS_REFERENCE.matches("\"unitsPerEm\": 2048").count(), 4);
    assert_eq!(METRICS_REFERENCE.matches("\"ascent\": 0.905273").count(), 4);
    assert_eq!(METRICS_REFERENCE.matches("\"descent\": 0.211914").count(), 4);
    assert_eq!(METRICS_REFERENCE.matches("\"lineGap\": 0.032715").count(), 4);
    assert_eq!(METRICS_REFERENCE.matches("\"lineHeight\": 1.149902").count(), 4);
    assert_eq!(METRICS_REFERENCE.matches("\"spaceAdvance\": 0.277832").count(), 4);
    for subfamily in ["Regular", "Bold", "Italic", "Bold Italic"] {
        assert!(METRICS_REFERENCE.contains(&format!("\"subfamily\": \"{subfamily}\"")));
    }

    // Representative strings and glyph cmap samples are present for every face.
    assert_eq!(
        METRICS_REFERENCE.matches("\"totalAdvanceUnits\": ").count(),
        32
    );
    assert_eq!(METRICS_REFERENCE.matches("\"missing\": []").count(), 32);
    assert_eq!(METRICS_REFERENCE.matches("\"glyphId\": null").count(), 0);
    for sample in ["\"char\": \"A\"", "\"char\": \"z\"", "\"char\": \"9\"", "\"char\": \"?\"", "\"char\": \" \""] {
        assert!(METRICS_REFERENCE.contains(sample), "{sample}");
    }
    for text in [
        "\"General Bots\"",
        "\"The quick brown fox jumps over the lazy dog.\"",
        "\"ABCDEFGHIJKLMNOPQRSTUVWXYZ\"",
        "\"abcdefghijklmnopqrstuvwxyz\"",
        "\"0123456789\"",
        "\"office efficient workflow\"",
        "\"R02 #4710 pinned metrics\"",
    ] {
        assert!(METRICS_REFERENCE.contains(text), "{text}");
    }

    // The current gb-pinned-metrics-1 table is an approximation, not a font
    // table dump: the oracle records real mismatches honestly instead of
    // forcing equality. Regular '1' is 0.278 em approximated vs 0.556152 em
    // real; lineHeight is 1.2 em approximated vs 1.149902 em real.
    let face = FontFace::pinned("Liberation Sans");
    assert_eq!(face.advance_em('1', false, false), 0.278);
    assert_eq!(face.advance_em(' ', false, false), 0.278);
    assert!((face.metrics(16.0, false).unwrap().line_height_css_px - 19.2).abs() < 1e-9);
    assert!(METRICS_REFERENCE.contains("\"oracleAdvanceEm\": 0.556152"));
    assert!(METRICS_REFERENCE.contains("\"deltaEm\": -0.278152"));
    assert!(METRICS_REFERENCE.contains("\"lineHeightEm\": 1.2"));
    assert!(METRICS_REFERENCE.contains("\"lineHeight\": 1.149902"));
    assert_ne!(face.advance_em('1', false, false), 0.556152);

    let registry = FontRegistry::pinned_defaults();
    assert!(registry.resolve("Liberation Sans").warning.is_none());
    assert!(METRICS_REFERENCE.contains("\"family\": \"Liberation Sans\""));
}

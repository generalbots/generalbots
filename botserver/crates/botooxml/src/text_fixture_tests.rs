use super::PINNED_FONT_METRICS_VERSION;
use std::path::PathBuf;

#[path = "sha256.rs"]
mod local_sha256;

const MANIFEST: &str = include_str!("../tests/fixtures/4710/pinned_fonts.txt");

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
        verified += 1;
    }
    assert_eq!(verified, 4);
    assert!(!MANIFEST.contains("loaded_by_botooxml=true"));
    assert!(!MANIFEST.contains("real_font_shaping=verified"));
}

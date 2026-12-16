use std::path::PathBuf;

pub(crate) const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub(crate) fn root() -> PathBuf {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub(crate) fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_default()
}

pub(crate) fn js_line_count(text: &str) -> usize {
    text.split('\n').count()
}

pub(crate) fn paths_join(paths: &[String]) -> String {
    paths.join("|")
}

pub(crate) fn has_no_alert(text: &str) -> bool {
    regex::Regex::new(r"(^|[^.\w$])alert\s*\(")
        .map(|re| !re.is_match(text))
        .unwrap_or(false)
}

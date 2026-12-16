//! Flag targeted hardcoded PT-BR UI strings in suite JavaScript and HTML (#2303).

mod text_guard_support;

use regex::{Match, Regex};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use text_guard_support::{is_space, line_breaks};

struct Guard {
    lines: Regex,
    tokens: Regex,
    word: Regex,
    console: Regex,
    rendered: Regex,
    gb_translation_render: Regex,
    bilingual: Regex,
    bilingual_render: Regex,
}

impl Guard {
    fn new() -> Result<Self, regex::Error> {
        // Python re's \s covers ASCII information separators as well as
        // Unicode White_Space. Its \w is letters, numbers, and underscore.
        let compile =
            |pattern: &str| Regex::new(&pattern.replace(r"\s", r"[\p{White_Space}\x1c-\x1f]"));
        Ok(Self {
            lines: line_breaks()?,
            tokens: Regex::new(
                r"Salvar|Cancelar|Excluir|Arquivo|Planilha|Responder|Carregando|Erro ao|Nenhuma|Nenhum",
            )?,
            word: Regex::new(r"^[\p{L}\p{N}_]$")?,
            console: compile(r"console\.(error|warn|log|debug)\s*\(")?,
            rendered: compile(
                r#"innerHTML|textContent|insertAdjacentHTML|outerHTML|showToast|\.toast|alert\(|confirm\(|prompt\(|GBModal|placeholder|aria-label|title\s*=|setAttribute\(\s*["']title"#,
            )?,
            gb_translation_render: compile(
                r"innerHTML\s*=|textContent\s*=|insertAdjacentHTML\s*\(|showToast\(|\.alert\(|\.confirm\(",
            )?,
            bilingual: compile(r#"t\s*\(\s*["'][^"']*["']\s*,\s*["'][^"']*["']\s*\)"#)?,
            bilingual_render: compile(
                r"innerHTML\s*=|textContent\s*=|showToast\(|\.alert\(|\.confirm\(",
            )?,
        })
    }

    fn boundary_after(&self, line: &str, end: usize) -> bool {
        !self.word_at(line[end..].chars().next())
    }

    fn boundary_before(&self, line: &str, start: usize) -> bool {
        !self.word_at(line[..start].chars().next_back())
    }

    fn word_at(&self, ch: Option<char>) -> bool {
        let mut encoded = [0; 4];
        ch.is_some_and(|ch| self.word.is_match(ch.encode_utf8(&mut encoded)))
    }

    fn token_match(&self, line: &str, found: Match<'_>) -> bool {
        self.boundary_before(line, found.start()) && self.boundary_after(line, found.end())
    }

    fn violation(&self, line: &str) -> bool {
        if !self
            .tokens
            .find_iter(line)
            .any(|found| self.token_match(line, found))
        {
            return false;
        }
        let stripped = line.trim_start_matches(is_space);
        if ["//", "*", "<!--", "/*"]
            .into_iter()
            .any(|prefix| stripped.starts_with(prefix))
        {
            return false;
        }
        if self.console.is_match(line)
            && !self.rendered.is_match(line)
            && !line
                .match_indices(".text")
                .any(|(pos, text)| self.boundary_after(line, pos + text.len()))
        {
            return false;
        }
        if line.contains("data-i18n") {
            return false;
        }
        if (line.contains("gbT(") || line.contains("GBI18N"))
            && !self.gb_translation_render.is_match(line)
        {
            return false;
        }
        if self
            .bilingual
            .find_iter(line)
            .any(|found| self.boundary_before(line, found.start()))
            && !self.bilingual_render.is_match(line)
        {
            return false;
        }
        !(line.contains("window.gbT ? window.gbT") || line.contains("return window.gbT"))
    }

    fn scan<'a>(&'a self, text: &'a str) -> impl Iterator<Item = (usize, String)> + 'a {
        self.lines
            .split(text)
            .enumerate()
            .filter(move |(_, line)| self.violation(line))
            .map(|(index, line)| {
                (
                    index + 1,
                    line.trim_end_matches(is_space).chars().take(200).collect(),
                )
            })
    }
}

fn excluded_part(path: &Path) -> bool {
    path.components()
        .any(|part| matches!(part.as_os_str().to_str(), Some("vendor" | "tests")))
}

fn scan_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("html" | "js")
    ) && !excluded_part(path)
        && !path.starts_with("assistant/i18n")
        && path != Path::new("assistant/modules/10_settings_model.js")
}

fn collect_files(root: &Path, directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = root.join(directory).read_dir() else {
        return;
    };
    let mut children = Vec::new();
    for entry in entries.flatten() {
        let relative = directory.join(entry.file_name());
        if excluded_part(&relative) || relative.starts_with("assistant/i18n") {
            continue;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            children.push(relative);
        } else if scan_file(&relative) && entry.path().is_file() {
            files.push(relative);
        }
    }
    for child in children {
        collect_files(root, &child, files);
    }
}

fn utf8_ignoring_errors(mut bytes: &[u8]) -> String {
    let mut text = String::new();
    loop {
        match std::str::from_utf8(bytes) {
            Ok(rest) => {
                text.push_str(rest);
                return text;
            }
            Err(error) => {
                let (prefix, rest) = bytes.split_at(error.valid_up_to());
                // The UTF-8 validator has already confirmed this prefix.
                if let Ok(valid) = std::str::from_utf8(prefix) {
                    text.push_str(valid);
                }
                let Some(length) = error.error_len() else {
                    return text;
                };
                bytes = &rest[length..];
            }
        }
    }
}

fn run(root: &Path, guard: &Guard) -> ExitCode {
    let mut paths = Vec::new();
    if !excluded_part(root) {
        collect_files(root, Path::new(""), &mut paths);
    }
    let mut issues = Vec::new();
    for path in paths {
        if let Ok(bytes) = fs::read(root.join(&path)) {
            let text = utf8_ignoring_errors(&bytes);
            issues.extend(
                guard
                    .scan(&text)
                    .map(|(line, text)| format!("{}:{line}: {text}", path.display())),
            );
        }
    }
    if issues.is_empty() {
        println!(
            "OK: no targeted hardcoded PT-BR user-facing strings bypassing i18n in suite (JS/HTML)"
        );
        ExitCode::SUCCESS
    } else {
        println!(
            "FAIL: {} hardcoded PT-BR user-facing string(s) bypassing i18n in suite",
            issues.len()
        );
        for issue in issues {
            println!("{issue}");
        }
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../botui/ui/suite");
    match Guard::new() {
        Ok(guard) => run(&root, &guard),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_rendered_strings_and_keeps_line_numbers() -> Result<(), regex::Error> {
        let guard = Guard::new()?;
        let source = "// Salvar\r\n<button>Salvar</button>\rconsole.warn('Cancelar'); toast.text = 'Excluir';\u{2028}showToast(gbT('foo', 'Carregando'));\n<span>Nenhuma</span>   ";
        assert_eq!(
            guard.scan(source).collect::<Vec<_>>(),
            [
                (2, "<button>Salvar</button>".to_owned()),
                (
                    3,
                    "console.warn('Cancelar'); toast.text = 'Excluir';".to_owned()
                ),
                (4, "showToast(gbT('foo', 'Carregando'));".to_owned()),
                (5, "<span>Nenhuma</span>".to_owned()),
            ]
        );
        Ok(())
    }

    #[test]
    fn permits_existing_localized_contexts() -> Result<(), regex::Error> {
        let guard = Guard::new()?;
        for line in [
            r#"<button data-i18n="actions.save">Salvar</button>"#,
            r#"console.error('Erro ao salvar')"#,
            r#"const label = gbT('actions.save', 'Salvar');"#,
            r#"const label = t('Salvar', 'Save');"#,
            r#"return window.gbT ? window.gbT('save') : 'Salvar'"#,
            "arquivo, SalvarTodos, Nenhumação, _Cancelar",
            "\x1c/* Excluir */",
        ] {
            assert!(!guard.violation(line), "{line}");
        }
        assert!(guard.violation("<b>Cancelar\u{301}</b>"));
        assert!(guard.violation("const label = not('Salvar', 'Save')"));
        assert!(guard.violation("element.textContent = t('Salvar', 'Save')"));
        assert!(guard.violation("console.log('Salvar'); alert('Salvar');"));
        Ok(())
    }

    #[test]
    fn skips_catalogs_vendor_tests_and_backups() {
        for path in [
            "vendor/module.js",
            "settings/tests/dialog.html",
            "assistant/i18n/pt.js",
            "assistant/modules/10_settings_model.js",
            "sheet.html.orig",
            "sheet.css",
        ] {
            assert!(!scan_file(Path::new(path)), "{path}");
        }
        for path in [
            "sheet.html",
            "forms/common.js",
            "assistant/modules/11_chat.js",
            "vendorized/view.js",
        ] {
            assert!(scan_file(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn ignores_invalid_utf8_and_limits_excerpt_by_character() -> Result<(), regex::Error> {
        let guard = Guard::new()?;
        let text = utf8_ignoring_errors(b"Sal\xffvar \xef\xbf\xbd\xf0\x9f");
        assert_eq!(text, "Salvar �");
        let line = format!("Salvar {}", "á".repeat(300));
        assert_eq!(
            guard
                .scan(&line)
                .next()
                .map(|event| event.1.chars().count()),
            Some(200)
        );
        Ok(())
    }
}

//! Flag targeted hardcoded PT-BR UI strings in suite JavaScript/HTML and in
//! server-rendered Rust `ui_fragments` (#2303, #4858).

mod text_guard_support;

use regex::{Match, Regex};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use text_guard_support::{is_space, line_breaks};

const FRAGMENT_PT_TOKENS: &str = concat!(
    "Salvar|Cancelar|Excluir|Arquivo|Planilha|Responder|Carregando|Erro ao|",
    "Erro|Nenhuma|Nenhum|Atualizar|Adicionar|Remover|Editar|Fechar|Abrir|",
    "Enviar|Voltar|Pesquisar|Imprimir|Exportar|Importar|Compartilhar|Renomear|",
    "Inserir|Substituir|Localizar|Selecionar|Criar|Baixar|Carregar|Concluir|",
    "Continuar|Confirmar|Desfazer|Refazer|Mostrar|Ocultar|Documento|Título|",
    "Conteúdo|Reunião|Transcrição|Participante|Confirmado|Recusado|Aprovado|",
    "Atualizado|Pré-visualização|Escolher|Notas|Apresentação|Apresentações|",
    "Padrão|Vídeo|Gráfico|Tabela|Imagem|Texto|Forma|Gerar|Aplicar|Pausa|",
    "Entrada|Saída|Motivo|Anexo|Você"
);

struct Guard {
    lines: Regex,
    tokens: Regex,
    fragment_tokens: Regex,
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
            fragment_tokens: Regex::new(FRAGMENT_PT_TOKENS)?,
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

    fn fragment_violation(&self, line: &str) -> bool {
        if !self
            .fragment_tokens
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

    fn scan_fragment<'a>(&'a self, text: &'a str) -> impl Iterator<Item = (usize, String)> + 'a {
        self.lines
            .split(text)
            .enumerate()
            .filter(move |(_, line)| self.fragment_violation(line))
            .map(|(index, line)| {
                (
                    index + 1,
                    line.trim_end_matches(is_space).chars().take(200).collect(),
                )
            })
    }
}

fn starts_with_chars(chars: &[char], at: usize, needle: &str) -> bool {
    let mut index = at;
    for ch in needle.chars() {
        if chars.get(index) != Some(&ch) {
            return false;
        }
        index += 1;
    }
    true
}

fn strip_comments(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        if starts_with_chars(&chars, i, "<!--") {
            i += 4;
            while i < chars.len() {
                if starts_with_chars(&chars, i, "-->") {
                    i += 3;
                    break;
                }
                if chars[i] == '\n' || chars[i] == '\r' {
                    out.push(chars[i]);
                }
                i += 1;
            }
            continue;
        }
        if chars[i] == '/'
            && chars.get(i + 1) == Some(&'*')
            && (i == 0 || chars[i - 1].is_whitespace())
        {
            i += 2;
            while i < chars.len() {
                if starts_with_chars(&chars, i, "*/") {
                    i += 2;
                    break;
                }
                if chars[i] == '\n' || chars[i] == '\r' {
                    out.push(chars[i]);
                }
                i += 1;
            }
            continue;
        }
        if chars[i] == '/'
            && chars.get(i + 1) == Some(&'/')
            && (i == 0 || chars[i - 1] != ':')
        {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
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

fn excluded_fragment_part(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if name == "tests.rs" || name == "i18n.rs" || name.ends_with("_tests.rs") {
        return true;
    }
    path.components().any(|part| {
        matches!(
            part.as_os_str().to_str(),
            Some("vendor" | "tests" | "fixtures")
        )
    })
}

fn scan_fragment_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("html" | "rs")
    ) && !excluded_fragment_part(path)
}

fn collect_fragment_files(root: &Path, directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = root.join(directory).read_dir() else {
        return;
    };
    let mut children = Vec::new();
    for entry in entries.flatten() {
        let relative = directory.join(entry.file_name());
        if excluded_fragment_part(&relative) {
            continue;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            children.push(relative);
        } else if scan_fragment_file(&relative) && entry.path().is_file() {
            files.push(relative);
        }
    }
    for child in children {
        collect_fragment_files(root, &child, files);
    }
}

fn fragment_files(repo: &Path) -> Vec<PathBuf> {
    let crates = repo.join("botserver/crates");
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(&crates) else {
        return files;
    };
    for entry in entries.flatten() {
        let relative = Path::new("botserver")
            .join("crates")
            .join(entry.file_name())
            .join("src")
            .join("ui_fragments");
        if repo.join(&relative).is_dir() {
            collect_fragment_files(repo, &relative, &mut files);
        }
    }
    files.sort();
    files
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

fn run(repo: &Path, guard: &Guard) -> ExitCode {
    let suite_root = repo.join("botui/ui/suite");
    let mut paths = Vec::new();
    if !excluded_part(&suite_root) {
        collect_files(&suite_root, Path::new(""), &mut paths);
    }
    let mut issues = Vec::new();
    for path in paths {
        if let Ok(bytes) = fs::read(suite_root.join(&path)) {
            let text = utf8_ignoring_errors(&bytes);
            issues.extend(
                guard
                    .scan(&text)
                    .map(|(line, text)| format!("{}:{line}: {text}", path.display())),
            );
        }
    }
    for path in fragment_files(repo) {
        if let Ok(bytes) = fs::read(repo.join(&path)) {
            let text = strip_comments(&utf8_ignoring_errors(&bytes));
            issues.extend(
                guard
                    .scan_fragment(&text)
                    .map(|(line, text)| format!("{}:{line}: {text}", path.display())),
            );
        }
    }
    if issues.is_empty() {
        println!(
            "OK: no targeted hardcoded PT-BR user-facing strings bypassing i18n in suite (JS/HTML) or Rust ui_fragments"
        );
        ExitCode::SUCCESS
    } else {
        println!(
            "FAIL: {} hardcoded PT-BR user-facing string(s) bypassing i18n in suite or Rust ui_fragments",
            issues.len()
        );
        for issue in issues {
            println!("{issue}");
        }
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match Guard::new() {
        Ok(guard) => run(&repo, &guard),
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

    #[test]
    fn fragment_guard_flags_portuguese_and_passes_clean_fragments() -> Result<(), regex::Error> {
        let guard = Guard::new()?;
        for line in [
            r#"<span data-i18n="action-save">Save</span>"#,
            r#"pub fn label() { let _ = i18n_span("action-save", "Save"); }"#,
            "// Salvar comentário",
            r#"let cost = "Range (ex: A1:D10)";"#,
        ] {
            assert!(!guard.fragment_violation(line), "{line}");
        }
        for line in [
            r#"<button>Salvar</button>"#,
            r#"<span data-i18n="action-save">Salvar</span>"#,
            r#"pub fn label() { let _ = i18n_span("action-save", "Adicionar"); }"#,
            "<button>Fechar</button>",
        ] {
            assert!(guard.fragment_violation(line), "{line}");
        }
        Ok(())
    }

    #[test]
    fn fragment_scan_strips_comments_and_preserves_line_numbers() -> Result<(), regex::Error> {
        let guard = Guard::new()?;
        let source = "<button>Salvar</button>\n// Cancelar comentário\n/* Excluir\n   Nenhum */\n<!-- Adicionar -->\n<button>Fechar</button>\n";
        let stripped = strip_comments(source);
        assert_eq!(stripped.lines().count(), source.lines().count());
        let found: Vec<(usize, String)> = guard.scan_fragment(&stripped).collect();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, 1);
        assert_eq!(found[1].0, 6);
        Ok(())
    }

    #[test]
    fn skips_fragment_tests_fixtures_and_catalogs() {
        for path in [
            "botserver/crates/botuifragments/src/ui_fragments/shells_tests.rs",
            "botserver/crates/botsheet/src/ui_fragments/i18n/tests.rs",
            "botserver/crates/botsheet/src/ui_fragments/i18n.rs",
            "botserver/crates/botdocs/src/ui_fragments/fixtures/sample.rs",
            "botserver/crates/botdocs/src/ui_fragments/panel.css",
        ] {
            assert!(!scan_fragment_file(Path::new(path)), "{path}");
        }
        for path in [
            "botserver/crates/botdocs/src/ui_fragments/panels/review.rs",
            "botserver/crates/botuifragments/src/ui_fragments/brazil_history.html",
        ] {
            assert!(scan_fragment_file(Path::new(path)), "{path}");
        }
    }
}

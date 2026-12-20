use super::*;

pub fn classify_cell(value: &str) -> &'static str {
    let text = value.trim();
    if text.is_empty() {
        return "empty";
    }
    let bool_re = regex(r"(?i)^(?:true|false|yes|no)$");
    if bool_re.is_match(text) {
        return "boolean";
    }
    let number_re =
        regex(r"^[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?%?$");
    if number_re.is_match(text) {
        return "number";
    }
    let date_re = regex(
        r"^\d{4}-\d{2}-\d{2}(?:[T ]\d{2}:\d{2}(?::\d{2})?(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?)?$",
    );
    let date_dmy_re = regex(r"^\d{1,2}[/.]\d{1,2}[/.]\d{2,4}$");
    if date_re.is_match(text) || date_dmy_re.is_match(text) {
        return "date";
    }
    "text"
}

pub fn column_types(rows: &[Vec<String>], sample_limit: Option<usize>) -> Vec<String> {
    let limit = sample_limit.filter(|v| *v > 0).unwrap_or(50);
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut types = Vec::new();
    for column in 0..width {
        let mut seen: Option<&'static str> = None;
        let mut settled: Option<&'static str> = None;
        let mut sampled = 0usize;
        for row in rows {
            if sampled >= limit {
                break;
            }
            let value = row.get(column).map(String::as_str).unwrap_or("");
            let kind = classify_cell(value);
            if kind == "empty" {
                continue;
            }
            sampled += 1;
            if seen.is_none() {
                seen = Some(kind);
            } else if seen != Some(kind) {
                settled = Some("text");
                break;
            }
        }
        types.push(settled.or(seen).unwrap_or("text").to_string());
    }
    types
}

pub fn highlight_json(text: &str) -> String {
    let token_re = regex(
        r#"("(?:\\.|[^"\\])*")(\s*):|("(?:\\.|[^"\\])*")|\b(true|false|null)\b|(-?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?)"#,
    );
    let mut out = String::new();
    let mut last = 0usize;
    for captures in token_re.captures_iter(text) {
        let Some(whole) = captures.get(0) else {
            continue;
        };
        out.push_str(&escape_html(&text[last..whole.start()]));
        if let Some(key) = captures.get(1) {
            out.push_str("<span class=\"gb-tok-key\">");
            out.push_str(&escape_html(key.as_str()));
            out.push_str("</span>");
            out.push_str(&escape_html(
                captures.get(2).map(|m| m.as_str()).unwrap_or(""),
            ));
            out.push(':');
        } else if let Some(string) = captures.get(3) {
            out.push_str("<span class=\"gb-tok-str\">");
            out.push_str(&escape_html(string.as_str()));
            out.push_str("</span>");
        } else if let Some(boolean) = captures.get(4) {
            out.push_str("<span class=\"gb-tok-bool\">");
            out.push_str(&escape_html(boolean.as_str()));
            out.push_str("</span>");
        } else if let Some(number) = captures.get(5) {
            out.push_str("<span class=\"gb-tok-num\">");
            out.push_str(&escape_html(number.as_str()));
            out.push_str("</span>");
        }
        last = whole.end();
    }
    out.push_str(&escape_html(&text[last..]));
    out
}

const HASH_COMMENT_LANGS: &[&str] = &[
    "py", "python", "sh", "bash", "zsh", "yml", "yaml", "toml", "ini", "cfg", "conf", "rb", "pl",
    "r", "bas",
];
const DASH_COMMENT_LANGS: &[&str] = &["sql", "lua", "hs"];
const KEYWORDS: &str = r"\b(?:if|else|elif|then|end|for|while|do|return|function|func|fn|def|const|let|var|class|struct|enum|impl|trait|import|from|export|use|mod|pub|mut|match|case|switch|break|continue|async|await|try|catch|except|finally|throw|raise|new|this|self|super|static|void|int|float|double|char|bool|string|str|True|False|None|null|nil|true|false|SELECT|FROM|WHERE|INSERT|INTO|VALUES|UPDATE|DELETE|JOIN|LEFT|RIGHT|INNER|OUTER|CREATE|ALTER|DROP|TABLE|INDEX|GROUP|ORDER|BY|HAVING|LIMIT|OFFSET|AND|OR|NOT|NULL|PRIMARY|KEY|FOREIGN|REFERENCES)\b";

pub fn highlight_code(text: &str, lang: &str) -> String {
    let lang = lang.to_lowercase();
    let mut comment_parts: Vec<&str> = vec![r"//[^\n]*", r"/\*[\s\S]*?\*/"];
    if HASH_COMMENT_LANGS.contains(&lang.as_str()) {
        comment_parts.push(r"#[^\n]*");
    }
    if DASH_COMMENT_LANGS.contains(&lang.as_str()) {
        comment_parts.push(r"--[^\n]*");
    }
    if matches!(lang.as_str(), "html" | "xml" | "svg") {
        comment_parts.push(r"<!--[\s\S]*?-->");
    }
    let strings = r#""(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`"#;
    let pattern = format!(
        "({})|({})|({})|({})",
        comment_parts.join("|"),
        strings,
        r"\b\d+(?:\.\d+)?\b",
        KEYWORDS
    );
    let token_re = regex(&pattern);
    let mut out = String::new();
    let mut last = 0usize;
    for captures in token_re.captures_iter(text) {
        let Some(whole) = captures.get(0) else {
            continue;
        };
        if whole.as_str().is_empty() {
            continue;
        }
        out.push_str(&escape_html(&text[last..whole.start()]));
        let token_class = if captures.get(1).is_some() {
            "gb-tok-com"
        } else if captures.get(2).is_some() {
            "gb-tok-str"
        } else if captures.get(3).is_some() {
            "gb-tok-num"
        } else {
            "gb-tok-kw"
        };
        out.push_str("<span class=\"");
        out.push_str(token_class);
        out.push_str("\">");
        out.push_str(&escape_html(whole.as_str()));
        out.push_str("</span>");
        last = whole.end();
    }
    out.push_str(&escape_html(&text[last..]));
    out
}

pub fn highlight_log(text: &str) -> String {
    let err_re = regex(r"\b(ERROR|FATAL|CRITICAL|PANIC)\b");
    let warn_re = regex(r"\b(WARN|WARNING)\b");
    let info_re = regex(r"\b(INFO|NOTICE)\b");
    let debug_re = regex(r"\b(DEBUG|TRACE)\b");
    let ts_re = regex(
        r"\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:[.,]\d+)?(?:Z|[+-]\d{2}:?\d{2})?\b",
    );
    text.split('\n')
        .map(|line| {
            let mut out = escape_html(line);
            out = err_re
                .replace_all(&out, "<span class=\"gb-tok-err\">${1}</span>")
                .into_owned();
            out = warn_re
                .replace_all(&out, "<span class=\"gb-tok-warn\">${1}</span>")
                .into_owned();
            out = info_re
                .replace_all(&out, "<span class=\"gb-tok-info\">${1}</span>")
                .into_owned();
            out = debug_re
                .replace_all(&out, "<span class=\"gb-tok-debug\">${1}</span>")
                .into_owned();
            out = ts_re
                .replace_all(&out, "<span class=\"gb-tok-ts\">${0}</span>")
                .into_owned();
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

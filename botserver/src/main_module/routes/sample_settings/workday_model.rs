//! Model helpers for persisted sample workday runs (#4244).

use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use base64::Engine;
use sha2::{Digest, Sha256};

/// Fixed origin from issue #4244: the server sends no cookies or GitHub
/// credentials and resolves every catalog-relative path against this origin.
pub(super) const CATALOG_ORIGIN: &str = "https://raw.githubusercontent.com/generalbots/botsampledocs/main/";
pub(super) const CATALOG_URL: &str =
    "https://raw.githubusercontent.com/generalbots/botsampledocs/main/catalog.json";

pub(super) const MAX_CATALOG_BYTES: usize = 2 * 1024 * 1024;
pub(super) const MAX_PACK_BYTES: usize = 8 * 1024 * 1024;
pub(super) const MAX_ASSET_BYTES: usize = 4 * 1024 * 1024;
pub(super) const HTTP_TIMEOUT_SECS: u64 = 30;
pub(super) const CREDENTIAL_TTL_SECS: i64 = 24 * 60 * 60;
pub(super) const SESSION_TTL_SECS: i64 = 12 * 60 * 60;

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(super) fn token_hash(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

/// Resolves a catalog path. Absolute URLs, traversal, backslashes, schemes,
/// queries and fragments are refused; the fixed origin is never taken from the
/// catalog itself.
pub(super) fn resolve_catalog_url(path: &str) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.chars().any(char::is_control)
    {
        return Err("unsafe catalog asset path".to_string());
    }
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err("unsafe catalog asset path".to_string());
        }
    }
    Ok(format!("{CATALOG_ORIGIN}{trimmed}"))
}

/// Validates that an archive member is a regular relative path.
pub(super) fn safe_archive_path(name: &str) -> bool {
    if name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name.chars().any(char::is_control)
    {
        return false;
    }
    !name
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
}

pub(super) fn generate_password() -> String {
    let mut bytes = [0u8; 24];
    let mut rng = OsRng;
    rng.fill_bytes(&mut bytes);
    format!("Gb!{}9aA", hex::encode(bytes))
}

pub(super) fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| format!("sample participant password hash failed: {error}"))
}

pub(super) fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub(super) fn mime_for(filename: &str) -> &'static str {
    let ext = filename
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "eml" => "message/rfc822",
        "ics" => "text/calendar; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "txt" | "md" | "ftl" => "text/plain; charset=utf-8",
        "json" => "application/json",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

pub(super) fn role_title(role: &str) -> &'static str {
    match role {
        "operations" => "Operations Coordinator",
        "review" => "Reviewer",
        "communications" => "Communications Lead",
        "inventory" => "Inventory Coordinator",
        "service" => "Service Owner",
        _ => "Colleague",
    }
}

/// Folder labels required by the workday scenario: team, current cases,
/// meetings, commercial records, archive plus Education's two extra folders.
pub(super) fn folder_labels(template_id: &str, locale: &str) -> Vec<(String, String)> {
    let names: [&str; 7] = match locale {
        "pt-BR" => ["Equipe", "Casos atuais", "Reuniões", "Registros comerciais", "Arquivo", "Turmas", "Materiais de aula"],
        "es" => ["Equipo", "Casos actuales", "Reuniones", "Registros comerciales", "Archivo", "Clases", "Materiales de clase"],
        "fr" => ["Équipe", "Dossiers en cours", "Réunions", "Documents commerciaux", "Archives", "Classes", "Supports de cours"],
        "de" => ["Team", "Aktuelle Fälle", "Besprechungen", "Geschäftsunterlagen", "Archiv", "Klassen", "Unterrichtsmaterialien"],
        "it" => ["Team", "Casi attuali", "Riunioni", "Documenti commerciali", "Archivio", "Classi", "Materiali didattici"],
        "ru" => ["Команда", "Текущие дела", "Встречи", "Коммерческие документы", "Архив", "Классы", "Учебные материалы"],
        "ja" => ["チーム", "進行中の案件", "会議", "商務記録", "アーカイブ", "クラス", "授業資料"],
        "ko" => ["팀", "진행 중인 사례", "회의", "상업 기록", "보관함", "학급", "수업 자료"],
        "zh-CN" => ["团队", "当前案件", "会议", "商务记录", "归档", "班级", "课程材料"],
        _ => ["Team", "Current cases", "Meetings", "Commercial records", "Archive", "Classes", "Lesson materials"],
    };
    let mut out = vec![
        ("team".to_string(), names[0].to_string()),
        ("cases".to_string(), names[1].to_string()),
        ("meetings".to_string(), names[2].to_string()),
        ("commercial".to_string(), names[3].to_string()),
        ("archive".to_string(), names[4].to_string()),
    ];
    if template_id == "education" {
        out.push(("classes".to_string(), names[5].to_string()));
        out.push(("materials".to_string(), names[6].to_string()));
    }
    out
}

#[derive(Debug, Default, Clone)]
pub(super) struct ParsedEmail {
    pub(super) subject: String,
    pub(super) from: String,
    pub(super) to: String,
    pub(super) cc: String,
    pub(super) message_id: String,
    pub(super) date: String,
    pub(super) body: String,
}

fn decode_encoded_words(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find("=?") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("?=") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = &after[..end];
        let parts: Vec<&str> = token.splitn(3, '?').collect();
        if parts.len() == 3 && (parts[1].eq_ignore_ascii_case("b") || parts[1].eq_ignore_ascii_case("B")) {
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(parts[2])
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .unwrap_or_else(|| format!("=?{token}?="));
            out.push_str(&decoded);
        } else {
            out.push_str(&format!("=?{token}?="));
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

pub(super) fn parse_eml(bytes: &[u8]) -> ParsedEmail {
    let text = String::from_utf8_lossy(bytes);
    let normalized = text.replace("\r\n", "\n");
    let (head, body) = normalized.split_once("\n\n").unwrap_or((&normalized, ""));
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in head.lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = headers.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let find = |name: &str| -> String {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| decode_encoded_words(value))
            .unwrap_or_else(String::new)
    };
    let body_text = extract_text_part(body);
    ParsedEmail {
        subject: find("subject"),
        from: find("from"),
        to: find("to"),
        cc: find("cc"),
        message_id: find("message-id"),
        date: find("date"),
        body: body_text,
    }
}

fn decode_quoted_printable(input: &str) -> String {
    fn hex_value(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'=' {
            if index + 1 < bytes.len() && bytes[index + 1] == b'\n' {
                index += 2;
                continue;
            }
            if index + 2 < bytes.len()
                && bytes[index + 1] == b'\r'
                && bytes[index + 2] == b'\n'
            {
                index += 3;
                continue;
            }
            if index + 2 < bytes.len() {
                if let (Some(high), Some(low)) =
                    (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
                {
                    out.push(high * 16 + low);
                    index += 3;
                    continue;
                }
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn extract_text_part(body: &str) -> String {
    let quoted_printable = body.to_ascii_lowercase().contains("quoted-printable");
    let mut lines = Vec::new();
    let mut in_text = !body.contains("Content-Type:");
    let mut skip_part = false;
    for line in body.lines() {
        let lower = line.to_ascii_lowercase();
        if line.starts_with("--") {
            in_text = false;
            skip_part = false;
            continue;
        }
        if lower.starts_with("content-type:") {
            in_text = lower.contains("text/plain");
            skip_part = !in_text;
            continue;
        }
        if skip_part || !in_text {
            continue;
        }
        if lower.starts_with("content-transfer-encoding:")
            || lower.starts_with("content-disposition:")
            || lower.starts_with("content-language:")
            || lower.starts_with("mime-version:")
        {
            continue;
        }
        lines.push(line);
    }
    let joined = lines.join("\n").trim().to_string();
    if quoted_printable {
        decode_quoted_printable(&joined)
    } else {
        joined
    }
}

pub(super) fn parse_ics(bytes: &[u8]) -> serde_json::Value {
    let text = String::from_utf8_lossy(bytes);
    let mut fields = serde_json::Map::new();
    let mut summary = String::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = if let Some(next) = lines.clone().next() {
            if next.starts_with(' ') || next.starts_with('\t') {
                let mut folded = line.to_string();
                while let Some(cont) = lines.clone().next() {
                    if !(cont.starts_with(' ') || cont.starts_with('\t')) {
                        break;
                    }
                    folded.push_str(lines.next().unwrap_or("").trim_start());
                }
                folded
            } else {
                line.to_string()
            }
        } else {
            line.to_string()
        };
        if let Some(value) = line.strip_prefix("SUMMARY:") {
            summary = value.trim().to_string();
        }
        if let Some((key, value)) = line.split_once(':') {
            if matches!(key, "UID" | "DTSTART" | "DTEND" | "STATUS") {
                fields.insert(key.to_string(), serde_json::json!(value.trim()));
            }
        }
    }
    fields.insert("summary".to_string(), serde_json::json!(summary));
    serde_json::Value::Object(fields)
}

pub(super) fn localized(locale: &botcore::i18n::Locale, key: &str, fallback: &str) -> String {
    let value = botcore::i18n::t(locale, key);
    if value.is_empty() || value == format!("[{key}]") {
        fallback.to_string()
    } else {
        value
    }
}

/// Replace one cell's cached `<v>` value in the generated JavaScript-free XLSX
/// sheet XML. Formula cells keep their `<f>`; numeric/string cells update the
/// cached value. Returns `None` when the cell or workbook shape is unknown.
pub(super) fn set_xlsx_cell(sheet_xml: &str, cell: &str, value: &str) -> Option<String> {
    let needle = format!("r=\"{cell}\"");
    let pos = sheet_xml.find(&needle)?;
    let start = sheet_xml[..pos].rfind("<x:c ")?;
    let end_rel = sheet_xml[pos..].find("</x:c>")? + pos + "</x:c>".len();
    let tag = &sheet_xml[start..end_rel];
    let v_start_rel = tag.find("<x:v>")?;
    let v_end_rel = tag[v_start_rel..].find("</x:v>")? + v_start_rel + "</x:v>".len();
    let mut replaced = String::with_capacity(tag.len() + value.len());
    replaced.push_str(&tag[..v_start_rel]);
    replaced.push_str("<x:v>");
    replaced.push_str(value);
    replaced.push_str("</x:v>");
    replaced.push_str(&tag[v_end_rel..]);
    let mut out = String::with_capacity(sheet_xml.len() + value.len());
    out.push_str(&sheet_xml[..start]);
    out.push_str(&replaced);
    out.push_str(&sheet_xml[end_rel..]);
    Some(out)
}

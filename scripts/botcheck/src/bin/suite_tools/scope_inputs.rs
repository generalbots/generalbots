//! Suite ownership checks (#4163).
use super::*;

pub(super) fn registry_ids(root: &Path) -> Result<HashSet<String>, String> {
    let registry = root.join("botserver/src/apps/registry");
    let Ok(rx) = Regex::new(r#"id:\s*"([^"]+)""#) else {
        return Ok(HashSet::new());
    };
    let mut ids = HashSet::new();
    let entries =
        fs::read_dir(&registry).map_err(|error| format!("{}: {error}", registry.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let text =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        for captures in rx.captures_iter(&text) {
            if let Some(value) = captures.get(1) {
                ids.insert(value.as_str().to_string());
            }
        }
    }
    Ok(ids)
}

pub(super) fn registry_owners(root: &Path) -> Result<HashMap<String, String>, String> {
    let ownership = root.join(OWNERSHIP);
    let text = fs::read_to_string(&ownership)
        .map_err(|error| format!("{}: {error}", ownership.display()))?;
    let rx = Regex::new(r#"^\s*\("([^"]+)",\s*"([^"]+)",\s*AppStatus::"#)
        .map_err(|error| format!("{OWNERSHIP}: owner regex: {error}"))?;
    let mut owners = HashMap::new();
    for line in text.lines() {
        if let Some(captures) = rx.captures(line) {
            if let (Some(app), Some(team)) = (captures.get(1), captures.get(2)) {
                owners.insert(app.as_str().to_string(), team.as_str().to_string());
            }
        }
    }
    if owners.is_empty() {
        return Err(format!("{OWNERSHIP}: no ownership rows found"));
    }
    Ok(owners)
}

pub(super) fn split_row(line: &str) -> Option<Vec<String>> {
    let fields: Vec<String> = line
        .trim()
        .split('|')
        .map(|field| field.trim().to_string())
        .collect();
    if fields.len() != 7
        || !fields[0].is_empty()
        || !fields[6].is_empty()
        || fields[1..6].iter().any(|field| field.is_empty())
    {
        return None;
    }
    Some(fields[1..6].to_vec())
}

pub(super) fn parse_resource_cell(cell: &str) -> Option<(String, String, String)> {
    let mut parts = cell.splitn(3, '·');
    let id_part = parts.next()?.trim();
    let operation = parts.next()?.trim();
    let description = parts.next()?.trim();
    let id = id_part.strip_prefix('`')?.strip_suffix('`')?.trim();
    if id.is_empty() || operation.is_empty() || description.is_empty() {
        return None;
    }
    if id.starts_with('-')
        || id.ends_with('-')
        || !id
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return None;
    }
    Some((id.to_string(), operation.to_string(), description.to_string()))
}

fn normalize_lexical(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

pub(super) fn source_text(root: &Path, source: &str) -> Option<String> {
    let raw = source.trim_matches('`');
    let candidate = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        root.join(raw)
    };
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let resolved = fs::canonicalize(&candidate)
        .ok()
        .or_else(|| normalize_lexical(&candidate))?;
    if !resolved.starts_with(&canonical_root) || !resolved.is_file() {
        return None;
    }
    let bytes = fs::read(&resolved).ok()?;
    Some(String::from_utf8_lossy(&bytes).to_string())
}

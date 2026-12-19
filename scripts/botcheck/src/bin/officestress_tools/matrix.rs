//! Feature matrix and corpus policy for the synthetic Office stress corpus (#2531).

pub const ISSUE: i64 = 2531;
pub const MIN_SIZE_MB: i64 = 5;
pub const MAX_SIZE_MB: i64 = 100;
pub const KINDS: [&str; 5] = ["docx", "xlsx", "pptx", "csv", "ods"];
pub const DEFAULT_SEED: u64 = 2531;

#[derive(Debug, Clone)]
pub enum Raw {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Null,
}

impl Raw {
    pub fn from_cli(text: &str) -> Self {
        Raw::Str(text.to_string())
    }

    pub fn repr(&self) -> String {
        match self {
            Raw::Int(value) => value.to_string(),
            Raw::Float(value) => py_float_repr(*value),
            Raw::Str(value) => format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'")),
            Raw::Bool(value) => {
                if *value {
                    "True".to_string()
                } else {
                    "False".to_string()
                }
            }
            Raw::Null => "None".to_string(),
        }
    }
}

pub fn py_float_repr(value: f64) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else if value.is_infinite() && value > 0.0 {
        "inf".to_string()
    } else if value.is_infinite() {
        "-inf".to_string()
    } else if value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub kind: String,
    pub size_mb: i64,
    pub seed: u64,
    pub units: i64,
    pub counts: Vec<(String, i64)>,
    pub target_bytes: i64,
}

impl Config {
    pub fn count(&self, feature: &str) -> i64 {
        self.counts
            .iter()
            .find(|(name, _)| name.as_str() == feature)
            .map(|(_, value)| *value)
            .unwrap_or(0)
    }

    pub fn features(&self) -> Vec<String> {
        self.counts.iter().map(|(name, _)| name.clone()).collect()
    }
}

/// Ordered feature matrix: (feature name, weight, description).
pub fn feature_matrix(kind: &str) -> Option<&'static [(&'static str, f64, &'static str)]> {
    match kind {
        "docx" => Some(&[
            ("paragraphs", 1.00, "word/document.xml <w:p> body paragraphs"),
            ("tables", 0.05, "word/document.xml <w:tbl> tables with seeded cells"),
            ("tracking", 0.10, "word/document.xml <w:ins>/<w:del> tracked revisions"),
            ("comments", 0.04, "word/comments.xml <w:comment> + document anchors"),
            ("images", 0.02, "word/media/imageN.png + <w:drawing> references"),
            ("charts", 0.01, "word/charts/chartN.xml + <w:drawing> references"),
        ]),
        "xlsx" => Some(&[
            ("cells", 1.00, "xl/worksheets/sheet1.xml <c> value cells"),
            ("formulas", 0.20, "sheet1.xml <c><f> formula cells"),
            ("shared_strings", 0.30, "xl/sharedStrings.xml + t=\"s\" cells"),
            ("tables", 0.02, "xl/tables/tableN.xml <table> definitions"),
            ("comments", 0.04, "xl/commentsN.xml <comment> notes"),
            ("images", 0.02, "xl/media/imageN.png + drawing references"),
            ("charts", 0.01, "xl/charts/chartN.xml + drawing references"),
        ]),
        "pptx" => Some(&[
            ("slides", 1.00, "ppt/slides/slideN.xml shape trees"),
            ("tables", 0.05, "slide <p:graphicFrame> <a:tbl> tables"),
            ("comments", 0.04, "ppt/commentAuthors.xml + slide comment parts"),
            ("images", 0.04, "ppt/media/imageN.png + <p:pic> references"),
            ("charts", 0.02, "ppt/charts/chartN.xml + graphicFrame references"),
        ]),
        "csv" => Some(&[("rows", 1.00, "plain UTF-8 data rows with fixed columns")]),
        "ods" => Some(&[
            ("cells", 1.00, "content.xml <table:table-cell> values"),
            ("formulas", 0.20, "content.xml table:formula attributes"),
        ]),
        _ => None,
    }
}

fn kind_names() -> String {
    let names: Vec<String> = KINDS.iter().map(|name| format!("'{name}'")).collect();
    format!("({})", names.join(", "))
}

fn feature_names(kind: &str) -> String {
    match feature_matrix(kind) {
        Some(specs) => {
            let names: Vec<String> = specs.iter().map(|(name, _, _)| format!("'{}'", *name)).collect();
            format!("({})", names.join(", "))
        }
        None => "()".to_string(),
    }
}

pub fn resolve_size_mb(value: &Raw) -> Result<i64, String> {
    let size = match value {
        Raw::Int(v) => *v as f64,
        Raw::Float(v) => *v,
        Raw::Bool(v) => {
            if *v {
                1.0
            } else {
                0.0
            }
        }
        Raw::Str(text) => {
            let trimmed = text.trim();
            let lower = trimmed.to_ascii_lowercase();
            let parsed = match lower.as_str() {
                "nan" | "+nan" | "-nan" => f64::NAN,
                "inf" | "+inf" | "infinity" | "+infinity" => f64::INFINITY,
                "-inf" | "-infinity" => f64::NEG_INFINITY,
                _ => trim_underscores(trimmed)
                    .parse::<f64>()
                    .map_err(|_| format!("size {} is not a number", value.repr()))?,
            };
            parsed
        }
        Raw::Null => return Err(format!("size {} is not a number", value.repr())),
    };
    if !size.is_finite() {
        return Err(format!("size {} must be finite", value.repr()));
    }
    let whole_float = size.trunc();
    if size != whole_float {
        return Err(format!("size {} MB must be a whole number", py_float_repr(size)));
    }
    if whole_float < i64::MIN as f64 || whole_float > i64::MAX as f64 {
        return Err(format!("size {} is outside the #{ISSUE} corpus policy [{MIN_SIZE_MB}, {MAX_SIZE_MB}] MB", value.repr()));
    }
    let whole = whole_float as i64;
    if !(MIN_SIZE_MB..=MAX_SIZE_MB).contains(&whole) {
        return Err(format!(
            "size {whole} MB is outside the #{ISSUE} corpus policy [{MIN_SIZE_MB}, {MAX_SIZE_MB}] MB"
        ));
    }
    Ok(whole)
}

fn trim_underscores(text: &str) -> String {
    if text.contains('_') {
        text.replace('_', "")
    } else {
        text.to_string()
    }
}

pub fn resolve_seed(value: &Raw) -> Result<u64, String> {
    let seed: i128 = match value {
        Raw::Bool(_) => return Err("seed must be an integer, not a boolean".to_string()),
        Raw::Int(v) => *v as i128,
        Raw::Float(v) => {
            if !v.is_finite() {
                return Err(format!("seed {} is not an integer", value.repr()));
            }
            v.trunc() as i128
        }
        Raw::Str(text) => text
            .trim()
            .parse::<i128>()
            .map_err(|_| format!("seed {} is not an integer", value.repr()))?,
        Raw::Null => return Err(format!("seed {} is not an integer", value.repr())),
    };
    if seed < 0 {
        return Err("seed must be non-negative".to_string());
    }
    u64::try_from(seed).map_err(|_| format!("seed {} is not an integer", value.repr()))
}

pub fn resolve_features(kind: &str, requested: Option<&[String]>) -> Result<Vec<String>, String> {
    let specs = feature_matrix(kind)
        .ok_or_else(|| format!("unsupported kind '{kind}'; expected one of {}", kind_names()))?;
    let Some(list) = requested else {
        return Ok(specs.iter().map(|(name, _, _)| (*name).to_string()).collect());
    };
    let mut names: Vec<String> = Vec::new();
    for name in list {
        if !specs.iter().any(|(candidate, _, _)| *candidate == name.as_str()) {
            return Err(format!(
                "feature '{name}' is not available for {kind}; choose from {}",
                feature_names(kind)
            ));
        }
        if !names.iter().any(|existing| existing == name) {
            names.push(name.clone());
        }
    }
    if names.is_empty() {
        return Err("at least one feature must be selected".to_string());
    }
    Ok(names)
}

pub fn split_features(requested: &str) -> Vec<String> {
    requested
        .split(',')
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string())
        .collect()
}

pub fn derive_counts(kind: &str, units: i64, features: &[String]) -> Result<Vec<(String, i64)>, String> {
    if units < 1 {
        return Err("units must be positive".to_string());
    }
    let specs = feature_matrix(kind)
        .ok_or_else(|| format!("unsupported kind '{kind}'; expected one of {}", kind_names()))?;
    let mut counts = Vec::new();
    for name in features {
        let weight = specs
            .iter()
            .find(|(candidate, _, _)| *candidate == name.as_str())
            .map(|(_, weight, _)| *weight)
            .ok_or_else(|| format!("feature '{name}' is not available for {kind}"))?;
        let derived = (units as f64 * weight) as i64;
        counts.push((name.clone(), derived.max(1)));
    }
    Ok(counts)
}

pub fn resolve_config(
    kind: &str,
    size_mb: &Raw,
    seed: &Raw,
    features: Option<&[String]>,
    units: Option<&Raw>,
) -> Result<Config, String> {
    let resolved_kind = kind.to_lowercase();
    let whole = resolve_size_mb(size_mb)?;
    let resolved_seed = resolve_seed(seed)?;
    let selected = resolve_features(&resolved_kind, features)?;
    let target_bytes = whole
        .checked_mul(1024 * 1024)
        .ok_or_else(|| format!("size {whole} MB is outside the #{ISSUE} corpus policy"))?;
    let resolved_units = match units {
        None => (target_bytes / 16384).max(8).min(4096),
        Some(raw) => {
            let value = match raw {
                Raw::Bool(_) => return Err("units must be a positive integer".to_string()),
                Raw::Int(v) => *v,
                _ => return Err("units must be a positive integer".to_string()),
            };
            if value < 1 {
                return Err("units must be positive".to_string());
            }
            value
        }
    };
    let counts = derive_counts(&resolved_kind, resolved_units, &selected)?;
    Ok(Config {
        kind: resolved_kind,
        size_mb: whole,
        seed: resolved_seed,
        units: resolved_units,
        counts,
        target_bytes,
    })
}

/// Convenience helper for internal callers that pass integer size/seed.
pub fn resolve_simple(
    kind: &str,
    size_mb: i64,
    seed: u64,
    features: Option<&[String]>,
    units: Option<i64>,
) -> Result<Config, String> {
    let units_raw = units.map(Raw::Int);
    resolve_config(kind, &Raw::Int(size_mb), &Raw::Int(seed as i64), features, units_raw.as_ref())
}

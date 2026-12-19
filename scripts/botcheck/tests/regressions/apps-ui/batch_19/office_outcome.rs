use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Target {
    pub bucket: Option<String>,
    pub path: Option<String>,
    pub in_place: bool,
}

#[derive(Clone, Debug)]
pub struct PatchWarning {
    pub code: String,
    pub params: BTreeMap<String, Value>,
}

#[derive(Clone, Debug)]
pub struct Patch {
    pub preserved: Option<f64>,
    pub reemitted: Option<f64>,
    pub warnings: Vec<PatchWarning>,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub kind: String,
    pub ok: bool,
    pub id: Option<String>,
    pub target: Option<Target>,
    pub fidelity: Option<String>,
    pub reason: Option<String>,
    pub preserved: Option<f64>,
    pub reemitted: Option<f64>,
    pub warning_count: i64,
    pub warnings: Vec<String>,
    pub patch: Option<Patch>,
    pub untouched: Option<Target>,
    pub classification: Option<Value>,
    pub message: Option<String>,
    pub filename: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub kind: Option<String>,
    pub app: Option<String>,
    pub filename: Option<String>,
}

pub fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        other => other.to_string(),
    }
}

pub fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn string_or_null(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::Bool(true)) => Some("true".to_string()),
        _ => None,
    }
}

fn truthy_string(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

pub fn number_or_null(value: &Value) -> Option<f64> {
    match value {
        Value::Null => None,
        Value::String(text) if text.is_empty() => None,
        Value::Number(number) => number.as_f64().filter(|value| value.is_finite()),
        Value::String(text) => text
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite()),
        Value::Bool(true) => Some(1.0),
        Value::Bool(false) => Some(0.0),
        _ => None,
    }
}

fn pick_number(values: &[Option<&Value>]) -> Option<f64> {
    for value in values {
        if let Some(value) = value {
            if let Some(parsed) = number_or_null(value) {
                return Some(parsed);
            }
        }
    }
    None
}

fn warning_codes(input: &Value) -> Vec<String> {
    let list = input
        .get("warnings")
        .filter(|value| !matches!(value, Value::Null))
        .or_else(|| {
            input
                .get("passthrough_warnings")
                .filter(|value| !matches!(value, Value::Null))
        })
        .or_else(|| {
            input
                .get("warning_codes")
                .filter(|value| !matches!(value, Value::Null))
        });
    let Some(list) = list else {
        return Vec::new();
    };
    let mut codes = Vec::new();
    let mut add_item = |item: &Value| match item {
        Value::Object(map) => {
            if let Some(Value::String(code)) = map.get("code") {
                if !code.is_empty() {
                    codes.push(code.clone());
                }
            }
        }
        Value::String(text) => {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                codes.push(trimmed.to_string());
            }
        }
        _ => {}
    };
    match list {
        Value::String(text) => {
            for item in text.split(',') {
                add_item(&Value::String(item.to_string()));
            }
        }
        Value::Array(items) => {
            for item in items {
                add_item(item);
            }
        }
        _ => {}
    }
    codes
}

fn patch_warnings(patch: Option<&Value>) -> Vec<PatchWarning> {
    let Some(patch) = patch.and_then(Value::as_object) else {
        return Vec::new();
    };
    let Some(Value::Array(items)) = patch.get("warnings") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for warning in items {
        let Some(map) = warning.as_object() else {
            continue;
        };
        let code = match map.get("code").and_then(Value::as_str) {
            Some(code) if !code.is_empty() => code.to_string(),
            _ => continue,
        };
        let mut params = BTreeMap::new();
        for (key, value) in map {
            if key != "code" {
                params.insert(key.clone(), value.clone());
            }
        }
        out.push(PatchWarning { code, params });
    }
    out
}

fn save_target(value: Option<&Value>) -> Option<Target> {
    let map = value.and_then(Value::as_object)?;
    let bucket = truthy_string(map.get("bucket"));
    let path = truthy_string(map.get("path"));
    let in_place = map.get("in_place") == Some(&Value::Bool(true));
    if path.is_none() && bucket.is_none() {
        return None;
    }
    Some(Target {
        bucket,
        path,
        in_place,
    })
}

fn raw_target(value: Option<&Value>) -> Option<Target> {
    let map = value.and_then(Value::as_object)?;
    Some(Target {
        bucket: truthy_string(map.get("bucket")),
        path: truthy_string(map.get("path")),
        in_place: map.get("in_place") == Some(&Value::Bool(true)),
    })
}

fn write_back_reason(code: Option<&str>) -> Option<&'static str> {
    match code.unwrap_or("") {
        "write_denied" | "produce_failed" | "link_revoke_failed" | "storage_failed"
        | "write_timeout" | "retry_exhausted" => Some("write_failed"),
        _ => None,
    }
}

pub fn normalize(input: &Value, opts: &Options) -> Outcome {
    let empty = Value::Object(serde_json::Map::new());
    let response = if input.is_object() { input } else { &empty };
    let get = |key: &str| response.get(key);

    let write_back = get("write_back").filter(|value| value.is_object());
    let mut target = raw_target(get("target")).or_else(|| raw_target(get("save_target")));
    if target.is_none() {
        if let Some(wb) = write_back.and_then(Value::as_object) {
            let state = wb.get("state").and_then(Value::as_str);
            let path = truthy_string(wb.get("path"));
            if state == Some("ok") && path.is_some() {
                target = Some(Target {
                    bucket: truthy_string(wb.get("bucket")),
                    path,
                    in_place: wb.get("in_place") == Some(&Value::Bool(true)),
                });
            }
        }
    }

    let report = match get("passthrough")
        .filter(|value| value.is_object())
        .or_else(|| get("report").filter(|value| value.is_object()))
    {
        Some(value) => value,
        None => &empty,
    };
    let warnings = warning_codes(response);
    let patch_value = get("docx_patch")
        .filter(|value| value.is_object())
        .or_else(|| report.get("docx_patch").filter(|value| value.is_object()));
    let patch_reasons = patch_warnings(patch_value);
    let untouched = save_target(
        get("untouched_source").or_else(|| get("untouchedSource")),
    );
    let warning_count = match pick_number(&[
        get("passthrough_warning_count"),
        get("warning_count"),
        report.get("warning_count"),
    ]) {
        Some(value) => value as i64,
        None => (warnings.len() + patch_reasons.len()) as i64,
    };
    let mut fidelity = truthy_string(get("fidelity"))
        .or_else(|| truthy_string(get("save_fidelity")));
    let mut reason = truthy_string(get("reason"))
        .or_else(|| truthy_string(get("fidelity_reason")));
    let mut ok = get("success") != Some(&Value::Bool(false))
        && get("ok") != Some(&Value::Bool(false));
    if let Some(wb) = write_back.and_then(Value::as_object) {
        let state = wb.get("state").and_then(Value::as_str);
        if state == Some("pending_retry") || state == Some("failed") {
            ok = false;
            fidelity = Some("not_written".to_string());
            let code = wb.get("code").and_then(Value::as_str);
            reason = reason.or_else(|| write_back_reason(code).map(str::to_string));
            if reason.is_none() {
                reason = Some("write_failed".to_string());
            }
        }
    }
    if opts.app.as_deref() == Some("slides") && ok && fidelity.as_deref() == Some("model_only") {
        let identity = target
            .as_ref()
            .map(|target| target.path.is_some() || target.bucket.is_some())
            .unwrap_or(false);
        let durable = get("durable") == Some(&Value::Bool(true))
            || string_or_null(get("server_id")).is_some()
            || string_or_null(get("serverId")).is_some();
        if !identity && !durable {
            ok = false;
            reason = Some("not_persisted".to_string());
        }
    }
    if fidelity.is_none() {
        if let Some(target) = target.as_ref() {
            if target.in_place {
                fidelity = Some("in_place".to_string());
            }
        }
    }
    let patch = patch_value.map(|patch| Patch {
        preserved: patch.get("preserved").and_then(number_or_null),
        reemitted: patch.get("re_emitted").and_then(number_or_null),
        warnings: patch_reasons,
    });
    Outcome {
        kind: if opts.kind.as_deref() == Some("export") {
            "export".to_string()
        } else {
            "save".to_string()
        },
        ok,
        id: string_or_null(get("id")),
        target,
        fidelity,
        reason,
        preserved: pick_number(&[
            get("cells_preserved"),
            get("cellsPreserved"),
            report.get("cells_preserved"),
        ]),
        reemitted: pick_number(&[
            get("cells_reemitted"),
            get("cellsReemitted"),
            report.get("cells_reemitted"),
        ]),
        warning_count,
        warnings,
        patch,
        untouched,
        classification: get("classification")
            .filter(|value| !matches!(value, Value::Null))
            .cloned(),
        message: truthy_string(get("message")).or_else(|| truthy_string(get("error"))),
        filename: opts.filename.clone(),
    }
}

pub fn is_degraded(outcome: &Outcome) -> bool {
    if !outcome.ok {
        return true;
    }
    if outcome.untouched.is_some() {
        return true;
    }
    if outcome.warning_count > 0 {
        return true;
    }
    let Some(fidelity) = outcome.fidelity.as_deref() else {
        return false;
    };
    if fidelity == "html" {
        if let Some(target) = outcome.target.as_ref() {
            if !target.in_place {
                return true;
            }
        }
    }
    !matches!(
        fidelity,
        "preserved" | "in_place" | "html" | "model_only"
    )
}

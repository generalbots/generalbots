//! Route-template to sendable-path resolution for `api.exec` (#3180).
//!
//! The executor must validate the *same* string it transmits. Both steps live
//! here so they cannot drift apart again:
//!
//! - [`fill_path`] substitutes path params, rejecting any value that is not a
//!   single URL segment. A value containing `/`, `\`, `.`, `%`, a control byte,
//!   a space or a non-ASCII character could create a new segment, a dot-segment
//!   (`..`, `.`) or a percent escape — i.e. it could move the request away from
//!   the route the template names.
//! - [`resolve_path`] then applies RFC 3986 §5.2.4 `remove_dot_segments` to the
//!   filled path, requires that the normalized path still matches the template
//!   it was built from, and requires it to be a registered route. The returned
//!   string is the one put in the URL by [`loopback_url`] — byte-identical to
//!   what was checked.

use serde_json::Value;

/// Why a route template could not be turned into a sendable path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PathErrorKind {
    /// A `:name` / `{name}` in the template was never closed.
    UnterminatedParam,
    /// The caller did not supply a value for a template param.
    MissingParam,
    /// The param key is not in the substitution allowlist.
    ParamKeyNotAllowed,
    /// The param value would not stay inside one path segment.
    ParamNotOneSegment,
    /// The resolved path is not in `endpoint_inventory::all_routes()`.
    NotRegistered,
    /// Normalization would reach a different route than the template names.
    NormalizationChangedRoute,
}

/// Typed path-resolution error, with a message safe to show to the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PathError {
    kind: PathErrorKind,
    detail: String,
}

impl PathError {
    fn new(kind: PathErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for PathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.kind {
            PathErrorKind::UnterminatedParam => "unterminated path param",
            PathErrorKind::MissingParam => "missing path param",
            PathErrorKind::ParamKeyNotAllowed => "path param is not allowed",
            PathErrorKind::ParamNotOneSegment => "path param value is not a single path segment",
            PathErrorKind::NotRegistered => "endpoint is not a registered route",
            PathErrorKind::NormalizationChangedRoute => "path normalization changed the endpoint",
        };
        write!(f, "{what}: {}", self.detail)
    }
}

impl std::error::Error for PathError {}

impl From<PathError> for String {
    fn from(err: PathError) -> Self {
        err.to_string()
    }
}

/// Characters allowed inside a path-param value: RFC 3986 `pchar` minus `%`
/// and `.`, ASCII only — exactly the set the URL encoder leaves untouched.
fn is_segment_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '-' | '_'
                | '~'
                | '!'
                | '$'
                | '&'
                | '\''
                | '('
                | ')'
                | '*'
                | '+'
                | ','
                | ';'
                | '='
                | ':'
                | '@'
        )
}

/// A path param is one segment: no separator, no dot-segment, no escape.
fn validate_param_value(key: &str, val: &str) -> Result<(), PathError> {
    if val.is_empty() {
        return Err(PathError::new(
            PathErrorKind::ParamNotOneSegment,
            format!("'{key}' is empty"),
        ));
    }
    match val.chars().find(|c| !is_segment_char(*c)) {
        Some(bad) => Err(PathError::new(
            PathErrorKind::ParamNotOneSegment,
            format!("'{key}' value {val:?} contains {bad:?}"),
        )),
        None => Ok(()),
    }
}

/// Path pattern to a concrete path using the provided params.
pub(super) fn fill_path(
    template: &str,
    params: &serde_json::Map<String, Value>,
    allowed_keys: &[&str],
) -> Result<String, PathError> {
    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(open) = rest.find(':').or_else(|| rest.find('{')) {
        out.push_str(&rest[..open]);
        let after = &rest[open..];
        let (key, consumed) = if let Some(stripped) = after.strip_prefix(':') {
            let end = stripped.find('/').unwrap_or(stripped.len());
            (stripped[..end].to_string(), end + 1)
        } else {
            let Some(close) = after.find('}') else {
                return Err(PathError::new(
                    PathErrorKind::UnterminatedParam,
                    format!("'{template}'"),
                ));
            };
            (after[1..close].to_string(), close + 1)
        };
        if !allowed_keys.contains(&key.as_str()) {
            return Err(PathError::new(
                PathErrorKind::ParamKeyNotAllowed,
                format!("'{key}'"),
            ));
        }
        let val = match params.get(&key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            _ => {
                return Err(PathError::new(
                    PathErrorKind::MissingParam,
                    format!("'{key}'"),
                ))
            }
        };
        validate_param_value(&key, &val)?;
        out.push_str(&val);
        rest = &after[consumed..];
    }
    out.push_str(rest);
    Ok(out)
}

/// RFC 3986 §5.2.4 `remove_dot_segments` for an absolute path.
fn normalize_path(path: &str) -> String {
    let mut input = path.to_string();
    let mut out = String::with_capacity(path.len());
    while !input.is_empty() {
        if let Some(rest) = input.strip_prefix("../") {
            input = rest.to_string();
        } else if let Some(rest) = input.strip_prefix("./") {
            input = rest.to_string();
        } else if let Some(rest) = input.strip_prefix("/./") {
            input = format!("/{rest}");
        } else if input == "/." {
            input = "/".to_string();
        } else if let Some(rest) = input.strip_prefix("/../") {
            input = format!("/{rest}");
            drop_last_segment(&mut out);
        } else if input == "/.." {
            input = "/".to_string();
            drop_last_segment(&mut out);
        } else if input == "." || input == ".." {
            input.clear();
        } else {
            let end = input
                .strip_prefix('/')
                .and_then(|r| r.find('/'))
                .map(|i| i + 1)
                .unwrap_or(input.len());
            out.push_str(&input[..end]);
            input.drain(..end);
        }
    }
    out
}

fn drop_last_segment(out: &mut String) {
    match out.rfind('/') {
        Some(pos) => out.truncate(pos),
        None => out.clear(),
    }
}

/// Validates that the endpoint is a registered route (defense in depth).
fn is_registered(method: &str, path: &str) -> bool {
    crate::core::bot::endpoint_inventory::all_routes()
        .any(|e| e.method == method && path_matches(e.path, path))
}

/// Template vs concrete path match, ignoring path params.
pub(super) fn path_matches(template: &str, concrete: &str) -> bool {
    let t = template
        .split('/')
        .map(|s| {
            if s.starts_with(':') || (s.starts_with('{') && s.ends_with('}')) {
                "{}"
            } else {
                s
            }
        })
        .collect::<Vec<_>>();
    let c = concrete.split('/').collect::<Vec<_>>();
    t.len() == c.len() && t.iter().zip(c.iter()).all(|(a, b)| *a == "{}" || a == b)
}

/// Fills the template, normalizes the concrete path and validates it. The
/// returned string is exactly what must go into the URL: the checked path *is*
/// the sent path (#3180).
pub(super) fn resolve_path(
    method: &str,
    template: &str,
    params: &serde_json::Map<String, Value>,
    allowed_keys: &[&str],
) -> Result<String, PathError> {
    let filled = fill_path(template, params, allowed_keys)?;
    let path = normalize_path(&filled);
    // Belt and braces: normalization may only tidy the path, never move it to
    // another route than the template names.
    if !path_matches(template, &path) {
        return Err(PathError::new(
            PathErrorKind::NormalizationChangedRoute,
            format!("{filled} -> {path} no longer matches {template}"),
        ));
    }
    if !is_registered(method, &path) {
        return Err(PathError::new(
            PathErrorKind::NotRegistered,
            format!("{method} {path}"),
        ));
    }
    Ok(path)
}

/// Loopback URL for an already validated path (appended verbatim).
pub(super) fn loopback_url(base: &str, path: &str) -> String {
    format!("{}{path}", base.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KEYS: &[&str] = &["id", "user_id", "workspace_id"];

    fn map(pairs: &[(&str, &str)]) -> serde_json::Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), json!(v)))
            .collect()
    }

    fn fill(template: &str, pairs: &[(&str, &str)]) -> Result<String, PathError> {
        fill_path(template, &map(pairs), KEYS)
    }

    #[test]
    fn test_fill_path() {
        assert_eq!(
            fill("/api/tickets/:id/status", &[("id", "abc-123")])
                .ok()
                .as_deref(),
            Some("/api/tickets/abc-123/status")
        );
        // Missing param still errors.
        assert!(fill(
            "/api/workspaces/{workspace_id}/members/{user_id}",
            &[("user_id", "u1")]
        )
        .is_err());
    }

    #[test]
    fn test_path_matches() {
        assert!(path_matches("/api/tickets/:id", "/api/tickets/abc"));
        assert!(path_matches(
            "/api/tickets/{id}/comments",
            "/api/tickets/5/comments"
        ));
        assert!(!path_matches("/api/tickets/:id", "/api/users/abc"));
        assert!(!path_matches("/api/tickets/:id", "/api/tickets"));
    }

    #[test]
    fn test_is_registered() {
        // These exist in ALL_ROUTES.
        assert!(is_registered("GET", "/api/crm/contacts"));
        assert!(is_registered("GET", "/api/banking/diagnosis"));
        // Never allow an arbitrary path.
        assert!(!is_registered("GET", "/api/../../etc/passwd"));
    }

    /// #3180 — a path param is one segment; these values must never reach the
    /// request. `%2e%2e` matters because the URL layer would decode it.
    #[test]
    fn test_dot_segment_param_values_are_rejected() {
        for bad in ["..", ".", "%2e%2e", "a/b"] {
            let err = resolves("GET", "/api/tickets/:id/status", &[("id", bad)]).err();
            assert!(
                matches!(
                    &err,
                    Some(PathError {
                        kind: PathErrorKind::ParamNotOneSegment,
                        ..
                    })
                ),
                "value {bad:?} must be rejected, got {err:?}"
            );
        }
        // Same rule for separators, escapes, control bytes and spaces.
        for bad in ["a\\b", "a%2f", "a\tb", "a b", "../a"] {
            let err = resolves("GET", "/api/tickets/:id/status", &[("id", bad)]).err();
            assert!(
                matches!(
                    &err,
                    Some(PathError {
                        kind: PathErrorKind::ParamNotOneSegment,
                        ..
                    })
                ),
                "value {bad:?} must be rejected, got {err:?}"
            );
        }
    }

    #[test]
    fn test_normal_param_value_still_resolves() {
        // `/api/attendant/agents/:id/status` is a real route (PUT).
        let resolved = resolves("PUT", "/api/attendant/agents/:id/status", &[("id", "123")]);
        assert_eq!(
            resolved.ok().as_deref(),
            Some("/api/attendant/agents/123/status")
        );
    }

    fn resolves(method: &str, template: &str, pairs: &[(&str, &str)]) -> Result<String, PathError> {
        resolve_path(method, template, &map(pairs), KEYS)
    }

    /// The validated path must be byte-identical to the path the URL carries.
    #[test]
    fn test_validated_path_is_the_sent_path() {
        let base = "http://127.0.0.1:8080";
        let resolved = resolves("PUT", "/api/attendant/agents/:id/status", &[("id", "123")]);
        assert_eq!(
            resolved.as_ref().ok().map(String::as_str),
            Some("/api/attendant/agents/123/status")
        );
        if let Ok(path) = resolved {
            let url = loopback_url(base, &path);
            assert_eq!(url, format!("{base}{path}"));
            let sent = reqwest::Url::parse(&url).ok().map(|u| u.path().to_string());
            assert_eq!(sent.as_deref(), Some(path.as_str()));
        }
    }

    /// A path whose normalization leaves its template is refused, even when the
    /// normalized form happens to be a registered route.
    #[test]
    fn test_normalization_cannot_change_the_route() {
        let err = resolves("GET", "/api/../api/admin/bots", &[]).err();
        assert!(
            matches!(
                &err,
                Some(PathError {
                    kind: PathErrorKind::NormalizationChangedRoute,
                    ..
                })
            ),
            "dot-segments in a template must not move the route, got {err:?}"
        );
    }

    #[test]
    fn test_normalize_path() {
        assert_eq!(normalize_path("/api/tickets/../status"), "/api/status");
        assert_eq!(
            normalize_path("/api/tickets/./status"),
            "/api/tickets/status"
        );
        assert_eq!(
            normalize_path("/api/tickets/123/status"),
            "/api/tickets/123/status"
        );
        assert_eq!(normalize_path("/a/b/c/../../d"), "/a/d");
        assert_eq!(normalize_path("/a/.."), "/");
    }

    #[test]
    fn test_unregistered_path_is_rejected() {
        let err = resolves("GET", "/api/nope/:id", &[("id", "1")]).err();
        assert!(
            matches!(
                &err,
                Some(PathError {
                    kind: PathErrorKind::NotRegistered,
                    ..
                })
            ),
            "unregistered route must be rejected, got {err:?}"
        );
    }
}

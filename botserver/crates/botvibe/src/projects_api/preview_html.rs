//! Pure URL/shim matching for the dev-VM preview proxy.
//!
//! Kept free of database/proxy dependencies so it can be exercised directly by
//! the offline botcheck regression tests.

use super::preview_html_markup::{inject_shim, rewrite_html_urls};

/// Percent-encode a path for use as a query-parameter value. Keeps only `/` and
/// unreserved characters readable; encodes `?`, `&`, `=`, `+`, `%` etc. so the
/// whole original URL (path + query) round-trips through `Query<VmPreviewQuery>`
/// without being split at the first `&`.
pub(crate) fn urlencode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

const PREVIEW_SHIM_TEMPLATE: &str = r##"<script>/* gb vm-preview proxy shim */
(function(){
  var W = typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this);
  var base = __GB_PROXY_BASE__;
  var docPath = __GB_DOC_PATH__;
  function splitUrl(value) {
    var hash = "";
    var hashAt = value.indexOf("#");
    if (hashAt >= 0) { hash = value.slice(hashAt); value = value.slice(0, hashAt); }
    var query = "";
    var queryAt = value.indexOf("?");
    if (queryAt >= 0) { query = value.slice(queryAt); value = value.slice(0, queryAt); }
    return { path: value, query: query, hash: hash };
  }
  function hasScheme(value) {
    return /^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(value);
  }
  function normalizePath(path) {
    var segments = path.split("/");
    var out = [];
    for (var i = 0; i < segments.length; i++) {
      var segment = segments[i];
      if (segment === ".") continue;
      if (segment === "..") {
        if (out.length > 1) out.pop();
        continue;
      }
      out.push(segment);
    }
    var result = out.join("/");
    if (!result || result.charAt(0) !== "/") result = "/" + result;
    if ((path.charAt(path.length - 1) === "/" || /\/\.\.?$/.test(path)) &&
        result.charAt(result.length - 1) !== "/") result += "/";
    return result;
  }
  var doc = splitUrl(docPath || "/");
  var basePath = doc.path || "/";
  if (basePath.charAt(0) !== "/") basePath = "/" + basePath;
  function resolve(value) {
    var parts = splitUrl(value);
    var path = parts.path;
    if (path === "") {
      path = basePath;
      if (!parts.query) parts.query = doc.query;
    } else if (path.charAt(0) === "/") {
      path = normalizePath(path);
    } else {
      var slash = basePath.lastIndexOf("/");
      path = normalizePath(basePath.slice(0, slash + 1) + path);
    }
    return { target: path + parts.query, hash: parts.hash };
  }
  function encodePath(value) {
    return encodeURIComponent(value).replace(/[!'()*]/g, function (ch) {
      return "%" + ch.charCodeAt(0).toString(16).toUpperCase();
    });
  }
  function proxify(value) {
    if (typeof value !== "string" || !value) return value;
    if (value.charAt(0) === "#" || value.indexOf("//") === 0) return value;
    if (hasScheme(value)) return value;
    if (value.indexOf("/api/vibe/projects/") === 0) return value;
    var resolved = resolve(value);
    return base + encodePath(resolved.target) + resolved.hash;
  }
  var of = W.fetch;
  if (of) W.fetch = function(input, init) {
    return of.call(this, proxify(input), init);
  };
  var OX = W.XMLHttpRequest;
  if (OX && OX.prototype && OX.prototype.open) {
    var op = OX.prototype.open;
    OX.prototype.open = function(m, u) {
      var args = Array.prototype.slice.call(arguments);
      if (typeof u === "string") args[1] = proxify(u);
      return op.apply(this, args);
    };
  }
})();</script>"##;

/// Rewrite an HTML document served through the dev-VM preview proxy so the app
/// keeps working when embedded in a same-origin iframe.
///
/// Static `src`/`href` attributes are resolved against the actual app document
/// URL (directory + query) and routed through the proxy. The request shim is
/// inserted as the first child of `<head>` so inline app scripts cannot fetch
/// or open an XHR before routing is installed. Script/style/comment contents
/// are never rewritten.
pub(crate) fn transform_preview_html(
    html: &str,
    proxy_base: &str,
    document_path: &str,
) -> String {
    let document_path = normalize_document_path(document_path);
    let mut out = rewrite_html_urls(html, proxy_base, &document_path);
    let shim = preview_shim(proxy_base, &document_path);
    inject_shim(&mut out, &shim);
    out
}

pub(crate) fn preview_shim(proxy_base: &str, document_path: &str) -> String {
    PREVIEW_SHIM_TEMPLATE
        .replace("__GB_PROXY_BASE__", &js_string_literal(proxy_base))
        .replace("__GB_DOC_PATH__", &js_string_literal(document_path))
}

fn normalize_document_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return "/".to_string();
    }
    if trimmed.starts_with('/') {
        return trimmed.to_string();
    }
    let mut normalized = String::with_capacity(trimmed.len() + 1);
    normalized.push('/');
    normalized.push_str(trimmed);
    normalized
}

fn js_string_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn uri_has_scheme(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    for c in chars {
        match c {
            ':' => return true,
            c if c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.') => {}
            _ => return false,
        }
    }
    false
}

/// Split a URL into `(path, query-with-?, hash-with-#)`.
fn split_url(value: &str) -> (&str, &str, &str) {
    let (without_hash, hash) = match value.find('#') {
        Some(index) => (&value[..index], &value[index..]),
        None => (value, ""),
    };
    let (path, query) = match without_hash.find('?') {
        Some(index) => (&without_hash[..index], &without_hash[index..]),
        None => (without_hash, ""),
    };
    (path, query, hash)
}

fn normalize_path(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "." => {}
            ".." => {
                if out.len() > 1 {
                    out.pop();
                }
            }
            other => out.push(other),
        }
    }
    let mut result = out.join("/");
    if result.is_empty() || !result.starts_with('/') {
        result.insert(0, '/');
    }
    let ends_dot = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    if ends_dot && !result.ends_with('/') {
        result.push('/');
    }
    result
}

struct ResolvedUrl {
    path_query: String,
    hash: String,
}

fn resolve_relative(value: &str, document_path: &str) -> ResolvedUrl {
    let (base_path_raw, base_query, _) = split_url(document_path);
    let mut base_path = if base_path_raw.is_empty() {
        "/".to_string()
    } else {
        base_path_raw.to_string()
    };
    if !base_path.starts_with('/') {
        base_path.insert(0, '/');
    }
    let (raw_path, raw_query, hash) = split_url(value);
    let (path_part, query_part) = if raw_path.is_empty() {
        (
            base_path.clone(),
            if raw_query.is_empty() {
                base_query
            } else {
                raw_query
            },
        )
    } else if raw_path.starts_with('/') {
        (normalize_path(raw_path), raw_query)
    } else {
        let slash = base_path.rfind('/').map(|i| i + 1).unwrap_or(0);
        let mut joined = String::with_capacity(slash + raw_path.len());
        joined.push_str(&base_path[..slash]);
        joined.push_str(raw_path);
        (normalize_path(&joined), raw_query)
    };
    let mut path_query = path_part;
    path_query.push_str(query_part);
    ResolvedUrl {
        path_query,
        hash: hash.to_string(),
    }
}

pub(crate) fn rewrite_url_value(value: &str, proxy_base: &str, document_path: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("//")
        || uri_has_scheme(trimmed)
        || trimmed.starts_with("/api/vibe/projects/")
    {
        return value.to_string();
    }
    let resolved = resolve_relative(trimmed, document_path);
    let mut out = String::with_capacity(
        proxy_base.len() + resolved.path_query.len() + resolved.hash.len() + 16,
    );
    out.push_str(proxy_base);
    out.push_str(&urlencode_path(&resolved.path_query));
    out.push_str(&resolved.hash);
    out
}

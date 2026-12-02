//! Two actions the suite page may ask of the desktop shell: open a web link
//! in the person's default browser, and restart the whole application.
//!
//! The main WebView shows model-generated content, so the link command opens
//! only absolute `https` addresses with a host and no credentials: never a
//! file, a path, another scheme or a custom protocol handler.

use log::info;

/// Longest link the shell opens. Sign-in pages carry long query strings, so
/// the bound is generous, but it stays finite.
const MAX_LINK_LEN: usize = 2048;

/// Accepts only an absolute `https` link to a real host, without a user
/// name, password or control character, and no longer than [`MAX_LINK_LEN`].
fn external_link(raw: &str) -> Result<reqwest::Url, String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > MAX_LINK_LEN {
        return Err("invalid link".to_string());
    }
    if raw.chars().any(char::is_control) {
        return Err("invalid link".to_string());
    }
    let url = reqwest::Url::parse(raw).map_err(|_| "invalid link".to_string())?;
    if url.scheme() != "https" || url.host_str().unwrap_or_default().is_empty() {
        return Err("only https links can be opened".to_string());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("unsupported link".to_string());
    }
    if url.as_str().len() > MAX_LINK_LEN {
        return Err("invalid link".to_string());
    }
    Ok(url)
}

/// Tauri command: opens an `https` link in the person's default browser.
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let link = external_link(&url)?;
    opener::open(link.as_str()).map_err(|error| format!("could not open link: {error}"))
}

/// Tauri command: restarts the application. The exit goes through the same
/// `ExitRequested` handling as a quit from the tray (the sidecar and the data
/// stack stop), then Tauri releases the single-instance lock and starts the
/// program again.
#[tauri::command]
pub fn restart_app(app: tauri::AppHandle) {
    info!("restart requested by the suite");
    app.request_restart();
}

#[cfg(test)]
mod tests {
    use super::{external_link, MAX_LINK_LEN};

    #[test]
    fn external_links_are_restricted_to_https_pages() {
        assert!(external_link("https://example.com/page").is_ok());
        let long_query = format!("https://example.com/oauth/authorize?state={}", "a".repeat(1500));
        assert!(external_link(&long_query).is_ok());

        let over_long = format!("https://example.com/?q={}", "a".repeat(MAX_LINK_LEN));
        for hostile in [
            "http://example.com/page",
            "file:///etc/passwd",
            "file://server/share/x.exe",
            "javascript:alert(1)",
            "ms-settings:privacy",
            "https://user@example.com/",
            "https://user:pass@example.com/",
            "https://",
            "https:///",
            "//example.com/page",
            "C:\\Windows\\System32\\calc.exe",
            "https://example.com/\npage",
            "https://example.com/\u{7}page",
            "https://exa\tmple.com/",
            over_long.as_str(),
            "  ",
            "",
        ] {
            assert!(external_link(hostile).is_err(), "accepted: {hostile:?}");
        }
    }
}

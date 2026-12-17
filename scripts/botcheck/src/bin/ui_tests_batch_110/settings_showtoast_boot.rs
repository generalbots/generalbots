use super::support::{
    count_matches, find_index, line_count, list_html_files, read, read_path, repo_root,
    require_text,
};

const SETTINGS: &str = "botui/ui/suite/settings";
const PREVIEW: &str = "botui/ui/suite/settings/main/08_preview.js";
const P01: &str = "botui/ui/suite/settings/partials/01_profile_security.html";
const P03: &str = "botui/ui/suite/settings/partials/03_appearance_storage.html";
const P06: &str = "botui/ui/suite/settings/partials/06_dialogs.html";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/79_settings_showtoast_boot.js";

const GUARD_LINE: &str = "if (typeof showToast === \"function\") window.showToast = showToast;";
const ASSIGN: &str = "window.showToast = showToast;";
const CALL: &str = "showToast(";
const QCALL: &str = "window.showToast(";

fn hx_on_values(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0usize;
    loop {
        let index = match src[at..].find("hx-on") {
            Some(offset) => at + offset,
            None => break,
        };
        let quote = match src[index..].find("=\"") {
            Some(offset) => index + offset,
            None => {
                assert!(false, "hx-on without a quoted value at {index}");
                break;
            }
        };
        assert!(
            quote - index < 40,
            "hx-on without a quoted value at {index}"
        );
        let body_start = quote + 2;
        let end = match src[body_start..].find('"') {
            Some(offset) => body_start + offset,
            None => {
                assert!(false, "unterminated hx-on value at {index}");
                break;
            }
        };
        out.push(src[body_start..end].to_string());
        at = end + 1;
    }
    out
}

#[test]
fn every_inline_hx_on_toast_call_is_window_guarded() {
    let files = list_html_files(&repo_root().join(SETTINGS));
    assert!(
        files.len() > 10,
        "Settings surface must ship its HTML partials"
    );
    let mut sites = 0usize;
    for file in files {
        let src = read_path(&file);
        let root = repo_root();
        let rel = match file.strip_prefix(&root) {
            Ok(path) => path.display().to_string(),
            Err(_) => file.display().to_string(),
        };
        for value in hx_on_values(&src) {
            if !value.contains(CALL) {
                continue;
            }
            sites += 1;
            assert_eq!(
                count_matches(&value, CALL),
                count_matches(&value, QCALL),
                "unguarded bare showToast call in {rel}: {value}"
            );
            assert!(
                value.contains("window.showToast &&")
                    || value.contains("&& window.showToast)"),
                "inline toast call must be guarded in {rel}: {value}"
            );
        }
    }
    assert!(
        sites > 3,
        "at least four inline toast call sites must be covered by scan"
    );
}

#[test]
fn four_named_sites_and_dns_site_are_guarded_in_place() {
    let p01 = read(P01);
    let p03 = read(P03);
    let p06 = read(P06);
    require_text(
        &p01,
        "hx-on::after-request=\"if (event.detail.successful) { var m = window.gbT ? window.gbT('settings-profile-saved', 'Profile updated') : 'Profile updated'; window.showToast && window.showToast(m); }\"",
        "01 profile save inline handler window-guarded",
    );
    require_text(
        &p01,
        "hx-on::after-request=\"window.gbSettingsPasswordResult && window.gbSettingsPasswordResult(event)\"",
        "01 password change inline handler",
    );
    require_text(
        &p01,
        &format!(
            "hx-on::after-request=\"htmx.trigger('#sessions-list', 'load'); window.showToast && {QCALL}"
        ),
        "01 revoke sessions guard",
    );
    require_text(
        &p03,
        "hx-on::after-request=\"if (event.detail.successful && window.showToast) window.showToast((window.gbT || function (k, f) { return f; })('settings-notifications-saved'",
        "03 notifications saved guard",
    );
    require_text(
        &p06,
        &format!(
            "hx-on::after-request=\"if(event.detail.successful) {{ document.getElementById('register-dns-modal').close(); window.showToast && {QCALL}"
        ),
        "06 DNS guard",
    );
    require_text(
        &p03,
        "'settings-notifications-saved', 'Notification preferences saved'",
        "site 03 reuses existing i18n key and fallback",
    );
    assert_eq!(
        count_matches(&p03, "'settings-notifications-saved'"),
        1,
        "site 03 must not duplicate i18n key"
    );
}

#[test]
fn preview_js_cannot_clobber_global_showtoast_with_undefined() {
    let preview = read(PREVIEW);
    assert_eq!(
        count_matches(&preview, ASSIGN),
        1,
        "08_preview.js assigns global exactly once"
    );
    let assign_at = find_index(&preview, ASSIGN, "showToast installation");
    require_text(
        &preview,
        GUARD_LINE,
        "showToast assignment guarded by typeof-function check",
    );
    let guard_at = find_index(&preview, GUARD_LINE, "showToast guard line");
    assert_eq!(
        guard_at + GUARD_LINE.len(),
        assign_at + ASSIGN.len(),
        "guarded line is the single showToast assignment"
    );
    require_text(
        &preview,
        "var showToast = S.showToast;",
        "full implementation still sourced from S.showToast",
    );
    require_text(&preview, "togglePreviewMode", "08_preview.js API preserved");
    require_text(
        &preview,
        "gb-preview-changed",
        "08_preview.js preview wiring preserved",
    );
}

#[test]
fn showtoast_guard_is_wired_in_and_stays_small_and_scoped() {
    let src = read(GUARD);
    assert!(src.len() > 3000, "guard must be a non-trivial assertion set");
    assert!(line_count(&src) < 450, "guard must stay under 450 lines");
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/79_settings_showtoast_boot\")",
        "guard registered in webtest-office-fidelity.js to run in CI",
    );
    for path in [P01, P03, P06, PREVIEW] {
        let lines = line_count(&read(path));
        assert!(lines < 450, "{path} must stay under 450 lines, got {lines}");
    }
    assert_eq!(
        count_matches(&read(P01), &format!("window.showToast && {QCALL}")),
        2,
        "both profile/security toast calls are preserved"
    );
}

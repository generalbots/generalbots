//! Offline #4179 regressions for native platform integration added after the
//! first Desktop Edition pass: Windows per-window AppUserModelID, Windows and
//! macOS file-association consent runners, per-app macOS icons, Linux `%f`
//! file opening, exact pre-removal quit forwarding and bounds fallback.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn read(root: &Path, relative: &str) -> String {
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("could not read {relative}: {error}"))
}

fn contains(haystack: &str, needle: &str, context: &str) {
    assert!(haystack.contains(needle), "{context} must contain {needle:?}");
}

#[test]
fn windows_host_sets_per_window_app_user_model_id() {
    let root = repo_root();
    let module = read(&root, "botapp/src/desktop/app_user_model.rs");
    for needle in [
        "pub fn app_user_model_id_for_label",
        "org.generalbots.desktop.Launcher",
        "org.generalbots.desktop.app.{app_id}",
        "pub fn initialize_process",
        "pub fn apply_to_window",
        "SetCurrentProcessExplicitAppUserModelID",
        "SHGetPropertyStoreForWindow",
        "IID_IPROPERTY_STORE",
        "PKEY_APP_USER_MODEL_ID",
        "HasWindowHandle",
    ] {
        contains(&module, needle, "Windows AppUserModelID host module");
    }
    let windows = read(&root, "botapp/src/desktop/windows.rs");
    contains(
        &windows,
        "super::app_user_model::apply_to_window(&window, label)",
        "native window creation assigns the per-window identity",
    );
    contains(&windows, "app.primary_monitor()", "bounds fall back to the primary monitor");
    let app = read(&root, "botapp/src/desktop/app.rs");
    let lite = read(&root, "botapp/src/desktop/app_lite.rs");
    for source in [&app, &lite] {
        contains(source, "app_user_model::initialize_process()", "process identity initialized");
    }
    let cargo = read(&root, "botapp/Cargo.toml");
    contains(&cargo, "raw-window-handle", "botapp declares the raw window handle crate");
    let switch = read(&root, "desktop/windows/install-desktop.ps1");
    contains(&switch, "org.generalbots.desktop.app.", "shortcut AUMID matches the host mapping");
}

#[test]
fn file_association_runners_cover_windows_and_macos_without_writing_user_choice() {
    let root = repo_root();
    let runner = read(&root, "botapp/src/desktop/associations/runner/mod.rs");
    for needle in [
        "fn requires_consent",
        "fn consent_message",
        "ms-settings:defaultapps",
        "Confirm General Bots in Windows Default Apps",
    ] {
        contains(&runner, needle, "consent-aware association runner");
    }
    let windows = read(&root, "botapp/src/desktop/associations/runner/windows.rs");
    for needle in [
        "UserChoice",
        "parse_reg_query",
        "GeneralBots.",
        "reg query",
        "HKCU\\\\Software\\\\Classes",
        "is_safe_registry_token",
    ] {
        contains(&windows, needle, "Windows association runner");
    }
    assert!(
        !windows.contains("reg add") && !windows.contains("reg delete"),
        "Windows runner must not write registry defaults; consent goes through Default Apps"
    );
    let macos = read(&root, "botapp/src/desktop/associations/runner/macos.rs");
    for needle in [
        "com.apple.LaunchServices",
        "plutil",
        "LSHandlers",
        "parse_macos_default",
        "org.generalbots.desktop.app.",
        "mdfind",
    ] {
        contains(&macos, needle, "macOS association runner");
    }
    let apply = read(&root, "botapp/src/desktop/associations/apply.rs");
    for needle in [
        "requires_consent()",
        "consent_requested",
        "\"pending\".to_string()",
        "runner.open_settings()",
    ] {
        contains(&apply, needle, "pending consent flow in apply_with");
    }
    let tests = read(&root, "botapp/src/desktop/associations/tests.rs");
    for needle in [
        "consent_platforms_queue_pending_and_open_the_os_chooser_once",
        "consent_platform_refuses_unregistered_handlers",
        "windows_reg_query_only_returns_real_values",
        "macos_preferences_match_uti_mime_or_extension_and_normalize_ours",
    ] {
        contains(&tests, needle, "association runner regressions");
    }
    let safe = read(&root, "botapp/src/desktop/safe_command.rs");
    for allowed in ["\"reg\"", "\"plutil\"", "\"explorer\"", "\"open\"", "\"mdfind\""] {
        contains(&safe, allowed, "association commands are allowlisted");
    }
}

#[test]
fn pre_removal_quit_and_forwarded_requests_target_the_right_window() {
    let root = repo_root();
    let requests = read(&root, "botapp/src/desktop/requests.rs");
    for needle in [
        "pub fn is_quit_request",
        "--desktop-request-quit",
        "recognizes_the_package_pre_removal_quit_switch_exactly",
    ] {
        contains(&requests, needle, "desktop request parser");
    }
    let single = read(&root, "botapp/src/desktop/single_instance.rs");
    for needle in [
        "if is_quit_request(&args)",
        "super::quit::request_quit(app)",
        "pub(super) fn requested_window_labels",
        "focus_labels(app, &labels)",
        "forwarded_requests_focus_their_own_window_in_order",
    ] {
        contains(&single, needle, "single-instance host");
    }
    let tray = read(&root, "botapp/src/desktop/tray/mod.rs");
    contains(&tray, "TrayEvent::Quit", "tray event quit arm");
    let quit_arm = tray
        .split("TrayEvent::Quit =>")
        .nth(1)
        .unwrap_or_default();
    contains(&quit_arm, "crate::desktop::quit::request_quit(app)", "tray quit uses the coordinator");
    let prerm = read(&root, "desktop/linux/prerm.sh");
    contains(&prerm, "--desktop-request-quit", "package pre-removal sends the quit request");
    let app = read(&root, "botapp/src/desktop/app.rs");
    let lite = read(&root, "botapp/src/desktop/app_lite.rs");
    for source in [&app, &lite] {
        contains(source, "requests::is_quit_request", "first-launch quit flag handled");
    }
}

#[test]
fn linux_file_manager_launches_pass_the_selected_file_to_the_host() {
    let root = repo_root();
    let install = read(&root, "desktop/linux/install.sh");
    contains(&install, "--app ${app_id} %f", "Linux app desktop entry passes %f");
    let registration = read(&root, "botapp/src/desktop/desktop_registration.rs");
    for needle in [
        "pub fn app_exec_line",
        "--app {app_id} %f",
        "app_entries_declare_the_file_argument_field_code",
    ] {
        contains(&registration, needle, "wizard desktop registration app entry");
    }
    let linux_uninstall = read(&root, "desktop/linux/uninstall.sh");
    contains(&linux_uninstall, "file-associations.json", "Linux uninstall removes association ownership");
    let win_uninstall = read(&root, "desktop/windows/uninstall-desktop.ps1");
    contains(&win_uninstall, "file-associations.json", "Windows uninstall removes association ownership");
    let mac_uninstall = read(&root, "desktop/macos/uninstall-desktop.sh");
    contains(&mac_uninstall, "file-associations.json", "macOS uninstall removes association ownership");
    let macos = read(&root, "desktop/macos/install-desktop.sh");
    contains(&macos, "general-bots-${app_id}.icns", "macOS helper uses per-app icon");
    contains(&macos, "find_app_icon", "macOS helper resolves per-app icon");
}

#[test]
fn generated_per_app_icons_cover_macos_and_linux_windows_packaging() {
    let root = repo_root();
    let generator = read(&root, "scripts/botcheck/src/bin/generate-icons.rs");
    assert!(
        !generator.contains(".unwrap()"),
        "icon generator must not unwrap outside tests"
    );
    for needle in [
        "general-bots-{}.icns",
        "general-bots-{}.ico",
        "general-bots-{}.svg",
        "tint_image",
    ] {
        contains(&generator, needle, "icon generator");
    }
    let package = read(&root, "desktop/linux/package.sh");
    for needle in [
        "missing generated macOS icon for app",
        "ICON_STAGE/macos/general-bots-${app_id}.icns",
        "uninstall-desktop-macos.sh",
    ] {
        contains(&package, needle, "Linux packager stages macOS helpers and icons");
    }
    let install = read(&root, "desktop/macos/install-desktop.sh");
    for needle in [
        "find_app_icon \"$app_id\"",
        "GB_DESKTOP_ICON_DIR",
        "missing per-app icon for $app_id",
    ] {
        contains(&install, needle, "macOS installer per-app icon gate");
    }
}

#[test]
fn new_desktop_edition_files_stay_under_the_line_budget() {
    let root = repo_root();
    for relative in [
        "botapp/src/desktop/app_user_model.rs",
        "botapp/src/desktop/associations/mod.rs",
        "botapp/src/desktop/associations/catalog.rs",
        "botapp/src/desktop/associations/apply.rs",
        "botapp/src/desktop/associations/runner/mod.rs",
        "botapp/src/desktop/associations/runner/linux.rs",
        "botapp/src/desktop/associations/runner/windows.rs",
        "botapp/src/desktop/associations/runner/macos.rs",
        "botapp/src/desktop/associations/tests.rs",
    ] {
        let lines = read(&root, relative).lines().count();
        assert!(lines < 450, "{relative} has {lines} lines (limit 450)");
    }
}

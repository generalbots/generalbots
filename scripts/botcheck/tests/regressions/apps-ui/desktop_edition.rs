//! Offline regression coverage for the remaining #4179 Desktop Edition gaps:
//! generated icons, native per-app windows, coordinated quit, local file open,
//! Windows/macOS registration and uninstall hooks, and wizard summary.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
fn icons_are_generated_from_artwork_and_packaging_fails_on_catalog_gaps() {
    let root = repo_root();
    let generator = read(&root, "scripts/botcheck/src/bin/generate-icons.rs");
    for needle in [
        "let catalog = catalog.ok_or",
        "missing icon for",
        "missing route for",
        "duplicate desktop app id",
        "png_bytes",
        "write_ico",
        "write_icns",
        "general-bots-{}.icns",
        "let tint = color(&app.color)",
        "general-bots.ico",
        "general-bots.icns",
        "app_svg",
    ] {
        contains(&generator, needle, "icon generator");
    }
    let package = read(&root, "desktop/linux/package.sh");
    for needle in [
        "generate-icons",
        "missing generated icon for app",
        "missing generated icon size",
        "missing generated macOS icon for app",
        "ICON_STAGE/macos",
        "desktop icon generation or validation failed",
        "hicolor/",
        "general-bots.ico",
        "general-bots.icns",
    ] {
        contains(&package, needle, "Linux packager icon gate");
    }
    let install = read(&root, "desktop/linux/install.sh");
    for needle in [
        "copy_icon_sizes",
        "SCALABLE_ICON_DIR",
        "${icon_name}.svg",
        "Rolled back",
        "rollback_registration",
    ] {
        contains(&install, needle, "Linux installer icons/rollback");
    }
    contains(
        &package,
        "app_file=\"${app_route%%[?#]*}\"",
        "Linux packager route check strips query/fragment",
    );
    contains(
        &install,
        "route_file=\"${route%%[?#]*}\"",
        "Linux installer route check strips query/fragment",
    );

    let generator_bin = env!("CARGO_BIN_EXE_generate-icons");
    let good = Command::new(generator_bin)
        .arg("--root")
        .arg(&root)
        .arg("--validate-only")
        .output()
        .expect("run desktop icon generator");
    assert!(
        good.status.success(),
        "shipped catalog must validate: {}",
        String::from_utf8_lossy(&good.stderr)
    );

    let temp = std::env::temp_dir().join(format!("gb-4179-icons-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).expect("temp dir");
    let catalog = temp.join("apps.tsv");
    let write_catalog = |body: &str| {
        fs::write(&catalog, format!("id\ttitle\troute\tcategory\n{body}")).expect("catalog");
    };

    write_catalog("docs\tDocs\t/suite/docs/docs.html\toffice\ndocs\tDocs\t/suite/docs/docs.html\toffice\n");
    let dup = Command::new(generator_bin)
        .arg("--root").arg(&root)
        .arg("--catalog").arg(&catalog)
        .arg("--validate-only")
        .output()
        .expect("run desktop icon generator");
    assert!(!dup.status.success());
    assert!(String::from_utf8_lossy(&dup.stderr).contains("duplicate desktop app id"));

    write_catalog("docs\tDocs\t/suite/docs/does-not-exist.html\toffice\n");
    let missing_route = Command::new(generator_bin)
        .arg("--root").arg(&root)
        .arg("--catalog").arg(&catalog)
        .arg("--validate-only")
        .output()
        .expect("run desktop icon generator");
    assert!(!missing_route.status.success());
    assert!(String::from_utf8_lossy(&missing_route.stderr).contains("missing route for docs"));

    write_catalog("not-a-real-app\tNope\t/suite/docs/docs.html\toffice\n");
    let unknown = Command::new(generator_bin)
        .arg("--root").arg(&root)
        .arg("--catalog").arg(&catalog)
        .arg("--validate-only")
        .output()
        .expect("run desktop icon generator");
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("not in the registry"));

    // A fixture registry with no icon markup must fail the missing-icon gate.
    let fixture = temp.join("fixture-root");
    fs::create_dir_all(fixture.join("botui/ui/suite/js/window-manager")).expect("registry dir");
    fs::create_dir_all(fixture.join("botui/ui/suite/docs")).expect("docs dir");
    fs::write(fixture.join("botui/ui/suite/docs/docs.html"), "<div id=\"docs-app\"></div>").expect("route");
    let registry = read(&root, "botui/ui/suite/js/window-manager/01_registry.js");
    let stripped = registry
        .lines()
        .map(|line| {
            if line.contains("id: \"docs\"") {
                let start = line.find("icon: '").and_then(|marker| line[marker..].find('\'').map(|offset| marker + offset));
                let end = line.rfind("'");
                match (start, end) {
                    (Some(s), Some(e)) if e > s => format!("{}icon: ''''{}", &line[..s], &line[e + 1..]),
                    _ => line.to_string(),
                }
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(
        fixture.join("botui/ui/suite/js/window-manager/01_registry.js"),
        stripped,
    )
    .expect("fixture registry");
    write_catalog("docs\tDocs\t/suite/docs/docs.html\toffice\n");
    let missing_icon = Command::new(generator_bin)
        .arg("--root").arg(&fixture)
        .arg("--catalog").arg(&catalog)
        .arg("--validate-only")
        .output()
        .expect("run desktop icon generator");
    assert!(!missing_icon.status.success(), "empty icon markup must fail packaging");
    assert!(String::from_utf8_lossy(&missing_icon.stderr).contains("missing icon for docs"));
    let _ = fs::remove_dir_all(&temp);
}

#[test]
fn native_app_launcher_and_settings_windows_are_wired_end_to_end() {
    let root = repo_root();
    let windows = read(&root, "botapp/src/desktop/windows.rs");
    for needle in [
        "pub fn open_app_window",
        "pub fn open_launcher_window",
        "pub fn open_settings_window",
        "pub struct WindowInbox",
        "desktop_open_app_window",
        "desktop_open_launcher_window",
        "desktop_open_settings_window",
        "desktop_take_window_requests",
        "remember_window_bounds",
        "PhysicalPosition",
        "PhysicalSize",
        "bring_forward",
        "broadcast_session_cleared",
        "gb-desktop-request-ready",
    ] {
        contains(&windows, needle, "native windows host");
    }
    let bounds = read(&root, "botapp/src/desktop/window_bounds.rs");
    for needle in [
        "pub fn clamp_bounds",
        "disconnected_monitor",
        "center",
        "MIN_VISIBLE_WIDTH",
        "app_window_label",
        "is_owned_window_label",
    ] {
        contains(&bounds, needle, "window bounds");
    }
    let app = read(&root, "botapp/src/desktop/app.rs");
    for needle in [
        "WindowInbox::default()",
        "QuitCoordinator::default()",
        "ApprovedLocalFiles::default()",
        "desktop_open_app_window",
        "desktop_request_quit",
        "desktop_quit_response",
        "desktop_read_local_file",
        "remember_window_bounds",
    ] {
        contains(&app, needle, "app.rs native window commands");
    }
    let lite = read(&root, "botapp/src/desktop/app_lite.rs");
    for needle in [
        "desktop_open_app_window",
        "desktop_request_quit",
        "desktop_read_local_file",
        "remember_window_bounds",
    ] {
        contains(&lite, needle, "app_lite.rs native window commands");
    }
    let tray = read(&root, "botapp/src/desktop/tray/menu.rs");
    for needle in [
        "crate::desktop::windows::open_launcher_window",
        "crate::desktop::windows::open_settings_window",
        "crate::desktop::windows::open_app_window",
        "crate::desktop::quit::request_quit",
    ] {
        contains(&tray, needle, "tray native window routing");
    }
    let permissions = read(&root, "botapp/permissions/default.toml");
    for needle in [
        "allow-desktop-open-app-window",
        "allow-desktop-open-launcher-window",
        "allow-desktop-request-quit",
        "allow-desktop-read-local-file",
        "allow-wizard-desktop-registration",
    ] {
        contains(&permissions, needle, "Tauri permissions");
    }
    let caps: serde_json::Value = serde_json::from_str(&read(&root, "botapp/capabilities/app-windows.json"))
        .expect("app-windows.json is valid JSON");
    assert_eq!(caps["identifier"], "app-windows");
    let cap_windows = caps["windows"].as_array().expect("capability windows");
    assert!(cap_windows.iter().any(|value| value == "gb-app-*"));
    assert!(cap_windows.iter().any(|value| value == "gb-launcher"));
    let cap_perms = caps["permissions"].as_array().expect("capability permissions");
    assert!(cap_perms.iter().any(|value| value == "allow-desktop-open-app-window"));
    let main_caps: serde_json::Value = serde_json::from_str(&read(&root, "botapp/capabilities/main.json"))
        .expect("main.json is valid JSON");
    let main_perms = main_caps["permissions"].as_array().expect("main permissions");
    for needed in ["allow-desktop-open-app-window", "allow-desktop-request-quit", "allow-desktop-read-local-file"] {
        assert!(main_perms.iter().any(|value| value == needed), "main capability missing {needed}");
    }
    let _config: serde_json::Value = serde_json::from_str(&read(&root, "botapp/tauri.desktop-local.conf.json"))
        .expect("desktop-local config is valid JSON");

    let launcher = read(&root, "botui/ui/suite/js/window-manager/01d_desktop_launcher.js");
    for needle in [
        "desktop_open_app_window",
        "desktop_open_settings_window",
        "desktop_request_quit",
        "gbLauncherQuitBtn",
        "gb-native-app-window",
        "mode === \"app\"",
    ] {
        contains(&launcher, needle, "launcher native window bridge");
    }
    let catalog = read(&root, "botui/ui/suite/js/window-manager/01c_desktop_catalog.js");
    for needle in [
        "desktop_open_app_window",
        "desktop_open_launcher_window",
        "gb-settings-open-section",
        "gb-launcher-focus-search",
    ] {
        contains(&catalog, needle, "catalog native window bridge");
    }
    let css = read(&root, "botui/ui/suite/css/desktop-launcher.css");
    contains(&css, "gb-native-app-window", "native app window chrome suppression");
    contains(&css, ".window-header", "native app window hides nested title bar");
    let desktop = read(&root, "botui/ui/suite/desktop.html");
    contains(&desktop, "desktop-file-open.js", "desktop.html loads file-open bridge");
}

#[test]
fn coordinated_quit_unsaved_prompts_and_no_tray_path_exist() {
    let root = repo_root();
    let quit = read(&root, "botapp/src/desktop/quit.rs");
    for needle in [
        "pub fn decide",
        "QuitDecision::Cancel",
        "desktop_request_quit",
        "desktop_quit_response",
        "gb-quit-request",
        "gb-quit-cancelled",
        "QUIT_WAIT",
        "std::thread::spawn",
        "request_quit(app",
    ] {
        contains(&quit, needle, "coordinated quit");
    }
    contains(&quit, "one_dirty_window_cancels_the_whole_quit", "quit decision test");
    let bridge = read(&root, "botui/ui/suite/js/desktop-file-open.js");
    for needle in [
        "hasUnsavedWork",
        "gb-quit-request",
        "desktop_quit_response",
        "quit-unsaved-message",
        "quit-unsaved-title",
        "quit-accept",
        "quit-keep-open",
        "gb-quit-cancelled",
        "gb:desktop:session-cleared",
        "desktop_broadcast_session_cleared",
    ] {
        contains(&bridge, needle, "desktop file-open/quit bridge");
    }
    let launcher = read(&root, "botui/ui/suite/js/window-manager/01d_desktop_launcher.js");
    contains(&launcher, "launcher-quit", "launcher always-visible Quit label");
    let settings = read(&root, "botui/ui/suite/settings/partials/23_file_associations.html");
    contains(&settings, "file-assoc-open-launcher", "Settings way back to launcher");
    let settings_js = read(&root, "botui/ui/suite/settings/settings-file-associations.js");
    contains(&settings_js, "desktop_open_launcher_window", "Settings opens native launcher");
    for locale in ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"] {
        let ftl = read(&root, &format!("botlib/locales/{locale}/desktop-edition.ftl"));
        for key in [
            "launcher-quit =",
            "quit-unsaved-message =",
            "quit-accept =",
            "quit-cancelled =",
            "desktop-file-open-confirm-title =",
            "desktop-file-open-save-destination =",
            "desktop-file-error-inaccessible =",
            "desktop-signout-cleared =",
        ] {
            contains(&ftl, key, &format!("locale {locale} desktop-edition.ftl"));
        }
    }
}

#[test]
fn local_file_dispatcher_consumes_file_events_safely() {
    let root = repo_root();
    let files = read(&root, "botapp/src/desktop/local_files.rs");
    for needle in [
        "pub struct ApprovedLocalFiles",
        "desktop_read_local_file",
        "desktop_pick_local_file",
        "base64_encode",
        "check_not_protected",
        "MAX_LOCAL_FILE_BYTES",
        "requires_import_confirmation",
        "lossy_conversion",
        "not-approved",
        "corrupt",
        "inaccessible",
    ] {
        contains(&files, needle, "local file backend");
    }
    let bridge = read(&root, "botui/ui/suite/js/desktop-file-open.js");
    for needle in [
        "gb-desktop-open-file",
        "desktop_read_local_file",
        "desktop_take_window_requests",
        "showPreview",
        "textContent",
        "save_destination",
        "desktop-file-open-save-destination",
        "desktop-file-open-content-preview",
        "desktop-file-open-import-note",
        "desktop-file-open-lossy-confirm",
        "desktop-file-open-upload-confirm",
        "desktop-file-open-overwrite-confirm",
        "registerLoader",
        "desktop-file-error-corrupt",
        "desktop-file-error-inaccessible",
        "new File(",
        "desktop_pick_local_file",
    ] {
        contains(&bridge, needle, "file-open bridge");
    }
    assert!(!bridge.contains("innerHTML"), "file paths/content must never be interpolated into HTML");
    let docs = read(&root, "botui/ui/suite/docs/modules/00_boot.js");
    contains(&docs, "gbDocsImportLocalFile", "Docs local file loader");
    contains(&docs, "/api/docs/import", "Docs import endpoint");
    let sheet = read(&root, "botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js");
    contains(&sheet, "input instanceof File", "Sheets accepts a File for local open");
    contains(&sheet, "GBSheetImportFile", "Sheets loader hook");
    let slides = read(&root, "botui/ui/suite/slides/modules/99_init.js");
    contains(&slides, "window.gbSlidesOpenFromDevice", "Slides local loader");
    let photos = read(&root, "botui/ui/suite/photos/photos.js");
    contains(&photos, "gbPhotosOpenLocalFile", "Photos local loader");
    contains(&photos, "URL.createObjectURL(file)", "Photos opens a local preview");
    contains(&photos, "uploaded: false", "Photos does not silently upload");
}

#[test]
fn windows_macos_install_and_uninstall_paths_clean_only_owned_artifacts() {
    let root = repo_root();
    let win_install = read(&root, "desktop/windows/install-desktop.ps1");
    for needle in [
        "General Bots.lnk",
        "--launcher",
        "--app ",
        "desktop-apps.tsv",
        "icons\\windows\\general-bots-",
        "AppUserModelID",
        "org.generalbots.desktop.app.",
        "org.generalbots.desktop.Launcher",
        "Capabilities",
        "FileAssociations",
        "RegisteredApplications",
        "OpenWithProgids",
        "ms-settings:defaultapps",
        "UserChoice",
        "desktop-artifacts.tsv",
        "Scope",
        "Refusing to create per-user shortcuts in the elevated installer profile",
        "ArtifactsOnly",
        "Rolled back",
    ] {
        contains(&win_install, needle, "Windows installer script");
    }
    assert!(
        !win_install.contains("Set-ItemProperty -Path \"HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts"),
        "installer must never write UserChoice"
    );
    let win_uninstall = read(&root, "desktop/windows/uninstall-desktop.ps1");
    for needle in [
        "desktop-artifacts.tsv",
        "--desktop-uninstall-clean",
        "Save your work",
        "ArtifactsOnly",
        "General Bots menu group",
        "UserChoice",
        "preserved",
        "Remove-OwnedPath",
        "unrelated",
    ] {
        contains(&win_uninstall, needle, "Windows uninstaller script");
    }
    let nsis = read(&root, "botapp/nsis/desktop-edition.nsh");
    contains(&nsis, "NSIS_HOOK_POSTINSTALL", "Windows install registration hook");
    contains(&nsis, "NSIS_HOOK_PREUNINSTALL", "Windows uninstall cleanup hook");
    contains(&nsis, "install-desktop.ps1", "NSIS invokes installer script");
    contains(&nsis, "uninstall-desktop.ps1", "NSIS invokes uninstaller script");
    let config = read(&root, "botapp/tauri.desktop-local.conf.json");
    contains(&config, "nsis/desktop-edition.nsh", "NSIS hooks configured");
    contains(&config, "desktop/windows/install-desktop.ps1", "Windows script bundled");

    let mac_install = read(&root, "desktop/macos/install-desktop.sh");
    for needle in [
        "Applications",
        "General Bots.app",
        "org.generalbots.desktop.app.",
        "find_app_icon",
        "general-bots-${app_id}.icns",
        "missing per-app icon for",
        "CFBundleIdentifier",
        "CFBundleDocumentTypes",
        "UTExportedTypeDeclarations",
        "CFBundleIconFile",
        "LSHandlerRank",
        "lsregister",
        "Finder",
        "alias file",
        "codesign",
        "GB_CODESIGN_IDENTITY",
        "--open",
        "--app",
        "desktop-artifacts.tsv",
        "rollback_registration",
    ] {
        contains(&mac_install, needle, "macOS installer script");
    }
    let mac_uninstall = read(&root, "desktop/macos/uninstall-desktop.sh");
    for needle in [
        "desktop-artifacts.tsv",
        "--desktop-uninstall-clean",
        "Save your work",
        "lsregister",
        "-u",
        "unrelated items remain",
        "Dragging a bundle to Trash cannot run cleanup",
        "User documents",
        "Open With",
    ] {
        contains(&mac_uninstall, needle, "macOS uninstaller script");
    }
    let mac_readme = read(&root, "desktop/macos/README.md");
    for needle in [
        "install-desktop.sh",
        "uninstall-desktop.sh",
        "CFBundleDocumentTypes",
        "Dragging the app bundle to Trash cannot run cleanup",
        "Manual checks on a Mac",
    ] {
        contains(&mac_readme, needle, "macOS documentation");
    }
    let linux_uninstall = read(&root, "desktop/linux/uninstall.sh");
    for needle in [
        "remaining_group_entries",
        "Kept the General Bots menu group",
        "Remaining cleanup",
        "scalable/apps",
        "general-bots.ico",
    ] {
        contains(&linux_uninstall, needle, "Linux uninstall group/icon cleanup");
    }
    let prerm = read(&root, "desktop/linux/prerm.sh");
    contains(&prerm, "--desktop-request-quit", "pre-removal asks running desktop to quit");
    let postrm = read(&root, "desktop/linux/postrm.sh");
    contains(&postrm, "update-desktop-database", "post-removal refreshes desktop entries");
    let linux_readme = read(&root, "desktop/linux/README.txt");
    contains(&linux_readme, "prerm.sh", "Linux package removal hook documented");
    contains(&linux_readme, "Manual checks on Linux", "Linux manual checks documented");
}

#[test]
fn wizard_summary_reports_group_and_desktop_shortcut_and_registers_on_handoff() {
    let root = repo_root();
    let registration = read(&root, "botapp/src/desktop/desktop_registration.rs");
    for needle in [
        "pub struct DesktopRegistrationSummary",
        "group_name",
        "group_path",
        "desktop_shortcut",
        "launcher_path",
        "manifest_path",
        "icons_ready",
        "register_linux",
        "register_installed",
        "LAUNCHER_DESKTOP_ID",
        "mime_types_for",
        "desktop_quote",
        "X-GB-Stable-Id",
        "update-desktop-database",
    ] {
        contains(&registration, needle, "desktop registration module");
    }
    let types = read(&root, "botapp/src/desktop/wizard/types.rs");
    contains(&types, "desktop_registration", "WizardContext summary field");
    let progress = read(&root, "botapp/src/desktop/wizard/progress.rs");
    contains(&progress, "desktop_registration::current()", "wizard context includes summary");
    let handoff = read(&root, "botapp/src/desktop/wizard/handoff.rs");
    contains(&handoff, "desktop_registration::register_installed()", "wizard handoff runs registration");
    let commands = read(&root, "botapp/src/desktop/wizard/commands.rs");
    contains(&commands, "pub fn wizard_desktop_registration", "wizard registration summary command");
    contains(&commands, "pub fn wizard_register_desktop_integration", "wizard register command");
    let steps = read(&root, "botui/ui/wizard/wizard-steps.js");
    for needle in [
        "ctx.desktop_registration",
        "finish.desktop-group",
        "finish.desktop-shortcut",
        "finish.desktop-status",
        "data-desktop-registration-row",
    ] {
        contains(&steps, needle, "wizard finish summary");
    }
    let finish = read(&root, "botui/ui/wizard/modules/40_finish.js");
    contains(&finish, "renderDesktopRegistration", "wizard finish registration renderer");
    let permissions = read(&root, "botapp/permissions/default.toml");
    contains(&permissions, "allow-wizard-register-desktop-integration", "wizard permissions");
    for locale in ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"] {
        let catalog = read(&root, &format!("botui/ui/wizard/i18n/{locale}.js"));
        for key in [
            "finish.desktop-group",
            "finish.desktop-shortcut",
            "finish.desktop-status",
            "finish.desktop-registered",
            "finish.desktop-pending",
        ] {
            contains(&catalog, key, &format!("wizard locale {locale}"));
        }
    }
}

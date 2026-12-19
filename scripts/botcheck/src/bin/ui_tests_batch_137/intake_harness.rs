use super::support::exists;

#[test]
fn intake_harness_source_paths_resolve_to_shipped_assets() {
    for rel in [
        "botui/ui/suite/drive/drive.html",
        "botui/ui/suite/drive/modules/07_events.js",
        "botui/ui/manifest.webmanifest",
        "botui/ui/sw.js",
        "botui/ui/suite/drive/share-intake.html",
        "botui/ui/suite/partials/chat.html",
        "botui/ui/suite/desktop.html",
        "botui/ui/suite/desktop-inline/05_offline_shell.js",
    ] {
        assert!(exists(rel), "intake target exists: {rel}");
    }
}

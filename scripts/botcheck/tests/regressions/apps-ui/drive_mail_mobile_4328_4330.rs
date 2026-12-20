//! Offline source guards for the Drive mobile listing and Mail small-mobile
//! scroll fixes (#4328, #4329, #4330).
//!
//! These are static repository checks run by the Rust `botcheck` package:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test drive_mail_mobile_4328_4330`.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = repo_root().join(relative);
    let text = fs::read_to_string(&path).map_err(|error| {
        std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
    })?;
    Ok(text)
}

#[test]
fn drive_mobile_listing_keeps_names_visible_and_desktop_unchanged(
) -> Result<(), Box<dyn std::error::Error>> {
    let drive_css = read_repo("botui/ui/suite/drive/drive.css")?;
    let drive_html = read_repo("botui/ui/suite/drive/drive.html")?;
    let mobile = read_repo("botui/ui/suite/drive/styles/drive-mobile-list.css")?;
    let desktop_rows =
        read_repo("botui/ui/suite/drive/styles/layout-partials/02_file-icon.css")?;
    let render = read_repo("botui/ui/suite/drive/modules/06_render.js")?;
    let menu = read_repo("botui/ui/suite/drive/modules/07b_events_menus.js")?;

    assert!(
        drive_css.contains("/suite/drive/styles/drive-mobile-list.css"),
        "drive.css imports the mobile listing stylesheet"
    );
    assert!(
        drive_html.contains("/suite/drive/drive.css?v=3"),
        "drive.html busts the Drive stylesheet cache"
    );
    assert!(
        desktop_rows.contains("grid-template-columns: 1fr 120px 100px 80px;"),
        "desktop four-column list grid stays unchanged"
    );

    assert!(
        mobile.contains("@media (max-width: 720px)"),
        "mobile listing contract applies at phone/narrow width"
    );
    assert!(
        mobile.contains(".drive-sidebar-narrow") && mobile.contains(".gb-window-narrow"),
        "mobile listing contract covers narrow windows inside a desktop shell"
    );
    assert!(
        mobile.contains("#drive-app .file-list-header") && mobile.contains("display: none;"),
        "mobile hides desktop column headers that squeezed the name"
    );
    assert!(
        mobile.contains("grid-template-columns: minmax(0, 1fr) auto 44px"),
        "mobile rows give the name a shrinkable first column and a 44px action column"
    );
    assert!(
        mobile.contains("grid-template-areas:")
            && mobile.contains("\"name name actions\"")
            && mobile.contains("\"modified size actions\""),
        "mobile rows place name first with metadata on a secondary line"
    );
    assert!(
        mobile.contains("text-overflow: ellipsis") && mobile.contains("white-space: nowrap"),
        "long mobile names truncate instead of overflowing"
    );
    assert!(
        mobile.contains("min-inline-size: 44px") && mobile.contains("min-block-size: 44px"),
        "mobile action targets keep a 44px touch area"
    );
    assert!(
        mobile.contains(".file-actions-col > .btn-icon-sm:not(.drive-more-btn)"),
        "secondary row actions collapse into the More overflow control"
    );
    assert!(
        mobile.contains(".file-checkbox") && mobile.contains("width: 20px"),
        "mobile checkbox stays a clear touch target"
    );

    assert!(
        render.contains("file-item-name") && render.contains("title=\"' + escapeHtml(file.name)"),
        "rendered names keep a title for truncated long text"
    );
    assert!(
        render.contains("drive-file-item has-more") && render.contains("drive-more-btn"),
        "main rows expose the overflow class and More button"
    );
    assert!(
        menu.contains("DriveModule.openFile") && menu.contains("DriveModule.downloadFile"),
        "Open and Download remain available from the More menu on mobile"
    );

    Ok(())
}

#[test]
fn mail_mobile_list_and_reader_scroll_without_clipped_panes(
) -> Result<(), Box<dyn std::error::Error>> {
    let mail_css = read_repo("botui/ui/suite/mail/mail.css")?;
    let mail_html = read_repo("botui/ui/suite/mail/mail.html")?;
    let narrow = read_repo("botui/ui/suite/mail/mail/12_mail_narrow.css")?;
    let view = read_repo("botui/ui/suite/mail/modules/12b_mail_view.js")?;

    assert!(
        mail_css.contains("mail/12_mail_narrow.css?v=4"),
        "mail.css busts the narrow layout stylesheet cache"
    );
    assert!(
        mail_html.contains("/suite/mail/mail.css?v=13"),
        "mail.html busts the Mail stylesheet cache"
    );

    assert!(
        narrow.contains("@container mail-shell (max-width: 720px)"),
        "phone layout follows the mail shell container"
    );
    assert!(
        narrow.contains("#mailTplSlot1 .mail-layout .mail-sidebar")
            && narrow.contains("display: flex;"),
        "phone drawer keeps the sidebar displayed when opened"
    );
    assert!(
        narrow.contains("#mailTplSlot1 .mail-layout .mail-panes.gb-panes")
            && narrow.contains("flex-direction: column !important"),
        "phone panes stay a flex column so list and reader keep a bounded height"
    );
    assert!(
        narrow.contains("#mailTplSlot1 .mail-layout .mail-panes.gb-panes > #mail-list")
            && narrow.contains("#mailTplSlot1 .mail-layout .mail-panes.gb-panes > #mail-content"),
        "both list and opened message pane own their scroll"
    );
    assert!(
        narrow.contains("position: static !important")
            && narrow.contains("overflow-y: auto !important")
            && narrow.contains("min-height: 0;"),
        "legacy fixed/none rules cannot clip the message pane"
    );
    assert!(
        narrow.contains("overscroll-behavior: contain")
            && narrow.contains("-webkit-overflow-scrolling: touch")
            && narrow.contains("touch-action: pan-y pinch-zoom"),
        "touch scrolling and overscroll stay inside the active pane"
    );
    assert!(
        narrow.contains("max-height: 100dvh")
            && narrow.contains("env(safe-area-inset-bottom, 0px)"),
        "mobile chrome and safe area are accounted for at the bottom"
    );
    assert!(
        narrow.contains(".mail-thread-action")
            && narrow.contains(".thread-msg-action")
            && narrow.contains("min-inline-size: 44px")
            && narrow.contains("min-block-size: 44px"),
        "mobile reader actions keep 44px touch targets"
    );
    assert!(
        narrow.contains("@media (min-width: 721px)")
            && narrow.contains("flex-direction: row !important"),
        "desktop keeps the side-by-side list and reader"
    );
    assert!(
        narrow.contains("@media (max-width: 720px)"),
        "phone layout also has a viewport fallback without container queries"
    );

    assert!(
        view.contains("function resetReaderScroll()") && view.contains("content.scrollTop = 0;"),
        "opening a message resets the reader scroll to the top"
    );
    assert!(
        view.contains("function afterContentSwap()")
            && view.contains("resetReaderScroll();"),
        "content swaps reset the reader scroll"
    );

    Ok(())
}

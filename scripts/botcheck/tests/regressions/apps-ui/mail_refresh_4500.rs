//! Offline Mail refresh recovery contract for issue #4500.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect("Mail source file")
}

#[test]
fn direct_mail_loads_the_local_transport_before_restoring_the_inbox_4183() {
    let boot = read("botui/ui/suite/mail/modules/00d_mail_boot.js");
    assert!(root().join("botui/ui/suite/js/vendor/htmx.min.js").is_file());
    assert!(boot.contains(r#"if (window.htmx || window.location.pathname !== "/suite/mail/mail.html") return;"#));
    assert!(boot.contains("if (standaloneLoad) return standaloneLoad;"));
    assert!(boot.contains(r#"script.src = "/suite/js/vendor/htmx.min.js";"#));
    assert!(boot.contains("script.onload = script.onerror"));
    let (_, resume) = boot.split_once("return ensureTransport();").expect("await transport");
    let (guard, inbox) = resume.split_once("window.GBMailSearch.restore()").expect("restore search");
    assert!(guard.contains(r#"seq !== state.seq || list !== listElement() || state.phase !== "loading""#));
    assert!(inbox.contains("fail(list);"));
    assert!(inbox.contains(r#"window.htmx.ajax("GET", "/api/ui/email/list?folder="#));
}

#[test]
fn refresh_recovers_when_folder_navigation_is_missing() {
    let panels = read("botui/ui/suite/mail/modules/02_panels_compose.js");
    let refresh = panels
        .split("function refreshMailList()")
        .nth(1)
        .and_then(|source| source.split("\n  }").next())
        .expect("refresh implementation");
    assert!(refresh.contains("htmx.trigger(folderEl, \"click\")"));
    assert!(refresh.contains("boot.start({ force: true, folder: currentFolder || \"inbox\" })"));
    assert!(refresh.contains("mail-refresh-unavailable"));
    assert!(refresh.contains("mail-status"));

    let boot = read("botui/ui/suite/mail/modules/00d_mail_boot.js");
    assert!(boot.contains("state.list === list && state.phase === \"loading\""));
    assert!(boot.contains("encodeURIComponent(folder)"));
    assert!(boot.contains("announceLoading();"));
    assert!(boot.contains("state: \"ready\""));

    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/email.ftl"));
        assert!(catalog.contains("mail-refresh-unavailable = "), "missing {locale} translation");
    }
}

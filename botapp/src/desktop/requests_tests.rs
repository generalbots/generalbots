use super::*;

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

#[test]
fn parses_launcher_and_app_flags_and_aliases() {
    let requests = parse_launch_args(&strings(&["--launcher"]), Path::new("/tmp")).unwrap();
    assert_eq!(requests, vec![DesktopRequest::Launcher]);
    let requests = parse_launch_args(&strings(&["--app", "sheet"]), Path::new("/tmp")).unwrap();
    assert_eq!(
        requests,
        vec![DesktopRequest::App {
            app_id: "sheet".to_string(),
            params: None,
        }]
    );
    let requests = parse_launch_args(&strings(&["--app", "crm"]), Path::new("/tmp")).unwrap();
    assert_eq!(
        requests,
        vec![DesktopRequest::App {
            app_id: "xrm".to_string(),
            params: None,
        }]
    );
}

#[test]
fn resolves_relative_open_paths_against_senders_cwd() {
    let requests = parse_launch_args(
        &strings(&["--open", "reports/Q3 budget.xlsx"]),
        Path::new("/home/ana/work"),
    )
    .unwrap();
    let DesktopRequest::Open { path, app_id, desktop_id } = &requests[0] else {
        panic!("expected open request");
    };
    assert_eq!(path, "/home/ana/work/reports/Q3 budget.xlsx");
    assert_eq!(app_id, "sheet");
    assert_eq!(desktop_id, "org.generalbots.desktop.app.sheet.desktop");
}

#[test]
fn preserves_absolute_paths_with_spaces_and_unicode() {
    let requests = parse_launch_args(
        &strings(&["--open", "/home/ana/Reuniões/plano 2026.docx"]),
        Path::new("/tmp"),
    )
    .unwrap();
    let DesktopRequest::Open { path, app_id, .. } = &requests[0] else {
        panic!("expected open request");
    };
    assert_eq!(path, "/home/ana/Reuniões/plano 2026.docx");
    assert_eq!(app_id, "docs");
}

#[test]
fn supports_multiple_open_requests_and_keeps_order() {
    let requests = parse_launch_args(
        &strings(&["--open", "a.csv", "--open", "b.png", "--launcher"]),
        Path::new("/tmp"),
    )
    .unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].kind(), "open");
    assert_eq!(requests[1].kind(), "open");
    assert_eq!(requests[2], DesktopRequest::Launcher);
}

#[test]
fn rejects_unknown_apps_urls_unsupported_formats_and_unknown_flags() {
    assert!(parse_launch_args(&strings(&["--app", "not-an-app"]), Path::new("/tmp")).is_err());
    assert!(parse_launch_args(&strings(&["--app", "preview"]), Path::new("/tmp")).is_err());
    assert!(parse_launch_args(&strings(&["--app", "settings"]), Path::new("/tmp")).is_err());
    assert!(parse_launch_args(
        &strings(&["--open", "https://example.org/file.docx"]),
        Path::new("/tmp")
    )
    .is_err());
    assert!(parse_launch_args(&strings(&["--open", "setup.exe"]), Path::new("/tmp")).is_err());
    assert!(parse_launch_args(&strings(&["--open", "report.pdf"]), Path::new("/tmp")).is_err());
    assert!(parse_launch_args(&strings(&["--shell", "rm"]), Path::new("/tmp")).is_err());
    assert!(parse_launch_args(&strings(&["--app"]), Path::new("/tmp")).is_err());
    assert!(parse_launch_args(&strings(&["--open"]), Path::new("/tmp")).is_err());
}

#[test]
fn accepts_positional_local_file_arguments_from_desktop_entries() {
    let requests = parse_launch_args(
        &strings(&["--app", "sheet", "/home/ana/planilha 2026.xlsx"]),
        Path::new("/tmp"),
    )
    .unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].kind(), "app");
    assert_eq!(requests[1].kind(), "open");
    let single = parse_launch_args(
        &strings(&["/home/ana/Reuniões/ata.txt"]),
        Path::new("/tmp"),
    )
    .unwrap();
    assert_eq!(single.len(), 1, "an absolute document path is not an executable");
    assert_eq!(single[0].kind(), "open");
    let relative = parse_launch_args(
        &strings(&["docs/note.md"]),
        Path::new("/home/ana"),
    )
    .unwrap();
    assert_eq!(relative.len(), 1);
    assert!(parse_launch_args(&strings(&["--unknown"]), Path::new("/tmp")).is_err());
    assert!(parse_launch_args(&strings(&["https://example.org/a.docx"]), Path::new("/tmp")).is_err());
}

#[test]
fn ignores_a_leading_executable_argument() {
    let requests = parse_launch_args(
        &strings(&["/opt/general-bots/generalbots", "--app", "docs"]),
        Path::new("/tmp"),
    )
    .unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].kind(), "app");
}

#[test]
fn queue_delivers_each_request_exactly_once() {
    let queue = DesktopLaunchQueue::default();
    queue
        .push_args(&strings(&["--app", "sheet"]), Path::new("/tmp"))
        .unwrap();
    queue
        .push_args(&strings(&["--open", "/tmp/a.xlsx"]), Path::new("/tmp"))
        .unwrap();
    assert_eq!(queue.len(), 2);
    let first = queue.take_json();
    assert_eq!(first.len(), 2);
    assert_eq!(first[0]["kind"], "app");
    assert_eq!(first[0]["appId"], "sheet");
    assert!(first[0]["id"].as_u64().is_some());
    assert_eq!(first[1]["kind"], "open");
    assert_eq!(first[1]["path"], "/tmp/a.xlsx");
    assert_eq!(first[1]["appId"], "sheet");
    assert!(queue.take_json().is_empty(), "requests must not be delivered twice");
}

#[test]
fn failed_parse_does_not_enqueue_partial_requests() {
    let queue = DesktopLaunchQueue::default();
    let result = queue.push_args(
        &strings(&["--app", "sheet", "--open", "unsupported.exe"]),
        Path::new("/tmp"),
    );
    assert!(result.is_err());
    assert!(queue.is_empty());
}

#[test]
fn recognizes_the_package_pre_removal_quit_switch_exactly() {
    let exact = strings(&["/usr/bin/general-bots", "--desktop-request-quit"]);
    assert!(is_quit_request(&exact));
    assert!(!is_quit_request(&strings(&["--desktop-request-quit"])));
    assert!(!is_quit_request(&strings(&[
        "/usr/bin/general-bots",
        "--desktop-request-quit",
        "--app",
        "sheet"
    ])));
    assert!(!is_quit_request(&strings(&["/usr/bin/general-bots", "--app", "sheet"])));
}

#[test]
fn known_ids_match_desktop_policy_and_have_no_duplicates() {
    let mut seen = std::collections::BTreeSet::new();
    for id in KNOWN_DESKTOP_APP_IDS {
        assert!(seen.insert(*id), "duplicate known app id {id}");
        assert!(!["settings", "about", "preview", "minutes", "events", "plugins"]
            .contains(id));
    }
    assert!(is_known_desktop_app_id("photos"));
    assert!(is_known_desktop_app_id("sheet"));
    assert!(is_known_desktop_app_id("docs"));
    assert!(is_known_desktop_app_id("slides"));
}

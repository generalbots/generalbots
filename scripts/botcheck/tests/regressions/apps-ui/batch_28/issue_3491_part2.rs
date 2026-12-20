use super::*;
use regex::Regex;
use super::super::util::{has_no_alert, js_line_count, read, LOCALES};

#[test]
fn issue_3491_terminal_keyboard_contract() {
    let mut app = TerminalApp::boot();
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.connections, 1);
    assert!(app.reconnect_hidden);

    app.tabs[0].term.lines = vec![
        "alpha beta alpha".to_string(),
        "nothing".to_string(),
        "alpha".to_string(),
    ];
    app.find_bar_hidden = false;
    app.find_input = "alpha".to_string();
    app.run_search();
    assert_eq!(app.tabs[0].search.matches.len(), 3);
    app.step_match(1);
    assert_eq!(app.tabs[0].search.index, 1);

    let second_index = app.add_tab();
    assert_eq!(app.tabs.len(), 2);
    app.tabs[second_index].term.lines = vec!["beta only".to_string()];
    app.find_input = "beta".to_string();
    app.run_search();
    assert_eq!(app.tabs[second_index].search.matches.len(), 1);
    assert_eq!(app.tabs[second_index].search.index, 0);

    app.switch_tab(0);
    assert_eq!(app.find_input, "alpha");
    assert_eq!(app.tabs[0].search.index, 1);
    assert_eq!(app.find_count, "2 / 3");
    app.switch_tab(1);
    assert_eq!(app.find_input, "beta");
    assert_eq!(app.tabs[1].search.index, 0);

    app.switch_tab(0);
    app.tabs[0].term.base_y = 10;
    app.tabs[0].term.viewport_y = 3;
    app.write_output(0, "one\ntwo\nthree\n");
    assert_eq!(app.tabs[0].pending, 3);
    assert_eq!(app.live_count, "3 new");
    assert!(!app.live_btn_disabled);
    app.return_to_live();
    assert_eq!(app.tabs[0].pending, 0);
    assert_eq!(app.tabs[0].term.viewport_y, 10);

    app.disconnect();
    assert_eq!(app.tabs[0].state, "disconnected");
    assert!(app.tabs[0].term.disable_stdin);
    assert!(!app.tabs[0].ws_open);
    assert!(app.tabs[0].ws_closed);
    assert!(app.tabs[0].term.written.contains("Disconnected"));
    assert!(app.disconnect_hidden);
    assert!(!app.reconnect_hidden);
    assert!(app.reconnect_is_connected);

    let sent_before = app.sent;
    let connects_before = app.connections;
    app.reconnect();
    assert_eq!(app.connections, connects_before + 1);
    assert_eq!(app.sent, sent_before);
    assert!(!app.tabs[0].term.disable_stdin);
    assert!(app.tabs[0].term.written.contains("Starting a new shell"));

    app.switch_tab(0);
    assert!(app.handle_root_key("PageDown", true, false));
    assert_eq!(app.active, 1);
    assert!(app.handle_root_key("PageUp", true, false));
    assert_eq!(app.active, 0);
    app.handle_root_key("f", true, false);
    assert!(!app.find_bar_hidden);
    assert_eq!(app.active_element, "termFindInput");
    app.close_find();
    assert!(app.find_bar_hidden);
    assert_eq!(app.active_element, "term:0");
    app.handle_root_key("e", true, true);
    assert_eq!(app.tabs[0].pending, 0);

    for file in [
        "botui/ui/suite/js/terminal.js",
        "botui/ui/suite/js/terminal-find.js",
        "botui/ui/suite/js/terminal-session.js",
        "botui/ui/suite/js/terminal-tabs-view.js",
        "botui/ui/suite/js/terminal-toolbar.js",
    ] {
        let count = js_line_count(&read(file));
        assert!(count < 450, "{file} stays under 450 lines ({count})");
    }
    let html = read("botui/ui/suite/partials/terminal.html");
    let mut last: i64 = -1;
    for script in [
        "/suite/js/terminal-session.js",
        "/suite/js/terminal-find.js",
        "/suite/js/terminal-tabs-view.js",
        "/suite/js/terminal-toolbar.js",
        "/suite/js/terminal.js",
    ] {
        let at = html.find(script).map(|v| v as i64).unwrap_or(-1);
        assert!(at > last, "{script} loads after the previous module");
        last = at;
    }
    for id in [
        "termFindToggle",
        "termReturnLive",
        "termClear",
        "termDisconnect",
        "termReconnect",
    ] {
        assert!(html.contains(&format!("id=\"{id}\"")), "toolbar owns #{id}");
    }
    assert!(html.contains("data-icon=\"search\""));
    assert!(html.contains("aria-keyshortcuts=\"Control+F\""));
    assert!(html.contains("assist.setContext"));
    assert!(html.contains("recheck:"));
    let keys = read("botui/ui/suite/js/terminal-toolbar.js");
    for token in ["PageDown", "PageUp", "Control+Shift"] {
        assert!(
            keys.contains(token) || html.contains(token),
            "toolbar declares {token}"
        );
    }
    let alert_re = Regex::new(r"alert\s*\(");
    assert!(alert_re.map(|re| !re.is_match(&keys)).unwrap_or(false));
    assert!(has_no_alert(&keys));

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-system.ftl"));
        let line = catalog
            .split('\n')
            .find(|entry| entry.starts_with("terminal-toolbar-hint ="));
        assert!(line.is_some(), "{locale} carries the toolbar hint");
        if let Some(line) = line {
            assert!(
                line.contains("PageDown") || line.contains("Bild↓"),
                "{locale} documents session switching"
            );
        }
    }
}

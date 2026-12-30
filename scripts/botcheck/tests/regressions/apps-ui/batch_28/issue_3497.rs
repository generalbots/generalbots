use super::util::{has_no_alert, read};
use regex::Regex;

#[test]
fn issue_3497_browser_controls_and_chat_contract() {
    let html = read("botui/ui/suite/browser/browser.html");
    let core = read("botui/ui/suite/browser/browser-core.js");
    let nav = read("botui/ui/suite/browser/browser-nav.js");
    let inline = read("botui/ui/suite/browser/browser-inline.js");
    let assist = read("botui/ui/suite/browser/browser-assist.js");
    let controls = read("botui/ui/suite/browser/browser-controls.js");

    assert!(html.contains("id=\"btn-back\"") && html.contains("id=\"btn-forward\""));
    assert!(html.contains("id=\"btn-refresh\"")
        && controls.contains("action-refresh")
        && core.contains("browser-stop"));
    assert!(html.contains("id=\"browser-url\"") && html.contains("Address bar"));
    assert!(core.contains("button.classList.toggle(\"is-stop\", loading)")
        && core.contains("browser-stop"));
    assert!(core.contains("setPageStatus(page, t(\"browser-stopped\"")
        || core.contains("Loading stopped"));

    assert!(nav.contains("state.pages[state.activePage]")
        && nav.contains("page.historyIndex")
        && nav.contains("page.history.length"));
    assert!(nav.contains("function goBack()")
        && nav.contains("function goForward()")
        && nav.contains("navigateTo(page.history[page.historyIndex], true, page)"));
    assert!(nav.contains("function historyIndex(page)")
        && nav.contains("page.history = page.history.slice(0, historyIndex(page) + 1)"));
    assert!(nav.contains("function navigateTo(url, skipHistory, targetPage)")
        && nav.contains("targetPage"));
    assert!(inline.contains("state.pages.push")
        && inline.contains("history: [], historyIndex: -1"));
    assert!(inline.contains("function onActivated(page)")
        && inline.contains("core.renderActivePage(page)"));

    assert!(core.contains("function showEmbedFailure(host, kind, message, url, page)")
        && core.contains("setPageLoading(page, false)"));
    assert!(core.contains("setPageStatus(page, errorStatus(kind)")
        && core.contains("kind === \"empty\" ? \"warn\" : \"error\""));
    assert!(core.contains("Choose an action below. Nothing opens unless you choose it."));
    assert!(core.contains("function externalOpenAllowed(url)")
        && core.contains("return !!url && /^https?:\\/\\//i.test(url)"));
    assert!(core.contains("addAction(t(\"browser-open-external\", \"Open in a new tab\")")
        && core.contains("window.GBOpen.external(targetUrl)"));
    assert!(core.find("window.GBOpen.external(").unwrap_or(0)
        > core.find("addAction(t(\"browser-open-external\"").unwrap_or(usize::MAX));
    let host_nav_re = Regex::new(r"window\.location\s*=|location\.assign\(");
    assert!(host_nav_re
        .map(|re| !re.is_match(&format!("{core}{nav}")))
        .unwrap_or(false));
    assert!(core.contains("kind !== \"empty\" && kind !== \"unsupported\"")
        && core.contains("browser-retry"));

    assert!(html.contains("/suite/js/entity-chat.js")
        && html.contains("/suite/js/entity-chat-app.js"));
    assert!(assist.contains("window.GBAppAssist.mount")
        && assist.contains("context: api.assistContext()"));
    assert!(inline.contains(
        "setContext(t(\"browser-control-context\", \"Control: {control}\""
    ) && core.contains("setContext(t(\"browser-error-context\", \"Error: {category}\""));
    assert!(core.contains("state.contextLabel = label ||")
        && !core.contains("state.contextLabel = page.url")
        && inline.contains("return state.contextLabel ||"));
    assert!(inline.contains("recheckAssist: function ()")
        && inline.contains("That control or error is no longer on screen"));
    let send_re = Regex::new(r"sendMessage\s*\(|\.send\s*\(");
    assert!(send_re.map(|re| !re.is_match(&assist)).unwrap_or(false));

    assert!(html.contains("aria-keyshortcuts=\"Alt+ArrowLeft\"")
        && html.contains("aria-keyshortcuts=\"Alt+ArrowRight\""));
    assert!(html.contains("aria-keyshortcuts=\"Control+L\""));
    assert!(core.contains("box.focus({ preventScroll: true })") || core.contains("box.focus("));
    assert!(has_no_alert(&format!("{html}{core}{nav}{inline}")));
    assert!(controls.contains("registerHelp") && controls.contains("browser-help-reload"));
    assert!(Regex::new("@media").map(|re| re.is_match(&html)).unwrap_or(false)
        || html.contains("browser-chrome.css"));
}

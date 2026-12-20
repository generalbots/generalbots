//! Regression coverage for #4474 and #4491. Checks Sheet dialog dispatch and stale Calendar suggestions.
#[test]
fn sheet_dialog_buttons_have_only_one_dispatch_owner() {
    let html = include_str!("../../../../../botui/ui/suite/sheet/sheet.html");
    for (id, boot) in [
        ("sheetEnterpriseControlsBtn", include_str!("../../../../../botui/ui/suite/sheet/js/modules-sheet-advanced/52_controls_boot.js")),
        ("sheetReportingBtn", include_str!("../../../../../botui/ui/suite/sheet/js/modules-sheet-advanced/58_reporting_boot.js")),
    ] {
        let tag = html.split("<button").filter_map(|s| s.split_once('>'))
            .find(|(attributes, _)| attributes.contains(id)).expect("toolbar button").0;
        assert!(!tag.contains("onclick="));
        assert!(boot.contains(id) && boot.contains("toggle(event.currentTarget || button)"));
        assert!(boot.contains("Wired === \"true\""));
    }
}

#[test]
fn attendee_suggestions_belong_to_the_latest_input_and_preserve_recipients() {
    let js = include_str!("../../../../../botui/ui/suite/calendar/modules/08_attendee_contacts.js");
    for guard in ["generation !== requestGeneration", "activeInput !== input",
        "currentTerm(input.value) !== term", "input.isConnected === false",
        "prefix + contact.email", "focusout", "if (!r.ok)", "clear(list)"] {
        assert!(js.contains(guard), "missing attendee guard {guard}");
    }
    assert!(!js.contains("lastQuery"));
}

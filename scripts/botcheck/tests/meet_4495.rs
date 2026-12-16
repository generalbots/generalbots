#[test]
fn meet_dialog_headings_match_their_actions() {
    let html = include_str!("../../../botui/ui/suite/meet/meet-templates.js").replace("\\\"", "\"");
    for (id, key, label) in [("join", "meet-join-meeting", "Join Meeting"), ("create", "meet-new-meeting", "New Meeting")] {
        assert!(html.contains(&format!("id=\"{id}-modal\" aria-labelledby=\"{id}-meeting-heading\"")));
        assert!(html.contains(&format!("id=\"{id}-meeting-heading\" data-i18n=\"{key}\">{label}</h3>")));
    }
}

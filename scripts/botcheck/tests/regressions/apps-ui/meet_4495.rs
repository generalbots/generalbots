#[test]
fn meet_dialog_headings_match_their_actions() {
    let html = include_str!("../../../../../botui/ui/suite/meet/meet-templates.js").replace("\\\"", "\"");
    for (id, key, label) in [("join", "meet-join-meeting", "Join Meeting"), ("create", "meet-new-meeting", "New Meeting")] {
        assert!(html.contains(&format!("id=\"{id}-modal\" aria-labelledby=\"{id}-meeting-heading\"")));
        assert!(html.contains(&format!("id=\"{id}-meeting-heading\" data-i18n=\"{key}\">{label}</h3>")));
    }
}

#[test]
fn meeting_commands_focus_their_field_and_localize_their_own_action() {
    let html = include_str!("../../../../../botui/ui/suite/meet/meet-templates.js").replace("\\\"", "\"");
    for (name, field, key) in [("join", "code", "meet-join-meeting"), ("create", "title", "meet-create-and-join")] {
        let marker = format!("id=\"{name}-modal\"");
        let dialog = html.split_once(&marker).unwrap().1.split_once("</dialog>").unwrap().0;
        assert!(dialog.contains(&format!("id=\"meeting-{field}\" autofocus")));
        assert!(dialog.contains(&format!("aria-label=\"Close {name} meeting dialog\"")));
        assert!(dialog.contains(&format!("type=\"submit\" class=\"btn-primary\" data-i18n=\"{key}\"")));
    }
}

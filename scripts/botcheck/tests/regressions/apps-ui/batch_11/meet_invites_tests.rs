use serde_json::json;

use super::super::common::{check, root_path, suite_file};
use super::*;

#[test]
fn meet_invite_modal_contract_create_copy_and_revoke() {
    let origin = "http://127.0.0.1:43123";
    let mut ui = MeetUi::new(origin);
    ui.room = ROOM.to_string();
    ui.prepare_invite_modal();
    ui.dialog_open = true;
    check(
        ui.link_value.ends_with(&format!("#meetRoom={ROOM}")),
        "meeting link ends with #meetRoom=<room>",
    );
    check(ui.result_hidden, "created result is hidden before a send");

    ui.mock.allow = false;
    ui.send_meeting_invite();
    check(!ui.error_text.is_empty(), "denied send reports an error");
    check(
        ui.error_text.contains("not_allowed"),
        "denied send names the error_code",
    );
    check(ui.dialog_open, "denied send keeps the invite modal open");
    check(
        ui.mock.created == Some(json!({
            "invite_type": "link",
            "role": "member",
            "expires_in_seconds": 3600,
            "max_uses": 1,
        })),
        "created payload matches the invite modal defaults",
    );

    ui.mock.allow = true;
    ui.send_meeting_invite();
    check(!ui.dialog_open, "successful create closes the invite modal");
    check(!ui.result_hidden, "successful create reveals the created link");
    check(ui.toast.as_deref() == Some("Invite created"), "create toast");
    ui.copy_meeting_link();
    let link = ui.mock.clipboard.clone();
    check(
        link == format!("{origin}/suite/?app=meet#meetInvite=sample"),
        "created invite link matches origin/suite/?app=meet#meetInvite=sample",
    );
    check(
        ui.link_value == ui.share_value && ui.link_value == link,
        "meeting link and share input hold the created invite link",
    );

    ui.prepare_invite_modal();
    ui.dialog_open = true;
    check(ui.list.len() == 1, "invite list renders the active fixture invite");
    check(
        ui.list[0].label == "member · 0/1 ",
        "invite list label shows role and uses/max_uses",
    );
    ui.revoke_item(0);
    check(ui.mock.invite.is_none(), "revoke clears the mock invite");
    check(ui.list.is_empty(), "revoke removes the invite row");
    check(
        ui.link_value.ends_with(&format!("#meetRoom={ROOM}")),
        "revoking the shared invite resets the link to the room link",
    );
    let deletes: Vec<&(String, String)> = ui
        .mock
        .requests
        .iter()
        .filter(|(_, method)| method.as_str() == "DELETE")
        .collect();
    check(deletes.len() == 1, "one DELETE request was made");
    if let Some((path, _)) = deletes.first() {
        check(path.ends_with("/invites/fixture"), "DELETE targets the fixture invite");
    }
}

#[test]
fn meet_invite_recipient_join_contract_redeems_only_on_submit() {
    let origin = "http://127.0.0.1:43123";
    let link = format!("{origin}/suite/?app=meet#meetInvite=sample");
    let mut join = JoinFlow::load(&link);
    check(join.code_value == "Invitation", "shared token prefills Invitation");
    check(join.code_read_only, "token code field is read-only");
    check(join.join_open, "shared link opens the join modal");
    check(
        join.cleaned_url.as_deref() == Some("/suite/?app=meet"),
        "history.replaceState removes the invite hash before submit",
    );
    join.user_name = "Tester".to_string();
    join.form_submit();
    check(
        join.body_join.as_deref() == Some(ROOM),
        "test join listener receives the accepted conversation id",
    );
    check(
        join.mock.accepted == Some(json!({"token": "sample"})),
        "accept request sends only the token payload",
    );
    check(join.code_value == ROOM, "meeting code is replaced by the conversation id");
    check(!join.code_read_only, "reset clears read-only before the normal submit");
    check(join.join_error.is_empty(), "accepted invite produces no join error");
    check(
        join.mock
            .requests
            .iter()
            .all(|(path, _)| !path.contains("sample")),
        "no request path leaks the invite token",
    );

    let room_link = format!("{origin}/suite/?app=meet#meetRoom={ROOM}");
    let room_join = JoinFlow::load(&room_link);
    check(room_join.code_value == ROOM, "room link prefills the meeting code");
    check(!room_join.code_read_only, "room link code is editable");
    check(
        room_join.token.is_none(),
        "room link does not register the token accept flow",
    );
    check(room_join.join_error.is_empty(), "room link opens cleanly");
}

#[test]
fn meet_invites_source_contract_matches_fixture() {
    let templates = suite_file("meet/meet-templates.js");
    let invites = suite_file("meet/modules/70_invites.js");
    let state = suite_file("meet/modules/70_state.js");
    let messages = suite_file("meet/modules/72_messages.js");
    check(state.contains("window.GBSession.fetch(path, init)"), "shared authenticated transport");
    check(!state.contains("gb-access-token") && !messages.contains("gb-access-token"), "no independent credential lookup");
    check(messages.contains("request === identityRequest"), "ignore stale identity responses");
    let panels = suite_file("meet/modules/50_panels.js");
    let ids = [
        "meet-app",
        "room-id-input",
        "meeting-link",
        "meet-invite-error",
        "meet-invite-list",
        "meet-invite-created",
        "meet-invite-share",
        "meet-invite-role",
        "meet-invite-expiry",
        "meet-invite-uses",
        "meeting-code",
        "join-modal",
        "invite-modal",
    ];
    for id in ids {
        let escaped = format!("id=\\\"{id}\\\"");
        let raw = format!("id=\"{id}\"");
        check(
            templates.contains(&escaped) || templates.contains(&raw),
            &format!("meet template keeps #{id}"),
        );
    }
    check(
        templates.contains("var slot = document.getElementById(\"meetTplSlot1\")"),
        "meet templates mount into the meetTplSlot1 fixture slot",
    );
    check(
        templates.contains("slot.outerHTML"),
        "meet templates replace the fixture slot",
    );
    for snippet in [
        "function inviteUrl(key, value)",
        "url.searchParams.set(\"app\", \"meet\")",
        "url.hash = key + \"=\" + encodeURIComponent(value)",
        "invite_type: \"link\"",
        "role: byId(\"meet-invite-role\").value",
        "expires_in_seconds: Number(byId(\"meet-invite-expiry\").value)",
        "max_uses: Number(byId(\"meet-invite-uses\").value)",
        "\"/invites/accept\"",
        "event.stopImmediatePropagation()",
        "code.readOnly = !!token",
        "history.replaceState(history.state, \"\", location.pathname + location.search)",
        "params.get(\"meetInvite\")",
        "params.get(\"meetRoom\")",
        "method: \"DELETE\"",
        "entry.revoked_at",
        "entry.max_uses != null && entry.uses >= entry.max_uses",
        "share.dataset.invite === entry.id",
        "navigator.clipboard.writeText(link.value)",
        "JSON.stringify({ token: token })",
    ] {
        check(invites.contains(snippet), &format!("70_invites.js keeps: {snippet}"));
    }
    check(
        state.contains("MM.base = \"/api/meet/conversations\""),
        "70_state.js keeps the API base",
    );
    check(
        state.contains("error_code") && state.contains("message_key"),
        "70_state.js maps API errors",
    );
    check(
        state.contains("credentials: \"same-origin\""),
        "MM.api uses same-origin credentials",
    );
    check(
        panels.contains("window.showModal = function(id)"),
        "50_panels.js keeps showModal",
    );
    check(
        panels.contains("window.hideModal = function(id)"),
        "50_panels.js keeps hideModal",
    );
    check(
        root_path("botui/ui/suite/meet/meet-partials/02_control-btn-lg.css").exists(),
        "meet partial css fixture exists",
    );
    let loaded = [
        "meet-templates.js",
        "modules/50_panels.js",
        "modules/70_state.js",
        "modules/70_invites.js",
    ];
    for file in loaded {
        check(
            root_path(&format!("botui/ui/suite/meet/{file}")).exists(),
            &format!("loaded meet module exists: {file}"),
        );
    }
}

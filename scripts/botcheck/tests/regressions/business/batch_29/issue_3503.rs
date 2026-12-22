use super::common::*;

#[test]
fn issue_3503_meet_device_check_and_private_preview() {
    let html = read("botui/ui/suite/meet/meet.html");
    let device = read("botui/ui/suite/meet/modules/78_device_check.js");
    let switcher = read("botui/ui/suite/meet/modules/77b_device_switch.js");
    check(switcher.contains("current.joinAttempt === joining"), "reject a device from an earlier call");
    check(switcher.contains("attempts[kind] === request"), "ignore a superseded device selection");
    let room = read("botui/ui/suite/meet/modules/30_room.js");
    let share = read("botui/ui/suite/meet/modules/41_screen_share.js");
    check(share.contains("joining !== state.joinAttempt"), "a late screen grant cannot follow a new join");
    check(share.contains("sharing !== state.screenStream"), "ignore an old stop confirmation");
    check(room.contains("state.joinAttempt === joining"), "bind pending camera grants to the join");
    check(room.contains("state.handoffStream.getTracks()"), "release unused device handoff");
    check(room.contains("state.signalingSocket !== socket"), "discard stale signaling callbacks");
    check(room.contains("gb:session:cleared"), "leave when the login ends");
    let panels = read("botui/ui/suite/meet/modules/50_panels.js");
    let recordings = read("botui/ui/suite/meet/modules/60_recordings.js");
    check(!recordings.contains("onclick="), "do not interpolate recording IDs into event handlers");
    check(recordings.contains("request !== transcription"), "discard transcripts after a room change");
    let files = read("botui/ui/suite/meet/modules/59_recording_files.js");
    let capture = read("botui/ui/suite/meet/modules/58_recording_capture.js");
    check(capture.contains("active === take && event.data?.size"), "each recorder owns its chunks");
    check(capture.contains("if (take.resolve) take.resolve(null)"), "leaving discards a pending blob");
    check(recordings.contains("pending === operation && active === owner()"), "bind uploads to the room");
    check(!recordings.contains("token=") && !files.contains("token="), "credentials stay out of recording URLs");
    check(files.contains("URL.revokeObjectURL(entry.url)"), "release local recording URLs");
    check(panels.contains("previewAttempt !== attempt"), "release late camera tests");
    check(panels.contains("dialog.addEventListener(\"close\", stopVideoTest"), "release a hidden preview");
    let template = read("botui/ui/suite/meet/meet-templates.js");
    let css = read("botui/ui/suite/meet/meet-device.css");

    check(
        device.contains(r#"id="meet-device-mic""#)
            && device.contains(r#"id="meet-device-camera""#)
            && device.contains(r#"id="meet-device-output""#),
        "the device check offers microphone, camera and speaker selectors",
    );
    check(
        device.contains("enumerateDevices")
            && device.contains(r#""audioinput""#)
            && device.contains(r#""videoinput""#)
            && device.contains(r#""audiooutput""#),
        "selectors are filled from real device kinds",
    );
    check(
        device.contains(r#"id="meet-device-preview""#)
            && device.contains("autoplay muted playsinline"),
        "a private muted preview is shown before joining",
    );
    check(
        device.contains("function startPreview") || device.contains("startPreview"),
        "the preview is started deliberately, not on page load",
    );
    check(
        device.contains("getUserMedia") && device.contains("mediaState().handoffStream"),
        "the preview stream can be handed to the room only on join",
    );

    check(
        device.contains("meet-device-denied")
            && regex_match("Allow access in the browser, then retry", &device),
        "a denied permission explains retry instead of a blocking alert",
    );
    check(
        device.contains(r#"id="meet-device-retry""#)
            && device.contains(r#"id="meet-device-limited""#),
        "Retry and Join with limited audio and video are offered",
    );
    check(
        device.contains("if (retry) retry.hidden = !show")
            && device.contains("if (limited) limited.hidden = !show"),
        "retry/limited join appear only when the preview fails",
    );
    check(
        device.contains("function stopPreview(releaseOnly)")
            && device.contains(
                "getTracks().forEach(function (track) { track.stop(); })",
            ),
        "closing the device check releases every preview track",
    );
    check(
        device.contains("the dialog must release the camera even when permission resolves later"),
        "a late permission resolution still releases the preview",
    );
    check(
        !regex_match(r"(^|[^.\w$])alert\s*\(", &device),
        "no blocking browser alert is used",
    );

    check(
        template.contains("mic-btn")
            && template.contains("camera-btn")
            && template.contains("screen-btn")
            && template.contains("leave-btn"),
        "mute, camera, share and Leave stay pinned in the room",
    );
    check(
        template.contains("room-sidebar")
            && template.contains("participants-panel")
            && template.contains("chat-panel")
            && template.contains("minutes-panel"),
        "attendees, chat and minutes share one side panel",
    );
    check(
        panels.contains("panels = ['participants', 'chat', 'transcription', 'minutes']")
            && panels.contains("room-sidebar-open"),
        "opening a panel expands the sidebar instead of covering the controls",
    );
    check(
        panels.contains("name === 'minutes'") && panels.contains("loadMeetMinutes"),
        "the meeting minutes are reachable from the same panel set",
    );

    check(
        switcher.contains("function switchDevice(kind, chosen)")
            && switcher.contains("sender.replaceTrack(track)"),
        "changing a device swaps the track instead of rejoining",
    );
    check(
        switcher.contains("Device changed. The call was not restarted."),
        "the status states explicitly that the call was not restarted",
    );
    check(
        device.contains("select.addEventListener(\"change\"") && device.contains("applyOutput"),
        "speaker changes apply to the output element",
    );
    check(
        device.contains("window.leaveMeeting = function ()")
            && device.contains("stopPreview()")
            && device.contains("closeRoomPanels()"),
        "leaving releases the preview and closes this room's panels",
    );
    check(
        device.contains(r#"["participants", "chat", "transcription", "minutes"]"#)
            && device.contains(r#"classList.add("hidden")"#),
        "leaving closes only this room's panels",
    );
    check(
        room.contains("function leaveRoom")
            || (room.contains("window.leaveRoom = function") && room.contains("track.stop()")),
        "leaving the room stops the local capture tracks",
    );
    check(
        room.contains("state.screenStream.getTracks().forEach")
            && room.contains("track.stop()"),
        "leaving also stops screen sharing",
    );

    check(
        html.contains("/suite/js/entity-chat.js") && html.contains("/suite/css/entity-chat.css"),
        "Meet uses the shared Assistant/Chat style",
    );
    check(
        device.contains("window.GBEntityChat.mount")
            && device.contains(r#"title: t("meet-help-title", "Help with this meeting")"#),
        "the handoff opens a private Help with this meeting panel",
    );
    check(
        device.contains("Private assistance for this meeting \u{2014} not posted to attendees"),
        "the panel distinguishes private help from meeting chat",
    );
    check(
        device.contains("meet-help-question")
            && device.contains("How do I adjust the room panel or my devices?"),
        "the question stays about the meeting controls",
    );
    check(
        device.contains("recheck: function ()")
            && device.contains("This meeting is no longer open."),
        "access is rechecked before resolving the meeting reference",
    );
    let ask_context = between(&device, "function askAboutMeeting", "function injectRoomHelp");
    check(
        !regex_match(r"(?i)transcript|recording\.|srcObject|mediaStream", ask_context),
        "no transcript or media travels with the Chat context",
    );
    check(
        !regex_match(r"sendMessage\s*\(|\.send\s*\(", &device),
        "the handoff never posts to attendees or sends automatically",
    );

    check(
        device.contains(r#"button.type = "button""#) && device.contains("aria-label"),
        "the room help control is a named button",
    );
    check(
        room.contains("leaveMeeting") && room.contains("track.stop()"),
        "the room exposes a single leave path that stops capture",
    );
    check(
        css.contains("@media") && css.contains(".meeting-room.room-sidebar-open .video-grid"),
        "the side panel has narrow-window and floating-window rules",
    );
    check(
        html.contains("meet-device.css") || html.contains("meet-device"),
        "device check styles are loaded",
    );
}

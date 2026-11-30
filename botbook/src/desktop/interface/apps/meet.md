# Meet — Video Calls

## What it is

Meet is the meeting surface: rooms, invitations, in-call controls, recordings and a voice-session panel.

![Desktop app categories](../../../assets/guides/desktop-map.svg)

<img src="../../../assets/suite/meet-screen.svg" alt="Meeting room screen">

<img src="../../../assets/suite/meet-flow.svg" alt="Meeting lifecycle flow">

## Open it

| Task | Where | Label you will see |
|---|---|---|
| Open the app | Desktop launcher, after Preview mode is on | **Meet** |
| Start or join | Header action | **Start Meeting**, **Join Meeting**, **New Meeting**, **Active Rooms** |

1. Turn on **Preview mode** in the sidebar.
2. Click **Start**, then **Meet**.
3. Choose **Start Meeting** or **Join Meeting**.

## Do this

| Task | Control | Label you will see |
|---|---|---|
| Invite people | Room panel | **Invite**, **Copy link**, **Meeting Link**, **Send Invite** |
| Control devices | Call toolbar | **Mute**, **Camera On**, **Camera Off**, **Share Screen**, **End Call** |
| Manage the room | Call toolbar | **Waiting Room**, **Admit**, **Remove**, **Meeting Chat**, **Raise Hand**, **Lower Hand** |
| See who is in the room | Participants panel | participant names with **Muted** / **Unmuted** |
| Record | Call toolbar | **Recording**, **Start Recording**, **Stop Recording**, **Recordings**, **No recordings yet** — only the room's host, co-host or the person who scheduled it can start or stop a recording |
| Configure | Room panel | **Meeting settings**, **Meeting Title**, **Meeting Code** |
| Run a voice session | Voice panel | **🎙️ Voice Session**, **▶ Start session**, **■ Stop session**, **Idle** |
| Provision telephony | Voice panel | **📞 Provision Telephony Trunk**, **Provision**, **Carrier** |

## Collaboration

- A room created from **New Meeting** is kept by the server and appears in every workspace member's **Active Rooms** list until the server restarts; any member can join it.
- The participants panel reads the live room and shows each participant's mute state. Chat messages sent in a room are broadcast to that room.

## Limits

- Rooms are held in memory: a botserver restart clears the active-room list.
- Meetings need the meeting server (LiveKit). A fixed image without it hides the app instead of opening a pane that cannot load.
- The voice-session panel is separate from a video meeting; it does not replace it.

## Related

- [Suite manual](../suite-manual.md)
- [Calendar](./calendar.md)
- [Chat](./chat.md)
- [Calls API](../../../dev/api/calls-api.md)

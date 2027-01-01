# Meet 🟡 PREVIEW - Video Calls

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/meet-flow.svg" alt="Meeting lifecycle flow" width="960" height="524"></div></figure>

> **Your virtual meeting room**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/meet-screen.svg" alt="Meet Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Meet is the video conferencing app in General Bots Suite. Host video calls, share your screen, collaborate in real-time, and let the AI take notes for you. Meet integrates seamlessly with Calendar so joining meetings is just one click away.

---

## Features

### Meeting Controls

| Control | Description |
|---------|-------------|
| 🎤 Mute | Toggle microphone |
| 📹 Video | Toggle camera |
| 🖥️ Share | Share screen |
| ✋ Raise Hand | Get attention |
| 💬 Chat | In-meeting chat |
| 👥 Participants | View attendees |
| ⚙️ Settings | Audio/video settings |
| 📞 Leave | End call |

### Meeting Features

| Feature | Description |
|---------|-------------|
| **Screen Sharing** | Share your entire screen or specific window |
| **Recording** | Record meetings for later review |
| **Chat** | Send messages and keep separate text drafts for rooms, channels and threads. |
| **Reactions** | Quick emoji reactions |
| **Raise Hand** | Queue to speak |
| **Breakout Rooms** | Split into smaller groups |
| **AI Notes** | Automatic meeting notes |
| **Transcription** | Live captions |

### Drafts and attachments

Meet saves unsent text in this browser when it can identify your account and workspace. Drafts expire seven days after the last edit by default. Meet skips older drafts that have no account or workspace information.

Switching rooms or channels clears the pending file selection. Attach the file again in the conversation where you want to send it. If you type while a message is being sent, the new draft stays in the composer when the server confirms the earlier message.

### Leaving a call and viewing recordings

Signing out ends the call and stops camera previews and screen sharing. If a browser permission prompt stays open after you leave, granting access there will not restart the call.

Recording links omit sign-in credentials. With cookie authentication, playback can start while the video loads. If your host uses a bearer token, Meet downloads the recording into browser memory before playback. Large recordings can take longer to start.

### Sample workspace

The branch common pack (`branch/common/platform.rs` `seed_meet`) seeds one
active meeting room with a branch-scoped code `SAMPLE-ROOM-<branch_suffix>`, one published minutes record and
one open follow-up action per branch. The boot seed also creates the sample
`Weekly Sync` room with its recording, and the canonical fixture
`botserver/crates/botsampledata/src/fixtures/meet.rs` (adapted from
`botserver/crates/botmeet/fixtures/meet_4754_seed.sql`) adds two scheduled
synthetic rooms (`GB4754-<branch>-A` and `GB4754-<branch>-B`) with their
`scheduled_meetings` and legacy `meetings` rows, four participants (`Alice
(synthetic)` as host and `Bob (synthetic)` as participant), four chat messages,
two active polls stored in `meeting_polls`, two metadata-only recordings and
two saved transcripts, plus one ready-media recording/transcript pair
(`recording-ready` in room A with the deterministic
`meet_ready_media.webm` ready-media fixture bytes stored at
`meet/recordings/<recording_id>.webm` when the sample Drive bucket is
available, and `transcript-ready`). Joining a persisted scheduled room resolves it through
`join_membership` and the room APIs instead of creating an orphan in-memory
participant.

Every row id is a deterministic branch-bound UUIDv5 value inserted with
`ON CONFLICT (id) DO NOTHING`; the branch pack records each row in the sample
ledger so `disable` removes only the rows it created, and rerunning the seed
does not duplicate them. The fixture starts no call, requests no LiveKit media
token, sends no invitation, starts no VM and makes no paid model call. The
ready-media fixture is a tiny synthetic silent WebM (1,637 bytes) seeded
idempotently into the dedicated sample Drive bucket for the sample branch only;
metadata-only rows stay payload-free, and live UAT can play/download the ready
recording and open its saved transcript without a paid provider. LiveKit is optional for the UI fixture: room cards, join,
participants, persisted chat history, polls and saved recording transcripts can
be exercised without a media server, while actual audio/video calls still need
LiveKit. Live room creation, join links, participant state and in-meeting chat
remain the branch-scoped meeting API and WebSocket surfaces; the two-browser UAT
checklist is in `UAT.md`. Browser evidence for the #4754 flows (create/join room
and list recordings, start/stop recording as host, view participants, chat,
polls and transcript) is exercised in the Lightpanda manual browser environment
and must still be recorded before the issue is closed.

### Layouts

| Layout | Best For |
|--------|----------|
| **Gallery** | Group discussions |
| **Speaker** | Presentations |
| **Sidebar** | Screen sharing |
| **Spotlight** | Featured speaker |

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `M` | Toggle mute |
| `V` | Toggle video |
| `S` | Share screen |
| `H` | Raise/lower hand |
| `C` | Toggle chat |
| `P` | Toggle participants |
| `R` | Start/stop recording |
| `Space` | Push to talk (when muted) |
| `Escape` | Exit fullscreen |

---

## Meetings via Chat

### Starting a Meeting

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Start a video call</p>
      <div class="wa-time">10:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🎥 Meeting room ready!</p>
      <p>📍 Room: Team Huddle</p>
      <p>🔗 Link: https://meet.gb/abc-123</p>
      <p>Click to join or share the link with others.</p>
      <p>[🚀 Join Now]</p>
      <div class="wa-time">10:00</div>
    </div>
  </div>
</div>

### Inviting Participants

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Invite Sarah and John to the meeting</p>
      <div class="wa-time">10:01</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Invitations sent!</p>
      <p>📧 Sarah - invited</p>
      <p>📧 John - invited</p>
      <p>They'll receive a link to join.</p>
      <div class="wa-time">10:01</div>
    </div>
  </div>
</div>

### Scheduling a Meeting

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Schedule a video call with the team for tomorrow at 3pm</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Meeting scheduled!</p>
      <p>🎥 Team Video Call</p>
      <p>📅 Tomorrow at 3:00 PM</p>
      <p>👥 Invitations sent to team members</p>
      <p>🔗 Link: https://meet.gb/xyz-789</p>
      <p>Added to your calendar with reminder.</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
</div>

### Getting Meeting Notes

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>What were the key points from today's meeting?</p>
      <div class="wa-time">16:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📝 Meeting Summary - Team Sync</p>
      <p>Duration: 45 minutes</p>
      <p>Participants: 5</p>
      <p>---</p>
      <p>📌 Key Points:</p>
      <p>• Project deadline moved to next Friday</p>
      <p>• Budget approved for new tools</p>
      <p>• Sarah will lead the client presentation</p>
      <p>---</p>
      <p>✅ Action Items:</p>
      <p>• John: Update project timeline</p>
      <p>• You: Review proposal by Wednesday</p>
      <div class="wa-time">16:00</div>
    </div>
  </div>
</div>

### Recording Access

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show me the recording from yesterday's meeting</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🎬 Meeting Recording</p>
      <p>📅 Yesterday - Project Review</p>
      <p>⏱️ Duration: 1:15:32</p>
      <p>📁 Saved to: My Drive/Recordings</p>
      <p>[▶️ Play] [⬇️ Download] [🔗 Share]</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/meet/rooms` | GET | List meeting rooms |
| `/api/meet/rooms` | POST | Create room |
| `/api/meet/rooms/:id` | GET | Get room details |
| `/api/meet/rooms/:id/join` | POST | Join meeting. The join records the signed-in caller in `meeting_participants`, so the signaling WebSocket's membership check sees a real participant row instead of refusing the upgrade with `403` |
| `/api/meet/rooms/:id/leave` | POST | Leave meeting |
| `/api/meet/rooms/:id/messages` | GET | Persisted in-meeting chat history, membership-gated |
| `/api/meet/rooms/:id/polls` | GET/POST | List active polls or create a host poll |
| `/api/meet/rooms/:id/polls/:poll_id/vote` | POST | Vote on a room poll |
| `/api/meet/rooms/:id/invite` | POST | Invite participants |
| `/api/meet/rooms/:id/recordings` | GET | List room recordings (metadata-only fixture rows included) |
| `/api/meet/rooms/:id/recordings/:recording_id/transcription` | GET | Read a saved recording transcript |
| `/api/meet/recordings` | GET | List recordings |
| `/api/meet/recordings/:id` | GET | Get recording |
| `/api/ui/meet/rooms` | GET | HTMX room cards (persisted rooms plus active rooms) |
| `/api/ui/meet/participants` | GET | HTMX participant list for the selected room |

### Create Room Request

```json
{
    "name": "Team Sync",
    "scheduled": "2025-05-16T15:00:00Z",
    "duration": 60,
    "participants": ["sarah@company.com", "john@company.com"],
    "settings": {
        "recording": true,
        "transcription": true,
        "waitingRoom": false
    }
}
```

### Room Response

```json
{
    "id": "room-abc123",
    "name": "Team Sync",
    "url": "https://meet.gb/abc-123",
    "host": "you@company.com",
    "scheduled": "2025-05-16T15:00:00Z",
    "status": "scheduled",
    "participants": [
        {
            "email": "sarah@company.com",
            "status": "invited"
        }
    ],
    "settings": {
        "recording": true,
        "transcription": true
    }
}
```

---

## Configuration

Configure Meet in `config.csv`:

```csv
key,value
meet-provider,livekit
meet-server-url,wss://localhost:7880
meet-recording-enabled,true
meet-transcription-enabled,true
meet-max-participants,50
```

---

## Requirements

### Browser Support

- Chrome 90+
- Firefox 88+
- Safari 14+
- Edge 90+

### Hardware

- Webcam (optional)
- Microphone
- Speakers or headphones
- Stable internet connection

### Permissions

Allow browser access to:
- Camera
- Microphone
- Screen sharing (when needed)

---

## Troubleshooting

### No Audio/Video

1. Check browser permissions
2. Verify correct device selected in settings
3. Try refreshing the page
4. Check if another app is using the camera

### Poor Quality

1. Check internet connection speed
2. Close other bandwidth-heavy applications
3. Try disabling HD video
4. Move closer to your router

### Can't Join Meeting

1. Verify the meeting link is correct
2. Check if meeting has started
3. Ensure you're not blocked by waiting room
4. Try a different browser

### Recording Not Working

1. Verify recording is enabled for the room
2. Check storage quota
3. Ensure you have host permissions

---

## See Also

- [Suite Manual](../suite-manual.md) - Complete user guide
- [Calendar App](./calendar.md) - Schedule meetings
- [Chat App](./chat.md) - Quick calls from chat
- [Calls API](../../08-rest-api-tools/calls-api.md) - API reference

# Meet API 🟡 BETA

> **The HTTP contract behind the Meet app.** The route list is generated from
> the router — [API / meet](./generated/api-meet.md) — and the meeting-minutes
> family from [API / minutes](./generated/api-minutes.md). This page documents
> the feature gate, the live rooms, the recordings, the transcription stores and
> the surfaces that are registered but never mounted.

The code is `botserver/crates/botmeet/`, re-exported as `crate::meet`
(`botserver/src/meet/mod.rs:1`) under the `meet` feature
(`botserver/Cargo.toml:86`, in `allbutooxmlsdk` at `botserver/Cargo.toml:287`)
and mounted by
`botserver/src/main_module/routes/feature_merge_office/sub_routes.rs:74-79`.
The router is `botserver/crates/botmeet/src/configure.rs:3-184`.

> **The generated page under-reports this family.** Many routes are registered
> through `ApiUrls` constants (`botserver/crates/botcore/src/urls/users.rs:133-159`)
> rather than string literals, and `scripts/gen_api_reference.py` only records
> literal `.route("…")` calls. `/api/meet/create`, `/api/meet/rooms`,
> `/api/meet/join`, `/api/meet/token` and the voice prefix are therefore absent
> from the generated table even though they are mounted. The tables below are
> authoritative for both directions.

## Table of Contents

- [Authentication and tenant scope](#authentication-and-tenant-scope)
- [A path-syntax defect hides half the room surface](#a-path-syntax-defect-hides-half-the-room-surface)
- [Rooms](#rooms)
- [Presence and signalling](#presence-and-signalling)
- [Tokens, TURN and voice](#tokens-turn-and-voice)
  - [Telephony trunks](#telephony-trunks)
- [Recordings](#recordings)
- [The two transcription stores](#the-two-transcription-stores)
  - [The minutes union reader](#the-minutes-union-reader)
- [Meeting minutes](#meeting-minutes)
- [Dashboard, schedule and the column mismatch](#dashboard-schedule-and-the-column-mismatch)
- [HTML fragments](#html-fragments)
- [Webinars and whiteboards are compiled but not mounted](#webinars-and-whiteboards-are-compiled-but-not-mounted)
- [The root-level conversation surface](#the-root-level-conversation-surface)
- [Voice page](#voice-page)
- [Not present](#not-present)
- [Defects worth knowing](#defects-worth-knowing)
- [See also](#see-also)

## Authentication and tenant scope

| Prefix | Methods | Roles |
|---|---|---|
| `/api/meet/**` | GET, POST, PUT, DELETE | any authenticated caller |
| `/api/ui/meet/**` | GET, POST | any authenticated caller |

(`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs:253-256`,
`routes_user/ui.rs:86-87`.) Some routes narrow this themselves:

- `POST /api/meet/token` and `GET /api/meet/turn-credentials` require a verified
  `AuthenticatedUser` **and** proven room membership
  (`handle_mute_all.rs:67-117,185-213`, `room_persistence.rs:85-112`). Without an
  identity, TURN answers STUN-only defaults rather than an error; without
  membership, the token route answers **403**.
- Every recording route requires membership, and the mutating ones
  (`start`, `stop`, `pause`, `resume`, `delete`, `transcribe`) require the room
  host (`recording_routes.rs:333-409`, `recording_file_routes.rs:113-140`,
  `recording_transcript_routes.rs:70-80`).
- Dashboard and schedule derive the tenant from the **signed JWT org claim**;
  an absent claim falls back to the nil-org bucket
  (`dashboard.rs:21-23`, `room_persistence.rs:71-80`).

Errors are JSON — `{"error": "…"}` from the room and voice handlers,
`SafeErrorResponse` (`{code, message}`) from the minutes handlers,
`{"success": false, "error": "…"}` from the trunk ledger. None of them leak the
underlying database error.

## A path-syntax defect hides half the room surface

The crate is compiled against **axum 0.7** (`Cargo.toml:331`), whose path
parameters are written `:id`. `ApiUrls` spells them `{id}`
(`urls/users.rs:135-146`) and `configure.rs` registers them verbatim for the
room routes — only the recording routes were converted
(`configure.rs:12-17` explains the fix). Consequently the following are
registered as **literal** paths containing `{` and `}` and answer 404 for a real
identifier:

| Registered literally | Handler |
|---|---|
| `GET /api/meet/rooms/{id}` | `get_room` |
| `POST /api/meet/rooms/{id}/join` | `join_room` |
| `POST /api/meet/rooms/{id}/leave` | `leave_room` |
| `POST /api/meet/rooms/{id}/transcription` | `start_transcription` |

The working entry points for the same intents are the HTMX routes
`POST /api/meet/join` and `POST /api/meet/create`, the fragment
`GET /api/ui/meet/rooms`, and the recording routes, which do use `:id`.

## Rooms

| Method | Path | Body | Answer |
|---|---|---|---|
| POST | `/api/meet/create` | JSON `CreateMeetingRequest` or a form | `MeetingRoom` JSON, or an HTML room fragment |
| GET | `/api/meet/rooms` | — | **HTML** room cards, not JSON |
| GET | `/api/ui/meet/rooms` | — | the same cards through the HTMX alias |
| GET | `/api/ui/meet/participants` | query `room_id` | HTML participant rows |
| POST | `/api/meet/join` | form `user_name`, `meeting_code`/`room_id`, `join_video`, `join_audio` | HTML room fragment + `HX-Trigger` |
| POST | `/api/meet/rooms/{id}/leave` | `{participant_id}` | registered literally; see the defect above |

`CreateMeetingRequest` (`lib.rs:50-55`):

| Field | Required | Meaning |
|---|---|---|
| `name` | yes (JSON) | room name |
| `created_by` | yes (JSON) | free-text creator label; the **persisted** creator comes from the verified claim |
| `settings` | no | `MeetingSettings` |

Over a plain form the same route reads `title` (or `name`), `created_by`, and the
presence of the checkboxes `transcription`, `recording`, `ai_assistant` and
`waiting_room` (`voice_start.rs:127-151`). HTML callers receive an HTML fragment
with an `HX-Trigger: gb-meet-joined` header; JSON callers receive the room
object. A malformed body is **422** `{"error": …}`.

`MeetingRoom` (`service/mod.rs:63-73`): `id` (string), `name`, `description`,
`created_by`, `created_at`, `participants`, `is_recording`, `is_transcribing`,
`max_participants`, `settings`. Each `Participant` (`service/mod.rs:34-44`) is
`id`, `name`, `email`, `role` (`host`/`moderator`/`participant`/`bot`), `is_bot`,
`joined_at`, `is_active`, `has_video`, `has_audio`. There is no ICE list, no
token and no participant count in this object.

Rooms live in a process-wide map (`service/create_room.rs`). `create` also
persists a `meeting_rooms` row on a best-effort basis
(`room_persistence.rs:389-429`, called from `voice_start.rs:225-239`); a failure
is logged and never fails the request. Joining an unknown code creates the row
with the caller's org/bot claims and records the membership
(`handle_meet_join_htmx.rs:22-73`, `join_membership.rs:33-132`).

> **Create and join persist different tenant columns.** `remember_created_room`
> writes `org_id`, `bot_id` and `branch_id` as the nil UUID
> (`room_persistence.rs:417-423`), while `record_join_membership` writes the
> caller's claims (`join_membership.rs:46-47`). `meeting_rooms.org_id` carries a
> foreign key to `organizations` and the seeded default organization is
> `…0001`, not nil (`botserver/migrations/6.5.15-org-branches/up.sql:75-77`), so
> the create-time insert can be rejected; the room then exists only in memory
> until someone joins.

`POST /api/meet/join` is the route the UI uses
(`botui/ui/suite/meet/modules/30_room.js:29`). It resolves the code to a stable
UUIDv5 room id, joins (creating the room when needed) and answers the room
fragment; a failed membership write is logged, not surfaced.

## Presence and signalling

| Endpoint | Behaviour |
|---|---|
| `GET /ws/meet/:room_id` | authenticated signalling socket (`configure.rs:66-69`) |
| `GET /ws/meet` | bare echo socket; answers `Echo: <text>` (`handle_mute_all.rs:132-167`) |
| `POST /api/meet/mute-all` | form `{room_id}` → `{"status":"muted"}` or 404 |

The signalling socket carries `join`, `offer`, `answer`, `ice_candidate`,
`chat_message`, `mute`, `screen_share_start`, `screen_share_stop`, `raise_hand`,
`reaction` and `leave`; the server emits `user_joined`, `user_left`,
`participant_list`, the three WebRTC relays, `chat_message`, `muted`,
`screen_share_*`, `raise_hand`, `reaction` and `error`
(`signaling.rs:14-98`). The client-supplied `participant_id`/`name` in `join`
are not trusted: the guard looks the caller up in `meeting_participants` by user
id (`signaling/guard.rs:126-197`). A room holds at most **25** participants
(`signaling.rs:10`), and a `join` for a room other than the socket's own is
refused (`signaling/handler.rs:89-110`).

## Tokens, TURN and voice

| Method | Path | Body/query | Answer |
|---|---|---|---|
| POST | `/api/meet/token` | `{"room_id": "…"}` | `{token, room_id, user_id, expires_at}` |
| GET | `/api/meet/turn-credentials` | `?room_id=…` | `{ice_servers: [{urls, username, credential}]}` |
| POST | `/api/voice/start` | `{"session_id", "user_id"}` | `{token, status: "started"}` |
| POST | `/api/voice/stop` | `{"session_id"}` | `{status: "stopped"}` |
| POST | `/api/voice/toggle` | — | `{status: "toggled"}` (no state change) |

The meeting token is an HMAC-signed JWT minted from the verified identity, valid
for **900 seconds** (`token.rs:22,132-143`). It carries `room`, `user` and `exp`
— there is no `identity` or `role` field in the request.

TURN credentials are coturn REST credentials: the username is
`<expiry>:<room>:<user>` and the password an HMAC over it, valid for **300
seconds** (`turn.rs:8-10,65-107`). With no authenticated member the answer is a
STUN-only list (`handle_mute_all.rs:190-198`).

The voice routes do not create a "channel" with a dial-in number or PIN; they
delegate to the configured voice adapter with a chat `session_id`
(`voice_start.rs:8-73`). `POST /api/voice/toggle` answers a constant and changes
nothing (`handle_mute_all.rs:29-31`).

### Telephony trunks

`/api/meet/trunks` is a **process-local ledger**, not a provisioning API:
creating a trunk stores `{id, name, phone_number, carrier, bot_id, room_id,
status, created_at}` in a `OnceLock<Mutex<Vec<_>>>`, listing returns the vector
and deleting removes it (`trunks.rs:64-158`). Carrier activation is described as
out of band and nothing in the crate performs it; the registry disappears on
restart. Requests and answers share the `TrunkResponse` wrapper
(`{success, trunk, trunks, error}`, `trunks.rs:56-62`).

## Recordings

| Method | Path | Body | Answer |
|---|---|---|---|
| POST | `/api/meet/rooms/:id/recording/start` | `{quality?, enable_transcription?, transcription_language?, speaker_diarization?}` | `WebinarRecording` |
| POST | `/api/meet/rooms/:id/recording/stop` | `{recording_id, start_transcription?}` | `WebinarRecording` |
| POST | `/api/meet/rooms/:id/recording/:recording_id/pause` | — | `{success, message}` |
| POST | `/api/meet/rooms/:id/recording/:recording_id/resume` | — | `{success, message}` |
| GET | `/api/meet/rooms/:id/recordings` | — | `Vec<WebinarRecording>` |
| GET | `/api/meet/rooms/:id/recordings/:recording_id` | — | `WebinarRecording` |
| DELETE | `/api/meet/rooms/:id/recordings/:recording_id` | — | `{success, message}` |
| GET | `/api/meet/rooms/:id/recordings/:recording_id/file` | `?download=1` | `video/webm` bytes |
| POST | `/api/meet/rooms/:id/recordings/:recording_id/upload` | raw body | `WebinarRecording` |

A room identifier may be a UUID or the human meeting code; a code is converted
to `UUIDv5(NAMESPACE_OID, code)` so the room page and the API resolve to the same
row (`recording_file_routes.rs:63-77`). `start` and `stop` take the room from the
URL and the caller from the session — the legacy `user_id` field is dropped
(`recording_routes.rs:296-303`).

Uploads are capped at **256 MB** via `DefaultBodyLimit`
(`configure.rs:47-54`, `recording_file_routes.rs:35`) and the bytes are stored
in Drive under the recording's key. The file route refuses with **409** until the
row's status is `ready`, and serves `video/webm` with `attachment` disposition
only when `download=1` (`recording_file_routes.rs:149-204`). Deleting removes the
Drive object (best effort), then the row.

`WebinarRecording` (`webinar_api/types/poll_status.rs:66-82`) carries `id`,
`webinar_id` (here: the room), `status`, `duration_seconds`, `file_size_bytes`,
`file_url`, `download_url`, `quality`, `started_at`, `ended_at`, `processed_at`,
`expires_at`, `view_count`, `download_count`. Status is one of `recording`,
`processing`, `ready`, `failed`, `deleted`, `expired` — not a percentage.

## The two transcription stores

Transcription is split across two writes into **two different tables**:

| Route | Table | Answer |
|---|---|---|
| `POST /api/meet/rooms/:id/recordings/:recording_id/transcribe` | `meeting_transcriptions` | `{recording_id, text, language, confidence, created_at}` |
| `GET /api/meet/rooms/:id/recordings/:recording_id/transcription` | reads `meeting_transcriptions` | the same shape, `confidence: null` |
| `POST /api/meet/recordings/:id/transcribe` (minutes family) | `meet_transcriptions` | `Transcription` with `segments` and `speakers` |

The first pair reads the audio from Drive, posts it to the shared speech client
(`crate::stt`), stores the text with the tenant columns of the room and a branch
taken from the JWT claim, and answers **409** until the recording is ready, **422**
when no speech was recognised, **502** when the engine fails
(`recording_transcript_routes.rs:70-235`). Neither route accepts a body.

The minutes route (`botserver/crates/botmeet/src/minutes/handlers.rs:118-217`)
writes the `meet_*` tables (`minutes/storage.rs:29-208`), which is the older
minutes module.

### The minutes union reader

The Minutes app reads transcripts from **both** stores in one query:
`GET /api/minutes/transcripts` unions `meeting_transcriptions` (Meet) with
`minutes_transcripts` (the Minutes app), scoped by the caller's branch, and tags
each row `source: "meet" | "minutes"`
(`botserver/crates/botminutes/src/handlers.rs:48-97`). This is why a recording
transcribed through the `meeting_transcriptions` route appears in the
"Transcrições" tab and one transcribed through the minutes route does not.

## Meeting minutes

Mounted by `minutes::handlers::minutes_routes()` (`configure.rs:179`,
`minutes/handlers/handlers_minutes.rs:219-250`):

| Method | Path | Notes |
|---|---|---|
| POST | `/api/meet/recordings` | create a minutes-module recording row (`meet_recordings`) |
| GET | `/api/meet/recordings/:id` | one row |
| GET | `/api/meet/recordings/bot/:bot_id` | list, `limit`/`offset`, default 50 |
| POST | `/api/meet/recordings/:id/transcribe` | STT through BotModels; writes `meet_transcriptions` |
| POST | `/api/meet/minutes/from/:recording_id` | generate minutes from the transcript |
| GET | `/api/meet/minutes/:id` | one minute |
| GET | `/api/meet/minutes/bot/:bot_id` | list |
| PUT | `/api/meet/minutes/:id` | edit title/summary/points/actions/decisions/attendees |
| POST | `/api/meet/minutes/:id/finalize` | status → `final` |
| GET | `/api/meet/minutes/:id/export/pdf` | **501** `not_implemented` |
| GET | `/api/meet/minutes/:id/signatures` | list |
| POST | `/api/meet/minutes/:id/sign` | requires identity; status → `signed` when enough signatures |

`MeetingMinute` (`minutes/types.rs:85-101`) is `id`, `bot_id`, `recording_id`,
`meeting_id`, `title`, `summary`, `key_points`, `action_items`, `decisions`,
`attendees`, `duration_minutes`, `status` (`draft`/`final`/`signed`), `version`,
`created_at`, `updated_at`. Generation reads `LLM_URL`, `LLM_KEY` and `LLM_MODEL`
from the environment (`minutes/handlers.rs:240-265`); with no URL it produces a
non-LLM minute.

## Dashboard, schedule and the column mismatch

| Method | Path | Answer |
|---|---|---|
| GET | `/api/meet/dashboard/stats` | `DashboardStats` |
| GET | `/api/meet/htmx/dashboard/stats` | `{live_count, today_count, week_count, total_hours, total_participants}` |
| GET | `/api/ui/meet/dashboard/list` | HTML cards |
| POST | `/api/meet/schedule` | `PersistentRoom` |
| POST | `/api/meet/htmx/rooms/create` | HTML card |

> **Both paths fail against the shipped schema.** `schedule_meeting` inserts
> `organization_id`, `title`, `scheduled_at` and `duration_minutes`
> (`room_persistence.rs:201-218`), and `get_dashboard_stats`/`list_meetings`
> select `organization_id` (`room_persistence.rs:255-298,331-337`). The table has
> none of those columns: `meeting_rooms` is `(id, org_id, bot_id, room_code,
> name, description, created_by, max_participants, is_recording, is_transcribing,
> status, settings, started_at, ended_at, created_at, updated_at, branch_id)`
> (`botserver/migrations/6.5.15.1-consolidated/up.sql:1805-1822`,
> `botschema/src/meet.rs:3-27`, `12-ecosystem-reference/schema/meet.md:70-93`).
> The query fails, the handler logs it and answers **500** with a sanitised body
> (`handle_mute_all.rs:230-259`); the HTML list renders an error div.
> `DashboardQuery.status` is also never applied to the SQL, so the
> live/upcoming/past tabs would show the same rows even once the columns match.
> Use the room and recording routes; the dashboard and schedule endpoints are
> not usable in this build.

`DashboardStats` (`room_persistence.rs:114-122`) declares `total_meetings`,
`live_meetings`, `scheduled_meetings`, `completed_meetings`,
`total_participants` and `total_recording_hours`. The HTMX variant reshapes the
same values and labels `scheduled + live` as "today".

`ScheduleMeetingRequest` (`room_persistence.rs:44-52`) is `title`,
`description`, `scheduled_at`, `duration_minutes` (default 60), `created_by`,
`settings`; the repeat/`recurrence` fields do not exist.

## HTML fragments

| Fragment | Content |
|---|---|
| `GET /api/ui/meet/rooms` | room cards with a join button (`voice_start.rs:269-302`) |
| `GET /api/ui/meet/participants` | live participant rows with mute state (`voice_start.rs:378-416`) |
| `GET /api/ui/meet/recent` | a fixed "No recent meetings" empty state (`handle_mute_all.rs:304-312`) |
| `GET /api/ui/meet/scheduled` | a fixed "No scheduled meetings" empty state (`handle_mute_all.rs:313-321`) |

The last two are placeholders: they never query the database.

## Webinars and whiteboards are compiled but not mounted

| Surface | State |
|---|---|
| `webinar_routes()` — 13 routes under `/api/webinar` (`webinar_api/handlers.rs:22-46`) | **never merged** into any router: the function has no caller outside its own module re-export (`webinar_api/mod.rs:14`). No client calls `/api/webinar`. The handler also hard-codes `organization_id`, `host_id` and participant ids to `Uuid::nil()` (`handlers.rs:167-168,219,229,239,282,295`). |
| `create_webinar_tables_migration()` (`webinar_api/migrations.rs:1`) | never called; the webinar tables are not created by a migration run. |
| `whiteboard::create_whiteboard::configure()` — `/whiteboard/create/:conversation_id` and `/whiteboard/:id/ws` (`whiteboard/create_whiteboard.rs:172-179`) | deliberately **not mounted** until the access-control guards have a real-DB test (`whiteboard/mod.rs:1-7`). |
| `POST /api/conversations/:id/whiteboard/create` and `/collaborate` (`conversations.rs:317-346`) | mounted, but return **501** and point at the unmounted service. |

The Meet app entry in the registry still describes
"collaborative whiteboards" (`botserver/src/apps/registry/entries.rs:179`), which
this build does not serve.

## The root-level conversation surface

`configure.rs:79-170` registers a second API under `/conversations/*` —
create/join/leave, members, messages (send/edit/delete/react/pin/search), calls
(start/join/leave/mute/unmute), screen share and per-conversation recording and
whiteboard. Two things make it inert:

- it is merged at the router root, not under `/api`, so the paths are
  `/conversations/create` and not `/api/conversations/create`;
- no RBAC row exists for `/conversations/**` (only `/api/conversations/**` at
  `routes_user/app_routes.rs:100-101`), and RBAC defaults to deny
  (`rbac_middleware/types.rs:76`, `manager.rs:121-137`), so a request is
  answered **403** before the handler runs.

No shipped UI calls these paths; they are an API-only surface with no consumer.

## Voice page

`botui/ui/suite/meet/voice.html` + `voice.js` drive the telephony page: it lists
trunks (`GET /api/meet/trunks`), provisions one (`POST /api/meet/trunks`) and
starts/stops a voice session (`POST /api/voice/start|stop`) —
`botui/ui/suite/meet/voice.js:22,53,68,90,105`.

## Not present

Every item below appeared in an earlier revision of this page and has no route,
column or handler in the crate.

| Claimed | Reality |
|---|---|
| create body `max_participants`, `recording_enabled`, `transcription_enabled`, `scheduled_at`, `metadata` | `name`, `created_by`, `settings` |
| create answers a URL `https://meet.example.com/room_…` and a 201 | no URL is generated; 200 with the room |
| list rooms as JSON `{rooms, total, page, limit}` | HTML cards; no pagination |
| `GET /rooms/:id` with nested `participants` mute flags and metadata | literal `{id}` path → 404; the in-memory `MeetingRoom` has no metadata |
| join answers `token`, `url`, `participant_id`, `ice_servers` | HTML fragment; tokens come from `POST /api/meet/token` |
| `POST /rooms/:id/transcription` with `{action, language}` → `stream_url` | `start` only, no body, answer `{status:"transcription_started"}` |
| token body `{room_id, identity, ttl, role}` | `{room_id}`; TTL fixed at 900 s |
| invite `{recipients, message, scheduled_at}` → `invitations_sent` count | `{room_id, role?, expires_in_seconds?, max_uses?}` → `{status, link, join_url, invite}`; creates a persisted expiring link in `meet_room_invites`, sends no email |
| WS events `participant_joined` / `room_ended` | `user_joined` / `user_left` / `participant_list` / relays; no `room_ended` |
| TURN answer `ttl: 86400` | 300 s, encoded in the username |
| schedule `recurrence`, `recurrence_end`, `agenda`, `calendar_links` | none; and the insert names columns the table lacks |
| dashboard `period`, `average_participants`, `peak_hour`, `busiest_day`, `top_hosts` | six counters; and the query names columns the table lacks |
| leave body `{participant_id, end_room}` → `remaining_participants` | body has `participant_id`; route is unreachable; deletes from a different map than join writes |
| voice `{name, max_callers, recording}` → `dial_in_number`, `pin` | `{session_id, user_id}` → adapter token |
| webinar create/get/start/end/register/join (7 routes) | defined in an unmounted router; no client |
| whiteboard `GET /whiteboard/create/:conversation_id` and `/whiteboard/:id/ws` | defined in an unmounted router; the REST aliases are 501 |
| room controls `/api/meet/join` as JSON, `/api/voice/toggle` as a mic state | join is HTMX; toggle is a constant |

## Defects worth knowing

| Symptom | Cause | Evidence |
|---|---|---|
| `GET/DELETE` dashboard and `POST /schedule` answer 500 | queries name `organization_id`/`title`/`scheduled_at`/`duration_minutes`; the table has `org_id`/`name` | `room_persistence.rs:201-218,255-298,331-337` vs `migrations/6.5.15.1-consolidated/up.sql:1805-1822` |
| room detail, join, leave and transcription 404 | `{id}` registered literally on axum 0.7 | `configure.rs:12-17`, `urls/users.rs:135-146` |
| create may not persist the room | create writes nil org/bot/branch; the org foreign key expects the seeded `…0001` org | `room_persistence.rs:417-423`, `migrations/6.5.15-org-branches/up.sql:75-77` |
| leave does not remove the participant from the room card/list | `leave_room` edits `SignalingRooms`, `join_room` writes the meeting service | `voice_start.rs:348-350,423-428` |
| a transcript is missing from the Minutes "Transcrições" tab | the minutes route writes `meet_transcriptions`, the union reader reads `meeting_transcriptions` | `minutes/storage.rs:156-208`, `botminutes/src/handlers.rs:73-90` |
| `/conversations/*` answers 403 | root-level paths with no RBAC rule and default deny | `configure.rs:79-170`, `routes_user/app_routes.rs:100-101` |
| webinar endpoints 404 | the router is never merged | `webinar_api/handlers.rs:22-46`, `webinar_api/mod.rs:14` |
| trunk list resets on restart | process-local `OnceLock<Mutex<Vec<_>>>` | `trunks.rs:64-67` |
| meeting tokens were rejected (fixed) | signing secret must be stable across restarts | `token.rs:1-22` |

## See also

- [Meet — Video Calls](../07-user-interface/apps/meet.md)
- [Minutes — Meeting Minutes](../07-user-interface/apps/minutes.md)
- [Meeting whiteboard user guide](../07-user-interface/apps/meet.md)
- [Schema: meet](../12-ecosystem-reference/schema/meet.md)
- [API / meet](./generated/api-meet.md) — generated route list
- [API / minutes](./generated/api-minutes.md) — the minutes family and its union reader

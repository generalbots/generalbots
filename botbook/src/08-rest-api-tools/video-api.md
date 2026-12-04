# Video API 🟡 BETA

> **The HTTP contract behind the Video app.** The route list is generated from
> the router — [API / video](./generated/api-video.md) — and this page
> documents the bodies, the answers and the record model.

The code is `botserver/crates/botvideo/`, re-exported as `crate::video`
(`botserver/src/video/mod.rs:1`) and mounted by
`botserver/src/main_module/server/server_layers.rs:230-244` under the `video`
feature (`botserver/Cargo.toml:110`). The API router is
`botserver/crates/botvideo/src/routes.rs:22-147`; three HTML page routes
(`/suite/video`, `/suite/video/upload`, `/suite/video/detail/:id`) are mounted
separately by `botserver/crates/botvideo/src/ui/routes.rs:9-11`.

> **The generated page over-reports methods.** `scripts/gen_api_reference.py`
> reads every verb in the 400 characters after a `.route(` call
> (`scripts/gen_api_reference.py:113-116`), so adjacent registrations lend their
> methods to neighbouring paths. The tables below are authoritative.

## Table of Contents

- [What the app actually shows](#what-the-app-actually-shows)
- [Authentication and scope](#authentication-and-scope)
- [Response conventions](#response-conventions)
- [Projects](#projects)
- [Clips](#clips)
- [Layers, audio and keyframes](#layers-audio-and-keyframes)
- [Upload and preview](#upload-and-preview)
- [AI media operations](#ai-media-operations)
- [Chat editing](#chat-editing)
- [Templates](#templates)
- [Export](#export)
  - [Export progress WebSocket](#export-progress-websocket)
- [Image to video](#image-to-video)
  - [Motion template catalog](#motion-template-catalog)
- [Analytics](#analytics)
- [CCTV stubs](#cctv-stubs)
- [Not present](#not-present)
- [Known defects (docs-only pass, not fixed)](#known-defects-docs-only-pass-not-fixed)
- [Schema](#schema)
- [See Also](#see-also)

## What the app actually shows

`botui/ui/suite/video/video.html:7-91` is an **AI Monitoring** shell:

| Region | Source |
|---|---|
| Cameras grid and "Add camera" dialog | `GET /api/video/cameras`, `POST /api/video/cameras` |
| Recent alerts | `GET /api/video/alerts` |
| Analytics cards (detections, uptime, storage, cameras online) | `GET /api/video/analytics` |
| Image-to-video picker (template, still image, prompt, length) | `/api/video/motion-templates`, `/api/video/image-to-video` |

There is **no timeline-editor UI** in the suite. The project, clip, layer, audio
and keyframe routes below are API-only: they are used by the editor surface the
crate models, not by a page in `botui/ui/suite/video/`.

## Authentication and scope

Every route is behind the authenticated `/api/video/**` RBAC entry; the two
catalog reads (`GET /api/video/templates`, `GET /api/video/motion-templates`)
simply do not look at the caller. Every other route resolves the verified
`AuthenticatedUser` request extension and builds a `ProjectScope` from the
caller's organization (its own user id when no organization claim exists) **and**
the caller's user id (`botserver/crates/botvideo/src/engine/authz.rs:28-60`).

| Situation | Answer |
|---|---|
| no verified identity | `401 {"error": "Authentication required"}` |
| project missing **or** owned by someone else | `404 {"error": "Project not found"}` |
| child object missing or under a foreign project | `404 {"error": "<Child> not found"}` |
| database/storage failure | `500 {"error": "internal_error", "message": "An internal error occurred"}` |

A foreign id deliberately answers `404`, never `403`: a `403` would confirm the
id exists (`authz.rs:1-17`). There is no admin bypass.

> **PUT and DELETE are not in the RBAC catalogue.** The route table lists only
> `/api/video/**` GET and POST
> (`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs:285-286`).
> The middleware default-denies an unmatched verb
> (`rbac_middleware/manager.rs:121-134`), so in a secured build every `PUT`
> and `DELETE` under `/api/video/**` answers `403 "No matching route permission
> found"` before the handler runs. That covers project update/delete, clip
> update/delete, layer update/delete, audio delete and keyframe delete.

## Response conventions

- Single resources are wrapped in the object name (`{ "project": … }`,
  `{ "clip": … }`); lists are `{ "projects": [...] }`, `{ "clips": [...] }`.
- Creates answer `201`, updates `200`, deletes `204` with `{}`.
- Errors are `SafeErrorResponse` JSON: `error`, `message`, and optional `code`,
  `request_id`, `details` (`botserver/crates/botvideo/src/safe_error.rs:9-85`).
- There is no pagination envelope; project paging is `limit`/`offset` only.

## Projects

| Method | Path | Body |
|---|---|---|
| GET | `/api/video/projects` | query `status`, `search`, `limit`, `offset` |
| POST | `/api/video/projects` | `CreateProjectRequest` |
| GET | `/api/video/projects/:id` | — |
| PUT | `/api/video/projects/:id` | `UpdateProjectRequest` |
| DELETE | `/api/video/projects/:id` | — |

`CreateProjectRequest` (`botvideo/src/requests.rs:5-12`): `name` (required),
`description`, `resolution_width`, `resolution_height`, `fps`. Defaults are
1920×1080 and 30 fps; the status starts as `draft`
(`engine/mod.rs:73-100`). There is no `template_id` and no `resolution` string.

`UpdateProjectRequest` (`requests.rs:14-22`): every field optional — `name`,
`description`, `playhead_ms`, `selection_json`, `zoom_level`, `status`.

`ProjectResponse` in the list (`botvideo/src/responses.rs:7-24`):

| Field | Note |
|---|---|
| `id`, `name`, `description` | |
| `resolution_width`, `resolution_height`, `fps` | integers |
| `total_duration_ms`, `playhead_ms`, `zoom_level` | milliseconds / scalar |
| `thumbnail_url` | nullable |
| `status` | one of `draft`, `editing`, `exporting`, `published`, `archived` |
| `clips_count`, `layers_count` | **always 0** — not computed (`engine/mod.rs:191-193`) |
| `created_at`, `updated_at` | RFC 3339 |

`status` filters compare the stored string exactly; `search` is a case-insensitive
`name` match (`engine/mod.rs:161-167`).

`GET /api/video/projects/:id` answers the detail object: `{ "project": …,
"clips": […], "layers": […], "audio_tracks": […] }`
(`responses.rs:26-32`). `POST` and `PUT` answer the raw `VideoProject` row,
which also carries `timeline_json`, `layers_json`, `audio_tracks_json` and
`selection_json` (`botvideo/src/models.rs:8-30`).

Deleting a project is a hard delete and answers `204`.

## Clips

| Method | Path | Body |
|---|---|---|
| GET | `/api/video/projects/:id/clips` | — → `{ "clips": [VideoClip] }` |
| POST | `/api/video/projects/:id/clips` | `AddClipRequest` → `201 { "clip": … }` |
| PUT | `/api/video/clips/:id` | `UpdateClipRequest` → `{ "clip": … }` |
| DELETE | `/api/video/clips/:id` | → `204` |
| POST | `/api/video/clips/:id/split` | `{ "at_ms": 15000 }` |
| POST | `/api/video/clips/:from_id/transition/:to_id` | `{ "transition_type": "crossfade", "duration_ms": 500 }` |

`AddClipRequest` is `name` (optional), `source_url` (required), `at_ms`,
`duration_ms` (`requests.rs:24-30`). `UpdateClipRequest` is `name`, `start_ms`,
`duration_ms`, `trim_in_ms`, `trim_out_ms`, `volume`, `transition_in`,
`transition_out` (`requests.rs:32-42`).

A split answers `{ "first_clip": …, "second_clip": … }`; an out-of-range
position is `400 {"error": "Invalid split position or clip not found"}`
(`handlers/clip.rs:128-159`). The transition duration defaults to 500 ms
(`handlers/export.rs:111-118`).

## Layers, audio and keyframes

| Method | Path | Body / answer |
|---|---|---|
| GET | `/api/video/projects/:id/layers` | `{ "layers": [VideoLayer] }` |
| POST | `/api/video/projects/:id/layers` | `AddLayerRequest` → `201 { "layer": … }` |
| PUT | `/api/video/layers/:id` | `UpdateLayerRequest` → `{ "layer": … }` |
| DELETE | `/api/video/layers/:id` | → `204` |
| GET | `/api/video/projects/:id/audio` | `{ "audio_tracks": [...] }` |
| POST | `/api/video/projects/:id/audio` | `AddAudioRequest` → `201 { "audio_track": … }` |
| DELETE | `/api/video/audio/:id` | → `204` |
| GET | `/api/video/layers/:id/keyframes` | `{ "keyframes": [...] }` |
| POST | `/api/video/layers/:id/keyframes` | `AddKeyframeRequest` → `201 { "keyframe": … }` |
| DELETE | `/api/video/keyframes/:id` | → `204` |

`AddLayerRequest` requires `layer_type` and accepts `name`, `start_ms`,
`end_ms`, `x`, `y`, `width`, `height`, `properties` (`requests.rs:44-55`).
`UpdateLayerRequest` adds `rotation`, `opacity`, `animation_in`, `animation_out`,
`locked` (`requests.rs:57-72`). `AddAudioRequest` requires `source_url` and
accepts `name`, `track_type`, `start_ms`, `duration_ms`, `volume`
(`requests.rs:74-82`). `AddKeyframeRequest` is `property_name`, `time_ms`,
`value` (any JSON), `easing` (`requests.rs:183-189`).

## Upload and preview

`POST /api/video/projects/:id/upload` is `multipart/form-data` and serves only
the **first field** (`handlers/media.rs:35-170`). The file is validated against
the shared video policy (extension allowlist, declared size, magic bytes) and
stored under a server-derived key `{project}_{nonce}_{name}`; the caller never
steers the path. The answer is:

| Field | Meaning |
|---|---|
| `file_url` | `/video/uploads/{stored_key}` |
| `file_name` | the stored key |
| `file_size` | bytes |
| `mime_type` | as validated |

`GET /api/video/projects/:id/preview` takes `at_ms` (default 0), `width`
(default 640) and `height` (default 360) and answers
`{ "preview_url": "…", "at_ms": … }` (`handlers/media.rs:219-260`).

Uploading does **not** create a clip: a caller that wants the media on the
timeline also posts to `/projects/:id/clips` with the returned `file_url`.

## AI media operations

All of these require an owned project and answer `200` unless noted.

| Route | Body | Answer |
|---|---|---|
| `POST /projects/:id/transcribe` | `{ "clip_id"?: uuid, "language"?: "en" }` | `{ segments: [{start_ms,end_ms,text,confidence}], full_text, language, duration_ms }` |
| `POST /projects/:id/captions` | `{ "style"?, "max_chars_per_line"?, "font_size"?, "color"?, "background"? }` | `{ captions_count, layers }` |
| `POST /projects/:id/tts` | `{ "text", "voice"?, "speed"?, "language"? }` | `{ audio_url, duration_ms, audio_track }` |
| `POST /projects/:id/scenes` | **no body is read**; threshold is fixed at 0.3 | `{ scenes: [{start_ms,end_ms,thumbnail_url,description}] }` |
| `POST /projects/:id/reframe` | `{ "target_width", "target_height", "focus_mode"? }` | `{ "reframed_url": "…" }` |
| `POST /projects/:id/remove-background` | `{ "clip_id": uuid, "replacement"?: "…" }` | `{ processed_url, duration_ms }` |
| `POST /projects/:id/enhance` | `{ "clip_id": uuid, "upscale_factor"?, "denoise"?, "stabilize"?, "color_correct"? }` | `{ enhanced_url, enhancements_applied }` |
| `POST /projects/:id/beat-sync` | `{ "audio_track_id": uuid, "sensitivity"?: f32 }` | `{ beats: [{time_ms,strength,beat_type}], tempo_bpm }` |
| `POST /projects/:id/waveform` | `{ "audio_track_id": uuid, "samples_per_second"? }` | `{ samples: [f32], duration_ms, sample_rate }` |

Defaults come from the handlers: transcription language `None`, captions style
`default` with 40 characters per line, 32 px, `#FFFFFF`; TTS voice `alloy`,
speed 1.0, language `en` (`handlers/ai.rs:72-87`,
`handlers/audio.rs:104-146`). Scene detection is segmentation — it does not
invent scenes from a script.

`POST /projects/:id/reframe` operates on the project's **first clip** and
answers `400 {"error": "No clips in project"}` when there is none
(`handlers/ai.rs:160-211`).

## Chat editing

`POST /api/video/projects/:id/chat` (`handlers/template.rs:93-128`) takes
`{ "message": "…", "playhead_ms"?: i64, "selection"?: JSON }` and answers
`ChatEditResponse`:

| Field | Meaning |
|---|---|
| `success` | whether a command was applied |
| `message` | human-readable result |
| `commands_executed` | the command names the parser recognised |
| `project` | the updated detail object, or absent |

A message the parser cannot map answers `success: false` with "Could not
process that request" and applies nothing.

## Templates

`GET /api/video/templates` answers four hardcoded entries
(`handlers/template.rs:16-56`): `social-promo`, `youtube-intro`, `talking-head`,
`product-showcase`. Each is `id`, `name`, `description`, `thumbnail_url`,
`duration_ms`, `category`. There is no template thumbnail route and no `POST`.

`POST /api/video/projects/:id/template` takes
`{ "template_id": "…", "customizations"?: { … } }` and answers
`{ "success": true }` (`handlers/template.rs:58-91`).

## Export

`POST /api/video/projects/:id/export` takes
`{ "format"?: "mp4", "quality"?: "high", "save_to_library"?: true }`
(`requests.rs:156-160`), creates a `video_exports` row with status `pending`
and progress `0`, flips the project to `exporting`, and answers
`{ "export": <VideoExport row> }` (`engine/audio_export.rs:129-175`).

| Field of the row | Meaning |
|---|---|
| `id`, `project_id` | |
| `format`, `quality` | defaults `mp4` / `high` |
| `status` | `pending`, `processing`, `completed`, `failed` |
| `progress` | 0–100 |
| `output_url`, `gbdrive_path` | set when the render finishes |
| `error_message` | set on failure |
| `created_at`, `completed_at` | |

The job is pushed to the Valkey list `video:export:queue` and the answer is
`200`, not `202`; there is no `export_id`/`websocket_url` wrapper.

`GET /api/video/exports/:id/status` answers the flat
`ExportStatusResponse`: `id`, `status`, `progress`, `output_url`,
`gbdrive_path`, `error_message` (`responses.rs:96-103`). An unknown id is
`404 {"error": "Export not found"}`. `GET /api/video/exports/:id/download`
streams the rendered file as an attachment.

> **A timeline export is queued but no worker is guaranteed to run.** The render
> worker loop is started only by `submit_render_job` / `ensure_render_worker`
> (`botvideo/src/render/mod.rs:263-333`), and the sole caller is the
> image-to-video submit (`engine/image_to_video/mod.rs:147`).
> `start_export` pushes the job and never starts the worker, so on a process
> where no image-to-video run has been submitted the export stays `pending`
> even though a `200` was returned.

### Export progress WebSocket

`GET /api/video/ws/export/:id` upgrades only for the owner of the export's
project (`botserver/crates/botvideo/src/websocket.rs:59-78`). Frames:

| `type` | Payload |
|---|---|
| `connected` | `export_id`, `message`, `timestamp` |
| `progress` | `export_id`, `project_id`, `status`, `progress`, `message`, `output_url`, `gbdrive_path`, `timestamp` |
| `finished` | `export_id`, `status`, `output_url`, `gbdrive_path` — sent once, then the socket closes |
| `heartbeat` | `timestamp`, every 30 s |

A `finished` frame carries `status: "completed"` or `"failed"`; there is no
separate `completed`/`error` type and no frame counter.

## Image to video

The suite picker (`botui/ui/suite/video/modules/10_image_to_video.js`) drives
four routes:

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/video/motion-templates` | `{ "templates": [MotionTemplateInfo] }` |
| POST | `/api/video/image-to-video` | multipart submit → `202` |
| GET | `/api/video/image-to-video/:export_id` | run state |
| GET | `/api/video/exports/:export_id/download` | the rendered clip |

The submit is `multipart/form-data` with `template_id` (required), `image`
(required, validated by the image upload policy), and optional `prompt`,
`duration_ms`, `project_id`, `name`
(`handlers/image_to_video.rs:80-151`). `bot_id` and `organization_id` are
ignored on purpose: the tenant is the verified caller.

The `202` body is `ImageToVideoSubmitResponse`: `export_id`, `project_id`,
`template`, `status` (`"pending"`), `duration_ms`, `estimated_cost_usd`,
`cost_cap_usd` (`responses.rs:146-156`).

`GET /api/video/image-to-video/:export_id` answers
`ImageToVideoRunResponse`: `export_id`, `project_id`, `template_id`, `prompt`,
`status`, `progress`, `duration_ms`, `estimated_cost_usd`, `cost_usd`, `model`,
`render_duration_ms`, `output_url`, `gbdrive_path`, `error_message`,
`created_at`, `completed_at`, and `timeline` — the ordered `run_events` frames
`{seq, event_type, ts, payload}` (`responses.rs:158-188`).

### Motion template catalog

`MotionTemplateInfo` (`responses.rs:107-123`): `id`, `name`, `description`,
`thumbnail`, `category`, `prompt_pattern`, `default_duration_ms`,
`min_duration_ms`, `max_duration_ms`, `fps`, `width`, `height`,
`base_cost_usd`, `cost_per_second_usd`.

The embedded catalog is `botvideo/src/engine/templates.json` — nine entries
(`ken-burns-in`, `ken-burns-out`, `pan-right`, `pan-left`, `pan-up`, `pan-down`,
`diagonal-drift`, `portrait-push`, `soft-fade`), each 2–15 s long. A deployment
can replace the file with `VIDEO_MOTION_TEMPLATES`; the per-run cost cap is
`VIDEO_RUN_COST_CAP_USD`, default 5.00 USD (`engine/templates.rs:17-25`).

## Analytics

| Method | Path | Body |
|---|---|---|
| GET | `/api/video/projects/:id/analytics` | — |
| POST | `/api/video/analytics/view` | `{ "export_id": uuid, "watch_time_ms": i64, "completed": bool, "country"?: "…", "device"?: "…" }` |

`POST /api/video/analytics/view` records a view on the export's project and
answers `{"success": true}` (`analytics.rs:335-368`). A view names the
**export**, not the project, and measures `watch_time_ms`, not seconds
(`requests.rs:197-204`).

`GET /projects/:id/analytics` answers `AnalyticsResponse`: `views`,
`unique_viewers`, `total_watch_time_ms`, `avg_watch_percent`, `completions`,
`shares`, `likes`, `engagement_score`, `viewer_retention` (`percent`, `viewers`),
`top_countries` (`country`, `views`, `percent`) and `devices`
(`desktop`, `mobile`, `tablet`, `tv`) (`responses.rs:222-256`).

## CCTV stubs

These three routes exist for the app's Monitoring shell but are **not backed by
the database**: they return fixed values every call
(`botserver/crates/botvideo/src/handlers/cctv.rs:33-110`).

| Route | Answer |
|---|---|
| `GET /api/video/cameras` | one camera named "Main Entrance", `status: "online"`, `stream_url: "/api/video/stream/main"` |
| `POST /api/video/cameras` | echoes the posted `name`/`stream_url` with a fresh id; nothing is stored |
| `GET /api/video/alerts` | one `motion_detected` / `low` alert |
| `GET /api/video/analytics` | `cameras_active: 1`, `detections_today: 0`, `storage_used_gb: 0.5`, `uptime_pct: 99.9` |

`/api/video/stream/main` is not mounted, so the camera preview never plays.
Treat the Monitoring screen as a prototype.

## Not present

Removed because the field, unit or route does not exist:

| Claimed | Reality |
|---|---|
| second-based fields (`duration_seconds`, `start_time`, `end_time`, `at_time`) | everything is milliseconds: `total_duration_ms`, `start_ms`, `duration_ms`, `trim_in_ms`, `at_ms` |
| `resolution` string and `template_id` on create | `resolution_width`/`resolution_height`/`fps`; templates are applied after creation |
| list envelope `{projects, total}` and `page` | `{projects}`, `limit`/`offset` only |
| `POST /projects/:id/upload` answering `clip_id`, `processing` | `UploadResponse`; no clip is created |
| `GET /projects/:id/preview?quality=` | `at_ms`, `width`, `height`; answers `preview_url` |
| `POST /projects/:id/scenes` with `script`, `scene_count`, `style` | no body is read; scene **detection** only |
| `POST /projects/:id/reframe` `{target_ratio, focus_point}` | `{target_width, target_height, focus_mode}` → `reframed_url` |
| `POST /projects/:id/enhance` `{enhancements[], intensity}` | `{clip_id, upscale_factor, denoise, stabilize, color_correct}` |
| export answer `{export_id, status, estimated_time_seconds, websocket_url}` | `{export: <row>}`, `200` |
| status `progress_percent`, `current_frame`, `total_frames`, `eta_seconds` | `progress` only |
| WebSocket types `completed`/`error` | `finished`; also `connected` and `heartbeat` |
| analytics view `{project_id, duration_watched, source}` | `{export_id, watch_time_ms, completed, …}` |
| template fields `duration_seconds`, `resolution`, `category` only | `duration_ms`, `thumbnail_url`, plus the catalog fields above |
| formats `avi`/`mov`/`webm` table | the export defaults to `mp4`; the format string is stored, not validated against a list |
| `DELETE /api/video/audio/:id` captured as a track response | `204` |
| "AI generates scenes from a script" | not implemented |

## Known defects (docs-only pass, not fixed)

| Defect | Evidence |
|---|---|
| `PUT`/`DELETE /api/video/**` are absent from the RBAC catalogue, so default-deny answers `403` for every caller | `routes_user/app_routes.rs:285-286`, `rbac_middleware/manager.rs:121-134` |
| Timeline export enqueues a job but never starts the render worker | `engine/audio_export.rs:159-173`, `render/mod.rs:263-333`, `engine/image_to_video/mod.rs:147` |
| Project list reports `clips_count`/`layers_count` as 0 | `engine/mod.rs:191-193` |
| CCTV routes and the camera stream are hardcoded stubs; the stream URL is not mounted | `handlers/cctv.rs:33-110` |
| `GET /api/video/analytics` (summary) and `GET /api/video/projects/:id/analytics` share a word but not a model | `handlers/cctv.rs:93-110`, `analytics.rs:300-333` |

## Schema

`video_projects`, `video_clips`, `video_layers`, `video_audio_tracks`,
`video_keyframes`, `video_exports`, `video_analytics` and
`video_command_history` are documented in the generated
[Schema: video](../12-ecosystem-reference/schema/video.md).

## See Also

- [Slides API](./slides-api.md) — presentation creation
- [Docs API](./docs-api.md) — word-processor documents
- [Research API](./research-api.md) — research collections

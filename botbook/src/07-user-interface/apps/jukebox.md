# JukeBox 🟢 GA

> **Genre radio plus brief-driven songs, instrumentals and vocal variations, with a local library and audio export.**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/jukebox-screen.svg" alt="Jukebox Interface Screen" width="960" height="600"></div></figure>

JukeBox combines an instrumental genre radio with a brief-driven studio. You
can keep a station playing for background work, describe a song or instrumental
in the brief form, create a vocal variation from an existing track, store tracks
in the local library and export the audio. Requests are normalized at the
trusted API boundary and proxied to BotModels' music API.

## What it does

| Capability | Detail |
|---|---|
| **Brief-driven studio** | Enter a brief, choose **Song**, **Instrumental** or **Vocal variation**, optionally add lyrics, set a duration between 10 and 600 seconds, and generate one track. |
| **Song / instrumental modes** | Song requests keep lyrics and set `instrumental=false`; instrumental requests always force `instrumental=true`, `vocals=false` and empty lyrics. A brief without an explicit mode defaults to a song unless it is a legacy radio payload. |
| **Vocal variation** | Uses the selected current/library track as `variation_of` and `source_track_id`, sets `mode=vocal_variation`, `instrumental=false`, `vocals=true` and keeps a `vocal_style` (default `expressive lead vocal`). |
| **Instrumental radio** | Ten genre stations: Ambient, Lo-fi Hip Hop, Jazz, Classical, Electronic, Synthwave, Brazilian Bossa, Cinematic, Acoustic and Chill House. |
| **Station controls** | Play/pause/resume, stop, next ready, queue reorder/remove, saved volume, and tune-in preview before switching genre. |
| **Library and export** | Completed tracks are stored in `localStorage` under `gb_jukebox_library_v1` (idempotent by track id), can be stored explicitly with **Store**, played from the library, removed, and exported by downloading the audio blob with a sanitized filename. |
| **Local fixture mode** | Opt-in through `GB_JUKEBOX_FIXTURE` or the `?fixture=1` query parameter; returns deterministic jobs backed by three embedded 4-second WAV tone presets, labels the UI **LOCAL FIXTURE**, and never calls BotModels. |
| **Honest offline state** | If the engine is unavailable, the chosen station is preserved, tuning or Play makes no generation request, and **Retry** rechecks health once and ignores concurrent retries. |

## API contract

`POST /api/jukebox/generate` accepts JSON and normalizes it idempotently before
forwarding to BotModels' `/api/music/generate`:

| Field | Normalization |
|---|---|
| `brief`, `description`, `prompt` | Trimmed and collapsed to one line, capped at 2000 characters, mirrored into `brief`, `description` and `prompt`. |
| `mode`, `kind`, `song_type` | Accepts `song`/`vocal`/`complete`, `instrumental`/`inst`/`radio`, and `vocal_variation`/`variation`. |
| `instrumental` | Forces `true` for instrumental requests; other modes set `false` and `vocals=true`. |
| `lyrics` | Preserved (trimmed, capped at 4000 characters) for songs and vocal variations; always emptied for instrumentals. |
| `duration` | Clamped to 10–600 seconds; defaults to 60 when missing or invalid. |
| `variation_of`, `source_track_id` | Preserved on vocal variations; a missing brief becomes `Vocal variation of <source>`. |

Generation jobs are read through `GET /api/jukebox/jobs/{job_id}`, and tracks are
streamed through `GET /api/jukebox/audio?path=...`. The JSON payload is rejected
with `400` when it is not an object.

In fixture mode, legacy radio requests keep the original deterministic
`fixture-{preset}-{hexTitle}` id format; brief/song/variation requests add a
mode and signature descriptor so identical normalized requests resolve to the
same job and status without any server-side state. Malformed or unknown fixture
ids are rejected with `404`.

## Playback guards

Playback rejects stale work instead of mixing stations or brief tracks. Stop,
tune, single-track play or session clearing increments the request token and
aborts pending requests, so late generate, job-poll, audio and single-track
results cannot restore a stopped station or attach stale audio. A disposed app
aborts its requests and stops playback. **Next** and queue reorder are disabled
while a move or retry is in progress, the previous track is paused before
another loads, and the station waits for its playlist reserve before starting
so tracks do not overlap. Playing a brief or library track sets a single-track
mode so the radio generator does not start in the background; resuming that
track after Stop keeps the same track instead of launching radio.

## Where it fits

| Need | Use |
|---|---|
| Background instrumental music | JukeBox station |
| A song, instrumental or vocal variation from a brief | JukeBox studio |
| Playing an existing audio file | [Player](./player.md) |
| Generating video, not audio | [Video AI](./video.md) |

## Opening it

JukeBox is a supported app in the default suite; open **JukeBox** from the app
menu or launcher.

## Limits

- Generation is compute-heavy and depends on the BotModels music engine and its
  configured credential; an unhealthy backend shows the offline state.
- The library is stored in the browser's `localStorage`, not synced to Drive or
  another device; clearing site data removes it.
- Export downloads the audio returned by `/api/jukebox/audio`; it does not
  transcode on the client.
- Fixture mode is for offline QA and uses local tones, not generated music.

## See Also

- [Player](./player.md) - Play audio files
- [Video AI](./video.md) - Video tools
- [Apps overview](./) - Stability classification for the whole suite

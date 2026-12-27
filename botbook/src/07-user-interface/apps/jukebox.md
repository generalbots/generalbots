# JukeBox 🟢 GA

> **Instrumental genre radio with opt-in deterministic local fixture mode.**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/jukebox-screen.svg" alt="Jukebox Interface Screen" width="960" height="600"></div></figure>

JukeBox is an instrumental radio, not a song or vocal generator. You choose a
genre station and the app keeps a queue of instrumental tracks playing for
background work. It does not accept vocals or lyrics: the backend forces
`instrumental=true` and `lyrics=""` on `/api/jukebox/generate`, so a modified
client cannot request them, and the UI prompt excludes vocals, singing and
spoken word.

## What it does

| Capability | Detail |
|---|---|
| **Instrumental radio** | Ten genre stations: Ambient, Lo-fi Hip Hop, Jazz, Classical, Electronic, Synthwave, Brazilian Bossa, Cinematic, Acoustic and Chill House. |
| **Station controls** | Play/pause/resume, stop, next ready, queue reorder/remove, saved volume, and tune-in preview before switching genre. |
| **Instrumental-only generation** | Requests are proxied to BotModels' music API with `instrumental=true` and empty lyrics; health reports ready/offline separately. |
| **Local fixture mode** | Opt-in through `GB_JUKEBOX_FIXTURE` or the `?fixture=1` query parameter; returns deterministic jobs backed by three embedded 4-second WAV tone presets, labels the UI **LOCAL FIXTURE**, and never calls BotModels. |
| **Honest offline state** | If the engine is unavailable, the chosen genre is preserved, tuning or Play makes no generation request, and **Retry** rechecks health once and ignores concurrent retries. |

Real generation is proxied to BotModels' music endpoints and depends on the
ACE-Step engine and its installation credential. An absent or unhealthy backend
is reported as offline rather than starting playback.

## Playback guards

Playback rejects stale work instead of mixing stations. Stop, tune or replacing
a session increments the request token and aborts pending requests, so late
generate, job-poll and audio results cannot restore a stopped station or attach
stale audio. A disposed app aborts its requests and stops playback. **Next** and
queue reorder are disabled while a move or retry is in progress, the previous
track is paused before another loads, and the station waits for its playlist
reserve before starting so tracks do not overlap. A failed retry while still
offline leaves the station stopped and issues no generation call.

## Where it fits

| Need | Use |
|---|---|
| Background instrumental music | JukeBox station |
| Playing an existing audio file | [Player](./player.md) |
| Generating video, not audio | [Video AI](./video.md) |

## Opening it

JukeBox is a supported app in the default suite; open **JukeBox** from the app
menu or launcher.

## Limits

- Generation is compute-heavy and depends on the BotModels music engine and its
  configured credential; an unhealthy backend shows the offline state.
- Output is instrumental only; there is no vocal, lyric or song-generation mode.
- Fixture mode is for offline QA and uses local tones, not generated music.

## See Also

- [Player](./player.md) - Play audio files
- [Video AI](./video.md) - Video tools
- [Apps overview](./) - Stability classification for the whole suite

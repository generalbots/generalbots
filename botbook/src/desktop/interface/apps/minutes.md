# Minutes — Meeting Minutes

## What it is

Minutes is the meeting-record workspace: upcoming meetings, transcripts, written minutes and signatures.

![Desktop app categories](../../../assets/guides/desktop-map.svg)

<img src="../../../assets/suite/minutes-screen.svg" alt="Meeting minutes screen">

## Open it

| Task | Where | Label you will see |
|---|---|---|
| Open the app | Desktop launcher, after Preview mode is on | **Meeting Minutes** |
| Switch areas | Tab strip | **In progress**, **Minutes**, **Templates**, **Signatures** |

1. Turn on **Preview mode** in the sidebar.
2. Click **Start**, then **Minutes**.

## Do this

| Task | Control | Label you will see |
|---|---|---|
| Read upcoming meetings | Upcoming list | **Loading upcoming meetings…**, **No meetings scheduled**, **Date**, **Location**, **Deadline**, **Participant** |
| Record attendance | Participant row | **Confirmed**, **Declined**, **Maybe**, **Register** |
| Write the record | Minutes editor | **Minutes editor**, **Summary**, **Save** |
| Sign a record | Signature panel | **Signature**, **Digital signature**, **Document ID**, **Signer**, **Sign** — the panel lists the branch's recorded signatures, not samples |
| Read the live meeting | Live tab | The in-progress meeting of your branch, its start time and its participants; an empty state when no meeting is running |
| Transcribe a recording | Transcript request for a recording | The text the workspace speech-to-text service recognized from the recording audio; the request fails with **Recording audio not found in Drive** when the file was never uploaded, and with **Speech-to-text could not transcribe this recording** when the service is unreachable |

A meeting with no entry shows **No meetings scheduled**; the transcript, summary and actions appear once one is scheduled.

## Limits

- The signature panel takes a document id and a signer; the page names no external signing provider.
- Transcription is done by the workspace speech-to-text service (BotModels, configured with `botmodels-host`, `botmodels-port` and `botmodels-api-key`, or the matching `BOTMODELS_*` environment variables). The audio is read from the recording's Drive object and uploaded to that service; there is no second copy on the server.
- A transcript is one segment covering the whole recording, labelled **Speaker 1**: the service returns text, not speaker turns, so the page does not claim diarization.
- The page documents no accuracy figure; quality depends on the installed speech model, the recording's audio quality and the language hint stored on the recording.

## Related

- [o365](./o365.md)

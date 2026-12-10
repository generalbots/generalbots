# PLAY 🟡 BETA

`PLAY` starts playback of an audio or video object in the conversation.
`STOP`, `PAUSE` and `RESUME` control it.

## Syntax

```basic
PLAY "media/intro.mp3"
PLAY "media/intro.mp3" WITH OPTIONS #{ loop: true }
STOP
PAUSE
RESUME
```

`PLAY` takes a drive path or URL. The options map is passed to the channel
adapter. `PREVIEW` is a related keyword that previews media without starting
full playback.

## Example

```basic
PLAY "media/welcome.mp3"
TALK "Playing the welcome message"
```

## Limits

- Playback support depends on the channel adapter; a text-only channel cannot
  play media.
- `PLAY` is not a general audio generator. Use the media tools to create or
  convert files first.
- `STOP`, `PAUSE` and `RESUME` take no arguments.
- The options map is adapter-specific; unknown keys are ignored or rejected by
  the adapter, not by the keyword.

Implementation: `botserver/crates/botbasic_comms/src/keywords/play/play_keyword.rs`.

See also [the generated messaging reference](./generated/messaging.md).

# Multimodal Module 🟡 BETA

The `botmultimodal` crate holds the image, video and speech configuration and provider adapters that back the BASIC multimodal keywords.

![The Admin guide path: multimodal configuration belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- Enabling image, video or audio handling for a bot.
- Checking which provider client a keyword calls before changing a key.
- Confirming that a local GPU is available for a model-backed step.

## Before you start

| Check | Requirement |
|---|---|
| Feature | The `multimodal` Cargo feature is compiled into the server. |
| Config | Image and video generator configuration live in `botmultimodal/src/multimodal/`. |
| Keywords | `IMAGE`, `VIDEO` and `AUDIO` are registered by `botbasic_ai`; `PLAY` is the audio playback keyword. |
| Authority | `botserver/crates/botmultimodal/src/` and the keyword registration modules. |

## Steps

1. Confirm the feature and the provider configuration are present. Image generation uses `image_generator_config.rs`; video generation uses `video_generator_config.rs`.
2. Set provider credentials in Vault for the bot. Media fetch and speech-to-text helpers live in `media_fetch.rs` and `speech_to_text.rs`.
3. Call the capability from a script only after the config is in place. `IMAGE` is registered by the analyze-image keyword module; `VIDEO` and `AUDIO` come from the AI keyword set. Use [PLAY](../04-basic-scripting/keyword-play.md) to play audio.
4. For a local model that needs a GPU, verify availability with [NVIDIA GPU Module](./nvidia.md).

## Verify

| Check | Expected result |
|---|---|
| Config resolved | Generator configuration loads with the expected provider values. |
| Image | An image call returns a response the script can use. |
| Video / audio | A generation or transcription call completes without a configuration error. |
| Secret hygiene | No provider key appears in the response or the log. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Remove or rotate the provider credential you added.
2. Disable the multimodal feature in the build if the capability is not wanted; a runtime-only switch does not exist.
3. Re-run the Verify table. No model name or URL is invented in configuration.

## Related

- [PLAY Keyword](../04-basic-scripting/keyword-play.md)
- [NVIDIA GPU Module](./nvidia.md)
- [Service Catalog](./catalog.md)

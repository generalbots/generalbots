# POST TO 🟡 BETA

`POST TO` publishes media or a caption to a social platform using the bot's
connected account.

## Syntax

```basic
POST TO "instagram" media, "caption"
POST TO "instagram", "caption"
```

The first form takes a platform, a media path or URL, and a caption. The second
takes a platform and a caption. Supported platform names in the implementation
are `instagram`, `facebook`, `linkedin` and `twitter`.

## Example

```basic
POST TO "linkedin", "media/launch.png", "We shipped the new release."
TALK "Posted"
```

## Limits

- The account must be connected for that platform; otherwise the call fails.
- `POST TO` is social publishing, not a generic HTTP POST. Use `POST` for APIs.
- Platform names are matched case-insensitively after trimming quotes.
- The caption and media are passed to the platform as-is; the keyword does not
  resize or validate the media.

Implementation: `botserver/crates/botbasic_comms/src/keywords/social/post_to.rs`.

See also [POST](./keyword-post.md) and
[the generated social reference](./generated/social.md).

# Consent System

Before the assistant acts in an app on your behalf, it asks you first unless you have already allowed that kind of action.

![Desktop app categories](../../assets/guides/desktop-map.svg)

## When you are asked

The gate covers actions the assistant starts on suite apps. Each request names
a user, an app and an action class, such as read, create, update, delete, share,
publish or payment.

1. The assistant requests an action.
2. If no grant exists, a card appears in the conversation with the request.
3. On other channels the same request is sent in a form the channel can show.
4. Your answer is recorded and the action continues or stops.

## Your choices

| Choice | Effect |
|---|---|
| **Allow once** | Runs this one action only; the next identical request asks again |
| **Always allow** | Stores a grant for that user, app and action class |
| **Deny** | Refuses the action |

## What stays allowed

| Limit | Behaviour |
|---|---|
| Destructive actions | Delete and payment always ask, even when a broader grant exists |
| Payment grants | Expire at the end of the month |
| Allow once | Used up by the single action it approved, then forgotten |
| Manual use | Using the apps yourself is never gated |
| Record | Every decision is written to the audit log (`consent_audit`) |

The gate is enforced on the assistant's command path and on the internal
automation executor. Grants can be reviewed and revoked in Settings.

## Related

- [Memory OS](./memory-os.md) — what the assistant keeps between chats.
- [Unified Settings](./unified-settings.md) — where grants are reviewed.

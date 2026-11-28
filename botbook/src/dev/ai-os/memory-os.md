# Memory OS

The assistant can keep useful facts about you between conversations, and you can see, change or remove what it kept.

![Desktop app categories](../../assets/guides/desktop-map.svg)

## What the assistant remembers

| Situation | What happens |
|---|---|
| After a conversation | The assistant may suggest a durable fact or preference to keep |
| You say "remember that …" | The fact is kept without waiting for a sample |
| A similar fact already exists | The older row is skipped or replaced instead of duplicated |
| You start a new chat | Relevant kept facts are added to the conversation, with pinned ones first |

## How to ask

1. Say **"remember that …"** with the fact you want kept.
2. Say **"forget …"** with the subject you want removed, for example "forget my old address".
3. Say **"forget everything"** (or "esqueça tudo") only when you really mean all of it.

## Where to manage it

The **Memory** app lists your entries and lets you edit, pin, merge and delete
them. Export and import use JSON, with a dry-run report before changes are
applied.

Older scripts that use the `REMEMBER` and `RECALL` keywords keep working.

## Limits

| Limit | Behaviour |
|---|---|
| Sampling | Only a sample of turns is checked for things to keep (20 % by default); an explicit "remember that" bypasses it |
| Context | Kept facts are added within a bounded amount of conversation context |
| Matching | "Forget" uses a conservative four-character stem (`writing` matches `write`) and ignores short locale words such as `pt` and `br` |
| Scope | A "forget" request with a subject never clears everything; only a plain "forget everything" does |
| No match | The assistant reports that nothing matched instead of claiming success |

## Related

- [Consent System](./consent.md) — how the assistant asks before acting.
- [Unified Settings](./unified-settings.md) — where personal settings live.

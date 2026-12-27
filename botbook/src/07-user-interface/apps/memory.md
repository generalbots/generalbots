# Memory 🟡 PREVIEW

> **Preview application.** Usable today, not yet part of the supported surface.

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/memory-screen.svg" alt="Memory Interface Screen" width="960" height="600"></div></figure>

Memory is the profile your assistant builds about you — preferences, context and
facts it should carry between conversations. The app is where you read that
list, correct it, pin what matters and export it.

## What it does

| Capability | Detail |
|---|---|
| **View memories** | Every stored row is listed with its kind, confidence and source |
| **Add a memory** | Write one directly instead of waiting for the assistant to infer it |
| **Edit** | Change the text in place; the row keeps its identity |
| **Pin** | Pinned rows are injected first, so they survive a long list |
| **Filter** | Chips per kind (`fact`, `preference`, `goal`, `event`, plus any other label present) and a text search |
| **Import** | Upload a JSON file; **Dry run** is on by default and only previews the counts |
| **Export** | Download every live row as JSON, with the superseded lineage excluded |

## Two lists, one assistant

The assistant reads memory from two independent stores, and this page shows only
the first:

| Where | What it holds | How it gets there |
|---|---|---|
| **Memory app** (this page) | Durable rows in `user_memories` | Added here, imported, or written through the API, extraction from chat turns, or the sample fixture |
| **Settings › Memory** | Per-person key/value notes in `chat_preferences`, sealed with a key derived from your id | A chat message such as “remember that …” / “lembre que …”, or the form in Settings |

Both are injected into the prompt. The Memory app's **Edit in Settings** button
deep-links to the second list, which is the one the chat “remember” phrasing
writes to.

## Forgetting

- **In chat**, “forget that …”, “forget everything about …”, “esqueça …” and
  the other phrasings listed in `core/user_memory/directives.rs` delete the
  matching Settings › Memory rows. Matching needs a distinctive word (four
  characters or more, with a conservative stem), so a subject-bearing request
  never removes everything; only a bare “forget everything” does. A request
  that matches nothing is answered as a no-op, never as success.
- **In this app**, the trash button on a card deletes that one row from
  `user_memories`. It is permanent and it does not touch the Settings list.

## Privacy

The banner in the app states the rule the storage enforces: a `private` row is
readable only by its owner; a `branch` row is also listed for members of the
same workspace branch. Nothing is published across organizations.

The chat pipeline resolves the signed-in user's workspace branch before recall,
so branch-shared rows reach the assistant's prompt along with the user's own
private rows. API writes copy the verified org/branch claims from the session
(or its workspace binding); a forged branch claim is rejected.

## Sample data

Demo environments get a deterministic fixture scoped to the sample tenant and
branch: one private fact, preference and pinned goal, plus one branch-shared
event owned by a colleague in the same sample branch, one `chat_preferences`
note for Settings › Memory, and an import/export JSON fixture with one pinned
and one branch item. Row ids and timestamps are fixed and rerunning the seed is
idempotent; a dry run over the fixture against the seeded sample reports the
expected create and skip counts.

Switching memory off in **Settings › Memory** stops the chat memory list from
being saved or injected. It does not empty `user_memories`, and this app's rows
remain part of recall.

## Limits

- There is no per-memory expiry or automatic review prompt; housekeeping is manual.
- Import is bulk-oriented (up to 500 items per call) and goes through the same
  dedupe rules as the app: identical text is skipped, a stronger restatement
  replaces the old row.
- Recall blends lexical overlap with a small local hashed word/trigram vector
  when no exact word matches; it does not call an external embedding service.
- Extraction from conversations runs through the deployment's configured
  language model (central Settings → Model or the bot/global provider) on a
  sampled share of turns and always for explicit “remember that” / “lembre que”
  phrases. Model failures are logged and leave the chat reply untouched.

## Opening it

Memory is a **preview** application. Turn on the **Preview** switch in the left
sidebar, then open **Memory** from the app menu.

## Related

- [Memory OS internals](../../13-ai-os/memory-os-internals.md) — storage, dedupe, recall and the API
- [Memory Management](../../03-knowledge-ai/memory-management.md) — `SET`/`GET USER MEMORY` and the per-bot scopes
- [Chat](./chat.md) — the conversation that reads this memory
- [Settings](./settings.md) — the switch and the second memory list
- [Apps overview](./) — stability classification for the whole suite

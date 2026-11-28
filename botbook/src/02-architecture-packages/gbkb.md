# .gbkb Knowledge Base 🟡 BETA

The `.gbkb` prefix holds the documents that a bot retrieves as grounding context during a conversation.

## Layout

```
{bot}.gbai/{bot}.gbkb/
├── policies/      one collection
├── products/      another collection
└── support/
```

Each subfolder is addressed as a collection from BASIC. The runtime in `botserver/src/core/bot/kb_context/` decides how context is assembled; the keyword implementation lives in the `botbasic_data` crate.

## BASIC surface

```basic
USE KB "policies"
TALK "How can I help you today?"
CLEAR KB "policies"
```

`USE KB` activates a collection for the conversation and `CLEAR KB` removes it. Both keywords are registered in source; search the `botbasic_data` keyword directory before documenting another KB keyword.

## Content ownership

`.gbkb` is Drive-owned: edit documents in `/tmp` and upload them with `oc`. The drive monitor reloads the bucket on change. For git-owned bots only `.gbdialog` and `.gbot` come from the ALM repository.

## Limits

| Claim | Status |
|---|---|
| Format list, chunk size, top-k and thresholds | Not asserted; none is stable enough to quote from this page. |
| Embedding model names | Not asserted; the configured provider is read from Vault at runtime. |
| Indexing timing | Read the retrieval authority before claiming a duration. |
| Vector store | Qdrant is the configured store; see `botserver/3rdparty.toml` for the version. |

## Related

- [Chapter 03: Knowledge Base](../03-knowledge-ai/README.md) — retrieval behaviour.
- [USE KB](../04-basic-scripting/keyword-use-kb.md) — keyword reference.
- [CLEAR KB](../04-basic-scripting/keyword-clear-kb.md) — keyword reference.

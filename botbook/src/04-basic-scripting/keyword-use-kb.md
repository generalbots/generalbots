# USE KB 🟡 BETA

`USE KB` selects a knowledge base for the current session.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
USE KB "knowledge_base"
```

## Example

```basic
USE KB "product_manual"
```

## What it does

`USE KB` attaches the named knowledge base to the session so retrieval uses it.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The companion `CLEAR KB` detaches it.

## Related

- [CLEAR KB](./keyword-clear-kb.md)
- [Knowledge Base System](../03-knowledge-ai/README.md)
- [Retrieval and RAG](../03-knowledge-ai/hybrid-search.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

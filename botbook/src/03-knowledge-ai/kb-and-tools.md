# KB and TOOL System Documentation 🟡 BETA

The KB and TOOL keywords control which knowledge a session can retrieve and which scripts the model may invoke during that session.

![Developer guide map](../assets/guides/dev-map.svg)

## Overview

A knowledge base is a bot-scoped folder under `.gbkb`; a tool is a compiled `.bas` script registered for the bot. Both are activated per session, so a conversation only sees what its script has explicitly enabled.

### Folder Structure

| Prefix | Holds | Source of truth |
|---|---|---|
| `{bot}.gbkb/` | Documents to index | Drive (runtime content) |
| `{bot}.gbdialog/` | Tool scripts (`*.bas`, `*.ast`) | Bot's ALM repository |
| `{bot}.gbot/` | Channel prompts and configuration | Bot's ALM repository |

### KB Loading Process

`USE KB` writes an active association into `session_kb_associations`; `CLEAR KB` removes it. The indexer embeds each document as a whole-file record with source metadata. Retrieval reads `rag-mode` and `mention-class`, builds a scoped collection name, and applies payload and ACL checks before returning text.

### Tool Loading Process

`USE TOOL` activates a registered script for the session; `CLEAR TOOLS` deactivates tools. Tool execution is separate from the LLM path: a tool call runs the compiled script directly.

## Session Management

| Keyword | Effect |
|---|---|
| `USE KB` | Activate an indexed folder. |
| `CLEAR KB` | Deactivate one or all knowledge bases. |
| `USE TOOL` | Activate a tool for the session. |
| `CLEAR TOOLS` | Deactivate tools. |
| `USE WEBSITE` | Register a crawled site as a collection. |

## Implementation Details

### Vector Database

Collections are named through `KbTenantScope`; every query is filtered by the server-resolved bot id. Payload stamps and a current-ACL verdict are rechecked on each result (`kb_chunk_is_authorized`).

### File Processing Pipeline

Files are extracted as whole documents, embedded with the bot's embedding configuration, and stored with path/type/bucket/tags metadata. No chunk splitting or overlap is applied. Retrieval uses the mode selected by `rag-mode`, described in [Retrieval and RAG](./hybrid-search.md).

## Configuration

Knowledge behaviour is read per bot from configuration: `rag-mode` selects the retrieval strategy, `embedding-url` / `embedding-model` determine vectors, and `mention-class` decides whether KBs and websites are consulted. There is no chunk-size or overlap setting, because documents are not chunked.

## Limits

- Activation is session-scoped; it does not carry into a new session.
- Documents are not chunked, so long files lose precision.
- Git-owned `.gbdialog` and `.gbot` content cannot be edited in Drive; changes go to the bot's repository.
- A tool must be registered and activated before a session can call it.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [.gbkb Package](../02-architecture-packages/gbkb.md) - Folder structure
- [Retrieval and RAG](./hybrid-search.md) - Retrieval modes
- [USE KB Keyword](../04-basic-scripting/keyword-use-kb.md) - Keyword reference
- [USE TOOL Keyword](../04-basic-scripting/keyword-use-tool.md) - Keyword reference

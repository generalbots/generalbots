# Document Processing API 🟡 BETA

Document processing is performed by mounted docs routes, not by a documents prefix.

![Developer guide map](../assets/guides/dev-map.svg)

## Endpoints

No endpoint is listed: no matching mounted route appears in the generated reference.

| Method | Path |
|---|---|
| — | — |

## Example

No request/response example applies because no route is verified for this page.

## What it does

| Topic | Verified endpoint | Source |
|---|---|---|
| This topic | none mounted | `botserver/src/main_module/routes/api_setup.rs` |

## Limits

- Consult the generated reference for the routes that are actually mounted.
- No route, parameter or threshold is asserted here that is absent from the code.

### Interoperability gaps

Only the generic `/api/docs/*` router ships. The table below records capabilities that are **not** implemented; it is kept in the book so an API consumer does not assume an Office Online or Google Workspace surface exists:

| Capability | Status |
|---|---|
| WOPI / Office for the web / Office Online | Not implemented |
| Google Workspace import/export connector with a conversion report | Not implemented |
| Font substitution, metric-compatible fallback, font embedding on export | Not implemented |
| Embedded objects / OLE round-trip | Not implemented |
| PDF form fill and save | Not implemented |

No `wopi` reference exists in `botserver/src`; the scanned source trees contain only the generic docs router. There is no ODF 1.3 conformance claim and no LibreOffice round-trip validator in the repository. ODT output is hand-built as an ODF 1.2 package and the import-security pass deliberately never reads non-XML parts, so there is no OLE or PDF-form round-trip to claim.

## Related

- [Generated REST reference](./generated/README.md) - Full verified route table.
- [Generated api-docs reference](./generated/api-docs.md) - Routes that serve this topic.
- [Storage API](./storage-api.md)
- [ML API](./ml-api.md)
- [Knowledge Base API](../03-knowledge-ai/kb-and-tools.md)

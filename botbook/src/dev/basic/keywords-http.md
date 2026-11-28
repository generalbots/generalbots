# HTTP & API Operations 🟡 BETA

HTTP keywords call external endpoints and are the only API surface available to a chat tool.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
POST HTTP "https://api.example.com/items" WITH data
```

## What it does

The catalog exposes the four verbs plus `GRAPHQL`, `SOAP` and `WEBHOOK`; `SET HEADER` and `CLEAR HEADERS` manage request headers.

## Keyword → effect

| Keyword | Effect |
|---|---|
| `GET HTTP` / `POST HTTP` / `PUT HTTP` / `DELETE HTTP` | Call a URL with the matching verb |
| `GRAPHQL` / `SOAP` | Post structured requests |
| `WEBHOOK` | Push to an external hook |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- No host, port or default endpoint is published by the catalog.

## Related

- [GET](./keyword-get.md)
- [POST](./keyword-post.md)
- [PUT](./keyword-put.md)
- [PATCH](./keyword-patch.md)
- [DELETE HTTP](./keyword-delete-http.md)
- [SET HEADER](./keyword-set-header.md)
- [GRAPHQL](./keyword-graphql.md)
- [SOAP](./keyword-soap.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

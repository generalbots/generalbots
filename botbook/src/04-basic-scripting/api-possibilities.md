# API Possibilities 🟡 BETA

BASIC reaches external systems through the registered HTTP keywords.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
GET HTTP "https://api.example.com/items"
```

## What it does

The catalog exposes `GET HTTP`, `POST HTTP`, `PUT HTTP`, `DELETE HTTP`, `GRAPHQL`, `SOAP` and `WEBHOOK` for API work.

## Keyword → effect

| Keyword | Effect |
|---|---|
| `GET HTTP` | Read a resource |
| `POST HTTP` | Create a resource |
| `PUT HTTP` | Replace a resource |
| `DELETE HTTP` | Remove a resource |
| `GRAPHQL` | Post a GraphQL query |
| `SOAP` | Post an XML envelope |
| `WEBHOOK` | Push a payload to an external hook |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- No endpoint, provider or default URL is published by the catalog; each caller supplies its own.

## Related

- [Keywords Reference](./keywords.md)
- [HTTP Operations](./keywords-http.md)
- [Tools and Integration](../08-rest-api-tools/README.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

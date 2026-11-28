# POST 🟡 BETA

`POST` issues an HTTP POST request.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
POST "https://api.example.com/items" WITH data
```

## What it does

`POST` sends data to the given URL and returns the response.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.

## Related

- [GET](./keyword-get.md)
- [PUT](./keyword-put.md)
- [PATCH](./keyword-patch.md)
- [DELETE HTTP](./keyword-delete-http.md)
- [SET HEADER](./keyword-set-header.md)
- [GRAPHQL](./keyword-graphql.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

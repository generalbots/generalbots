# PATCH 🟡 BETA

`PATCH` issues an HTTP PATCH request.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
PATCH "https://api.example.com/item/1" WITH data
```

## What it does

`PATCH` sends a partial update to the given URL with the supplied data.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.

## Related

- [GET](./keyword-get.md)
- [POST](./keyword-post.md)
- [PUT](./keyword-put.md)
- [DELETE HTTP](./keyword-delete-http.md)
- [SET HEADER](./keyword-set-header.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

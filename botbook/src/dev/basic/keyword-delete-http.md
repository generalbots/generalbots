# DELETE HTTP 🟡 BETA

`DELETE HTTP` issues an HTTP DELETE request.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
DELETE HTTP "url"
```

## Example

```basic
DELETE HTTP "https://api.example.com/item/1"
```

## What it does

`DELETE HTTP` calls the given URL with the DELETE verb and returns the response.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.

## Related

- [DELETE](./keyword-delete.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

# USE WEBSITE Keyword 🟡 BETA

`USE WEBSITE` attaches a web source to the session.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
USE WEBSITE "url"
```

## Example

```basic
USE WEBSITE "https://example.com/docs"
```

## What it does

`USE WEBSITE` makes the named site available as a source for the current conversation.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The URL is a source selector, not an endpoint the keyword calls.

## Related

- [USE KB](./keyword-use-kb.md)
- [FIND](./keyword-find.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

# USE WEBSITE 🟡 BETA

`USE WEBSITE "url"` registers a website for crawling and associates its
collection with the session. An optional `REFRESH` controls recrawl frequency.

## Syntax

```basic
USE WEBSITE "https://example.com/docs"
USE WEBSITE "https://example.com/news" REFRESH "1d"
```

The URL must start with `http://` or `https://`. Refresh strings accept a number
followed by `d`, `w`, `m` or `y`, or a plain number of days; a month is
approximated as 30 days and a year as 365.

## Behaviour

At compile time the directive registers the site for background crawling. At
runtime the keyword associates the site with the session. Repeated
registrations of the same URL keep the shortest refresh interval.

## Example

```basic
USE WEBSITE "https://example.com/pricing" REFRESH "1w"
question = HEAR "What does the pricing page say?"
FIND question
answer = LLM "Answer from the search results: " + question
TALK answer
```

## Limits

- Only HTTP(S) URLs are accepted. A local path raises a runtime error.
- The keyword returns a message string; a slow association returns
  `"Website association scheduled."` after three seconds rather than blocking.
- Crawling is a separate service. `USE WEBSITE` does not fetch the page inline.
- Use `CLEAR WEBSITES` to release the session's sites.

Implementation: `botserver/crates/botbasic_ai/src/keywords/use_website/`.

See also [USE KB](./keyword-use-kb.md) and
[the generated AI reference](./generated/ai.md).

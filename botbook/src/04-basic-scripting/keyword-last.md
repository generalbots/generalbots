# LAST 🟡 BETA

> **Reference lookup.** The authoritative signature, status and source file for this keyword are in the [generated BASIC reference](/04-basic-scripting/generated/index.html). The notes below are hand-written usage; where they disagree with the generated reference or the code, the generated reference and the code win.

`LAST` returns the final element of an array, or the final whitespace-separated
word of a string.

## Syntax

```basic
value = LAST(expression)
```

The parenthesis form is required: the compiler registers `LAST ( $expr$ )`.

## Behaviour

- On an array, it returns the last element and keeps that element's type
  (`LAST(SPLIT("a,b", ","))` returns `"b"`, not a debug string).
- On a string, it splits on whitespace and returns the final token. An empty or
  whitespace-only string returns `""`.
- It does not modify the input.

## Example

```basic
command = LAST("search books about Rust")
TALK "Last word: " + command   ' Rust

parts = SPLIT("inbox/report.pdf", "/")
file = LAST(parts)
TALK "File: " + file           ' report.pdf
```

## Related

- `FIRST` returns the first element or word.
- `FIRST_ELEM` / `LAST_ELEM` are the array-specific functions.

Implementation: `botserver/crates/botbasic_core/src/keywords/last.rs`.

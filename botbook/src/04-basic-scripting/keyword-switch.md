# SWITCH 🟡 BETA

`SWITCH` is an engine-provided multi-way branch. It does not need a registration
and does not require `BREAK`.

## Syntax

```basic
SWITCH value
    CASE "a"
        TALK "A"
    CASE "b", "c"
        TALK "B or C"
    DEFAULT
        TALK "other"
END SWITCH
```

The expression is evaluated once. The first matching `CASE` runs; a `CASE` may
list several comma-separated values. If nothing matches and `DEFAULT` exists,
that block runs. Execution continues after `END SWITCH`; there is no fall-through
and no `BREAK`.

## Example

```basic
role = GET role
SWITCH role
    CASE "manager"
        USE KB "management"
    CASE "support"
        USE KB "helpdesk"
    DEFAULT
        USE KB "public"
END SWITCH
```

## Limits

- `SWITCH` is a Rhai built-in transformed by the compiler, so it does not appear
  as a registered BASIC keyword.
- Use `END SWITCH`, not `END`.
- String and numeric cases compare by value; an object or array case is not a
  useful match key.
- For range or predicate logic use `IF`/`ELSE IF`.

See [the generated grammar summary](./generated/grammar-summary.md) and
[the generated control reference](./generated/control.md).

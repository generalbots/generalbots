# ON CHANGE 🟡 BETA

`ON CHANGE` is not an active BASIC keyword.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

The closed catalog lists the name, but `register_on_change_keywords` in `crates/botbasic_system/src/keywords/on_change.rs` has an empty body, and `keyword_reference.rs` states explicitly that there is no `ON CHANGE`.

## Use instead

Use `ON EVENT "event_name"`; the event declaration takes only the event name and the tool being compiled is the tool that runs.

## Limits

- No registration exists, so no Cargo feature enables this keyword.
- The folder-monitor module is not a keyword registration.

## Related

- [ON EMAIL](./keyword-on-email.md)
- [ON](./keyword-on.md)
- [SET SCHEDULE](./keyword-set-schedule.md)
- [COPY](./keyword-copy.md)
- [MOVE](./keyword-move.md)
- [USE ACCOUNT](./keyword-use-account.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

# BOOK / BOOK_MEETING / CHECK_AVAILABILITY Keywords 🟡 BETA

`BOOK` creates a booking.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`BOOK` is registered for calendar-backed bots; the exact call form is not published in the generator reference.

## Unregistered forms

`BOOK_MEETING` and `CHECK_AVAILABILITY` appear in no keyword registration and are not documented as available.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `calendar` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [SET SCHEDULE](./keyword-set-schedule.md)
- [WAIT](./keyword-wait.md)
- [SEND MAIL](./keyword-send-mail.md)
- [Calendar Integration](../../desktop/interface/apps/calendar.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

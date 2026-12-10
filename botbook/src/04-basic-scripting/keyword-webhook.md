# WEBHOOK 🟡 BETA

`WEBHOOK` names an HTTP endpoint that runs the current script. It is both a
compile-time directive and a no-op runtime keyword.

## Syntax

```basic
WEBHOOK "incoming-order"
```

The endpoint is normalized to lowercase alphanumerics, `-` and `_`. The compiler
registers it in `system_automations` with kind webhook, target endpoint and the
script name. A request to that endpoint later runs the script.

The runtime registration `WEBHOOK $expr$` only returns
`"webhook:<endpoint>"`; it does not send an HTTP request.

## Example

```basic
WEBHOOK "incoming-order"
order = body
TALK "Order " + order.id + " received"
```

The `body` value is supplied by the webhook delivery path, not by `WEBHOOK`
itself.

## Limits

- `WEBHOOK` registers an inbound endpoint. It is not a client for calling
  someone else's webhook; use `POST`/`PUT`/`PATCH` for that.
- The call is a directive, so it must be a top-level line. It conflicts with
  `SET SCHEDULE`, `ON UPDATE OF`, `ON EMAIL` and `ON CHANGE` (`E-BAS-0001`).
- Endpoint names are sanitized; two names that differ only by punctuation can
  collide.
- The script still needs the payload shape its code expects; `WEBHOOK` does not
  validate or document it.

Implementation: `botserver/crates/botbasic_compiler/src/preprocess_basic.rs`
and `botserver/crates/botbasic_comms/src/keywords/webhook/registration.rs`.

See also [POST](./keyword-post.md) and
[the generated control reference](./generated/control.md).

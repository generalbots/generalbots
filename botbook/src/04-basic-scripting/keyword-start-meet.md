# START MEET / JOIN MEET 🟡 BETA

There is no `START MEET` or `JOIN MEET` BASIC keyword in the runtime. Meeting
creation is an HTTP API and a UI feature, not a script primitive.

## Status

| Name | Registered? |
|---|---|
| `START MEET` | no |
| `JOIN MEET` | no |
| `START MEETING` | no |

The only meeting entry point in the tree is the minutes service route
`POST /api/minutes/forms/meeting/start/:id` and the Meet app UI. Neither is a
BASIC custom syntax.

## What to use instead

- Use the Meet app or the minutes API from a tool that makes an HTTP call.
- `POST "https://…/api/minutes/forms/meeting/start/" + id, #{}` if the endpoint
  is reachable from the bot's network.
- For a calendar-style reminder, use `SET SCHEDULE` and `SEND MAIL`.

Do not copy a `START MEET` example into a `.bas` file; it will not compile.
The generated reference lists advertised-but-unregistered names and does not
contain this one.

See [the generated grammar summary](./generated/grammar-summary.md).

# Approving what the assistant does

When the assistant wants to change something in a suite application on your
behalf — create a record, send a document, delete rows, take a payment — it
asks first. This page explains the card, the answers and how to take a
permission back. The machinery behind it is in
[Consent system](../13-ai-os/consent-system.md).

## When the card appears

The assistant proposes an action; the server checks whether you already granted
that kind of action on that application. If not, it creates a pending request
valid for **five minutes** and renders a card in the conversation. Nothing has
happened to the application yet.

The card names the application, the action class (for example `update`,
`delete`, `payment`), a risk level, and the arguments the assistant intends to
use. Only hashes of those arguments and a sanitised view are written to the
audit trail, not the values themselves.

## What the answers mean

| Button | Effect |
|---|---|
| **Allow once** | Runs this one action. The approval is consumed; the next identical request asks again. |
| **Allow for this run** | Reuses the grant for six hours within the same run. |
| **Allow for 1 hour** | Reuses the grant for one hour. |
| **Always allow** | Stores a grant with no expiry, until you revoke it — except for `payment`, which still re-asks at the end of the month. |
| **Deny** | Refuses the action; the refusal is audited. |

Two classes ignore “always” and ask every time: **delete** and **payment**.
Payment additionally stops being covered when its monthly cycle ends, so an
approval given in March does not pay in April.

In the assistant shell the card is reduced to **Deny** / **Allow once**, and the
conversation may instead offer *this kind of action in this conversation* or,
for agent-VM work, *all in-VM actions in this conversation* — that last one is a
24-hour `vm_all` grant and never covers sending data out of the VM (Drive or an
external drive).

Only the person who was asked can answer. A card raised in one conversation
cannot be answered from another.

## Taking a permission back

Broad VM grants are listed and revoked from the bar above the chat composer
(`06c_vm_all_bar.js`, `08c_consent_vm_bar.js`); each row is removed with
`DELETE /api/consent/permissions/{id}`. The server also serves an HTML table of
every grant at `/api/ui/consent/table`.

One inconsistency, stated rather than hidden: the message shown when an action
is refused points to **Settings › App permissions**, and there is no such
section in Settings today. Revocation lives in the chat bar until that view
ships.

## What is not gated

- **Your own use** of an application is never gated: opening a sheet, editing a
  document or sending a file yourself does not raise a card.
- **Read-only commands** are classified as `read` and are the least intrusive;
  they do not ask for the destructive path.
- **Builds without the consent feature** run with the gate open, which is the
  legacy behaviour. The `gblite` and default builds include it.

## Related

- [Consent system](../13-ai-os/consent-system.md) — action classes, scopes, audit and the HTTP surface
- [Chat](./apps/chat.md) — where the card appears
- [Agent Mode & Snapshots](../13-ai-os/agent-mode.md) — the VM actions the card classifies
- [Security policy: what it means for you](../09-security/security-policy-users.md) — where consent sits in the wider model

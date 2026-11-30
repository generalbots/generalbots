# Mail — Email Client

## What it is

Mail is the email client: folders, labels, signatures, rules and templates, with scheduling and automatic replies.

![Desktop app categories](../../../assets/guides/desktop-map.svg)

<img src="../../../assets/suite/mail-screen.svg" alt="Mail inbox screen">

<img src="../../../assets/suite/mail-flow.svg" alt="Mail delivery flow">

## Open it

| Task | Where | Label you will see |
|---|---|---|
| Open the app | Desktop launcher | **Mail** |
| Read folders | Sidebar | **Inbox**, **Sent**, **Drafts** |
| Start a message | Header action | **Compose** |

1. Click **Start**, then **Mail**.
2. Choose **Inbox**, **Sent** or **Drafts**.

## Do this

| Task | Control | Label you will see |
|---|---|---|
| Organise mail | Settings dialog | **Manage Labels**, **Label Name**, **Color**, **Create** |
| Add a signature | Settings dialog | **New Email Signature**, **Signature Name**, **HTML Content**, **Save** |
| Add a rule | Settings dialog | **New Email Rule**, **Rule Name**, **Condition (Sender contains)**, **Action** |
| Add a template | Settings dialog | **New Email Template**, **Template Name**, **Subject**, **Body HTML** |
| Act on a message | Message actions | **Archive**, **Star**, **Delete** |
| Attach a file | Compose dialog | **Attach** — the selected files are sent with the message; removing a chip drops the file |
| Answer a thread | Message actions | **Reply**, **Reply all** — the answer carries the original Message-ID, so it stays in the same conversation |
| Set automatic replies | Settings dialog | **Automatic Replies**, **Send automatic replies**, **Start date**, **End date**, **Message** |
| Send later | Compose dialog | **Schedule Send**, **Date**, **Time**, **Schedule** |
| Restrict replies | Compose dialog | **Send only to people in my organization** |
| Answer a meeting invitation | Message actions | **Accept**, **Decline** — save the event to your calendar (Accept) and reply to the organizer |

## Limits

- Delivery needs the mail server (Stalwart). A fixed image without that component hides the app instead of showing an empty pane.
- The rule condition shown is **Condition (Sender contains)**; the page documents no other condition type.
- Schedule Send is a composer action; the page names no delivery guarantee for it.
- Meeting invitations are plain messages with a `Meeting:` subject and a `When:` line in the body; the reply address comes from the message's reply action.
- Read receipts on HTML mail use a first-party 1x1 pixel. Set `EMAIL_READ_PIXEL=false` to opt out and `GB_PUBLIC_URL` to change the host that serves the pixel.

## Related

- [Sheets](./sheet.md)
- [Suite manual](../suite-manual.md)
- [Chat](./chat.md)
- [Email API](../../../dev/api/email-api.md)
- [SEND MAIL keyword](../../../dev/basic/keyword-send-mail.md)
- [Intelligent email triaging](../../../dev/knowledge-ai/intelligent-email-triaging.md)

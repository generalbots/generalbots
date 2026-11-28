# Communicate

## What it is

Mail, Meet, Social and Message Templates cover messages to people. Attendant and Handoff handle conversations that need a person; Concierge turns a written goal into actions across apps.

## Open it

Click **Start**, type the app name, then select its tile. Enable **Preview mode** for preview tiles ([Find an app](./01-find-an-app.md)).

## Mail and Meet

| Task | App | Label you will see |
|---|---|---|
| Write a message | Mail 🟢 GA | **Compose**, **Subject**, **Send** |
| Work through folders | Mail 🟢 GA | **Inbox**, **Starred**, **Drafts**, **Sent**, **Trash** |
| Answer or pass on a message | Mail 🟢 GA | **Reply**, **Reply All**, **Forward** |
| Begin a video call | Meet 🟡 PREVIEW | **Start Meeting**, **Join Meeting** |
| Control a call | Meet 🟡 PREVIEW | **Mute**, **Camera On**, **Share Screen** |
| Keep a record | Meet 🟡 PREVIEW | **Start Recording**, **Recordings** |

Full pages: [Mail 🟢 GA](../07-user-interface/apps/mail.md) and [Meet 🟡 PREVIEW](../07-user-interface/apps/meet.md). Put an event in [Calendar 🟢 GA](../07-user-interface/apps/calendar.md) first if you want a time on the schedule.

> **A component is required.** Mail needs the mail server (Stalwart); Meet needs the meeting server (LiveKit). A fixed image without the component hides the app from the catalog rather than opening an empty pane.

## Other communication apps

| App | What it does (registry description) | App page |
|---|---|---|
| Social 🟡 PREVIEW | Social media posting and feed management — **Feed**, **Communities**, **New Post**, **What's on your mind?** | [Social 🟡 PREVIEW](../07-user-interface/apps/social.md) |
| Message Templates 🟡 PREVIEW | Channel message templates for email, WhatsApp, social, bot and notifications — **Create Template**, **Template Name**, **Channel** | [Message Templates 🟡 PREVIEW](../07-user-interface/apps/templates.md) |
| Attendant 🟡 PREVIEW | Human attendant console with queue and LLM assist — **Waiting**, **Mine**, **No conversations in queue** | [Attendant 🟡 PREVIEW](../07-user-interface/apps/attendant.md) |
| Handoff 🟡 PREVIEW | Human handoff and escalation workflows | [Handoff 🟡 PREVIEW](../07-user-interface/apps/handoff.md) |
| Concierge 🟡 PREVIEW | Natural-language goal execution across every app | [Concierge 🟡 PREVIEW](../07-user-interface/apps/concierge.md) |

1. Open **Message Templates**, choose **Create Template** and set the **Channel** (for example Notification).
2. Open **Social**, choose **New Post** and write in **What's on your mind?**.
3. To take over a conversation, open **Attendant Console** and select a row under **Waiting** or **Mine**.

## Limits

- **Attendant 🟡 PREVIEW** requires CRM features enabled for the bot; the app says so when they are not (`config.csv` and an `attendant.csv` team file are named in its own strings).
- Every app marked 🟡 PREVIEW above is outside the support SLA and hidden until **Preview mode** is on.
- Templates are message templates, not a mail account or a scheduler.

## Related

[Organize work](./04-organize-work.md) · [Business apps](./06-business-apps.md) · [Generated app cards](../07-user-interface/apps/generated/cards.md)

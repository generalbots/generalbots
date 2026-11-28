# How To... Tutorials

**What it is.** Short task pages for the Desktop suite: create a bot, write a dialog, add knowledge documents, connect a channel and monitor a running bot.

**Open it.** Start with the page whose outcome you need. Each page states its prerequisite before the steps.

**Do this.** Follow the numbered steps in order and check the result in the app named by the step.

**Limits.** A tutorial does not change product configuration; the linked reference chapters do. Status markers in page titles describe maturity, not permission.

![Desktop app map: Chat, Office, Tasks, Meet, Work apps, Settings and Help](../../assets/guides/desktop-map.svg)

## About These Tutorials

| Page | Outcome | Main surface |
|---|---|---|
| [Create Your First Bot](./create-first-bot.md) | A bot you can talk to | Chat |
| [Write Your First Dialog](./write-first-dialog.md) | A `.bas` script the bot calls | Drive and Chat |
| [Add Documents to Knowledge Base](./add-kb-documents.md) | Documents the bot can answer from | Drive and Chat |
| [Connect WhatsApp](./connect-whatsapp.md) | A messaging channel on the bot | Channels and Settings |
| [Monitor Your Bot](./monitor-sessions.md) | Live sessions and health | Monitoring |

## Getting Started

1. Open the suite shell.
2. Choose **Chat** from the launcher and send a message.
3. If the bot does not answer, read [Monitor Your Bot](./monitor-sessions.md) before changing configuration.

See [First Conversation](../../01-getting-started/first-conversation.md) for the first exchange.

## Knowledge Base

Knowledge is stored in the bot's Drive package. Upload a document, wait for indexing, then ask a question in Chat. The full task is in [Add Documents to Knowledge Base](./add-kb-documents.md); the behaviour is described in [Knowledge Base](../../03-knowledge-ai/knowledge-base.md).

## BASIC Dialogs

A dialog is a `.bas` file in the bot's dialog folder, compiled and called at runtime. Start with [Write Your First Dialog](./write-first-dialog.md), then use the [BASIC scripting chapter](../../04-basic-scripting/README.md) for keywords.

## Messaging Channels

Channels connect external messaging platforms to a bot. The channel list and setup reference live in [Channels](../../06-channels/README.md); the worked example is [Connect WhatsApp](./connect-whatsapp.md).

## Analytics and Monitoring

Live sessions, message counts and service health are in the monitoring app. See [Monitor Your Bot](./monitor-sessions.md) and the [Suite User Manual](../suite-manual.md).

## Keyboard Shortcuts

Use the shell shortcuts in the [Suite User Manual](../suite-manual.md). Tutorials do not define extra key bindings.

## Getting Help

| Symptom | First check |
|---|---|
| Bot silent | Session and health in monitoring |
| Answer from wrong source | Knowledge indexing and prompt |
| Page empty | API service and reload |

## Tips for Following Tutorials

### Before you start

- Confirm the bot exists and Chat answers a simple message.
- Keep credentials in Vault; never paste them into a tutorial file.
- Work in Drive for bot content, not in the local filesystem.

### If something goes wrong

Read the error text, check the service log, then re-run only the failed step. Do not restart the service to hide an error.

## Marker Legend

| Marker | Meaning |
|---|---|
| 🟢 GA | Shipped and supported |
| 🟡 BETA / PREVIEW | Usable, still changing |

The [contributing guidelines](../../12-ecosystem-reference/contributing-guidelines.md) explain how to propose a correction to a tutorial.

## Related

- [Configuration and deployment](../../10-configuration-deployment/README.md)
- [Suite User Manual](../suite-manual.md)
- [Chapter overview](../README.md)

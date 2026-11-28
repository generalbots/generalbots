# How To: Connect WhatsApp 🟡 BETA

**What it is.** WhatsApp is a messaging channel: inbound messages reach the bot and bot answers are delivered back through the provider adapter. The adapter and its auth fields live in the integration catalog and provider crate, not in a page.

**Open it.** Open **Settings › Integrations** in the suite, or read the channel setup reference for the server-side fields.

**Do this.** Supply the provider credentials from Vault, register the webhook with the provider, then send a test message and check it in the bot's Chat history.

**Limits.** No Meta Business step-by-step is in this repository, so none is reproduced here. Do not quote message windows, quality ratings or token lifetimes from this page.

## Objective

Have one WhatsApp number deliver messages to a bot and receive its answers.

## Time Required

No estimate is published in the source. Provider review time is outside this repository.

## Prerequisites

- A bot that already answers in Chat.
- WhatsApp Business credentials in Vault, not in a file.
- A publicly reachable webhook URL from your proxy configuration.

## Understanding WhatsApp Integration

| Layer | Authority |
|---|---|
| Provider, auth and actions | `botserver/src/apps/integration_catalog/` and `botserver/crates/botintegrations/src/providers/` |
| Channel setup | [WhatsApp Quick Start](../../../admin/channels/whatsapp-quick-start.md) |
| Bot identity on the channel | `PROMPT-WHATSAPP.md` in the bot's `.gbot/` |

## Step 1: Set Up Meta Business Account

### 1.1 Go to Meta for Developers

External provider consoles are not part of this repository. Obtain the account and app from your organisation's provider administrator.

### 1.2 Log In with Facebook

Provider sign-in is handled by the provider, not by General Bots. Never store a provider session token in the repository.

### 1.3 Create a Meta Business Account (If Needed)

Account creation is a provider-side step. Record the resulting identifiers in Vault.

## Step 2: Create a WhatsApp App

### 2.1 Go to My Apps

Provider console navigation is not documented here.

### 2.2 Create a New App

Create the app in the provider console and keep its identifier with the other channel credentials.

### 2.3 Fill In App Details

Use your organisation's real details. Do not copy example values from documentation into production.

### 2.4 Add WhatsApp to Your App

Enable the WhatsApp product on the provider side; the General Bots side only consumes the credentials and webhook.

## Step 3: Configure WhatsApp Settings

### 3.1 Get Your API Credentials

Read the phone number id, business account id and access token from Vault. The adapter expects them as configuration, never as literals in source.

### 3.2 Create a Permanent Access Token

Token creation is a provider operation whose exact steps live outside this repository. Store the result in Vault.

### 3.3 Configure the Webhook

Point the provider webhook at the botserver webhook route published by your proxy. Confirm the route with the endpoint catalog rather than guessing a path.

### 3.4 Subscribe to Webhook Events

Subscribe only to the message events the adapter consumes. Verify the subscription in the provider console.

## Step 4: Configure General Bots

### 4.1 Open Bot Settings

Open **Settings** in the shell and find the integrations section. Channel-level fields are server configuration.

### 4.2 Enter WhatsApp Credentials

Supply the values from Vault. Credentials belong in Vault; `config.csv` holds non-secret bot settings.

### 4.3 Test the Connection

Send a message from the number and confirm the bot answers. Check the channel adapter log if it does not.

### 4.4 Save and Enable

Persist the channel configuration and enable it. A saved but disabled channel does not deliver messages.

## Step 5: Test Your WhatsApp Bot

### 5.1 Add Test Phone Number

Register a test recipient with the provider. Keep test numbers out of production lists.

### 5.2 Send a Test Message

Send one short message, read the answer, then decide the next message. Do not batch several messages into one test.

### 5.3 Verify in General Bots

Check the bot's message history and the monitoring app for the session. See [Monitor Your Bot](./monitor-sessions.md).

## 🎉 Congratulations!

The channel is connected. Continue with a dialog or knowledge documents.

## Going to Production

### Add a Real Phone Number

Register the production number with the provider and update the Vault entry. Keep the test number for regression checks.

### Submit for App Review

App review is a provider process. Nothing in this repository can shorten or replace it.

### Set Up Message Templates

Templates are defined with the provider. The bot sends answers through the adapter; it does not author templates itself.

## Troubleshooting

### Problem: "Webhook verification failed"

Confirm the configured URL and verification token match what the provider sends.

### Problem: Messages not arriving

Check the webhook subscription, the channel enable flag and the provider's own delivery log.

### Problem: Bot responds slowly

Check the bot's model call and the monitoring app before changing channel settings.

### Problem: "Error 190: Invalid OAuth access token"

Refresh the token with the provider and update the Vault entry. Do not paste the new token into a page.

### Problem: Phone number shows as unverified

Verification is provider-side. Confirm the number in the provider console.

## What You Learned

- Which source defines the WhatsApp adapter and its auth fields.
- Why credentials stay in Vault.
- How to confirm delivery in the bot's own history.

## Next Steps

- [Write Your First Dialog](./write-first-dialog.md)
- [Add Documents to Knowledge Base](./add-kb-documents.md)
- [Chat](../apps/chat.md)

## Quick Reference

### WhatsApp Message Limits

Limits are set by the provider and change independently of this repository. Read the provider's current policy.

### Quality Rating

Quality rating is a provider concept, not a General Bots setting.

### Key URLs

Use the provider console URLs issued to your organisation. Do not hardcode third-party addresses in documentation.

### Configuration via config.csv

`config.csv` carries non-secret bot parameters. Provider credentials belong in Vault; a secret in `config.csv` is a configuration error.

## See Also

- [Compliance](../apps/compliance.md)
- [Sources](../apps/sources.md)
- [Create Your First Bot](./create-first-bot.md)

# How To: Create Your First Bot 🟡 BETA

**What it is.** A bot is a set of files in Drive: a `.gbai` workspace containing the bot's `.gbot` configuration, `.gbdialog` scripts, `.gbkb` knowledge and `.gbdrive` files. For a git-owned bot, the `.gbot` and `.gbdialog` folders come from the bot's ALM repository.

**Open it.** Open the suite shell and choose **Chat**. The launcher also exposes **Sources** for repositories, apps, prompts, templates and MCP servers.

**Do this.** Materialise the bot in Drive, confirm the drive monitor loaded it, then talk to it in Chat.

**Limits.** There is no "Create Bot" wizard in the suite markup. Do not follow instructions that name such a button.

## Objective

Have a bot you can address in Chat that answers a simple message.

## Time Required

Depends on how the bot is provisioned. No estimate is published in the source; measure against the drive monitor's own load log.

## Prerequisites

- A running suite and API service.
- Drive credentials from Vault for any file operation.
- For a git-owned bot, a repository containing `PROMPT-{CHANNEL}.md` in `.gbot/`.

## Step 1: Access the Suite

### 1.1 Open Your Browser

Open a browser on the machine that can reach the suite service. The shell address is the suite's HTTP endpoint.

### 1.2 Navigate to Your General Bots URL

Use the address of your own deployment. Do not copy an address from a documentation example; the host comes from your proxy configuration.

### 1.3 Log In (If Required)

The desktop edition signs in with the administrator created by the first-run wizard. The login service is the only domain that serves sign-in.

## Step 2: Create a New Bot

### 2.1 Open the Apps Menu

Use **All Apps** in the launcher to list registered apps.

### 2.2 Select "Sources"

**Sources** groups repositories, apps, prompts, templates and MCP servers. It is a discovery surface, not the bot creation path.

### 2.3 Click "New Bot"

No such button exists in the suite markup. Provision the bot in Drive or in its ALM repository instead.

### 2.4 Enter Bot Details

The bot name comes from the folder prefix in Drive: `{workspace}.gbai/{bot}.gbdialog/…`. Keep it lowercase and unique within the workspace.

### 2.5 Click "Create Bot"

No such button exists. Push the repository or upload the package with `oc`, then wait for the drive monitor to register the bot.

## Step 3: Configure Basic Settings

### 3.1 Open Bot Settings

Bot-level settings live in `config.csv` inside the bot's `.gbot` package. Credentials belong in Vault, not in that file.

### 3.2 Set the Welcome Message

Author the greeting in `start.bas` with `TALK`. A channel prompt lives in `PROMPT-{CHANNEL}.md`.

### 3.3 Configure AI Model (Optional)

LLM settings are read from the bot's Vault path, then the global fallback. Do not hardcode a model name in documentation.

### 3.4 Save Settings

For Drive-owned content, upload the changed file with `oc`; the drive monitor reloads it. For a git-owned bot, commit and push in the ALM repository. Never edit a materialised repo copy directly in Drive.

## Step 4: Test Your Bot

### 4.1 Open Chat

Open the shell and choose **Chat**. Chat opens automatically in the reduced desktop edition.

### 4.2 Select Your Bot

On a platform host, the bot comes from the Host header; a `?bot=` query parameter on another host is ignored.

### 4.3 Send a Test Message

Type a short message in the composer and choose **Send**.

### 4.4 Verify the Response

Check that the answer arrives as streamed bot frames and that any suggestion buttons appear. See [First Conversation](../../01-getting-started/first-conversation.md).

## 🎉 Congratulations!

You now have a bot reachable in Chat. Continue with a dialog or a knowledge document.

## Troubleshooting

### Problem: "Create Bot" button is disabled

There is no such button. Check the drive monitor log instead.

### Problem: Bot doesn't respond

Check that `PROMPT-{CHANNEL}.md` is present and that the drive monitor registered the bot; a missing prompt silently uses the generic fallback.

### Problem: "Permission denied" error

Re-read Drive credentials from Vault and configure `oc` again. Do not put credentials in the repository.

### Problem: Page won't load

Check the suite service and reload. A 200 from a fallback page does not prove the right page loaded; compare the title.

## What You Learned

- Where a bot's files live and which parts are git-owned.
- Why the drive monitor, not a wizard, makes a bot available.
- How to confirm the bot in Chat.

## Next Steps

- [Write Your First Dialog](./write-first-dialog.md)
- [Add Documents to Knowledge Base](./add-kb-documents.md)
- [How To... Tutorials](./README.md)

## Quick Reference

### Bot Naming Rules

| Rule | Source |
|---|---|
| Folder prefix identifies the bot | `{workspace}.gbai/{bot}.gbdialog/` |
| Names are lowercase in Drive object keys | Drive monitor discovery |
| `-dev` is reserved for twin databases | `is_reserved_dev_bot_name` |

### Essential Settings Checklist

1. `PROMPT-{CHANNEL}.md` present in `.gbot/`.
2. `start.bas` compiled and registered as a tool.
3. Vault entry for the bot's LLM settings, or a global fallback.
4. Bot visible in Chat after the drive monitor loads it.

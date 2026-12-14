# Message Templates 🟡 PREVIEW - Content

> **Reusable channel message templates**

> **Where to find it:** the standalone launcher entry was retired in #3376.
> Open **Campaigns → Templates** (or a saved `/templates` link, which forwards
> to that tab). The catalog editor keeps the template id, channel, subject,
> body and AI prompt used by email, WhatsApp, social, bot and notification
> campaigns.

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/templates-screen.svg" alt="Templates Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Templates is a content management system within General Bots Suite that enables creation and management of reusable message templates for email, WhatsApp, social media, and bot responses. Templates streamline communication workflows by providing consistent, branded content across all channels.

---

## Features

### Templates

| Action | Description |
|--------|-------------|
| **Browse** | List the catalog in Campaigns → Templates, filtered by channel |
| **Search** | Filter by template name or body text |
| **Create** | Build a template with name, channel, subject, body and AI prompt |
| **Edit** | Modify an existing template |
| **Preview** | Render the body with sample variable values |
| **Duplicate** | Copy a template and edit the copy |
| **Delete** | Remove a template after confirmation |
| **Impact preview** | Before a content change is saved, lists the scheduled campaigns that still send with the template and requires explicit confirmation |
| **Use in campaign** | Prefill the campaign editor with the template channel, subject and body |

### Channels

The channel filter offers All, Email, WhatsApp, Social, Bot and Notification.
Instagram and Facebook campaigns publish through the Social template channel.

| Channel | Description |
|---------|-------------|
| **Email** | Subject and body used by email campaigns |
| **WhatsApp** | Message body for WhatsApp campaigns |
| **Social** | Post body for Instagram and Facebook campaigns |
| **Bot** | Response templates used by the bot |
| **Notification** | Multi-channel notification text |

### Variables

| Feature | Description |
|---------|-------------|
| **Insert** | Click a variable chip to insert `{{contact.name}}`, `{{contact.email}}`, `{{company}}`, `{{date}}`, `{{bot.name}}` or `{{user.name}}` |
| **Preview** | Sample values replace the variables in the preview (for example `{{company}}` becomes `Acme Corp`) |
| **Unknown variables** | A placeholder with no sample value renders as `[variable]` instead of failing |

### Import/Export

| Action | Description |
|--------|-------------|
| **Export JSON** | Download the whole catalog as `templates-export.json` |
| **Import JSON** | Pick a JSON array; each record is posted back to `/api/xrm/templates` |

### Preview

| Feature | Description |
|---------|-------------|
| **Inline preview** | The editor renders the body as you type |
| **Full preview** | Open a template's rendered body in a read-only dialog |


# WhatsApp Channel 🟡 BETA

This page is retired. The maintained WhatsApp setup, capability matrix,
credentials, webhook security, number-to-bot binding and send limits are in the
Standard edition under [WhatsApp](/standard/en/10-channels/whatsapp.html).

The endpoint contract remains in the API reference; the signature rules are in
[Channel model](/dev/en/07-channels/channel-model.html).

## Channel publishing — unsupported (verified 2026-12-27)

Meta's official WhatsApp developer documentation exposes the **WhatsApp Business
Cloud API** for messages to recipient phone numbers and the **Business
Management API** for business assets and templates. As of **2026-12-27** it
documents no public endpoint, OAuth scope, system-user permission, app-review
path or Business/Partner eligibility program for publishing posts to **WhatsApp
Channels**, and no Channel-post text limit, media type/size limit or publishing
rate limit. WhatsApp Channels are managed in the WhatsApp app surfaces; the
Cloud API send path is contact messaging (session messages and approved
templates, including media messages to contacts), not a Channel post.

| Official source (accessed 2026-12-27) | Documented scope |
|---|---|
| [WhatsApp Business Platform — Cloud API](https://developers.facebook.com/docs/whatsapp/cloud-api) | WhatsApp Business messaging over Cloud API: send messages to recipient phone numbers with a WhatsApp Business phone number id and access token. No Channels posting endpoint or Channel scope. |
| [Cloud API — Messages reference](https://developers.facebook.com/docs/whatsapp/cloud-api/reference/messages) | `POST /{phone-number-id}/messages` sends text, media, interactive and template messages to a recipient phone number (`to`). No `channel_id` recipient, Channel post type or Channel media limit is documented. |
| [WhatsApp Business Management API](https://developers.facebook.com/docs/whatsapp/business-management-api) | Manages WhatsApp Business Accounts, phone numbers and message templates. No WhatsApp Channel creation or post publishing operation. |
| [WhatsApp Channels](https://www.whatsapp.com/channels) · [WhatsApp Business Platform](https://business.whatsapp.com/) | Product surfaces for consumer Channels and business messaging. They publish no developer API, permissions, media limits or partner program for third-party Channel posting. |

The existing Cloud API integration is not repurposed for Channels:
`botserver/src/whatsapp/mod.rs` sends `POST /{phone_number_id}/messages` to a
contact number and binds inbound deliveries by Phone Number ID;
`botserver/crates/botmarketing/src/whatsapp.rs` and
`botserver/crates/botmarketing/src/publish.rs` fan out campaign messages to
contact phone numbers from a marketing list; and
`botserver/crates/botintegrations/src/publishing/capability.rs` registers no
WhatsApp Channel destination. Campaign Studio's existing
`data-publish-channel="whatsapp"` option is that WhatsApp Business broadcast
path, not a Channel control. The verified capability boundary is exported as
`WHATSAPP_CHANNEL_CAPABILITY` in
`botserver/crates/botwhatsapp/src/channel_publishing.rs`.

Do not add a WhatsApp Channel connector seed, provider action, capability row
or destination picker entry, and do not add unofficial automation, scraping or
reverse-engineered Channel APIs. Implement a connector only after Meta
publishes an official Channel publishing API, scopes, eligibility and limits,
and keep it separate from the WhatsApp Business messaging connection so contact
broadcasts remain honest.

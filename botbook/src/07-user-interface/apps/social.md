# Social

Open **Social** from the desktop or go to `/suite/desktop.html?app=social` after signing in.

## Read a community feed

1. Select **Feed** to see recent posts with their authors and text. The initial request returns up to 20 posts.
2. Select **Communities**, then select a community name. The heading identifies the selected community. The list below it shows posts for that community.
3. Select **Communities** again to choose another community. Select **Feed** to clear the filter.

Feed and Communities have separate localized loading, empty, permission-denied and unavailable states. An empty feed means the request succeeded and returned no posts. If access is denied, check the signed-in account. If the service is unavailable, select the tab again to retry.

The community filter applies to reading only. It does not join the community or change the destination in the composer.

## Write a post

Choose the destination and audience in the inline composer before publishing. Drafts are saved by destination in local browser storage. A local draft is not a scheduled post. Check the receipt for each destination before retrying a failed publication.

The inline composer posts only to General Bots communities. It does not join an external network or schedule a post. External social and broadcast destinations use the **Publish to destinations** panel beside the inline composer, shared with Campaigns and Video review. Connect a destination in **Integrations** (Vault-backed credentials) and select one or more destinations. Each destination gets its own receipt with remote id/permalink, attempts and idempotency key; retry only a failed destination. Unsupported media is rejected clearly.

Worker-published destinations are LinkedIn Organic, Threads, Bluesky, Telegram, Google Business Profile, Mastodon, Reddit and Discord. Older Instagram, Facebook Pages, TikTok, YouTube and Pinterest rows remain in the capability matrix until their worker adapters exist; selecting one does not produce a false send. WhatsApp Channel, Kwai and organic Snapchat are not offered.

The shared publishing panel mounted beside the composer is separate from the
community composer: it publishes through Integrations connections to the
implemented destinations (LinkedIn Organic, Threads, Bluesky, Telegram,
Google Business Profile, Mastodon, Reddit and Discord), records one receipt
per destination, and retries only failed receipts. It shows connected
destinations from the authenticated workspace, disables unconnected rows,
rejects unsupported media locally, and keeps credentials in Vault without
returning them to the browser. Local deterministic doubles are for offline
tests only; live UAT for each destination still requires its real provider
credentials and app access (see
[Integrations — Publishing destinations](integrations.md#publishing-destinations)).
Pinterest has no shared publishing adapter yet and is not a verified
destination.

## Review analytics and announcements

- **Analytics** shows posts, engagement, reach, followers, engagement history and posting-time suggestions. An unavailable metric has no supplied value. A measured zero appears as zero. After changing workspaces, select **Analytics** again to refresh.
- **Announcements** lists posts marked as announcements. An empty list has its own message. A missing author name is omitted. The tab has no announcement editor.

Both tabs distinguish permission denial from a failed request. Selecting another tab prevents a late response from replacing the new view.

## Participate in a community

Choose **Communities** and select **Join** on an open community. You can
leave and rejoin later. Owners retain their membership. Opening a public
community to read the feed does not make you a member.

On a post, use **Like** to react or remove your reaction. Expand the
comments to read replies and add your own. A failed send keeps the draft
for retry. Reload to check the saved reaction or reply.

In the sample workspace, **Launch team** and **Design exchange** include
posts and discussions. The sample owner belongs to both. The example
draft and scheduled entry use an inert sample destination.

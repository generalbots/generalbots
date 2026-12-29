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

**No external social-channel publishing in this composer.** The inline composer targets General Bots communities.

## Review analytics and announcements

- **Analytics** shows posts, engagement, reach, followers, engagement history and posting-time suggestions. An unavailable metric has no supplied value. A measured zero appears as zero. After changing workspaces, select **Analytics** again to refresh.
- **Announcements** lists posts marked as announcements. An empty list has its own message. A missing author name is omitted. The tab has no announcement editor.

Both tabs distinguish permission denial from a failed request. Selecting another tab prevents a late response from replacing the new view.

## Current limits

The feed cards show author and text. They do not expose like or comment controls. The community list does not offer join or leave controls. The app does not supply a guaranteed set of sample posts, members, reactions or announcements. End-to-end persistence and two-account access checks for #4775 still require browser verification.

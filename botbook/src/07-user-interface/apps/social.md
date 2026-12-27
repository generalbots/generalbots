# Social 🟡 PREVIEW - Community

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/social-screen.svg" alt="Social Interface Screen" width="960" height="600"></div></figure>

## Overview

Social is the internal community surface: a feed of posts, reactions and
comments, a composer with visibility and scheduling, communities, a read-only
announcement list, people suggestions and a small analytics view.

## What it does

| Surface | Capability |
|---|---|
| **Feed** | posts from the organisation and the communities the caller belongs to, with separate localized loading, empty, permission-denied and unavailable states |
| **Composer** | new post with visibility **org**, **community** or **public**, and an optional schedule |
| **Publish receipt** | a per-destination result after publishing; receipts remain visible for earlier destinations, and a failed destination keeps its draft editable and offers a retry that re-sends only that destination |
| **Reactions** | like/react a post and share it |
| **Comments** | read and add comments on a post (`GET`/`POST /api/social/posts/:id/comments`) |
| **Communities** | list, create, join and leave; member counts; the list shows localized loading, empty, permission-denied and unavailable states |
| **Announcements** | a read-only list of announcement posts (`GET /api/social/announcements`), with separate localized empty, loading and unavailable states; late responses cannot replace a newer selected view |
| **Analytics** | Recorded posts, reach and engagement for the current organization and bot. Unsupported follower counts and posting times appear as unavailable. Changing workspace clears the previous chart. |
| **People** | Suggested people. Follow is unavailable on this server. Viewing a suggestion sends no recognition or membership request. |

## What it does not do

- **No direct messages.** There is no `/api/social/messages` family.
- **No external social-channel publishing in this composer.** Its destinations are General Bots communities; connected platform publishing is not selectable here yet.
- **No community privacy levels or moderation console.** Join/leave are the
  only membership controls.
- **No announcement authoring inside the app.** The list route exists; creating
  or pinning an announcement, targeting an audience, tracking readers or
  requiring acknowledgement are not implemented.
- **No keyboard-shortcut layer.**

## API

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/social/feed` | activity feed |
| GET, POST | `/api/social/posts` | read the feed / create a post |
| GET, PUT, DELETE | `/api/social/posts/:id` | one post |
| POST | `/api/social/posts/:id/react` | add a reaction |
| DELETE | `/api/social/posts/:id/react/:type` | remove a reaction |
| GET, POST | `/api/social/posts/:id/comments` | list / add comments |
| GET, POST | `/api/social/communities` | list / create communities |
| GET | `/api/social/communities/:id` | one community |
| POST | `/api/social/communities/:id/join`, `/leave` | membership |
| GET | `/api/social/announcements` | announcement list |
| GET | `/api/social/analytics` | counts and charts |
| GET | `/api/social/trending`, `/activity`, `/people`, `/my-communities` | side rails |

## Social via Chat

The bot can create a post and list the caller's communities through the social
commands; the same routes above are what the web app uses.

```basic
POST "https://…/api/social/posts", #{ content: "Just shipped the dashboard", visibility: "org" }
```

## Related Pages

- [Chat App](./chat.md) — real-time AI conversations
- [Drive App](./drive.md) — share files in posts
- [Meet App](./meet.md) — start video calls from posts

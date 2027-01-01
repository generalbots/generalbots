# App Store

Search by app name and open **Details** to check commands and whether
the current build and account can open the app. **Install** adds the app to
this browser. The server tracks popularity for your organization and branch.
Only the demo organization’s sample branch starts with sample counts. Its
primary account starts with Chat and Drive installed and Chat pinned. A fresh
browser restores the account’s available apps and pins. An existing local
layout, including an explicitly empty one, takes precedence.
The counters and server-side membership are held in memory and reset when
the server process restarts.

Use **Pin** to add an installed app to the desktop launcher. **Unpin** keeps
the app installed. **Remove** clears its installation and launcher pin in
this browser. Other app, widget and website pins keep their order.

Published Vibe apps appear when the publisher enables a launcher entry in
your organization and branch. The launcher stores the published deployment URL
and revision; Open loads that target in Browser instead of the development
workspace, so later edits do not replace it until another opt-in publish. A
legacy entry without a stored URL falls back to the workspace serve page.
Install, Pin and Remove check that the entry is still visible in the current
workspace. If the publisher withdraws it, refresh the catalog.

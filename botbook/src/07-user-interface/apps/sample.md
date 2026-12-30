# Sample data

Use a dedicated demonstration workspace. The common app package supplies
branch records such as contacts, orders and calendars. Ten overlays add
scenario records to the same package. App coverage belongs to the common
package, so it does not require another industry selection.

## Inspect and enable

Run `botserver sampledata preview` to see the common modules, their tables,
the overlays, and any unavailable features. The default target is the
dedicated sample branch. Preview leaves the database unchanged.

Run `botserver sampledata enable --yes --overlay all` to prepare that branch.
To try a single overlay, replace `all` with a name from preview. Run
`botserver sampledata status` to inspect registered records. Repeating enable
reuses the sample bot. A skipped module needs attention even if other modules
finished successfully.

## What each layer owns

- The common package prepares shared database records. Point of sale and
  Retail can be prepared before their first browser visit.
- An overlay adds its own registered rows. For example, the documents
  overlay adds a scenario to the shared Office data.
- Settings → Sample provides the industry and language choices for a sample
  workday. The workday packs supply Drive documents, trackers and messages.
- Some demonstrations use local browser state or a runtime fixture. The
  [Events](events.md) replay example lives in the gateway's memory.
- Blocked actions such as sending campaigns, charging a payment method,
  provisioning a VM or creating real credentials stay outside the sample pack.

## Remove a sample

Run `botserver sampledata disable --overlay documents` to remove only the
documents overlay. Run `botserver sampledata disable` without an overlay to
clear the registered pack. Review any edited or referenced rows reported by
the command. Keep operator edits unless you have checked that they can be
discarded. Clearing the pack leaves the sample workspace and accounts in place.

## Office collaboration fixtures (#3060)

The following names identify synthetic records. This list does not claim live two-user UAT.
Open the same record in two separate signed-in profiles, make a small edit
as Alice and check Bob’s view after reloading. Check read-only access
separately before recording the result.

| App | Search for |
| --- | --- |
| Docs | GB-COLLAB-DOCS-001 |
| Sheet | GB-COLLAB-SHEET-001 |
| Slides | GB-COLLAB-SLIDES-001 |
| Drive | GB-COLLAB-DRIVE-001 for read access and GB-COLLAB-DRIVE-EDIT-001 for editing |
| Calendar | GB-COLLAB-CALENDAR-001 |
| Tasks | GB-COLLAB-TASKS-001 |
| Notes | GB-COLLAB-NOTES-001 |
| Goals | GB-COLLAB-GOALS-001 |
| Meet | GB-COLLAB-MEET-001 |
| Minutes | GB-COLLAB-MINUTES-001 |
| Peer-to-peer | GB-COLLAB-P2P-001 |

New fixture addresses use `collab-<branch_uuid_without_hyphens>@example.com`.
The full branch identifier distinguishes branches that share the same first
eight characters. These addresses are placeholders. Do not send invitations
to them or use them as login credentials.
